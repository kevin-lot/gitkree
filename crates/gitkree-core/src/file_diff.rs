//! The diff of one file, committed or not. It reads the repository: it runs in the worker thread.

use std::ops::Range;

use git2::Delta;
use git2::Diff;
use git2::DiffDelta;
use git2::DiffFindOptions;
use git2::DiffLineType;
use git2::DiffOptions;
use git2::Patch;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::changed_parts;
use crate::changes;
use crate::changes::ChangeSet;
use crate::changes::ChangedFile;
use crate::changes::CommitRange;
use crate::changes::FilesError;
use crate::git;
use crate::moved_lines;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;

/// A comparison of the files of a worktree: [`changes::staged_diff`], [`changes::unstaged_diff`] or
/// [`changes::worktree_diff`].
pub(crate) type WorktreeCompare = for<'repo> fn(&'repo Repository, &mut DiffOptions) -> Result<Diff<'repo>, FilesError>;

/// The most characters of a line: a generated file can have all its text on one line.
pub(crate) const MAX_LINE_CHARS: usize = 2000;

/// The lines of context that show all the file: more than the lines of a file of `MAX_BYTES`, and
/// small enough for the sums of xdiff in a 32-bit `long`.
const FILE_CONTEXT: u32 = 0x0040_0000;
/// The most bytes of a file to compare. The worst comparison at this size stops the worker for 2 s.
const MAX_BYTES: usize = 2_000_000;
const MAX_LINES: usize = 50_000;

/// The lines around the changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Context {
    /// A few lines around each change, as `git diff`.
    #[default]
    Changes,
    /// All the lines of the file.
    File,
}

