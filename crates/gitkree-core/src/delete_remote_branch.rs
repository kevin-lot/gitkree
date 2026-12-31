//! Deletes a branch of a remote, with the `git` program, after a confirmation: the branch goes away for
//! all the people who use it.

use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;

use git2::BranchType;
use git2::ErrorCode;
use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::fetch;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::names::REMOTE_PREFIX;
use crate::names::RefName;
use crate::names::RemoteName;
use crate::paths::ProjectPath;
use crate::push;
use crate::settings;

/// Why a branch of a remote stays.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error(transparent)]
    Fetch(#[from] fetch::Refusal),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("the remote does not have the branch any more")]
    Gone,
    #[error("gitkree never deletes the main branch")]
    MainBranch,
    #[error("the branch moved on the remote, or is not there any more: fetch, then try again")]
    Moved,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Push(#[from] push::Refusal),
}

/// What the deletion of a branch of a remote loses. The user confirms it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// A local branch that has all the commits of the branch.
    pub keeper: Option<BranchName>,
    /// The number of the commits that no other branch of the remote has.
    pub lost: usize,
    pub target: Target,
    /// The last commit of the branch: a confirmation is for this commit only.
    pub tip: Oid,
}

/// A branch of a remote. It shows as `origin/feat/x`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The branch, without the remote.
    pub branch: BranchName,
    /// The name of the remote, such as `origin`.
    pub remote: RemoteName,
}

impl Target {
    /// The full name of the local copy of the branch.
    fn full(&self) -> RefName {
        return RefName::on_remote(&self.remote, &self.branch);
    }
}

impl Display for Target {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return write!(f, "{}/{}", self.remote, self.branch);
    }
}

/// Deletes the branch of the remote that the user confirmed. It blocks until the end of the push.
/// The server refuses it when the branch moved since the last fetch.
///
/// # Errors
/// When the branch moved after the plan, or for a reason of [`plan`]. The branch stays then.
pub fn branch(
    project: &ProjectPath,
    confirmed: &Plan,
) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    let target = &confirmed.target;
    if deletable(&repo, target).or_error()? != confirmed.tip {
        return Err(Refusal::Moved);
    }
    let lease = push::lease(&target.branch, confirmed.tip);
    // A push of nothing deletes the branch
    match push::run(
        &repo,
        &target.remote,
        &target.branch,
        &[&lease],
        "",
    ) {
        Err(push::Refusal::Rejected) => return Err(Refusal::Moved),
        Err(refusal) => return Err(Refusal::Push(refusal)),
        Ok(()) => return Ok(()),
    }
}

/// Fetches the remote, then tells what the deletion of one of its branches loses.
///
/// # Errors
/// When it is the main branch, when the remote does not have it, or when the fetch fails.
pub fn plan(
    project: &ProjectPath,
    target: &Target,
) -> Result<Plan, Refusal> {
    let repo = git::open_main(project).or_error()?;
    if push::is_main(&repo, &target.branch) {
        return Err(Refusal::MainBranch);
    }
    // The other branches can be gone on the server: they do not keep the commits then
    fetch::remote(project, &target.remote).or_error()?;
    let tip = deletable(&repo, target).or_error()?;
    let lost = lost(&repo, target, tip).map_err(Refusal::Git).or_error()?;
    return Ok(Plan {
        keeper: keeper(&repo, &target.branch, tip),
        lost,
        target: target.clone(),
        tip,
    });
}

/// The last commit of a branch of a remote that the app can delete, as the last fetch saw it.
fn deletable(
    repo: &Repository,
    target: &Target,
) -> Result<Oid, Refusal> {
    if push::is_main(repo, &target.branch) {
        return Err(Refusal::MainBranch);
    }
    match repo.refname_to_id(target.full().as_str()) {
        Err(error) if error.code() == ErrorCode::NotFound => return Err(Refusal::Gone),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(tip) => return Ok(tip),
    }
}

