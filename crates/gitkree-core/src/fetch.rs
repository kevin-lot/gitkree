//! Fetches `origin` with the `git` program: it knows the SSH config, the agent and the credential
//! helpers of the user.

use std::collections::BTreeMap;
use std::path::Path;

use git2::{
    Direction,
    ErrorCode,
    Oid,
    Remote,
    Repository,
};
use gitkree_exit::OrError as _;

use crate::git::{
    self,
    OpenError,
};
use crate::git_program::{
    self,
    RunError,
};

const ORIGIN: &str = "origin";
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
    #[error(transparent)]
    Run(#[from] RunError),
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

/// Runs `git fetch` and waits for its end.
fn run(repo: &Repository, prunes: bool) -> Result<(), Refusal> {
    let mut command = git_program::network_command(repo);
    command
        .args(["fetch", "--quiet"])
        .args(prunes.then_some("--prune"))
        .arg(ORIGIN);
    let ended = git_program::run(&mut command).or_error()?;
    if ended.is_success {
        return Ok(());
    }
    return Err(Refusal::Failed(git_program::error_text(
        &ended.messages,
        "git fetch failed, without a message",
    )));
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

/// Tells if a target of a fetch is in `refs/heads`, such as in a clone with `--mirror`. A short name is
/// a local branch.
fn writes_local_branches(target: &str) -> bool {
    return !target.starts_with("refs/")
        || target.starts_with("refs/heads/")
        || target.starts_with("refs/*");
}

#[cfg(test)]
mod tests {
    use git2::{
        Signature,
        Time,
    };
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
}
