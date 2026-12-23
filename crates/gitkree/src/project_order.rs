//! The order of the projects in the sidebar: the user drags the title of a project between two others.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    CursorIcon,
    Rangef,
    Stroke,
};

use crate::theme;

/// The width of the line that shows the new place.
const LINE_W: f32 = 2.0;
/// The most points that the list scrolls in a frame, when the pointer is near its top or its bottom.
const SCROLL_STEP: f32 = 8.0;

/// The project that the user drags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Dragged {
    /// The name next to the pointer.
    pub name: String,
    pub project: PathBuf,
}

/// The new place of a project in the list.
pub(crate) struct Move {
    pub place: usize,
    pub project: PathBuf,
}

/// Puts a project at a place of the list: the place 0 is before the first project.
pub(crate) fn move_to(projects: &mut Vec<PathBuf>, project: &Path, place: usize) {
    let from = match projects.iter().position(|path| return path == project) {
        None => return,
        Some(from) => from,
    };
    // The projects after it go up when it leaves the list
    let to = place.saturating_sub(usize::from(place > from));
    let moved = projects.remove(from);
    projects.insert(to.min(projects.len()), moved);
}

/// During the drag of a project, shows its new place with a line, and gives it after the drop. `rows` are the heights of
/// the projects on the screen, and `side` is the place where a drop counts.
pub(crate) fn show(
    ui: &egui::Ui,
    projects: &[PathBuf],
    rows: &[Rangef],
    side: egui::Rect,
) -> Option<Move> {
    let dragged = egui::DragAndDrop::payload::<Dragged>(ui.ctx());
    let pointer = ui
        .ctx()
        .pointer_interact_pos()
        .filter(|pos| return side.contains(*pos));
    let (project, pos) = match (dragged, pointer) {
        (None, _) | (_, None) => return None,
        (Some(thing), Some(pos)) => (thing.project.clone(), pos),
    };
    scroll(ui, pos.y);
    let place = place(rows, pos.y);
    let from = projects.iter().position(|path| return *path == project);
    // Before or after itself: nothing moves
    if from.is_none_or(|from| return place == from || place == from.saturating_add(1)) {
        return None;
    }
    let line = Stroke::new(LINE_W, theme::BLUE);
    ui.painter()
        .hline(ui.max_rect().x_range(), line_y(rows, place), line);
    let is_dropped = ui.input(|input| return input.pointer.any_released());
    return is_dropped.then_some(Move { place, project });
}

/// Starts the drag of a project from its title.
pub(crate) fn start(title: &egui::Response, name: &str, project: &Path) {
    if title.drag_started() {
        title.dnd_set_drag_payload(Dragged {
            name: name.to_owned(),
            project: project.to_path_buf(),
        });
    }
    if title.dragged() {
        title.ctx.set_cursor_icon(CursorIcon::Grabbing);
    }
}

/// The middle of the space before a place.
fn line_y(rows: &[Rangef], place: usize) -> f32 {
    let before = place
        .checked_sub(1)
        .and_then(|last| return rows.get(last))
        .map(|row| return row.max);
    let after = rows.get(place).map(|row| return row.min);
    match (before, after) {
        (None, None) => return 0.0,
        // Inside the list: its border hides what is out of it
        (None, Some(y)) => return y + LINE_W / 2.0,
        (Some(y), None) => return y - LINE_W / 2.0,
        (Some(bottom), Some(top)) => return f32::midpoint(bottom, top),
    }
}

/// The place under the pointer: after each project whose middle is above it.
fn place(rows: &[Rangef], y: f32) -> usize {
    return rows.iter().filter(|row| return row.center() < y).count();
}

/// Scrolls a long list when the pointer is near its top or its bottom.
fn scroll(ui: &egui::Ui, y: f32) {
    let list = ui.clip_rect();
    let above = (list.top() + theme::ROW_H - y).clamp(0.0, SCROLL_STEP);
    let below = (y - list.bottom() + theme::ROW_H).clamp(0.0, SCROLL_STEP);
    if above > 0.0 || below > 0.0 {
        ui.scroll_with_delta(egui::vec2(0.0, above - below));
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_near_the_bottom_scrolls_a_long_list() {
        let ctx = theme::tests::context();
        let projects: Vec<PathBuf> = (0..40_u8)
            .map(|name| return PathBuf::from(name.to_string()))
            .collect();
        let mut offset = 0.0;
        for time in 0..40_u8 {
            let input = egui::RawInput {
                events: vec![egui::Event::PointerMoved(egui::pos2(20.0, 290.0))],
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(200.0, 300.0),
                )),
                time: Some(f64::from(time) / 60.0_f64),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::DragAndDrop::set_payload(
                    ui.ctx(),
                    Dragged {
                        name: "0".to_owned(),
                        project: PathBuf::from("0"),
                    },
                );
                let side = ui.max_rect();
                let area = egui::ScrollArea::vertical().show(ui, |list| {
                    let rows: Vec<Rangef> = projects
                        .iter()
                        .map(|_| {
                            let title = egui::vec2(100.0, theme::TITLE_H);
                            return list.allocate_space(title).1.y_range();
                        })
                        .collect();
                    show(list, &projects, &rows, side);
                });
                offset = area.state.clamped_offset().y;
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
        }
        assert!(offset > 100.0, "{offset}");
    }

    #[test]
    fn move_to_puts_the_project_at_the_line() {
        let moved = |name: &str, place| {
            let mut projects = ["a", "b", "c"].map(PathBuf::from).to_vec();
            move_to(&mut projects, Path::new(name), place);
            return projects
                .iter()
                .map(|path| return path.display().to_string())
                .collect::<String>();
        };
        assert_eq!(moved("a", 3), "bca", "last");
        assert_eq!(moved("a", 2), "bac");
        assert_eq!(moved("c", 0), "cab", "first");
        assert_eq!(moved("b", 1), "abc", "before itself");
        assert_eq!(moved("b", 2), "abc", "after itself");
        assert_eq!(moved("x", 0), "abc", "not in the list");
    }

    #[test]
    fn place_changes_at_the_middle_of_a_project() {
        let rows = [Rangef::new(0.0, 32.0), Rangef::new(40.0, 240.0)];
        let places = [10.0, 20.0, 130.0, 150.0].map(|y| return place(&rows, y));
        assert_eq!(places, [0, 1, 1, 2]);
    }
}
