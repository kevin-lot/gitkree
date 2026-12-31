//! Commits the staged files of a worktree with the `git` program: it runs the hooks and signs.

use std::io;

use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::changes;
use crate::changes::FilesError;
use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::git_program;
use crate::git_program::RunError;
use crate::names::BranchName;
use crate::names::RefName;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;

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
    /// The amend would replace a commit that the user did not see.
    #[error("the last commit is a different one now: uncheck \"amend\", then check it again")]
    Moved,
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
    #[error("the submodule {0} is staged, and gitkree does not show it: commit with git")]
    Submodule(RepoFilePath),
}

/// The commit that a worktree got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    /// The commit that an amend replaces.
    pub amended: Option<Oid>,
    pub branch: BranchName,
    pub oid: Oid,
}

/// The commit that the user asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// The last commit of the branch, when the new commit replaces it.
    pub amended: Option<Oid>,
    pub message: String,
}

/// Commits the staged files of the worktree in this folder. It blocks until the end of the hooks.
///
/// # Errors
/// When no file is staged, or when `git` refuses, for example after a hook that fails.
pub fn create(
    worktree: &WorktreePath,
    order: &Order,
) -> Result<Created, Refusal> {
    if order.message.trim().is_empty() {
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
    if changes::uncommitted_files(worktree).or_error()?.staged.is_empty() {
        return Err(Refusal::NoStagedFile);
    }
    match order.amended {
        None => {}
        Some(amended) if last_commit(&repo).or_error()? == amended => {}
        Some(_) => return Err(Refusal::Moved),
    }
    run(&repo, order).or_error()?;
    return Ok(Created {
        amended: order.amended,
        branch,
        oid: last_commit(&repo).or_error()?,
    });
}

/// The branch of the worktree, also before its first commit.
fn head_branch(repo: &Repository) -> Result<BranchName, Refusal> {
    let head = repo.find_reference("HEAD").map_err(Refusal::Git).or_error()?;
    let target = head
        .symbolic_target_bytes()
        .map(|name| return String::from_utf8_lossy(name).into_owned());
    match target
        .as_deref()
        .and_then(|name| return RefName::new(name).ok())
        .and_then(|full| return full.local_branch())
    {
        None => return Err(Refusal::NoBranch),
        Some(name) => return Ok(name),
    }
}

fn last_commit(repo: &Repository) -> Result<Oid, Refusal> {
    return repo.refname_to_id("HEAD").map_err(Refusal::Git);
}

fn run(
    repo: &Repository,
    order: &Order,
) -> Result<(), Refusal> {
    let input = git_program::input(&order.message)
        .map_err(Refusal::Message)
        .or_error()?;
    let mut words = vec!["commit"];
    if order.amended.is_some() {
        words.push("--amend");
    }
    words.push("--quiet");
    let mut command = git_program::signing_command(repo);
    command.args(&words).arg("--file=-").stdin(input);
    // The message goes through the input: the user sees it in the command
    words.extend(["--message", &order.message]);
    let shown = words.into_iter().map(str::to_owned).collect();
    let ended = git_program::run_as(&mut command, Some(shown)).or_error()?;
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
    use crate::paths::ProjectPath;
    use std::fs;
    use std::path::Path;

    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestRepository;
    use crate::fixture::branch_name;
    use crate::reset;

    const MESSAGE: &str = "feat: add a\n\n#12 is \"done\"\n";

    #[test]
    fn an_amend_replaces_the_last_commit_only() {
        let TestRepository { dir, repo } = repository();
        let first = create(
            &WorktreePath::new(dir.path()),
            &order(MESSAGE),
        )
        .unwrap()
        .oid;
        stage(&dir, &repo, "b");
        let mut amend = order("fix: a and b\n");
        amend.amended = Some(Oid::from_bytes(&[1; 20]).unwrap());
        assert!(matches!(
            create(&WorktreePath::new(dir.path()), &amend),
            Err(Refusal::Moved)
        ));
        assert_eq!(
            repo.refname_to_id("HEAD").unwrap(),
            first,
            "no change"
        );
        amend.amended = Some(first);
        let created = create(&WorktreePath::new(dir.path()), &amend).unwrap();
        assert_eq!(created.amended, Some(first));
        let commit = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(commit.id(), created.oid);
        assert_eq!(
            commit.message().unwrap(),
            "fix: a and b\n"
        );
        assert_eq!(
            commit.parent_count(),
            0,
            "the first commit is replaced"
        );
        let tree = commit.tree().unwrap();
        assert!(tree.get_name("a").is_some() && tree.get_name("b").is_some());
        // The undo of the app: the files of the amend are staged again
        let back = reset::Order {
            branch: created.branch,
            target: first,
            tip: created.oid,
        };
        reset::soft(&ProjectPath::new(dir.path()), &back).unwrap();
        let staged = changes::uncommitted_files(&WorktreePath::new(dir.path()))
            .unwrap()
            .staged;
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].path, RepoFilePath::new("b"));
    }

    #[test]
    fn create_commits_the_staged_files_only() {
        let TestRepository { dir, repo } = repository();
        fs::write(dir.path().join("b"), "not staged").unwrap();
        let created = create(
            &WorktreePath::new(dir.path()),
            &order(MESSAGE),
        )
        .unwrap();
        let head = repo.head().unwrap();
        assert_eq!(
            created.branch,
            branch_name(head.shorthand().unwrap())
        );
        let commit = head.peel_to_commit().unwrap();
        assert_eq!(commit.id(), created.oid);
        assert_eq!(commit.message().unwrap(), MESSAGE);
        let tree = commit.tree().unwrap();
        assert!(tree.get_name("a").is_some());
        assert!(
            tree.get_name("b").is_none(),
            "not staged"
        );
        assert!(matches!(
            create(
                &WorktreePath::new(dir.path()),
                &order("again")
            ),
            Err(Refusal::NoStagedFile)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn create_gives_all_the_messages_of_a_hook_that_fails() {
        use std::os::unix::fs::PermissionsExt as _;

        let TestRepository { dir, repo } = repository();
        let hook = repo.path().join("hooks").join("pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(
            &hook,
            "#!/bin/sh\necho 'a: bad format'\necho failed >&2\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let refusal = create(
            &WorktreePath::new(dir.path()),
            &order(MESSAGE),
        )
        .unwrap_err();
        assert_eq!(
            refusal.to_string(),
            "a: bad format\nfailed"
        );
        assert!(repo.head().is_err(), "no commit");
    }

    #[test]
    fn create_refuses_a_staged_submodule() {
        let TestRepository { dir, repo } = repository();
        let first = create(
            &WorktreePath::new(dir.path()),
            &order(MESSAGE),
        )
        .unwrap()
        .oid;
        stage(&dir, &repo, "c");
        let mut index = repo.index().unwrap();
        let mut entry = index.get_path(Path::new("c"), 0).unwrap();
        entry.id = first;
        entry.mode = 0o160_000;
        entry.path = b"sub".to_vec();
        index.add(&entry).unwrap();
        index.write().unwrap();
        assert!(matches!(
            create(&WorktreePath::new(dir.path()), &order(MESSAGE)),
            Err(Refusal::Submodule(path)) if path == RepoFilePath::new("sub")
        ));
        assert_eq!(
            repo.refname_to_id("HEAD").unwrap(),
            first,
            "no commit"
        );
    }

    #[test]
    fn create_refuses_an_empty_message_a_free_head_and_a_merge() {
        let TestRepository { dir, repo } = repository();
        assert!(matches!(
            create(
                &WorktreePath::new(dir.path()),
                &order(" \n")
            ),
            Err(Refusal::NoMessage)
        ));
        let first = create(
            &WorktreePath::new(dir.path()),
            &order(MESSAGE),
        )
        .unwrap()
        .oid;
        stage(&dir, &repo, "c");
        fs::write(
            repo.path().join("MERGE_HEAD"),
            format!("{first}\n"),
        )
        .unwrap();
        assert!(matches!(
            create(
                &WorktreePath::new(dir.path()),
                &order(MESSAGE)
            ),
            Err(Refusal::InProgress("merge"))
        ));
        fs::remove_file(repo.path().join("MERGE_HEAD")).unwrap();
        repo.set_head_detached(first).unwrap();
        assert!(matches!(
            create(
                &WorktreePath::new(dir.path()),
                &order(MESSAGE)
            ),
            Err(Refusal::NoBranch)
        ));
    }

    /// A commit that is not an amend.
    fn order(message: &str) -> Order {
        return Order {
            amended: None,
            message: message.to_owned(),
        };
    }

    /// A repository with the staged file `a` and no commit. No config of the user signs or adds a hook.
    fn repository() -> TestRepository {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Ann").unwrap();
        config.set_str("user.email", "ann@example.invalid").unwrap();
        config.set_bool("commit.gpgSign", false).unwrap();
        config.set_str("commit.cleanup", "whitespace").unwrap();
        let hooks = repo.path().join("hooks");
        config
            .set_str(
                "core.hooksPath",
                hooks.to_str().unwrap(),
            )
            .unwrap();
        stage(&dir, &repo, "a");
        return TestRepository { dir, repo };
    }

    fn stage(
        dir: &TempDir,
        repo: &Repository,
        name: &str,
    ) {
        fs::write(dir.path().join(name), name).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new(name)).unwrap();
        index.write().unwrap();
    }
}
