//! The files that a commit changes, and the ones that are not committed. It reads the repository:
//! it runs in the worker thread.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use git2::Commit;
use git2::Delta;
use git2::Diff;
use git2::DiffFindOptions;
use git2::DiffOptions;
use git2::ErrorCode;
use git2::FileMode;
use git2::Index;
use git2::IndexEntryExtendedFlag;
use git2::Oid;
use git2::Repository;
use git2::Tree;
use gitkree_exit::OrError as _;

use crate::git;
use crate::git::OpenError;
use crate::git_program::RunError;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;

/// The most pairs of an added and a deleted file to compare, as the default of git
/// (`diff.renameLimit` is 1000 files on each side).
const MAX_COMPARED_PAIRS: usize = 1_000_000;
/// The largest file where the marks of a conflict are searched: the worker reads it at a regular interval.
const MAX_MARKED_SIZE: u64 = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    /// A file in conflict.
    Conflicted {
        /// The file still has the marks of `git` around the two versions.
        has_marks: bool,
    },
    Deleted,
    Modified,
    Renamed,
}

impl ChangeKind {
    #[must_use = "it only reads a value"]
    pub const fn is_conflict(self) -> bool {
        return matches!(self, Self::Conflicted { .. });
    }
}

/// Where the changes of a file come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ChangeSet {
    /// The changes of a commit, compared to its first parent.
    Commit(Oid),
    /// The changes that commits make together: before the oldest one, compared to after the newest one.
    Commits(CommitRange),
    /// The staged changes of the worktree in this folder: its index compared to its last commit.
    Staged(WorktreePath),
    /// The changes of the worktree in this folder that are not staged: its files compared to its
    /// index.
    Unstaged(WorktreePath),
    /// All the changes of the worktree in this folder that are not committed: its files compared to
    /// its last commit.
    Worktree(WorktreePath),
}

impl ChangeSet {
    /// The folder of the worktree of a change set that is not committed.
    #[must_use = "it only reads a value"]
    pub const fn worktree(&self) -> Option<&WorktreePath> {
        match self {
            Self::Commit(_) | Self::Commits(_) => return None,
            Self::Staged(folder) | Self::Unstaged(folder) | Self::Worktree(folder) => {
                return Some(folder);
            }
        }
    }
}

