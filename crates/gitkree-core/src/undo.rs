//! Puts a branch and its files back where they were before a cherry-pick, a rebase or a rewrite.

use std::path::Path;

use git2::Oid;
use gitkree_exit::OrError as _;

use crate::checkout;
use crate::git;
use crate::rebase::{
    self,
    Refusal,
};
use crate::settings;

/// An action to undo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// The short name of the local branch.
    pub branch: String,
    /// The last commit of the branch after the action.
    pub from: Oid,
    /// The last commit of the branch before the action.
    pub to: Oid,
}

/// Moves the branch back to the commit that it had. The commits exist already: nothing is signed.
///
/// # Errors
/// When the branch moved after the action, when its worktree has changes that are not committed, or when
/// git refuses. Nothing changes then. An error of the disk can stop the write of the files halfway.
pub fn apply(project: &Path, order: &Order) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    if settings::is_in_progress(&repo, &order.branch) {
        return Err(Refusal::InProgress("rebase or a bisect"));
    }
    match checkout::worktree_of(&repo, &order.branch) {
        None => {}
        Some(folder) => rebase::check_worktree(&folder, order.to).or_error()?,
    }
    let message = format!("undo: moving to {}", order.to);
    return rebase::finish(&repo, &order.branch, [order.from, order.to], &message);
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::build::CheckoutBuilder;
    use git2::{
        Repository,
        Signature,
    };
    use tempfile::TempDir;

    use super::*;

    /// Commits the file `f` with this text on `main`.
    fn commit(repo: &Repository, text: &str) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        let blob = repo.blob(text.as_bytes()).unwrap();
        builder.insert("f", blob, 0o100_644_i32).unwrap();
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let ann = Signature::now("Ann", "ann@example.invalid").unwrap();
        let parent = repo
            .head()
            .ok()
            .map(|head| return head.peel_to_commit().unwrap());
        let parents: Vec<_> = parent.iter().collect();
        let oid = repo
            .commit(Some("HEAD"), &ann, &ann, text, &tree, &parents)
            .unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        return oid;
    }

    #[test]
    fn the_branch_goes_back_with_its_files_and_only_when_it_did_not_move() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        let [first, second] = ["first", "second"].map(|text| return commit(&repo, text));
        let order = Order {
            branch: "main".to_owned(),
            from: second,
            to: first,
        };
        fs::write(dir.path().join("f"), "mine").unwrap();
        let changed = apply(dir.path(), &order).unwrap_err();
        assert!(matches!(changed, Refusal::Uncommitted(_)), "{changed}");
        fs::write(dir.path().join("f"), "second").unwrap();
        apply(dir.path(), &order).unwrap();
        assert_eq!(repo.refname_to_id("refs/heads/main").unwrap(), first);
        assert_eq!(fs::read_to_string(dir.path().join("f")).unwrap(), "first");
        let again = apply(dir.path(), &order).unwrap_err();
        assert!(matches!(again, Refusal::Moved), "{again}");
    }
}
