//! Moves a local branch from one commit to another one, with a line in its reflog. A branch that is not at its old
//! commit any more, or that a different process locks, stays where it is.

use git2::Oid;
use git2::Repository;
use git2::Transaction;
use gitkree_exit::OrError as _;

use crate::checkout;
use crate::checkout::SwitchError;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::paths::WorktreePath;

/// Why a branch does not move.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("cannot write the files: {0}")]
    Checkout(#[source] SwitchError),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("the branch moved after the confirmation: start again")]
    Moved,
    #[error(transparent)]
    Open(#[from] OpenError),
}

/// The move of a branch. The caller checks before that its worktree permits it.
pub(crate) struct BranchMove<'order> {
    pub branch: &'order BranchName,
    /// The text for the reflog.
    pub message: &'order str,
    pub new: Oid,
    /// The commit that the branch must still have.
    pub old: Oid,
}

impl BranchMove<'_> {
    /// Moves the branch only: the index and the files of its worktree stay.
    pub(crate) fn branch_only(
        &self,
        repo: &Repository,
    ) -> Result<(), Refusal> {
        repo.find_commit(self.new).map_err(Refusal::Git).or_error()?;
        let lock = self.lock(repo).or_error()?;
        return self.write(lock).map_err(Refusal::Git);
    }

    /// Puts the new files in the worktree of the branch, when it has one, then moves the branch.
    pub(crate) fn with_files(
        &self,
        repo: &Repository,
    ) -> Result<(), Refusal> {
        match checkout::worktree_of(repo, self.branch) {
            None => return self.branch_only(repo),
            Some(folder) => return self.in_worktree(&folder),
        }
    }

    fn in_worktree(
        &self,
        folder: &WorktreePath,
    ) -> Result<(), Refusal> {
        let linked = git::open(folder).or_error()?;
        let commit = linked.find_commit(self.new).map_err(Refusal::Git).or_error()?;
        // Before the files: a branch that cannot move must not leave the new files behind
        let lock = self.lock(&linked).or_error()?;
        checkout::checkout(&linked, &commit)
            .map_err(Refusal::Checkout)
            .or_error()?;
        return self.write(lock).map_err(Refusal::Git);
    }

    /// Locks the branch, then checks its commit: git cannot move it between the check and the write.
    fn lock<'repo>(
        &self,
        repo: &'repo Repository,
    ) -> Result<Transaction<'repo>, Refusal> {
        let full = self.branch.full();
        let mut lock = repo.transaction().map_err(Refusal::Git).or_error()?;
        lock.lock_ref(full.as_str()).map_err(Refusal::Git).or_error()?;
        let current = repo.refname_to_id(full.as_str()).map_err(Refusal::Git).or_error()?;
        if current != self.old {
            return Err(Refusal::Moved);
        }
        return Ok(lock);
    }

    /// Moves the branch that `lock` holds.
    fn write(
        &self,
        mut lock: Transaction<'_>,
    ) -> Result<(), git2::Error> {
        lock.set_target(
            self.branch.full().as_str(),
            self.new,
            None,
            self.message,
        )
        .or_error()?;
        return lock.commit();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::fixture::TestHistory;
    use crate::fixture::branch_name;
    use crate::fixture::history;

    type Run = fn(&BranchMove<'_>, &Repository) -> Result<(), Refusal>;

    const RUNS: [Run; 2] = [
        |order, repo| return order.branch_only(repo),
        |order, repo| return order.with_files(repo),
    ];

    #[test]
    fn a_branch_moves_with_its_files_or_without_them() {
        for (run, expected) in RUNS.into_iter().zip(["second", "first"]) {
            let TestHistory {
                commits: [first, second],
                dir,
                repo,
            } = history();
            let branch = branch_name("main");
            run(&order(&branch, second, first), &repo).unwrap();
            assert_eq!(tip(&repo, &branch), first);
            assert_eq!(
                fs::read_to_string(dir.path().join("f")).unwrap(),
                expected
            );
            let log = repo.reflog(branch.full().as_str()).unwrap();
            let line = log.get(0).unwrap();
            assert_eq!(
                (line.id_old(), line.id_new()),
                (second, first)
            );
            assert_eq!(
                line.message().unwrap(),
                Some("test: a move")
            );
        }
    }

    #[test]
    fn a_branch_that_cannot_move_keeps_its_files() {
        let TestHistory {
            commits: [first, second],
            dir,
            repo,
        } = history();
        let branch = branch_name("main");
        let refused = |old: Oid, new: Oid| {
            return RUNS.map(|run| {
                let error = run(&order(&branch, old, new), &repo).unwrap_err();
                assert_eq!(tip(&repo, &branch), second);
                assert_eq!(
                    fs::read_to_string(dir.path().join("f")).unwrap(),
                    "second"
                );
                return error;
            });
        };
        for error in refused(first, first) {
            assert!(
                matches!(error, Refusal::Moved),
                "{error}"
            );
        }
        let lost = Oid::from_bytes(&[7; 20]).unwrap();
        for error in refused(second, lost) {
            assert!(
                matches!(error, Refusal::Git(_)),
                "{error}"
            );
        }
        fs::write(
            repo.path().join("refs/heads/main.lock"),
            "",
        )
        .unwrap();
        for error in refused(second, first) {
            assert!(
                matches!(error, Refusal::Git(_)),
                "{error}"
            );
        }
    }

    #[test]
    fn a_branch_without_a_worktree_only_moves() {
        for run in RUNS {
            let TestHistory {
                commits: [first, second],
                dir,
                repo,
            } = history();
            let branch = branch_name("free");
            repo.branch(
                "free",
                &repo.find_commit(second).unwrap(),
                false,
            )
            .unwrap();
            run(&order(&branch, second, first), &repo).unwrap();
            assert_eq!(tip(&repo, &branch), first);
            assert_eq!(
                tip(&repo, &branch_name("main")),
                second,
                "main stays"
            );
            assert_eq!(
                fs::read_to_string(dir.path().join("f")).unwrap(),
                "second"
            );
        }
    }

    const fn order(
        branch: &BranchName,
        old: Oid,
        new: Oid,
    ) -> BranchMove<'_> {
        return BranchMove {
            branch,
            message: "test: a move",
            new,
            old,
        };
    }

    fn tip(
        repo: &Repository,
        branch: &BranchName,
    ) -> Oid {
        return repo.refname_to_id(branch.full().as_str()).unwrap();
    }
}
