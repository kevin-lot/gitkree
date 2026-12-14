//! The files that a commit changes. It reads the repository: it runs in the worker thread.

use std::path::{Path, PathBuf};

use git2::{Commit, Delta, Diff, DiffFindOptions, DiffOptions, Oid, Repository, Tree};
use gitkree_exit::OrError as _;

use crate::git::{self, OpenError};

/// The most pairs of an added and a deleted file to compare, as the default of git
/// (`diff.renameLimit` is 1000 files on each side).
const MAX_COMPARED_PAIRS: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Deleted,
    Modified,
    Renamed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    pub kind: ChangeKind,
    /// The path before the commit, for a renamed file only.
    pub old_path: Option<PathBuf>,
    pub path: PathBuf,
}

/// Why the files of a commit cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    #[error("cannot compare the commit with its parent: {}", .0.message())]
    Compare(#[source] git2::Error),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("cannot read the commit: {}", .0.message())]
    ReadCommit(#[source] git2::Error),
    #[error("cannot read the parent of the commit: {}", .0.message())]
    ReadParent(#[source] git2::Error),
}

/// Gives the files that a commit changes, compared to its first parent. The first commit of a
/// history adds all its files. `path` is a folder of the repository.
///
/// # Errors
/// When `path` is not in a repository, or when the repository does not have the commit or its
/// parent.
pub fn changed_files(path: &Path, oid: Oid) -> Result<Vec<ChangedFile>, FilesError> {
    let repo = git::open_main(path).or_error()?;
    let mut diff = parent_diff(&repo, oid, &mut DiffOptions::new()).or_error()?;
    let mut search = DiffFindOptions::new();
    search
        .renames(true)
        .exact_match_only(has_too_many_pairs(&diff));
    diff.find_similar(Some(&mut search))
        .map_err(FilesError::Compare)
        .or_error()?;
    return Ok(diff
        .deltas()
        .filter_map(|delta| {
            let kind = change_kind(delta.status());
            let old_path = match kind {
                ChangeKind::Added | ChangeKind::Deleted | ChangeKind::Modified => None,
                ChangeKind::Renamed => delta.old_file().path().map(Path::to_path_buf),
            };
            return delta.new_file().path().map(|new_path| {
                return ChangedFile {
                    kind,
                    old_path,
                    path: new_path.to_path_buf(),
                };
            });
        })
        .collect());
}

/// Compares a commit to its first parent. The renamed files are still an added and a deleted file.
pub(crate) fn parent_diff<'repo>(
    repo: &'repo Repository,
    oid: Oid,
    options: &mut DiffOptions,
) -> Result<Diff<'repo>, FilesError> {
    let commit = repo
        .find_commit(oid)
        .map_err(FilesError::ReadCommit)
        .or_error()?;
    let tree = commit.tree().map_err(FilesError::ReadCommit).or_error()?;
    let parent_tree = first_parent_tree(&commit)
        .map_err(FilesError::ReadParent)
        .or_error()?;
    options.include_typechange(true);
    return repo
        .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(options))
        .map_err(FilesError::Compare);
}

