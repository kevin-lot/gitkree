//! The icons of the app, from the Phosphor icon font. An icon is a character: it goes in a normal
//! text, and it takes the color and the size of the text.

use eframe::egui;
use egui_phosphor::{Variant, regular};
use gitkree_core::git::ItemKind;

pub(crate) const CLOSE: &str = regular::X;
pub(crate) const LOCAL_BRANCH: &str = regular::GIT_BRANCH;
pub(crate) const REMOTE_BRANCH: &str = regular::CLOUD;
pub(crate) const TAG: &str = regular::TAG;
pub(crate) const WORKTREE: &str = regular::FOLDER;

/// The name of a kind of item.
pub(crate) const fn item_hint(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::LocalBranch => return "Local branch",
        ItemKind::RemoteBranch => return "Remote branch",
        ItemKind::Worktree => return "Worktree",
    }
}

/// The icon of a kind of item.
pub(crate) const fn item_icon(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::LocalBranch => return LOCAL_BRANCH,
        ItemKind::RemoteBranch => return REMOTE_BRANCH,
        ItemKind::Worktree => return WORKTREE,
    }
}

/// Adds the Phosphor font after the text fonts.
pub(crate) fn set_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, Variant::Regular);
    ctx.set_fonts(fonts);
}
