//! The diff of a file: its lines with their numbers. Only the visible lines are drawn.

use std::ops::Range;

use eframe::egui::text::{
    LayoutJob,
    TextFormat,
};
use eframe::egui::{
    self,
    Align,
    Align2,
    Color32,
    FontId,
    Pos2,
    Rect,
    RichText,
    Sense,
    Vec2,
};
use gitkree_core::changes::ChangeKind;
use gitkree_core::file_diff::{
    FileDiff,
    Line,
    LineKind,
};
use serde::{
    Deserialize,
    Serialize,
};

use crate::theme;

const ADDED: Color32 = Color32::from_rgb(0x5c, 0xb8, 0x5c);
/// The mark of a line that ends with CRLF, as in git.
const CRLF_MARK: &str = "^M";
const DELETED: Color32 = Color32::from_rgb(0xe0, 0x5a, 0x5a);
/// The characters after the text, for the CRLF mark and a space.
const END_CHARS: f32 = 3.0;
const FONT: FontId = FontId::monospace(13.0);
const HUNK: Color32 = Color32::from_rgb(0x4e, 0x9a, 0xf1);
/// The characters of the two numbers, of the sign and of their spaces, before the text.
const MARGIN_CHARS: f32 = 17.0;
const ROW_H: f32 = 19.0;
/// The characters of the number, of the sign and of their spaces, before the text of a side.
const SIDE_MARGIN_CHARS: f32 = 10.0;
/// The characters that a tab takes in egui.
const TAB_CHARS: usize = 4;

/// How the center shows a diff.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) enum DiffMode {
    /// The old text on the left, and the new one on the right.
    Split,
    /// The deleted lines above the added ones.
    #[default]
    Unified,
}

/// A diff, ready to show.
pub(crate) struct DiffText {
    /// The characters of the longest line, without the titles of the hunks. It keeps the horizontal
    /// scroll when the rows change.
    columns: usize,
    diff: FileDiff,
    /// The rows of the split mode.
    split: Vec<SplitRow>,
    /// The characters of the longest title of a hunk.
    title_columns: usize,
}

impl DiffText {
    pub(crate) fn new(diff: FileDiff) -> Self {
        let lines = match &diff {
            FileDiff::Binary
            | FileDiff::NewType
            | FileDiff::Repository
            | FileDiff::SameText
            | FileDiff::TooLarge
            | FileDiff::Whitespace => &[],
            FileDiff::Text(text) => text.lines.as_slice(),
        };
        let (titles, texts) = lines
            .iter()
            .partition::<Vec<_>, _>(|line| return line.kind == LineKind::Hunk);
        let (columns, title_columns) = (longest(&texts), longest(&titles));
        let split = split_rows(lines);
        return Self {
            columns,
            diff,
            split,
            title_columns,
        };
    }

