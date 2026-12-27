//! The diff of a file: its lines with their numbers. Only the visible lines are drawn.

use std::ops::Range;

use eframe::egui::scroll_area::ScrollAreaOutput;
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
use gitkree_core::file_history::Version;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::syntax::{
    Syntax,
    Word,
};
use gitkree_exit::OrNone as _;
use serde::{
    Deserialize,
    Serialize,
};

use crate::blame_column::{
    self,
    Column,
    FileBlame,
};
use crate::change_marks::{
    self,
    ChangeMarks,
};
use crate::ide::LineNumber;
use crate::{
    code_colors,
    theme,
};

pub(crate) const ADDED: Color32 = Color32::from_rgb(0x5c, 0xb8, 0x5c);
pub(crate) const DELETED: Color32 = Color32::from_rgb(0xe0, 0x5a, 0x5a);

/// The mark of a line that ends with CRLF, as in git.
const CRLF_MARK: &str = "^M";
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

/// How to show a diff.
pub(crate) struct DiffLook<'view> {
    /// The column of the authors, when the user wants it.
    pub blame: Option<&'view FileBlame>,
    /// Shows the lines that only change their place in gray.
    pub dims_moved: bool,
    /// The change of the file.
    pub kind: ChangeKind,
    pub mode: DiffMode,
    pub snap: &'view RepoSnapshot,
    /// The words that have a color, when the worker found them.
    pub syntax: Option<&'view Syntax>,
}

/// A diff, ready to show.
#[derive(PartialEq)]
pub(crate) struct DiffText {
    /// The characters of the longest line, without the titles of the hunks. It keeps the horizontal
    /// scroll when the rows change.
    columns: usize,
    diff: FileDiff,
    /// The rows of the split mode.
    split: Vec<SplitRow>,
    /// The marks of the scroll bar in the split mode.
    split_marks: ChangeMarks,
    /// The characters of the longest title of a hunk.
    title_columns: usize,
    /// The marks of the scroll bar in the unified mode.
    unified_marks: ChangeMarks,
}

