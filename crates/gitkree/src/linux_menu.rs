//! The menu of Linux: a button of the sidebar opens it.

use eframe::egui;

use crate::button;
use crate::icons;
use crate::main_menu;
use crate::main_menu::Command;
use crate::theme;

/// The width of the open menu: the shortcuts have space on their left.
const MENU_W: f32 = 180.0;

/// Shows the button that opens the menu.
pub(crate) fn show(ui: &mut egui::Ui) {
    let shown = button::bar_icon(ui, icons::MENU);
    egui::Popup::menu(&shown).show(|menu| {
        theme::menu_rows(menu);
        menu.set_min_width(MENU_W);
        for command in &main_menu::VIEW {
            row(menu, command);
        }
        menu.separator();
        row(menu, &main_menu::QUIT);
    });
}

fn row(
    menu: &mut egui::Ui,
    command: &Command,
) {
    let shortcut = main_menu::shortcut_text(menu.ctx(), command.shortcut());
    let button = egui::Button::new(command.name()).shortcut_text(shortcut);
    if menu.add(button).clicked() {
        command.run(menu.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::paint;
    use eframe::egui::Key;
    use eframe::egui::Modifiers;
    use egui_kittest::Harness;

    fn closes(window: &Harness<'_, Tested<(), ()>>) -> bool {
        return window
            .output()
            .viewport_output
            .values()
            .flat_map(|viewport| return &viewport.commands)
            .any(|command| return *command == egui::ViewportCommand::Close);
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
    fn the_zoom_changes_with_a_click_or_the_keyboard() {
        let mut window = window();
        for (command, zoom) in [
            ("Zoom in", 1.1),
            ("Reset zoom", 1.0),
            ("Zoom out", 0.9),
        ] {
            window.click_text(icons::MENU);
            window.click_text(command);
            assert!(
                (window.ctx.zoom_factor() - zoom).abs() < 0.01,
                "{command}"
            );
        }
        for (key, zoom) in [
            (Key::Num0, 1.0),
            (Key::Plus, 1.1),
            (Key::Minus, 1.0),
        ] {
            window.key_press_modifiers(Modifiers::COMMAND, key);
            window.run_ok();
            assert!(
                (window.ctx.zoom_factor() - zoom).abs() < 0.01,
                "{key:?}"
            );
        }
    }

    fn window() -> Harness<'static, Tested<(), ()>> {
        let mut window = paint(WINDOW, (), |ui, ()| {
            main_menu::take_keys(ui.ctx());
            show(ui);
        });
        window.run_ok();
        return window;
    }
}