/// True when the local branch has the commit.
fn has_commit(
    repo: &Repository,
    local: &BranchName,
    commit: Oid,
) -> bool {
    return repo.refname_to_id(local.full().as_str()).is_ok_and(|tip| {
        return tip == commit || repo.graph_descendant_of(tip, commit).unwrap_or(false);
    });
}

/// True when a ref is a different branch of the same remote. `team/shop/x` is not a branch of the remote `team`
/// when `team/shop` is a remote too.
fn is_other_branch(
    repo: &Repository,
    target: &Target,
    full: &str,
) -> bool {
    return full
        .strip_prefix(REMOTE_PREFIX)
        .and_then(|name| return settings::parse_upstream(repo, name))
        .is_some_and(|found| {
            return found.remote == target.remote && found.branch != target.branch.as_str();
        });
}

/// A local branch that has the commit: the one with the same name first.
fn keeper(
    repo: &Repository,
    branch: &BranchName,
    commit: Oid,
) -> Option<BranchName> {
    if has_commit(repo, branch, commit) {
        return Some(branch.clone());
    }
    let locals = repo.branches(Some(BranchType::Local)).ok().or_none()?;
    return locals
        .flatten()
        .filter_map(|(local, _)| return BranchName::new(local.name().ok().or_none()?).ok())
        .find(|name| return has_commit(repo, name, commit));
}

/// The number of the commits of the branch that no other branch of the remote has.
fn lost(
    repo: &Repository,
    target: &Target,
    tip: Oid,
) -> Result<usize, git2::Error> {
    let mut walk = repo.revwalk().or_error()?;
    walk.push(tip).or_error()?;
    for reference in repo
        .references_glob(&format!(
            "{REMOTE_PREFIX}{}/*",
            target.remote
        ))
        .or_error()?
    {
        let reference = reference.or_error()?;
        if !is_other_branch(
            repo,
            target,
            &String::from_utf8_lossy(reference.name_bytes()),
        ) {
            continue;
        }
        // origin/HEAD has no target: it gives the name of an other branch
        match reference.target() {
            None => {}
            Some(oid) => walk.hide(oid).or_error()?,
        }
    }
    return Ok(walk.count());
}

#[cfg(test)]
mod tests {

    use git2::Commit;
    use git2::Signature;
    use git2::Time;
    use tempfile::TempDir;

    use super::*;
    use crate::fetch;
    use crate::fixture::TestRemote;
    use crate::fixture::branch_name;
    use crate::fixture::remote_name;

    const FEATURE: &str = "refs/heads/feature";
    const ORIGIN: &str = "origin";
    const SHOP: &str = "refs/heads/shop";

    #[test]
    fn a_branch_goes_away_from_its_remote_and_the_local_one_stays() {
        let TestRemote { clone, dir, server } = repositories();
        let tip = server.refname_to_id(FEATURE).unwrap();
        clone.reference(FEATURE, tip, false, "test").unwrap();
        let confirmed = plan(&project(&dir), &on_origin("feature")).unwrap();
        assert_eq!(
            confirmed,
            Plan {
                keeper: Some(branch_name("feature")),
                lost: 1,
                target: on_origin("feature"),
                tip,
            }
        );
        branch(&project(&dir), &confirmed).unwrap();
        assert!(server.find_reference(FEATURE).is_err());
        server.find_reference(SHOP).unwrap();
        assert!(
            clone.find_reference("refs/remotes/origin/feature").is_err(),
            "without a fetch"
        );
        assert_eq!(
            clone.refname_to_id(FEATURE).unwrap(),
            tip
        );
        let gone = plan(&project(&dir), &on_origin("feature")).unwrap_err();
        assert!(matches!(gone, Refusal::Gone), "{gone}");
    }

