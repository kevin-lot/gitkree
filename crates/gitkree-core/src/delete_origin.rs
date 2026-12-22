//! Deletes a branch of `origin`, with the `git` program, after a confirmation: the branch goes away for
//! all the people who use it.

use std::path::Path;

use git2::{
    BranchType,
    ErrorCode,
    Oid,
    Repository,
};
use gitkree_exit::{
    OrError as _,
    OrNone as _,
};

use crate::fetch;
use crate::git::{
    self,
    LOCAL_PREFIX,
    OpenError,
};
use crate::push;

const ORIGIN_PREFIX: &str = "refs/remotes/origin/";

/// What the deletion of a branch of `origin` loses. The user confirms it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The short name of the branch, without `origin/`.
    pub branch: String,
    /// A local branch that has all the commits of the branch.
    pub keeper: Option<String>,
    /// The number of the commits that no other branch of `origin` has.
    pub lost: usize,
    /// The last commit of the branch: a confirmation is for this commit only.
    pub tip: Oid,
}

/// Why a branch of `origin` stays.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error(transparent)]
    Fetch(#[from] fetch::Refusal),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("origin does not have the branch any more")]
    Gone,
    #[error("gitkree never deletes the main branch of origin")]
    MainBranch,
    #[error("the branch moved on origin, or is not there any more: fetch, then try again")]
    Moved,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Push(#[from] push::Refusal),
}

/// Deletes the branch of `origin` that the user confirmed. The server refuses it when the branch moved since
/// the last fetch. The local branches stay. It blocks until the end of the push.
///
/// # Errors
/// When the branch moved after the plan, for a reason of [`plan`], or when `git`, a hook or the server
/// refuses. The branch stays then.
pub fn branch(project: &Path, confirmed: &Plan) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    let branch = &confirmed.branch;
    if deletable(&repo, branch).or_error()? != confirmed.tip {
        return Err(Refusal::Moved);
    }
    let lease = push::lease(branch, confirmed.tip);
    // A push of nothing deletes the branch
    match push::run(&repo, branch, &[&lease], "") {
        Err(push::Refusal::Rejected) => return Err(Refusal::Moved),
        Err(refusal) => return Err(Refusal::Push(refusal)),
        Ok(()) => return Ok(()),
    }
}

/// Fetches `origin`, then tells what the deletion of one of its branches loses: its short name, without
/// `origin/`. It blocks until the end of the fetch.
///
/// # Errors
/// When it is the main branch, when `origin` does not have it, or when the fetch fails.
pub fn plan(project: &Path, branch: &str) -> Result<Plan, Refusal> {
    let repo = git::open_main(project).or_error()?;
    if push::is_main(&repo, branch) {
        return Err(Refusal::MainBranch);
    }
    // The other branches can be gone on the server: they do not keep the commits then
    fetch::origin(project).or_error()?;
    let tip = deletable(&repo, branch).or_error()?;
    let lost = lost(&repo, branch, tip).map_err(Refusal::Git).or_error()?;
    return Ok(Plan {
        branch: branch.to_owned(),
        keeper: keeper(&repo, branch, tip),
        lost,
        tip,
    });
}

/// The last commit of a branch of `origin` that the app can delete, as the last fetch saw it.
fn deletable(repo: &Repository, branch: &str) -> Result<Oid, Refusal> {
    if push::is_main(repo, branch) {
        return Err(Refusal::MainBranch);
    }
    match repo.refname_to_id(&format!("{ORIGIN_PREFIX}{branch}")) {
        Err(error) if error.code() == ErrorCode::NotFound => return Err(Refusal::Gone),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(tip) => return Ok(tip),
    }
}

/// True when the local branch has the commit.
fn has_commit(repo: &Repository, local: &str, commit: Oid) -> bool {
    return repo
        .refname_to_id(&format!("{LOCAL_PREFIX}{local}"))
        .is_ok_and(|tip| {
            return tip == commit || repo.graph_descendant_of(tip, commit).unwrap_or(false);
        });
}

/// A local branch that has the commit: the one with the same name first.
fn keeper(repo: &Repository, branch: &str, commit: Oid) -> Option<String> {
    if has_commit(repo, branch, commit) {
        return Some(branch.to_owned());
    }
    let locals = repo.branches(Some(BranchType::Local)).ok().or_none()?;
    return locals
        .flatten()
        .filter_map(|(local, _)| return local.name().ok().map(str::to_owned))
        .find(|name| return has_commit(repo, name, commit));
}