/// Why the changed files cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    #[error("cannot find the commit of each line: {}", .0.message())]
    Blame(#[source] git2::Error),
    #[error("cannot compare the commit with its parent: {}", .0.message())]
    Compare(#[source] git2::Error),
    #[error("cannot compare the files of the worktree with the last commit: {}", .0.message())]
    CompareWorktree(#[source] git2::Error),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("cannot read the commit: {}", .0.message())]
    ReadCommit(#[source] git2::Error),
    #[error("cannot read the last commit of the worktree: {}", .0.message())]
    ReadHead(#[source] git2::Error),
    #[error("cannot read the index of the worktree: {}", .0.message())]
    ReadIndex(#[source] git2::Error),
    #[error("cannot read the parent of the commit: {}", .0.message())]
    ReadParent(#[source] git2::Error),
    #[error(transparent)]
    Start(#[from] RunError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    pub kind: ChangeKind,
    /// The path before the commit, for a renamed file only.
    pub old_path: Option<RepoFilePath>,
    pub path: RepoFilePath,
}

/// Commits that follow each other: each one is the first parent of the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommitRange {
    pub newest: Oid,
    pub oldest: Oid,
}

impl CommitRange {
    #[must_use = "it only makes a value"]
    pub fn change_set(self) -> ChangeSet {
        if self.newest == self.oldest {
            return ChangeSet::Commit(self.newest);
        }
        return ChangeSet::Commits(self);
    }

    /// The range of one commit.
    #[must_use = "it only makes a value"]
    pub const fn one(oid: Oid) -> Self {
        return Self {
            newest: oid,
            oldest: oid,
        };
    }
}

/// The files of a worktree that are not committed, as `git status` gives them. A file that is
/// staged, then changed again, is in the two lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorktreeStatus {
    /// The files whose index is different from the last commit.
    pub staged: Vec<ChangedFile>,
    /// The files whose text on the disk is different from the index, the new files, and the files
    /// in conflict: they are the first ones.
    pub unstaged: Vec<ChangedFile>,
}

impl WorktreeStatus {
    /// The files in conflict: they are the first ones of the unstaged files.
    #[must_use = "it only reads a value"]
    pub fn conflicts(&self) -> &[ChangedFile] {
        return self.unstaged.get(..self.first_unstaged()).unwrap_or_default();
    }

    /// The number of files with a change: a file in the two lists counts one time.
    #[must_use = "it only reads a value"]
    pub fn count(&self) -> usize {
        // The UI counts on each frame: a set keeps the count linear
        let unstaged: HashSet<&RepoFilePath> = self.unstaged.iter().map(|file| return &file.path).collect();
        let staged_only = self
            .staged
            .iter()
            .filter(|staged| return !unstaged.contains(&staged.path))
            .count();
        return staged_only.saturating_add(self.unstaged.len());
    }

    #[must_use = "it only reads a value"]
    pub const fn is_empty(&self) -> bool {
        return self.staged.is_empty() && self.unstaged.is_empty();
    }

    /// The unstaged files without the ones in conflict.
    #[must_use = "it only reads a value"]
    pub fn not_staged(&self) -> &[ChangedFile] {
        return self.unstaged.get(self.first_unstaged()..).unwrap_or_default();
    }

    /// The list of the files of a change set: the staged or the unstaged files.
    #[must_use = "it only makes a value"]
    pub fn of(
        &self,
        change_set: &ChangeSet,
    ) -> &[ChangedFile] {
        match change_set {
            ChangeSet::Commit(_) | ChangeSet::Commits(_) | ChangeSet::Worktree(_) => return &[],
            ChangeSet::Staged(_) => return &self.staged,
            ChangeSet::Unstaged(_) => return &self.unstaged,
        }
    }

    fn first_unstaged(&self) -> usize {
        return self.unstaged.partition_point(|file| return file.kind.is_conflict());
    }
}

/// Gives the files that commits change together, compared to the first parent of the oldest one.
/// `path` is a folder of the repository.
///
/// # Errors
/// When the repository does not have one of the commits.
pub fn changed_files(
    project: &ProjectPath,
    range: CommitRange,
) -> Result<Vec<ChangedFile>, FilesError> {
    let repo = git::open_main(project).or_error()?;
    let mut diff = range_diff(&repo, range, &mut DiffOptions::new()).or_error()?;
    find_renames(&mut diff).map_err(FilesError::Compare).or_error()?;
    return Ok(files_of(&diff));
}

/// Compares the files of a worktree to its last commit, without the index. libgit2 gives no text for a
/// file in conflict when it reads the index.
pub(crate) fn conflict_diff<'repo>(
    repo: &'repo Repository,
    options: &mut DiffOptions,
) -> Result<Diff<'repo>, FilesError> {
    let tree = head_tree(repo).map_err(FilesError::ReadHead).or_error()?;
    set_worktree_options(options);
    return repo
        .diff_tree_to_workdir(tree.as_ref(), Some(options))
        .map_err(FilesError::CompareWorktree);
}

/// Makes one renamed file of an added and a deleted file that are almost the same.
pub(crate) fn find_renames(diff: &mut Diff<'_>) -> Result<(), git2::Error> {
    let mut search = DiffFindOptions::new();
    search.renames(true).exact_match_only(has_too_many_pairs(diff));
    return diff.find_similar(Some(&mut search));
}

/// Compares the newest commit to the first parent of the oldest one. The renamed files are still an added
/// and a deleted file.
pub(crate) fn range_diff<'repo>(
    repo: &'repo Repository,
    range: CommitRange,
    options: &mut DiffOptions,
) -> Result<Diff<'repo>, FilesError> {
    let tree = tree_of(repo, range.newest).map_err(FilesError::ReadCommit).or_error()?;
    let oldest = repo
        .find_commit(range.oldest)
        .map_err(FilesError::ReadCommit)
        .or_error()?;
    let parent_tree = first_parent_tree(&oldest).map_err(FilesError::ReadParent).or_error()?;
    options.include_typechange(true);
    return repo
        .diff_tree_to_tree(
            parent_tree.as_ref(),
            Some(&tree),
            Some(options),
        )
        .map_err(FilesError::Compare);
}

/// Compares the index of a worktree to its last commit: the staged changes. The renamed files are
/// still an added and a deleted file.
pub(crate) fn staged_diff<'repo>(
    repo: &'repo Repository,
    options: &mut DiffOptions,
) -> Result<Diff<'repo>, FilesError> {
    let tree = head_tree(repo).map_err(FilesError::ReadHead).or_error()?;
    let index = repo.index().map_err(FilesError::ReadIndex).or_error()?;
    options.ignore_submodules(true).include_typechange(true);
    return repo
        .diff_tree_to_index(
            tree.as_ref(),
            Some(&index),
            Some(options),
        )
        .map_err(FilesError::CompareWorktree);
}

