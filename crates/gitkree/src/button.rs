//! The buttons of the app, with one height and one size of text. A new button comes from here: `main` and `normal` have
//! a background, `quiet` and `icon` show it under the pointer only, `copy` is a text to copy, and `drop` accepts a
//! dragged thing.

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self,
    Color32,
    RichText,
};

use crate::{
    icons,
    theme,
};

/// The size of the text of a button.
pub(crate) const FONT: f32 = 12.0;
/// The height of a button.
pub(crate) const HEIGHT: f32 = theme::ROW_H;
/// The size of an icon alone in its button.
pub(crate) const ICON_FONT: f32 = 16.0;
/// The width of a button with an icon alone.
pub(crate) const ICON_W: f32 = 32.0;

/// The most lines of a full text in a tooltip: a tooltip cannot scroll.
const HINT_ROWS: usize = 12;
/// The width of the full texts in a tooltip.
const HINT_W: f32 = 700.0;
/// The space on each side of the text.
const PAD: f32 = theme::MEDIUM;

/// A text to copy, and what its tooltip shows.
pub(crate) struct CopyText<'text> {
    /// The last line of the tooltip: what the click copies.
    pub action: &'text str,
    pub hints: Vec<Hint<'text>>,
    pub shown: &'text str,
}

/// The end of a dialog or of a form: the blue button that confirms on the right, and "Cancel" before it.
#[derive(Clone, Copy)]
pub(crate) struct EndButtons<'text> {
    /// False for a form that nothing closes.
    pub has_cancel: bool,
    /// The tooltip of the button that confirms, also when it is off.
    pub hint: Option<&'text str>,
    /// The work is in progress: the buttons are off.
    pub is_busy: bool,
    /// False when there is nothing to confirm yet.
    pub is_ready: bool,
    /// The text of the button that confirms.
    pub main: &'text str,
}

impl<'text> EndButtons<'text> {
    /// The buttons of a dialog.
    pub(crate) const fn new(main: &'text str, is_ready: bool) -> Self {
        return Self {
            has_cancel: true,
            hint: None,
            is_busy: false,
            is_ready,
            main,
        };
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> Option<EndChoice> {
        return self.show_after(ui, |_| {});
    }

    /// Shows the buttons with `left` on the same line, in the space that they leave.
    pub(crate) fn show_after(
        self,
        ui: &mut egui::Ui,
        left: impl FnOnce(&mut egui::Ui),
    ) -> Option<EndChoice> {
        let mut choice = None;
        ui.add_space(theme::SMALL);
        let size = egui::vec2(ui.available_width(), HEIGHT);
        let from_right = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, from_right, |line| {
            let mut confirm = line.add_enabled(
                self.is_ready && !self.is_busy,
                normal(self.main).selected(true),
            );
            match self.hint {
                None => {}
                Some(hint) => {
                    confirm = confirm.on_hover_text(hint).on_disabled_hover_text(hint);
                }
            }
            if confirm.clicked() {
                choice = Some(EndChoice::Main);
            }
            if self.has_cancel && line.add_enabled(!self.is_busy, normal("Cancel")).clicked() {
                choice = Some(EndChoice::Cancel);
            }
            if self.is_busy {
                line.spinner();
            }
            line.with_layout(egui::Layout::left_to_right(egui::Align::Center), left);
        });
        return choice;
    }
}

/// What the user chooses at the end of a dialog or of a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EndChoice {
    Cancel,
    Main,
}

/// A full text in the tooltip of a text to copy.
pub(crate) struct Hint<'text> {
    /// More information, under the text.
    pub note: Option<&'text str>,
    pub text: String,
}

/// The background and the text of a drop button.
struct DropColors {
    fill: Color32,
    text: Color32,
}

/// Shows a text with the copy icon after it, and its tooltip. A click copies what `copied` gives. A long text is cut
/// before the icon.
pub(crate) fn copy(
    ui: &mut egui::Ui,
    text: &CopyText<'_>,
    copied: impl FnOnce() -> String,
) -> egui::Response {
    let shown = RichText::new(text.shown).monospace();
    let icon = RichText::new(icons::COPY).monospace();
    let button = egui::Button::new((shown, icon))
        .frame(false)
        .gap(theme::SMALL)
        .truncate();
    let response = ui.add(button).on_hover_ui(|hint| copy_hint(hint, text));
    if response.clicked() {
        ui.copy_text(copied());
    }
    return response;
}

/// Draws a button that accepts a dragged thing. Without a color, it is off.
pub(crate) fn drop(ui: &egui::Ui, response: &egui::Response, label: &str, color: Option<Color32>) {
    let DropColors { fill, text } = drop_colors(ui.visuals(), color, response.contains_pointer());
    ui.painter().rect_filled(response.rect, theme::RADIUS, fill);
    ui.painter().text(
        response.rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(FONT),
        text,
    );
}

/// Shows a button with an icon alone. A button that is on has the background of a selection.
pub(crate) fn icon(ui: &mut egui::Ui, icon: &str, is_on: bool) -> egui::Response {
    let mut text = RichText::new(icon).size(ICON_FONT);
    if !is_on {
        text = text.color(ui.visuals().weak_text_color());
    }
    let button = egui::Button::new(text)
        .selected(is_on)
        .frame_when_inactive(is_on)
        .min_size(egui::vec2(ICON_W, HEIGHT));
    let padding = ui.spacing().button_padding;
    // The space of a text makes the button too wide
    ui.spacing_mut().button_padding.x = (ICON_W - ICON_FONT) / 2.0;
    let response = ui.add(button);
    ui.spacing_mut().button_padding = padding;
    return response;
}

