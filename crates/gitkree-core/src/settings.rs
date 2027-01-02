//! Reads and writes the settings of the branches and of the remote `origin`.
//! A setting changes no commit and no file of a worktree, and it never uses the network.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::fs;

use git2::Branch;
use git2::BranchType;
use git2::Config;
use git2::ConfigLevel;
use git2::ErrorCode;
use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::names::InvalidName;
use crate::names::LOCAL_PREFIX;
use crate::names::RemoteName;
use crate::names::RemoteUrl;
use crate::names::Upstream;
use crate::paths::GitFolder;
use crate::paths::ProjectPath;
use crate::pull_request;
use crate::pull_request::GitHubRepository;
use crate::push;

/// The name that git gives to the remote of an upstream that is a local branch.
const LOCAL_REMOTE: &str = ".";
/// The remote whose URL the user can change.
const ORIGIN: &str = "origin";
/// The key of the URL of `origin` in the config.
const ORIGIN_URL: &str = "remote.origin.url";

/// A setting to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A new local branch, at a commit. No worktree changes.
    Create { at: Oid, name: BranchName },
    /// The new URL of `origin`. The remote is created when it does not exist.
    Origin(RemoteUrl),
    /// The new name of a local branch.
    Rename { from: BranchName, to: BranchName },
    /// The new upstream of a local branch, such as `origin/main`, or none.
    Upstream {
        branch: BranchName,
        upstream: Option<Upstream>,
    },
}

/// Where the upstream of a local branch is.
pub(crate) enum UpstreamRemote {
    /// The upstream is a local branch.
    Local,
    Remote(RemoteName),
    /// A text of the config that is not the name of a remote, such as a URL.
    Unknown(String),
}

/// Why a setting is not written.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// A rebase or a bisect writes the branch when it ends: the old name would come back.
    #[error("a rebase or a bisect of {0} is in progress: finish it first")]
    InProgress(BranchName),
    #[error("\"{0}\" is not a valid branch name")]
    InvalidName(String),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("no remote has the branch {0}: write it as origin/<branch>, and add the remote first")]
    UnknownRemote(Upstream),
}

/// The settings that the UI shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// The repository of `origin`, when it is on GitHub.
    pub github: Option<GitHubRepository>,
    /// The default branch of each remote, and the usual names of a main branch.
    pub main_branches: Vec<BranchName>,
    /// The text that the config has for the URL of `origin`. It can be a wrong URL.
    pub origin: Option<String>,
    /// The names of the remotes, such as `origin`. A name can have a `/`.
    pub remotes: Vec<RemoteName>,
    /// local branch -> its upstream, such as `origin/main`. The upstream can be missing.
    pub upstreams: HashMap<BranchName, Upstream>,
}

impl Settings {
    /// The remote that has the tags: `origin`. None in a project without it: its tags are only local.
    #[must_use = "it only reads a value"]
    pub fn tags_remote(&self) -> Option<&RemoteName> {
        return self.remotes.iter().find(|remote| return remote.is_origin());
    }
}

/// The remote and the branch of a name such as `origin/feat/x`.
pub(crate) struct UpstreamName<'name> {
    /// The user can write a name that is not valid.
    pub branch: &'name str,
    pub remote: RemoteName,
}

/// A variable of the config of a branch: `merge` for the key `branch.main.merge`.
struct BranchVariable {
    name: String,
    value: String,
}

struct ConfigEntry<'text> {
    key: &'text str,
    value: &'text str,
}

/// Writes a setting of the repository of `project`.
///
/// # Errors
/// When the setting is not valid, or when the new name exists. Nothing changes then.
/// An error of the disk can stop a write halfway.
pub fn apply(
    project: &ProjectPath,
    change: &Change,
) -> Result<(), WriteError> {
    let repo = git::open_main(project).or_error()?;
    match change {
        Change::Create { at, name } => return create(&repo, name, *at),
        Change::Origin(url) => return set_origin(&repo, url),
        Change::Rename { from, to } => return rename(&repo, from, to),
        Change::Upstream { branch, upstream } => {
            return set_upstream(&repo, branch, upstream.as_ref());
        }
    }
}