impl DiffText {
    /// The diff has lines to show, not a reason.
    pub(crate) const fn has_lines(&self) -> bool {
        return matches!(self.diff, FileDiff::Text(_));
    }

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
        let at = |index: Option<usize>| return lines.get(index.or_none()?);
        let split_marks = ChangeMarks::new(
            split.iter().map(|row| return at(row.old)),
            split.iter().map(|row| return at(row.new)),
        );
        let unified_marks = ChangeMarks::new(lines.iter().map(Some), lines.iter().map(Some));
        return Self {
            columns,
            diff,
            split,
            split_marks,
            title_columns,
            unified_marks,
        };
    }

    /// Shows the diff, or why there is no text. Gives what the user sees and clicks.
    pub(crate) fn show(&self, ui: &mut egui::Ui, look: &DiffLook<'_>) -> Seen {
        let text = match &self.diff {
            FileDiff::Binary => {
                ui.label(RichText::new("Binary file: there is no text to show.").weak());
                return Seen::default();
            }
            FileDiff::NewType => {
                let reason = "The file has a new type: a link becomes a file, or a file a link.";
                ui.label(RichText::new(reason).weak());
                return Seen::default();
            }
            FileDiff::Repository => {
                ui.label(RichText::new("This folder is a different git repository.").weak());
                return Seen::default();
            }
            FileDiff::SameText => {
                ui.label(RichText::new(same_text_reason(look.kind)).weak());
                return Seen::default();
            }
            FileDiff::Text(text) => text,
            FileDiff::TooLarge => {
                ui.label(RichText::new("The file is too large to show its diff.").weak());
                return Seen::default();
            }
            FileDiff::Whitespace => {
                let reason = "Only the whitespace changes. Show the whitespace to see the diff.";
                ui.label(RichText::new(reason).weak());
                return Seen::default();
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
        let column = look.blame.map(|blame| {
            return Column::new(look.snap, blame.state.ready(), &text.lines);
        });
        let column_w = column.as_ref().map_or(0.0, |_| return blame_column::WIDTH);
        let mut clicked = None;
        let mut visible = 0..0;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.spacing_mut().scroll.bar_width = change_marks::BAR_W;
        let area =
            change_marks::follow_click(ui, egui::ScrollArea::both().auto_shrink([false, false]));
        let shown = match look.mode {
            DiffMode::Split => {
                let left = ui.cursor().left() + column_w;
                area.show_rows(ui, ROW_H, self.split.len(), |list, range| {
                    visible = range.clone();
                    let view = SplitView {
                        char_width,
                        column: column.as_ref(),
                        dims_moved: look.dims_moved,
                        left,
                        lines: &text.lines,
                        syntax: look.syntax,
                        width: list.available_width() - column_w,
                    };
                    let width = column_w + view.row_width(text_width, title_width);
                    clicked = view.show(list, &self.split, range, width);
                })
            }
            DiffMode::Unified => area.show_rows(ui, ROW_H, text.lines.len(), |list, range| {
                visible = range.clone();
                let texts_w = MARGIN_CHARS * char_width + text_width.max(title_width);
                let width = (column_w + texts_w).max(list.available_width());
                for (at, line) in text
                    .lines
                    .iter()
                    .enumerate()
                    .take(range.end)
                    .skip(range.start)
                {
                    let size = Vec2::new(width, ROW_H);
                    let (rect, _) = list.allocate_exact_size(size, Sense::hover());
                    let middle = rect.left() + column_w;
                    let author = rect.with_max_x(middle);
                    let chosen = column
                        .as_ref()
                        .and_then(|shown| return shown.show(list, author, at, range.start));
                    clicked = clicked.take().or(chosen);
                    let colors = LineLook::new(list.visuals(), line, look.dims_moved, look.syntax);
                    line_row(list, rect.with_min_x(middle), line, &colors, char_width);
                }
            }),
        };
        self.show_marks(ui, look, &shown);
        return Seen {
            line: self.first_change(&text.lines, visible, look.mode),
            version: clicked,
        };
    }

    /// The line of the file for the first change in the `visible` rows, or for their first line.
    fn first_change(
        &self,
        lines: &[Line],
        visible: Range<usize>,
        mode: DiffMode,
    ) -> Option<LineNumber> {
        let positions: Vec<usize> = match mode {
            DiffMode::Split => self
                .split
                .get(visible)
                .unwrap_or_default()
                .iter()
                .filter_map(|row| return row.new.or(row.old))
                .collect(),
            DiffMode::Unified => visible.collect(),
        };
        let is_change = |at: &&usize| {
            return lines.get(**at).is_some_and(|line| {
                return matches!(line.kind, LineKind::Added | LineKind::Deleted);
            });
        };
        let start = positions
            .iter()
            .find(is_change)
            .or_else(|| return positions.first())
            .or_none()?;
        let (before, after) = lines.split_at_checked(*start).or_none()?;
        // A deleted line is not in the file: the line after it has its place
        return after
            .iter()
            .chain(before.iter().rev())
            .find_map(|line| return line.new_number)
            .and_then(LineNumber::parse);
    }

    /// Marks the changes in the scroll bar. A new or a deleted file has no mark: all its lines change.
    fn show_marks(&self, ui: &egui::Ui, look: &DiffLook<'_>, area: &ScrollAreaOutput<()>) {
        if matches!(look.kind, ChangeKind::Added | ChangeKind::Deleted) {
            return;
        }
        let marks = match look.mode {
            DiffMode::Split => &self.split_marks,
            DiffMode::Unified => &self.unified_marks,
        };
        marks.show(ui, area, look.dims_moved);
    }
}

/// What the user sees and clicks in a diff.
#[derive(Default)]
pub(crate) struct Seen {
    /// The line of the first change on the screen. None when the diff has no text.
    pub line: Option<LineNumber>,
    /// The commit of the click in the column of the authors.
    pub version: Option<Version>,
}

/// A side of the split mode.
#[derive(Clone, Copy)]
enum Side {
    New,
    Old,
}

/// The colors of a line, and its sign.
struct LineLook<'view> {
    /// The color behind the characters that change.
    changed_fill: Color32,
    fill: Color32,
    sign: &'static str,
    sign_color: Color32,
    text_color: Color32,
    /// The words with a color of their own.
    words: &'view [Word],
}