/// A submodule that the index moves, adds or removes. The lists of the files do not have it.
pub(crate) fn staged_submodule(repo: &Repository) -> Result<Option<RepoFilePath>, FilesError> {
    let tree = head_tree(repo).map_err(FilesError::ReadHead).or_error()?;
    let index = repo.index().map_err(FilesError::ReadIndex).or_error()?;
    let mut options = DiffOptions::new();
    options.ignore_submodules(false).include_typechange(true);
    let diff = repo
        .diff_tree_to_index(
            tree.as_ref(),
            Some(&index),
            Some(&mut options),
        )
        .map_err(FilesError::CompareWorktree)
        .or_error()?;
    return Ok(diff
        .deltas()
        .flat_map(|delta| return [delta.new_file(), delta.old_file()])
        .find(|file| return file.mode() == FileMode::Commit)
        .and_then(|file| return file.path().map(RepoFilePath::new)));
}

/// Gives the staged files of a worktree, and the other files that are not committed.
///
/// # Errors
/// When `worktree` is not the folder of a worktree.
pub fn uncommitted_files(worktree: &WorktreePath) -> Result<WorktreeStatus, FilesError> {
    let repo = git::open(worktree).or_error()?;
    let mut staged = staged_diff(&repo, &mut DiffOptions::new()).or_error()?;
    // As `git status`: only a staged file can have a new name
    find_renames(&mut staged)
        .map_err(FilesError::CompareWorktree)
        .or_error()?;
    let unstaged = unstaged_diff(&repo, &mut DiffOptions::new()).or_error()?;
    let index = repo.index().map_err(FilesError::ReadIndex).or_error()?;
    let mut unstaged_files: Vec<ChangedFile> = files_of(&unstaged)
        .into_iter()
        .filter(|file| {
            return file.kind != ChangeKind::Deleted || !is_skipped(&index, &file.path);
        })
        .map(|file| return with_marks(worktree, file))
        .collect();
    unstaged_files.sort_by_key(|file| return !file.kind.is_conflict());
    return Ok(WorktreeStatus {
        // A file in conflict is not staged yet
        staged: files_of(&staged)
            .into_iter()
            .filter(|file| return !is_in_conflict(&unstaged, &file.path))
            .collect(),
        unstaged: unstaged_files,
    });
}

/// Compares the files of a worktree to its index: the changes that are not staged, and the new
/// files.
pub(crate) fn unstaged_diff<'repo>(
    repo: &'repo Repository,
    options: &mut DiffOptions,
) -> Result<Diff<'repo>, FilesError> {
    let index = repo.index().map_err(FilesError::ReadIndex).or_error()?;
    set_worktree_options(options);
    return repo
        .diff_index_to_workdir(Some(&index), Some(options))
        .map_err(FilesError::CompareWorktree);
}

/// Compares the files of a worktree to its last commit. The index is between the two: a file can be
/// staged or not. The renamed files are still an added and a deleted file.
pub(crate) fn worktree_diff<'repo>(
    repo: &'repo Repository,
    options: &mut DiffOptions,
) -> Result<Diff<'repo>, FilesError> {
    let tree = head_tree(repo).map_err(FilesError::ReadHead).or_error()?;
    set_worktree_options(options);
    return repo
        .diff_tree_to_workdir_with_index(tree.as_ref(), Some(options))
        .map_err(FilesError::CompareWorktree);
}

