//! Fetches `origin` with the `git` program: it knows the SSH config, the agent and the credential
//! helpers of the user.

use std::collections::BTreeMap;
use std::env;
use std::io::{self, BufReader, Read as _, Seek as _};
use std::path::Path;
use std::process::{Command, Stdio};

use git2::{Direction, ErrorCode, Oid, Remote, Repository};
use gitkree_exit::OrError as _;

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
    if writes_local_branches(&remote) {
        return Err(Refusal::Mirror);
    }
    let before = branches(&repo).map_err(Refusal::Git).or_error()?;
    run(&repo).or_error()?;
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

/// The first lines of the messages of `git`, on one line and without the passwords of the URLs.
fn error_text(messages: &str) -> String {
    let words: Vec<String> = messages
        .lines()
        .filter(|line| return !line.trim().is_empty())
        .take(MAX_LINES)
        .flat_map(str::split_whitespace)
        .map(without_password)
        .collect();
    if words.is_empty() {
        return "git fetch failed, without a message".to_owned();
    }
    return words.join(" ");
}

/// Runs `git fetch` and waits for its end.
fn run(repo: &Repository) -> Result<(), Refusal> {
    // Not a pipe: an SSH connection that stays open (ControlPersist) would keep it open too
    let mut messages = tempfile::tempfile().map_err(Refusal::Output).or_error()?;
    let stderr = messages.try_clone().map_err(Refusal::Output).or_error()?;
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repo.workdir().unwrap_or_else(|| return repo.path()))
        // A dead HTTPS connection must end
        .args(["-c", "http.lowSpeedLimit=1", "-c", "http.lowSpeedTime=120"])
        .args(["fetch", "--prune", "--quiet", ORIGIN])
        // The folder of `-C` gives the repository, not the shell that started the app
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_ASKPASS", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    let configured = env::var("GIT_SSH_COMMAND").ok().or_else(|| {
        return repo
            .config()
            .and_then(|config| return config.get_string("core.sshCommand"))
            .ok();
    });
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
    return Err(Refusal::Failed(error_text(&String::from_utf8_lossy(
        &bytes,
    ))));
}

/// The SSH command of the user, with the options that stop the questions.
fn ssh_command(configured: Option<&str>) -> String {
    return format!("{} {SSH_OPTIONS}", configured.unwrap_or("ssh"));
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

/// Tells if a fetch of the remote writes in `refs/heads`, such as in a clone with `--mirror`.
fn writes_local_branches(remote: &Remote<'_>) -> bool {
    return remote
        .refspecs()
        .filter(|spec| return matches!(spec.direction(), Direction::Fetch))
        .any(|spec| {
            let target = String::from_utf8_lossy(spec.dst_bytes()).into_owned();
            // A short name is a local branch
            return !target.is_empty()
                && (!target.starts_with("refs/")
                    || target.starts_with("refs/heads/")
                    || target.starts_with("refs/*"));
        });
}

#[cfg(test)]
mod tests {
    use git2::{Signature, Time};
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
    fn error_text_has_the_first_lines_and_no_password() {
        assert_eq!(
            error_text(
                "fatal: Authentication failed for 'https://ann:secret@example.invalid/a.git/'\n"
            ),
            "fatal: Authentication failed for 'https://example.invalid/a.git/'"
        );
        assert_eq!(error_text("one\n\ntwo\nthree\nfour\n"), "one two three");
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
