//! Moves a local branch to a commit, as `git reset --soft`.
//!
//! The index and the files of its worktree stay: the difference between the old and the new commit
//! shows as staged changes. No file is lost, and the reflog of the branch keeps the old commit.

use std::path::Path;

use git2::{
    Oid,
    Repository,
};
use gitkree_exit::OrError as _;

use crate::checkout;
use crate::git::{
    self,
    LOCAL_PREFIX,
    OpenError,
};
use crate::rebase;

/// Why a reset is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// The operation of git that is not finished in the worktree of the branch.
    #[error("a {0} is in progress: finish it first")]
    InProgress(&'static str),
    #[error("the branch moved after the confirmation: start again")]
    Moved,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("the branch is already at this commit")]
    UpToDate,
}

/// A reset that the user confirmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// The short name of the local branch.
    pub branch: String,
    /// The commit that the branch moves to.
    pub target: Oid,
    /// The last commit of the branch when the user confirmed.
    pub tip: Oid,
}

/// Moves the branch of the order from its tip to its target. The worktree that has the branch keeps
/// its index and its files.
///
/// # Errors
/// When the branch is not at `tip` any more, when it is already at `target`, when its worktree has an
/// operation of git in progress, or when git refuses. Nothing changes then.
pub fn soft(project: &Path, order: &Order) -> Result<(), Refusal> {
    let Order {
        branch,
        target,
        tip,
    } = order;
    if tip == target {
        return Err(Refusal::UpToDate);
    }
    let repo = git::open_main(project).or_error()?;
    let full = format!("{LOCAL_PREFIX}{branch}");
    // The lock first: git cannot move the branch between the check and the write
    let mut lock = rebase::lock_ref(&repo, &full)
        .map_err(Refusal::Git)
        .or_error()?;
    if repo.refname_to_id(&full).map_err(Refusal::Git).or_error()? != *tip {
        return Err(Refusal::Moved);
    }
    repo.find_commit(*target).map_err(Refusal::Git).or_error()?;
    match checkout::worktree_of(&repo, branch) {
        None => {}
        Some(folder) => check_worktree(&folder).or_error()?,
    }
    let message = format!("reset: moving to {target}");
    lock.set_target(&full, *target, None, &message)
        .map_err(Refusal::Git)
        .or_error()?;
    return lock.commit().map_err(Refusal::Git);
}

/// Refuses a worktree with an operation of git in progress: git refuses `reset --soft` in a merge.
fn check_worktree(folder: &Path) -> Result<(), Refusal> {
    let repo: Repository = git::open(folder).or_error()?;
    match checkout::operation(repo.state()) {
        None => return Ok(()),
        Some(name) => return Err(Refusal::InProgress(name)),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::{
        Signature,
        WorktreeAddOptions,
    };
    use tempfile::TempDir;

    use super::*;
    use crate::changes::{
        self,
        ChangedFile,
    };

    /// A repository with its two commits, the oldest one first.
    struct History {
        commits: [Oid; 2],
        dir: TempDir,
        repo: Repository,
    }

    #[test]
    fn a_branch_in_no_worktree_only_moves() {
        let History {
            commits: [first, second],
            dir,
            repo,
        } = history();
        repo.branch("free", &repo.find_commit(second).unwrap(), false)
            .unwrap();
        soft(dir.path(), &order("free", second, first)).unwrap();
        assert_eq!(repo.refname_to_id("refs/heads/free").unwrap(), first);
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            second,
            "main stays"
        );
    }

    #[test]
    fn a_reset_in_a_linked_worktree_keeps_its_files() {
        let History {
            commits: [first, second],
            dir,
            repo,
        } = history();
        repo.branch("feature", &repo.find_commit(second).unwrap(), false)
            .unwrap();
        let folder = dir.path().join(".git/linked");
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = WorktreeAddOptions::new();
        repo.worktree("linked", &folder, Some(options.reference(Some(&reference))))
            .unwrap();
        soft(dir.path(), &order("feature", second, first)).unwrap();
        assert_eq!(fs::read_to_string(folder.join("f")).unwrap(), "second");
        let staged = changes::uncommitted_files(&folder).unwrap().staged;
        assert_eq!(staged.len(), 1, "the change of second is staged");
        assert_eq!(
            changes::uncommitted_files(dir.path()).unwrap().staged,
            Vec::<ChangedFile>::new()
        );
    }

    #[test]
    fn a_reset_is_refused_when_it_is_not_safe() {
        let History {
            commits: [first, second],
            dir,
            repo,
        } = history();
        let moved = soft(dir.path(), &order("main", first, first)).unwrap_err();
        assert!(matches!(moved, Refusal::UpToDate), "{moved}");
        let stale = soft(dir.path(), &order("main", first, second)).unwrap_err();
        assert!(matches!(stale, Refusal::Moved), "{stale}");
        fs::write(dir.path().join(".git/MERGE_HEAD"), format!("{first}\n")).unwrap();
        let merging = soft(dir.path(), &order("main", second, first)).unwrap_err();
        assert!(matches!(merging, Refusal::InProgress("merge")), "{merging}");
        fs::remove_file(dir.path().join(".git/MERGE_HEAD")).unwrap();
        let lost = Oid::from_bytes(&[7; 20]).unwrap();
        let missing = soft(dir.path(), &order("main", second, lost)).unwrap_err();
        assert!(matches!(missing, Refusal::Git(_)), "{missing}");
        assert_eq!(
            repo.refname_to_id("refs/heads/main").unwrap(),
            second,
            "nothing changes"
        );
    }

    #[test]
    fn a_reset_keeps_the_files_and_stages_the_difference() {
        let History {
            commits: [first, second],
            dir,
            repo,
        } = history();
        soft(dir.path(), &order("main", second, first)).unwrap();
        assert_eq!(repo.refname_to_id("refs/heads/main").unwrap(), first);
        assert_eq!(fs::read_to_string(dir.path().join("f")).unwrap(), "second");
        let changes = changes::uncommitted_files(dir.path()).unwrap();
        assert_eq!(changes.staged.len(), 1, "the change of second is staged");
        assert_eq!(changes.unstaged, Vec::<ChangedFile>::new());
        let reflog = repo.reflog("refs/heads/main").unwrap();
        assert_eq!(
            reflog.get(0).unwrap().id_old(),
            second,
            "the reflog keeps it"
        );
    }

    /// A repository whose `main` has the commits `first` then `second`: each one writes the file `f`.
    fn history() -> History {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let mut parent = None;
        let mut oids = Vec::new();
        for text in ["first", "second"] {
            fs::write(dir.path().join("f"), text).unwrap();
            let mut index = repo.index().unwrap();
            index.add_path(Path::new("f")).unwrap();
            index.write().unwrap();
            let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
            let parents: Vec<_> = parent
                .map(|oid| return repo.find_commit(oid).unwrap())
                .into_iter()
                .collect();
            let parents: Vec<_> = parents.iter().collect();
            let oid = repo
                .commit(Some("HEAD"), &author, &author, text, &tree, &parents)
                .unwrap();
            parent = Some(oid);
            oids.push(oid);
        }
        let [first, second] = oids.try_into().unwrap();
        return History {
            commits: [first, second],
            dir,
            repo,
        };
    }

    fn order(branch: &str, tip: Oid, target: Oid) -> Order {
        return Order {
            branch: branch.to_owned(),
            target,
            tip,
        };
    }
}
