//! Commits the staged files of a worktree with the `git` program: it runs the hooks and signs.

use std::fs::File;
use std::io::{
    self,
    Seek as _,
    Write as _,
};
use std::path::{
    Path,
    PathBuf,
};

use git2::{
    Oid,
    Repository,
};
use gitkree_exit::OrError as _;

use crate::changes::{
    self,
    FilesError,
};
use crate::checkout;
use crate::git::{
    self,
    OpenError,
};
use crate::git_program::{
    self,
    RunError,
};

/// The commit that a worktree got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    /// The short name of the branch.
    pub branch: String,
    pub oid: Oid,
}

/// Why there is no commit.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// All that `git` and the hooks wrote.
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Files(#[from] FilesError),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("a {0} is in progress: finish it with git")]
    InProgress(&'static str),
    #[error("cannot give the message to git: {0}")]
    Message(#[source] io::Error),
    /// No branch would keep the commit.
    #[error("the worktree has no branch: create one first")]
    NoBranch,
    #[error("the message is empty")]
    NoMessage,
    #[error("no file is staged")]
    NoStagedFile,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Run(#[from] RunError),
    /// The list of the staged files does not have it: the user would commit it without a sign.
    #[error("the submodule {} is staged, and gitkree does not show it: commit with git", .0.display())]
    Submodule(PathBuf),
}

/// Commits the staged files of the worktree in this folder, as `git commit`. The files that are not
/// staged stay as they are. It blocks until the end of the hooks.
///
/// # Errors
/// When the message is empty, when no file is staged, when the worktree has no branch or has an
/// operation in progress, when a submodule is staged, or when `git` refuses: a hook that fails, or no key to sign, for example.
pub fn create(worktree: &Path, message: &str) -> Result<Created, Refusal> {
    if message.trim().is_empty() {
        return Err(Refusal::NoMessage);
    }
    let repo = git::open(worktree).or_error()?;
    match checkout::operation(repo.state()) {
        None => {}
        Some(name) => return Err(Refusal::InProgress(name)),
    }
    let branch = head_branch(&repo).or_error()?;
    match changes::staged_submodule(&repo).or_error()? {
        None => {}
        Some(path) => return Err(Refusal::Submodule(path)),
    }
    if changes::uncommitted_files(worktree)
        .or_error()?
        .staged
        .is_empty()
    {
        return Err(Refusal::NoStagedFile);
    }
    run(&repo, message).or_error()?;
    let oid = repo
        .refname_to_id("HEAD")
        .map_err(Refusal::Git)
        .or_error()?;
    return Ok(Created { branch, oid });
}

/// The short name of the branch of the worktree, also before its first commit.
fn head_branch(repo: &Repository) -> Result<String, Refusal> {
    let head = repo
        .find_reference("HEAD")
        .map_err(Refusal::Git)
        .or_error()?;
    let target = head
        .symbolic_target_bytes()
        .map(|name| return String::from_utf8_lossy(name).into_owned());
    match target
        .as_deref()
        .and_then(|name| return name.strip_prefix(git::LOCAL_PREFIX))
    {
        None => return Err(Refusal::NoBranch),
        Some(name) => return Ok(name.to_owned()),
    }
}

/// The message as a file, for the input of `git`.
fn message_file(message: &str) -> Result<File, io::Error> {
    let mut file = tempfile::tempfile().or_error()?;
    file.write_all(message.as_bytes()).or_error()?;
    file.rewind().or_error()?;
    return Ok(file);
}

fn run(repo: &Repository, message: &str) -> Result<(), Refusal> {
    let input = message_file(message).map_err(Refusal::Message).or_error()?;
    let mut command = git_program::command(repo);
    command
        .args(["commit", "--quiet", "--file=-"])
        // The app has no terminal: a key with a passphrase must fail, or ask in a window
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env_remove("GPG_TTY")
        .stdin(input);
    // The message goes through the input: the user sees it in the command
    let words = ["commit", "--quiet", "--message", message].map(str::to_owned);
    let ended = git_program::run_as(&mut command, Some(words.to_vec())).or_error()?;
    if ended.is_success {
        return Ok(());
    }
    let text = ended.messages.trim();
    if text.is_empty() {
        return Err(Refusal::Failed(
            "git commit failed, without a message".to_owned(),
        ));
    }
    return Err(Refusal::Failed(text.to_owned()));
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    const MESSAGE: &str = "feat: add a\n\n#12 is \"done\"\n";

    #[test]
    fn create_commits_the_staged_files_only() {
        let (dir, repo) = repository();
        fs::write(dir.path().join("b"), "not staged").unwrap();
        let created = create(dir.path(), MESSAGE).unwrap();
        let head = repo.head().unwrap();
        assert_eq!(created.branch, head.shorthand().unwrap());
        let commit = head.peel_to_commit().unwrap();
        assert_eq!(commit.id(), created.oid);
        assert_eq!(commit.message().unwrap(), MESSAGE);
        let tree = commit.tree().unwrap();
        assert!(tree.get_name("a").is_some());
        assert!(tree.get_name("b").is_none(), "not staged");
        assert!(matches!(
            create(dir.path(), "again"),
            Err(Refusal::NoStagedFile)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn create_gives_all_the_messages_of_a_hook_that_fails() {
        use std::os::unix::fs::PermissionsExt as _;

        let (dir, repo) = repository();
        let hook = repo.path().join("hooks").join("pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(
            &hook,
            "#!/bin/sh\necho 'a: bad format'\necho failed >&2\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let refusal = create(dir.path(), MESSAGE).unwrap_err();
        assert_eq!(refusal.to_string(), "a: bad format\nfailed");
        assert!(repo.head().is_err(), "no commit");
    }

    #[test]
    fn create_refuses_a_staged_submodule() {
        let (dir, repo) = repository();
        let first = create(dir.path(), MESSAGE).unwrap().oid;
        stage(&dir, &repo, "c");
        let mut index = repo.index().unwrap();
        let mut entry = index.get_path(Path::new("c"), 0).unwrap();
        entry.id = first;
        entry.mode = 0o160_000;
        entry.path = b"sub".to_vec();
        index.add(&entry).unwrap();
        index.write().unwrap();
        assert!(matches!(
            create(dir.path(), MESSAGE),
            Err(Refusal::Submodule(path)) if path == Path::new("sub")
        ));
        assert_eq!(repo.refname_to_id("HEAD").unwrap(), first, "no commit");
    }

    #[test]
    fn create_refuses_an_empty_message_a_free_head_and_a_merge() {
        let (dir, repo) = repository();
        assert!(matches!(create(dir.path(), " \n"), Err(Refusal::NoMessage)));
        let first = create(dir.path(), MESSAGE).unwrap().oid;
        stage(&dir, &repo, "c");
        fs::write(repo.path().join("MERGE_HEAD"), format!("{first}\n")).unwrap();
        assert!(matches!(
            create(dir.path(), MESSAGE),
            Err(Refusal::InProgress("merge"))
        ));
        fs::remove_file(repo.path().join("MERGE_HEAD")).unwrap();
        repo.set_head_detached(first).unwrap();
        assert!(matches!(
            create(dir.path(), MESSAGE),
            Err(Refusal::NoBranch)
        ));
    }

    /// A repository with the staged file `a` and no commit. No config of the user signs or adds a hook.
    fn repository() -> (TempDir, Repository) {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Ann").unwrap();
        config.set_str("user.email", "ann@example.invalid").unwrap();
        config.set_bool("commit.gpgSign", false).unwrap();
        config.set_str("commit.cleanup", "whitespace").unwrap();
        let hooks = repo.path().join("hooks");
        config
            .set_str("core.hooksPath", hooks.to_str().unwrap())
            .unwrap();
        stage(&dir, &repo, "a");
        return (dir, repo);
    }

    fn stage(dir: &TempDir, repo: &Repository, name: &str) {
        fs::write(dir.path().join(name), name).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new(name)).unwrap();
        index.write().unwrap();
    }
}
