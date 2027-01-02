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
/// The author of each line of a diff.
pub(crate) const BLAME: &str = regular::USER;
/// The files of a worktree that are not committed.
pub(crate) const CHANGES: &str = regular::PENCIL_SIMPLE;
/// A list opens under the text before it.
pub(crate) const CHOICES: &str = regular::CARET_DOWN;
pub(crate) const CLOSE: &str = regular::X;
/// A list that is closed.
pub(crate) const CLOSED: &str = regular::CARET_RIGHT;
/// A conflict to resolve.
pub(crate) const CONFLICT: &str = regular::EXCLAMATION_MARK;
pub(crate) const COPY: &str = regular::COPY;
/// A worktree without a branch.
pub(crate) const DETACHED: &str = regular::WARNING;
/// The end of the changes of a file that are not staged.
pub(crate) const DISCARD: &str = regular::ARROW_U_UP_LEFT;
/// The button of a list of files that discards the changes of all its files.
pub(crate) const DISCARD_ALL: &str = "discard all";
/// The change of the message of a commit.
pub(crate) const EDIT: &str = regular::PENCIL_SIMPLE;
pub(crate) const FETCH: &str = regular::CLOUD_ARROW_DOWN;
/// A folder that has repositories.
pub(crate) const FOLDER: &str = regular::FOLDER;
/// The folders of the user.
pub(crate) const FOLDERS: &str = regular::FOLDERS;
/// The view of all the lines of a file in a diff.
pub(crate) const FULL_FILE: &str = regular::ARROWS_OUT_LINE_VERTICAL;
/// The commits that change the file of a diff.
pub(crate) const HISTORY: &str = regular::CLOCK_COUNTER_CLOCKWISE;
pub(crate) const LOCAL_BRANCH: &str = regular::FOLDER;
/// The menu of the app.
#[cfg(target_os = "linux")]
pub(crate) const MENU: &str = regular::LIST;
/// The lines of a diff that only change their place.
pub(crate) const MOVED_LINES: &str = regular::SWAP;
/// The commit after the current one, in the ones of a search.
pub(crate) const NEXT: &str = regular::CARET_DOWN;
/// The file of a diff in the IDE.
pub(crate) const OPEN_IN_IDE: &str = regular::ARROW_SQUARE_OUT;
/// The options of the app.
pub(crate) const OPTIONS: &str = regular::GEAR;
/// The mark of a parent: the history goes back to it.
pub(crate) const PARENT: &str = regular::ARROW_ELBOW_LEFT_UP;
/// The commit before the current one, in the ones of a search.
pub(crate) const PREVIOUS: &str = regular::CARET_UP;
pub(crate) const REMOTE_BRANCH: &str = regular::CLOUD;
pub(crate) const SEARCH: &str = regular::MAGNIFYING_GLASS;
/// The split mode of a diff: the old text on the left, the new text on the right.
pub(crate) const SPLIT: &str = regular::COLUMNS;
/// The changes that a stash keeps.
pub(crate) const STASH: &str = regular::ARCHIVE;
/// The unified mode of a diff: the old and the new lines in one column.
pub(crate) const UNIFIED: &str = regular::ROWS;
/// The whitespace of a diff: a pilcrow.
pub(crate) const WHITESPACE: &str = regular::PARAGRAPH;
/// The long lines of a diff continue on the next line.
pub(crate) const WRAP: &str = regular::ARROW_ELBOW_DOWN_LEFT;

pub(crate) struct StageButton {
    pub hint: &'static str,
    pub icon: &'static str,
}

/// The icon of a kind of change.
pub(crate) const fn change_icon(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => return regular::PLUS,
        ChangeKind::Conflicted { .. } => return CONFLICT,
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
        Action::Stage => return "stage all",
        Action::Unstage => return "unstage all",
    }
}

/// The button of a file row.
pub(crate) const fn stage_button(action: Action) -> StageButton {
    match action {
        Action::Stage => {
            return StageButton {
                hint: "Stage",
                icon: regular::PLUS_CIRCLE,
            };
        }
        Action::Unstage => {
            return StageButton {
                hint: "Unstage",
                icon: regular::MINUS_CIRCLE,
            };
        }
    }
}
