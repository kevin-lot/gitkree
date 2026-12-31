//! The places of the rows of a diff. A row has one line on the screen, or more when a long text continues below.

use std::ops::Range;

use eframe::egui;
use eframe::egui::FontId;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::scroll_area::ScrollAreaOutput;
use serde::Deserialize;
use serde::Serialize;

/// The height of a line on the screen.
pub(crate) const LINE_H: f32 = 19.0;
/// The characters that a tab takes in egui.
pub(crate) const TAB_CHARS: usize = 4;

/// What a diff does with a text that is longer than the screen.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) enum LongLines {
    /// The horizontal scroll shows the end.
    #[default]
    Scrolled,
    /// The text continues on the next line.
    Wrapped,
}

impl LongLines {
    pub(crate) const fn toggle(self) -> Self {
        match self {
            Self::Scrolled => return Self::Wrapped,
            Self::Wrapped => return Self::Scrolled,
        }
    }
}

/// The rows of a diff, one under the other.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Rows {
    /// For each row, the lines on the screen from the top of the diff to its end.
    ends: Vec<usize>,
}

impl Rows {
    /// The offset that keeps the same row at the top, after a change of the rows.
    pub(crate) fn follow(
        &self,
        before: &Self,
        offset: f32,
    ) -> f32 {
        let row = before.at(offset);
        let inside = offset - lines_height(before.lines(row).start);
        let place = self.lines(row);
        // The part of the row that is above the screen can be shorter now
        let most = lines_height(place.len().saturating_sub(1));
        return lines_height(place.start) + inside.clamp(0.0, most);
    }

    pub(crate) fn height(
        &self,
        row: usize,
    ) -> f32 {
        return lines_height(self.lines(row).len());
    }

    /// The lines on the screen of a row.
    pub(crate) fn lines(
        &self,
        row: usize,
    ) -> Range<usize> {
        let end = |at: usize| return self.ends.get(at).copied();
        let start = row.checked_sub(1).and_then(end).unwrap_or(0);
        return start..end(row).unwrap_or(start);
    }

    /// The rows, from the number of lines of each one.
    pub(crate) fn new(sizes: impl Iterator<Item = usize>) -> Self {
        let ends = sizes
            .scan(0_usize, |end, size| {
                *end = end.saturating_add(size);
                return Some(*end);
            })
            .collect();
        return Self { ends };
    }

    /// Shows the visible rows in a scroll area.
    pub(crate) fn show(
        &self,
        ui: &mut egui::Ui,
        area: ScrollArea,
        show: impl FnOnce(&mut egui::Ui, Range<usize>),
    ) -> ScrollAreaOutput<()> {
        return area.show_viewport(ui, |list, viewport| {
            list.set_height(lines_height(self.total()));
            let visible = self.visible(viewport);
            let top = list.max_rect().top() + lines_height(self.lines(visible.start).start);
            let bottom = list.max_rect().bottom().max(top);
            let place = list.max_rect().with_min_y(top).with_max_y(bottom);
            list.scope_builder(
                egui::UiBuilder::new().max_rect(place),
                |part| {
                    // A row keeps its id during a scroll
                    part.skip_ahead_auto_ids(visible.start);
                    show(part, visible);
                },
            );
        });
    }

    /// The lines on the screen of all the rows.
    pub(crate) fn total(&self) -> usize {
        return self.ends.last().copied().unwrap_or(0);
    }

    /// The row at a distance from the top.
    fn at(
        &self,
        offset: f32,
    ) -> usize {
        return self.ends.partition_point(|end| return lines_height(*end) <= offset);
    }

    /// The rows in a part of the diff.
    fn visible(
        &self,
        viewport: Rect,
    ) -> Range<usize> {
        let end = self.at(viewport.max.y).saturating_add(1);
        let last = end.min(self.ends.len());
        return self.at(viewport.min.y).min(last)..last;
    }
}

/// The width where a long text continues on the next line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wrap {
    char_width: f32,
    /// The characters of a line on the screen.
    columns: usize,
}

impl Wrap {
    /// The lines on the screen of a text, as egui cuts it.
    pub(crate) fn lines(
        self,
        ui: &egui::Ui,
        font: &FontId,
        text: &str,
    ) -> usize {
        // The layout of egui is too slow for all the lines of a long file
        let is_simple = |byte: u8| return byte == b'\t' || byte == b' ' || byte.is_ascii_graphic();
        if text.bytes().all(is_simple) {
            return self.simple_lines(text);
        }
        let galley = ui.fonts_mut(|fonts| {
            return fonts.layout_delayed_color(
                text.to_owned(),
                font.clone(),
                self.width(),
            );
        });
        return galley.rows.len();
    }

    pub(crate) fn new(
        width: f32,
        char_width: f32,
    ) -> Self {
        let mut columns = 1_u16;
        // No screen has more columns
        while columns < 4000 && f32::from(columns.saturating_add(1)) * char_width <= width {
            columns = columns.saturating_add(1);
        }
        return Self {
            char_width,
            columns: usize::from(columns),
        };
    }

