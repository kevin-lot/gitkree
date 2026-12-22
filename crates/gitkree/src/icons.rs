//! The icons of the app, from the Phosphor icon font. An icon is a character: it goes in a normal
//! text, and it takes the color and the size of the text.

use eframe::egui;
use egui_phosphor::{
    Variant,
    regular,
};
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

/// The name that `egui_phosphor` gives to its font.
const FONT: &str = "phosphor";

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

/// Adds the Phosphor font after the text fonts.
pub(crate) fn set_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, Variant::Regular);
    // `add_to_fonts` adds the icons to the proportional texts only
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push(FONT.to_owned());
    ctx.set_fonts(fonts);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_text_font_has_the_icons() {
        let ctx = egui::Context::default();
        set_fonts(&ctx);
        let mut found = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            found = [
                egui::FontId::monospace(13.0),
                egui::FontId::proportional(13.0),
            ]
            .map(|font| return ui.fonts_mut(|fonts| return fonts.has_glyphs(&font, COPY)))
            .to_vec();
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        assert_eq!(found, [true, true]);
    }
}
