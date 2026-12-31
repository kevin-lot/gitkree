//! The menu of the app. Linux shows it with a button of the sidebar, and macOS in its menu bar.

use eframe::egui;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::ModifierNames;
use eframe::egui::Modifiers;
use eframe::egui::gui_zoom;
use eframe::egui::gui_zoom::kb_shortcuts;

use crate::button;
use crate::icons;
use crate::theme;

/// The width of the open menu: the shortcuts have space on their left.
const MENU_W: f32 = 180.0;
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);

/// A row of the menu.
#[derive(Clone, Copy)]
pub(crate) enum Command {
    Quit,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

impl Command {
    /// The commands that change the view.
    pub(crate) const VIEW: [Self; 3] = [Self::ZoomIn, Self::ZoomOut, Self::ZoomReset];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Quit => return "Quit",
            Self::ZoomIn => return "Zoom in",
            Self::ZoomOut => return "Zoom out",
            Self::ZoomReset => return "Reset zoom",
        }
    }

    /// The one place that does a command: the button, the menu bar of macOS and the keyboard come here.
    pub(crate) fn run(self, ctx: &egui::Context) {
        match self {
            Self::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Self::ZoomIn => gui_zoom::zoom_in(ctx),
            Self::ZoomOut => gui_zoom::zoom_out(ctx),
            Self::ZoomReset => ctx.set_zoom_factor(1.0),
        }
    }

    /// egui itself reads the shortcuts of the zoom.
    pub(crate) const fn shortcut(self) -> KeyboardShortcut {
        match self {
            Self::Quit => return QUIT,
            Self::ZoomIn => return kb_shortcuts::ZOOM_IN,
            Self::ZoomOut => return kb_shortcuts::ZOOM_OUT,
            Self::ZoomReset => return kb_shortcuts::ZOOM_RESET,
        }
    }

    fn show(self, menu: &mut egui::Ui) {
        let shortcut = shortcut_text(menu.ctx(), self.shortcut());
        let row = egui::Button::new(self.name()).shortcut_text(shortcut);
        if menu.add(row).clicked() {
            self.run(menu.ctx());
        }
    }
}

/// The keys as they are on the keyboard, such as "Ctrl +": egui writes "Ctrl+Plus".
pub(crate) fn shortcut_text(ctx: &egui::Context, shortcut: KeyboardShortcut) -> String {
    let names = ModifierNames {
        concat: " ",
        is_short: true,
        ..ModifierNames::NAMES
    };
    return shortcut.format(&names, ctx.os().is_mac());
}

/// Shows the button that opens the menu. macOS does not need it: it has a menu bar.
pub(crate) fn show(ui: &mut egui::Ui) {
    if ui.ctx().os().is_mac() {
        return;
    }
    let shown = button::bar_icon(ui, icons::MENU);
    egui::Popup::menu(&shown).show(|menu| {
        theme::menu_rows(menu);
        menu.set_min_width(MENU_W);
        for command in Command::VIEW {
            command.show(menu);
        }
        menu.separator();
        Command::Quit.show(menu);
    });
}

/// Quits with the keyboard.
pub(crate) fn take_keys(ctx: &egui::Context) {
    if ctx.input_mut(|input| return input.consume_shortcut(&QUIT)) {
        Command::Quit.run(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::paint;
    use eframe::egui::os::OperatingSystem;
    use egui_kittest::Harness;
    use std::iter;

    fn closes(window: &Harness<'_, Tested<(), ()>>) -> bool {
        return window
            .output()
            .viewport_output
            .values()
            .flat_map(|viewport| return &viewport.commands)
            .any(|command| return *command == egui::ViewportCommand::Close);
    }

    #[test]
    fn only_linux_has_the_button() {
        for (os, has_button) in [(OperatingSystem::Mac, false), (OperatingSystem::Nix, true)] {
            let mut window = paint(WINDOW, (), |ui, ()| show(ui));
            window.ctx.set_os(os);
            window.run_ok();
            assert_eq!(window.has_text(icons::MENU), has_button, "{os:?}");
        }
    }

    #[test]
    fn quit_closes_the_window_with_a_click_or_the_keyboard() {
        let mut window = window();
        window.click_text(icons::MENU);
        assert!(!closes(&window));
        let quit = window.center("Quit");
        window.hover_at(quit);
        for pressed in [true, false] {
            window.event(egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: Modifiers::NONE,
                pos: quit,
                pressed,
            });
        }
        window.step();
        assert!(closes(&window), "a click");
        window.run_ok();
        assert!(!closes(&window));
        // Not `key_press_modifiers`: only the frame of the press closes
        window.event(egui::Event::Key {
            key: Key::Q,
            modifiers: Modifiers::COMMAND,
            physical_key: None,
            pressed: true,
            repeat: false,
        });
        window.step();
        assert!(closes(&window), "the keyboard");
    }

    #[test]
    fn the_shortcuts_show_the_keys_of_the_keyboard() {
        let ctx = egui::Context::default();
        for (os, texts) in [
            (
                OperatingSystem::Nix,
                ["Ctrl Q", "Ctrl +", "Ctrl −", "Ctrl 0"],
            ),
            (OperatingSystem::Mac, ["Cmd Q", "Cmd +", "Cmd −", "Cmd 0"]),
        ] {
            ctx.set_os(os);
            let found = iter::once(Command::Quit)
                .chain(Command::VIEW)
                .map(|command| return shortcut_text(&ctx, command.shortcut()));
            assert!(found.eq(texts), "{os:?}");
        }
    }

    #[test]
    fn the_zoom_changes_with_a_click_or_the_keyboard() {
        let mut window = window();
        for (command, zoom) in [("Zoom in", 1.1), ("Reset zoom", 1.0), ("Zoom out", 0.9)] {
            window.click_text(icons::MENU);
            window.click_text(command);
            assert!((window.ctx.zoom_factor() - zoom).abs() < 0.01, "{command}");
        }
        for (key, zoom) in [(Key::Num0, 1.0), (Key::Plus, 1.1), (Key::Minus, 1.0)] {
            window.key_press_modifiers(Modifiers::COMMAND, key);
            window.run_ok();
            assert!((window.ctx.zoom_factor() - zoom).abs() < 0.01, "{key:?}");
        }
    }

    fn window() -> Harness<'static, Tested<(), ()>> {
        let mut window = paint(WINDOW, (), |ui, ()| {
            take_keys(ui.ctx());
            show(ui);
        });
        window.run_ok();
        return window;
    }
}
