//! Fetches the remotes with the `git` program: it knows the SSH config, the agent and the credential
//! helpers of the user.

use std::collections::BTreeMap;

use git2::Config;
use git2::Direction;
use git2::ErrorCode;
use git2::Oid;
use git2::Remote;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::git;
use crate::git::OpenError;
use crate::git_program;
use crate::git_program::RunError;
use crate::names::InvalidName;
use crate::names::RemoteName;
use crate::paths::ProjectPath;

/// Why a fetch fails.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("{0}")]
    Failed(String),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// A mirror: the fetch would write the local branches, and the prune would delete them.
    #[error("the remote writes the local branches (a mirror): use git fetch")]
    Mirror,
    #[error("the project has no remote")]
    NoRemote,
    #[error(transparent)]
    Open(#[from] OpenError),
    /// The remotes whose fetch failed, and why. The others are up to date.
    #[error("{}", failures_text(.0))]
    Remotes(Vec<RemoteFailure>),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error("the project has no remote with the name {0}")]
    Unknown(String),
}

/// Why the fetch of a remote fails.
#[derive(Debug)]
pub struct RemoteFailure {
    /// The name as the config has it: git can refuse it.
    pub name: String,
    pub refusal: Refusal,
}

/// Fetches each remote, and gives the number of their branches that changed.
/// A remote that fails does not stop the others.
///
/// # Errors
/// When the project has no remote, or for the remotes that fail: see [`remote`].
pub fn all(project: &ProjectPath) -> Result<usize, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let names = repo.remotes().map_err(Refusal::Git).or_error()?;
    if names.is_empty() {
        return Err(Refusal::NoRemote);
    }
    let config = repo.config().map_err(Refusal::Git).or_error()?;
    let mut changed = 0_usize;
    let mut failures = Vec::new();
    for name in names.iter().flatten() {
        // The user can keep a remote out of `git fetch --all`
        if is_skipped(&config, name) {
            continue;
        }
        let fetched = RemoteName::new(name)
            .map_err(|InvalidName(unknown)| return Refusal::Unknown(unknown))
            .and_then(|known| return remote(project, &known));
        match fetched {
            Err(refusal) => failures.push(RemoteFailure {
                name: name.to_owned(),
                refusal,
            }),
            Ok(count) => changed = changed.saturating_add(count),
        }
    }
    if failures.is_empty() {
        return Ok(changed);
    }
    return Err(Refusal::Remotes(failures));
}

/// Fetches a remote, and gives the number of its branches that changed.
///
/// # Errors
/// When the remote is a mirror, or when the fetch fails, for example without the network.
pub fn remote(project: &ProjectPath, name: &RemoteName) -> Result<usize, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let remote = match repo.find_remote(name.as_str()) {
        // The config can also give a URL in place of a name
        Err(error) if matches!(error.code(), ErrorCode::InvalidSpec | ErrorCode::NotFound) => {
            return Err(Refusal::Unknown(name.to_string()));
        }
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
    let before = branches(&repo, name).map_err(Refusal::Git).or_error()?;
    run(&repo, name, prunes).or_error()?;
    let after = branches(&repo, name).map_err(Refusal::Git).or_error()?;
    let changed = after
        .iter()
        .filter(|(branch, oid)| return before.get(*branch) != Some(oid))
        .count();
    let gone = before
        .keys()
        .filter(|branch| return !after.contains_key(*branch))
        .count();
    return Ok(changed.saturating_add(gone));
}

