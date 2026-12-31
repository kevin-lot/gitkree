//! Stages and unstages the files of a worktree, as `git add` and `git restore --staged`.
//! Only the index changes: the files on the disk stay.

use std::path::Path;

use git2::AttrCheckFlags;
use git2::AttrValue;
use git2::ErrorCode;
use git2::Index;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::changes;
use crate::changes::ChangedFile;
use crate::changes::FilesError;
use crate::git;
use crate::git::OpenError;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;

/// What the index gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Stage,
    Unstage,
}

/// The files of an order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Files {
    /// All the files of the list: the unstaged files to stage, without the conflicts, or the staged files to unstage.
    All,
    One(ChangedFile),
}

/// Why the index does not change.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error(transparent)]
    Files(#[from] FilesError),
    /// libgit2 does not run the drivers: the index would get the file without its filter.
    #[error("{path} uses the filter {driver}, and gitkree does not run filters: stage it with git")]
    Filter { driver: String, path: RepoFilePath },
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error(transparent)]
    Open(#[from] OpenError),
}

/// A change of the index of a worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub action: Action,
    pub files: Files,
    /// The folder of the worktree.
    pub worktree: WorktreePath,
}

/// Changes the index of the worktree of the order, and gives the number of the paths that change.
///
/// # Errors
/// When a file uses a filter with a driver, or when git refuses. Nothing changes then.
pub fn apply(order: &Order) -> Result<usize, Refusal> {
    let repo = git::open(&order.worktree).or_error()?;
    let files = files_of(order).or_error()?;
    match order.action {
        Action::Stage => return stage(&repo, &order.worktree, &files),
        Action::Unstage => return unstage(&repo, &files),
    }
}

/// The filter of a file, when the config has a driver for it with one of the `keys`.
pub(crate) fn filter_driver(
    repo: &Repository,
    path: &RepoFilePath,
    keys: &[&str],
) -> Result<Option<String>, git2::Error> {
    let value = repo
        .get_attr_bytes(
            path.as_path(),
            "filter",
            AttrCheckFlags::FILE_THEN_INDEX,
        )
        .or_error()?;
    let driver = match AttrValue::from_bytes(value) {
        AttrValue::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        AttrValue::False | AttrValue::True | AttrValue::Unspecified => return Ok(None),
        AttrValue::String(text) => text.to_owned(),
    };
    let config = repo.config().or_error()?;
    let has_driver = keys.iter().any(|key| {
        return config.get_entry(&format!("filter.{driver}.{key}")).is_ok();
    });
    return Ok(has_driver.then_some(driver));
}

/// A file or a link that git does not track, in place of a folder of the path.
pub(crate) fn folder_in_the_way(
    worktree: &WorktreePath,
    path: &RepoFilePath,
    index: &Index,
) -> Option<RepoFilePath> {
    return path
        .as_path()
        .ancestors()
        .skip(1)
        // The last one is the worktree
        .filter(|folder| return !folder.as_os_str().is_empty())
        .filter(|folder| return index.get_path(folder, 0).is_none())
        .find(|folder| {
            let found = worktree.as_path().join(folder).symlink_metadata();
            return found.is_ok_and(|data| return !data.is_dir());
        })
        .map(RepoFilePath::new);
}

/// A link counts, also when its target is missing.
pub(crate) fn is_on_disk(
    folder: &WorktreePath,
    path: &RepoFilePath,
) -> bool {
    return folder.as_path().join(path.as_path()).symlink_metadata().is_ok();
}

/// The paths of a file in the index: a renamed file has its old path too.
pub(crate) fn paths_of(file: &ChangedFile) -> impl Iterator<Item = &RepoFilePath> {
    return [Some(&file.path), file.old_path.as_ref()].into_iter().flatten();
}

/// The files of the order. "All" reads the lists again: they can be different from the ones on the
/// screen.
fn files_of(order: &Order) -> Result<Vec<ChangedFile>, FilesError> {
    match &order.files {
        Files::All => return listed(order),
        Files::One(file) => return Ok(vec![file.clone()]),
    }
}

/// All the files of the list of the action: the unstaged files to stage, or the staged files.
fn listed(order: &Order) -> Result<Vec<ChangedFile>, FilesError> {
    let status = changes::uncommitted_files(&order.worktree).or_error()?;
    match order.action {
        // The user resolves the files in conflict one by one
        Action::Stage => {
            return Ok(status
                .unstaged
                .into_iter()
                .filter(|file| return !file.kind.is_conflict())
                .collect());
        }
        Action::Unstage => return Ok(status.staged),
    }
}

