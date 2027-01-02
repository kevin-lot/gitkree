//! Discards the changes of files that are not staged, as `git restore` and `git clean`. git has no copy of
//! these changes: the user confirms first.

use std::fs;
use std::io;

use git2::AttrCheckFlags;
use git2::AttrValue;
use git2::Index;
use git2::IndexEntryExtendedFlag;
use git2::Repository;
use git2::build::CheckoutBuilder;
use gitkree_exit::OrError as _;

use crate::changes;
use crate::changes::ChangeKind;
use crate::changes::ChangedFile;
use crate::changes::FilesError;
use crate::changes::WorktreeStatus;
use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;
use crate::stage;

/// The settings of a driver that writes a file on the disk, or that reads it.
const DRIVER_KEYS: [&str; 3] = ["clean", "process", "smudge"];

/// What the file becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The file is new: it leaves the disk.
    Delete,
    LastCommit,
    /// The file has staged changes: they stay.
    Staged,
}

impl Effect {
    fn of(
        file: &ChangedFile,
        status: &WorktreeStatus,
    ) -> Self {
        if file.kind == ChangeKind::Added {
            return Self::Delete;
        }
        if status.staged.iter().any(|staged| return staged.path == file.path) {
            return Self::Staged;
        }
        return Self::LastCommit;
    }
}

/// Why the files do not change.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// libgit2 reads it as an escape, and finds no file.
    #[error("the name of {0} has a backslash: discard it with git")]
    Backslash(RepoFilePath),
    /// The user confirmed another effect.
    #[error("the state of {0} changed since the question")]
    Changed(RepoFilePath),
    #[error("cannot delete {0}: {1}")]
    Delete(RepoFilePath, #[source] io::Error),
    #[error("{0} has a `working-tree-encoding`, which gitkree does not know: discard it with git")]
    Encoding(RepoFilePath),
    #[error(transparent)]
    Files(#[from] FilesError),
    /// libgit2 does not run the drivers: the disk would get the file without its filter.
    #[error("{path} uses the filter {driver}, and gitkree does not run filters: discard it with git")]
    Filter { driver: String, path: RepoFilePath },
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("{0} is in the way")]
    InTheWay(RepoFilePath),
    /// The write would make the file empty.
    #[error("the index has the name of {0} but not its text: unstage it first")]
    NoText(RepoFilePath),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("the repository uses a sparse checkout: discard it with git")]
    Sparse,
}

/// A file to discard, and the effect that the user confirms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub effect: Effect,
    pub path: RepoFilePath,
}

impl File {
    fn of(
        file: &ChangedFile,
        status: &WorktreeStatus,
    ) -> Self {
        return Self {
            effect: Effect::of(file, status),
            path: file.path.clone(),
        };
    }
}

/// The files to discard in a worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub files: Vec<File>,
    /// The folder of the worktree.
    pub worktree: WorktreePath,
}

impl Order {
    /// The order for all the unstaged files of a worktree with this status.
    #[must_use = "it only makes a value"]
    pub fn all(
        worktree: &WorktreePath,
        status: &WorktreeStatus,
    ) -> Self {
        return Self {
            files: status
                .not_staged()
                .iter()
                .map(|file| return File::of(file, status))
                .collect(),
            worktree: worktree.clone(),
        };
    }

    /// The order for an unstaged file of a worktree with this status.
    #[must_use = "it only makes a value"]
    pub fn one(
        worktree: &WorktreePath,
        file: &ChangedFile,
        status: &WorktreeStatus,
    ) -> Self {
        return Self {
            files: vec![File::of(file, status)],
            worktree: worktree.clone(),
        };
    }
}

