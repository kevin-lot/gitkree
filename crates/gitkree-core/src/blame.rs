//! The commit that wrote each line of a file, as `git blame`. It reads all the history of the file: it runs in a
//! thread of its own.

use git2::BlameOptions;
use git2::Oid;
use gitkree_exit::OrError as _;

use crate::changes::FilesError;
use crate::file_diff::Line;
use crate::file_diff::LineKind;
use crate::file_history;
use crate::file_history::Start;
use crate::file_history::Version;
use crate::git;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;

/// Who wrote a line of a diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    Commit(Oid),
    /// A deleted line, or a line that is not in the file.
    Nobody,
    /// The line is only in a worktree.
    Uncommitted,
}

/// The text whose lines have a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The new text of the diff of a commit.
    Commit,
    /// The staged file of a worktree: the old text of the diff of an unstaged file.
    Index(StagedFile),
    /// The last commit of a worktree: the old text of the diff of a staged file.
    LastCommit,
}

/// The commits of the lines of a text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blame {
    /// For each line of the text, its commit. None for a line that is only staged.
    pub lines: Vec<Option<Oid>>,
    /// The lines are the ones of the new text of the diff.
    pub reads_new: bool,
    /// The change of the file in each commit of the lines.
    pub versions: Vec<Version>,
}

impl Blame {
    /// Who wrote a line of the diff.
    #[must_use = "it only calculates a value"]
    pub fn author(
        &self,
        line: &Line,
    ) -> Author {
        let number = match (line.kind, self.reads_new) {
            (LineKind::Deleted | LineKind::Hunk | LineKind::Note, _) => return Author::Nobody,
            (LineKind::Added, false) => return Author::Uncommitted,
            (LineKind::Added | LineKind::Context, true) => line.new_number,
            (LineKind::Context, false) => line.old_number,
        };
        let commit = number
            .and_then(|found| return usize::try_from(found).ok())
            .and_then(|found| return found.checked_sub(1))
            .and_then(|position| return self.lines.get(position));
        return match commit {
            None if self.reads_new => Author::Nobody,
            // The last commit does not have the file
            None | Some(None) => Author::Uncommitted,
            Some(Some(oid)) => Author::Commit(*oid),
        };
    }

    /// The change of the file in a commit of the lines.
    #[must_use = "it only calculates a value"]
    pub fn version(
        &self,
        commit: Oid,
    ) -> Option<&Version> {
        return self.versions.iter().find(|version| return version.commit == commit);
    }
}

/// The file to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub source: Source,
    /// The commit where the search starts, and the name of the file in it.
    pub start: Start,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedFile {
    pub path: RepoFilePath,
    pub worktree: WorktreePath,
}

/// Finds the commit of each line. A new name of the file does not stop the search. A file that the commit does not
/// have gives no line.
///
/// # Errors
/// When the repository cannot be read.
pub fn read(
    project: &ProjectPath,
    order: &Order,
) -> Result<Blame, FilesError> {
    let repo = git::open_main(project).or_error()?;
    let staged = match &order.source {
        Source::Commit | Source::LastCommit => None,
        Source::Index(file) => staged_text(file).or_error()?,
    };
    let mut blame = Blame {
        reads_new: order.source == Source::Commit,
        ..Blame::default()
    };
    let first = repo
        .find_commit(order.start.commit)
        .map_err(FilesError::ReadCommit)
        .or_error()?;
    if !file_history::has_file(&first, &order.start.path).or_error()? {
        return Ok(blame);
    }
    let mut options = BlameOptions::new();
    options.newest_commit(order.start.commit);
    let committed = repo
        .blame_file(
            order.start.path.as_path(),
            Some(&mut options),
        )
        .map_err(FilesError::Blame)
        .or_error()?;
    let found = match &staged {
        None => committed,
        // libgit2 refuses an empty text
        Some(text) if text.is_empty() => return Ok(blame),
        Some(text) => committed.blame_buffer(text).map_err(FilesError::Blame).or_error()?,
    };
    for hunk in found.iter() {
        let id = hunk.final_commit_id();
        let commit = (!id.is_zero()).then_some(id);
        let end = blame.lines.len().saturating_add(hunk.lines_in_hunk());
        blame.lines.resize(end, commit);
        if commit.is_none() || blame.version(id).is_some() {
            continue;
        }
        let path = hunk.path().map_or_else(
            || return order.start.path.clone(),
            RepoFilePath::new,
        );
        let author = repo.find_commit(id).map_err(FilesError::ReadCommit).or_error()?;
        let version = file_history::version(project, &author, &path).or_error()?;
        blame.versions.push(version);
    }
    return Ok(blame);
}

