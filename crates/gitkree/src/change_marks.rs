//! The marks of the changes in the scroll bar of a diff: they tell where to scroll. The deleted lines are on the left
//! side of the bar, and the added ones on the right side. The handle stays visible between them.

use std::ops::Range;

use eframe::egui::scroll_area::ScrollAreaOutput;
use eframe::egui::{
    self,
    Color32,
    Rangef,
    Rect,
};
use gitkree_core::file_diff::{
    Line,
    LineKind,
};

use crate::diff_view::{
    ADDED,
    DELETED,
};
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

/// The marks of a diff.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ChangeMarks {
    /// The rows of the diff.
    count: usize,
    marks: Vec<ChangeMark>,
}

impl ChangeMarks {
    /// The marks of the rows, from the lines of each of their sides.
    pub(crate) fn new<'line>(
        old: impl ExactSizeIterator<Item = Option<&'line Line>>,
        new: impl Iterator<Item = Option<&'line Line>>,
    ) -> Self {
        let count = old.len();
        let mut marks = runs(old, Side::Deleted);
        marks.extend(runs(new, Side::Added));
        return Self { count, marks };
    }

    /// Draws the marks over the vertical bar of `area`. A diff that is not longer than the screen has no bar.
    pub(crate) fn show<R>(&self, ui: &egui::Ui, area: &ScrollAreaOutput<R>, dims_moved: bool) {
        let inside = area.inner_rect;
        if area.content_size.y <= inside.height() {
            return;
        }
        let left = inside.right() + ui.spacing().scroll.bar_inner_margin;
        let bar = Rect::from_x_y_ranges(left..=left + BAR_W, inside.y_range());
        for place in self.places(bar.height(), dims_moved) {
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
    }

    /// The places of the marks in a bar. The marks that are very near are one mark: a diff can have thousands of them.
    fn places(&self, height: f32, dims_moved: bool) -> Vec<Place> {
        let row_h = height / rows_f32(self.count).max(1.0);
        let mut places: Vec<Place> = Vec::new();
        for mark in &self.marks {
            // The last mark stays inside the bar
            let top = (rows_f32(mark.rows.start) * row_h).min(height - MIN_H);
            let bottom = (rows_f32(mark.rows.end) * row_h).max(top + MIN_H);
            let is_gray = dims_moved && mark.is_moved;
            let same = places.last_mut().filter(|last| {
                return last.side == mark.side
                    && last.is_gray == is_gray
                    && top <= last.y.max + MIN_H;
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

fn mark_color(visuals: &egui::Visuals, place: &Place) -> Color32 {
    if place.is_gray {
        return visuals.weak_text_color();
    }
    match place.side {
        Side::Added => return ADDED,
        Side::Deleted => return DELETED,
    }
}

/// A diff has less rows than the largest `u16`.
fn rows_f32(rows: usize) -> f32 {
    return f32::from(u16::try_from(rows).unwrap_or(u16::MAX));
}

/// The changed rows of a side, in groups.
fn runs<'line>(lines: impl Iterator<Item = Option<&'line Line>>, side: Side) -> Vec<ChangeMark> {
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
    use super::*;

    #[test]
    fn a_moved_line_has_its_own_mark() {
        let lines = [line(LineKind::Added, false), line(LineKind::Added, true)];
        let marks = unified(&lines);
        let grays = |dims_moved: bool| {
            return marks
                .places(100.0, dims_moved)
                .iter()
                .map(|place| return place.is_gray)
                .collect::<Vec<_>>();
        };
        assert_eq!(grays(true), [false, true]);
        assert_eq!(grays(false), [false], "one mark: the two lines are green");
    }

    fn line(kind: LineKind, is_moved: bool) -> Line {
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
    fn many_changes_at_the_end_are_one_mark_inside_the_bar() {
        let mut lines = vec![line(LineKind::Context, false); 10_000];
        for changed in lines[9_900..].iter_mut().step_by(2) {
            changed.kind = LineKind::Added;
        }
        let places = unified(&lines).places(200.0, false);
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
            unified(&lines).places(100.0, false),
            [
                place(Side::Deleted, 20.0, 23.0),
                place(Side::Added, 21.0, 31.0),
            ],
            "a short mark has the lowest height"
        );
    }

    fn unified(lines: &[Line]) -> ChangeMarks {
        return ChangeMarks::new(lines.iter().map(Some), lines.iter().map(Some));
    }
}
