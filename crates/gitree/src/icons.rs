//! The icons of the app, from the Phosphor icon font. An icon is a character: it goes in a normal
//! text, and it takes the color and the size of the text.

pub use egui_phosphor::regular::{
    CLOUD as REMOTE_BRANCH, FOLDER as WORKTREE, GIT_BRANCH as LOCAL_BRANCH, TAG,
};

/// Adds the Phosphor font after the text fonts.
pub fn set_fonts(ctx: &eframe::egui::Context) {
    let mut fonts = eframe::egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
}