/// The number of the commits of the branch that no other branch of `origin` has.
fn lost(repo: &Repository, branch: &str, tip: Oid) -> Result<usize, git2::Error> {
    let own = format!("{ORIGIN_PREFIX}{branch}");
    let mut walk = repo.revwalk().or_error()?;
    walk.push(tip).or_error()?;
    for reference in repo
        .references_glob(&format!("{ORIGIN_PREFIX}*"))
        .or_error()?
    {
        let reference = reference.or_error()?;
        if reference.name_bytes() == own.as_bytes() {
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
    use std::path::PathBuf;

    use git2::{
        Commit,
        Signature,
        Time,
    };
    use tempfile::TempDir;

    use super::*;
    use crate::fetch;

    const FEATURE: &str = "refs/heads/feature";
    const SHOP: &str = "refs/heads/shop";

    #[test]
    fn a_branch_goes_away_from_origin_and_the_local_one_stays() {
        let (dir, server, clone) = repositories();
        let tip = server.refname_to_id(FEATURE).unwrap();
        clone.reference(FEATURE, tip, false, "test").unwrap();
        let confirmed = plan(&project(&dir), "feature").unwrap();
        assert_eq!(
            confirmed,
            Plan {
                branch: "feature".to_owned(),
                keeper: Some("feature".to_owned()),
                lost: 1,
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
        assert_eq!(clone.refname_to_id(FEATURE).unwrap(), tip);
        let gone = plan(&project(&dir), "feature").unwrap_err();
        assert!(matches!(gone, Refusal::Gone), "{gone}");
    }

    #[test]
    fn a_branch_that_moved_on_the_server_stays() {
        let (dir, server, _clone) = repositories();
        let confirmed = plan(&project(&dir), "feature").unwrap();
        let theirs = commit(&server, FEATURE, "theirs", &[confirmed.tip]);
        let unknown = branch(&project(&dir), &confirmed).unwrap_err();
        assert!(matches!(unknown, Refusal::Moved), "{unknown}");
        assert_eq!(server.refname_to_id(FEATURE).unwrap(), theirs);
        fetch::origin(&project(&dir)).unwrap();
        let fetched = branch(&project(&dir), &confirmed).unwrap_err();
        assert!(matches!(fetched, Refusal::Moved), "{fetched}");
        assert_eq!(server.refname_to_id(FEATURE).unwrap(), theirs);
    }

    fn commit(repo: &Repository, full: &str, message: &str, parents: &[Oid]) -> Oid {
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let author = Signature::new("Ann", "ann@example.invalid", &Time::new(1000, 60)).unwrap();
        let commits: Vec<Commit<'_>> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<&Commit<'_>> = commits.iter().collect();
        let oid = repo
            .commit(None, &author, &author, message, &tree, &links)
            .unwrap();
        repo.reference(full, oid, true, message).unwrap();
        return oid;
    }

    #[test]
    fn plan_tells_which_places_keep_the_commits() {
        let (dir, server, clone) = repositories();
        let places = || {
            let found = plan(&project(&dir), "feature").unwrap();
            return (found.lost, found.keeper);
        };
        assert_eq!(places(), (1, None), "only this branch");
        let tip = server.refname_to_id(FEATURE).unwrap();
        commit(&clone, "refs/heads/other", "other", &[tip]);
        assert_eq!(places(), (1, Some("other".to_owned())));
        commit(&server, SHOP, "merged", &[tip]);
        assert_eq!(places().0, 0, "an other branch of origin");
        server.find_reference(SHOP).unwrap().delete().unwrap();
        assert_eq!(places().0, 2, "the server lost the other branch");
    }

    fn project(dir: &TempDir) -> PathBuf {
        return dir.path().join("clone");
    }

    /// A bare server with `shop`, and `feature` that has one more commit, and a clone that fetched them.
    fn repositories() -> (TempDir, Repository, Repository) {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("server");
        let server = Repository::init_bare(&folder).unwrap();
        let root = commit(&server, SHOP, "root", &[]);
        commit(&server, FEATURE, "feature", &[root]);
        let clone = Repository::init(project(&dir)).unwrap();
        clone.remote("origin", folder.to_str().unwrap()).unwrap();
        fetch::origin(&project(&dir)).unwrap();
        return (dir, server, clone);
    }

    #[test]
    fn the_main_branch_of_origin_stays() {
        let (dir, _server, clone) = repositories();
        let target = "refs/remotes/origin/shop";
        clone
            .reference_symbolic("refs/remotes/origin/HEAD", target, true, "test")
            .unwrap();
        for name in ["main", "master", "shop"] {
            let refused = plan(&project(&dir), name).unwrap_err();
            assert!(matches!(refused, Refusal::MainBranch), "{refused}");
        }
    }
}