/// The kind of a change. A change of type (a file that becomes a link) is a modification. A diff of
/// two commits does not give the other cases.
const fn change_kind(status: Delta) -> ChangeKind {
    match status {
        Delta::Added | Delta::Copied => return ChangeKind::Added,
        Delta::Conflicted
        | Delta::Ignored
        | Delta::Modified
        | Delta::Typechange
        | Delta::Unmodified
        | Delta::Unreadable
        | Delta::Untracked => return ChangeKind::Modified,
        Delta::Deleted => return ChangeKind::Deleted,
        Delta::Renamed => return ChangeKind::Renamed,
    }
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
        return diff
            .deltas()
            .filter(|delta| return delta.status() == status)
            .count();
    };
    return count(Delta::Added).saturating_mul(count(Delta::Deleted)) > MAX_COMPARED_PAIRS;
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::Signature;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn a_commit_gives_its_added_deleted_modified_and_renamed_files() {
        let (dir, repo) = repository();
        let text = "a text\nthat is long enough\nfor the search of the renamed files\n";
        let before = [
            ("gone", "gone"),
            ("kept", "kept"),
            ("old", text),
            ("same", "same"),
        ];
        let root = commit(&repo, &before, &[]);
        let after = [
            ("kept", "changed"),
            ("new", text),
            ("same", "same"),
            ("start", "start"),
        ];
        let next = commit(&repo, &after, &[root]);
        assert_eq!(
            changed_files(dir.path(), next).unwrap(),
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
        let (dir, repo) = repository();
        let text = "a text\nthat is long enough\nfor the search of the renamed files\n";
        let changed_text = format!("{text}one more line\n");
        let names = |side: &str| -> Vec<String> {
            return (0_u16..1000)
                .map(|number| return format!("{side}{number}"))
                .collect();
        };
        let (old_names, new_names) = (names("old"), names("new"));
        let with = |list: &[String], others: [(&str, &str); 2]| {
            let files: Vec<(&str, &str)> = list
                .iter()
                .map(|name| return (name.as_str(), name.as_str()))
                .chain(others)
                .collect();
            return files_tree(&repo, &files);
        };
        let before = with(&old_names, [("a_same", "same"), ("a_text", text)]);
        let after = with(&new_names, [("b_same", "same"), ("b_text", &changed_text)]);
        let root = commit_tree(&repo, before, &[]);
        let next = commit_tree(&repo, after, &[root]);
        let files = changed_files(dir.path(), next).unwrap();
        let renamed: Vec<&ChangedFile> = files
            .iter()
            .filter(|changed| return changed.kind == ChangeKind::Renamed)
            .collect();
        assert_eq!(
            renamed,
            [&file(ChangeKind::Renamed, Some("a_same"), "b_same")]
        );
    }

    #[test]
    fn a_merge_gives_the_changes_from_its_first_parent() {
        let (dir, repo) = repository();
        let root = commit(&repo, &[("base", "1")], &[]);
        let ours = commit(&repo, &[("base", "1"), ("ours", "2")], &[root]);
        let theirs = commit(&repo, &[("base", "1"), ("theirs", "3")], &[root]);
        let all = [("base", "1"), ("ours", "2"), ("theirs", "3")];
        let merge = commit(&repo, &all, &[ours, theirs]);
        assert_eq!(
            changed_files(dir.path(), merge).unwrap(),
            [file(ChangeKind::Added, None, "theirs")]
        );
    }

    #[test]
    fn a_missing_commit_is_an_error() {
        let (dir, _repo) = repository();
        let error = changed_files(dir.path(), Oid::from_bytes(&[1; 20]).unwrap()).unwrap_err();
        assert!(matches!(error, FilesError::ReadCommit(_)), "{error}");
    }

    #[test]
    fn a_missing_parent_is_an_error() {
        let (dir, repo) = repository();
        let root = commit(&repo, &[("base", "1")], &[]);
        let next = commit(&repo, &[("base", "2")], &[root]);
        let root_id = root.to_string();
        let (folder, file) = root_id.split_at(2);
        fs::remove_file(repo.path().join("objects").join(folder).join(file)).unwrap();
        let error = changed_files(dir.path(), next).unwrap_err();
        assert!(matches!(error, FilesError::ReadParent(_)), "{error}");
    }

    fn commit(repo: &Repository, files: &[(&str, &str)], parents: &[Oid]) -> Oid {
        return commit_tree(repo, files_tree(repo, files), parents);
    }

    fn commit_tree(repo: &Repository, tree_id: Oid, parents: &[Oid]) -> Oid {
        let tree = repo.find_tree(tree_id).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let commits: Vec<_> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<_> = commits.iter().collect();
        return repo
            .commit(None, &author, &author, "test", &tree, &links)
            .unwrap();
    }

    fn file(kind: ChangeKind, old_path: Option<&str>, path: &str) -> ChangedFile {
        return ChangedFile {
            kind,
            old_path: old_path.map(PathBuf::from),
            path: PathBuf::from(path),
        };
    }

    fn files_tree(repo: &Repository, files: &[(&str, &str)]) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        for (name, text) in files {
            let blob = repo.blob(text.as_bytes()).unwrap();
            builder.insert(name, blob, 0o100_644).unwrap();
        }
        return builder.write().unwrap();
    }

    fn repository() -> (TempDir, Repository) {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        return (dir, repo);
    }

    #[test]
    fn the_first_commit_adds_all_its_files() {
        let (dir, repo) = repository();
        let root = commit(&repo, &[("a", "1"), ("b", "2")], &[]);
        assert_eq!(
            changed_files(dir.path(), root).unwrap(),
            [
                file(ChangeKind::Added, None, "a"),
                file(ChangeKind::Added, None, "b"),
            ]
        );
    }
}
