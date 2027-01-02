//! The number of lines that the changed files add and delete. It compares the text of all the files: it runs in a
//! thread of its own.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use git2::Delta;
use git2::Diff;
use git2::DiffOptions;
use git2::Patch;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::changes;
use crate::changes::ChangeSet;
use crate::changes::ChangedFile;
use crate::changes::CommitRange;
use crate::changes::FilesError;
use crate::file_diff;
use crate::git;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;

/// What the changes of a file count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCount {
    /// Its content is not a text.
    Binary,
    Lines(LineCount),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineCount {
    pub added: usize,
    pub deleted: usize,
}

/// The counts of the files of a change set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineCounts {
    by_path: HashMap<RepoFilePath, FileCount>,
}

impl LineCounts {
    pub fn insert(
        &mut self,
        path: RepoFilePath,
        count: FileCount,
    ) {
        self.by_path.insert(path, count);
    }

    /// None for a file without a diff of its text: a conflict, a link, a different repository, a very large
    /// file or a file that cannot be read.
    #[must_use = "it only calculates a value"]
    pub fn of(
        &self,
        file: &ChangedFile,
    ) -> Option<FileCount> {
        return self.by_path.get(&file.path).copied();
    }

    /// The sum of the lines of these files.
    #[must_use = "it only calculates a value"]
    pub fn total(
        &self,
        files: &[ChangedFile],
    ) -> LineCount {
        return files.iter().filter_map(|file| return self.of(file)).fold(
            LineCount::default(),
            |sum, count| match count {
                FileCount::Binary => return sum,
                FileCount::Lines(lines) => {
                    return LineCount {
                        added: sum.added.saturating_add(lines.added),
                        deleted: sum.deleted.saturating_add(lines.deleted),
                    };
                }
            },
        );
    }
}

/// Counts the lines of the files of each change set. It ends early after `stop`.
///
/// # Errors
/// When the repository cannot be read, or does not have one of the commits.
pub fn read(
    project: &ProjectPath,
    change_sets: &[ChangeSet],
    stop: &AtomicBool,
) -> Result<HashMap<ChangeSet, LineCounts>, FilesError> {
    return change_sets
        .iter()
        .map(|change_set| {
            let counts = match change_set {
                ChangeSet::Commit(oid) => commits(project, CommitRange::one(*oid), stop),
                ChangeSet::Commits(range) => commits(project, *range, stop),
                ChangeSet::Staged(folder) => worktree(folder, stop, changes::staged_diff),
                ChangeSet::Unstaged(folder) => worktree(folder, stop, changes::unstaged_diff),
                ChangeSet::Worktree(folder) => worktree(folder, stop, changes::worktree_diff),
            };
            return counts.map(|found| return (change_set.clone(), found));
        })
        .collect();
}

fn commits(
    project: &ProjectPath,
    range: CommitRange,
    stop: &AtomicBool,
) -> Result<LineCounts, FilesError> {
    let repo = git::open_main(project).or_error()?;
    let mut diff = changes::range_diff(&repo, range, &mut options()).or_error()?;
    changes::find_renames(&mut diff)
        .map_err(FilesError::Compare)
        .or_error()?;
    return count(&repo, &diff, stop).map_err(FilesError::Compare);
}

fn count(
    repo: &Repository,
    diff: &Diff<'_>,
    stop: &AtomicBool,
) -> Result<LineCounts, git2::Error> {
    let mut found = LineCounts::default();
    for (position, delta) in diff.deltas().enumerate() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let path = match delta.new_file().path() {
            None => continue,
            Some(path) => RepoFilePath::new(path),
        };
        // The diff of these files has no text
        if matches!(
            delta.status(),
            Delta::Conflicted | Delta::Typechange
        ) || file_diff::is_repository(&path)
            || file_diff::is_too_large(repo, &delta)
        {
            continue;
        }
        let compared = match Patch::from_diff(diff, position) {
            // Without its text, only this file has no number: it is not readable, or it was just deleted
            Err(_) => continue,
            Ok(text) => text,
        };
        // The comparison of the texts finds the binary files
        let is_binary = diff
            .get_delta(position)
            .is_some_and(|read_delta| return read_delta.flags().is_binary());
        let lines = match compared {
            None if is_binary => FileCount::Binary,
            None => FileCount::Lines(LineCount::default()),
            Some(text) if text.delta().flags().is_binary() => FileCount::Binary,
            Some(text) => {
                let (_, added, deleted) = text.line_stats().or_error()?;
                FileCount::Lines(LineCount { added, deleted })
            }
        };
        found.insert(path, lines);
    }
    return Ok(found);
}

/// Without the lines around the changes: only the changes count.
fn options() -> DiffOptions {
    let mut options = DiffOptions::new();
    options.context_lines(0);
    return options;
}

