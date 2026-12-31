//! Puts a branch and its files back where they were before a cherry-pick, a rebase, a reset or a rewrite.

use git2::Oid;
use gitkree_exit::OrError as _;

use crate::branch_move;
use crate::branch_move::BranchMove;
use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::paths::ProjectPath;
use crate::rebase;
use crate::reset;
use crate::settings;

/// Why an undo is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error(transparent)]
    Move(#[from] branch_move::Refusal),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Rebase(#[from] rebase::Refusal),
    #[error(transparent)]
    Reset(#[from] reset::Refusal),
}

/// An action to undo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub branch: BranchName,
    /// The last commit of the branch after the action.
    pub from: Oid,
    /// The undo of a soft reset: the index and the files stay.
    pub is_soft: bool,
    /// The last commit of the branch before the action.
    pub to: Oid,
}

/// Moves the branch back to the commit that it had. The commits exist already: nothing is signed.
///
/// # Errors
/// When the branch moved after the action, or when git refuses. Nothing changes then.
/// An error of the disk can stop the write of the files halfway.
pub fn apply(
    project: &ProjectPath,
    order: &Order,
) -> Result<(), Refusal> {
    if order.is_soft {
        let back = reset::Order {
            branch: order.branch.clone(),
            target: order.to,
            tip: order.from,
        };
        return reset::soft(project, &back).map_err(Refusal::Reset);
    }
    let repo = git::open_main(project).or_error()?;
    if settings::is_in_progress(&repo, &order.branch) {
        return Err(rebase::Refusal::InProgress("rebase or a bisect").into());
    }
    match checkout::worktree_of(&repo, &order.branch) {
        None => {}
        Some(folder) => rebase::check_worktree(&folder, order.to).or_error()?,
    }
    let message = format!("undo: moving to {}", order.to);
    let branch_move = BranchMove {
        branch: &order.branch,
        message: &message,
        new: order.to,
        old: order.from,
    };
    return branch_move.with_files(&repo).map_err(Refusal::Move);
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::Repository;
    use git2::Signature;
    use git2::build::CheckoutBuilder;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::branch_name;

    #[test]
    fn a_soft_undo_keeps_the_files() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        let [first, second] = ["first", "second"].map(|text| return commit(&repo, text));
        let reset = reset::Order {
            branch: branch_name("main"),
            target: first,
            tip: second,
        };
        reset::soft(&ProjectPath::new(dir.path()), &reset).unwrap();
        fs::write(dir.path().join("f"), "mine").unwrap();
        let order = Order {
            branch: branch_name("main"),
            from: first,
            is_soft: true,
            to: second,
        };
        apply(&ProjectPath::new(dir.path()), &order).unwrap();
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            second
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("f")).unwrap(),
            "mine"
        );
    }

    /// Commits the file `f` with this text on `main`.
    fn commit(
        repo: &Repository,
        text: &str,
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        let blob = repo.blob(text.as_bytes()).unwrap();
        builder.insert("f", blob, 0o100_644_i32).unwrap();
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let ann = Signature::now("Ann", "ann@example.invalid").unwrap();
        let parent = repo.head().ok().map(|head| return head.peel_to_commit().unwrap());
        let parents: Vec<_> = parent.iter().collect();
        let oid = repo
            .commit(
                Some("HEAD"),
                &ann,
                &ann,
                text,
                &tree,
                &parents,
            )
            .unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force())).unwrap();
        return oid;
    }

    #[test]
    fn the_branch_goes_back_with_its_files_and_only_when_it_did_not_move() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        let [first, second] = ["first", "second"].map(|text| return commit(&repo, text));
        let order = Order {
            branch: branch_name("main"),
            from: second,
            is_soft: false,
            to: first,
        };
        fs::write(dir.path().join("f"), "mine").unwrap();
        let changed = apply(&ProjectPath::new(dir.path()), &order).unwrap_err();
        assert!(
            matches!(
                changed,
                Refusal::Rebase(rebase::Refusal::Uncommitted(_))
            ),
            "{changed}"
        );
        fs::write(dir.path().join("f"), "second").unwrap();
        apply(&ProjectPath::new(dir.path()), &order).unwrap();
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            first
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("f")).unwrap(),
            "first"
        );
        let again = apply(&ProjectPath::new(dir.path()), &order).unwrap_err();
        assert!(
            matches!(
                again,
                Refusal::Move(branch_move::Refusal::Moved)
            ),
            "{again}"
        );
    }
}