/// The staged text of a file. None when the index does not have it, or has it in conflict: the diff then compares the
/// file with the last commit.
fn staged_text(file: &StagedFile) -> Result<Option<Vec<u8>>, FilesError> {
    let repo = git::open(&file.worktree).or_error()?;
    let index = repo.index().map_err(FilesError::ReadIndex).or_error()?;
    let entry = match index.get_path(file.path.as_path(), 0) {
        None => return Ok(None),
        Some(entry) => entry,
    };
    let blob = repo.find_blob(entry.id).map_err(FilesError::ReadIndex).or_error()?;
    return Ok(Some(blob.content().to_vec()));
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::Repository;

    use super::*;
    use crate::changes::ChangeKind;
    use crate::changes::ChangeSet;
    use crate::changes::ChangedFile;
    use crate::file_diff;
    use crate::file_diff::FileDiff;
    use crate::file_diff::View;
    use crate::file_history::tests::TestProject;

    const TEXT: &str = "one\ntwo\nthree\nfour\nfive\nsix\n";

    #[test]
    fn author_of_a_staged_text_that_the_last_commit_does_not_have_is_uncommitted() {
        let cases = [
            (
                "a\nb\n",
                vec![
                    "a: uncommitted",
                    "b: -",
                    "new: uncommitted",
                ],
            ),
            (
                "",
                vec!["a: uncommitted", "new: uncommitted"],
            ),
        ];
        for (staged, expected) in cases {
            let test = TestProject::new();
            test.commit_file("other", "other", TEXT);
            let write = |text: &str| fs::write(test.dir.path().join("cart"), text).unwrap();
            write(staged);
            test.git(&["add", "cart"]);
            write("a\nnew\n");
            assert_eq!(unstaged_authors(&test), expected);
        }
        // libgit2 refuses to compare a commit with an empty text
        let test = TestProject::new();
        test.commit_file("cart", "cart", TEXT);
        let write = |text: &str| fs::write(test.dir.path().join("cart"), text).unwrap();
        write("");
        test.git(&["add", "cart"]);
        write("a\n");
        assert_eq!(
            unstaged_authors(&test),
            ["a: uncommitted"]
        );
    }

    /// Each line of the diff with the title of its commit.
    fn authors(
        test: &TestProject,
        set: &ChangeSet,
        name: &str,
        order: &Order,
    ) -> Vec<String> {
        let file = ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: RepoFilePath::new(name),
        };
        let diff = file_diff::read(
            &test.project(),
            set,
            &file,
            View::default(),
        )
        .unwrap();
        let blame = read(&test.project(), order).unwrap();
        let lines = match diff {
            FileDiff::Binary
            | FileDiff::NewType
            | FileDiff::Repository
            | FileDiff::SameText
            | FileDiff::TooLarge
            | FileDiff::Whitespace => Vec::new(),
            FileDiff::Text(shown) => shown.lines,
        };
        let repo = Repository::open(test.dir.path()).unwrap();
        return lines
            .iter()
            .filter(|line| return line.kind != LineKind::Hunk)
            .map(|line| {
                let author = match blame.author(line) {
                    Author::Commit(oid) => {
                        let commit = repo.find_commit(oid).unwrap();
                        commit.summary().unwrap().unwrap().to_owned()
                    }
                    Author::Nobody => "-".to_owned(),
                    Author::Uncommitted => "uncommitted".to_owned(),
                };
                return format!("{}: {author}", line.text);
            })
            .collect();
    }

    #[test]
    fn read_finds_the_commit_of_each_line_through_a_new_name() {
        let test = TestProject::new();
        test.commit_file("cart", "cart", TEXT);
        test.git(&["mv", "cart", "basket"]);
        test.commit("basket");
        test.commit_file(
            "tax",
            "basket",
            &TEXT.replace("two", "tax"),
        );
        test.commit_file(
            "price",
            "basket",
            &TEXT.replace("two", "tax").replace("four", "price"),
        );
        let start = test.start("HEAD", "basket");
        let set = ChangeSet::Commit(start.commit);
        let order = Order {
            source: Source::Commit,
            start,
        };
        assert_eq!(
            authors(&test, &set, "basket", &order),
            [
                "one: cart",
                "tax: tax",
                "three: cart",
                "four: -",
                "price: price",
                "five: cart",
                "six: cart"
            ]
        );
        let blame = read(&test.project(), &order).unwrap();
        let first = test.start("HEAD~3", "cart").commit;
        let version = blame.version(first).unwrap();
        assert_eq!(
            version.file.path,
            RepoFilePath::new("cart"),
            "the old name"
        );
        assert_eq!(version.file.kind, ChangeKind::Added);
        let missing = Order {
            start: test.start("HEAD", "none"),
            ..order
        };
        let empty = read(&test.project(), &missing).unwrap();
        assert_eq!(empty.lines, []);
    }

    #[test]
    fn read_tells_the_lines_that_are_not_committed() {
        let test = TestProject::new();
        test.commit_file("cart", "cart", TEXT);
        let write = |text: &str| fs::write(test.dir.path().join("cart"), text).unwrap();
        write(&TEXT.replace("two", "staged"));
        test.git(&["add", "cart"]);
        write(&TEXT.replace("two", "staged").replace("five", "changed"));
        let worktree = test.project().main_worktree();
        let start = test.start("HEAD", "cart");
        let staged = Order {
            source: Source::LastCommit,
            start,
        };
        assert_eq!(
            authors(
                &test,
                &ChangeSet::Staged(worktree),
                "cart",
                &staged
            ),
            [
                "one: cart",
                "two: -",
                "staged: uncommitted",
                "three: cart",
                "four: cart",
                "five: cart"
            ]
        );
        assert_eq!(
            unstaged_authors(&test),
            [
                "staged: uncommitted",
                "three: cart",
                "four: cart",
                "five: -",
                "changed: uncommitted",
                "six: cart"
            ]
        );
    }

    /// Each line of the unstaged diff of `cart` with the title of its commit.
    fn unstaged_authors(test: &TestProject) -> Vec<String> {
        let worktree = test.project().main_worktree();
        let order = Order {
            source: Source::Index(StagedFile {
                path: RepoFilePath::new("cart"),
                worktree: worktree.clone(),
            }),
            start: test.start("HEAD", "cart"),
        };
        return authors(
            test,
            &ChangeSet::Unstaged(worktree),
            "cart",
            &order,
        );
    }
}
