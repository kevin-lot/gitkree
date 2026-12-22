//! Lands a branch in the branch of the main worktree, as `git merge --ff-only`: the main branch
//! moves forward to the branch, and its files follow. It never makes a merge commit.

use std::path::Path;

use git2::{
    Oid,
    Repository,
};
use gitkree_exit::OrError as _;

use crate::changes::{
    self,
    FilesError,
};
use crate::checkout::{
    self,
    SwitchError,
};
use crate::git::{
    self,
    OpenError,
};
use crate::rebase;

const LOCAL_PREFIX: &str = "refs/heads/";

/// What a landing did: the main branch, its old commit and its new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    /// The short name of the branch of the main worktree.
    pub main: String,
    pub new_tip: Oid,
    pub old_tip: Oid,
}

/// Why a landing is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("{0} has all the commits of the branch already")]
    AlreadyIn(String),
    #[error("cannot write the files: {0}")]
    Checkout(#[source] SwitchError),
    #[error(transparent)]
    Files(#[from] FilesError),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// The operation of git that is not finished in the main worktree.
    #[error("a {0} is in progress in the main worktree: finish it first")]
    InProgress(&'static str),
    #[error("the main worktree has no branch")]
    MainDetached,
    #[error("{0} moved during the landing: start again")]
    Moved(String),
    /// The main branch has commits that the branch does not have: a fast-forward is not possible.
    #[error("{main} has {count} commits that the branch does not have: rebase on {main} first")]
    NotForward { count: usize, main: String },
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("the branch is the branch of the main worktree")]
    Same,
    #[error("the main worktree has changes that are not committed")]
    Uncommitted,
    /// libgit2 does not know this: the checkout would write wrong files.
    #[error("the repository uses {0}: land the branch with git")]
    Unsupported(&'static str),
}

/// Moves the branch of the main worktree forward to `branch`, a short name, and updates the files of
/// the main worktree.
///
/// # Errors
/// When the main branch has commits that `branch` does not have, when the main worktree has changes
/// that are not committed, or when git refuses. Nothing changes then. An error of the disk can stop
/// the write of the files halfway.
pub fn land(project: &Path, branch: &str) -> Result<Landed, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let main = main_branch(&repo).or_error()?;
    if main == branch {
        return Err(Refusal::Same);
    }
    let old_tip = tip(&repo, &main).or_error()?;
    let new_tip = tip(&repo, branch).or_error()?;
    if repo
        .graph_descendant_of(old_tip, new_tip)
        .map_err(Refusal::Git)
        .or_error()?
        || old_tip == new_tip
    {
        return Err(Refusal::AlreadyIn(main));
    }
    let (_, behind) = repo
        .graph_ahead_behind(new_tip, old_tip)
        .map_err(Refusal::Git)
        .or_error()?;
    if behind > 0 {
        return Err(Refusal::NotForward {
            count: behind,
            main,
        });
    }
    match checkout::worktree_of(&repo, &main) {
        None => move_main(&repo, &main, old_tip, new_tip, branch).or_error()?,
        Some(folder) => update_worktree(&folder, &main, [old_tip, new_tip], branch).or_error()?,
    }
    return Ok(Landed {
        main,
        new_tip,
        old_tip,
    });
}

/// Refuses a main worktree that the checkout cannot write without a loss.
fn check_worktree(repo: &Repository, folder: &Path, new_tip: Oid) -> Result<(), Refusal> {
    match checkout::operation(repo.state()) {
        None => {}
        Some(name) => return Err(Refusal::InProgress(name)),
    }
    if checkout::is_sparse(repo) {
        return Err(Refusal::Unsupported("a sparse checkout"));
    }
    let commit = repo.find_commit(new_tip).map_err(Refusal::Git).or_error()?;
    if checkout::uses_filter(repo, &commit) {
        return Err(Refusal::Unsupported("a filter of files, such as Git LFS"));
    }
    if !changes::uncommitted_files(folder).or_error()?.is_empty() {
        return Err(Refusal::Uncommitted);
    }
    return Ok(());
}

/// The short name of the branch of the main worktree.
fn main_branch(repo: &Repository) -> Result<String, Refusal> {
    let head = repo
        .find_reference("HEAD")
        .map_err(Refusal::Git)
        .or_error()?;
    let full = head.symbolic_target().map_err(Refusal::Git).or_error()?;
    return full
        .and_then(|full| return full.strip_prefix(LOCAL_PREFIX))
        .map(str::to_owned)
        .ok_or(Refusal::MainDetached);
}

/// Moves the main branch, when it still is at `old_tip`, and writes the reflog.
fn move_main(
    repo: &Repository,
    main: &str,
    old_tip: Oid,
    new_tip: Oid,
    branch: &str,
) -> Result<(), Refusal> {
    let full = format!("{LOCAL_PREFIX}{main}");
    let mut lock = rebase::lock_ref(repo, &full)
        .map_err(Refusal::Git)
        .or_error()?;
    if tip(repo, main).or_error()? != old_tip {
        return Err(Refusal::Moved(main.to_owned()));
    }
    let message = format!("land: fast-forward to {branch} ({new_tip})");
    lock.set_target(&full, new_tip, None, &message)
        .map_err(Refusal::Git)
        .or_error()?;
    return lock.commit().map_err(Refusal::Git);
}

/// The last commit of a local branch: its short name.
fn tip(repo: &Repository, branch: &str) -> Result<Oid, Refusal> {
    return repo
        .refname_to_id(&format!("{LOCAL_PREFIX}{branch}"))
        .map_err(Refusal::Git);
}

/// Writes the files of `new_tip` in the main worktree, then moves the main branch.
fn update_worktree(
    folder: &Path,
    main: &str,
    [old_tip, new_tip]: [Oid; 2],
    branch: &str,
) -> Result<(), Refusal> {
    let repo = git::open(folder).or_error()?;
    check_worktree(&repo, folder, new_tip).or_error()?;
    let commit = repo.find_commit(new_tip).map_err(Refusal::Git).or_error()?;
    // Before the files: a branch that cannot move must not leave the new files behind
    let full = format!("{LOCAL_PREFIX}{main}");
    let mut lock = rebase::lock_ref(&repo, &full)
        .map_err(Refusal::Git)
        .or_error()?;
    if tip(&repo, main).or_error()? != old_tip {
        return Err(Refusal::Moved(main.to_owned()));
    }
    checkout::checkout(&repo, &commit)
        .map_err(Refusal::Checkout)
        .or_error()?;
    let message = format!("land: fast-forward to {branch} ({new_tip})");
    lock.set_target(&full, new_tip, None, &message)
        .map_err(Refusal::Git)
        .or_error()?;
    return lock.commit().map_err(Refusal::Git);
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::build::CheckoutBuilder;
    use git2::{
        Commit,
        Signature,
        Time,
    };
    use tempfile::TempDir;

    use super::*;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";

    #[test]
    fn a_branch_ahead_of_main_lands_and_the_files_follow() {
        let (dir, repo) = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        repo.reference(FEATURE, root, false, "test").unwrap();
        let ahead = commit(&repo, FEATURE, "ahead", &[("a", "1"), ("b", "2")], &[root]);
        let landed = land(dir.path(), "feature").unwrap();
        assert_eq!(
            landed,
            Landed {
                main: "main".to_owned(),
                new_tip: ahead,
                old_tip: root,
            }
        );
        assert_eq!(repo.refname_to_id(MAIN).unwrap(), ahead);
        assert_eq!(fs::read_to_string(dir.path().join("b")).unwrap(), "2");
        let reflog = repo.reflog(MAIN).unwrap();
        assert!(
            reflog
                .get(0)
                .and_then(|entry| return entry.message().ok().flatten().map(str::to_owned))
                .is_some_and(|message| return message.starts_with("land: fast-forward to feature")),
            "the reflog gives the old commit"
        );
    }

    #[test]
    fn an_unsafe_landing_is_refused() {
        let (dir, repo) = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        repo.reference(FEATURE, root, false, "test").unwrap();
        let same = land(dir.path(), "feature").unwrap_err();
        assert!(matches!(same, Refusal::AlreadyIn(_)), "{same}");
        let ahead = commit(&repo, FEATURE, "ahead", &[("a", "1"), ("b", "2")], &[root]);
        repo.set_head(MAIN).unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        fs::write(dir.path().join("a"), "changed").unwrap();
        let changed = land(dir.path(), "feature").unwrap_err();
        assert!(matches!(changed, Refusal::Uncommitted), "{changed}");
        fs::write(dir.path().join("a"), "1").unwrap();
        commit(
            &repo,
            MAIN,
            "main moves",
            &[("a", "1"), ("c", "3")],
            &[root],
        );
        let behind = land(dir.path(), "feature").unwrap_err();
        assert!(
            matches!(&behind, Refusal::NotForward { count: 1, main } if main == "main"),
            "{behind}"
        );
        assert_ne!(repo.refname_to_id(MAIN).unwrap(), ahead, "nothing changes");
        let itself = land(dir.path(), "main").unwrap_err();
        assert!(matches!(itself, Refusal::Same), "{itself}");
    }

    fn commit(
        repo: &Repository,
        reference: &str,
        message: &str,
        files: &[(&str, &str)],
        parents: &[Oid],
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        for (name, text) in files {
            let blob = repo.blob(text.as_bytes()).unwrap();
            builder.insert(name, blob, 0o100_644_i32).unwrap();
        }
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let author = Signature::new("Ann", "ann@example.invalid", &Time::new(1000, 60)).unwrap();
        let commits: Vec<Commit<'_>> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<&Commit<'_>> = commits.iter().collect();
        let oid = repo
            .commit(Some(reference), &author, &author, message, &tree, &links)
            .unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        return oid;
    }

    fn repository() -> (TempDir, Repository) {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head(MAIN).unwrap();
        commit(&repo, MAIN, "root", &[("a", "1")], &[]);
        return (dir, repo);
    }
}
