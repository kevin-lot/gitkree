//! The text field of a dialog, for a name or for an other short text.

use std::mem;

use eframe::egui::{
    self,
    TextEdit,
};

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
        let edit = TextEdit::singleline(&mut self.text).desired_width(f32::INFINITY);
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