/// Refuses a file whose filter has a driver, such as Git LFS: the index would get the file as it is
/// on the disk.
fn refuse_filter(
    repo: &Repository,
    path: &RepoFilePath,
) -> Result<(), Refusal> {
    match filter_driver(repo, path, &["clean", "process"])
        .map_err(Refusal::Git)
        .or_error()?
    {
        None => return Ok(()),
        Some(driver) => {
            return Err(Refusal::Filter {
                driver,
                path: path.clone(),
            });
        }
    }
}

/// Puts the text of each file on the disk in the index, or removes a file that is not on the disk.
fn stage(
    repo: &Repository,
    folder: &WorktreePath,
    files: &[ChangedFile],
) -> Result<usize, Refusal> {
    // A removal from the index runs no filter
    for file in files.iter().filter(|file| return is_on_disk(folder, &file.path)) {
        refuse_filter(repo, &file.path).or_error()?;
    }
    let mut index = repo.index().map_err(Refusal::Git).or_error()?;
    let mut count: usize = 0;
    for path in files.iter().flat_map(paths_of) {
        stage_path(&mut index, folder, path).map_err(Refusal::Git).or_error()?;
        count = count.saturating_add(1);
    }
    index.write().map_err(Refusal::Git).or_error()?;
    return Ok(count);
}

fn stage_path(
    index: &mut Index,
    folder: &WorktreePath,
    path: &RepoFilePath,
) -> Result<(), git2::Error> {
    if is_on_disk(folder, path) {
        return index.add_path(path.as_path());
    }
    match index.remove_path(path.as_path()) {
        Err(error) if error.code() == ErrorCode::NotFound => return Ok(()),
        Err(error) => return Err(error),
        Ok(()) => return Ok(()),
    }
}

