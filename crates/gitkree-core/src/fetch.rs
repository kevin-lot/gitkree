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
use crate::names::ORIGIN;
use crate::names::REMOTE_PREFIX;
use crate::names::RemoteName;
use crate::names::TAG_PREFIX;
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

/// The number of the branches and of the tags that a fetch changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub branches: usize,
    pub tags: usize,
}

impl Changed {
    #[must_use = "it only makes a value"]
    pub const fn plus(
        self,
        other: Self,
    ) -> Self {
        return Self {
            branches: self.branches.saturating_add(other.branches),
            tags: self.tags.saturating_add(other.tags),
        };
    }
}

/// Why the fetch of a remote fails.
#[derive(Debug)]
pub struct RemoteFailure {
    /// The name as the config has it: git can refuse it.
    pub name: String,
    pub refusal: Refusal,
}

/// The refs that a fetch of a remote can change.
struct Refs {
    branches: BTreeMap<String, Oid>,
    tags: BTreeMap<String, Oid>,
}

impl Refs {
    fn read(
        repo: &Repository,
        remote: &RemoteName,
    ) -> Result<Self, git2::Error> {
        return Ok(Self {
            branches: refs(
                repo,
                &format!("{REMOTE_PREFIX}{remote}/*"),
            )
            .or_error()?,
            tags: refs(repo, &format!("{TAG_PREFIX}*")).or_error()?,
        });
    }
}

/// Fetches each remote, and gives the number of the branches and of the tags that changed.
/// A remote that fails does not stop the others.
///
/// # Errors
/// When the project has no remote, or for the remotes that fail: see [`remote`].
pub fn all(project: &ProjectPath) -> Result<Changed, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let names = repo.remotes().map_err(Refusal::Git).or_error()?;
    if names.is_empty() {
        return Err(Refusal::NoRemote);
    }
    let config = repo.config().map_err(Refusal::Git).or_error()?;
    let mut changed = Changed::default();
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
            Ok(count) => changed = changed.plus(count),
        }
    }
    if failures.is_empty() {
        return Ok(changed);
    }
    return Err(Refusal::Remotes(failures));
}

/// Fetches a remote, and gives the number of its branches and of the tags that changed. After a fetch of `origin`, the
/// local tags are the ones of `origin`: the others are deleted.
///
/// # Errors
/// When the remote is a mirror, or when the fetch fails, for example without the network.
pub fn remote(
    project: &ProjectPath,
    name: &RemoteName,
) -> Result<Changed, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let remote = match repo.find_remote(name.as_str()) {
        // The config can also give a URL in place of a name
        Err(error)
            if matches!(
                error.code(),
                ErrorCode::InvalidSpec | ErrorCode::NotFound
            ) =>
        {
            return Err(Refusal::Unknown(name.to_string()));
        }
        Err(error) => return Err(Refusal::Git(error)),
        Ok(remote) => remote,
    };
    let targets = targets(&remote);
    if targets.iter().any(|target| return writes_local_branches(target)) {
        return Err(Refusal::Mirror);
    }
    // git prunes all the targets: only `origin` can delete the local tags
    let prunes = targets.iter().all(|target| {
        return target.starts_with(REMOTE_PREFIX) || name.is_origin() && target.starts_with(TAG_PREFIX);
    });
    let read = || {
        return Refs::read(&repo, name).map_err(Refusal::Git);
    };
    let before = read().or_error()?;
    run(
        &repo,
        name,
        options(&repo, name, prunes),
    )
    .or_error()?;
    let after = read().or_error()?;
    return Ok(Changed {
        branches: differences(&before.branches, &after.branches),
        tags: differences(&before.tags, &after.tags),
    });
}

/// The number of the refs that are new, that moved, or that are gone.
fn differences(
    before: &BTreeMap<String, Oid>,
    after: &BTreeMap<String, Oid>,
) -> usize {
    let changed = after
        .iter()
        .filter(|(name, oid)| return before.get(*name) != Some(oid))
        .count();
    let gone = before.keys().filter(|name| return !after.contains_key(*name)).count();
    return changed.saturating_add(gone);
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
fn is_skipped(
    config: &Config,
    name: &str,
) -> bool {
    return ["skipDefaultUpdate", "skipFetchAll"].iter().any(|key| {
        return config.get_bool(&format!("remote.{name}.{key}")).unwrap_or(false);
    });
}

/// The options of a fetch: the tags are the ones of `origin`. Without `origin`, git does as in a terminal.
/// git also gives these options to the submodules: their local tags must stay.
fn options(
    repo: &Repository,
    remote: &RemoteName,
    prunes: bool,
) -> &'static [&'static str] {
    let has_origin = repo.find_remote(ORIGIN).is_ok();
    match (remote.is_origin(), prunes) {
        (true, true) => {
            return &[
                "--prune",
                "--prune-tags",
                "--force",
                "--no-recurse-submodules",
            ];
        }
        (true, false) => {
            return &[
                "--tags",
                "--force",
                "--no-recurse-submodules",
            ];
        }
        (false, true) if has_origin => return &["--prune", "--no-tags"],
        (false, false) if has_origin => return &["--no-tags"],
        (false, true) => return &["--prune"],
        (false, false) => return &[],
    }
}

