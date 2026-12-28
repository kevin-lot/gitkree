//! The text field of a dialog, for a name or for an other short text.

use std::mem;

use eframe::egui;
use eframe::egui::TextEdit;

pub(crate) struct NameField {
    /// The next frame gives the focus to the field: the first one, or after a click in the dialog.
    takes_focus: bool,
    text: String,
}

impl NameField {
    /// Gives the focus to the field in its next frame: a click took it, and Enter must still confirm.
    pub(crate) const fn focus(&mut self) {
        self.takes_focus = true;
    }

    pub(crate) const fn new(text: String) -> Self {
        return Self {
            takes_focus: true,
            text,
        };
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui) -> egui::Response {
        return self.show_with(ui, |edit| return edit);
    }

    /// Shows the field with an other style or an other id.
    pub(crate) fn show_with(
        &mut self,
        ui: &mut egui::Ui,
        style: impl for<'text> FnOnce(TextEdit<'text>) -> TextEdit<'text>,
    ) -> egui::Response {
        let edit = TextEdit::singleline(&mut self.text)
            .desired_width(f32::INFINITY)
            // The style of egui puts the text at the top, and the field is higher than it
            .align(egui::Align2::LEFT_CENTER);
        let field = ui.add(style(edit));
        if mem::take(&mut self.takes_focus) {
            field.request_focus();
        }
        return field;
    }

    pub(crate) const fn text_mut(&mut self) -> &mut String {
        return &mut self.text;
    }

    /// The text without the spaces around it.
    pub(crate) fn written(&self) -> &str {
        return self.text.trim();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::WINDOW;
    use crate::screen::paint;

    #[test]
    fn the_text_is_in_the_middle_of_the_field() {
        for font in [egui::TextStyle::Body, egui::TextStyle::Monospace] {
            let field = NameField::new("feat/cart".to_owned());
            let window = paint(WINDOW, (field, egui::Rect::NOTHING), |ui, (shown, rect)| {
                let response = shown.show_with(ui, |edit| return edit.font(font.clone()));
                *rect = response.accessible_name("Name").rect;
            });
            let text = window.rect("feat/cart").center().y;
            let middle = window.state().data.1.center().y;
            assert!((text - middle).abs() <= 1.0, "{font:?} {text} {middle}");
        }
    }
}
