//! A commit on one line: the color of its branch, its title, then some texts on the right.

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::FontId;
use eframe::egui::Rect;
use eframe::egui::RichText;
use gitkree_core::git::CommitRow;
use gitkree_core::git::RepoSnapshot;

use crate::graph_view::branch_color;
use crate::theme;

const DOT_RADIUS: f32 = 4.0;

/// Draws the commit in `rect`. `ends` are the texts on the right, from the last one. A long title is cut.
pub(crate) fn show(
    ui: &mut egui::Ui,
    rect: Rect,
    snap: &RepoSnapshot,
    commit: &CommitRow,
    font: &FontId,
    ends: &[String],
) {
    let inside = rect.shrink2(egui::vec2(theme::SMALL, 0.0));
    let center = egui::pos2(
        inside.left() + DOT_RADIUS,
        inside.center().y,
    );
    let dot = color(ui.visuals(), snap, commit);
    ui.painter().circle_filled(center, DOT_RADIUS, dot);
    let texts = inside.with_min_x(center.x + DOT_RADIUS + theme::SMALL);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(texts).layout(layout));
    right.spacing_mut().item_spacing.x = theme::MEDIUM;
    for text in ends {
        let end = RichText::new(text).font(font.clone()).weak();
        right.add(egui::Label::new(end).selectable(false));
    }
    let left = egui::Layout::left_to_right(egui::Align::Center);
    right.with_layout(left, |title| {
        let summary = RichText::new(&commit.summary).font(font.clone());
        title.add(egui::Label::new(summary).selectable(false).truncate());
    });
}

/// The color of the branch of a commit. A commit of the main branch is gray.
fn color(
    visuals: &egui::Visuals,
    snap: &RepoSnapshot,
    commit: &CommitRow,
) -> Color32 {
    return commit
        .owner
        .and_then(|owner| return snap.colors.get(owner.get()).copied().flatten())
        .map_or_else(
            || return visuals.weak_text_color(),
            |found| return branch_color(visuals, found),
        );
}
