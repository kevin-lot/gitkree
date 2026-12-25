//! The history of the file of the diff: the list of the commits that change it, above the diff.

use eframe::egui::{
    self,
    CursorIcon,
    RichText,
};
use gitkree_core::changes::{
    ChangeSet,
    ChangedFile,
    FilesError,
};
use gitkree_core::file_history::{
    Start,
    Version,
};
use gitkree_core::git::{
    CommitRow,
    RepoSnapshot,
};
use gitkree_core::paths::ProjectPath;
use gitkree_exit::OrNone as _;
use jiff::Timestamp;

use crate::graph_view::{
    self,
    branch_color,
    selected_commit,
};
use crate::loaded::Loaded;
use crate::search::Step;
use crate::{
    drag,
    theme,
    time_marks,
};

/// The most characters of an author: the title of the commit needs the space.
const AUTHOR_MAX: usize = 24;
const DOT_RADIUS: f32 = 4.0;
/// The most rows on the screen: a longer list scrolls.
const ROWS_SHOWN: f32 = 6.0;

pub(crate) struct FileHistory {
    pub project: ProjectPath,
    /// The list brings the selected commit into the view: the keyboard selected it.
    pub reveals: bool,
    /// None in a repository without a commit.
    pub start: Option<Start>,
    pub state: Loaded<Vec<Version>, FilesError>,
}

impl FileHistory {
    /// Tells if the list has this file of this change set.
    pub(crate) fn has(&self, change_set: &ChangeSet, file: &ChangedFile) -> bool {
        let commit = selected_commit(change_set);
        return self.state.ready().is_some_and(|versions| {
            return versions.iter().any(|version| {
                return Some(version.commit) == commit && version.file.path == file.path;
            });
        });
    }

    pub(crate) const fn new(project: ProjectPath, start: Option<Start>) -> Self {
        let state = match start {
            None => Loaded::Ready(Vec::new()),
            Some(_) => Loaded::Loading,
        };
        return Self {
            project,
            reveals: false,
            start,
            state,
        };
    }

    /// The version before or after the one of `shown` in the list. Without it, a step forward gives the first
    /// one. The list does not go round.
    pub(crate) fn next(
        &self,
        snap: &RepoSnapshot,
        shown: &ChangeSet,
        step: Step,
    ) -> Option<Version> {
        let rows = self
            .state
            .ready()
            .map(|found| return rows(snap, found))
            .or_none()?;
        let next = match (position(&rows, shown), step) {
            (None, Step::Back) => return None,
            (None, Step::Forward) => 0,
            (Some(at), Step::Back) => at.checked_sub(1).or_none()?,
            (Some(at), Step::Forward) => at.saturating_add(1),
        };
        return rows.get(next).map(|row| return row.version.clone());
    }

    /// Shows the list, and gives the version that the user clicks. `shown` is the change set of the diff.
    pub(crate) fn show(
        &self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        shown: &ChangeSet,
    ) -> Option<Version> {
        return self
            .state
            .show(ui, |list, versions| {
                let found = rows(snap, versions);
                if found.is_empty() {
                    let text = "No loaded commit changes this file";
                    list.label(RichText::new(text).weak());
                    return None;
                }
                return self.show_rows(list, snap, &found, position(&found, shown));
            })
            .flatten();
    }

    fn show_rows(
        &self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        found: &[Row<'_>],
        selected: Option<usize>,
    ) -> Option<Version> {
        let now = Timestamp::now().as_second();
        let mut clicked = None;
        ui.scope(|block| {
            block.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .id_salt("history")
                .auto_shrink([false, true])
                .max_height(theme::ROW_H * ROWS_SHOWN)
                .show_rows(block, theme::ROW_H, found.len(), |list, range| {
                    match selected.filter(|_| return self.reveals) {
                        None => {}
                        Some(row) => {
                            graph_view::reveal_row(list, range.start, row, theme::ROW_H);
                        }
                    }
                    let start = range.start;
                    for (at, row) in found.get(range).unwrap_or_default().iter().enumerate() {
                        let is_selected = selected == Some(start.saturating_add(at));
                        if row.show(list, snap, is_selected, now).clicked() {
                            clicked = Some(row.version.clone());
                        }
                    }
                });
        });
        return clicked;
    }
}

/// A version whose commit is in the graph.
struct Row<'data> {
    commit: &'data CommitRow,
    version: &'data Version,
}

impl Row<'_> {
    /// Draws the color of the branch, the title, the author and the age.
    fn show(
        &self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        is_selected: bool,
        now: i64,
    ) -> egui::Response {
        let size = egui::vec2(ui.available_width(), theme::ROW_H);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let visuals = ui.visuals();
        let fill = match (is_selected, response.hovered()) {
            (true, _) => visuals.selection.bg_fill.gamma_multiply(0.5),
            (false, true) => visuals.widgets.hovered.weak_bg_fill,
            (false, false) => egui::Color32::TRANSPARENT,
        };
        let color = self
            .commit
            .owner
            .and_then(|owner| return snap.colors.get(owner.get()).copied().flatten())
            .map_or_else(
                || return visuals.weak_text_color(),
                |found| return branch_color(visuals, found),
            );
        ui.painter().rect_filled(rect, theme::RADIUS, fill);
        let inside = rect.shrink2(egui::vec2(theme::SMALL, 0.0));
        let center = egui::pos2(inside.left() + DOT_RADIUS, inside.center().y);
        ui.painter().circle_filled(center, DOT_RADIUS, color);
        let texts = inside.with_min_x(center.x + DOT_RADIUS + theme::SMALL);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(texts).layout(layout),
            |right| {
                right.spacing_mut().item_spacing.x = theme::MEDIUM;
                let author = drag::cut(self.commit.author.name.as_str(), AUTHOR_MAX);
                for text in [time_marks::age(self.commit.time, now), author] {
                    right.add(egui::Label::new(RichText::new(text).weak()).selectable(false));
                }
                let left = egui::Layout::left_to_right(egui::Align::Center);
                right.with_layout(left, |title| {
                    title.add(
                        egui::Label::new(&self.commit.summary)
                            .selectable(false)
                            .truncate(),
                    );
                });
            },
        );
        return response.on_hover_cursor(CursorIcon::PointingHand);
    }
}

/// The place of the commit of a change set in the list.
fn position(rows: &[Row<'_>], shown: &ChangeSet) -> Option<usize> {
    let commit = selected_commit(shown).or_none()?;
    return rows
        .iter()
        .position(|row| return row.version.commit == commit);
}

/// The versions whose commit is in the graph: the history can go further than the loaded commits.
fn rows<'data>(snap: &'data RepoSnapshot, versions: &'data [Version]) -> Vec<Row<'data>> {
    return versions
        .iter()
        .filter_map(|version| {
            return snap
                .commit(version.commit)
                .map(|commit| return Row { commit, version });
        })
        .collect();
}
