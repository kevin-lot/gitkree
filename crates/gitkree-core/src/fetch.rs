//! Fetches `origin` with the `git` program: it knows the SSH config, the agent and the credential
//! helpers of the user.

use std::collections::BTreeMap;
use std::env;
use std::io::{self, BufReader, Read as _, Seek as _};
use std::path::Path;
use std::process::{Command, Stdio};

use git2::{Direction, ErrorCode, Oid, Remote, Repository};
use gitkree_exit::{OrError as _, OrNone as _};

use crate::git::{self, OpenError};

/// The number of the lines of `git` that an error shows.
const MAX_LINES: usize = 3;
const ORIGIN: &str = "origin";
/// The app has no terminal: ssh must fail and not ask, and a dead connection must end.
const SSH_OPTIONS: &str = "-o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=15";

/// Why a fetch fails.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("{0}")]
    Failed(String),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// A mirror: the fetch would write the local branches, and the prune would delete them.
    #[error("origin writes the local branches (a mirror): use git fetch")]
    Mirror,
    #[error("the project has no origin")]
    NoOrigin,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("cannot read the messages of git: {0}")]
    Output(#[source] io::Error),
    #[error("cannot start git: {0}")]
    Start(#[source] io::Error),
}

/// Fetches `origin`, as `git fetch --prune origin`, and gives the number of its branches that
/// changed. The local branches and the files stay. It blocks until the end of the fetch.
///
/// # Errors
/// When the project has no `origin`, when `origin` is a mirror, when `git` does not start, or when
/// the fetch fails, for example without the network or without a key.
pub fn origin(project: &Path) -> Result<usize, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let remote = match repo.find_remote(ORIGIN) {
        Err(error) if error.code() == ErrorCode::NotFound => return Err(Refusal::NoOrigin),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(remote) => remote,
    };
    let targets = targets(&remote);
    if targets
        .iter()
        .any(|target| return writes_local_branches(target))
    {
        return Err(Refusal::Mirror);
    }
    // git prunes all the targets: with a refspec for the tags, it would delete the local tags
    let prunes = targets
        .iter()
        .all(|target| return target.starts_with("refs/remotes/"));
    let before = branches(&repo).map_err(Refusal::Git).or_error()?;
    run(&repo, prunes).or_error()?;
    let after = branches(&repo).map_err(Refusal::Git).or_error()?;
    let changed = after
        .iter()
        .filter(|(name, oid)| return before.get(*name) != Some(oid))
        .count();
    let gone = before
        .keys()
        .filter(|name| return !after.contains_key(*name))
        .count();
    return Ok(changed.saturating_add(gone));
}

/// The branches of `origin` and their last commits. `origin/HEAD` is not a branch.
fn branches(repo: &Repository) -> Result<BTreeMap<String, Oid>, git2::Error> {
    let references = repo.references_glob("refs/remotes/origin/*").or_error()?;
    let mut found = BTreeMap::new();
    for reference in references {
        let reference = reference.or_error()?;
        match reference.target() {
            None => {}
            Some(oid) => {
                found.insert(
                    String::from_utf8_lossy(reference.name_bytes()).into_owned(),
                    oid,
                );
            }
        }
    }
    return Ok(found);
}

/// The SSH command that the user chose. `git` reads its config itself: libgit2 does not know all the
/// conditions of `includeIf`.
fn configured_ssh(repo: &Repository) -> Option<String> {
    return env::var("GIT_SSH_COMMAND").ok().or_else(|| {
        let output = git_command(repo)
            .args(["config", "--get", "core.sshCommand"])
            .stdin(Stdio::null())
            .output()
            .ok()
            .or_none()?;
        let command = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        return (!command.is_empty()).then_some(command);
    });
}

/// The error of `git` and the lines before it, on one line and without the passwords of the URLs. The
/// warnings of ssh come first, and the advice of `git` comes after its error.
fn error_text(messages: &str) -> String {
    let lines: Vec<&str> = messages
        .lines()
        .filter(|line| return !line.trim().is_empty())
        .collect();
    let end = lines
        .iter()
        .position(|line| return line.starts_with("fatal:"))
        .map_or(lines.len(), |position| return position.saturating_add(1));
    let words: Vec<String> = lines
        .iter()
        .take(end)
        .skip(end.saturating_sub(MAX_LINES))
        .flat_map(|line| return line.split_whitespace())
        .map(without_password)
        .collect();
    if words.is_empty() {
        return "git fetch failed, without a message".to_owned();
    }
    return words.join(" ");
}

