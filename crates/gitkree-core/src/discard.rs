//! Discards the changes of a file that are not staged, as `git restore` and `git clean`. git has no copy of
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

/// Why the file does not change.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// libgit2 reads it as an escape, and finds no file.
    #[error("its name has a backslash: discard it with git")]
    Backslash,
    /// The user confirmed another effect.
    #[error("its state changed since the question")]
    Changed,
    #[error("cannot delete it: {0}")]
    Delete(#[source] io::Error),
    #[error("it has a `working-tree-encoding`, which gitkree does not know: discard it with git")]
    Encoding,
    #[error(transparent)]
    Files(#[from] FilesError),
    /// libgit2 does not run the drivers: the disk would get the file without its filter.
    #[error("it uses the filter {0}, and gitkree does not run filters: discard it with git")]
    Filter(String),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("{0} is in the way")]
    InTheWay(RepoFilePath),
    /// The write would make the file empty.
    #[error("the index has its name but not its text: unstage it first")]
    NoText,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("the repository uses a sparse checkout: discard it with git")]
    Sparse,
}

/// The file to discard, and the effect that the user confirms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub effect: Effect,
    pub path: RepoFilePath,
    /// The folder of the worktree.
    pub worktree: WorktreePath,
}

impl Order {
    /// The order for an unstaged file of a worktree with this status.
    #[must_use = "it only makes a value"]
    pub fn new(
        worktree: &WorktreePath,
        file: &ChangedFile,
        status: &WorktreeStatus,
    ) -> Self {
        return Self {
            effect: Effect::of(file, status),
            path: file.path.clone(),
            worktree: worktree.clone(),
        };
    }
}

/// Discards the changes of the file of the order. The staged changes stay.
///
/// # Errors
/// When the effect is not the one of the order any more, or when git refuses. Nothing changes then.
pub fn apply(order: &Order) -> Result<(), Refusal> {
    let repo = git::open(&order.worktree).or_error()?;
    let status = changes::uncommitted_files(&order.worktree).or_error()?;
    let effect = status
        .not_staged()
        .iter()
        .find(|file| return file.path == order.path)
        .map(|file| return Effect::of(file, &status));
    if effect != Some(order.effect) {
        return Err(Refusal::Changed);
    }
    let mut index = repo.index().map_err(Refusal::Git).or_error()?;
    match order.effect {
        Effect::Delete => {
            return fs::remove_file(order.worktree.as_path().join(order.path.as_path())).map_err(Refusal::Delete);
        }
        Effect::LastCommit | Effect::Staged => return restore(&repo, order, &mut index),
    }
}

/// True after `git add --intent-to-add`: the index has the path, but not the text.
fn has_no_text(
    order: &Order,
    index: &Index,
) -> bool {
    return index.get_path(order.path.as_path(), 0).is_some_and(|entry| {
        return IndexEntryExtendedFlag::from_bits_truncate(entry.flags_extended)
            .contains(IndexEntryExtendedFlag::INTENT_TO_ADD);
    });
}

/// What the write of the file would delete, or a link that it would follow out of the worktree.
fn in_the_way_of(
    order: &Order,
    index: &Index,
) -> Option<RepoFilePath> {
    let is_folder = order
        .worktree
        .as_path()
        .join(order.path.as_path())
        .symlink_metadata()
        .is_ok_and(|data| return data.is_dir());
    if is_folder {
        return Some(order.path.clone());
    }
    return stage::folder_in_the_way(&order.worktree, &order.path, index);
}

/// Refuses a file that libgit2 cannot write as git does. Nothing is written yet.
fn refuse(
    repo: &Repository,
    order: &Order,
    index: &Index,
) -> Result<(), Refusal> {
    if checkout::is_sparse(repo) {
        return Err(Refusal::Sparse);
    }
    let has_backslash = order.path.as_path().as_os_str().as_encoded_bytes().contains(&b'\\');
    if has_backslash {
        return Err(Refusal::Backslash);
    }
    let driver = stage::filter_driver(repo, &order.path, &DRIVER_KEYS)
        .map_err(Refusal::Git)
        .or_error()?;
    match driver {
        None => {}
        Some(name) => return Err(Refusal::Filter(name)),
    }
    let encoding = repo
        .get_attr_bytes(
            order.path.as_path(),
            "working-tree-encoding",
            AttrCheckFlags::FILE_THEN_INDEX,
        )
        .map_err(Refusal::Git)
        .or_error()?;
    match AttrValue::from_bytes(encoding) {
        AttrValue::Bytes(_) | AttrValue::String(_) => return Err(Refusal::Encoding),
        AttrValue::False | AttrValue::True | AttrValue::Unspecified => {}
    }
    if has_no_text(order, index) {
        return Err(Refusal::NoText);
    }
    match in_the_way_of(order, index) {
        None => {}
        Some(path) => return Err(Refusal::InTheWay(path)),
    }
    // libgit2 does not download the missing text of a partial clone
    let entry = index
        .get_path(order.path.as_path(), 0)
        .ok_or(Refusal::Changed)
        .or_error()?;
    return repo.find_blob(entry.id).map(|_| {}).map_err(Refusal::Git);
}

/// Writes the file of the index on the disk.
fn restore(
    repo: &Repository,
    order: &Order,
    index: &mut Index,
) -> Result<(), Refusal> {
    refuse(repo, order, index).or_error()?;
    // libgit2 writes through a link, in its target
    if stage::is_on_disk(&order.worktree, &order.path) {
        fs::remove_file(order.worktree.as_path().join(order.path.as_path()))
            .map_err(Refusal::Delete)
            .or_error()?;
    }
    let mut options = CheckoutBuilder::new();
    options
        .disable_pathspec_match(true)
        .force()
        // The index can have the lock of another command, after the write of the file
        .update_index(false)
        .path(order.path.as_path())
        .map_err(Refusal::Git)
        .or_error()?;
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
        assert_eq!(order.effect, Effect::Staged);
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
            matches!(apply(&old), Err(Refusal::Changed)),
            "staged"
        );
        write(&test, "f", "changed again");
        assert!(
            matches!(apply(&old), Err(Refusal::Changed)),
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
            matches!(&refusal, Refusal::Filter(name) if name == "lfs"),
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
            Err(Refusal::Encoding)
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
            matches!(refusal, Refusal::Backslash),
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
        assert_eq!(order.effect, Effect::Delete);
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
            matches!(refusal, Refusal::NoText),
            "{refusal}"
        );
        assert_eq!(read(&test, "new"), "new");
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
        return Order::new(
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