/// Why the diff of a file cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    #[error("cannot compare the two versions of the file: {}", .0.message())]
    Compare(#[source] git2::Error),
    #[error(transparent)]
    Files(#[from] FilesError),
    #[error("this file has no change")]
    NoChange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDiff {
    Binary,
    /// A file becomes a link, or a link becomes a file.
    NewType,
    /// A folder that is a different repository.
    Repository,
    /// The text does not change: a new name, a new mode, an empty file, or a staged change that is
    /// not on the disk any more.
    SameText,
    Text(TextDiff),
    TooLarge,
    /// The diff hides the whitespace, and only the whitespace changes.
    Whitespace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Added,
    Context,
    Deleted,
    /// The title of a group of lines: `@@ -1,4 +1,5 @@`.
    Hunk,
    /// A remark of git: the file has no newline at its end.
    Note,
}

/// What the diff does with the whitespace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Whitespace {
    /// A change of the whitespace only, and the blank lines that are added or removed, are not in
    /// the diff.
    Hidden,
    #[default]
    Shown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The bytes of the text that change, when the line replaces a line that is almost the same.
    pub changed: Vec<Range<usize>>,
    /// The line ends with CRLF, and a different changed line does not.
    pub has_crlf_mark: bool,
    /// The line only changes its place: the diff also has it with the other sign.
    pub is_moved: bool,
    pub kind: LineKind,
    /// The line number after the change.
    pub new_number: Option<u32>,
    /// The line number before the change.
    pub old_number: Option<u32>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextDiff {
    /// The diff has more lines than these ones.
    pub is_cut: bool,
    pub lines: Vec<Line>,
}

/// How a diff shows a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct View {
    pub context: Context,
    pub whitespace: Whitespace,
}

/// Tells if a path is a different repository. git gives its folder as one file, with a `/` at its end.
pub(crate) fn is_repository(path: &RepoFilePath) -> bool {
    return path.as_path().as_os_str().as_encoded_bytes().ends_with(b"/");
}

/// The size comes from the object: the delta does not have it before the comparison. A file of a
/// worktree that is not staged has no object, but the delta has its size.
pub(crate) fn is_too_large(
    repo: &Repository,
    delta: &DiffDelta<'_>,
) -> bool {
    let sides = match delta.status() {
        Delta::Added => vec![delta.new_file()],
        Delta::Conflicted
        | Delta::Copied
        | Delta::Ignored
        | Delta::Modified
        | Delta::Renamed
        | Delta::Typechange
        | Delta::Unmodified
        | Delta::Unreadable
        | Delta::Untracked => vec![delta.old_file(), delta.new_file()],
        Delta::Deleted => vec![delta.old_file()],
    };
    let max_size = u64::try_from(MAX_BYTES).unwrap_or(u64::MAX);
    if sides.iter().any(|side| return side.size() > max_size) {
        return true;
    }
    return repo.odb().is_ok_and(|odb| {
        return sides.iter().any(|side| {
            return odb
                .read_header(side.id())
                .is_ok_and(|(size, _)| return size > MAX_BYTES);
        });
    });
}

/// Gives the diff of a file of a change set. `path` is a folder of the repository.
///
/// # Errors
/// When the repository cannot be read, or when the file has no change.
pub fn read(
    project: &ProjectPath,
    change_set: &ChangeSet,
    file: &ChangedFile,
    view: View,
) -> Result<FileDiff, DiffError> {
    let found = match change_set {
        ChangeSet::Commit(oid) => read_commits(
            project,
            CommitRange::one(*oid),
            file,
            view,
        )
        .or_error()?,
        ChangeSet::Commits(range) => read_commits(project, *range, file, view).or_error()?,
        ChangeSet::Staged(folder) => read_worktree(folder, file, view, changes::staged_diff).or_error()?,
        ChangeSet::Unstaged(folder) => read_worktree(
            folder,
            file,
            view,
            changes::unstaged_diff,
        )
        .or_error()?,
        ChangeSet::Worktree(folder) => read_worktree(
            folder,
            file,
            view,
            changes::worktree_diff,
        )
        .or_error()?,
    };
    // Without the whitespace, the diff of a file whose whitespace changes has no line
    match (found, view.whitespace) {
        (FileDiff::SameText, Whitespace::Hidden) => return Ok(FileDiff::Whitespace),
        (other, _) => return Ok(other),
    }
}

/// Compares the file in a diff that comes from [`file_options`].
fn diff_of_file(
    repo: &Repository,
    diff: &mut Diff<'_>,
    file: &ChangedFile,
    whitespace: Whitespace,
) -> Result<FileDiff, DiffError> {
    if file.old_path.is_some() {
        diff.find_similar(Some(
            DiffFindOptions::new().renames(true),
        ))
        .map_err(DiffError::Compare)
        .or_error()?;
    }
    // A path can also match a folder with this name
    let (position, delta) = diff
        .deltas()
        .enumerate()
        .find(|(_, delta)| return delta.new_file().path() == Some(file.path.as_path()))
        .ok_or(DiffError::NoChange)
        .or_error()?;
    if delta.status() == Delta::Typechange {
        return Ok(FileDiff::NewType);
    }
    if is_repository(&file.path) {
        return Ok(FileDiff::Repository);
    }
    if is_too_large(repo, &delta) {
        return Ok(FileDiff::TooLarge);
    }
    let compared = Patch::from_diff(diff, position)
        .map_err(DiffError::Compare)
        .or_error()?;
    // The comparison of the texts finds the binary files
    let is_binary = diff
        .get_delta(position)
        .is_some_and(|read_delta| return read_delta.flags().is_binary());
    match compared {
        None if is_binary => return Ok(FileDiff::Binary),
        None => return Ok(FileDiff::SameText),
        Some(found) if found.delta().flags().is_binary() => return Ok(FileDiff::Binary),
        Some(found) => return text_diff(&found, whitespace).map_err(DiffError::Compare),
    }
}

/// Removes the group of lines that starts at `hunk_start` when it has no added or deleted line.
fn drop_hunk_without_change(
    lines: &mut Vec<Line>,
    hunk_start: usize,
) {
    let has_change = lines.get(hunk_start..).is_some_and(|hunk_lines| {
        return hunk_lines.iter().any(|line| {
            return matches!(
                line.kind,
                LineKind::Added | LineKind::Deleted
            );
        });
    });
    if !has_change {
        lines.truncate(hunk_start);
    }
}

/// The options that compare only this file.
fn file_options(
    file: &ChangedFile,
    view: View,
) -> Result<DiffOptions, DiffError> {
    let mut options = DiffOptions::new();
    match view.context {
        Context::Changes => {}
        Context::File => {
            options.context_lines(FILE_CONTEXT);
        }
    }
    match view.whitespace {
        Whitespace::Hidden => {
            options.ignore_whitespace(true).ignore_blank_lines(true);
        }
        Whitespace::Shown => {}
    }
    // A path can contain `*`: it is not a pattern
    options.disable_pathspec_match(true);
    options
        .pathspec(file.path.as_path())
        .map_err(DiffError::Compare)
        .or_error()?;
    match &file.old_path {
        None => {}
        Some(old_path) => {
            options
                .pathspec(old_path.as_path())
                .map_err(DiffError::Compare)
                .or_error()?;
        }
    }
    return Ok(options);
}

/// The line has only whitespace, or nothing.
fn is_blank(content: &[u8]) -> bool {
    return content.iter().all(u8::is_ascii_whitespace);
}

/// The text of a line, without its newline. A line that is cut ends with "…".
fn line_text(content: &[u8]) -> String {
    let text = String::from_utf8_lossy(content);
    let mut chars = text.trim_matches(['\n', '\r']).chars();
    let mut shown: String = chars.by_ref().take(MAX_LINE_CHARS).collect();
    if chars.next().is_some() {
        shown.push('…');
    }
    return shown;
}

fn read_commits(
    project: &ProjectPath,
    range: CommitRange,
    file: &ChangedFile,
    view: View,
) -> Result<FileDiff, DiffError> {
    let repo = git::open_main(project).map_err(FilesError::from).or_error()?;
    let mut options = file_options(file, view).or_error()?;
    let mut diff = changes::range_diff(&repo, range, &mut options).or_error()?;
    return diff_of_file(&repo, &mut diff, file, view.whitespace);
}

/// Reads the diff of a file of a worktree, from the comparison that `compare` makes.
fn read_worktree(
    folder: &WorktreePath,
    file: &ChangedFile,
    view: View,
    compare: WorktreeCompare,
) -> Result<FileDiff, DiffError> {
    let repo = git::open(folder).map_err(FilesError::from).or_error()?;
    let mut options = file_options(file, view).or_error()?;
    let mut diff = compare(&repo, &mut options).or_error()?;
    let has_conflict = diff.deltas().any(|delta| return delta.status() == Delta::Conflicted);
    if has_conflict {
        diff = changes::conflict_diff(&repo, &mut options).or_error()?;
    }
    return diff_of_file(&repo, &mut diff, file, view.whitespace);
}

/// The lines of the diff. libgit2 keeps a blank line that is near another change: a hidden
/// whitespace also hides it.
fn text_diff(
    patch: &Patch<'_>,
    whitespace: Whitespace,
) -> Result<FileDiff, git2::Error> {
    let mut lines: Vec<Line> = Vec::new();
    // The changed lines that end with CRLF, and if a changed line ends with LF only
    let mut crlf_positions = Vec::new();
    let mut has_lf = false;
    let mut is_cut = false;
    // The first line of the last group of lines
    let mut hunk_start = 0;
    'hunks: for hunk_position in 0..patch.num_hunks() {
        if whitespace == Whitespace::Hidden {
            drop_hunk_without_change(&mut lines, hunk_start);
        }
        let (hunk, count) = patch.hunk(hunk_position).or_error()?;
        // A title needs a line below it
        if lines.len().saturating_add(1) >= MAX_LINES {
            is_cut = true;
            break;
        }
        hunk_start = lines.len();
        lines.push(Line {
            changed: Vec::new(),
            has_crlf_mark: false,
            is_moved: false,
            kind: LineKind::Hunk,
            new_number: None,
            old_number: None,
            text: line_text(hunk.header()),
        });
        for line_position in 0..count {
            if lines.len() >= MAX_LINES {
                is_cut = true;
                break 'hunks;
            }
            let line = patch.line_in_hunk(hunk_position, line_position).or_error()?;
            let kind = match line.origin_value() {
                DiffLineType::AddEOFNL
                | DiffLineType::Binary
                | DiffLineType::ContextEOFNL
                | DiffLineType::DeleteEOFNL
                | DiffLineType::FileHeader
                | DiffLineType::HunkHeader => LineKind::Note,
                DiffLineType::Addition => LineKind::Added,
                DiffLineType::Context => LineKind::Context,
                DiffLineType::Deletion => LineKind::Deleted,
            };
            let is_change = matches!(
                kind,
                LineKind::Added | LineKind::Deleted
            );
            if is_change && whitespace == Whitespace::Hidden && is_blank(line.content()) {
                continue;
            }
            if is_change {
                if line.content().ends_with(b"\r\n") {
                    crlf_positions.push(lines.len());
                }
                has_lf |= line.content().ends_with(b"\n") && !line.content().ends_with(b"\r\n");
            }
            // libgit2 gives a number to a note, but the file does not have this line
            let (new_number, old_number) = match kind {
                LineKind::Added | LineKind::Context | LineKind::Deleted => (line.new_lineno(), line.old_lineno()),
                LineKind::Hunk | LineKind::Note => (None, None),
            };
            lines.push(Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved: false,
                kind,
                new_number,
                old_number,
                text: line_text(line.content()),
            });
        }
    }
    // A cut leaves the loop before the check of its group
    if whitespace == Whitespace::Hidden {
        drop_hunk_without_change(&mut lines, hunk_start);
    }
    if lines.is_empty() {
        return Ok(FileDiff::SameText);
    }
    // Without a mark, a change of the line endings shows the same text two times
    if has_lf {
        for position in crlf_positions {
            match lines.get_mut(position) {
                None => {}
                Some(line) => line.has_crlf_mark = true,
            }
        }
    }
    let moved = moved_lines::find(&lines);
    for (line, is_moved) in lines.iter_mut().zip(moved) {
        line.is_moved = is_moved;
    }
    let changed = changed_parts::find(&lines, whitespace).or_error()?;
    for (line, parts) in lines.iter_mut().zip(changed) {
        line.changed = parts;
    }
    return Ok(FileDiff::Text(TextDiff {
        is_cut,
        lines,
    }));
}