/// The kind of a change. A change of type (a file that becomes a link) is a modification. A new file that git does not
/// know yet is an added file.
const fn change_kind(status: Delta) -> ChangeKind {
    match status {
        Delta::Added | Delta::Copied | Delta::Untracked => return ChangeKind::Added,
        Delta::Conflicted => return ChangeKind::Conflicted { has_marks: false },
        Delta::Deleted => return ChangeKind::Deleted,
        Delta::Ignored | Delta::Modified | Delta::Typechange | Delta::Unmodified | Delta::Unreadable => {
            return ChangeKind::Modified;
        }
        Delta::Renamed => return ChangeKind::Renamed,
    }
}

/// The changed files of a diff.
fn files_of(diff: &Diff<'_>) -> Vec<ChangedFile> {
    return diff
        .deltas()
        // A staged file that is deleted before its commit
        .filter(|delta| return delta.status() != Delta::Unmodified)
        .filter_map(|delta| {
            let kind = change_kind(delta.status());
            let old_path = match kind {
                ChangeKind::Added | ChangeKind::Conflicted { .. } | ChangeKind::Deleted | ChangeKind::Modified => None,
                ChangeKind::Renamed => delta.old_file().path().map(RepoFilePath::new),
            };
            return delta.new_file().path().map(|new_path| {
                return ChangedFile {
                    kind,
                    old_path,
                    path: RepoFilePath::new(new_path),
                };
            });
        })
        .collect();
}

/// The files of the first parent of a commit. The first commit of a repository has no parent.
fn first_parent_tree<'repo>(commit: &Commit<'repo>) -> Result<Option<Tree<'repo>>, git2::Error> {
    if commit.parent_count() == 0 {
        return Ok(None);
    }
    let parent = commit.parent(0).or_error()?;
    let tree = parent.tree().or_error()?;
    return Ok(Some(tree));
}

/// Tells if the search of the renamed files must compare only their ids: to compare the texts of
/// thousands of files stops the worker for some seconds.
fn has_too_many_pairs(diff: &Diff<'_>) -> bool {
    let count = |status: Delta| {
        return diff.deltas().filter(|delta| return delta.status() == status).count();
    };
    return count(Delta::Added).saturating_mul(count(Delta::Deleted)) > MAX_COMPARED_PAIRS;
}

/// The files of the last commit. A repository without a commit has none.
fn head_tree(repo: &Repository) -> Result<Option<Tree<'_>>, git2::Error> {
    match repo.head() {
        Err(error) if error.code() == ErrorCode::UnbornBranch => return Ok(None),
        Err(error) => return Err(error),
        Ok(head) => return head.peel_to_tree().map(Some),
    }
}

/// Tells if the file is in conflict in a diff of the files of the worktree.
fn is_in_conflict(
    diff: &Diff<'_>,
    path: &RepoFilePath,
) -> bool {
    return diff.deltas().any(|delta| {
        return delta.status() == Delta::Conflicted && delta.new_file().path() == Some(path.as_path());
    });
}

/// Tells if a sparse checkout leaves the file out of the disk. libgit2 gives it as a deleted file.
fn is_skipped(
    index: &Index,
    path: &RepoFilePath,
) -> bool {
    return index.get_path(path.as_path(), 0).is_some_and(|entry| {
        return IndexEntryExtendedFlag::from_bits_truncate(entry.flags_extended).is_skip_worktree();
    });
}

/// Tells if a line of the file starts a conflict. A missing file, a link or a very large file has none.
fn marks_a_conflict(path: &Path) -> bool {
    let is_text = path
        .symlink_metadata()
        .is_ok_and(|data| return data.is_file() && data.len() <= MAX_MARKED_SIZE);
    return is_text
        && fs::read(path).is_ok_and(|bytes| {
            return bytes
                .split(|byte| return *byte == b'\n')
                .any(|line| return line.starts_with(b"<<<<<<< "));
        });
}

