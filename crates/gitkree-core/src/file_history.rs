//! The commits that change a file, as `git log --follow` without the copies. It reads the trees of the commits, not
//! their texts.

use std::collections::BinaryHeap;
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use git2::Commit;
use git2::ObjectType;
use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::changes;
use crate::changes::ChangeKind;
use crate::changes::ChangedFile;
use crate::changes::CommitRange;
use crate::changes::FilesError;
use crate::git;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;

/// The file at a commit: where the history starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub commit: Oid,
    pub path: RepoFilePath,
}

/// A commit that changes the file, and the change of the file in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub commit: Oid,
    pub file: ChangedFile,
}

/// A file in the tree of a commit.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Entry {
    /// A file that becomes a link or a program changes too.
    mode: i32,
    text: Oid,
}

/// A commit to read, and the name of the file in it. The most recent commit is the largest one.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Step {
    time: i64,
    commit: Oid,
    path: RepoFilePath,
}

/// What a commit gives: its change of the file, and the parents where the history goes on.
struct Visit {
    parents: Vec<Step>,
    version: Option<Version>,
}

pub(crate) fn has_file(
    commit: &Commit<'_>,
    path: &RepoFilePath,
) -> Result<bool, FilesError> {
    return entry(commit, path).map(|found| return found.is_some());
}

/// Gives the commits that change the file, the last one first. A new name does not end the history. It reads
/// `max_commits` commits at most, and it ends early after `stop`.
///
/// # Errors
/// When the repository does not have a commit.
pub fn read(
    project: &ProjectPath,
    start: &Start,
    max_commits: usize,
    stop: &AtomicBool,
) -> Result<Vec<Version>, FilesError> {
    let repo = git::open_main(project).or_error()?;
    let first = repo
        .find_commit(start.commit)
        .map_err(FilesError::ReadCommit)
        .or_error()?;
    let mut waiting = BinaryHeap::from([step(&first, &start.path)]);
    let mut seen: HashSet<Step> = waiting.iter().cloned().collect();
    let mut versions = Vec::new();
    let mut count: usize = 0;
    while let Some(next) = waiting
        .pop()
        .filter(|_| return count < max_commits && !stop.load(Ordering::Relaxed))
    {
        count = count.saturating_add(1);
        let found = visit(&repo, project, &next).or_error()?;
        versions.extend(found.version);
        waiting.extend(
            found
                .parents
                .into_iter()
                .filter(|parent| return seen.insert(parent.clone())),
        );
    }
    return Ok(versions);
}

/// The change of a file in a commit that changes it, compared to the first parent.
pub(crate) fn version(
    project: &ProjectPath,
    commit: &Commit<'_>,
    path: &RepoFilePath,
) -> Result<Version, FilesError> {
    let is_here = has_file(commit, path).or_error()?;
    let is_before = commit.parent(0).map_or_else(
        |_| return Ok(false),
        |parent| return has_file(&parent, path),
    );
    let is_new = is_here && !is_before.or_error()?;
    let old_name = is_new
        .then(|| return old_path(project, commit.id(), path))
        .transpose()
        .or_error()?
        .flatten();
    let kind = match (is_here, is_new, &old_name) {
        (false, _, _) => ChangeKind::Deleted,
        (true, false, _) => ChangeKind::Modified,
        (true, true, None) => ChangeKind::Added,
        (true, true, Some(_)) => ChangeKind::Renamed,
    };
    return Ok(Version {
        commit: commit.id(),
        file: ChangedFile {
            kind,
            old_path: old_name,
            path: path.clone(),
        },
    });
}

/// The file in a commit. None when the commit does not have it.
fn entry(
    commit: &Commit<'_>,
    path: &RepoFilePath,
) -> Result<Option<Entry>, FilesError> {
    let tree = commit.tree().map_err(FilesError::ReadCommit).or_error()?;
    match tree.get_path(path.as_path()) {
        Err(error) if error.code() == git2::ErrorCode::NotFound => return Ok(None),
        Err(error) => return Err(FilesError::ReadCommit(error)),
        // A folder takes the name of the file
        Ok(found) if found.kind() == Some(ObjectType::Tree) => return Ok(None),
        Ok(found) => {
            return Ok(Some(Entry {
                mode: found.filemode(),
                text: found.id(),
            }));
        }
    }
}