/// The refs that match a pattern, and their objects. `origin/HEAD` has none: it is not a branch.
fn refs(
    repo: &Repository,
    pattern: &str,
) -> Result<BTreeMap<String, Oid>, git2::Error> {
    let references = repo.references_glob(pattern).or_error()?;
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
fn run(
    repo: &Repository,
    remote: &RemoteName,
    options: &[&str],
) -> Result<(), Refusal> {
    let mut command = git_program::network_command(repo);
    command
        // FETCH_HEAD stays the one of the last fetch in a terminal: the app also fetches by itself
        .args([
            "fetch",
            "--quiet",
            "--no-write-fetch-head",
        ])
        .args(options)
        // The name cannot be read as an option
        .args(["--", remote.as_str()]);
    let ended = git_program::run(&mut command).or_error()?;
    if ended.is_success {
        return Ok(());
    }
    return Err(Refusal::Failed(
        git_program::error_text(
            &ended.messages,
            "git fetch failed, without a message",
        ),
    ));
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
    return !target.starts_with("refs/") || target.starts_with("refs/heads/") || target.starts_with("refs/*");
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use git2::Signature;
    use git2::Time;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestRemote;
    use crate::fixture::remote_name;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";

    #[test]
    fn all_fetches_each_remote_and_names_the_ones_that_fail() {
        let TestRemote {
            clone: repo,
            dir,
            server,
        } = repositories();
        let project = dir.path().join("clone");
        repo.remote("backup", "/no/such/repository").unwrap();
        repo.remote("fork", server.path().to_str().unwrap()).unwrap();
        let failed = all(&ProjectPath::new(&project)).unwrap_err();
        assert!(
            matches!(&failed, Refusal::Remotes(names) if names.len() == 1 && names[0].name == "backup"),
            "{failed}"
        );
        assert!(
            failed.to_string().starts_with("backup: "),
            "{failed}"
        );
        for name in ["fork", ORIGIN] {
            repo.find_reference(&format!("refs/remotes/{name}/main")).unwrap();
        }
        let mut config = repo.config().unwrap();
        for key in [
            "remote.backup.skipDefaultUpdate",
            "remote.backup.skipFetchAll",
        ] {
            config.set_bool(key, true).unwrap();
            commit(
                &server,
                MAIN,
                &[server.refname_to_id(MAIN).unwrap()],
            );
            assert_eq!(
                all(&ProjectPath::new(&project)).unwrap().branches,
                2,
                "main of the two remotes"
            );
            config.remove(key).unwrap();
        }
    }

    fn commit(
        repo: &Repository,
        reference: &str,
        parents: &[Oid],
    ) -> Oid {
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let author = Signature::new(
            "Ann",
            "ann@example.invalid",
            &Time::new(1000, 60),
        )
        .unwrap();
        let commits: Vec<_> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<_> = commits.iter().collect();
        return repo
            .commit(
                Some(reference),
                &author,
                &author,
                "test",
                &tree,
                &links,
            )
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
    fn remote_keeps_the_fetch_head_of_the_user() {
        let TestRemote { clone, dir, .. } = repositories();
        let file = clone.path().join("FETCH_HEAD");
        fs::write(&file, "the fetch of the user").unwrap();
        let project = ProjectPath::new(dir.path().join("clone"));
        remote(&project, &remote_name(ORIGIN)).unwrap();
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            "the fetch of the user"
        );
    }

    #[test]
    fn remote_keeps_the_tags_of_a_submodule() {
        let TestRemote {
            clone: repo,
            dir,
            server,
        } = repositories();
        let url = server.path().to_str().unwrap();
        let mut link = repo.submodule(url, Path::new("lib"), true).unwrap();
        let lib = link.open().unwrap();
        commit(&lib, "HEAD", &[]);
        link.add_finalize().unwrap();
        let draft = commit(&lib, "refs/tags/draft", &[]);
        // git goes into each submodule, also without a new commit
        let mut config = repo.config().unwrap();
        config.set_bool("fetch.recurseSubmodules", true).unwrap();
        remote(
            &ProjectPath::new(dir.path().join("clone")),
            &remote_name(ORIGIN),
        )
        .unwrap();
        assert_eq!(
            lib.refname_to_id("refs/tags/draft").unwrap(),
            draft
        );
    }

    #[test]
    fn remote_makes_the_local_tags_the_ones_of_origin() {
        const NOTES: &str = "+refs/notes/*:refs/notes/*";
        // The user can also have the tags in the config
        let configs: [&[&str]; 3] = [
            &[],
            &["+refs/tags/*:refs/tags/*"],
            &[NOTES],
        ];
        for config in configs {
            let TestRemote {
                clone: repo,
                dir,
                server,
            } = repositories();
            for spec in config {
                repo.remote_add_fetch(ORIGIN, spec).unwrap();
            }
            let root = server.refname_to_id(MAIN).unwrap();
            let next = commit(&server, MAIN, &[root]);
            for (tag, at) in [
                ("refs/tags/v1", root),
                ("refs/tags/v2", next),
            ] {
                server.reference(tag, at, false, "test").unwrap();
            }
            let project = ProjectPath::new(dir.path().join("clone"));
            let fetched = || return remote(&project, &remote_name(ORIGIN)).unwrap().tags;
            assert_eq!(fetched(), 2);
            let moved = commit(&repo, "refs/tags/draft", &[]);
            repo.reference("refs/tags/v1", moved, true, "test").unwrap();
            server.find_reference("refs/tags/v2").unwrap().delete().unwrap();
            fetched();
            assert_eq!(
                repo.refname_to_id("refs/tags/v1").unwrap(),
                root,
                "{config:?}"
            );
            // With a refspec for an other kind, git would also delete the local notes
            let is_pruned = !config.contains(&NOTES);
            for tag in ["refs/tags/v2", "refs/tags/draft"] {
                assert_eq!(
                    repo.find_reference(tag).is_err(),
                    is_pruned,
                    "{tag} {config:?}"
                );
            }
        }
    }

    #[test]
    fn remote_refuses_a_mirror_and_an_unknown_name() {
        let TestRemote { clone: repo, dir, .. } = repositories();
        let project = dir.path().join("clone");
        repo.remote_add_fetch(ORIGIN, "+refs/*:refs/*").unwrap();
        let mirror = remote(
            &ProjectPath::new(&project),
            &remote_name(ORIGIN),
        )
        .unwrap_err();
        assert!(
            matches!(mirror, Refusal::Mirror),
            "{mirror}"
        );
        repo.remote_delete(ORIGIN).unwrap();
        let none = remote(
            &ProjectPath::new(&project),
            &remote_name(ORIGIN),
        )
        .unwrap_err();
        assert!(
            matches!(&none, Refusal::Unknown(name) if name == ORIGIN),
            "{none}"
        );
        let empty = all(&ProjectPath::new(&project)).unwrap_err();
        assert!(
            matches!(empty, Refusal::NoRemote),
            "{empty}"
        );
    }

    #[test]
    fn remote_takes_the_tags_of_an_other_remote_only_without_origin() {
        let TestRemote {
            clone: repo,
            dir,
            server,
        } = repositories();
        let project = ProjectPath::new(dir.path().join("clone"));
        let root = server.refname_to_id(MAIN).unwrap();
        server.reference("refs/tags/v1", root, false, "test").unwrap();
        repo.remote("fork", server.path().to_str().unwrap()).unwrap();
        commit(&repo, "refs/tags/draft", &[]);
        let fork = || return remote(&project, &remote_name("fork")).unwrap().tags;
        assert_eq!(fork(), 0);
        repo.remote_delete(ORIGIN).unwrap();
        repo.find_reference("refs/remotes/fork/main").unwrap().delete().unwrap();
        assert_eq!(fork(), 1);
        repo.find_reference("refs/tags/draft").unwrap();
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
            remote(
                &ProjectPath::new(&project),
                &remote_name(ORIGIN)
            )
            .unwrap()
            .branches,
            2,
            "main and feature are new"
        );
        assert_eq!(
            remote(
                &ProjectPath::new(&project),
                &remote_name(ORIGIN)
            )
            .unwrap()
            .branches,
            0,
            "nothing new"
        );
        repo.reference(FEATURE, root, false, "test").unwrap();
        let next = commit(&server, MAIN, &[root]);
        server.find_reference(FEATURE).unwrap().delete().unwrap();
        assert_eq!(
            remote(
                &ProjectPath::new(&project),
                &remote_name(ORIGIN)
            )
            .unwrap()
            .branches,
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
