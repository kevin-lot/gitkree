//! The menus at the top of the window.

use eframe::egui;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Margin;
use eframe::egui::ModifierNames;
use eframe::egui::Modifiers;
use eframe::egui::containers::menu;
use eframe::egui::gui_zoom;
use eframe::egui::gui_zoom::kb_shortcuts;

use crate::theme;

const MENUS: [Menu; 2] = [
    Menu {
        commands: &[Command::Quit],
        name: "File",
    },
    Menu {
        commands: &[Command::ZoomIn, Command::ZoomOut, Command::ZoomReset],
        name: "View",
    },
];
/// The width of an open menu: the shortcuts have space on their left.
const MENU_W: f32 = 180.0;
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);

/// A row of a menu.
#[derive(Clone, Copy)]
enum Command {
    Quit,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

impl Command {
    const fn name(self) -> &'static str {
        match self {
            Self::Quit => return "Quit",
            Self::ZoomIn => return "Zoom in",
            Self::ZoomOut => return "Zoom out",
            Self::ZoomReset => return "Reset zoom",
        }
    }

    fn run(self, ctx: &egui::Context) {
        match self {
            Self::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Self::ZoomIn => gui_zoom::zoom_in(ctx),
            Self::ZoomOut => gui_zoom::zoom_out(ctx),
            Self::ZoomReset => ctx.set_zoom_factor(1.0),
        }
    }

    /// egui itself reads the shortcuts of the zoom.
    const fn shortcut(self) -> KeyboardShortcut {
        match self {
            Self::Quit => return QUIT,
            Self::ZoomIn => return kb_shortcuts::ZOOM_IN,
            Self::ZoomOut => return kb_shortcuts::ZOOM_OUT,
            Self::ZoomReset => return kb_shortcuts::ZOOM_RESET,
        }
    }
}

struct Menu {
    commands: &'static [Command],
    name: &'static str,
}

impl Menu {
    fn show(&self, bar: &mut egui::Ui) {
        // Under the name: only the menu tells that it is open
        let back = bar.painter().add(egui::Shape::Noop);
        let shown = bar.menu_button(self.name, |rows| {
            theme::menu_rows(rows);
            rows.set_min_width(MENU_W);
            for command in self.commands {
                let shortcut = shortcut_text(rows.ctx(), command.shortcut());
                let row = egui::Button::new(command.name()).shortcut_text(shortcut);
                if rows.add(row).clicked() {
                    command.run(rows.ctx());
                }
            }
        });
        if shown.inner.is_some() {
            let fill = bar.visuals().widgets.open.weak_bg_fill;
            let shape = egui::Shape::rect_filled(shown.response.rect, theme::RADIUS_MENU, fill);
            bar.painter().set(back, shape);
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

/// Shows the menus on the full width of the window, and quits with the keyboard.
pub(crate) fn show(ui: &mut egui::Ui) {
    if ui.input_mut(|input| return input.consume_shortcut(&QUIT)) {
        Command::Quit.run(ui.ctx());
    }
    let frame = egui::Frame::side_top_panel(ui.style())
        .fill(ui.visuals().window_fill)
        .inner_margin(Margin::symmetric(8, 0));
    egui::Panel::top("menus").frame(frame).show(ui, |panel| {
        egui::MenuBar::new().style(style).ui(panel, |bar| {
            bar.spacing_mut().item_spacing.x = 0.0;
            for shown in &MENUS {
                shown.show(bar);
            }
        });
    });
}

fn style(style: &mut egui::Style) {
    menu::menu_style(style);
    style.spacing.button_padding.x = theme::SMALL;
    for widget in [
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = theme::RADIUS_MENU;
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

    fn closes(window: &Harness<'_, Tested<(), ()>>) -> bool {
        return window
            .output()
            .viewport_output
            .values()
            .flat_map(|viewport| return &viewport.commands)
            .any(|command| return *command == egui::ViewportCommand::Close);
    }

    #[test]
    fn open_menu_has_a_background_under_its_name() {
        let mut window = paint(WINDOW, (), |ui, ()| show(ui));
        window.run_ok();
        let view = window.center("View");
        let has_back = |shown: &Harness<'_, Tested<(), ()>>| {
            return shown.output().shapes.iter().any(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Rect(back)
                    if back.rect.contains(view) && back.rect.width() < 100.0 && back.fill.a() > 0);
            });
        };
        assert!(!has_back(&window));
        window.click_at(view);
        window.move_to(window.center("Zoom out"));
        assert!(has_back(&window));
    }

    #[test]
    fn quit_closes_the_window_with_a_click_or_the_keyboard() {
        let mut window = paint(WINDOW, (), |ui, ()| show(ui));
        window.run_ok();
        window.click_text("File");
        assert!(!window.has_text("Zoom in"), "it is in the other menu");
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
            let found = MENUS
                .iter()
                .flat_map(|menu| return menu.commands)
                .map(|command| return shortcut_text(&ctx, command.shortcut()));
            assert!(found.eq(texts), "{os:?}");
        }
    }

    #[test]
    fn the_zoom_changes_with_a_click_or_the_keyboard() {
        let mut window = paint(WINDOW, (), |ui, ()| show(ui));
        window.run_ok();
        for (command, zoom) in [("Zoom in", 1.1), ("Reset zoom", 1.0), ("Zoom out", 0.9)] {
            window.click_text("View");
            window.click_text(command);
            assert!((window.ctx.zoom_factor() - zoom).abs() < 0.01, "{command}");
        }
        for (key, zoom) in [(Key::Num0, 1.0), (Key::Plus, 1.1), (Key::Minus, 1.0)] {
            window.key_press_modifiers(Modifiers::COMMAND, key);
            window.run_ok();
            assert!((window.ctx.zoom_factor() - zoom).abs() < 0.01, "{key:?}");
        }
    }
}
