//! The parts of the screen that the user clicks or drags. The cursor comes from what a part can do: no other file
//! chooses it.

use std::any::Any;

use eframe::egui::{
    self,
    CursorIcon,
};

use crate::icons;
use crate::theme;

/// The size of the grip: it stays in the space before a name.
const GRIP_FONT: f32 = 14.0;

/// What the user does with a zone in a frame.
pub(crate) struct Touched<A> {
    /// The action of the click.
    pub action: Option<A>,
    /// The user can drag it.
    pub is_movable: bool,
    /// The pointer is on a zone that has a click: its background tells it.
    pub is_pointed: bool,
    pub response: egui::Response,
}

impl<A> Touched<A> {
    /// Gives a payload to the drag when it starts, and closes the hand during the drag.
    pub(crate) fn carry<P>(&self, payload: impl FnOnce() -> P)
    where
        P: Any + Send + Sync,
    {
        if self.response.drag_started() {
            self.response.dnd_set_drag_payload(payload());
        }
        if self.response.dragged() {
            self.response.ctx.set_cursor_icon(CursorIcon::Grabbing);
        }
    }

    /// Adds a tooltip.
    pub(crate) fn hint(self, text: impl Into<egui::WidgetText>) -> Self {
        return Self {
            response: self.response.on_hover_text(text),
            ..self
        };
    }

    /// Shows under the pointer, and during the drag, that the user can drag the zone. The grip is just before the name,
    /// which starts at this distance from the left of the zone.
    pub(crate) fn show_grip(&self, ui: &egui::Ui, name_left: f32) {
        // During the drag of a different thing, the zone is only a place for the drop
        let is_free =
            self.response.contains_pointer() && !egui::DragAndDrop::has_any_payload(ui.ctx());
        if !self.is_movable || !(is_free || self.response.dragged()) {
            return;
        }
        let rect = self.response.rect;
        ui.painter().text(
            egui::pos2(rect.left() + name_left - theme::SMALL, rect.center().y),
            egui::Align2::CENTER_CENTER,
            icons::GRIP,
            egui::FontId::proportional(GRIP_FONT),
            ui.visuals().weak_text_color(),
        );
    }
}

/// A part of the screen, and what it can do.
pub(crate) struct Zone<A> {
    /// What a click asks for. None when a click does nothing.
    pub click: Option<A>,
    /// The user can drag it.
    pub is_movable: bool,
}

impl<A> Zone<A> {
    /// Takes the next place of a list.
    pub(crate) fn allocate(self, ui: &mut egui::Ui, size: egui::Vec2) -> Touched<A> {
        let (_, response) = ui.allocate_exact_size(size, self.sense());
        return self.touched(response);
    }

    /// Shows a button of egui as the zone.
    pub(crate) fn button(
        self,
        ui: &mut egui::Ui,
        size: egui::Vec2,
        id: egui::Id,
        button: egui::Button<'_>,
    ) -> Touched<A> {
        // Without this id, a widget that comes or goes before the button stops its drag
        let scope = egui::UiBuilder::new().scope_id(id);
        let response = ui
            .scope_builder(scope, |inner| {
                return inner.add_sized(size, button.sense(self.sense()));
            })
            .inner;
        return self.touched(response);
    }

    /// A part that the user can only click.
    pub(crate) const fn click(action: A) -> Self {
        return Self {
            click: Some(action),
            is_movable: false,
        };
    }

    /// Covers a place that is already drawn.
    pub(crate) fn interact(self, ui: &egui::Ui, rect: egui::Rect, id: egui::Id) -> Touched<A> {
        let response = ui.interact(rect, id, self.sense());
        return self.touched(response);
    }

    /// A hand for a click, also when a drag is possible. An open hand for a drag alone.
    const fn cursor(&self) -> CursorIcon {
        match (&self.click, self.is_movable) {
            (None, false) => return CursorIcon::Default,
            (None, true) => return CursorIcon::Grab,
            (Some(_), _) => return CursorIcon::PointingHand,
        }
    }

    fn sense(&self) -> egui::Sense {
        match (&self.click, self.is_movable) {
            (None, false) => return egui::Sense::hover(),
            // With the click, a drag waits for a move: a press alone does not start it
            (None | Some(_), true) => return egui::Sense::click_and_drag(),
            (Some(_), false) => return egui::Sense::click(),
        }
    }

    fn touched(self, response: egui::Response) -> Touched<A> {
        let response = response.on_hover_cursor(self.cursor());
        return Touched {
            is_movable: self.is_movable,
            is_pointed: self.click.is_some() && response.hovered(),
            action: self.click.filter(|_| return response.clicked()),
            response,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{
        Screen as _,
        WINDOW,
        show,
    };

    const PLACE: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(20.0, 20.0), egui::pos2(120.0, 60.0));

    #[test]
    fn the_cursor_and_the_click_come_from_what_a_zone_can_do() {
        for (click, is_movable, cursor) in [
            (None, false, CursorIcon::Default),
            (None, true, CursorIcon::Grab),
            (Some("open"), false, CursorIcon::PointingHand),
            (Some("open"), true, CursorIcon::PointingHand),
        ] {
            let mut window = show(WINDOW, (), move |ui, ()| {
                let zone = Zone { click, is_movable };
                let touched = zone.interact(ui, PLACE, ui.scope_id().with("zone"));
                touched.show_grip(ui, theme::MEDIUM);
                touched.carry(|| return "carried");
                return touched.action;
            });
            assert_eq!(window.cursor(), CursorIcon::Default);
            assert!(!window.has_text(icons::GRIP), "only under the pointer");
            window.move_to(PLACE.center());
            assert_eq!(window.has_text(icons::GRIP), is_movable);
            assert_eq!(window.cursor(), cursor);
            window.click_at(PLACE.center());
            let answers = window.state_mut().answers();
            assert_eq!(answers, Vec::from_iter(click));
            window.drag(PLACE.center(), egui::pos2(300.0, 300.0));
            let carried = egui::DragAndDrop::payload::<&str>(&window.ctx);
            assert_eq!(carried.is_some(), is_movable);
            assert_eq!(window.cursor() == CursorIcon::Grabbing, is_movable);
            assert_eq!(window.has_text(icons::GRIP), is_movable, "during the drag");
        }
    }
}