impl<'view> LineLook<'view> {
    fn new(
        visuals: &egui::Visuals,
        line: &Line,
        dims_moved: bool,
        syntax: Option<&'view Syntax>,
    ) -> Self {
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
                words: &[],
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
            words: syntax.map_or(&[], |found| return found.words(line)),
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
    /// The authors of the lines, on the left of the two sides.
    column: Option<&'view Column<'view>>,
    dims_moved: bool,
    /// The left side of the texts on the screen.
    left: f32,
    lines: &'view [Line],
    syntax: Option<&'view Syntax>,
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
        let look = LineLook::new(ui.visuals(), line, self.dims_moved, self.syntax);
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

    /// Draws the `visible` rows, and gives the commit that the user clicks.
    fn show(
        &self,
        ui: &mut egui::Ui,
        all: &[SplitRow],
        visible: Range<usize>,
        row_width: f32,
    ) -> Option<Version> {
        let size = Vec2::new(row_width, ROW_H);
        let rows = all.get(visible).unwrap_or_default();
        let rects: Vec<Rect> = rows
            .iter()
            .map(|_| return ui.allocate_exact_size(size, Sense::hover()).0)
            .collect();
        let column_w = self.column.map_or(0.0, |_| return blame_column::WIDTH);
        // A side after the other: a selection of the text stays in its side
        for side in [Side::Old, Side::New] {
            for (row, rect) in rows.iter().zip(&rects) {
                let scroll = self.left - column_w - rect.left();
                let shown = Rect::from_min_size(
                    Pos2::new(self.left, rect.top()),
                    Vec2::new(self.width, ROW_H),
                );
                self.draw_side(ui, shown, row, side, scroll);
            }
        }
        let column = self.column.or_none()?;
        let mut clicked = None;
        let first = rows.iter().find_map(|row| return row.new).unwrap_or(0);
        for (row, rect) in rows.iter().zip(&rects) {
            let at = match row.new {
                None => continue,
                Some(at) => at,
            };
            let place = Rect::from_min_size(
                Pos2::new(self.left - column_w, rect.top()),
                Vec2::new(column_w, ROW_H),
            );
            let chosen = column.show(ui, place, at, first);
            clicked = clicked.take().or(chosen);
        }
        return clicked;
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

/// The text of a line: its words with their colors, and a stronger color behind the characters that change.
fn line_job(visuals: &egui::Visuals, line: &Line, look: &LineLook<'_>) -> LayoutJob {
    // The words can be the ones of the text before, until the worker finds the new ones
    let mut ends: Vec<usize> = line
        .changed
        .iter()
        .chain(look.words.iter().map(|word| return &word.range))
        .flat_map(|range| return [range.start, range.end])
        .filter(|end| return line.text.is_char_boundary(*end))
        .chain([line.text.len()])
        .collect();
    ends.sort_unstable();
    ends.dedup();
    let mut job = LayoutJob::default();
    let mut start = 0;
    for end in ends {
        let next_part = line
            .changed
            .partition_point(|part| return part.end <= start);
        let is_changed = line
            .changed
            .get(next_part)
            .is_some_and(|part| return part.contains(&start));
        let background = look
            .changed_fill
            .gamma_multiply(f32::from(u8::from(is_changed)));
        let next_word = look
            .words
            .partition_point(|word| return word.range.end <= start);
        let color = look
            .words
            .get(next_word)
            .filter(|word| return word.range.contains(&start))
            .map_or(look.text_color, |word| {
                return code_colors::color(visuals, word.kind);
            });
        let format = TextFormat {
            background,
            ..TextFormat::simple(FONT, color)
        };
        job.append(line.text.get(start..end).unwrap_or_default(), 0.0, format);
        start = end;
    }
    return job;
}

/// Writes the text of a line, and its CRLF mark. Only the part in `clip` is visible.
fn line_label(ui: &mut egui::Ui, rect: Rect, clip: Rect, line: &Line, look: &LineLook<'_>) {
    let weak = ui.visuals().weak_text_color();
    let builder = egui::UiBuilder::new()
        .max_rect(rect)
        .layout(egui::Layout::left_to_right(Align::Center));
    // A child: it does not change the place of the next row
    let mut child = ui.new_child(builder);
    child.shrink_clip_rect(clip);
    let label = egui::Label::new(line_job(ui.visuals(), line, look)).extend();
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
fn line_row(ui: &mut egui::Ui, rect: Rect, line: &Line, look: &LineLook<'_>, char_width: f32) {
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
    use gitkree_core::file_diff::TextDiff;
    use gitkree_core::syntax::WordKind;

    use super::*;
    use crate::commit_menu;
    use crate::screen::{
        Screen as _,
        WINDOW,
        paint,
    };

    #[test]
    fn a_click_on_a_mark_shows_its_change_and_a_new_file_has_no_mark() {
        let line = |text: String, kind: LineKind| {
            return Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved: false,
                kind,
                new_number: None,
                old_number: None,
                text,
            };
        };
        let long = |count: u16, changed: usize| {
            let mut lines: Vec<Line> = (0..count)
                .map(|at| return line(format!("line {at}"), LineKind::Context))
                .collect();
            lines[changed] = line("changed".to_owned(), LineKind::Added);
            let is_cut = false;
            return DiffText::new(FileDiff::Text(TextDiff { is_cut, lines }));
        };
        let snap = commit_menu::tests::snapshot();
        for diff in [long(400, 300), long(20_000, 17_000), long(20_000, 19_999)] {
            for mode in [DiffMode::Split, DiffMode::Unified] {
                for kind in [ChangeKind::Modified, ChangeKind::Added] {
                    let mut window = paint(WINDOW, (), |ui, ()| {
                        let look = DiffLook {
                            blame: None,
                            dims_moved: false,
                            kind,
                            mode,
                            snap: &snap,
                            syntax: None,
                        };
                        diff.show(ui, &look);
                    });
                    let bar_left = WINDOW.x - change_marks::BAR_W;
                    let mark = window.output().shapes.iter().find_map(|clipped| {
                        #[expect(clippy::wildcard_enum_match_arm, reason = "only a mark is a rect")]
                        match &clipped.shape {
                            egui::Shape::Rect(back)
                                if back.rect.left() >= bar_left && back.rect.height() < 10.0 =>
                            {
                                return Some(back.rect.center());
                            }
                            _ => return None,
                        }
                    });
                    assert_eq!(mark.is_some(), kind == ChangeKind::Modified, "{mode:?}");
                    assert!(!window.has_text("changed"));
                    match mark {
                        None => {}
                        Some(place) => {
                            window.click_at(place);
                            assert!(window.has_text("changed"), "{mode:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn column_count_gives_the_width_of_a_tab_and_of_an_emoji() {
        assert_eq!(column_count("\tété🦀"), 9);
    }

    #[test]
    fn first_change_gives_the_line_of_the_file_for_the_visible_rows() {
        let line = |kind: LineKind, new_number: Option<u32>| {
            return Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved: false,
                kind,
                new_number,
                old_number: None,
                text: String::new(),
            };
        };
        let lines = vec![
            line(LineKind::Hunk, None),
            line(LineKind::Context, Some(10)),
            line(LineKind::Deleted, None),
            line(LineKind::Deleted, None),
            line(LineKind::Added, Some(11)),
            line(LineKind::Context, Some(12)),
            line(LineKind::Deleted, None),
        ];
        let diff = DiffText::new(FileDiff::Text(TextDiff {
            is_cut: false,
            lines: lines.clone(),
        }));
        for (visible, mode, expected) in [
            (0..7, DiffMode::Unified, Some(11)),
            (0..2, DiffMode::Unified, Some(10)),
            (5..6, DiffMode::Unified, Some(12)),
            (6..7, DiffMode::Unified, Some(12)),
            (0..0, DiffMode::Unified, None),
            (0..6, DiffMode::Split, Some(11)),
            (4..5, DiffMode::Split, Some(12)),
        ] {
            let found = diff.first_change(&lines, visible.clone(), mode);
            let number = expected.and_then(LineNumber::parse);
            assert_eq!(found, number, "{visible:?} {mode:?}");
        }
    }

    #[test]
    fn line_job_gives_the_color_of_each_word_and_keeps_all_the_text() {
        let visuals = egui::Visuals::dark();
        let line = Line {
            changed: vec![4..6, 8..9],
            has_crlf_mark: false,
            is_moved: false,
            kind: LineKind::Added,
            new_number: Some(1),
            old_number: None,
            text: "let é = 1;".to_owned(),
        };
        let word = |kind: WordKind, range: Range<usize>| return Word { kind, range };
        let keyword = code_colors::color(&visuals, WordKind::Keyword);
        // The last words are the ones of an old text: one cuts a character, and one is after the end
        for (words, colored) in [
            (
                vec![word(WordKind::Keyword, 0..3), word(WordKind::Keyword, 7..8)],
                "let=",
            ),
            (
                vec![
                    word(WordKind::Keyword, 2..5),
                    word(WordKind::Keyword, 9..99),
                ],
                "t é1;",
            ),
        ] {
            let look = LineLook {
                words: &words,
                ..LineLook::new(&visuals, &line, false, None)
            };
            let job = line_job(&visuals, &line, &look);
            let shown: String = job
                .sections
                .iter()
                .filter(|section| return section.format.color == keyword)
                .filter_map(|section| {
                    let range = &section.byte_range;
                    return job.text.get(range.start.0..range.end.0);
                })
                .collect();
            assert_eq!((job.text.as_str(), shown.as_str()), ("let é = 1;", colored));
        }
    }

    #[test]
    fn line_job_marks_only_the_characters_that_change() {
        let visuals = egui::Visuals::dark();
        let line = Line {
            changed: vec![2..3, 6..7],
            has_crlf_mark: false,
            is_moved: false,
            kind: LineKind::Added,
            new_number: Some(1),
            old_number: None,
            text: "0.3 + 4".to_owned(),
        };
        let look = LineLook::new(&visuals, &line, false, None);
        let job = line_job(&visuals, &line, &look);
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
            let look = LineLook::new(&visuals, &line, dims_moved, None);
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
            let look = LineLook::new(ui.visuals(), &line, false, None);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, ROW_H), Sense::hover());
            line_row(ui, rect, &line, &look, 8.0);
            *height = ui.cursor().top() - top;
        });
        let height = window.state().data;
        assert!((height - ROW_H).abs() < 0.1, "{height}");
    }

    #[test]
    fn row_width_compares_a_title_with_the_two_sides() {
        let view = SplitView {
            column: None,
            char_width: 1.0,
            dims_moved: false,
            left: 0.0,
            lines: &[],
            syntax: None,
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