/// True when a rebase or a bisect of the branch is not finished, in one of the worktrees.
pub(crate) fn is_in_progress(
    repo: &Repository,
    branch: &BranchName,
) -> bool {
    let full = branch.full();
    let mut folders = linked_folders(repo)
        .into_iter()
        .chain([GitFolder::new(repo.commondir())]);
    return folders.any(|folder: GitFolder| {
        return [
            "rebase-merge/head-name",
            "rebase-apply/head-name",
            "BISECT_START",
        ]
        .iter()
        .filter_map(|file| return fs::read_to_string(folder.as_path().join(file)).ok())
        .any(|text| return text.trim() == full.as_str() || text.trim() == branch.as_str());
    });
}

/// Divides a name such as `origin/feat/x`. The name of a remote can have a `/`: the longest one wins.
pub(crate) fn parse_upstream<'name>(
    repo: &Repository,
    name: &'name str,
) -> Option<UpstreamName<'name>> {
    let remotes = repo.remotes().ok().or_none()?;
    return remotes
        .iter()
        .flatten()
        .filter_map(|text| return RemoteName::new(text).ok())
        .filter_map(|remote| {
            let branch = name
                .strip_prefix(remote.as_str())
                .and_then(|rest| return rest.strip_prefix('/'))
                .or_none()?;
            return Some(UpstreamName { branch, remote });
        })
        .max_by_key(|found| return found.remote.as_str().len());
}

/// Reads the settings. A config that cannot be read gives none.
pub(crate) fn read(repo: &Repository) -> Settings {
    return read_config(repo).unwrap_or_default();
}

/// The remote of the upstream of a local branch. None without an upstream.
pub(crate) fn upstream_remote(
    repo: &Repository,
    branch: &BranchName,
) -> Option<UpstreamRemote> {
    let name = repo.branch_upstream_remote(branch.full().as_str()).ok().or_none()?;
    let text = name.as_str().ok().or_none()?;
    if text == LOCAL_REMOTE {
        return Some(UpstreamRemote::Local);
    }
    return Some(RemoteName::new(text).map_or_else(
        |InvalidName(unknown)| return UpstreamRemote::Unknown(unknown),
        UpstreamRemote::Remote,
    ));
}

/// Creates a local branch at a commit. A branch with this name stays as it is.
fn create(
    repo: &Repository,
    name: &BranchName,
    at: Oid,
) -> Result<(), WriteError> {
    if !Branch::name_is_valid(name.as_str()).unwrap_or(false) {
        return Err(WriteError::InvalidName(
            name.to_string(),
        ));
    }
    let commit = repo.find_commit(at).map_err(WriteError::Git).or_error()?;
    return repo
        .branch(name.as_str(), &commit, false)
        .map(drop)
        .map_err(WriteError::Git);
}

fn find_local<'repo>(
    repo: &'repo Repository,
    name: &BranchName,
) -> Result<Branch<'repo>, WriteError> {
    return repo
        .find_branch(name.as_str(), BranchType::Local)
        .map_err(WriteError::Git);
}