/// Puts the text of the last commit of each file back in the index. Without a commit, the files
/// leave the index.
fn unstage(
    repo: &Repository,
    files: &[ChangedFile],
) -> Result<usize, Refusal> {
    let paths: Vec<&Path> = files.iter().flat_map(paths_of).map(RepoFilePath::as_path).collect();
    if paths.is_empty() {
        return Ok(0);
    }
    let head = match repo.head() {
        Err(error) if error.code() == ErrorCode::UnbornBranch => None,
        Err(error) => return Err(Refusal::Git(error)),
        Ok(head) => Some(head.peel_to_commit().map_err(Refusal::Git).or_error()?),
    };
    repo.reset_default(
        head.as_ref().map(|commit| return commit.as_object()),
        &paths,
    )
    .map_err(Refusal::Git)
    .or_error()?;
    return Ok(paths.len());
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::changes::ChangeKind;
    use crate::changes::WorktreeStatus;
    use crate::fixture::TestRepository;

    #[test]
    fn a_deleted_file_with_a_filter_driver_can_be_staged() {
        let TestRepository { dir, repo } = committed();
        fs::write(
            dir.path().join(".gitattributes"),
            "gone filter=lfs\n",
        )
        .unwrap();
        repo.config()
            .unwrap()
            .set_str(
                "filter.lfs.clean",
                "git-lfs clean -- %f",
            )
            .unwrap();
        fs::remove_file(dir.path().join("gone")).unwrap();
        let one = Files::One(file("gone", ChangeKind::Deleted));
        assert_eq!(
            apply(&order(&dir, Action::Stage, one)).unwrap(),
            1
        );
        assert_eq!(paths(&status(&dir).staged), ["gone"]);
    }

    #[test]
    fn a_file_with_a_filter_driver_is_refused() {
        let TestRepository { dir, repo } = committed();
        fs::write(
            dir.path().join(".gitattributes"),
            "*.bin filter=lfs\n",
        )
        .unwrap();
        repo.config()
            .unwrap()
            .set_str(
                "filter.lfs.clean",
                "git-lfs clean -- %f",
            )
            .unwrap();
        fs::write(dir.path().join("big.bin"), "large").unwrap();
        let error = apply(&order(
            &dir,
            Action::Stage,
            Files::One(file("big.bin", ChangeKind::Added)),
        ))
        .unwrap_err();
        assert!(
            matches!(&error, Refusal::Filter { driver, path } if driver == "lfs" && path.as_path() == Path::new("big.bin")),
            "{error}"
        );
        assert_eq!(
            paths(&status(&dir).staged),
            Vec::<String>::new(),
            "nothing changes"
        );
    }

    /// A repository with one commit of the files `f` and `gone`.
    fn committed() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        for name in ["f", "gone"] {
            fs::write(dir.path().join(name), name).unwrap();
        }
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("f")).unwrap();
        index.add_path(Path::new("gone")).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        repo.commit(
            Some("HEAD"),
            &author,
            &author,
            "first",
            &tree,
            &[],
        )
        .unwrap();
        drop(tree);
        return TestRepository { dir, repo };
    }

    fn file(
        path: &str,
        kind: ChangeKind,
    ) -> ChangedFile {
        return ChangedFile {
            kind,
            old_path: None,
            path: RepoFilePath::new(path),
        };
    }

    fn order(
        dir: &TempDir,
        action: Action,
        files: Files,
    ) -> Order {
        return Order {
            action,
            files,
            worktree: WorktreePath::new(dir.path()),
        };
    }

    fn paths(files: &[ChangedFile]) -> Vec<String> {
        return files.iter().map(|file| return file.path.to_string()).collect();
    }

    #[test]
    fn stage_all_and_unstage_all_move_the_lists() {
        let TestRepository { dir, .. } = committed();
        fs::write(dir.path().join("f"), "changed").unwrap();
        fs::write(dir.path().join("new"), "new").unwrap();
        fs::remove_file(dir.path().join("gone")).unwrap();
        assert_eq!(
            apply(&order(&dir, Action::Stage, Files::All)).unwrap(),
            3
        );
        let staged = status(&dir);
        assert_eq!(
            paths(&staged.staged),
            ["f", "gone", "new"]
        );
        assert_eq!(
            staged.unstaged,
            Vec::<ChangedFile>::new()
        );
        assert_eq!(
            apply(&order(
                &dir,
                Action::Unstage,
                Files::All
            ))
            .unwrap(),
            3
        );
        let unstaged = status(&dir);
        assert_eq!(
            unstaged.staged,
            Vec::<ChangedFile>::new()
        );
        assert_eq!(
            paths(&unstaged.unstaged),
            ["f", "gone", "new"]
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("f")).unwrap(),
            "changed"
        );
    }

    #[test]
    fn stage_one_file_leaves_the_others() {
        let TestRepository { dir, .. } = committed();
        fs::write(dir.path().join("f"), "changed").unwrap();
        fs::write(dir.path().join("new"), "new").unwrap();
        let one = Files::One(file("new", ChangeKind::Added));
        assert_eq!(
            apply(&order(&dir, Action::Stage, one)).unwrap(),
            1
        );
        let after = status(&dir);
        assert_eq!(paths(&after.staged), ["new"]);
        assert_eq!(paths(&after.unstaged), ["f"]);
    }

    fn status(dir: &TempDir) -> WorktreeStatus {
        return changes::uncommitted_files(&WorktreePath::new(dir.path())).unwrap();
    }

    #[test]
    fn unstage_a_renamed_file_puts_back_its_old_path() {
        let TestRepository { dir, .. } = committed();
        fs::rename(
            dir.path().join("f"),
            dir.path().join("moved"),
        )
        .unwrap();
        apply(&order(&dir, Action::Stage, Files::All)).unwrap();
        let renamed = status(&dir).staged;
        assert!(
            matches!(renamed.as_slice(), [file] if file.kind == ChangeKind::Renamed),
            "{renamed:?}"
        );
        let one = Files::One(renamed.into_iter().next().unwrap());
        assert_eq!(
            apply(&order(&dir, Action::Unstage, one)).unwrap(),
            2
        );
        assert_eq!(
            status(&dir).staged,
            Vec::<ChangedFile>::new()
        );
    }

    #[test]
    fn unstage_works_before_the_first_commit() {
        let dir = TempDir::new().unwrap();
        Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("first"), "text").unwrap();
        let one = Files::One(file("first", ChangeKind::Added));
        apply(&order(&dir, Action::Stage, one.clone())).unwrap();
        assert_eq!(paths(&status(&dir).staged), ["first"]);
        apply(&order(&dir, Action::Unstage, one)).unwrap();
        assert_eq!(
            status(&dir).staged,
            Vec::<ChangedFile>::new()
        );
    }
}
