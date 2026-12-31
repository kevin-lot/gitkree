//! Pushes a local branch to its upstream, with the `git` program. A branch whose pushed commits
//! were written again needs a force push, which the user confirms.

use git2::ErrorCode;
use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::git_program;
use crate::git_program::RunError;
use crate::names::BranchName;
use crate::names::LOCAL_PREFIX;
use crate::names::RefName;
use crate::names::RemoteName;
use crate::paths::ProjectPath;
use crate::settings;
use crate::settings::UpstreamRemote;

/// Why a push is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// What `git`, the hooks and the server wrote.
    #[error("{0}")]
    Failed(String),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("a rebase or a bisect of the branch is in progress")]
    InProgress,
    #[error("its upstream is a local branch: there is no server to push to")]
    LocalUpstream,
    #[error("gitkree never replaces the commits of the main branch")]
    MainBranch,
    #[error("a branch moved after the confirmation: start again")]
    Moved,
    #[error("the branch has no upstream, or the server does not have it any more")]
    NoUpstream,
    #[error(transparent)]
    Open(#[from] OpenError),
    /// As the mode `simple` of git: a push to a branch with an other name is often a mistake.
    #[error("its upstream has an other name, {0}: push it with git")]
    OtherName(String),
    #[error("its upstream has commits that the branch does not have: pull first")]
    PullFirst,
    #[error("the server has commits that gitkree does not know: fetch, then try again")]
    Rejected,
    #[error(transparent)]
    Run(#[from] RunError),
}

/// What a force push replaces on the remote. The user confirms it, then [`force`] refuses to do something
/// different.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForcePlan {
    pub branch: BranchName,
    /// The number of the commits that the remote gets.
    pub commits: usize,
    /// The number of the commits that the branch of the remote loses.
    pub lost: usize,
    /// The last commit of the branch of the remote, before the push.
    pub old: Oid,
    /// The remote of the upstream, such as `origin`.
    pub remote: RemoteName,
    /// The last commit of the branch.
    pub tip: Oid,
}

/// A local branch and its upstream.
struct Target {
    ahead: usize,
    behind: usize,
    /// The last commit of the upstream, as the last fetch or push saw it.
    old: Oid,
    /// The remote of the upstream.
    remote: RemoteName,
    tip: Oid,
}

/// Pushes a local branch to its upstream, and gives the number of the pushed commits.
///
/// # Errors
/// When the upstream has commits that the branch does not have, or when the server refuses.
pub fn branch(
    project: &ProjectPath,
    branch: &BranchName,
) -> Result<usize, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let target = target(&repo, branch).or_error()?;
    if target.behind > 0 {
        return Err(Refusal::PullFirst);
    }
    if target.ahead == 0 {
        return Ok(0);
    }
    // The commit and not the branch: the branch can get an other one during the push
    run(
        &repo,
        &target.remote,
        branch,
        &[],
        &target.tip.to_string(),
    )
    .or_error()?;
    return Ok(target.ahead);
}

/// Does the force push that the user confirmed.
/// The server refuses it when its branch moved since the last fetch.
///
/// # Errors
/// When a branch moved after the plan, or for a reason of [`plan`] or of [`branch`].
pub fn force(
    project: &ProjectPath,
    confirmed: &ForcePlan,
) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    let branch = &confirmed.branch;
    if make_plan(&repo, branch).or_error()? != *confirmed {
        return Err(Refusal::Moved);
    }
    let lease = lease(branch, confirmed.old);
    return run(
        &repo,
        &confirmed.remote,
        branch,
        &[&lease],
        &confirmed.tip.to_string(),
    );
}

/// True for the default branch of any remote, and for the usual names of a main branch.
pub(crate) fn is_main(
    repo: &Repository,
    branch: &BranchName,
) -> bool {
    return main_branches(repo).contains(branch);
}

/// True when the branch had the last commit of its upstream, and lost it: a rebase or a reset wrote its
/// pushed commits again. False for the main branch, which never gets a force push.
pub(crate) fn is_rewritten(
    repo: &Repository,
    branch: &BranchName,
) -> bool {
    return target(repo, branch).is_ok_and(|found| {
        return found.ahead > 0 && found.behind > 0 && had_commit(repo, branch, found.old);
    }) && !is_main(repo, branch);
}