    #[test]
    fn a_branch_that_moved_on_the_server_stays() {
        let TestRemote { dir, server, .. } = repositories();
        let confirmed = plan(&project(&dir), &on_origin("feature")).unwrap();
        let theirs = commit(
            &server,
            FEATURE,
            "theirs",
            &[confirmed.tip],
        );
        let unknown = branch(&project(&dir), &confirmed).unwrap_err();
        assert!(
            matches!(unknown, Refusal::Moved),
            "{unknown}"
        );
        assert_eq!(
            server.refname_to_id(FEATURE).unwrap(),
            theirs
        );
        fetch::remote(&project(&dir), &remote_name(ORIGIN)).unwrap();
        let fetched = branch(&project(&dir), &confirmed).unwrap_err();
        assert!(
            matches!(fetched, Refusal::Moved),
            "{fetched}"
        );
        assert_eq!(
            server.refname_to_id(FEATURE).unwrap(),
            theirs
        );
    }

    #[test]
    fn a_remote_does_not_have_the_branches_of_an_other_one() {
        let TestRemote { clone, dir, server } = repositories();
        clone.remote_rename(ORIGIN, "team").unwrap();
        clone
            .remote(
                "team/eu",
                server.path().to_str().unwrap(),
            )
            .unwrap();
        fetch::remote(&project(&dir), &remote_name("team/eu")).unwrap();
        let target = Target {
            branch: branch_name("feature"),
            remote: remote_name("team"),
        };
        let confirmed = plan(&project(&dir), &target).unwrap();
        assert_eq!(
            confirmed.lost, 1,
            "team/eu/feature is on an other remote"
        );
        branch(&project(&dir), &confirmed).unwrap();
        assert!(server.find_reference(FEATURE).is_err());
    }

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

    fn on_origin(branch: &str) -> Target {
        return Target {
            branch: branch_name(branch),
            remote: remote_name(ORIGIN),
        };
    }

    #[test]
    fn plan_tells_which_places_keep_the_commits() {
        let TestRemote { clone, dir, server } = repositories();
        let places = || {
            let found = plan(&project(&dir), &on_origin("feature")).unwrap();
            return (found.lost, found.keeper);
        };
        assert_eq!(places(), (1, None), "only this branch");
        let tip = server.refname_to_id(FEATURE).unwrap();
        commit(
            &clone,
            "refs/heads/other",
            "other",
            &[tip],
        );
        assert_eq!(
            places(),
            (1, Some(branch_name("other")))
        );
        commit(&server, SHOP, "merged", &[tip]);
        assert_eq!(
            places().0,
            0,
            "an other branch of origin"
        );
        server.find_reference(SHOP).unwrap().delete().unwrap();
        assert_eq!(
            places().0,
            2,
            "the server lost the other branch"
        );
    }

    fn project(dir: &TempDir) -> ProjectPath {
        return ProjectPath::new(dir.path().join("clone"));
    }

    /// A bare server with `shop`, and `feature` that has one more commit, and a clone that fetched them.
    fn repositories() -> TestRemote {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("server");
        let server = Repository::init_bare(&folder).unwrap();
        let root = commit(&server, SHOP, "root", &[]);
        commit(&server, FEATURE, "feature", &[root]);
        let clone = Repository::init(project(&dir).as_path()).unwrap();
        clone.remote(ORIGIN, folder.to_str().unwrap()).unwrap();
        fetch::remote(&project(&dir), &remote_name(ORIGIN)).unwrap();
        return TestRemote { clone, dir, server };
    }

    #[test]
    fn the_main_branch_of_origin_stays() {
        let TestRemote { clone, dir, .. } = repositories();
        let target = "refs/remotes/origin/shop";
        clone
            .reference_symbolic(
                "refs/remotes/origin/HEAD",
                target,
                true,
                "test",
            )
            .unwrap();
        for name in ["main", "master", "shop"] {
            let refused = plan(&project(&dir), &on_origin(name)).unwrap_err();
            assert!(
                matches!(refused, Refusal::MainBranch),
                "{refused}"
            );
        }
    }
}