/// Discards the changes of the files of the order. The staged changes stay.
///
/// # Errors
/// When the effect of a file is not the one of the order any more, or when git refuses a file. It checks each file
/// before the first write: nothing changes then. Only an error of the disk during the writes can leave a part done.
pub fn apply(order: &Order) -> Result<(), Refusal> {
    let repo = git::open(&order.worktree).or_error()?;
    let status = changes::uncommitted_files(&order.worktree).or_error()?;
    for file in &order.files {
        check_effect(file, &status).or_error()?;
    }
    let mut index = repo.index().map_err(Refusal::Git).or_error()?;
    let restored: Vec<&File> = order
        .files
        .iter()
        .filter(|file| return file.effect != Effect::Delete)
        .collect();
    for file in &restored {
        refuse(
            &repo,
            &order.worktree,
            &file.path,
            &index,
        )
        .or_error()?;
    }
    for file in order.files.iter().filter(|file| return file.effect == Effect::Delete) {
        delete(&order.worktree, &file.path).or_error()?;
    }
    return restore(
        &repo,
        &order.worktree,
        &restored,
        &mut index,
    );
}

/// Refuses a file whose effect is not the one that the user confirmed.
fn check_effect(
    file: &File,
    status: &WorktreeStatus,
) -> Result<(), Refusal> {
    let effect = status
        .not_staged()
        .iter()
        .find(|changed| return changed.path == file.path)
        .map(|changed| return Effect::of(changed, status));
    if effect != Some(file.effect) {
        return Err(Refusal::Changed(file.path.clone()));
    }
    return Ok(());
}

/// Deletes a file, or a link without its target.
fn delete(
    worktree: &WorktreePath,
    path: &RepoFilePath,
) -> Result<(), Refusal> {
    return fs::remove_file(worktree.as_path().join(path.as_path()))
        .map_err(|error| return Refusal::Delete(path.clone(), error));
}

/// True after `git add --intent-to-add`: the index has the path, but not the text.
fn has_no_text(
    path: &RepoFilePath,
    index: &Index,
) -> bool {
    return index.get_path(path.as_path(), 0).is_some_and(|entry| {
        return IndexEntryExtendedFlag::from_bits_truncate(entry.flags_extended)
            .contains(IndexEntryExtendedFlag::INTENT_TO_ADD);
    });
}

/// What the write of the file would delete, or a link that it would follow out of the worktree.
fn in_the_way_of(
    worktree: &WorktreePath,
    path: &RepoFilePath,
    index: &Index,
) -> Option<RepoFilePath> {
    let is_folder = worktree
        .as_path()
        .join(path.as_path())
        .symlink_metadata()
        .is_ok_and(|data| return data.is_dir());
    if is_folder {
        return Some(path.clone());
    }
    return stage::folder_in_the_way(worktree, path, index);
}

/// Refuses a file that libgit2 cannot write as git does. Nothing is written yet.
fn refuse(
    repo: &Repository,
    worktree: &WorktreePath,
    path: &RepoFilePath,
    index: &Index,
) -> Result<(), Refusal> {
    if checkout::is_sparse(repo) {
        return Err(Refusal::Sparse);
    }
    let has_backslash = path.as_path().as_os_str().as_encoded_bytes().contains(&b'\\');
    if has_backslash {
        return Err(Refusal::Backslash(path.clone()));
    }
    let driver = stage::filter_driver(repo, path, &DRIVER_KEYS)
        .map_err(Refusal::Git)
        .or_error()?;
    match driver {
        None => {}
        Some(name) => {
            return Err(Refusal::Filter {
                driver: name,
                path: path.clone(),
            });
        }
    }
    let encoding = repo
        .get_attr_bytes(
            path.as_path(),
            "working-tree-encoding",
            AttrCheckFlags::FILE_THEN_INDEX,
        )
        .map_err(Refusal::Git)
        .or_error()?;
    match AttrValue::from_bytes(encoding) {
        AttrValue::Bytes(_) | AttrValue::String(_) => return Err(Refusal::Encoding(path.clone())),
        AttrValue::False | AttrValue::True | AttrValue::Unspecified => {}
    }
    if has_no_text(path, index) {
        return Err(Refusal::NoText(path.clone()));
    }
    match in_the_way_of(worktree, path, index) {
        None => {}
        Some(obstacle) => return Err(Refusal::InTheWay(obstacle)),
    }
    // libgit2 does not download the missing text of a partial clone
    let entry = index
        .get_path(path.as_path(), 0)
        .ok_or_else(|| return Refusal::Changed(path.clone()))
        .or_error()?;
    return repo.find_blob(entry.id).map(|_| {}).map_err(Refusal::Git);
}

