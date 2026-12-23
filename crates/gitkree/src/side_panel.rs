//! The panels on the two sides of the window, with the widths that the user chose.
//!
//! egui saves the size of a panel too, but with the `TypeId` of Rust: a new build of the app can lose it.

use eframe::egui;
use eframe::egui::containers::panel::PanelState;

/// A panel, and its widths. A width contains the margins.
pub(crate) struct SidePanel {
    /// The width before the user chooses one.
    pub first: f32,
    /// The panel is never narrower: the width that the user chose comes back when this one is smaller again.
    pub lowest: f32,
    /// The same name as in `panel`.
    pub name: &'static str,
    pub panel: egui::Panel,
}

impl SidePanel {
    /// Shows the panel, and gives its width. The user changes `chosen` with the border of the panel.
    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        chosen: &mut Option<f32>,
        content: impl FnOnce(&mut egui::Ui),
    ) -> f32 {
        let id = ui.scope_id().with(self.name);
        let width = chosen.unwrap_or(self.first).max(self.lowest);
        // egui takes the width from its state: only the user can change the one that the app saves
        let size = egui::vec2(width, ui.available_height());
        let state = PanelState {
            outer_rect: egui::Rect::from_min_size(ui.cursor().min, size),
        };
        ui.data_mut(|data| return data.insert_persisted(id, state));
        let shown = self
            .panel
            .min_size(self.lowest)
            .resizable(true)
            .show(ui, |panel| {
                // The panel takes the width of its content: a short text must not change it
                panel.take_available_width();
                content(panel);
            })
            .response
            .rect
            .width();
        // The id that egui gives to the border
        let border = ui.ctx().read_response(id.with("__resize"));
        if border.is_some_and(|found| return found.dragged() || found.drag_stopped()) {
            *chosen = Some(shown);
        }
        return shown;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    fn drag(ctx: &egui::Context, chosen: &mut Option<f32>, from: f32, to: f32) {
        let button = |x, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos: egui::pos2(x, 300.0),
                pressed,
            };
        };
        let moved = |x| return egui::Event::PointerMoved(egui::pos2(x, 300.0));
        for events in [
            vec![moved(from)],
            vec![button(from, true)],
            vec![moved(to)],
            vec![button(to, false)],
        ] {
            frame(ctx, chosen, 300.0, events);
        }
    }

    fn frame(
        ctx: &egui::Context,
        chosen: &mut Option<f32>,
        lowest: f32,
        events: Vec<egui::Event>,
    ) -> f32 {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 600.0));
        let input = egui::RawInput {
            events,
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut width = 0.0;
        let mut output = ctx.run_ui(input, |ui| {
            let side = SidePanel {
                first: 380.0,
                lowest,
                name: "side",
                panel: egui::Panel::left("side"),
            };
            width = side.show(ui, chosen, |_| {});
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        return width;
    }

    #[test]
    fn the_chosen_width_comes_back_after_a_wider_content() {
        let ctx = theme::tests::context();
        let mut chosen = Some(400.0);
        let widths = [300.0, 500.0, 300.0]
            .map(|lowest| return frame(&ctx, &mut chosen, lowest, Vec::new()).round());
        assert_eq!(widths, [400.0, 500.0, 400.0]);
        assert_eq!(chosen, Some(400.0), "only the user changes it");
    }

    #[test]
    fn the_width_stays_after_the_loss_of_the_memory_of_egui() {
        let ctx = theme::tests::context();
        let mut chosen = None;
        let first = frame(&ctx, &mut chosen, 300.0, Vec::new());
        assert_eq!((first.round(), chosen), (380.0, None));
        drag(&ctx, &mut chosen, first, 520.0);
        assert_eq!(chosen.map(f32::round), Some(520.0));
        // A new build of the app: another memory
        let after = frame(&theme::tests::context(), &mut chosen, 300.0, Vec::new());
        assert_eq!(after.round(), 520.0);
    }
}