    /// The width for egui: the half character absorbs the errors of the rounding.
    pub(crate) fn width(self) -> f32 {
        return (count_f32(self.columns) + 0.5) * self.char_width;
    }

    /// The lines of a text whose characters all have the same width. It has the rule of egui: a cut after a space,
    /// or after a dash, or after a punctuation mark, or anywhere.
    fn simple_lines(
        self,
        text: &str,
    ) -> usize {
        let mut lines = 1_usize;
        let mut start = 0_usize;
        let mut end = 0_usize;
        // The end of the last space, dash, punctuation mark and character
        let mut cuts = [0_usize; 4];
        for byte in text.bytes() {
            end = end.saturating_add(char_columns(byte));
            if end.saturating_sub(start) > self.columns {
                let cut = cuts.into_iter().find(|cut| return *cut > start);
                match cut {
                    None => {}
                    Some(found) => {
                        lines = lines.saturating_add(1);
                        start = found;
                    }
                }
            }
            let kinds = [
                byte == b' ' || byte == b'\t',
                byte == b'-',
                byte != b'-' && byte.is_ascii_punctuation(),
                true,
            ];
            for (cut, is_kind) in cuts.iter_mut().zip(kinds) {
                if is_kind {
                    *cut = end;
                }
            }
        }
        return lines;
    }
}

/// The number as a `f32`: a very large one loses its last digits.
pub(crate) fn count_f32(count: usize) -> f32 {
    let [high, low] = [count >> 16_u32, count & 0xffff].map(|part| {
        return f32::from(u16::try_from(part).unwrap_or(u16::MAX));
    });
    return high.mul_add(65_536.0, low);
}

/// The columns of an ASCII character.
const fn char_columns(byte: u8) -> usize {
    if byte == b'\t' {
        return TAB_CHARS;
    }
    return 1;
}

fn lines_height(lines: usize) -> f32 {
    return count_f32(lines) * LINE_H;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::WINDOW;
    use crate::screen::paint;

    fn assert_near(
        one: f32,
        other: f32,
    ) {
        assert!(
            (one - other).abs() < 0.1,
            "{one} {other}"
        );
    }

    #[test]
    fn follow_keeps_the_row_at_the_top() {
        let short = Rows::new([1; 10].into_iter());
        let long = Rows::new([3; 10].into_iter());
        for (offset, expected) in [
            (0.0, 0.0),
            (2.0, 6.0),
            (2.5, 6.5),
            (9.0, 27.0),
        ] {
            assert_near(
                long.follow(&short, offset * LINE_H),
                expected * LINE_H,
            );
        }
        // The last line of the row 2 is above the screen
        assert_near(
            short.follow(&long, 8.0 * LINE_H),
            2.0 * LINE_H,
        );
    }

    #[test]
    fn lines_cuts_a_text_as_egui() {
        let texts = [
            "",
            "short",
            "    return cart.items.iter().map(|item| item.price * item.count).sum::<Price>();",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "\tlet\tx = a_long_name_without_a_space.and_a_method_after_it(\"text\");",
            "https://example.com/a-very-long/address-with-dashes/and/a/path?query=1&other=2",
            "                                                     ",
            "one two  three   four    five     six      seven -- eight --- nine",
            "été – “a quote” – ééééééééééééé and some words after it",
        ];
        let window = paint(
            WINDOW,
            Vec::new(),
            |ui, wrong: &mut Vec<String>| {
                let font = FontId::monospace(13.0);
                let char_width = ui.fonts_mut(|fonts| return fonts.glyph_width(&font, '0'));
                for columns in 1..90_u16 {
                    let wrap = Wrap::new(
                        f32::from(columns) * char_width + 0.01,
                        char_width,
                    );
                    assert_eq!(wrap.columns, usize::from(columns));
                    for text in texts {
                        let galley = ui.fonts_mut(|fonts| {
                            let width = wrap.width();
                            return fonts.layout_delayed_color(text.to_owned(), font.clone(), width);
                        });
                        let lines = wrap.lines(ui, &font, text);
                        if lines != galley.rows.len() {
                            let expected = galley.rows.len();
                            wrong.push(format!(
                                "{columns} {text:?}: {lines}, not {expected}"
                            ));
                        }
                    }
                }
            },
        );
        assert_eq!(
            window.state().data,
            Vec::<String>::new()
        );
    }

    #[test]
    fn visible_gives_the_rows_of_a_part_of_the_diff() {
        let rows = Rows::new([1, 3, 1, 2].into_iter());
        let part = |top: f32, bottom: f32| {
            let y = egui::Rangef::new(top * LINE_H, bottom * LINE_H);
            return rows.visible(Rect::from_x_y_ranges(0.0..=100.0, y));
        };
        assert_eq!(part(0.0, 0.5), 0..1);
        assert_eq!(part(2.0, 4.5), 1..3);
        assert_eq!(part(4.0, 20.0), 2..4);
        assert_eq!(part(20.0, 30.0), 4..4);
        assert_eq!(
            (
                rows.total(),
                rows.lines(1),
                rows.lines(9)
            ),
            (7, 1..4, 0..0)
        );
    }
}
