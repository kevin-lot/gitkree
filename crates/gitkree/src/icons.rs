//! The icons of the app, from the Phosphor icon font. An icon is a character: it goes in a normal
//! text, and it takes the color and the size of the text.

use egui_phosphor::regular;
use gitkree_core::changes::ChangeKind;
use gitkree_core::git::ItemKind;
use gitkree_core::stage::Action;

pub(crate) const ADD: &str = regular::PLUS;
/// The commits of a branch that its upstream does not have.
pub(crate) const AHEAD: &str = regular::ARROW_UP;
/// The commits of the upstream that the branch does not have.
pub(crate) const BEHIND: &str = regular::ARROW_DOWN;
/// The files of a worktree that are not committed.
pub(crate) const CHANGES: &str = regular::PENCIL_SIMPLE;
pub(crate) const CLOSE: &str = regular::X;
/// A closed project in the sidebar.
pub(crate) const CLOSED: &str = regular::CARET_RIGHT;
pub(crate) const COPY: &str = regular::COPY;
/// A worktree without a branch.
pub(crate) const DETACHED: &str = regular::WARNING;
pub(crate) const FETCH: &str = regular::CLOUD_ARROW_DOWN;
/// The view of all the lines of a file in a diff.
pub(crate) const FULL_FILE: &str = regular::ARROWS_OUT_LINE_VERTICAL;
/// A linked worktree, or a branch that is checked out in one. The main worktree has no icon.
pub(crate) const LINKED_WORKTREE: &str = regular::LINK;
/// A local branch that no worktree has.
pub(crate) const LOCAL_BRANCH: &str = regular::LAPTOP;
/// The open project in the sidebar.
pub(crate) const OPEN: &str = regular::CARET_DOWN;
/// The options of the app.
pub(crate) const OPTIONS: &str = regular::GEAR;
/// The mark of a parent: the history goes back to it.
pub(crate) const PARENT: &str = regular::ARROW_ELBOW_LEFT_UP;
pub(crate) const REMOTE_BRANCH: &str = regular::CLOUD;
/// The split mode of a diff: the old text on the left, the new text on the right.
pub(crate) const SPLIT: &str = regular::COLUMNS;
pub(crate) const TAG: &str = regular::TAG;
/// The removal of a worktree, and the deletion of a branch.
pub(crate) const TRASH: &str = regular::TRASH;
/// The unified mode of a diff: the old and the new lines in one column.
pub(crate) const UNIFIED: &str = regular::ROWS;
/// The whitespace of a diff: a pilcrow.
pub(crate) const WHITESPACE: &str = regular::PARAGRAPH;

/// The icon of a kind of change.
pub(crate) const fn change_icon(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => return regular::PLUS,
        ChangeKind::Deleted => return regular::MINUS,
        ChangeKind::Modified => return regular::PENCIL_SIMPLE,
        ChangeKind::Renamed => return regular::ARROW_RIGHT,
    }
}

/// The name of a kind of item.
pub(crate) const fn item_hint(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::LocalBranch => return "Local branch",
        ItemKind::RemoteBranch => return "Remote branch",
        ItemKind::Worktree => return "Worktree",
    }
}

/// The button of a list of files that stages or unstages all its files.
pub(crate) const fn stage_all(action: Action) -> &'static str {
    match action {
        Action::Stage => return "Stage all",
        Action::Unstage => return "Unstage all",
    }
}

/// The icon of the button of a file row, and its hint.
pub(crate) const fn stage_icon(action: Action) -> (&'static str, &'static str) {
    match action {
        Action::Stage => return (regular::PLUS_CIRCLE, "Stage"),
        Action::Unstage => return (regular::MINUS_CIRCLE, "Unstage"),
    }
}