/// A button with a background. The text can have its own color.
pub(crate) fn normal(text: impl Into<RichText>) -> egui::Button<'static> {
    return egui::Button::new(text.into().size(FONT));
}

/// A button without a frame, such as "Add repository…": only the pointer shows its background.
pub(crate) fn quiet(text: &str, color: Color32) -> egui::Button<'static> {
    return egui::Button::new(RichText::new(text).size(FONT).color(color))
        .frame_when_inactive(false);
}

/// The width of a drop button that is as wide as its text.
pub(crate) fn width(ui: &egui::Ui, label: &str) -> f32 {
    let font = egui::FontId::proportional(FONT);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    return galley.size().x + 2.0 * PAD;
}

/// The full texts, then what the click does. A very long text is cut: the copy has all of it.
fn copy_hint(ui: &mut egui::Ui, text: &CopyText<'_>) {
    ui.set_max_width(HINT_W);
    for hint in &text.hints {
        let mut job = LayoutJob::simple(
            hint.text.clone(),
            egui::TextStyle::Monospace.resolve(ui.style()),
            ui.visuals().text_color(),
            ui.available_width(),
        );
        job.wrap.max_rows = HINT_ROWS;
        let galley = ui.painter().layout_job(job);
        ui.label(galley);
        match hint.note {
            None => {}
            Some(note) => {
                ui.label(RichText::new(note).weak());
            }
        }
    }
    ui.add_space(theme::SMALL);
    ui.label(text.action);
}

fn drop_colors(visuals: &egui::Visuals, color: Option<Color32>, is_pointed: bool) -> DropColors {
    let color = match color {
        None => {
            return DropColors {
                fill: visuals.widgets.inactive.weak_bg_fill,
                text: visuals.weak_text_color().gamma_multiply(0.6),
            };
        }
        Some(color) => color,
    };
    let fill = theme::tint(visuals, color);
    if is_pointed {
        return DropColors {
            fill: fill.lerp_to_gamma(color, 0.35),
            text: visuals.strong_text_color(),
        };
    }
    return DropColors {
        fill,
        text: theme::ink(visuals, color),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_hint_cuts_a_very_long_text() {
        let hint = |text: &str, note| {
            return Hint {
                note,
                text: text.to_owned(),
            };
        };
        let text = CopyText {
            action: "Click to copy",
            hints: vec![
                hint("git switch fix", Some("run by git")),
                hint(&"0123456789 ".repeat(400), None),
                hint(&"line\n".repeat(400), None),
            ],
            shown: "",
        };
        let input = egui::RawInput::default();
        let mut output = theme::tests::context().run_ui(input, |ui| copy_hint(ui, &text));
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let rows: Vec<usize> = output
            .shapes
            .iter()
            .filter_map(|clipped| {
                #[expect(clippy::wildcard_enum_match_arm, reason = "only a text has lines")]
                match &clipped.shape {
                    egui::Shape::Text(shown) => return Some(shown.galley.rows.len()),
                    _ => return None,
                }
            })
            .collect();
        assert_eq!(rows, [1, 1, HINT_ROWS, HINT_ROWS, 1]);
    }

    #[test]
    fn end_buttons_put_the_blue_one_on_the_right() {
        let shown = |buttons: EndButtons<'_>| {
            let mut output = theme::tests::context().run_ui(egui::RawInput::default(), |ui| {
                buttons.show_after(ui, |left| {
                    left.label("on main");
                });
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let mut texts: Vec<(f32, String)> = output
                .shapes
                .iter()
                .filter_map(|clipped| {
                    #[expect(clippy::wildcard_enum_match_arm, reason = "only a text has a text")]
                    match &clipped.shape {
                        egui::Shape::Text(text) => {
                            return Some((text.pos.x, text.galley.text().to_owned()));
                        }
                        _ => return None,
                    }
                })
                .collect();
            texts.sort_by(|one, other| return one.0.total_cmp(&other.0));
            return texts
                .into_iter()
                .map(|(_, text)| return text)
                .collect::<Vec<_>>();
        };
        let dialog = EndButtons::new("Delete", true);
        assert_eq!(shown(dialog), ["on main", "Cancel", "Delete"]);
        let form = EndButtons {
            has_cancel: false,
            ..EndButtons::new("Commit", false)
        };
        assert_eq!(shown(form), ["on main", "Commit"]);
    }

    #[test]
    fn the_buttons_have_one_height_and_one_width_for_a_text() {
        let mut sizes = Vec::new();
        let mut wanted = 0.0;
        let mut output = theme::tests::context().run_ui(egui::RawInput::default(), |ui| {
            let color = ui.visuals().weak_text_color();
            let text = "new branch";
            wanted = width(ui, text);
            sizes = [
                normal(text).selected(true),
                normal(text),
                quiet(text, color),
            ]
            .into_iter()
            .map(|button| return ui.add(button).rect.size())
            .collect();
            sizes.push(icon(ui, icons::OPTIONS, false).rect.size());
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let texts = egui::vec2(wanted, HEIGHT);
        for (size, expected) in
            sizes
                .into_iter()
                .zip([texts, texts, texts, egui::vec2(ICON_W, HEIGHT)])
        {
            assert!((size - expected).length() < 1.0, "{size} {expected}");
        }
    }
}
