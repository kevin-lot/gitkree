//! The panels on the two sides of the window. egui saves their size with the `TypeId` of Rust: a
//! new build of the app can lose it, so the app saves the widths.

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
    use egui_kittest::Harness;

    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::paint;

    #[derive(Clone, Copy)]
    struct Panel {
        chosen: Option<f32>,
        lowest: f32,
        width: f32,
    }

    #[test]
    fn the_chosen_width_comes_back_after_a_wider_content() {
        let mut window = window(Some(400.0));
        let widths = [300.0, 500.0, 300.0].map(|lowest| {
            window.state_mut().data.lowest = lowest;
            window.run();
            return window.state().data.width.round();
        });
        assert_eq!(widths, [400.0, 500.0, 400.0]);
        let chosen = window.state().data.chosen;
        assert_eq!(
            chosen,
            Some(400.0),
            "only the user changes it"
        );
    }

    #[test]
    fn the_width_stays_after_the_loss_of_the_memory_of_egui() {
        let mut first = window(None);
        let Panel { chosen, width, .. } = first.state().data;
        assert_eq!((width.round(), chosen), (380.0, None));
        let end = egui::pos2(520.0, 300.0);
        first.drag(egui::pos2(width, 300.0), end);
        first.release(end);
        let after = first.state().data.chosen;
        assert_eq!(after.map(f32::round), Some(520.0));
        // A new build of the app: another memory
        assert_eq!(
            window(after).state().data.width.round(),
            520.0
        );
    }

    fn window(chosen: Option<f32>) -> Harness<'static, Tested<Panel, ()>> {
        let opened = Panel {
            chosen,
            lowest: 300.0,
            width: 0.0,
        };
        return paint(
            egui::vec2(1000.0, 600.0),
            opened,
            |ui, shown| {
                let side = SidePanel {
                    first: 380.0,
                    lowest: shown.lowest,
                    name: "side",
                    panel: egui::Panel::left("side"),
                };
                shown.width = side.show(ui, &mut shown.chosen, |_| {});
            },
        );
    }
}