/// The git folders of the linked worktrees, also of the ones whose own folder is missing.
fn linked_folders(repo: &Repository) -> Vec<GitFolder> {
    return fs::read_dir(repo.commondir().join("worktrees"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| return GitFolder::new(entry.path()))
        .collect();
}

/// The config file of the repository, not the one of the user or of a worktree.
fn local_config(repo: &Repository) -> Result<Config, git2::Error> {
    let config = repo.config().or_error()?;
    return config.open_level(ConfigLevel::Local);
}

/// Moves HEAD to the new name in the worktrees whose folder is missing, for example on a disk that
/// is not mounted. libgit2 skips them.
fn move_missing_worktrees(
    repo: &Repository,
    from: &BranchName,
    to: &BranchName,
) -> Result<(), git2::Error> {
    let old = format!("ref: {}", from.full());
    for folder in linked_folders(repo) {
        let has_old = fs::read_to_string(folder.as_path().join("HEAD")).is_ok_and(|head| return head.trim_end() == old);
        if has_old {
            let linked = Repository::open(folder.as_path()).or_error()?;
            linked
                .reference_symbolic(
                    "HEAD",
                    to.full().as_str(),
                    true,
                    "rename",
                )
                .or_error()?;
        }
    }
    return Ok(());
}

/// Moves the config of a branch to its new name. `Branch::rename` of libgit2 also moves the config of
/// the branches that start with the old name and a dot, such as `v1.2` for `v1`.
fn move_section(
    repo: &Repository,
    from: &BranchName,
    to: &BranchName,
) -> Result<(), git2::Error> {
    let mut config = local_config(repo).or_error()?;
    let old = format!("branch.{from}.");
    let mut values: Vec<BranchVariable> = Vec::new();
    config
        .entries(Some(r"^branch\."))
        .or_error()?
        .for_each(|entry| {
            let variable = entry
                .name()
                .ok()
                .and_then(|key| return key.strip_prefix(&old))
                .filter(|variable| return !variable.contains('.'));
            match variable.zip(entry.value().ok()) {
                None => {}
                Some((name, value)) => values.push(BranchVariable {
                    name: name.to_owned(),
                    value: value.to_owned(),
                }),
            }
        })
        .or_error()?;
    for BranchVariable { name, value } in &values {
        // This pattern adds a value: a variable can have more than one
        config
            .set_multivar(
                &format!("branch.{to}.{name}"),
                "^$",
                value,
            )
            .or_error()?;
    }
    let variables: BTreeSet<String> = values.into_iter().map(|variable| return variable.name).collect();
    for variable in variables {
        config.remove_multivar(&format!("{old}{variable}"), ".*").or_error()?;
    }
    return Ok(());
}

fn read_config(repo: &Repository) -> Result<Settings, git2::Error> {
    let mut live = repo.config().or_error()?;
    let config = live.snapshot().or_error()?;
    let names = repo.remotes().or_error()?;
    let mut remotes: HashMap<String, String> = HashMap::new();
    let mut merges: HashMap<String, String> = HashMap::new();
    config
        .entries(Some(r"^branch\..*\.(remote|merge)$"))
        .or_error()?
        .for_each(|entry| {
            let found = entry
                .name()
                .ok()
                .and_then(|key| return key.strip_prefix("branch."))
                .and_then(|rest| return rest.rsplit_once('.'))
                .zip(entry.value().ok());
            match found {
                None => {}
                Some(((branch, "merge"), value)) => {
                    merges.insert(branch.to_owned(), value.to_owned());
                }
                Some(((branch, _), value)) => {
                    remotes.insert(branch.to_owned(), value.to_owned());
                }
            }
        })
        .or_error()?;
    let upstreams = merges
        .into_iter()
        .filter_map(|(branch, merge)| {
            let name = merge.strip_prefix(LOCAL_PREFIX).or_none()?;
            let upstream = match remotes.get(&branch).or_none()?.as_str() {
                // The upstream is another local branch
                LOCAL_REMOTE => name.to_owned(),
                remote => format!("{remote}/{name}"),
            };
            return Some((
                BranchName::new(&branch).ok().or_none()?,
                Upstream::new(upstream),
            ));
        })
        .collect();
    return Ok(Settings {
        github: pull_request::github(repo),
        main_branches: push::main_branches(repo),
        origin: config.get_string(ORIGIN_URL).ok(),
        remotes: names
            .iter()
            .flatten()
            .filter_map(|name| return RemoteName::new(name).ok())
            .collect(),
        upstreams,
    });
}

/// Renames a local branch, as `git branch -m` does: the worktrees that have it and its upstream
/// follow.
fn rename(
    repo: &Repository,
    from: &BranchName,
    to: &BranchName,
) -> Result<(), WriteError> {
    if !Branch::name_is_valid(to.as_str()).unwrap_or(false) {
        return Err(WriteError::InvalidName(to.to_string()));
    }
    let mut branch = find_local(repo, from).or_error()?.into_reference();
    if is_in_progress(repo, from) {
        return Err(WriteError::InProgress(from.clone()));
    }
    let tip = branch.target();
    let renamed = branch
        .rename(
            to.full().as_str(),
            false,
            &format!("branch: renamed {from} to {to}"),
        )
        .map(drop);
    if renamed.is_err() {
        restore(repo, from, to, tip).map_err(WriteError::Git).or_error()?;
    }
    renamed.map_err(WriteError::Git).or_error()?;
    move_missing_worktrees(repo, from, to)
        .map_err(WriteError::Git)
        .or_error()?;
    return move_section(repo, from, to).map_err(WriteError::Git);
}

/// Creates a branch again after a rename that failed. libgit2 deletes the old ref before it writes
/// the new one, so the two can be missing.
fn restore(
    repo: &Repository,
    from: &BranchName,
    to: &BranchName,
    tip: Option<Oid>,
) -> Result<(), git2::Error> {
    let is_there = [from, to]
        .into_iter()
        .any(|name| return repo.find_branch(name.as_str(), BranchType::Local).is_ok());
    match tip {
        Some(oid) if !is_there => {
            return repo
                .reference(
                    from.full().as_str(),
                    oid,
                    false,
                    "branch: restored",
                )
                .map(drop);
        }
        None | Some(_) => return Ok(()),
    }
}

/// Changes the URL of `origin`, or creates this remote.
fn set_origin(
    repo: &Repository,
    url: &RemoteUrl,
) -> Result<(), WriteError> {
    match repo.find_remote(ORIGIN) {
        Err(error) if error.code() == ErrorCode::NotFound => {
            return repo.remote(ORIGIN, url.as_str()).map(drop).map_err(WriteError::Git);
        }
        Err(error) => return Err(WriteError::Git(error)),
        Ok(_) => {
            return write_local(
                repo,
                &[ConfigEntry {
                    key: ORIGIN_URL,
                    value: url.as_str(),
                }],
            );
        }
    }
}

/// Sets the upstream of a local branch, or removes it. The upstream can be a remote branch that does
/// not exist yet: the first `git push` creates it.
fn set_upstream(
    repo: &Repository,
    name: &BranchName,
    upstream: Option<&Upstream>,
) -> Result<(), WriteError> {
    let mut branch = find_local(repo, name).or_error()?;
    let wanted = match upstream {
        // libgit2 refuses to remove an upstream that is not there
        None if !read(repo).upstreams.contains_key(name) => return Ok(()),
        None => return branch.set_upstream(None).map_err(WriteError::Git),
        Some(wanted) => wanted,
    };
    let exists = [BranchType::Local, BranchType::Remote]
        .into_iter()
        .any(|kind| return repo.find_branch(wanted.as_str(), kind).is_ok());
    if exists && wanted.as_str() != name.as_str() {
        return branch.set_upstream(Some(wanted.as_str())).map_err(WriteError::Git);
    }
    let UpstreamName {
        branch: remote_branch,
        remote,
    } = parse_upstream(repo, wanted.as_str())
        .ok_or_else(|| return WriteError::UnknownRemote(wanted.clone()))
        .or_error()?;
    let remote_branch = BranchName::new(remote_branch)
        .ok()
        .filter(|found| return Branch::name_is_valid(found.as_str()).unwrap_or(false))
        .ok_or_else(|| return WriteError::InvalidName(remote_branch.to_owned()))
        .or_error()?;
    return write_local(
        repo,
        &[
            ConfigEntry {
                key: &format!("branch.{name}.remote"),
                value: remote.as_str(),
            },
            ConfigEntry {
                key: &format!("branch.{name}.merge"),
                value: remote_branch.full().as_str(),
            },
        ],
    );
}

/// Writes keys in the config file of the repository.
fn write_local(
    repo: &Repository,
    entries: &[ConfigEntry<'_>],
) -> Result<(), WriteError> {
    let mut config = local_config(repo).map_err(WriteError::Git).or_error()?;
    for ConfigEntry { key, value } in entries {
        config.set_str(key, value).map_err(WriteError::Git).or_error()?;
    }
    return Ok(());
}

#[cfg(test)]
mod tests {
    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestRepository;
    use crate::fixture::branch_name;
    use crate::fixture::remote_name;

    const URL: &str = "git@example.invalid:me/repo.git";

    #[test]
    fn a_branch_in_a_rebase_is_not_renamed() {
        let TestRepository { dir, repo } = repository();
        let folder = repo.path().join("rebase-merge");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("head-name"),
            "refs/heads/feature\n",
        )
        .unwrap();
        let error = apply(
            &ProjectPath::new(dir.path()),
            &to_name("feature", "new"),
        )
        .unwrap_err();
        assert!(
            matches!(error, WriteError::InProgress(_)),
            "{error}"
        );
        apply(
            &ProjectPath::new(dir.path()),
            &to_name("main", "trunk"),
        )
        .unwrap();
    }

    #[test]
    fn a_branch_is_created_at_a_commit_and_never_moves_one() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id("refs/heads/main").unwrap();
        let person = Signature::now("Test", "test@example.invalid").unwrap();
        let tree = repo.find_commit(root).unwrap().tree().unwrap();
        let next = repo
            .commit(
                Some("HEAD"),
                &person,
                &person,
                "next",
                &tree,
                &[&repo.find_commit(root).unwrap()],
            )
            .unwrap();
        let create = |name: &str| {
            let change = Change::Create {
                at: root,
                name: branch_name(name),
            };
            return apply(&ProjectPath::new(dir.path()), &change);
        };
        create("fix/old").unwrap();
        assert_eq!(
            repo.refname_to_id("refs/heads/fix/old").unwrap(),
            root
        );
        let exists = create("main").unwrap_err();
        assert!(
            matches!(exists, WriteError::Git(_)),
            "{exists}"
        );
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            next
        );
        let invalid = create("-x").unwrap_err();
        assert!(
            matches!(invalid, WriteError::InvalidName(_)),
            "{invalid}"
        );
        let missing = Change::Create {
            at: Oid::from_bytes(&[7; 20]).unwrap(),
            name: branch_name("lost"),
        };
        let lost = apply(&ProjectPath::new(dir.path()), &missing).unwrap_err();
        assert!(
            matches!(lost, WriteError::Git(_)),
            "{lost}"
        );
    }

    #[test]
    fn a_name_that_exists_or_is_not_valid_is_refused() {
        let TestRepository { dir, repo } = repository();
        for name in ["-x", "HEAD"] {
            let error = apply(
                &ProjectPath::new(dir.path()),
                &to_name("feature", name),
            )
            .unwrap_err();
            assert!(
                matches!(error, WriteError::InvalidName(_)),
                "{name}"
            );
        }
        let error = apply(
            &ProjectPath::new(dir.path()),
            &to_name("feature", "main"),
        )
        .unwrap_err();
        assert!(
            matches!(error, WriteError::Git(_)),
            "{error}"
        );
        repo.find_branch("feature", BranchType::Local).unwrap();
    }

    #[test]
    fn a_rename_goes_to_a_folder_with_the_old_name_and_back() {
        let TestRepository { dir, repo } = repository();
        for (from, to) in [
            ("feature", "feature/x"),
            ("feature/x", "feature"),
        ] {
            apply(
                &ProjectPath::new(dir.path()),
                &to_name(from, to),
            )
            .unwrap();
            repo.find_branch(to, BranchType::Local).unwrap();
        }
    }

    #[test]
    fn a_rename_keeps_the_config_of_a_branch_with_the_same_start() {
        let TestRepository { dir, repo } = repository();
        apply(
            &ProjectPath::new(dir.path()),
            &Change::Origin(RemoteUrl::new(URL).unwrap()),
        )
        .unwrap();
        let tip = repo.head().unwrap().peel_to_commit().unwrap();
        for branch in ["v1", "v1.2"] {
            repo.branch(branch, &tip, false).unwrap();
            let upstream = format!("origin/{branch}");
            apply(
                &ProjectPath::new(dir.path()),
                &to_upstream(branch, Some(&upstream)),
            )
            .unwrap();
        }
        let mut config = repo.config().unwrap();
        for value in ["one", "two"] {
            config.set_multivar("branch.v1.note", "^$", value).unwrap();
        }
        apply(
            &ProjectPath::new(dir.path()),
            &to_name("v1", "old"),
        )
        .unwrap();
        let expected = [
            ("old", "origin/v1"),
            ("v1.2", "origin/v1.2"),
        ]
        .map(|(branch, upstream)| {
            return (
                branch_name(branch),
                Upstream::new(upstream),
            );
        });
        assert_eq!(
            read(&repo).upstreams,
            HashMap::from(expected)
        );
        let mut notes = Vec::new();
        config
            .multivar("branch.old.note", None)
            .unwrap()
            .for_each(|entry| notes.push(entry.value().unwrap().to_owned()))
            .unwrap();
        assert_eq!(notes, ["one", "two"]);
    }

    #[test]
    fn a_rename_keeps_the_upstream_and_the_worktrees() {
        let TestRepository { dir, repo } = repository();
        apply(
            &ProjectPath::new(dir.path()),
            &Change::Origin(RemoteUrl::new(URL).unwrap()),
        )
        .unwrap();
        for branch in ["main", "feature"] {
            let upstream = format!("origin/{branch}");
            apply(
                &ProjectPath::new(dir.path()),
                &to_upstream(branch, Some(&upstream)),
            )
            .unwrap();
        }
        let folder = dir.path().join("linked");
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        repo.worktree(
            "linked",
            &folder,
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        apply(
            &ProjectPath::new(dir.path()),
            &to_name("main", "trunk"),
        )
        .unwrap();
        apply(
            &ProjectPath::new(dir.path()),
            &to_name("feature", "feat/new"),
        )
        .unwrap();
        assert_eq!(head(&repo), "refs/heads/trunk");
        let linked = Repository::open(&folder).unwrap();
        assert_eq!(head(&linked), "refs/heads/feat/new");
        let expected = [
            ("trunk", "origin/main"),
            ("feat/new", "origin/feature"),
        ]
        .map(|(branch, upstream)| {
            return (
                branch_name(branch),
                Upstream::new(upstream),
            );
        });
        assert_eq!(
            read(&repo).upstreams,
            HashMap::from(expected)
        );
    }

    #[test]
    fn a_rename_moves_a_worktree_without_its_folder() {
        let TestRepository { dir, repo } = repository();
        let [folder, hidden] = ["linked", "hidden"].map(|name| return dir.path().join(name));
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        repo.worktree(
            "linked",
            &folder,
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        fs::rename(&folder, &hidden).unwrap();
        apply(
            &ProjectPath::new(dir.path()),
            &to_name("feature", "new"),
        )
        .unwrap();
        fs::rename(&hidden, &folder).unwrap();
        let linked = Repository::open(&folder).unwrap();
        assert_eq!(head(&linked), "refs/heads/new");
    }

    #[test]
    fn a_rename_that_fails_keeps_the_branch() {
        let TestRepository { dir, repo } = repository();
        let all_logs = repo.path().join("logs/refs/heads");
        fs::remove_file(all_logs.join("feature")).unwrap();
        let logs = all_logs.join("old");
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("y"), "a log that is left").unwrap();
        let tip = repo.refname_to_id("refs/heads/feature").unwrap();
        let error = apply(
            &ProjectPath::new(dir.path()),
            &to_name("feature", "old"),
        )
        .unwrap_err();
        assert!(
            matches!(error, WriteError::Git(_)),
            "{error}"
        );
        assert_eq!(
            repo.refname_to_id("refs/heads/feature").unwrap(),
            tip
        );
    }

    #[test]
    fn an_upstream_can_be_missing_and_can_be_removed() {
        let TestRepository { dir, repo } = repository();
        let missing = to_upstream("feature", Some("origin/feat/x"));
        let error = apply(&ProjectPath::new(dir.path()), &missing).unwrap_err();
        assert!(
            matches!(error, WriteError::UnknownRemote(_)),
            "{error}"
        );
        apply(
            &ProjectPath::new(dir.path()),
            &Change::Origin(RemoteUrl::new(URL).unwrap()),
        )
        .unwrap();
        apply(&ProjectPath::new(dir.path()), &missing).unwrap();
        let config = repo.config().unwrap();
        let value = |key: &str| return config.get_string(key).unwrap();
        assert_eq!(value("branch.feature.remote"), "origin");
        assert_eq!(
            value("branch.feature.merge"),
            "refs/heads/feat/x"
        );
        for _ in 0..2_u8 {
            apply(
                &ProjectPath::new(dir.path()),
                &to_upstream("feature", None),
            )
            .unwrap();
            assert_eq!(read(&repo).upstreams, HashMap::new());
        }
        let own = to_upstream("feature", Some("feature"));
        let itself = apply(&ProjectPath::new(dir.path()), &own).unwrap_err();
        assert!(
            matches!(itself, WriteError::UnknownRemote(_)),
            "{itself}"
        );
    }

    #[test]
    fn an_upstream_that_exists_is_read_with_its_name() {
        let TestRepository { dir, repo } = repository();
        apply(
            &ProjectPath::new(dir.path()),
            &Change::Origin(RemoteUrl::new(URL).unwrap()),
        )
        .unwrap();
        let tip = repo.head().unwrap().target().unwrap();
        repo.reference(
            "refs/remotes/origin/feature",
            tip,
            false,
            "test",
        )
        .unwrap();
        for upstream in ["origin/feature", "main"] {
            apply(
                &ProjectPath::new(dir.path()),
                &to_upstream("feature", Some(upstream)),
            )
            .unwrap();
            let found = read(&repo).upstreams.remove(&branch_name("feature"));
            assert_eq!(found, Some(Upstream::new(upstream)));
        }
    }

    fn head(repo: &Repository) -> String {
        return repo.head().unwrap().name().unwrap().to_owned();
    }

    #[test]
    fn origin_is_created_then_changed() {
        let TestRepository { dir, repo } = repository();
        assert_eq!(read(&repo).origin, None);
        repo.remote(
            "team/shop",
            "https://example.invalid/shop.git",
        )
        .unwrap();
        assert_eq!(
            read(&repo).remotes,
            [remote_name("team/shop")]
        );
        for url in [URL, "https://example.invalid/new.git"] {
            apply(
                &ProjectPath::new(dir.path()),
                &Change::Origin(RemoteUrl::new(url).unwrap()),
            )
            .unwrap();
            assert_eq!(read(&repo).origin.as_deref(), Some(url));
        }
        let remote = repo.find_remote(ORIGIN).unwrap();
        assert_eq!(
            remote.refspecs().count(),
            1,
            "git fetch needs it"
        );
    }

    /// A repository with a commit, on `main`, and a branch `feature`.
    fn repository() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        {
            let person = Signature::now("Test", "test@example.invalid").unwrap();
            let tree = repo
                .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
                .unwrap();
            let oid = repo
                .commit(
                    Some("HEAD"),
                    &person,
                    &person,
                    "root",
                    &tree,
                    &[],
                )
                .unwrap();
            repo.branch(
                "feature",
                &repo.find_commit(oid).unwrap(),
                false,
            )
            .unwrap();
        }
        return TestRepository { dir, repo };
    }

    fn to_name(
        from: &str,
        to: &str,
    ) -> Change {
        return Change::Rename {
            from: branch_name(from),
            to: branch_name(to),
        };
    }

    fn to_upstream(
        branch: &str,
        upstream: Option<&str>,
    ) -> Change {
        return Change::Upstream {
            branch: branch_name(branch),
            upstream: upstream.map(Upstream::new),
        };
    }
}
