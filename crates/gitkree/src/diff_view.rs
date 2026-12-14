//! The diff of a file: its lines with their numbers. Only the visible lines are drawn.

use eframe::egui::{self, Align, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Vec2};
use gitkree_core::changes::ChangeKind;
use gitkree_core::file_diff::{FileDiff, Line, LineKind};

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
/// The characters that a tab takes in egui.
const TAB_CHARS: usize = 4;

/// A diff, ready to show.
pub(crate) struct DiffText {
    /// The characters of the longest line. It keeps the horizontal scroll when the rows change.
    columns: usize,
    diff: FileDiff,
}

impl DiffText {
    pub(crate) fn new(diff: FileDiff) -> Self {
        let columns = match &diff {
            FileDiff::Binary
            | FileDiff::NewType
            | FileDiff::Repository
            | FileDiff::SameText
            | FileDiff::TooLarge => 0,
            FileDiff::Text(text) => text
                .lines
                .iter()
                .map(|line| return column_count(&line.text))
                .max()
                .unwrap_or(0),
        };
        return Self { columns, diff };
    }

    /// Shows the diff, or why there is no text. `kind` is the change of the file.
    pub(crate) fn show(&self, ui: &mut egui::Ui, kind: ChangeKind) {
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
        };
        if text.is_cut {
            let count = text.lines.len();
            let warning = format!("The diff is too long: only its first {count} lines.");
            ui.label(RichText::new(warning).color(ui.visuals().warn_fg_color));
        }
        let char_width = ui
            .ctx()
            .fonts_mut(|fonts| return fonts.glyph_width(&FONT, '0'));
        let columns = f32::from(u16::try_from(self.columns).unwrap_or(u16::MAX));
        let text_width = (MARGIN_CHARS + columns + END_CHARS) * char_width;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show_rows(ui, ROW_H, text.lines.len(), |list, range| {
                let width = text_width.max(list.available_width());
                for line in text.lines.get(range).unwrap_or_default() {
                    line_row(list, line, width, char_width);
                }
            });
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

/// Draws a line. Only its text can be selected: a copy does not take the numbers and the sign.
fn line_row(ui: &mut egui::Ui, line: &Line, width: f32, char_width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
    let (sign, color) = match line.kind {
        LineKind::Added => ("+", ADDED),
        LineKind::Context | LineKind::Note => ("", Color32::TRANSPARENT),
        LineKind::Deleted => ("-", DELETED),
        LineKind::Hunk => ("", HUNK),
    };
    let weak = ui.visuals().weak_text_color();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color.gamma_multiply(0.15));
    // The right side of each column, in characters
    let columns = [
        (6.0, number_text(line.old_number), weak),
        (13.0, number_text(line.new_number), weak),
        (15.5, sign.to_owned(), color),
    ];
    for (right, text, text_color) in columns {
        let position = Pos2::new(rect.left() + right * char_width, rect.center().y);
        painter.text(position, Align2::RIGHT_CENTER, text, FONT, text_color);
    }
    let text_rect = rect.with_min_x(rect.left() + MARGIN_CHARS * char_width);
    let text_color = match line.kind {
        LineKind::Added | LineKind::Context | LineKind::Deleted => ui.visuals().text_color(),
        LineKind::Hunk | LineKind::Note => weak,
    };
    let right = text_label(ui, text_rect, &line.text, text_color);
    // Out of the label: a copy does not take it
    if line.has_crlf_mark {
        let position = Pos2::new(right, rect.center().y);
        ui.painter()
            .text(position, Align2::LEFT_CENTER, CRLF_MARK, FONT, weak);
    }
}

fn number_text(number: Option<u32>) -> String {
    return number.map_or_default(|value| return value.to_string());
}

/// Why a changed file has the same text as before.
const fn same_text_reason(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added | ChangeKind::Deleted => return "The file is empty.",
        ChangeKind::Modified => {
            return "The file has the same text. Its mode or its staged version is different.";
        }
        ChangeKind::Renamed => return "The file has a new name, and the same text.",
    }
}

/// Writes a text in a place of the row, without a change to the place of the next row. Gives the
/// right side of the text.
fn text_label(ui: &mut egui::Ui, rect: Rect, text: &str, color: Color32) -> f32 {
    let builder = egui::UiBuilder::new()
        .max_rect(rect)
        .layout(egui::Layout::left_to_right(Align::Center));
    return ui
        .new_child(builder)
        .add(egui::Label::new(RichText::new(text).font(FONT).color(color)).extend())
        .rect
        .right();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_count_gives_the_width_of_a_tab_and_of_an_emoji() {
        assert_eq!(column_count("\tété🦀"), 9);
    }

    #[test]
    fn line_row_has_the_height_that_the_list_expects() {
        let line = Line {
            has_crlf_mark: true,
            kind: LineKind::Added,
            new_number: Some(1),
            old_number: None,
            text: "text".to_owned(),
        };
        let mut height = 0.0;
        let mut output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let top = ui.cursor().top();
            line_row(ui, &line, 200.0, 8.0);
            height = ui.cursor().top() - top;
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        assert!((height - ROW_H).abs() < 0.1, "{height}");
    }
}