fn set_worktree_options(options: &mut DiffOptions) {
    options
        .ignore_submodules(true)
        .include_typechange(true)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true);
}

/// The files of a commit.
fn tree_of(
    repo: &Repository,
    oid: Oid,
) -> Result<Tree<'_>, git2::Error> {
    let commit = repo.find_commit(oid).or_error()?;
    return commit.tree();
}

/// Tells if a file in conflict still has the marks of `git`. The other files stay the same.
fn with_marks(
    worktree: &WorktreePath,
    mut file: ChangedFile,
) -> ChangedFile {
    match &mut file.kind {
        ChangeKind::Added | ChangeKind::Deleted | ChangeKind::Modified | ChangeKind::Renamed => {}
        ChangeKind::Conflicted { has_marks } => {
            *has_marks = marks_a_conflict(&worktree.as_path().join(file.path.as_path()));
        }
    }
    return file;
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use git2::ResetType;
    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestFile;
    use crate::fixture::TestRepository;
    use crate::fixture::text_file;

    #[test]
    fn a_commit_gives_its_added_deleted_modified_and_renamed_files() {
        let TestRepository { dir, repo } = repository();
        let text = "a text\nthat is long enough\nfor the search of the renamed files\n";
        let before = [
            text_file("gone", "gone"),
            text_file("kept", "kept"),
            text_file("old", text),
            text_file("same", "same"),
        ];
        let root = commit(&repo, &before, &[]);
        let after = [
            text_file("kept", "changed"),
            text_file("new", text),
            text_file("same", "same"),
            text_file("start", "start"),
        ];
        let next = commit(&repo, &after, &[root]);
        assert_eq!(
            changed_files(
                &ProjectPath::new(dir.path()),
                CommitRange::one(next)
            )
            .unwrap(),
            [
                file(ChangeKind::Deleted, None, "gone"),
                file(ChangeKind::Modified, None, "kept"),
                file(ChangeKind::Renamed, Some("old"), "new"),
                file(ChangeKind::Added, None, "start"),
            ]
        );
    }

    #[test]
    fn a_huge_commit_gives_only_the_renamed_files_with_the_same_text() {
        let TestRepository { dir, repo } = repository();
        let text = "a text\nthat is long enough\nfor the search of the renamed files\n";
        let changed_text = format!("{text}one more line\n");
        let names = |side: &str| -> Vec<String> {
            return (0_u16..1000).map(|number| return format!("{side}{number}")).collect();
        };
        let (old_names, new_names) = (names("old"), names("new"));
        let with = |list: &[String], others: [TestFile<'_>; 2]| {
            let files: Vec<TestFile<'_>> = list
                .iter()
                .map(|name| return text_file(name, name))
                .chain(others)
                .collect();
            return files_tree(&repo, &files);
        };
        let before = with(
            &old_names,
            [
                text_file("a_same", "same"),
                text_file("a_text", text),
            ],
        );
        let after = with(
            &new_names,
            [
                text_file("b_same", "same"),
                text_file("b_text", &changed_text),
            ],
        );
        let root = commit_tree(&repo, before, &[]);
        let next = commit_tree(&repo, after, &[root]);
        let files = changed_files(
            &ProjectPath::new(dir.path()),
            CommitRange::one(next),
        )
        .unwrap();
        let renamed: Vec<&ChangedFile> = files
            .iter()
            .filter(|changed| return changed.kind == ChangeKind::Renamed)
            .collect();
        assert_eq!(
            renamed,
            [&file(
                ChangeKind::Renamed,
                Some("a_same"),
                "b_same"
            )]
        );
    }

    #[test]
    fn a_merge_gives_the_changes_from_its_first_parent() {
        let TestRepository { dir, repo } = repository();
        let root = commit(&repo, &[text_file("base", "1")], &[]);
        let ours = commit(
            &repo,
            &[
                text_file("base", "1"),
                text_file("ours", "2"),
            ],
            &[root],
        );
        let theirs = commit(
            &repo,
            &[
                text_file("base", "1"),
                text_file("theirs", "3"),
            ],
            &[root],
        );
        let all = [
            text_file("base", "1"),
            text_file("ours", "2"),
            text_file("theirs", "3"),
        ];
        let merge = commit(&repo, &all, &[ours, theirs]);
        assert_eq!(
            changed_files(
                &ProjectPath::new(dir.path()),
                CommitRange::one(merge)
            )
            .unwrap(),
            [file(ChangeKind::Added, None, "theirs")]
        );
    }

    #[test]
    fn a_missing_commit_is_an_error() {
        let TestRepository { dir, .. } = repository();
        let error = changed_files(
            &ProjectPath::new(dir.path()),
            CommitRange::one(Oid::from_bytes(&[1; 20]).unwrap()),
        )
        .unwrap_err();
        assert!(
            matches!(error, FilesError::ReadCommit(_)),
            "{error}"
        );
    }

    #[test]
    fn a_missing_parent_is_an_error() {
        let TestRepository { dir, repo } = repository();
        let root = commit(&repo, &[text_file("base", "1")], &[]);
        let next = commit(
            &repo,
            &[text_file("base", "2")],
            &[root],
        );
        let root_id = root.to_string();
        let (folder, file) = root_id.split_at(2);
        fs::remove_file(repo.path().join("objects").join(folder).join(file)).unwrap();
        let error = changed_files(
            &ProjectPath::new(dir.path()),
            CommitRange::one(next),
        )
        .unwrap_err();
        assert!(
            matches!(error, FilesError::ReadParent(_)),
            "{error}"
        );
    }

    #[test]
    fn a_range_gives_what_its_commits_change_together() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            &[text_file("a", "1"), text_file("b", "1")],
            &[],
        );
        let oldest = commit(
            &repo,
            &[
                text_file("a", "2"),
                text_file("b", "2"),
                text_file("c", "1"),
            ],
            &[root],
        );
        let middle = commit(
            &repo,
            &[
                text_file("a", "2"),
                text_file("b", "1"),
                text_file("c", "2"),
            ],
            &[oldest],
        );
        let newest = commit(
            &repo,
            &[
                text_file("a", "3"),
                text_file("b", "1"),
                text_file("c", "2"),
            ],
            &[middle],
        );
        let of = |first: Oid| {
            let range = CommitRange { newest, oldest: first };
            return changed_files(&ProjectPath::new(dir.path()), range).unwrap();
        };
        assert_eq!(
            of(oldest),
            [
                file(ChangeKind::Modified, None, "a"),
                file(ChangeKind::Added, None, "c"),
            ],
            "b comes back to its first text"
        );
        assert!(
            of(root).iter().all(|found| return found.kind == ChangeKind::Added),
            "nothing is before the first commit"
        );
    }

    #[test]
    fn a_sparse_checkout_has_no_deleted_file() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            &[
                text_file("gone", "1"),
                text_file("skipped", "1"),
            ],
            &[],
        );
        checkout(&repo, root);
        let mut index = repo.index().unwrap();
        let mut entry = index.get_path(Path::new("skipped"), 0).unwrap();
        entry.flags_extended |= IndexEntryExtendedFlag::SKIP_WORKTREE.bits();
        index.add(&entry).unwrap();
        index.write().unwrap();
        for name in ["gone", "skipped"] {
            fs::remove_file(dir.path().join(name)).unwrap();
        }
        assert_eq!(
            uncommitted_files(&WorktreePath::new(dir.path())).unwrap().unstaged,
            [file(ChangeKind::Deleted, None, "gone")]
        );
    }

    #[test]
    fn a_worktree_gives_the_staged_files_then_the_changed_and_the_new_files() {
        let TestRepository { dir, repo } = repository();
        let text = "a text\nthat is long enough\nfor the search of the renamed files\n";
        let root = commit(
            &repo,
            &[
                text_file("gone", "1"),
                text_file("kept", "1"),
                text_file("old", text),
                text_file("same", "1"),
            ],
            &[],
        );
        checkout(&repo, root);
        assert_eq!(
            uncommitted_files(&WorktreePath::new(dir.path())).unwrap(),
            WorktreeStatus::default(),
            "no change"
        );
        fs::remove_file(dir.path().join("gone")).unwrap();
        fs::write(dir.path().join("kept"), "changed").unwrap();
        fs::rename(
            dir.path().join("old"),
            dir.path().join("renamed"),
        )
        .unwrap();
        fs::write(
            dir.path().join(".gitignore"),
            "ignored\n",
        )
        .unwrap();
        fs::write(dir.path().join("ignored"), "ignored").unwrap();
        fs::create_dir_all(dir.path().join("folder")).unwrap();
        fs::write(dir.path().join("folder/new"), "new").unwrap();
        // As `git status`: a staged file that is deleted before its commit is in the two lists
        fs::write(dir.path().join("short"), "short").unwrap();
        let mut index = repo.index().unwrap();
        index.remove_path(Path::new("old")).unwrap();
        index.add_path(Path::new("renamed")).unwrap();
        index.add_path(Path::new("short")).unwrap();
        index.write().unwrap();
        fs::remove_file(dir.path().join("short")).unwrap();
        let found = uncommitted_files(&WorktreePath::new(dir.path())).unwrap();
        assert_eq!(
            found.staged,
            [
                file(
                    ChangeKind::Renamed,
                    Some("old"),
                    "renamed"
                ),
                file(ChangeKind::Added, None, "short"),
            ]
        );
        assert_eq!(
            found.unstaged,
            [
                file(ChangeKind::Added, None, ".gitignore"),
                file(ChangeKind::Added, None, "folder/new"),
                file(ChangeKind::Deleted, None, "gone"),
                file(ChangeKind::Modified, None, "kept"),
                file(ChangeKind::Deleted, None, "short"),
            ]
        );
        assert_eq!(
            found.count(),
            6,
            "short counts one time"
        );
    }

    #[test]
    fn a_worktree_without_a_commit_gives_its_files() {
        let TestRepository { dir, .. } = repository();
        fs::write(dir.path().join("new"), "new").unwrap();
        assert_eq!(
            uncommitted_files(&WorktreePath::new(dir.path())).unwrap().unstaged,
            [file(ChangeKind::Added, None, "new")]
        );
    }

    /// Puts the files of the commit in the worktree.
    fn checkout(
        repo: &Repository,
        oid: Oid,
    ) {
        let object = repo.find_object(oid, None).unwrap();
        repo.reset(&object, ResetType::Hard, None).unwrap();
    }

    fn commit(
        repo: &Repository,
        files: &[TestFile<'_>],
        parents: &[Oid],
    ) -> Oid {
        return commit_tree(repo, files_tree(repo, files), parents);
    }

    fn commit_tree(
        repo: &Repository,
        tree_id: Oid,
        parents: &[Oid],
    ) -> Oid {
        let tree = repo.find_tree(tree_id).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let commits: Vec<_> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<_> = commits.iter().collect();
        return repo
            .commit(
                None,
                &author,
                &author,
                "test",
                &tree,
                &links,
            )
            .unwrap();
    }

    fn file(
        kind: ChangeKind,
        old_path: Option<&str>,
        path: &str,
    ) -> ChangedFile {
        return ChangedFile {
            kind,
            old_path: old_path.map(RepoFilePath::new),
            path: RepoFilePath::new(path),
        };
    }

    fn files_tree(
        repo: &Repository,
        files: &[TestFile<'_>],
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        for TestFile { name, text } in files {
            let blob = repo.blob(text.as_bytes()).unwrap();
            builder.insert(name, blob, 0o100_644).unwrap();
        }
        return builder.write().unwrap();
    }

    fn repository() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        return TestRepository { dir, repo };
    }

    #[test]
    fn the_first_commit_adds_all_its_files() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            &[text_file("a", "1"), text_file("b", "2")],
            &[],
        );
        assert_eq!(
            changed_files(
                &ProjectPath::new(dir.path()),
                CommitRange::one(root)
            )
            .unwrap(),
            [
                file(ChangeKind::Added, None, "a"),
                file(ChangeKind::Added, None, "b"),
            ]
        );
    }
}
