//! The search in the list of the projects: a text field over it. The list shows only the projects that have the text.

use std::mem;

use eframe::egui;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::RichText;

use crate::button;
use crate::icons;
use crate::menu_bar;
use crate::name_field::NameField;
use crate::search::Query;
use crate::theme;
use crate::zone::Zone;

/// The height of the field with the space around it.
#[cfg(test)]
pub(crate) const HEIGHT: f32 = button::HEIGHT + 2.0 * theme::SMALL;

/// The id of the text field.
const FIELD: &str = "find a project";
/// The space around the text: the icon starts over the names of the projects.
const MARGIN: Margin = Margin::symmetric(12, 4);
const SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::P);

pub(crate) struct ProjectFilter {
    field: NameField,
    /// The list was a part of the projects in the last frame.
    was_on: bool,
}

impl ProjectFilter {
    /// Shows all the projects again.
    pub(crate) fn clear(&mut self) {
        self.field.text_mut().clear();
    }

    pub(crate) const fn new() -> Self {
        return Self {
            field: NameField::without_focus(),
            was_on: false,
        };
    }

    pub(crate) fn query(&self) -> Option<Query> {
        return Query::new(self.field.written());
    }

    /// Gives the focus to the field, with all its text selected.
    pub(crate) const fn restart(&mut self) {
        self.field.restart();
    }

    /// Shows the field on the full width. True when Enter asks for the first project of the list.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui) -> bool {
        let shown = egui::Frame::new()
            .inner_margin(theme::SECTION_MARGIN)
            .show(ui, |inside| return self.show_field(inside));
        let field = shown.inner;
        let is_left_with = |key: Key| {
            return field.lost_focus() && ui.input(|input| return input.key_pressed(key));
        };
        if is_left_with(Key::Escape) {
            self.clear();
        }
        return is_left_with(Key::Enter) && self.query().is_some();
    }

    /// True in the first frame that has all the projects again.
    pub(crate) fn takes_end(&mut self) -> bool {
        let is_on = self.query().is_some();
        return mem::replace(&mut self.was_on, is_on) && !is_on;
    }

    fn show_field(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let has_text = !self.field.text_mut().is_empty();
        let end = end(ui.ctx(), has_text);
        let icon = RichText::new(icons::SEARCH).size(button::ICON_FONT);
        let field = self.field.show_with(ui, |edit| {
            return edit
                .id(egui::Id::unique(FIELD))
                .hint_text("Find a project")
                .margin(MARGIN)
                .prefix(icon.weak())
                .suffix(end.weak());
        });
        if has_text {
            let side = field.rect.right() - button::ICON_W;
            let cross = field.rect.with_min_x(side);
            let zone = Zone::click(()).interact(ui, cross, field.id.with("clear"));
            if zone.hint("Show all the projects (Esc)").action.is_some() {
                self.clear();
            }
        }
        return field.accessible_name("Find a project");
    }
}

/// Takes the key that goes to the field.
pub(crate) fn is_asked(ctx: &egui::Context) -> bool {
    return ctx.input_mut(|input| return input.consume_shortcut(&SHORTCUT));
}

/// The right of the field: its shortcut, or the cross of a text.
fn end(ctx: &egui::Context, has_text: bool) -> RichText {
    if has_text {
        return RichText::new(icons::CLOSE).size(button::ICON_FONT);
    }
    return RichText::new(menu_bar::shortcut_text(ctx, SHORTCUT));
}
