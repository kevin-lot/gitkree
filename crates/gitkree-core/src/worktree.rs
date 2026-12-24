//! Removes a linked worktree, as `git worktree remove`, and forgets the worktrees whose folder is
//! missing, as `git worktree prune`. The branches stay.

use git2::{
    Repository,
    Worktree,
    WorktreeLockStatus,
    WorktreePruneOptions,
};
use gitkree_exit::OrError as _;

use crate::changes::{
    self,
    FilesError,
};
use crate::checkout;
use crate::git::{
    self,
    OpenError,
};
use crate::paths::{
    self,
    ProjectPath,
    RepoFilePath,
    WorktreePath,
};

/// Why a worktree stays.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error(transparent)]
    Files(#[from] FilesError),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("the worktree is locked: unlock it with git worktree unlock")]
    Locked,
    #[error("{0} is not a linked worktree of the project")]
    NotLinked(WorktreePath),
    #[error(transparent)]
    Open(#[from] OpenError),
    /// gitkree does not see the changes in a submodule.
    #[error("the worktree has submodules: {}: use git", paths::list(.0))]
    Submodules(Vec<RepoFilePath>),
    #[error("the worktree has changes that are not committed: {}", paths::list(.0))]
    Uncommitted(Vec<RepoFilePath>),
}

/// Forgets the linked worktrees whose folder is missing, and gives their number.
/// A locked worktree stays.
///
/// # Errors
/// When the repository cannot be read, or when git refuses.
pub fn prune(project: &ProjectPath) -> Result<usize, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let names = repo.worktrees().map_err(Refusal::Git).or_error()?;
    let mut count: usize = 0;
    for name in names.iter().flatten() {
        let worktree = repo.find_worktree(name).map_err(Refusal::Git).or_error()?;
        // The default options keep a worktree that is valid or locked
        if worktree
            .is_prunable(None)
            .map_err(Refusal::Git)
            .or_error()?
        {
            worktree.prune(None).map_err(Refusal::Git).or_error()?;
            count = count.saturating_add(1);
        }
    }
    return Ok(count);
}

/// Removes the linked worktree in `folder`, and its data in the `.git` folder. Its branch stays.
///
/// # Errors
/// When it is locked, or when it has changes that are not committed. Nothing changes then.
pub fn remove(project: &ProjectPath, folder: &WorktreePath) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    let worktree = linked(&repo, folder)
        .map_err(Refusal::Git)
        .or_error()?
        .ok_or_else(|| return Refusal::NotLinked(folder.clone()))
        .or_error()?;
    match worktree.is_locked().map_err(Refusal::Git).or_error()? {
        WorktreeLockStatus::Locked(_) => return Err(Refusal::Locked),
        WorktreeLockStatus::Unlocked => {}
    }
    let submodules = initialized_submodules(folder).or_error()?;
    if !submodules.is_empty() {
        return Err(Refusal::Submodules(submodules));
    }
    let status = changes::uncommitted_files(folder).or_error()?;
    if !status.is_empty() {
        let mut files: Vec<RepoFilePath> = status
            .staged
            .iter()
            .chain(&status.unstaged)
            .map(|file| return file.path.clone())
            .collect();
        files.sort_unstable();
        files.dedup();
        return Err(Refusal::Uncommitted(files));
    }
    let mut options = WorktreePruneOptions::new();
    options.valid(true).working_tree(true);
    return worktree.prune(Some(&mut options)).map_err(Refusal::Git);
}

/// The paths of the submodules of the worktree in `folder` that have their own repository. As for
/// `git worktree remove`: the removal would delete their changes and their commits.
fn initialized_submodules(folder: &WorktreePath) -> Result<Vec<RepoFilePath>, Refusal> {
    let repo = git::open(folder).or_error()?;
    let submodules = repo.submodules().map_err(Refusal::Git).or_error()?;
    return Ok(submodules
        .iter()
        .filter(|submodule| return submodule.open().is_ok())
        .map(|submodule| return RepoFilePath::new(submodule.path()))
        .collect());
}