    /// Shows the diff, or why there is no text. `kind` is the change of the file. `dims_moved` shows the lines that
    /// only change their place in gray.
    pub(crate) fn show(
        &self,
        ui: &mut egui::Ui,
        kind: ChangeKind,
        mode: DiffMode,
        dims_moved: bool,
    ) {
        let text = match &self.diff {
            FileDiff::Binary => {
                ui.label(RichText::new("Binary file: there is no text to show.").weak());
                return;
            }
            FileDiff::NewType => {
                let reason = "The file has a new type: a link becomes a file, or a file a link.";
                ui.label(RichText::new(reason).weak());
                return;
            }
            FileDiff::Repository => {
                ui.label(RichText::new("This folder is a different git repository.").weak());
                return;
            }
            FileDiff::SameText => {
                ui.label(RichText::new(same_text_reason(kind)).weak());
                return;
            }
            FileDiff::Text(text) => text,
            FileDiff::TooLarge => {
                ui.label(RichText::new("The file is too large to show its diff.").weak());
                return;
            }
            FileDiff::Whitespace => {
                let reason = "Only the whitespace changes. Show the whitespace to see the diff.";
                ui.label(RichText::new(reason).weak());
                return;
            }
        };
        if text.is_cut {
            let count = text.lines.len();
            let warning = format!("The diff is too long: only its first {count} lines.");
            ui.label(RichText::new(warning).color(ui.visuals().warn_fg_color));
        }
        let char_width = ui
            .ctx()
            .fonts_mut(|fonts| return fonts.glyph_width(&FONT, '0'));
        let [text_width, title_width] = [self.columns, self.title_columns].map(|count| {
            let columns = f32::from(u16::try_from(count).unwrap_or(u16::MAX));
            return (columns + END_CHARS) * char_width;
        });
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let area = egui::ScrollArea::both().auto_shrink([false, false]);
        match mode {
            DiffMode::Split => {
                let left = ui.cursor().left();
                area.show_rows(ui, ROW_H, self.split.len(), |list, range| {
                    let rows = self.split.get(range).unwrap_or_default();
                    let view = SplitView {
                        char_width,
                        dims_moved,
                        left,
                        lines: &text.lines,
                        width: list.available_width(),
                    };
                    view.show(list, rows, view.row_width(text_width, title_width));
                });
            }
            DiffMode::Unified => {
                area.show_rows(ui, ROW_H, text.lines.len(), |list, range| {
                    let width = (MARGIN_CHARS * char_width + text_width.max(title_width))
                        .max(list.available_width());
                    for line in text.lines.get(range).unwrap_or_default() {
                        let look = LineLook::new(list.visuals(), line, dims_moved);
                        line_row(list, line, &look, width, char_width);
                    }
                });
            }
        }
    }
}

/// A side of the split mode.
#[derive(Clone, Copy)]
enum Side {
    New,
    Old,
}

/// The colors of a line, and its sign.
struct LineLook {
    /// The color behind the characters that change.
    changed_fill: Color32,
    fill: Color32,
    sign: &'static str,
    sign_color: Color32,
    text_color: Color32,
}

impl LineLook {
    fn new(visuals: &egui::Visuals, line: &Line, dims_moved: bool) -> Self {
        let weak = visuals.weak_text_color();
        let (sign, color) = match line.kind {
            LineKind::Added => ("+", ADDED),
            LineKind::Context | LineKind::Note => ("", Color32::TRANSPARENT),
            LineKind::Deleted => ("-", DELETED),
            LineKind::Hunk => ("", HUNK),
        };
        if dims_moved && line.is_moved {
            return Self {
                changed_fill: Color32::TRANSPARENT,
                fill: visuals.faint_bg_color,
                sign,
                sign_color: weak,
                text_color: weak,
            };
        }
        return Self {
            changed_fill: color.gamma_multiply(0.45),
            fill: color.gamma_multiply(0.15),
            sign,
            sign_color: theme::readable(visuals, color),
            text_color: match line.kind {
                LineKind::Added | LineKind::Context | LineKind::Deleted => visuals.text_color(),
                LineKind::Hunk | LineKind::Note => weak,
            },
        };
    }
}

/// A row of the split mode: the positions of its lines in the diff. The two sides of a context line
/// and of the title of a hunk have the same position.
#[derive(Debug, PartialEq, Eq)]
struct SplitRow {
    new: Option<usize>,
    old: Option<usize>,
}

/// The visible part of the split mode. Its two sides do not move with the horizontal scroll: only
/// their texts do.
struct SplitView<'view> {
    char_width: f32,
    dims_moved: bool,
    /// The left side of the view on the screen.
    left: f32,
    lines: &'view [Line],
    width: f32,
}