#[cfg(test)]
mod tests {
    use crate::paths::RepoFilePath;
    use std::fs;
    use std::path::Path;

    use git2::Oid;
    use git2::ResetType;
    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::changes::ChangeKind;
    use crate::fixture::TestRepository;

    /// The mode of a normal file.
    const FILE: i32 = 0o100_644;

    /// The view that hides the whitespace.
    const HIDDEN: View = View {
        context: Context::Changes,
        whitespace: Whitespace::Hidden,
    };

    /// A file of a commit.
    struct Entry<'file> {
        name: &'file str,
        version: Version<'file>,
    }

    struct Version<'file> {
        content: &'file [u8],
        mode: i32,
    }

    #[test]
    fn a_binary_file_has_no_text() {
        let diff = diff_of(
            Some(regular(b"a\0b")),
            Some(regular(b"a\0c")),
        );
        assert_eq!(diff, FileDiff::Binary);
    }

    #[test]
    fn a_change_of_the_line_endings_has_a_mark() {
        let diff = diff_of(
            Some(regular(b"a\r\n")),
            Some(regular(b"a\n")),
        );
        assert_eq!(
            texts(&diff),
            ["@@ -1 +1 @@", "-a^M", "+a"]
        );
        let same_endings = diff_of(
            Some(regular(b"a\r\n")),
            Some(regular(b"b\r\n")),
        );
        assert_eq!(
            texts(&same_endings),
            ["@@ -1 +1 @@", "-a", "+b"]
        );
    }

    #[test]
    fn a_change_of_the_whitespace_only_is_hidden() {
        let before: &[u8] = b"fn main() {\n    run();\n}\n";
        let after: &[u8] = b"fn main() {\n\trun();  \n\n}\n";
        let shown = diff_with(
            Some(regular(before)),
            Some(regular(after)),
            View::default(),
        );
        assert!(matches!(shown, FileDiff::Text(_)));
        let hidden = diff_with(
            Some(regular(before)),
            Some(regular(after)),
            HIDDEN,
        );
        assert_eq!(hidden, FileDiff::Whitespace);
    }

    #[test]
    fn a_commit_that_does_not_change_the_file_is_an_error() {
        let TestRepository { dir, repo } = repository();
        let root = commit(&repo, &[entry("a", b"1")], None);
        let error = read(
            &ProjectPath::new(dir.path()),
            &ChangeSet::Commit(root),
            &file(None, "b"),
            View::default(),
        )
        .unwrap_err();
        assert!(
            matches!(error, DiffError::NoChange),
            "{error}"
        );
    }

    #[test]
    fn a_cut_diff_does_not_end_with_a_title() {
        // Each hunk has 8 rows: the title, 6 lines and a deleted line. The limit is a multiple of 8
        let text_of = |is_kept: fn(u32) -> bool| -> String {
            return (0..70_000)
                .filter(|number| return is_kept(*number))
                .map(|number| return format!("{number}\n"))
                .collect();
        };
        let before = text_of(|_| return true);
        let after = text_of(|number| return number % 10 != 5);
        let diff = diff_of(
            Some(regular(before.as_bytes())),
            Some(regular(after.as_bytes())),
        );
        let shown = lines(&diff);
        assert_eq!(shown.len(), MAX_LINES);
        assert_ne!(
            shown.last().unwrap().kind,
            LineKind::Hunk
        );
    }

    #[test]
    fn a_deleted_file_gives_its_lines() {
        let diff = diff_of(Some(regular(b"one\ntwo\n")), None);
        assert_eq!(
            texts(&diff),
            ["@@ -1,2 +0,0 @@", "-one", "-two"]
        );
    }

    #[test]
    fn a_file_in_conflict_gives_its_text_on_the_disk() {
        let TestRepository { dir, repo } = repository();
        let [base, ours, theirs] = [b"1\n", b"2\n", b"3\n"].map(|text| {
            return commit(&repo, &[entry("a", text)], None);
        });
        repo.reset(
            &repo.find_object(ours, None).unwrap(),
            ResetType::Hard,
            None,
        )
        .unwrap();
        let [base_tree, our_tree, their_tree] =
            [base, ours, theirs].map(|id| return repo.find_commit(id).unwrap().tree().unwrap());
        let mut merged = repo.merge_trees(&base_tree, &our_tree, &their_tree, None).unwrap();
        assert!(merged.has_conflicts());
        repo.checkout_index(Some(&mut merged), None).unwrap();
        let mut index = repo.index().unwrap();
        for entry in merged.iter() {
            index.add(&entry).unwrap();
        }
        assert!(index.has_conflicts());
        index.write().unwrap();
        fs::write(dir.path().join("a"), "2\nboth\n").unwrap();
        let found = changes::uncommitted_files(&WorktreePath::new(dir.path())).unwrap();
        assert_eq!(
            (found.staged.len(), found.unstaged.len()),
            (0, 1),
            "{found:?}"
        );
        let change_set = ChangeSet::Unstaged(WorktreePath::new(dir.path()));
        let diff = read(
            &ProjectPath::new(dir.path()),
            &change_set,
            &file(None, "a"),
            View::default(),
        )
        .unwrap();
        assert_eq!(
            texts(&diff),
            ["@@ -1 +1,2 @@", " 2", "+both"]
        );
    }

    #[test]
    fn a_file_staged_then_changed_has_a_diff_for_each_list() {
        let TestRepository { dir, repo } = repository();
        let root = commit(&repo, &[entry("a", b"1\n")], None);
        repo.reset(
            &repo.find_object(root, None).unwrap(),
            ResetType::Hard,
            None,
        )
        .unwrap();
        fs::write(dir.path().join("a"), "2\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("a")).unwrap();
        index.write().unwrap();
        fs::write(dir.path().join("a"), "3\n").unwrap();
        let folder = dir.path().to_path_buf();
        let read_in = |change_set: ChangeSet| {
            return texts(
                &read(
                    &ProjectPath::new(dir.path()),
                    &change_set,
                    &file(None, "a"),
                    View::default(),
                )
                .unwrap(),
            );
        };
        assert_eq!(
            read_in(ChangeSet::Staged(WorktreePath::new(
                folder.clone()
            ))),
            ["@@ -1 +1 @@", "-1", "+2"]
        );
        assert_eq!(
            read_in(ChangeSet::Unstaged(WorktreePath::new(
                folder.clone()
            ))),
            ["@@ -1 +1 @@", "-2", "+3"]
        );
        assert_eq!(
            read_in(ChangeSet::Worktree(WorktreePath::new(
                folder
            ))),
            ["@@ -1 +1 @@", "-1", "+3"]
        );
    }

    #[test]
    fn a_file_that_becomes_a_link_has_a_new_type() {
        let diff = diff_of(
            Some(regular(b"a\n")),
            Some(Version {
                content: b"b",
                mode: 0o120_000_i32,
            }),
        );
        assert_eq!(diff, FileDiff::NewType);
    }

    #[test]
    fn a_file_view_gives_all_the_lines() {
        let before = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";
        let after = "a\nb\nc\nd\ne\nf\ng\nh\ni\nJ\n";
        let changes_only = diff_of(
            Some(regular(before.as_bytes())),
            Some(regular(after.as_bytes())),
        );
        assert_eq!(
            lines(&changes_only).len(),
            6,
            "a title, 3 lines of context, - and +"
        );
        let view = View {
            context: Context::File,
            whitespace: Whitespace::Shown,
        };
        let all = diff_with(
            Some(regular(before.as_bytes())),
            Some(regular(after.as_bytes())),
            view,
        );
        assert_eq!(
            lines(&all).len(),
            12,
            "a title, 9 lines of context, - and +"
        );
    }

    #[test]
    fn a_file_with_a_special_name_is_not_a_pattern() {
        let TestRepository { dir, repo } = repository();
        let files = [
            entry("*", b"star\n"),
            entry("a", b"letter\n"),
        ];
        let root = commit(&repo, &files, None);
        let diff = read(
            &ProjectPath::new(dir.path()),
            &ChangeSet::Commit(root),
            &file(None, "*"),
            View::default(),
        )
        .unwrap();
        assert_eq!(texts(&diff), ["@@ -0,0 +1 @@", "+star"]);
    }

    #[test]
    fn a_file_without_a_newline_at_its_end_has_a_note() {
        let diff = diff_of(
            Some(regular(b"one\n")),
            Some(regular(b"one")),
        );
        assert_eq!(
            texts(&diff),
            [
                "@@ -1 +1 @@",
                "-one",
                "+one",
                " \\ No newline at end of file"
            ]
        );
        let note = lines(&diff).last().unwrap();
        assert_eq!(
            (note.old_number, note.new_number),
            (None, None)
        );
    }

    #[test]
    fn a_hidden_whitespace_ends_a_cut_diff_with_a_change() {
        // The second group has a blank line after each line: the cut falls before its change
        let before = format!(
            "a\n{}{}b\n",
            "y\n".repeat(10),
            "x\n".repeat(MAX_LINES)
        );
        let after = format!(
            "A\n{}{}B\n",
            "y\n".repeat(10),
            "x\n\n".repeat(MAX_LINES)
        );
        let diff = diff_with(
            Some(regular(before.as_bytes())),
            Some(regular(after.as_bytes())),
            HIDDEN,
        );
        assert!(
            matches!(&diff, FileDiff::Text(text) if text.is_cut),
            "{diff:?}"
        );
        let hunks = lines(&diff)
            .iter()
            .filter(|line| return line.kind == LineKind::Hunk)
            .count();
        assert_eq!(
            hunks, 1,
            "the cut group without a change goes away"
        );
    }

    #[test]
    fn a_hidden_whitespace_keeps_the_other_changes() {
        let before: &[u8] = b"a\nb\n";
        let after: &[u8] = b"a\n\n  b\nc\n";
        let diff = diff_with(
            Some(regular(before)),
            Some(regular(after)),
            HIDDEN,
        );
        let changed: Vec<String> = texts(&diff)
            .into_iter()
            .filter(|text| return text.starts_with(['+', '-']))
            .collect();
        assert_eq!(changed, ["+c"]);
    }

    #[test]
    fn a_hidden_whitespace_removes_a_group_of_blank_lines_only() {
        let before: &[u8] = b"a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";
        let after: &[u8] = b"a\n\nb\nc\nd\ne\nf\ng\nh\ni\nJ\n";
        let diff = diff_with(
            Some(regular(before)),
            Some(regular(after)),
            HIDDEN,
        );
        let hunks = lines(&diff)
            .iter()
            .filter(|line| return line.kind == LineKind::Hunk)
            .count();
        assert_eq!(
            hunks, 1,
            "the group of the blank line goes away"
        );
    }

    #[test]
    fn a_huge_diff_is_cut() {
        let text = "x\n".repeat(MAX_LINES + 10);
        match diff_of(None, Some(regular(text.as_bytes()))) {
            FileDiff::Text(text_diff) => {
                assert_eq!(
                    (text_diff.is_cut, text_diff.lines.len()),
                    (true, MAX_LINES)
                );
            }
            other @ (FileDiff::Binary
            | FileDiff::NewType
            | FileDiff::Repository
            | FileDiff::SameText
            | FileDiff::TooLarge
            | FileDiff::Whitespace) => {
                panic!("{other:?}")
            }
        }
    }

    #[test]
    fn a_large_file_is_not_compared() {
        let text = vec![b'x'; MAX_BYTES + 1];
        assert_eq!(
            diff_of(
                Some(regular(b"x")),
                Some(regular(&text))
            ),
            FileDiff::TooLarge
        );
        assert_eq!(
            diff_of(Some(regular(&text)), None),
            FileDiff::TooLarge
        );
    }

    #[test]
    fn a_long_line_is_cut() {
        let full = "x".repeat(MAX_LINE_CHARS);
        assert_eq!(
            line_text(format!("{full}\n").as_bytes()),
            full
        );
        assert_eq!(
            line_text(format!("{full}x\n").as_bytes()),
            format!("{full}…")
        );
    }

    #[test]
    fn a_modified_file_gives_the_numbers_of_its_lines() {
        let before = b"1\n2\n3\n4\n5\n6\n";
        let diff = diff_of(
            Some(regular(before)),
            Some(regular(b"1\n2\n3\n4\nfive\n6\n")),
        );
        let numbers: Vec<_> = lines(&diff)
            .iter()
            .map(|line| {
                return (
                    line.kind,
                    line.old_number,
                    line.new_number,
                );
            })
            .collect();
        assert_eq!(
            numbers,
            [
                (LineKind::Hunk, None, None),
                (LineKind::Context, Some(2), Some(2)),
                (LineKind::Context, Some(3), Some(3)),
                (LineKind::Context, Some(4), Some(4)),
                (LineKind::Deleted, Some(5), None),
                (LineKind::Added, None, Some(5)),
                (LineKind::Context, Some(6), Some(6)),
            ]
        );
    }

    #[test]
    fn a_modified_line_gives_the_characters_that_change() {
        let diff = diff_of(
            Some(regular(b"tax = 0.2\n")),
            Some(regular(b"tax = 0.35\n")),
        );
        let changed: Vec<&str> = lines(&diff)
            .iter()
            .flat_map(|line| {
                return line
                    .changed
                    .iter()
                    .filter_map(|part| return line.text.get(part.clone()));
            })
            .collect();
        assert_eq!(changed, ["2", "35"]);
    }

    #[test]
    fn a_moved_block_has_a_mark() {
        let block = "fn total(cart: &Cart) {\n    cart.sum()\n}\n";
        let context = "a\nb\nc\nd\ne\nf\ng\nh\n";
        let before = format!("{block}{context}");
        let after = format!("{context}{block}new\n");
        let diff = diff_of(
            Some(regular(before.as_bytes())),
            Some(regular(after.as_bytes())),
        );
        let changes: Vec<bool> = lines(&diff)
            .iter()
            .filter(|line| {
                return matches!(
                    line.kind,
                    LineKind::Added | LineKind::Deleted
                );
            })
            .map(|line| return line.is_moved)
            .collect();
        assert_eq!(
            changes,
            [
                true,
                true,
                true,
                true,
                true,
                true,
                false
            ]
        );
    }

    #[test]
    fn a_nested_repository_is_not_an_empty_file() {
        let TestRepository { dir, .. } = repository();
        Repository::init(dir.path().join("nested")).unwrap();
        fs::write(dir.path().join("nested/a"), "a").unwrap();
        let files = changes::uncommitted_files(&WorktreePath::new(dir.path())).unwrap();
        let change_set = ChangeSet::Unstaged(WorktreePath::new(dir.path()));
        let diffs: Vec<FileDiff> = files
            .unstaged
            .iter()
            .map(|nested| {
                return read(
                    &ProjectPath::new(dir.path()),
                    &change_set,
                    nested,
                    View::default(),
                )
                .unwrap();
            })
            .collect();
        assert_eq!(diffs, [FileDiff::Repository]);
    }

    #[test]
    fn a_new_mode_or_an_empty_file_does_not_change_the_text() {
        let script = diff_of(
            Some(regular(b"a\n")),
            Some(Version {
                content: b"a\n",
                mode: 0o100_755_i32,
            }),
        );
        assert_eq!(script, FileDiff::SameText);
        assert_eq!(
            diff_of(None, Some(regular(b""))),
            FileDiff::SameText
        );
    }

    #[test]
    fn a_range_gives_one_diff_for_its_commits() {
        let TestRepository { dir, repo } = repository();
        let root = commit(&repo, &[entry("a", b"1\n")], None);
        let oldest = commit(&repo, &[entry("a", b"2\n")], Some(root));
        let newest = commit(
            &repo,
            &[entry("a", b"3\n")],
            Some(oldest),
        );
        let change_set = ChangeSet::Commits(CommitRange { newest, oldest });
        let diff = read(
            &ProjectPath::new(dir.path()),
            &change_set,
            &file(None, "a"),
            View::default(),
        )
        .unwrap();
        let changed: Vec<&str> = lines(&diff)
            .iter()
            .filter(|line| return line.kind != LineKind::Hunk)
            .map(|line| return line.text.as_str())
            .collect();
        assert_eq!(changed, ["1", "3"], "2 does not show");
    }

    #[test]
    fn a_renamed_file_is_compared_to_its_old_path() {
        let TestRepository { dir, repo } = repository();
        let before = b"a text\nthat is long enough\nfor the search\nof the renamed files\n";
        let after = b"a text\nthat is long enough\nfor the search\nof the renamed files\nend\n";
        let root = commit(&repo, &[entry("old", before)], None);
        let next = commit(
            &repo,
            &[entry("new", after)],
            Some(root),
        );
        let diff = read(
            &ProjectPath::new(dir.path()),
            &ChangeSet::Commit(next),
            &file(Some("old"), "new"),
            View::default(),
        )
        .unwrap();
        assert_eq!(texts(&diff).last().unwrap(), "+end");
        assert_eq!(texts(&diff).len(), 5);
    }

    #[test]
    fn an_uncommitted_file_is_compared_to_the_last_commit() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            &[
                entry("a", b"1\n"),
                entry("gone", b"1\n"),
            ],
            None,
        );
        let object = repo.find_object(root, None).unwrap();
        repo.reset(&object, ResetType::Hard, None).unwrap();
        fs::write(dir.path().join("a"), "2\n").unwrap();
        fs::write(dir.path().join("empty"), "").unwrap();
        fs::write(
            dir.path().join("large"),
            vec![b'x'; MAX_BYTES + 1],
        )
        .unwrap();
        fs::write(dir.path().join("new"), "new\n").unwrap();
        fs::remove_file(dir.path().join("gone")).unwrap();
        let change_set = ChangeSet::Worktree(WorktreePath::new(dir.path()));
        let read_file = |path| {
            return read(
                &ProjectPath::new(dir.path()),
                &change_set,
                &file(None, path),
                View::default(),
            );
        };
        assert_eq!(
            texts(&read_file("a").unwrap()),
            ["@@ -1 +1 @@", "-1", "+2"]
        );
        assert_eq!(
            read_file("empty").unwrap(),
            FileDiff::SameText
        );
        assert_eq!(
            read_file("large").unwrap(),
            FileDiff::TooLarge
        );
        assert_eq!(
            texts(&read_file("new").unwrap()),
            ["@@ -0,0 +1 @@", "+new"]
        );
        assert_eq!(
            texts(&read_file("gone").unwrap()),
            ["@@ -1 +0,0 @@", "-1"]
        );
        let error = read_file("other").unwrap_err();
        assert!(
            matches!(error, DiffError::NoChange),
            "{error}"
        );
    }

    fn commit(
        repo: &Repository,
        files: &[Entry<'_>],
        parent: Option<Oid>,
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        for Entry { name, version } in files {
            builder
                .insert(
                    name,
                    repo.blob(version.content).unwrap(),
                    version.mode,
                )
                .unwrap();
        }
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let commits: Vec<_> = parent.iter().map(|id| return repo.find_commit(*id).unwrap()).collect();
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

    /// The diff of the file `a` between two versions.
    fn diff_of(
        before: Option<Version<'_>>,
        after: Option<Version<'_>>,
    ) -> FileDiff {
        return diff_with(before, after, View::default());
    }

    /// The diff of the file `a` from its version `before` to its version `after`.
    fn diff_with(
        before: Option<Version<'_>>,
        after: Option<Version<'_>>,
        view: View,
    ) -> FileDiff {
        let TestRepository { dir, repo } = repository();
        let [old, new] = [before, after].map(|version| {
            return version
                .into_iter()
                .map(|found| {
                    return Entry {
                        name: "a",
                        version: found,
                    };
                })
                .collect::<Vec<_>>();
        });
        let root = commit(&repo, &old, None);
        let next = commit(&repo, &new, Some(root));
        return read(
            &ProjectPath::new(dir.path()),
            &ChangeSet::Commit(next),
            &file(None, "a"),
            view,
        )
        .unwrap();
    }

    const fn entry<'file>(
        name: &'file str,
        content: &'file [u8],
    ) -> Entry<'file> {
        return Entry {
            name,
            version: regular(content),
        };
    }

    fn file(
        old_path: Option<&str>,
        path: &str,
    ) -> ChangedFile {
        return ChangedFile {
            kind: ChangeKind::Modified,
            old_path: old_path.map(RepoFilePath::new),
            path: RepoFilePath::new(path),
        };
    }

    fn lines(diff: &FileDiff) -> &[Line] {
        match diff {
            FileDiff::Binary
            | FileDiff::NewType
            | FileDiff::Repository
            | FileDiff::SameText
            | FileDiff::TooLarge
            | FileDiff::Whitespace => panic!("{diff:?}"),
            FileDiff::Text(text) => return &text.lines,
        }
    }

    /// A normal file.
    const fn regular(content: &[u8]) -> Version<'_> {
        return Version { content, mode: FILE };
    }

    fn repository() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        return TestRepository { dir, repo };
    }

    /// The lines as git writes them.
    fn texts(diff: &FileDiff) -> Vec<String> {
        return lines(diff)
            .iter()
            .map(|line| {
                let sign = match line.kind {
                    LineKind::Added => "+",
                    LineKind::Context | LineKind::Note => " ",
                    LineKind::Deleted => "-",
                    LineKind::Hunk => "",
                };
                let text = format!("{sign}{}", line.text);
                if line.has_crlf_mark {
                    return format!("{text}^M");
                }
                return text;
            })
            .collect();
    }
}
