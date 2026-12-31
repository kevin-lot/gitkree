//! The marks of the changes in the scroll bar of a diff: they tell where to scroll. The deleted lines are on the left
//! side of the bar, and the added ones on the right side. The handle stays visible between them.

use std::ops::Range;

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::Rangef;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::scroll_area::ScrollAreaOutput;
use gitkree_core::file_diff::Line;
use gitkree_core::file_diff::LineKind;

use crate::diff_rows;
use crate::diff_rows::Rows;
use crate::diff_view::ADDED;
use crate::diff_view::DELETED;
use crate::theme;

/// The width of the scroll bar: a mark on each side, and the same space between them.
pub(crate) const BAR_W: f32 = 3.0 * MARK_W;

const MARK_W: f32 = theme::TINY;
/// A short change in a long file stays visible. Two marks with less space between them are one mark.
const MIN_H: f32 = 3.0;
/// The marks are quiet: the user must see the bar first.
const STRENGTH: f32 = 0.5;

/// Changed rows that follow each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChangeMark {
    is_moved: bool,
    rows: Range<usize>,
    side: Side,
}

impl ChangeMark {
    /// The first line on the screen of the mark, and the one after its last.
    fn lines(
        &self,
        rows: &Rows,
    ) -> [f32; 2] {
        let last = self.rows.end.saturating_sub(1);
        return [
            rows.lines(self.rows.start).start,
            rows.lines(last).end,
        ]
        .map(diff_rows::count_f32);
    }
}

/// The marks of a diff.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ChangeMarks {
    marks: Vec<ChangeMark>,
}

impl ChangeMarks {
    /// The marks of the rows, from the lines of each of their sides.
    pub(crate) fn new<'line>(
        old: impl Iterator<Item = Option<&'line Line>>,
        new: impl Iterator<Item = Option<&'line Line>>,
    ) -> Self {
        let mut marks = runs(old, Side::Deleted);
        marks.extend(runs(new, Side::Added));
        return Self { marks };
    }

    /// Draws the marks over the vertical bar of `area`, and goes to the change of a clicked mark. A diff that is not
    /// longer than the screen has no bar.
    pub(crate) fn show<R>(
        &self,
        ui: &egui::Ui,
        area: &ScrollAreaOutput<R>,
        rows: &Rows,
        dims_moved: bool,
    ) {
        let inside = area.inner_rect;
        if area.content_size.y <= inside.height() {
            return;
        }
        let left = inside.right() + ui.spacing().scroll.bar_inner_margin;
        let bar = Rect::from_x_y_ranges(left..=left + BAR_W, inside.y_range());
        for place in self.places(rows, bar.height(), dims_moved) {
            let sides = match place.side {
                Side::Added => bar.with_min_x(bar.right() - MARK_W),
                Side::Deleted => bar.with_max_x(bar.left() + MARK_W),
            };
            let shown = sides
                .with_min_y(bar.top() + place.y.min)
                .with_max_y(bar.top() + place.y.max);
            let color = mark_color(ui.visuals(), &place).gamma_multiply(STRENGTH);
            ui.painter().rect_filled(shown, 0, color);
        }
        // In a long diff, a pixel of the bar is a lot of rows: the bar alone misses the change
        let is_clicked = ui.rect_contains_pointer(bar) && ui.input(|input| return input.pointer.primary_clicked());
        let pointer = ui.input(|input| return input.pointer.interact_pos());
        let clicked = pointer.filter(|_| return is_clicked).and_then(|place| {
            return self.line_at(
                rows,
                place.y - bar.top(),
                bar.height(),
                dims_moved,
            );
        });
        match clicked {
            None => {}
            Some(line) => {
                let highest = area.content_size.y - inside.height();
                let offset = ((line + 0.5) * diff_rows::LINE_H - inside.height() / 2.0).clamp(0.0, highest);
                ui.data_mut(|data| return data.insert_temp(clicked_id(ui), offset));
                ui.ctx().request_repaint();
            }
        }
    }

    /// The line on the screen of the change that is the nearest to a place in the bar. A place without a mark gives
    /// none.
    fn line_at(
        &self,
        rows: &Rows,
        y: f32,
        height: f32,
        dims_moved: bool,
    ) -> Option<f32> {
        let is_mark = self
            .places(rows, height, dims_moved)
            .iter()
            .any(|place| return place.y.contains(y));
        let line = y / height * diff_rows::count_f32(rows.total());
        return self
            .marks
            .iter()
            .filter(|_| return is_mark)
            .map(|mark| {
                let [start, end] = mark.lines(rows);
                return line.clamp(start, end - 1.0);
            })
            .min_by(|one, other| return (one - line).abs().total_cmp(&(other - line).abs()));
    }

    /// The places of the marks in a bar. The marks that are very near are one mark: a diff can have thousands of them.
    fn places(
        &self,
        rows: &Rows,
        height: f32,
        dims_moved: bool,
    ) -> Vec<Place> {
        let line_h = height / diff_rows::count_f32(rows.total()).max(1.0);
        let mut places: Vec<Place> = Vec::new();
        for mark in &self.marks {
            let [start, end] = mark.lines(rows);
            // The last mark stays inside the bar
            let top = (start * line_h).min(height - MIN_H);
            let bottom = (end * line_h).max(top + MIN_H);
            let is_gray = dims_moved && mark.is_moved;
            let same = places.last_mut().filter(|last| {
                return last.side == mark.side && last.is_gray == is_gray && top <= last.y.max + MIN_H;
            });
            match same {
                None => places.push(Place {
                    is_gray,
                    side: mark.side,
                    y: Rangef::new(top, bottom),
                }),
                Some(last) => last.y.max = last.y.max.max(bottom),
            }
        }
        return places;
    }
}