impl SplitView<'_> {
    /// Draws a side of a row. `scroll` is the horizontal scroll.
    fn draw_side(&self, ui: &mut egui::Ui, rect: Rect, row: &SplitRow, side: Side, scroll: f32) {
        let middle = self.left + self.width / 2.0;
        let (index, side_rect) = match side {
            Side::New => (row.new, rect.with_min_x(middle)),
            Side::Old => (row.old, rect.with_max_x(middle)),
        };
        let line = match index.and_then(|found| return self.lines.get(found)) {
            None => {
                let color = ui.visuals().faint_bg_color;
                ui.painter().rect_filled(side_rect, 0.0, color);
                return;
            }
            Some(line) => line,
        };
        let (number, shown_rect) = match (line.kind, side) {
            // The title takes the two sides
            (LineKind::Hunk, Side::New) => return,
            (LineKind::Hunk, Side::Old) => (None, rect),
            (_, Side::New) => (line.new_number, side_rect),
            (_, Side::Old) => (line.old_number, side_rect),
        };
        let look = LineLook::new(ui.visuals(), line, self.dims_moved);
        let weak = ui.visuals().weak_text_color();
        let painter = ui.painter();
        painter.rect_filled(shown_rect, 0.0, look.fill);
        // The right side of each column, in characters
        let columns = [
            (6.0, number_text(number), weak),
            (8.5, look.sign.to_owned(), look.sign_color),
        ];
        for (right, text, text_color) in columns {
            let x = shown_rect.left() + right * self.char_width;
            let position = Pos2::new(x, shown_rect.center().y);
            painter.text(position, Align2::RIGHT_CENTER, text, FONT, text_color);
        }
        let clip = shown_rect.with_min_x(shown_rect.left() + SIDE_MARGIN_CHARS * self.char_width);
        let text_rect = clip.translate(Vec2::new(-scroll, 0.0));
        line_label(ui, text_rect, clip, line, &look);
    }

    /// The width of a row, with the part that the horizontal scroll shows. A text has one side, and a
    /// title has the two.
    fn row_width(&self, text_width: f32, title_width: f32) -> f32 {
        let margin = SIDE_MARGIN_CHARS * self.char_width;
        let hidden_text = margin + text_width - self.width / 2.0;
        let hidden_title = margin + title_width - self.width;
        return self.width + hidden_text.max(hidden_title).max(0.0);
    }

    /// Draws the rows.
    fn show(&self, ui: &mut egui::Ui, rows: &[SplitRow], row_width: f32) {
        let size = Vec2::new(row_width, ROW_H);
        let rects: Vec<Rect> = rows
            .iter()
            .map(|_| return ui.allocate_exact_size(size, Sense::hover()).0)
            .collect();
        // A side after the other: a selection of the text stays in its side
        for side in [Side::Old, Side::New] {
            for (row, rect) in rows.iter().zip(&rects) {
                let scroll = self.left - rect.left();
                let shown = Rect::from_min_size(
                    Pos2::new(self.left, rect.top()),
                    Vec2::new(self.width, ROW_H),
                );
                self.draw_side(ui, shown, row, side, scroll);
            }
        }
    }
}

/// The width of a text, in characters. An emoji or an Asian character is wider than the others.
fn column_count(text: &str) -> usize {
    return text
        .chars()
        .map(|character| match character {
            '\t' => return TAB_CHARS,
            '\u{1100}'.. => return 2,
            _ => return 1,
        })
        .sum();
}

/// The text of a line, with a stronger color behind the characters that change.
fn line_job(line: &Line, look: &LineLook) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut add = |range: Range<usize>, background: Color32| {
        let format = TextFormat {
            background,
            ..TextFormat::simple(FONT, look.text_color)
        };
        job.append(line.text.get(range).unwrap_or_default(), 0.0, format);
    };
    let mut end = 0;
    for part in &line.changed {
        add(end..part.start, Color32::TRANSPARENT);
        add(part.clone(), look.changed_fill);
        end = part.end;
    }
    add(end..line.text.len(), Color32::TRANSPARENT);
    return job;
}

