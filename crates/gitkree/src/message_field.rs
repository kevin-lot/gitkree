//! The text field of the message of a commit: the form of a new commit, the change of a message, and the dialog of a
//! squash or of a revert have the same one.

use eframe::egui;
use eframe::egui::Frame;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;

use crate::theme;

/// The most height of the message. A longer one scrolls.
const MAX_H: f32 = 260.0;
/// The lowest height of the message in a low window: 3 lines.
const MIN_H: f32 = 64.0;
const ROWS: usize = 6;

pub(crate) struct MessageField<'text> {
    /// The text of an empty field.
    pub hint: &'text str,
    pub id: egui::Id,
    pub is_enabled: bool,
    /// The field takes the focus in this frame.
    pub is_new: bool,
    /// The height that a long message can take.
    pub space_h: f32,
}

impl MessageField<'_> {
    /// Draws the field. True when the user pressed Ctrl+Enter in it.
    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        text: &mut String,
    ) -> bool {
        let Self {
            hint,
            id,
            is_enabled,
            is_new,
            space_h,
        } = self;
        // Before the field: it would add a line
        let is_entered = ui.memory(|memory| return memory.has_focus(id))
            && ui.input_mut(|input| return input.consume_key(Modifiers::COMMAND, Key::Enter));
        let margin_h = theme::FIELD_MARGIN.sum().y;
        let max_height = (space_h - margin_h).clamp(MIN_H, MAX_H);
        let visuals = ui.visuals();
        // The frame is around the scroll area: a long message does not move it
        let response = Frame::new()
            .fill(visuals.window_fill)
            .stroke(Stroke::new(1.0, theme::BLUE))
            .corner_radius(theme::RADIUS)
            .inner_margin(theme::FIELD_MARGIN)
            .show(ui, |frame| {
                let area = egui::ScrollArea::vertical().id_salt(id).max_height(max_height);
                let field = TextEdit::multiline(text)
                    .desired_rows(ROWS)
                    .desired_width(f32::INFINITY)
                    .frame(Frame::NONE)
                    .hint_text(hint)
                    .id(id);
                return area
                    .show(frame, |inside| {
                        return inside.add_enabled(is_enabled, field);
                    })
                    .inner;
            })
            .inner
            // The hint does not always have a text
            .accessible_name("Commit message");
        if is_new {
            response.request_focus();
        }
        return is_entered;
    }
}