/// The option that makes the server refuse the push when its branch is not at the commit `old` any more.
pub(crate) fn lease(
    branch: &BranchName,
    old: Oid,
) -> String {
    return format!(
        "--force-with-lease={}:{old}",
        branch.full()
    );
}

/// The default branch of each remote, and the usual names of a main branch. A remote that was added later does
/// not tell its default branch: the one of `origin` also protects the branch of a fork.
pub(crate) fn main_branches(repo: &Repository) -> Vec<BranchName> {
    let names = repo.remotes();
    let defaults = names.iter().flatten().flatten().filter_map(|text| {
        let remote = RemoteName::new(text).ok().or_none()?;
        return remote_default(repo, &remote);
    });
    let usual = git::MAIN_NAMES
        .iter()
        .filter_map(|name| return BranchName::new(name).ok());
    return defaults.chain(usual).collect();
}

/// Tells what the force push of a local branch replaces.
///
/// # Errors
/// When it is the main branch, or when its upstream has a commit that the branch never had.
pub fn plan(
    project: &ProjectPath,
    branch: &BranchName,
) -> Result<ForcePlan, Refusal> {
    let repo = git::open_main(project).or_error()?;
    return make_plan(&repo, branch);
}

/// Pushes a commit to a branch of a remote, and waits for the end. An empty `source` deletes the branch.
/// It runs in the worktree of the branch: the hook `pre-push` can test its files.
pub(crate) fn run(
    repo: &Repository,
    remote: &RemoteName,
    branch: &BranchName,
    options: &[&str],
    source: &str,
) -> Result<(), Refusal> {
    let linked = linked_worktree(repo, branch);
    let spec = format!("{source}:{}", branch.full());
    return send(
        linked.as_ref().unwrap_or(repo),
        remote,
        options,
        &spec,
    );
}

/// Pushes a refspec to a remote, and waits for the end.
pub(crate) fn send(
    repo: &Repository,
    remote: &RemoteName,
    options: &[&str],
    spec: &str,
) -> Result<(), Refusal> {
    let mut command = git_program::network_command(repo);
    command
        .args(["push", "--quiet"])
        .args(options)
        // The name cannot be read as an option
        .args(["--", remote.as_str(), spec]);
    let ended = git_program::run(&mut command).or_error()?;
    if ended.is_success {
        return Ok(());
    }
    // git refuses with "[rejected]", and the server with "[remote rejected]": a fetch does not help then
    if ended.messages.contains("! [rejected]") {
        return Err(Refusal::Rejected);
    }
    return Err(Refusal::Failed(
        git_program::error_text(
            &ended.messages,
            "git push failed, without a message",
        ),
    ));
}

/// True when the reflog of the branch has the commit.
fn had_commit(
    repo: &Repository,
    branch: &BranchName,
    commit: Oid,
) -> bool {
    return repo.reflog(branch.full().as_str()).is_ok_and(|log| {
        return log
            .iter()
            .any(|entry| return entry.id_new() == commit || entry.id_old() == commit);
    });
}

/// The linked worktree of the branch. None for the main worktree, or when its folder is missing.
fn linked_worktree(
    repo: &Repository,
    branch: &BranchName,
) -> Option<Repository> {
    let folder = checkout::checked_out_elsewhere(repo, branch).or_none()?;
    return git::open(&folder).ok();
}

fn make_plan(
    repo: &Repository,
    branch: &BranchName,
) -> Result<ForcePlan, Refusal> {
    if is_main(repo, branch) {
        return Err(Refusal::MainBranch);
    }
    if settings::is_in_progress(repo, branch) {
        return Err(Refusal::InProgress);
    }
    let target = target(repo, branch).or_error()?;
    if target.behind > 0 && !had_commit(repo, branch, target.old) {
        return Err(Refusal::PullFirst);
    }
    return Ok(ForcePlan {
        branch: branch.clone(),
        commits: target.ahead,
        lost: target.behind,
        old: target.old,
        remote: target.remote,
        tip: target.tip,
    });
}

/// The default branch of a remote.
fn remote_default(
    repo: &Repository,
    remote: &RemoteName,
) -> Option<BranchName> {
    let head = repo
        .find_reference(&format!("refs/remotes/{remote}/HEAD"))
        .ok()
        .or_none()?;
    let full = head.symbolic_target().ok().flatten().or_none()?;
    return full
        .strip_prefix(&format!("refs/remotes/{remote}/"))
        .and_then(|name| return BranchName::new(name).ok());
}

