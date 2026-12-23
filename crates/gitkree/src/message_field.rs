//! The text field of the message of a commit: the form of a new commit and the change of a message have the same one.

use eframe::egui::{
    self,
    Frame,
    Key,
    Modifiers,
    Stroke,
    TextEdit,
};

use crate::theme;

/// The most height of the message. A longer one scrolls.
const MAX_H: f32 = 260.0;
const ROWS: usize = 6;

pub(crate) struct MessageField<'text> {
    /// The text of an empty field.
    pub hint: &'text str,
    pub id: egui::Id,
    pub is_enabled: bool,
}

impl MessageField<'_> {
    pub(crate) fn show(self, ui: &mut egui::Ui, text: &mut String) -> Shown {
        let Self {
            hint,
            id,
            is_enabled,
        } = self;
        // Before the field: it would add a line
        let is_entered = ui.memory(|memory| return memory.has_focus(id))
            && ui.input_mut(|input| return input.consume_key(Modifiers::COMMAND, Key::Enter));
        let visuals = ui.visuals();
        // The frame is around the scroll area: a long message does not move it
        let response = Frame::new()
            .fill(visuals.window_fill)
            .stroke(Stroke::new(1.0, theme::BLUE))
            .corner_radius(theme::RADIUS)
            .inner_margin(theme::FIELD_MARGIN)
            .show(ui, |frame| {
                let area = egui::ScrollArea::vertical().id_salt(id).max_height(MAX_H);
                let field = TextEdit::multiline(text)
                    .desired_rows(ROWS)
                    .desired_width(f32::INFINITY)
                    .frame(Frame::NONE)
                    .hint_text(hint)
                    .id(id);
                return area
                    .show(frame, |inside| return inside.add_enabled(is_enabled, field))
                    .inner;
            })
            .inner;
        return Shown {
            is_entered,
            response,
        };
    }
}

/// The field on the screen.
pub(crate) struct Shown {
    /// The user pressed Ctrl+Enter in the field.
    pub is_entered: bool,
    pub response: egui::Response,
}