/// The old name of a file that a commit adds, when the commit gives it a new name.
fn old_path(
    project: &ProjectPath,
    commit: Oid,
    path: &RepoFilePath,
) -> Result<Option<RepoFilePath>, FilesError> {
    let files = changes::changed_files(project, CommitRange::one(commit)).or_error()?;
    return Ok(files
        .into_iter()
        .find(|file| return file.path == *path)
        .and_then(|file| return file.old_path));
}

fn step(
    commit: &Commit<'_>,
    path: &RepoFilePath,
) -> Step {
    return Step {
        time: commit.time().seconds(),
        commit: commit.id(),
        path: path.clone(),
    };
}

/// Compares the file of a commit with the one of each parent.
fn visit(
    repo: &Repository,
    project: &ProjectPath,
    at: &Step,
) -> Result<Visit, FilesError> {
    let commit = repo.find_commit(at.commit).map_err(FilesError::ReadCommit).or_error()?;
    let here = entry(&commit, &at.path).or_error()?;
    let mut parents = Vec::new();
    let mut is_in_first = false;
    for position in 0..commit.parent_count() {
        let parent = commit.parent(position).map_err(FilesError::ReadParent).or_error()?;
        let there = entry(&parent, &at.path).or_error()?;
        // As git: a merge that takes the file of one parent changes nothing, and the other parents do not count
        if here == there {
            return Ok(Visit {
                parents: vec![step(&parent, &at.path)],
                version: None,
            });
        }
        is_in_first |= position == 0 && there.is_some();
        // A parent without the file counts too: an older commit can delete a file that comes back
        parents.push(step(&parent, &at.path));
    }
    if here.is_none() && !is_in_first {
        return Ok(Visit { parents, version: None });
    }
    let found = version(project, &commit, &at.path).or_error()?;
    // The first parent has the file with its old name
    match (
        &found.file.old_path,
        parents.first_mut(),
    ) {
        (None, _) | (_, None) => {}
        (Some(name), Some(parent)) => parent.path.clone_from(name),
    }
    return Ok(Visit {
        parents,
        version: Some(found),
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    use tempfile::TempDir;

    use super::*;

    const TEXT: &str = "a text\nthat is long enough\nfor the search of the renamed files\n";

    /// A repository where each commit is one second after the one before.
    pub(crate) struct TestProject {
        pub dir: TempDir,
    }

    impl TestProject {
        /// Commits all the files.
        pub(crate) fn commit(
            &self,
            title: &str,
        ) {
            self.git(&["add", "--all"]);
            self.git(&[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                title,
            ]);
        }

        /// Writes a file and commits it.
        pub(crate) fn commit_file(
            &self,
            title: &str,
            name: &str,
            text: &str,
        ) {
            fs::write(self.dir.path().join(name), text).unwrap();
            self.commit(title);
        }

        pub(crate) fn git(
            &self,
            words: &[&str],
        ) {
            assert!(self.is_done(words), "git {words:?}");
        }

        pub(crate) fn new() -> Self {
            let test = Self {
                dir: TempDir::new().unwrap(),
            };
            test.git(&["init", "-q", "-b", "main"]);
            return test;
        }

        pub(crate) fn project(&self) -> ProjectPath {
            return ProjectPath::new(self.dir.path());
        }

        pub(crate) fn start(
            &self,
            commit: &str,
            path: &str,
        ) -> Start {
            let repo = Repository::open(self.dir.path()).unwrap();
            let commit = repo.revparse_single(commit).unwrap().id();
            return Start {
                commit,
                path: RepoFilePath::new(Path::new(path)),
            };
        }

        /// The title of each commit, and the kind of its change.
        fn history(
            &self,
            commit: &str,
            path: &str,
        ) -> Vec<String> {
            let repo = Repository::open(self.dir.path()).unwrap();
            return read(
                &self.project(),
                &self.start(commit, path),
                100,
                &AtomicBool::new(false),
            )
            .unwrap()
            .into_iter()
            .map(|version| {
                let found = repo.find_commit(version.commit).unwrap();
                let title = found.summary().unwrap().unwrap().to_owned();
                return format!("{title} {:?}", version.file.kind);
            })
            .collect();
        }

        /// Runs git, and tells if it succeeds: a merge with a conflict does not.
        fn is_done(
            &self,
            words: &[&str],
        ) -> bool {
            let count =
                fs::read_to_string(self.dir.path().join(".git/logs/HEAD")).map_or(0, |log| return log.lines().count());
            let time = format!(
                "{} +0000",
                1_700_000_000_usize.saturating_add(count)
            );
            return Command::new("git")
                .current_dir(self.dir.path())
                .env("GIT_AUTHOR_DATE", &time)
                .env("GIT_COMMITTER_DATE", &time)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.com",
                ])
                .args(["-c", "commit.gpgSign=false"])
                .args(words)
                .output()
                .unwrap()
                .status
                .success();
        }
    }

    #[test]
    fn read_finds_the_commit_that_deletes_the_file_before_the_start() {
        let test = TestProject::new();
        test.commit_file("cart", "cart", "text");
        test.git(&["switch", "-qc", "clean"]);
        test.git(&["rm", "-q", "cart"]);
        test.commit("no cart");
        test.git(&["switch", "-q", "main"]);
        test.commit_file("other", "other", "text");
        test.git(&["merge", "-q", "--no-edit", "clean"]);
        let expected = ["no cart Deleted", "cart Added"];
        assert_eq!(
            test.history("HEAD", "cart"),
            expected,
            "a merge"
        );
        test.commit_file("form", "form", "text");
        assert_eq!(
            test.history("HEAD", "cart"),
            expected,
            "a later commit"
        );
    }

    #[test]
    fn read_follows_a_new_name() {
        let test = TestProject::new();
        test.commit_file("cart", "cart", TEXT);
        test.commit_file("other", "other", "text");
        test.git(&["mv", "cart", "basket"]);
        test.commit("basket");
        test.commit_file("tax", "basket", "tax");
        let expected = [
            "tax Modified",
            "basket Renamed",
            "cart Added",
        ];
        assert_eq!(test.history("HEAD", "basket"), expected);
        assert_eq!(
            test.history("HEAD~1", "basket"),
            expected[1..]
        );
        assert_eq!(
            test.history("HEAD~1", "cart"),
            ["basket Deleted", "cart Added"]
        );
    }

    #[test]
    fn read_gives_a_merge_only_when_it_changes_the_file() {
        let test = TestProject::new();
        test.commit_file("cart", "cart", "one\n");
        test.git(&["switch", "-qc", "tax"]);
        test.commit_file("tax", "cart", "tax\n");
        test.git(&["switch", "-q", "main"]);
        test.commit_file("other", "other", "text");
        test.git(&["merge", "-q", "--no-edit", "tax"]);
        assert_eq!(
            test.history("HEAD", "cart"),
            ["tax Modified", "cart Added"]
        );
        test.git(&["switch", "-qc", "round"]);
        test.commit_file("round", "cart", "round\n");
        test.git(&["switch", "-q", "main"]);
        test.commit_file("price", "cart", "price\n");
        assert!(
            !test.is_done(&["merge", "-q", "round"]),
            "a conflict"
        );
        test.commit_file("both", "cart", "price\nround\n");
        assert_eq!(
            test.history("HEAD", "cart"),
            [
                "both Modified",
                "price Modified",
                "round Modified",
                "tax Modified",
                "cart Added"
            ]
        );
    }

    #[test]
    fn read_gives_nothing_for_a_file_that_the_commit_does_not_have() {
        let test = TestProject::new();
        test.commit_file("cart", "cart", "text");
        assert_eq!(
            test.history("HEAD", "new"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn read_goes_on_before_a_deleted_file_comes_back() {
        let test = TestProject::new();
        test.commit_file("cart", "cart", "old");
        test.git(&["rm", "-q", "cart"]);
        test.commit("no cart");
        test.commit_file("cart again", "cart", "new");
        let expected = [
            "cart again Added",
            "no cart Deleted",
            "cart Added",
        ];
        assert_eq!(test.history("HEAD", "cart"), expected);
    }

    #[test]
    fn read_stops_after_the_most_commits() {
        let test = TestProject::new();
        for text in ["one", "two", "three"] {
            test.commit_file(text, "cart", text);
        }
        let start = test.start("HEAD", "cart");
        assert_eq!(
            read(
                &test.project(),
                &start,
                2,
                &AtomicBool::new(false)
            )
            .unwrap()
            .len(),
            2
        );
        let stopped = read(
            &test.project(),
            &start,
            9,
            &AtomicBool::new(true),
        );
        assert_eq!(stopped.unwrap(), []);
    }
}