fn target(
    repo: &Repository,
    branch: &BranchName,
) -> Result<Target, Refusal> {
    let full = branch.full();
    let remote = match settings::upstream_remote(repo, branch) {
        None | Some(UpstreamRemote::Unknown(_)) => return Err(Refusal::NoUpstream),
        Some(UpstreamRemote::Local) => return Err(Refusal::LocalUpstream),
        Some(UpstreamRemote::Remote(remote)) => remote,
    };
    let merge = repo
        .branch_upstream_merge(full.as_str())
        .map_err(|_none| return Refusal::NoUpstream)
        .or_error()?;
    let on_server = merge.as_str().unwrap_or_default();
    if on_server != full.as_str() {
        let name = on_server.strip_prefix(LOCAL_PREFIX).unwrap_or(on_server);
        return Err(Refusal::OtherName(name.to_owned()));
    }
    let tip = repo.refname_to_id(full.as_str()).map_err(Refusal::Git).or_error()?;
    let old = upstream_tip(repo, &full).or_error()?;
    let (ahead, behind) = repo.graph_ahead_behind(tip, old).map_err(Refusal::Git).or_error()?;
    return Ok(Target {
        ahead,
        behind,
        old,
        remote,
        tip,
    });
}

/// The last commit of the upstream of a local branch: its full name.
fn upstream_tip(
    repo: &Repository,
    full: &RefName,
) -> Result<Oid, Refusal> {
    let name = repo
        .branch_upstream_name(full.as_str())
        .map_err(|_none| return Refusal::NoUpstream)
        .or_error()?;
    match repo.refname_to_id(name.as_str().unwrap_or_default()) {
        Err(error) if error.code() == ErrorCode::NotFound => return Err(Refusal::NoUpstream),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(oid) => return Ok(oid),
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;

    use git2::BranchType;
    use git2::Commit;
    use git2::Signature;
    use git2::Time;
    use git2::WorktreeAddOptions;
    use tempfile::TempDir;

    use super::*;
    use crate::fetch;
    use crate::fixture::TestRemote;
    use crate::fixture::branch_name;
    use crate::fixture::remote_name;

    const FEATURE: &str = "refs/heads/feature";
    const ORIGIN: &str = "origin";
    const REMOTE: &str = "refs/remotes/origin/feature";

    /// The last commits of a branch, before and after its rewrite.
    struct Rewritten {
        new: Oid,
        old: Oid,
    }

    #[test]
    fn a_force_push_gives_the_refusal_of_a_server_that_forbids_it() {
        let TestRemote { clone, dir, server } = repositories();
        let Rewritten { old, .. } = rewrite(&dir, &clone);
        let mut config = server.config().unwrap();
        config.set_bool("receive.denyNonFastForwards", true).unwrap();
        let confirmed = plan(&project(&dir), &branch_name("feature")).unwrap();
        let refused = force(&project(&dir), &confirmed).unwrap_err();
        assert!(
            matches!(&refused, Refusal::Failed(text) if text.contains("remote rejected")),
            "{refused}"
        );
        assert_eq!(tip(&server, FEATURE), old);
    }

    #[test]
    fn a_force_push_needs_a_commit_that_the_branch_had() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, FEATURE);
        let theirs = commit(&server, FEATURE, "theirs", &[root]);
        commit(&clone, FEATURE, "mine", &[root]);
        fetch::remote(&project(&dir), &remote_name(ORIGIN)).unwrap();
        assert!(!is_rewritten(
            &clone,
            &branch_name("feature")
        ));
        let first = plan(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(first, Refusal::PullFirst),
            "{first}"
        );
        let pushed = branch(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(pushed, Refusal::PullFirst),
            "{pushed}"
        );
        assert_eq!(tip(&server, FEATURE), theirs);
    }

    #[test]
    fn a_force_push_replaces_the_commits_of_a_rebase() {
        let TestRemote { clone, dir, server } = repositories();
        let Rewritten { new, old } = rewrite(&dir, &clone);
        assert!(is_rewritten(
            &clone,
            &branch_name("feature")
        ));
        let refused = branch(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(refused, Refusal::PullFirst),
            "{refused}"
        );
        let confirmed = plan(&project(&dir), &branch_name("feature")).unwrap();
        assert_eq!(
            confirmed,
            ForcePlan {
                branch: branch_name("feature"),
                commits: 1,
                lost: 1,
                old,
                remote: remote_name(ORIGIN),
                tip: new,
            }
        );
        force(&project(&dir), &confirmed).unwrap();
        assert_eq!(tip(&server, FEATURE), new);
        assert_eq!(tip(&clone, REMOTE), new);
        let again = force(&project(&dir), &confirmed).unwrap_err();
        assert!(
            matches!(again, Refusal::Moved),
            "{again}"
        );
    }

    #[test]
    fn a_force_push_stops_when_the_server_has_an_unknown_commit() {
        let TestRemote { clone, dir, server } = repositories();
        let Rewritten { old, .. } = rewrite(&dir, &clone);
        let confirmed = plan(&project(&dir), &branch_name("feature")).unwrap();
        let theirs = commit(&server, FEATURE, "theirs", &[old]);
        let refused = force(&project(&dir), &confirmed).unwrap_err();
        assert!(
            matches!(refused, Refusal::Rejected),
            "{refused}"
        );
        assert_eq!(tip(&server, FEATURE), theirs);
    }

    #[test]
    fn a_push_gives_the_error_of_the_server() {
        let TestRemote { clone, dir, .. } = repositories();
        commit(
            &clone,
            FEATURE,
            "mine",
            &[tip(&clone, FEATURE)],
        );
        clone.remote_set_url(ORIGIN, "/no/such/repository").unwrap();
        let failed = branch(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(&failed, Refusal::Failed(text) if text.contains("/no/such/repository")),
            "{failed}"
        );
    }

    #[test]
    fn a_push_goes_to_the_remote_of_the_upstream() {
        let TestRemote { clone, dir, server } = repositories();
        clone.remote_rename(ORIGIN, "fork").unwrap();
        // The push does not need it
        clone.remote(ORIGIN, "/no/such/repository").unwrap();
        let Rewritten { new, .. } = rewrite(&dir, &clone);
        assert!(is_rewritten(
            &clone,
            &branch_name("feature")
        ));
        let confirmed = plan(&project(&dir), &branch_name("feature")).unwrap();
        assert_eq!(confirmed.remote, remote_name("fork"));
        force(&project(&dir), &confirmed).unwrap();
        assert_eq!(tip(&server, FEATURE), new);
        assert_eq!(
            tip(&clone, "refs/remotes/fork/feature"),
            new
        );
        let target = "refs/remotes/origin/feature";
        clone
            .reference_symbolic(
                "refs/remotes/origin/HEAD",
                target,
                true,
                "test",
            )
            .unwrap();
        let refused = plan(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(refused, Refusal::MainBranch),
            "the default of origin protects the fork: {refused}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_push_runs_the_hook_in_the_worktree_of_the_branch() {
        use std::fs::Permissions;
        use std::os::unix::fs::PermissionsExt as _;

        let TestRemote { clone, dir, .. } = repositories();
        let root = tip(&clone, FEATURE);
        commit(
            &clone,
            "refs/heads/main",
            "main",
            &[root],
        );
        clone.set_head("refs/heads/main").unwrap();
        let folder = dir.path().join("linked");
        let feature = clone.find_reference(FEATURE).unwrap();
        clone
            .worktree(
                "linked",
                &folder,
                Some(WorktreeAddOptions::new().reference(Some(&feature))),
            )
            .unwrap();
        commit(&clone, FEATURE, "mine", &[root]);
        let hooks = dir.path().join("hooks");
        fs::create_dir_all(&hooks).unwrap();
        let hook = hooks.join("pre-push");
        let seen = dir.path().join("seen");
        let script = format!(
            "#!/bin/sh\necho \"$PWD|$LC_ALL\" > '{}'\n",
            seen.display()
        );
        fs::write(&hook, script).unwrap();
        fs::set_permissions(&hook, Permissions::from_mode(0o755)).unwrap();
        let mut config = clone.config().unwrap();
        config
            .set_str(
                "core.hooksPath",
                hooks.to_str().unwrap(),
            )
            .unwrap();
        assert_eq!(
            branch(&project(&dir), &branch_name("feature")).unwrap(),
            1
        );
        let place = fs::canonicalize(&folder).unwrap();
        let language = env::var("LC_ALL").unwrap_or_default();
        assert_eq!(
            fs::read_to_string(&seen).unwrap().trim(),
            format!("{}|{language}", place.display())
        );
    }

    #[test]
    fn a_push_sends_the_new_commits_only() {
        let TestRemote { clone, dir, server } = repositories();
        assert_eq!(
            branch(&project(&dir), &branch_name("feature")).unwrap(),
            0
        );
        let one = commit(
            &clone,
            FEATURE,
            "one",
            &[tip(&clone, FEATURE)],
        );
        let two = commit(&clone, FEATURE, "two", &[one]);
        assert_eq!(
            branch(&project(&dir), &branch_name("feature")).unwrap(),
            2
        );
        assert_eq!(tip(&server, FEATURE), two);
        assert_eq!(
            tip(&clone, REMOTE),
            two,
            "also the local copy"
        );
    }

    #[test]
    fn a_push_stops_when_the_server_has_an_unknown_commit() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, FEATURE);
        commit(&clone, FEATURE, "mine", &[root]);
        let theirs = commit(&server, FEATURE, "theirs", &[root]);
        let refused = branch(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(refused, Refusal::Rejected),
            "{refused}"
        );
        assert_eq!(tip(&server, FEATURE), theirs);
    }

    /// A commit without a file on a branch.
    fn commit(
        repo: &Repository,
        full: &str,
        message: &str,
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
        let commits: Vec<Commit<'_>> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<&Commit<'_>> = commits.iter().collect();
        let oid = repo
            .commit(
                None,
                &author,
                &author,
                message,
                &tree,
                &links,
            )
            .unwrap();
        repo.reference(full, oid, true, message).unwrap();
        return oid;
    }

    fn project(dir: &TempDir) -> ProjectPath {
        return ProjectPath::new(dir.path().join("clone"));
    }

    /// A bare server with one commit on `feature`, and a clone whose `feature` follows it.
    fn repositories() -> TestRemote {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("server");
        let server = Repository::init_bare(&folder).unwrap();
        let root = commit(&server, FEATURE, "root", &[]);
        let clone = Repository::init(project(&dir).as_path()).unwrap();
        clone.remote(ORIGIN, folder.to_str().unwrap()).unwrap();
        fetch::remote(&project(&dir), &remote_name(ORIGIN)).unwrap();
        clone.reference(FEATURE, root, false, "clone").unwrap();
        clone
            .find_branch("feature", BranchType::Local)
            .unwrap()
            .set_upstream(Some("origin/feature"))
            .unwrap();
        return TestRemote { clone, dir, server };
    }

    /// Pushes a commit, then writes it again. It gives the two commits.
    fn rewrite(
        dir: &TempDir,
        clone: &Repository,
    ) -> Rewritten {
        let root = tip(clone, FEATURE);
        let old = commit(clone, FEATURE, "old", &[root]);
        assert_eq!(
            branch(&project(dir), &branch_name("feature")).unwrap(),
            1
        );
        return Rewritten {
            new: commit(clone, FEATURE, "new", &[root]),
            old,
        };
    }

    #[test]
    fn the_main_branch_gets_no_force_push() {
        let TestRemote { clone, dir, .. } = repositories();
        rewrite(&dir, &clone);
        clone
            .reference_symbolic(
                "refs/remotes/origin/HEAD",
                REMOTE,
                true,
                "test",
            )
            .unwrap();
        assert!(
            !is_rewritten(&clone, &branch_name("feature")),
            "the default of origin"
        );
        for name in ["feature", "main", "master"] {
            let refused = plan(&project(&dir), &branch_name(name)).unwrap_err();
            assert!(
                matches!(refused, Refusal::MainBranch),
                "{refused}"
            );
        }
    }

    #[test]
    fn the_upstream_must_be_the_same_branch_on_a_remote() {
        let TestRemote { clone, dir, .. } = repositories();
        let mut config = clone.config().unwrap();
        config
            .set_str(
                "branch.feature.merge",
                "refs/heads/shop",
            )
            .unwrap();
        let name = branch(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(&name, Refusal::OtherName(found) if found == "shop"),
            "{name}"
        );
        config.set_str("branch.feature.remote", ".").unwrap();
        let remote = branch(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(remote, Refusal::LocalUpstream),
            "{remote}"
        );
        config.remove("branch.feature.remote").unwrap();
        let none = branch(&project(&dir), &branch_name("feature")).unwrap_err();
        assert!(
            matches!(none, Refusal::NoUpstream),
            "{none}"
        );
    }

    fn tip(
        repo: &Repository,
        full: &str,
    ) -> Oid {
        return repo.refname_to_id(full).unwrap();
    }
}