/// The side of a mark in the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Added,
    Deleted,
}

/// A mark in the bar.
#[derive(Debug, PartialEq)]
struct Place {
    /// The lines only change their place.
    is_gray: bool,
    side: Side,
    /// From the top of the bar.
    y: Rangef,
}

/// The area of a diff, at the change of the mark that the user clicked in the frame before.
pub(crate) fn follow_click(
    ui: &egui::Ui,
    area: ScrollArea,
) -> ScrollArea {
    match ui.data_mut(|data| return data.remove_temp::<f32>(clicked_id(ui))) {
        None => return area,
        Some(offset) => return area.vertical_scroll_offset(offset),
    }
}

/// The offset that a click on a mark asks for the next frame.
fn clicked_id(ui: &egui::Ui) -> egui::Id {
    return ui.scope_id().with("clicked mark");
}

fn mark_color(
    visuals: &egui::Visuals,
    place: &Place,
) -> Color32 {
    if place.is_gray {
        return visuals.weak_text_color();
    }
    match place.side {
        Side::Added => return ADDED,
        Side::Deleted => return DELETED,
    }
}

/// The changed rows of a side, in groups.
fn runs<'line>(
    lines: impl Iterator<Item = Option<&'line Line>>,
    side: Side,
) -> Vec<ChangeMark> {
    let kind = match side {
        Side::Added => LineKind::Added,
        Side::Deleted => LineKind::Deleted,
    };
    let mut found: Vec<ChangeMark> = Vec::new();
    for (row, line) in lines.enumerate() {
        let is_moved = match line.filter(|shown| return shown.kind == kind) {
            None => continue,
            Some(changed) => changed.is_moved,
        };
        let end = row.saturating_add(1);
        let before = found
            .last_mut()
            .filter(|last| return last.rows.end == row && last.is_moved == is_moved);
        match before {
            None => found.push(ChangeMark {
                is_moved,
                rows: row..end,
                side,
            }),
            Some(last) => last.rows.end = end,
        }
    }
    return found;
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::*;

    #[test]
    fn a_moved_line_has_its_own_mark() {
        let lines = [
            line(LineKind::Added, false),
            line(LineKind::Added, true),
        ];
        let marks = unified(&lines);
        let grays = |dims_moved: bool| {
            return marks
                .places(&one_line(2), 100.0, dims_moved)
                .iter()
                .map(|place| return place.is_gray)
                .collect::<Vec<_>>();
        };
        assert_eq!(grays(true), [false, true]);
        assert_eq!(
            grays(false),
            [false],
            "one mark: the two lines are green"
        );
    }

    fn line(
        kind: LineKind,
        is_moved: bool,
    ) -> Line {
        return Line {
            changed: Vec::new(),
            has_crlf_mark: false,
            is_moved,
            kind,
            new_number: None,
            old_number: None,
            text: String::new(),
        };
    }

    #[test]
    fn line_at_gives_the_nearest_change_of_a_mark() {
        let mut lines = vec![line(LineKind::Context, false); 10_000];
        for row in [5_000, 5_020] {
            lines[row].kind = LineKind::Added;
        }
        let marks = unified(&lines);
        let rows = one_line(10_000);
        let found = [50.0, 50.2, 10.0].map(|y| return marks.line_at(&rows, y, 100.0, false));
        assert_eq!(
            found,
            [Some(5_000.0), Some(5_020.0), None]
        );
    }

    #[test]
    fn many_changes_at_the_end_are_one_mark_inside_the_bar() {
        let mut lines = vec![line(LineKind::Context, false); 10_000];
        for changed in lines[9_900..].iter_mut().step_by(2) {
            changed.kind = LineKind::Added;
        }
        let places = unified(&lines).places(&one_line(10_000), 200.0, false);
        assert_eq!(places.len(), 1, "{places:?}");
        assert!(places[0].y.min <= 198.0 && places[0].y.max <= 200.1);
    }

    #[test]
    fn marks_are_at_the_height_of_their_rows() {
        let mut lines = vec![line(LineKind::Context, false); 100];
        lines[20] = line(LineKind::Deleted, false);
        for changed in &mut lines[21..31] {
            changed.kind = LineKind::Added;
        }
        let place = |side, top, bottom| {
            return Place {
                is_gray: false,
                side,
                y: Rangef::new(top, bottom),
            };
        };
        assert_eq!(
            unified(&lines).places(&one_line(100), 100.0, false),
            [
                place(Side::Deleted, 20.0, 23.0),
                place(Side::Added, 21.0, 31.0),
            ],
            "a short mark has the lowest height"
        );
    }

    #[test]
    fn marks_follow_the_rows_with_more_than_one_line() {
        let mut lines = vec![line(LineKind::Context, false); 10];
        lines[5].kind = LineKind::Added;
        let marks = unified(&lines);
        // The first row has 11 lines on the screen
        let rows = Rows::new(iter::once(11).chain([1; 9]));
        let places = marks.places(&rows, 100.0, false);
        assert_eq!(places[0].y, Rangef::new(75.0, 80.0));
        assert_eq!(
            marks.line_at(&rows, 76.0, 100.0, false),
            Some(15.0)
        );
    }

    /// Rows with one line on the screen each.
    fn one_line(count: usize) -> Rows {
        return Rows::new(iter::repeat_n(1, count));
    }

    fn unified(lines: &[Line]) -> ChangeMarks {
        return ChangeMarks::new(
            lines.iter().map(Some),
            lines.iter().map(Some),
        );
    }
}
