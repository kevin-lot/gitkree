//! The buttons of the app, with one height and one size of text. A new button comes from here: `main` and `normal` have
//! a background, `quiet` and `icon` show it under the pointer only, and `drop` accepts a dragged thing.

use eframe::egui::{
    self,
    Color32,
    RichText,
};

use crate::theme;

/// The size of the text of a button.
pub(crate) const FONT: f32 = 12.0;
/// The height of a button.
pub(crate) const HEIGHT: f32 = theme::ROW_H;

/// The size of an icon alone in its button.
const ICON_FONT: f32 = 16.0;
/// The width of a button with an icon alone.
const ICON_W: f32 = 32.0;
/// The space on each side of the text.
const PAD: f32 = theme::MEDIUM;

/// The background and the text of a drop button.
struct DropColors {
    fill: Color32,
    text: Color32,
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

/// The button of the main action of a dialog or of a form. An action that deletes something has a normal one.
pub(crate) fn main(text: &str) -> egui::Button<'static> {
    return normal(text).selected(true);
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
    use crate::icons;

    #[test]
    fn the_buttons_have_one_height_and_one_width_for_a_text() {
        let mut sizes = Vec::new();
        let mut wanted = 0.0;
        let mut output = theme::tests::context().run_ui(egui::RawInput::default(), |ui| {
            let color = ui.visuals().weak_text_color();
            let text = "new branch";
            wanted = width(ui, text);
            sizes = [main(text), normal(text), quiet(text, color)]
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