/// A `git` command in the main worktree. The folder gives the repository, not the shell that started
/// the app.
fn git_command(repo: &Repository) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repo.workdir().unwrap_or_else(|| return repo.path()))
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env("LC_ALL", "C");
    return command;
}

/// Runs `git fetch` and waits for its end.
fn run(repo: &Repository, prunes: bool) -> Result<(), Refusal> {
    // Not a pipe: an SSH connection that stays open (ControlPersist) would keep it open too
    let mut messages = tempfile::tempfile().map_err(Refusal::Output).or_error()?;
    let stderr = messages.try_clone().map_err(Refusal::Output).or_error()?;
    let mut command = git_command(repo);
    command
        // A dead HTTPS connection must end
        .args(["-c", "http.lowSpeedLimit=1", "-c", "http.lowSpeedTime=120"])
        .args(["fetch", "--quiet"])
        .args(prunes.then_some("--prune"))
        .arg(ORIGIN)
        .env("GIT_ASKPASS", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    let configured = configured_ssh(repo);
    // GIT_SSH is a program without options: git uses it only without a command
    if configured.is_some() || env::var_os("GIT_SSH").is_none() {
        command.env("GIT_SSH_COMMAND", ssh_command(configured.as_deref()));
    }
    let status = command.status().map_err(Refusal::Start).or_error()?;
    if status.success() {
        return Ok(());
    }
    let mut bytes = Vec::new();
    messages.rewind().map_err(Refusal::Output).or_error()?;
    BufReader::new(messages)
        .read_to_end(&mut bytes)
        .map_err(Refusal::Output)
        .or_error()?;
    let text = error_text(&String::from_utf8_lossy(&bytes));
    return Err(Refusal::Failed(text));
}

/// The SSH command of the user, with the options that stop the questions.
fn ssh_command(configured: Option<&str>) -> String {
    return format!("{} {SSH_OPTIONS}", configured.unwrap_or("ssh"));
}

/// The refs that a fetch of the remote writes, such as `refs/remotes/origin/*`.
fn targets(remote: &Remote<'_>) -> Vec<String> {
    return remote
        .refspecs()
        .filter(|spec| return matches!(spec.direction(), Direction::Fetch))
        .map(|spec| return String::from_utf8_lossy(spec.dst_bytes()).into_owned())
        .filter(|target| return !target.is_empty())
        .collect();
}

/// Removes the user and the password of a URL.
fn without_password(word: &str) -> String {
    let (start, rest) = match word.split_once("://") {
        None => return word.to_owned(),
        Some(parts) => parts,
    };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let place = host
        .rsplit_once('@')
        .map_or(host, |(_, place)| return place);
    return format!("{start}://{place}{path}");
}

/// Tells if a target of a fetch is in `refs/heads`, such as in a clone with `--mirror`. A short name is
/// a local branch.
fn writes_local_branches(target: &str) -> bool {
    return !target.starts_with("refs/")
        || target.starts_with("refs/heads/")
        || target.starts_with("refs/*");
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::{ConfigLevel, Signature, Time};
    use tempfile::TempDir;

    use super::*;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";

    fn commit(repo: &Repository, reference: &str, parents: &[Oid]) -> Oid {
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let author = Signature::new("Ann", "ann@example.invalid", &Time::new(1000, 60)).unwrap();
        let commits: Vec<_> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<_> = commits.iter().collect();
        return repo
            .commit(Some(reference), &author, &author, "test", &tree, &links)
            .unwrap();
    }

    #[test]
    fn configured_ssh_reads_an_include_with_a_condition_on_the_url() {
        let (dir, _server, repo) = repositories();
        let include = dir.path().join("include");
        fs::write(&include, "[core]\n\tsshCommand = ssh -i work\n").unwrap();
        let mut config = repo
            .config()
            .unwrap()
            .open_level(ConfigLevel::Local)
            .unwrap();
        config
            .set_str(
                "includeIf.hasconfig:remote.*.url:git@example.invalid:work/**.path",
                include.to_str().unwrap(),
            )
            .unwrap();
        repo.remote_set_url(ORIGIN, "git@example.invalid:work/a.git")
            .unwrap();
        assert_eq!(configured_ssh(&repo).as_deref(), Some("ssh -i work"));
    }

    #[test]
    fn error_text_has_the_error_and_no_password() {
        assert_eq!(
            error_text(
                "fatal: Authentication failed for 'https://ann:secret@example.invalid/a.git/'\n"
            ),
            "fatal: Authentication failed for 'https://example.invalid/a.git/'"
        );
        assert_eq!(error_text("one\n\ntwo\nthree\nfour\n"), "two three four");
        let refused = "** WARNING: one\n** two\n** three\n\
            ann@example.invalid: Permission denied (publickey).\r\n\
            fatal: Could not read from remote repository.\n\n\
            Please make sure you have the correct access rights\n";
        assert_eq!(
            error_text(refused),
            "** three ann@example.invalid: Permission denied (publickey). \
             fatal: Could not read from remote repository."
        );
        assert_eq!(error_text("\n"), "git fetch failed, without a message");
    }

    #[test]
    fn origin_gives_the_error_of_git() {
        let (dir, server, repo) = repositories();
        repo.remote_set_url(ORIGIN, "/no/such/repository").unwrap();
        let failed = origin(&dir.path().join("clone")).unwrap_err();
        assert!(
            matches!(&failed, Refusal::Failed(text) if text.contains("/no/such/repository")),
            "{failed}"
        );
        drop(server);
    }

    #[test]
    fn origin_keeps_the_local_tags_with_a_refspec_for_the_tags() {
        let (dir, server, repo) = repositories();
        repo.remote_add_fetch(ORIGIN, "+refs/tags/*:refs/tags/*")
            .unwrap();
        let own = commit(&repo, "refs/tags/draft", &[]);
        server
            .reference(
                "refs/tags/v1",
                server.refname_to_id(MAIN).unwrap(),
                false,
                "test",
            )
            .unwrap();
        origin(&dir.path().join("clone")).unwrap();
        assert_eq!(repo.refname_to_id("refs/tags/draft").unwrap(), own);
        repo.find_reference("refs/tags/v1").unwrap();
    }

    #[test]
    fn origin_refuses_a_mirror_and_a_project_without_origin() {
        let (dir, _server, repo) = repositories();
        let project = dir.path().join("clone");
        repo.remote_add_fetch(ORIGIN, "+refs/*:refs/*").unwrap();
        let mirror = origin(&project).unwrap_err();
        assert!(matches!(mirror, Refusal::Mirror), "{mirror}");
        repo.remote_delete(ORIGIN).unwrap();
        let none = origin(&project).unwrap_err();
        assert!(matches!(none, Refusal::NoOrigin), "{none}");
    }

    #[test]
    fn origin_updates_and_prunes_the_remote_branches_only() {
        let (dir, server, repo) = repositories();
        let project = dir.path().join("clone");
        let root = server.refname_to_id(MAIN).unwrap();
        server.reference(FEATURE, root, false, "test").unwrap();
        assert_eq!(origin(&project).unwrap(), 2, "main and feature are new");
        assert_eq!(origin(&project).unwrap(), 0, "nothing new");
        repo.reference(FEATURE, root, false, "test").unwrap();
        let next = commit(&server, MAIN, &[root]);
        server.find_reference(FEATURE).unwrap().delete().unwrap();
        assert_eq!(origin(&project).unwrap(), 2, "main moved, feature is gone");
        assert_eq!(
            repo.refname_to_id("refs/remotes/origin/main").unwrap(),
            next
        );
        assert!(repo.find_reference("refs/remotes/origin/feature").is_err());
        assert_eq!(
            repo.refname_to_id(FEATURE).unwrap(),
            root,
            "the local branch stays"
        );
    }

    /// A server with a commit on `main`, and an empty repository whose `origin` is this server.
    fn repositories() -> (TempDir, Repository, Repository) {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("server");
        let server = Repository::init_bare(&folder).unwrap();
        commit(&server, MAIN, &[]);
        let clone = Repository::init(dir.path().join("clone")).unwrap();
        clone.remote(ORIGIN, folder.to_str().unwrap()).unwrap();
        return (dir, server, clone);
    }

    #[test]
    fn ssh_command_keeps_the_command_of_the_user() {
        assert_eq!(ssh_command(None), format!("ssh {SSH_OPTIONS}"));
        assert_eq!(
            ssh_command(Some("ssh -i key")),
            format!("ssh -i key {SSH_OPTIONS}")
        );
    }
}