/// Writes the text of a line, and its CRLF mark. Only the part in `clip` is visible.
fn line_label(ui: &mut egui::Ui, rect: Rect, clip: Rect, line: &Line, look: &LineLook) {
    let weak = ui.visuals().weak_text_color();
    let builder = egui::UiBuilder::new()
        .max_rect(rect)
        .layout(egui::Layout::left_to_right(Align::Center));
    // A child: it does not change the place of the next row
    let mut child = ui.new_child(builder);
    child.shrink_clip_rect(clip);
    let label = egui::Label::new(line_job(line, look)).extend();
    let right = child.add(label).rect.right();
    // Out of the label: a copy does not take it
    if line.has_crlf_mark {
        let position = Pos2::new(right, rect.center().y);
        child
            .painter()
            .text(position, Align2::LEFT_CENTER, CRLF_MARK, FONT, weak);
    }
}

/// Draws a line. Only its text can be selected: a copy does not take the numbers and the sign.
fn line_row(ui: &mut egui::Ui, line: &Line, look: &LineLook, width: f32, char_width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
    let weak = ui.visuals().weak_text_color();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, look.fill);
    // The right side of each column, in characters
    let columns = [
        (6.0, number_text(line.old_number), weak),
        (13.0, number_text(line.new_number), weak),
        (15.5, look.sign.to_owned(), look.sign_color),
    ];
    for (right, text, text_color) in columns {
        let position = Pos2::new(rect.left() + right * char_width, rect.center().y);
        painter.text(position, Align2::RIGHT_CENTER, text, FONT, text_color);
    }
    let text_rect = rect.with_min_x(rect.left() + MARGIN_CHARS * char_width);
    line_label(ui, text_rect, text_rect, line, look);
}

/// The characters of the longest line.
fn longest(lines: &[&Line]) -> usize {
    return lines
        .iter()
        .map(|line| return column_count(&line.text))
        .max()
        .unwrap_or(0);
}

fn number_text(number: Option<u32>) -> String {
    return number.map_or_default(|value| return value.to_string());
}

/// Why a changed file has the same text as before.
const fn same_text_reason(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added | ChangeKind::Deleted => return "The file is empty.",
        ChangeKind::Conflicted { .. } | ChangeKind::Modified => {
            return "The file has the same text. Its mode or its staged version is different.";
        }
        ChangeKind::Renamed => return "The file has a new name, and the same text.",
    }
}