/// The branches of a remote and their last commits. `origin/HEAD` is not a branch.
fn branches(repo: &Repository, remote: &RemoteName) -> Result<BTreeMap<String, Oid>, git2::Error> {
    let references = repo
        .references_glob(&format!("refs/remotes/{remote}/*"))
        .or_error()?;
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

/// One line for each remote that failed.
fn failures_text(failures: &[RemoteFailure]) -> String {
    let lines: Vec<String> = failures
        .iter()
        .map(|failure| return format!("{}: {}", failure.name, failure.refusal))
        .collect();
    return lines.join("\n");
}

/// True when `git fetch --all` does not fetch the remote. The two keys are synonyms for git.
fn is_skipped(config: &Config, name: &str) -> bool {
    return ["skipDefaultUpdate", "skipFetchAll"].iter().any(|key| {
        return config
            .get_bool(&format!("remote.{name}.{key}"))
            .unwrap_or(false);
    });
}

/// Runs `git fetch` and waits for its end.
fn run(repo: &Repository, remote: &RemoteName, prunes: bool) -> Result<(), Refusal> {
    let mut command = git_program::network_command(repo);
    command
        .args(["fetch", "--quiet"])
        .args(prunes.then_some("--prune"))
        // The name cannot be read as an option
        .args(["--", remote.as_str()]);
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
    use git2::Signature;
    use git2::Time;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestRemote;
    use crate::fixture::remote_name;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";
    const ORIGIN: &str = "origin";

    #[test]
    fn all_fetches_each_remote_and_names_the_ones_that_fail() {
        let TestRemote {
            clone: repo,
            dir,
            server,
        } = repositories();
        let project = dir.path().join("clone");
        repo.remote("backup", "/no/such/repository").unwrap();
        repo.remote("fork", server.path().to_str().unwrap())
            .unwrap();
        let failed = all(&ProjectPath::new(&project)).unwrap_err();
        assert!(
            matches!(&failed, Refusal::Remotes(names) if names.len() == 1 && names[0].name == "backup"),
            "{failed}"
        );
        assert!(failed.to_string().starts_with("backup: "), "{failed}");
        for name in ["fork", ORIGIN] {
            repo.find_reference(&format!("refs/remotes/{name}/main"))
                .unwrap();
        }
        let mut config = repo.config().unwrap();
        for key in [
            "remote.backup.skipDefaultUpdate",
            "remote.backup.skipFetchAll",
        ] {
            config.set_bool(key, true).unwrap();
            commit(&server, MAIN, &[server.refname_to_id(MAIN).unwrap()]);
            assert_eq!(
                all(&ProjectPath::new(&project)).unwrap(),
                2,
                "main of the two remotes"
            );
            config.remove(key).unwrap();
        }
    }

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
    fn remote_gives_the_error_of_git() {
        let TestRemote {
            clone: repo,
            dir,
            server,
        } = repositories();
        repo.remote_set_url(ORIGIN, "/no/such/repository").unwrap();
        let failed = remote(
            &ProjectPath::new(dir.path().join("clone")),
            &remote_name(ORIGIN),
        )
        .unwrap_err();
        assert!(
            matches!(&failed, Refusal::Failed(text) if text.contains("/no/such/repository")),
            "{failed}"
        );
        drop(server);
    }

    #[test]
    fn remote_keeps_the_local_tags_with_a_refspec_for_the_tags() {
        let TestRemote {
            clone: repo,
            dir,
            server,
        } = repositories();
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
        remote(
            &ProjectPath::new(dir.path().join("clone")),
            &remote_name(ORIGIN),
        )
        .unwrap();
        assert_eq!(repo.refname_to_id("refs/tags/draft").unwrap(), own);
        repo.find_reference("refs/tags/v1").unwrap();
    }

    #[test]
    fn remote_refuses_a_mirror_and_an_unknown_name() {
        let TestRemote {
            clone: repo, dir, ..
        } = repositories();
        let project = dir.path().join("clone");
        repo.remote_add_fetch(ORIGIN, "+refs/*:refs/*").unwrap();
        let mirror = remote(&ProjectPath::new(&project), &remote_name(ORIGIN)).unwrap_err();
        assert!(matches!(mirror, Refusal::Mirror), "{mirror}");
        repo.remote_delete(ORIGIN).unwrap();
        let none = remote(&ProjectPath::new(&project), &remote_name(ORIGIN)).unwrap_err();
        assert!(
            matches!(&none, Refusal::Unknown(name) if name == ORIGIN),
            "{none}"
        );
        let empty = all(&ProjectPath::new(&project)).unwrap_err();
        assert!(matches!(empty, Refusal::NoRemote), "{empty}");
    }

    #[test]
    fn remote_updates_and_prunes_the_remote_branches_only() {
        let TestRemote {
            clone: repo,
            dir,
            server,
        } = repositories();
        let project = dir.path().join("clone");
        let root = server.refname_to_id(MAIN).unwrap();
        server.reference(FEATURE, root, false, "test").unwrap();
        assert_eq!(
            remote(&ProjectPath::new(&project), &remote_name(ORIGIN)).unwrap(),
            2,
            "main and feature are new"
        );
        assert_eq!(
            remote(&ProjectPath::new(&project), &remote_name(ORIGIN)).unwrap(),
            0,
            "nothing new"
        );
        repo.reference(FEATURE, root, false, "test").unwrap();
        let next = commit(&server, MAIN, &[root]);
        server.find_reference(FEATURE).unwrap().delete().unwrap();
        assert_eq!(
            remote(&ProjectPath::new(&project), &remote_name(ORIGIN)).unwrap(),
            2,
            "main moved, feature is gone"
        );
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
    fn repositories() -> TestRemote {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("server");
        let server = Repository::init_bare(&folder).unwrap();
        commit(&server, MAIN, &[]);
        let clone = Repository::init(dir.path().join("clone")).unwrap();
        clone.remote(ORIGIN, folder.to_str().unwrap()).unwrap();
        return TestRemote { clone, dir, server };
    }
}