/// The linked worktree whose folder is `folder`.
fn linked(repo: &Repository, folder: &WorktreePath) -> Result<Option<Worktree>, git2::Error> {
    let names = repo.worktrees().or_error()?;
    for name in names.iter().flatten() {
        let worktree = repo.find_worktree(name).or_error()?;
        if checkout::same_folder(&WorktreePath::new(worktree.path()), folder) {
            return Ok(Some(worktree));
        }
    }
    return Ok(None);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use git2::{
        Signature,
        WorktreeAddOptions,
    };
    use tempfile::TempDir;

    use super::*;

    /// A repository with a linked worktree in `folder`.
    struct Linked {
        dir: TempDir,
        folder: PathBuf,
        repo: Repository,
    }

    #[test]
    fn a_clean_worktree_is_removed_and_its_branch_stays() {
        let Linked { dir, folder, repo } = with_linked();
        remove(&ProjectPath::new(dir.path()), &WorktreePath::new(&folder)).unwrap();
        assert!(!folder.exists(), "the folder is deleted");
        assert!(repo.find_worktree("linked").is_err(), "git forgets it");
        repo.find_reference("refs/heads/feature").unwrap();
    }

    #[test]
    fn a_missing_folder_is_pruned() {
        let Linked { dir, folder, repo } = with_linked();
        assert_eq!(
            prune(&ProjectPath::new(dir.path())).unwrap(),
            0,
            "a valid worktree stays"
        );
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(prune(&ProjectPath::new(dir.path())).unwrap(), 1);
        assert!(repo.find_worktree("linked").is_err());
    }

    #[test]
    fn a_worktree_with_a_submodule_stays() {
        let Linked { dir, folder, .. } = with_linked();
        let other = TempDir::new().unwrap();
        Repository::init(other.path()).unwrap();
        let linked = Repository::open(&folder).unwrap();
        let url = other.path().to_str().unwrap();
        linked.submodule(url, Path::new("sub"), true).unwrap();
        let refused =
            remove(&ProjectPath::new(dir.path()), &WorktreePath::new(&folder)).unwrap_err();
        assert!(
            matches!(&refused, Refusal::Submodules(paths) if paths == &[RepoFilePath::new("sub")]),
            "{refused}"
        );
        assert!(folder.join("sub").exists(), "nothing changes");
    }

    #[test]
    fn an_unsafe_remove_is_refused() {
        let Linked { dir, folder, repo } = with_linked();
        let main = remove(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
        )
        .unwrap_err();
        assert!(matches!(main, Refusal::NotLinked(_)), "{main}");
        fs::write(folder.join("new"), "mine").unwrap();
        let changed =
            remove(&ProjectPath::new(dir.path()), &WorktreePath::new(&folder)).unwrap_err();
        assert!(
            matches!(&changed, Refusal::Uncommitted(paths) if paths == &[RepoFilePath::new("new")]),
            "{changed}"
        );
        fs::remove_file(folder.join("new")).unwrap();
        repo.find_worktree("linked")
            .unwrap()
            .lock(Some("on a USB disk"))
            .unwrap();
        let locked =
            remove(&ProjectPath::new(dir.path()), &WorktreePath::new(&folder)).unwrap_err();
        assert!(matches!(locked, Refusal::Locked), "{locked}");
        assert!(folder.join("f").exists(), "nothing changes");
    }

    /// A repository with one commit, and a linked worktree `linked` on the branch `feature`.
    fn with_linked() -> Linked {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("f"), "text").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("f")).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let oid = repo
            .commit(Some("HEAD"), &author, &author, "first", &tree, &[])
            .unwrap();
        drop(tree);
        repo.branch("feature", &repo.find_commit(oid).unwrap(), false)
            .unwrap();
        let folder = dir.path().join("linked");
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = WorktreeAddOptions::new();
        repo.worktree("linked", &folder, Some(options.reference(Some(&reference))))
            .unwrap();
        drop(reference);
        return Linked { dir, folder, repo };
    }
}