/// Writes the files of the index on the disk, with one checkout.
fn restore(
    repo: &Repository,
    worktree: &WorktreePath,
    files: &[&File],
    index: &mut Index,
) -> Result<(), Refusal> {
    // A checkout without a path writes all the files
    if files.is_empty() {
        return Ok(());
    }
    let mut options = CheckoutBuilder::new();
    options
        .disable_pathspec_match(true)
        .force()
        // The index can have the lock of another command, after the write of the files
        .update_index(false);
    for file in files {
        // libgit2 writes through a link, in its target
        if stage::is_on_disk(worktree, &file.path) {
            delete(worktree, &file.path).or_error()?;
        }
        options.path(file.path.as_path()).map_err(Refusal::Git).or_error()?;
    }
    return repo
        .checkout_index(Some(index), Some(&mut options))
        .map_err(Refusal::Git);
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::os::unix::fs::symlink;
    use std::path::Path;
    use std::process::Command;

    use super::*;
    use crate::fixture;
    use crate::fixture::TestHistory;

    #[test]
    fn a_change_goes_back_to_the_last_commit_and_the_other_files_stay() {
        let test = fixture::history();
        write(&test, "f", "changed");
        write(&test, "new", "new");
        apply(&order(&test, "f")).unwrap();
        assert_eq!(read(&test, "f"), "second");
        assert_eq!(read(&test, "new"), "new");
        assert_eq!(unstaged(&test), ["new"]);
    }

    #[test]
    fn a_change_goes_back_to_the_staged_version() {
        let test = fixture::history();
        write(&test, "f", "staged");
        add(&test, "f");
        write(&test, "f", "changed");
        let order = order(&test, "f");
        assert_eq!(
            order.files.first().unwrap().effect,
            Effect::Staged
        );
        apply(&order).unwrap();
        assert_eq!(read(&test, "f"), "staged");
        assert_eq!(
            status(&test).staged.len(),
            1,
            "the staged change stays"
        );
    }

    #[test]
    fn a_deleted_file_comes_back_with_its_folder() {
        let test = fixture::history();
        fs::create_dir_all(test.dir.path().join("src")).unwrap();
        write(&test, "src/a", "a");
        add(&test, "src/a");
        fs::remove_dir_all(test.dir.path().join("src")).unwrap();
        apply(&order(&test, "src/a")).unwrap();
        assert_eq!(read(&test, "src/a"), "a");
    }

    #[test]
    fn a_file_in_the_way_is_refused() {
        let test = fixture::history();
        fs::create_dir_all(test.dir.path().join("src")).unwrap();
        write(&test, "src/a", "a");
        add(&test, "src/a");
        fs::remove_dir_all(test.dir.path().join("src")).unwrap();
        write(&test, "src", "a file of the user");
        let refusal = apply(&order(&test, "src/a")).unwrap_err();
        assert_eq!(refusal.to_string(), "src is in the way");
        assert_eq!(read(&test, "src"), "a file of the user");
    }

    #[test]
    fn a_file_whose_old_text_is_missing_stays() {
        let test = fixture::history();
        write(&test, "f", "changed");
        let entry = test.repo.index().unwrap().get_path(Path::new("f"), 0);
        let id = entry.unwrap().id.to_string();
        let (folder, name) = id.split_at(2);
        let objects = test.repo.path().join("objects");
        fs::remove_file(objects.join(folder).join(name)).unwrap();
        assert!(matches!(
            apply(&order(&test, "f")),
            Err(Refusal::Git(_))
        ));
        assert_eq!(read(&test, "f"), "changed");
    }

    #[test]
    fn a_file_whose_state_changed_since_the_question_is_refused() {
        let test = fixture::history();
        write(&test, "f", "changed");
        let old = order(&test, "f");
        add(&test, "f");
        assert!(
            matches!(apply(&old), Err(Refusal::Changed(_))),
            "staged"
        );
        write(&test, "f", "changed again");
        assert!(
            matches!(apply(&old), Err(Refusal::Changed(_))),
            "in two lists"
        );
        assert_eq!(read(&test, "f"), "changed again");
    }

    #[test]
    fn a_file_with_a_filter_driver_is_refused() {
        let test = fixture::history();
        write(
            &test,
            ".gitattributes",
            "f filter=lfs\n",
        );
        let mut config = test.repo.config().unwrap();
        config
            .set_str(
                "filter.lfs.smudge",
                "git-lfs smudge -- %f",
            )
            .unwrap();
        write(&test, "f", "changed");
        let refusal = apply(&order(&test, "f")).unwrap_err();
        assert!(
            matches!(&refusal, Refusal::Filter { driver, .. } if driver == "lfs"),
            "{refusal}"
        );
        assert_eq!(read(&test, "f"), "changed");
    }

    #[test]
    fn a_file_with_an_encoding_is_refused() {
        let test = fixture::history();
        write(
            &test,
            ".gitattributes",
            "f working-tree-encoding=UTF-16LE\n",
        );
        write(&test, "f", "changed");
        assert!(matches!(
            apply(&order(&test, "f")),
            Err(Refusal::Encoding(_))
        ));
        assert_eq!(read(&test, "f"), "changed");
    }

    #[test]
    fn a_folder_with_files_in_the_way_is_refused() {
        let test = fixture::history();
        fs::remove_file(test.dir.path().join("f")).unwrap();
        fs::create_dir_all(test.dir.path().join("f")).unwrap();
        write(&test, "f/new", "new");
        let refusal = apply(&order(&test, "f")).unwrap_err();
        assert_eq!(refusal.to_string(), "f is in the way");
        assert_eq!(read(&test, "f/new"), "new");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_file_goes_away_and_its_target_stays() {
        let test = fixture::history();
        write(&test, "target", "a file of the user");
        let [file, target] = ["f", "target"].map(|name| return test.dir.path().join(name));
        fs::remove_file(&file).unwrap();
        symlink(&target, &file).unwrap();
        apply(&order(&test, "f")).unwrap();
        assert!(!file.symlink_metadata().unwrap().is_symlink());
        assert_eq!(read(&test, "f"), "second");
        assert_eq!(
            read(&test, "target"),
            "a file of the user"
        );
        fs::remove_file(&file).unwrap();
        fs::hard_link(&target, &file).unwrap();
        apply(&order(&test, "f")).unwrap();
        assert_eq!(read(&test, "f"), "second");
        assert_eq!(
            read(&test, "target"),
            "a file of the user"
        );
    }

    #[test]
    fn a_lock_of_the_index_does_not_stop_a_discard() {
        let test = fixture::history();
        write(&test, "f", "changed");
        write(&test, ".git/index.lock", "");
        apply(&order(&test, "f")).unwrap();
        assert_eq!(read(&test, "f"), "second");
        assert_eq!(unstaged(&test), Vec::<String>::new());
    }

    #[cfg(unix)]
    #[test]
    fn a_name_with_a_backslash_is_refused() {
        let test = fixture::history();
        write(&test, "a\\b", "first");
        add(&test, "a\\b");
        write(&test, "a\\b", "changed");
        let refusal = apply(&order(&test, "a\\b")).unwrap_err();
        assert!(
            matches!(refusal, Refusal::Backslash(_)),
            "{refusal}"
        );
        assert_eq!(read(&test, "a\\b"), "changed");
    }

    #[test]
    fn a_new_file_is_deleted_and_its_name_is_not_a_pattern() {
        let test = fixture::history();
        write(&test, "*", "star");
        write(&test, "new", "new");
        let order = order(&test, "*");
        assert_eq!(
            order.files.first().unwrap().effect,
            Effect::Delete
        );
        apply(&order).unwrap();
        assert_eq!(unstaged(&test), ["new"]);
    }

    #[test]
    fn a_new_file_without_its_text_in_the_index_is_refused() {
        let test = fixture::history();
        write(&test, "new", "new");
        let added = Command::new("git")
            .current_dir(test.dir.path())
            .args(["add", "--intent-to-add", "new"])
            .status()
            .unwrap();
        assert!(added.success());
        let refusal = apply(&order(&test, "new")).unwrap_err();
        assert!(
            matches!(refusal, Refusal::NoText(_)),
            "{refusal}"
        );
        assert_eq!(read(&test, "new"), "new");
    }

    #[test]
    fn a_refused_file_changes_none_of_the_files() {
        let test = fixture::history();
        write(
            &test,
            ".gitattributes",
            "f filter=lfs\n",
        );
        let mut config = test.repo.config().unwrap();
        config
            .set_str(
                "filter.lfs.smudge",
                "git-lfs smudge -- %f",
            )
            .unwrap();
        write(&test, "f", "changed");
        write(&test, "new", "new");
        let order = Order::all(
            &WorktreePath::new(test.dir.path()),
            &status(&test),
        );
        assert_eq!(order.files.len(), 3);
        let refusal = apply(&order).unwrap_err();
        assert!(
            matches!(&refusal, Refusal::Filter { .. }),
            "{refusal}"
        );
        assert_eq!(read(&test, "f"), "changed");
        assert_eq!(
            read(&test, "new"),
            "new",
            "the new file is still there"
        );
        assert_eq!(
            unstaged(&test),
            [".gitattributes", "f", "new"]
        );
    }

    #[test]
    fn a_restored_name_is_not_a_pattern() {
        let test = fixture::history();
        write(&test, "*", "star");
        add(&test, "*");
        write(&test, "*", "changed");
        write(&test, "f", "changed");
        apply(&order(&test, "*")).unwrap();
        assert_eq!(read(&test, "*"), "star");
        assert_eq!(read(&test, "f"), "changed");
    }

    fn add(
        test: &TestHistory,
        name: &str,
    ) {
        let mut index = test.repo.index().unwrap();
        index.add_path(Path::new(name)).unwrap();
        index.write().unwrap();
    }

    #[test]
    fn all_the_unstaged_files_are_discarded_and_the_staged_changes_stay() {
        let test = fixture::history();
        write(&test, "f", "staged");
        add(&test, "f");
        write(&test, "f", "changed");
        write(&test, "new", "new");
        let order = Order::all(
            &WorktreePath::new(test.dir.path()),
            &status(&test),
        );
        apply(&order).unwrap();
        assert_eq!(read(&test, "f"), "staged");
        assert!(!test.dir.path().join("new").exists());
        assert_eq!(unstaged(&test), Vec::<String>::new());
        let staged: Vec<String> = status(&test)
            .staged
            .iter()
            .map(|file| return file.path.to_string())
            .collect();
        assert_eq!(staged, ["f"]);
    }

    fn order(
        test: &TestHistory,
        name: &str,
    ) -> Order {
        let status = status(test);
        let file = status
            .not_staged()
            .iter()
            .find(|file| return file.path == RepoFilePath::new(name))
            .unwrap();
        return Order::one(
            &WorktreePath::new(test.dir.path()),
            file,
            &status,
        );
    }

    fn read(
        test: &TestHistory,
        name: &str,
    ) -> String {
        return fs::read_to_string(test.dir.path().join(name)).unwrap();
    }

    fn status(test: &TestHistory) -> WorktreeStatus {
        return changes::uncommitted_files(&WorktreePath::new(test.dir.path())).unwrap();
    }

    fn unstaged(test: &TestHistory) -> Vec<String> {
        return status(test)
            .unstaged
            .iter()
            .map(|file| return file.path.to_string())
            .collect();
    }

    fn write(
        test: &TestHistory,
        name: &str,
        content: &str,
    ) {
        fs::write(test.dir.path().join(name), content).unwrap();
    }
}