fn worktree(
    folder: &WorktreePath,
    stop: &AtomicBool,
    compare: file_diff::WorktreeCompare,
) -> Result<LineCounts, FilesError> {
    let repo = git::open(folder).or_error()?;
    let mut diff = compare(&repo, &mut options()).or_error()?;
    // As in the lists: only a staged file can have a new name
    changes::find_renames(&mut diff)
        .map_err(FilesError::CompareWorktree)
        .or_error()?;
    return count(&repo, &diff, stop).map_err(FilesError::CompareWorktree);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::slice;

    use super::*;
    use crate::changes::uncommitted_files;
    use crate::fixture::TestHistory;
    use crate::fixture::history;

    fn commit(test: &TestHistory) -> CommitRange {
        let repo = &test.repo;
        let mut index = repo.index().unwrap();
        index
            .add_all(
                ["*"],
                git2::IndexAddOption::DEFAULT,
                None,
            )
            .unwrap();
        index.update_all(["*"], None).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let person = git2::Signature::now("Ann", "ann@example.com").unwrap();
        let parent = repo.head().unwrap().peel_to_commit().unwrap();
        let oid = repo
            .commit(
                Some("HEAD"),
                &person,
                &person,
                "x",
                &tree,
                &[&parent],
            )
            .unwrap();
        return CommitRange::one(oid);
    }

    fn found(
        test: &TestHistory,
        change_set: &ChangeSet,
        files: &[ChangedFile],
    ) -> Vec<String> {
        let stop = AtomicBool::new(false);
        let all = read(
            &project(test),
            slice::from_ref(change_set),
            &stop,
        )
        .unwrap();
        let counts = &all[change_set];
        let total = counts.total(files);
        return files
            .iter()
            .map(|file| {
                return match counts.of(file) {
                    None => format!("{} none", file.path),
                    Some(FileCount::Binary) => format!("{} binary", file.path),
                    Some(FileCount::Lines(lines)) => {
                        format!(
                            "{} {} {}",
                            file.path, lines.added, lines.deleted
                        )
                    }
                };
            })
            .chain([format!(
                "total {} {}",
                total.added, total.deleted
            )])
            .collect();
    }

    fn project(test: &TestHistory) -> ProjectPath {
        return ProjectPath::new(test.dir.path());
    }

    #[test]
    fn read_counts_the_lines_of_a_commit_and_of_commits_together() {
        let test = history();
        let old: String = (0_u8..20).map(|line| return format!("line {line}\n")).collect();
        let write = |name: &str, content: &[u8]| {
            fs::write(test.dir.path().join(name), content).unwrap();
        };
        write("cart", b"a\nb\nc\n");
        write("old", old.as_bytes());
        let oldest = commit(&test);
        write("cart", b"a\nB\nc\nd");
        fs::remove_file(test.dir.path().join("old")).unwrap();
        write("new", format!("{old}last\n").as_bytes());
        write("picture", b"\0\x01\x02");
        let newest = commit(&test);
        let both = CommitRange {
            newest: newest.newest,
            oldest: oldest.oldest,
        };
        for (range, wanted) in [
            (
                newest,
                vec![
                    "cart 2 1",
                    "new 1 0",
                    "picture binary",
                    "total 3 1",
                ],
            ),
            (
                both,
                vec![
                    "cart 4 0",
                    "new 21 0",
                    "picture binary",
                    "total 25 0",
                ],
            ),
        ] {
            let files = changes::changed_files(&project(&test), range).unwrap();
            assert_eq!(
                found(&test, &range.change_set(), &files),
                wanted
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn read_counts_the_other_files_when_one_cannot_be_read() {
        use std::os::unix::fs::PermissionsExt as _;

        let test = history();
        let folder = WorktreePath::new(test.dir.path());
        fs::write(test.dir.path().join("cart"), "a\n").unwrap();
        let closed = test.dir.path().join("closed");
        fs::write(&closed, "a\n").unwrap();
        fs::set_permissions(
            &closed,
            fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        let status = uncommitted_files(&folder).unwrap();
        assert_eq!(
            found(
                &test,
                &ChangeSet::Unstaged(folder),
                &status.unstaged
            ),
            ["cart 1 0", "closed none", "total 1 0"]
        );
    }

    #[test]
    fn read_counts_the_staged_and_the_other_lines_apart() {
        let test = history();
        let folder = WorktreePath::new(test.dir.path());
        fs::write(test.dir.path().join("cart"), "a\nb\n").unwrap();
        commit(&test);
        fs::write(
            test.dir.path().join("cart"),
            "a\nb\nc\n",
        )
        .unwrap();
        let mut index = test.repo.index().unwrap();
        index.add_path(Path::new("cart")).unwrap();
        index.write().unwrap();
        fs::write(test.dir.path().join("cart"), "b\nc\n").unwrap();
        fs::write(test.dir.path().join("new"), "1\n2\n").unwrap();
        let status = uncommitted_files(&folder).unwrap();
        assert_eq!(
            found(
                &test,
                &ChangeSet::Staged(folder.clone()),
                &status.staged
            ),
            ["cart 1 0", "total 1 0"]
        );
        assert_eq!(
            found(
                &test,
                &ChangeSet::Unstaged(folder),
                &status.unstaged
            ),
            ["cart 0 1", "new 2 0", "total 2 1"]
        );
    }

    #[test]
    fn read_has_no_count_for_a_very_large_file_and_stops_early() {
        let test = history();
        fs::write(
            test.dir.path().join("large"),
            "a\n".repeat(1_500_000),
        )
        .unwrap();
        let range = commit(&test);
        let files = changes::changed_files(&project(&test), range).unwrap();
        assert_eq!(
            found(&test, &range.change_set(), &files),
            ["large none", "total 0 0"]
        );
        fs::write(test.dir.path().join("small"), "a\n").unwrap();
        let sets = [commit(&test).change_set()];
        let stopped = read(
            &project(&test),
            &sets,
            &AtomicBool::new(true),
        )
        .unwrap();
        assert_eq!(stopped[&sets[0]], LineCounts::default());
    }
}
