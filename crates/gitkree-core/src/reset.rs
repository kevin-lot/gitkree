//! Moves a local branch to a commit, as `git reset --soft`: the index and the files stay.
//! So no file is lost, and the reflog of the branch keeps the old commit.

use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::branch_move;
use crate::branch_move::BranchMove;
use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::paths::ProjectPath;
use crate::paths::WorktreePath;

/// Why a reset is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// The operation of git that is not finished in the worktree of the branch.
    #[error("a {0} is in progress: finish it first")]
    InProgress(&'static str),
    #[error(transparent)]
    Move(#[from] branch_move::Refusal),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("the branch is already at this commit")]
    UpToDate,
}

/// A reset that the user confirmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub branch: BranchName,
    /// The commit that the branch moves to.
    pub target: Oid,
    /// The last commit of the branch when the user confirmed.
    pub tip: Oid,
}

/// Moves the branch of the order from its tip to its target.
///
/// # Errors
/// When the branch moved, or when an operation of git is in progress. Nothing changes then.
pub fn soft(
    project: &ProjectPath,
    order: &Order,
) -> Result<(), Refusal> {
    let Order { branch, target, tip } = order;
    if tip == target {
        return Err(Refusal::UpToDate);
    }
    let repo = git::open_main(project).or_error()?;
    match checkout::worktree_of(&repo, branch) {
        None => {}
        Some(folder) => check_worktree(&folder).or_error()?,
    }
    let message = format!("reset: moving to {target}");
    let branch_move = BranchMove {
        branch,
        message: &message,
        new: *target,
        old: *tip,
    };
    return branch_move.branch_only(&repo).map_err(Refusal::Move);
}

/// Refuses a worktree with an operation of git in progress: git refuses `reset --soft` in a merge.
fn check_worktree(folder: &WorktreePath) -> Result<(), Refusal> {
    let repo: Repository = git::open(folder).or_error()?;
    match checkout::operation(repo.state()) {
        None => return Ok(()),
        Some(name) => return Err(Refusal::InProgress(name)),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::WorktreeAddOptions;

    use super::*;
    use crate::changes;
    use crate::changes::ChangedFile;
    use crate::fixture::TestHistory;
    use crate::fixture::branch_name;
    use crate::fixture::history;

    #[test]
    fn a_branch_in_no_worktree_only_moves() {
        let TestHistory {
            commits: [first, second],
            dir,
            repo,
        } = history();
        repo.branch(
            "free",
            &repo.find_commit(second).unwrap(),
            false,
        )
        .unwrap();
        soft(
            &ProjectPath::new(dir.path()),
            &order("free", second, first),
        )
        .unwrap();
        assert_eq!(
            repo.refname_to_id("refs/heads/free").unwrap(),
            first
        );
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            second,
            "main stays"
        );
    }

    #[test]
    fn a_reset_in_a_linked_worktree_keeps_its_files() {
        let TestHistory {
            commits: [first, second],
            dir,
            repo,
        } = history();
        repo.branch(
            "feature",
            &repo.find_commit(second).unwrap(),
            false,
        )
        .unwrap();
        let folder = dir.path().join(".git/linked");
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = WorktreeAddOptions::new();
        repo.worktree(
            "linked",
            &folder,
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        soft(
            &ProjectPath::new(dir.path()),
            &order("feature", second, first),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(folder.join("f")).unwrap(),
            "second"
        );
        let staged = changes::uncommitted_files(&WorktreePath::new(&folder)).unwrap().staged;
        assert_eq!(
            staged.len(),
            1,
            "the change of second is staged"
        );
        assert_eq!(
            changes::uncommitted_files(&WorktreePath::new(dir.path()))
                .unwrap()
                .staged,
            Vec::<ChangedFile>::new()
        );
    }

    #[test]
    fn a_reset_is_refused_when_it_is_not_safe() {
        let TestHistory {
            commits: [first, second],
            dir,
            repo,
        } = history();
        let moved = soft(
            &ProjectPath::new(dir.path()),
            &order("main", first, first),
        )
        .unwrap_err();
        assert!(
            matches!(moved, Refusal::UpToDate),
            "{moved}"
        );
        let stale = soft(
            &ProjectPath::new(dir.path()),
            &order("main", first, second),
        )
        .unwrap_err();
        assert!(
            matches!(
                stale,
                Refusal::Move(branch_move::Refusal::Moved)
            ),
            "{stale}"
        );
        fs::write(
            dir.path().join(".git/MERGE_HEAD"),
            format!("{first}\n"),
        )
        .unwrap();
        let merging = soft(
            &ProjectPath::new(dir.path()),
            &order("main", second, first),
        )
        .unwrap_err();
        assert!(
            matches!(merging, Refusal::InProgress("merge")),
            "{merging}"
        );
        fs::remove_file(dir.path().join(".git/MERGE_HEAD")).unwrap();
        let lost = Oid::from_bytes(&[7; 20]).unwrap();
        let missing = soft(
            &ProjectPath::new(dir.path()),
            &order("main", second, lost),
        )
        .unwrap_err();
        assert!(
            matches!(
                missing,
                Refusal::Move(branch_move::Refusal::Git(_))
            ),
            "{missing}"
        );
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            second,
            "nothing changes"
        );
    }

    #[test]
    fn a_reset_keeps_the_files_and_stages_the_difference() {
        let TestHistory {
            commits: [first, second],
            dir,
            repo,
        } = history();
        soft(
            &ProjectPath::new(dir.path()),
            &order("main", second, first),
        )
        .unwrap();
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            first
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("f")).unwrap(),
            "second"
        );
        let changes = changes::uncommitted_files(&WorktreePath::new(dir.path())).unwrap();
        assert_eq!(
            changes.staged.len(),
            1,
            "the change of second is staged"
        );
        assert_eq!(
            changes.unstaged,
            Vec::<ChangedFile>::new()
        );
        let reflog = repo.reflog("refs/heads/main").unwrap();
        assert_eq!(
            reflog.get(0).unwrap().id_old(),
            second,
            "the reflog keeps it"
        );
    }

    fn order(
        branch: &str,
        tip: Oid,
        target: Oid,
    ) -> Order {
        return Order {
            branch: branch_name(branch),
            target,
            tip,
        };
    }
}