/// Puts the deleted lines on the left of the added lines that replace them.
fn split_rows(lines: &[Line]) -> Vec<SplitRow> {
    let (mut old, mut new) = (Vec::new(), Vec::new());
    let mut last = LineKind::Context;
    for (position, line) in lines.iter().enumerate() {
        // A note is about the line above it
        if line.kind != LineKind::Note {
            last = line.kind;
        }
        match last {
            LineKind::Added => new.push(Some(position)),
            LineKind::Context | LineKind::Hunk | LineKind::Note => {
                let row = old.len().max(new.len());
                for side in [&mut old, &mut new] {
                    side.resize(row, None);
                    side.push(Some(position));
                }
            }
            LineKind::Deleted => old.push(Some(position)),
        }
    }
    let count = old.len().max(new.len());
    old.resize(count, None);
    new.resize(count, None);
    return old
        .into_iter()
        .zip(new)
        .map(|(old_line, new_line)| {
            return SplitRow {
                new: new_line,
                old: old_line,
            };
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{
        WINDOW,
        paint,
    };

    #[test]
    fn column_count_gives_the_width_of_a_tab_and_of_an_emoji() {
        assert_eq!(column_count("\tété🦀"), 9);
    }

    #[test]
    fn line_job_marks_only_the_characters_that_change() {
        let line = Line {
            changed: vec![2..3, 6..7],
            has_crlf_mark: false,
            is_moved: false,
            kind: LineKind::Added,
            new_number: Some(1),
            old_number: None,
            text: "0.3 + 4".to_owned(),
        };
        let look = LineLook::new(&egui::Visuals::dark(), &line, false);
        let job = line_job(&line, &look);
        assert_eq!(job.text, line.text, "a copy has all the text");
        let marked: Vec<&str> = job
            .sections
            .iter()
            .filter(|section| return section.format.background == look.changed_fill)
            .filter_map(|section| {
                let range = &section.byte_range;
                return job.text.get(range.start.0..range.end.0);
            })
            .collect();
        assert_eq!(marked, ["3", "4"]);
    }

    #[test]
    fn line_look_is_gray_only_for_a_moved_line_when_the_user_asks_for_it() {
        let visuals = egui::Visuals::dark();
        let fill = |is_moved: bool, dims_moved: bool| {
            let line = Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved,
                kind: LineKind::Added,
                new_number: Some(1),
                old_number: None,
                text: "text".to_owned(),
            };
            let look = LineLook::new(&visuals, &line, dims_moved);
            assert_eq!(look.sign, "+", "the sign stays");
            return look.fill;
        };
        let green = ADDED.gamma_multiply(0.15);
        assert_eq!(fill(true, true), visuals.faint_bg_color);
        assert_eq!(fill(true, false), green);
        assert_eq!(fill(false, true), green);
    }

    #[test]
    fn line_row_has_the_height_that_the_list_expects() {
        let line = Line {
            changed: Vec::new(),
            has_crlf_mark: true,
            is_moved: false,
            kind: LineKind::Added,
            new_number: Some(1),
            old_number: None,
            text: "text".to_owned(),
        };
        let window = paint(WINDOW, 0.0, |ui, height| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let top = ui.cursor().top();
            let look = LineLook::new(ui.visuals(), &line, false);
            line_row(ui, &line, &look, 200.0, 8.0);
            *height = ui.cursor().top() - top;
        });
        let height = window.state().data;
        assert!((height - ROW_H).abs() < 0.1, "{height}");
    }

    #[test]
    fn row_width_compares_a_title_with_the_two_sides() {
        let view = SplitView {
            char_width: 1.0,
            dims_moved: false,
            left: 0.0,
            lines: &[],
            width: 100.0,
        };
        // A side has 50 characters, with its margin of 10
        let widths = [(40.0, 90.0), (45.0, 0.0), (0.0, 97.0)]
            .map(|(text, title)| return view.row_width(text, title));
        for (width, expected) in widths.into_iter().zip([100.0, 105.0, 107.0]) {
            assert!((width - expected).abs() < 0.1, "{width}");
        }
    }

    /// The rows of lines of these kinds.
    fn rows(kinds: &[LineKind]) -> Vec<SplitRow> {
        let lines: Vec<Line> = kinds
            .iter()
            .map(|kind| {
                return Line {
                    changed: Vec::new(),
                    has_crlf_mark: false,
                    is_moved: false,
                    kind: *kind,
                    new_number: None,
                    old_number: None,
                    text: String::new(),
                };
            })
            .collect();
        return split_rows(&lines);
    }

    #[test]
    fn split_rows_puts_a_note_on_the_side_of_its_line() {
        let kinds = [
            LineKind::Deleted,
            LineKind::Note,
            LineKind::Added,
            LineKind::Added,
            LineKind::Context,
            LineKind::Note,
        ];
        assert_eq!(
            rows(&kinds),
            [
                SplitRow {
                    new: Some(2),
                    old: Some(0)
                },
                SplitRow {
                    new: Some(3),
                    old: Some(1)
                },
                SplitRow {
                    new: Some(4),
                    old: Some(4)
                },
                SplitRow {
                    new: Some(5),
                    old: Some(5)
                },
            ]
        );
    }

    #[test]
    fn split_rows_puts_the_new_lines_on_the_right_of_the_old_ones() {
        let kinds = [
            LineKind::Hunk,
            LineKind::Added,
            LineKind::Context,
            LineKind::Deleted,
            LineKind::Deleted,
            LineKind::Added,
        ];
        assert_eq!(
            rows(&kinds),
            [
                SplitRow {
                    new: Some(0),
                    old: Some(0)
                },
                SplitRow {
                    new: Some(1),
                    old: None
                },
                SplitRow {
                    new: Some(2),
                    old: Some(2)
                },
                SplitRow {
                    new: Some(5),
                    old: Some(3)
                },
                SplitRow {
                    new: None,
                    old: Some(4)
                },
            ]
        );
    }
}
