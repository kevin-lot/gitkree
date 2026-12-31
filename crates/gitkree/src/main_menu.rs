//! The commands of the menu of the app. Each system shows them in its own menu, in its own file.

use eframe::egui;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::ModifierNames;
use eframe::egui::Modifiers;
use eframe::egui::gui_zoom;
use eframe::egui::gui_zoom::kb_shortcuts;

pub(crate) const QUIT: Command = Command {
    action: quit,
    name: "Quit",
    shortcut: KeyboardShortcut::new(Modifiers::COMMAND, Key::Q),
};
/// The commands that change the view. egui itself reads their shortcuts.
pub(crate) const VIEW: [Command; 3] = [
    Command {
        action: gui_zoom::zoom_in,
        name: "Zoom in",
        shortcut: kb_shortcuts::ZOOM_IN,
    },
    Command {
        action: gui_zoom::zoom_out,
        name: "Zoom out",
        shortcut: kb_shortcuts::ZOOM_OUT,
    },
    Command {
        action: reset_zoom,
        name: "Reset zoom",
        shortcut: kb_shortcuts::ZOOM_RESET,
    },
];

/// A row of a menu. The menu of a system needs only its three methods.
pub(crate) struct Command {
    action: fn(&egui::Context),
    name: &'static str,
    shortcut: KeyboardShortcut,
}

impl Command {
    pub(crate) const fn name(&self) -> &'static str {
        return self.name;
    }

    pub(crate) fn run(
        &self,
        ctx: &egui::Context,
    ) {
        (self.action)(ctx);
    }

    pub(crate) const fn shortcut(&self) -> KeyboardShortcut {
        return self.shortcut;
    }
}

/// The keys as they are on the keyboard, such as "Ctrl +": egui writes "Ctrl+Plus".
pub(crate) fn shortcut_text(
    ctx: &egui::Context,
    shortcut: KeyboardShortcut,
) -> String {
    let names = ModifierNames {
        concat: " ",
        is_short: true,
        ..ModifierNames::NAMES
    };
    return shortcut.format(&names, ctx.os().is_mac());
}

/// Quits with the keyboard.
pub(crate) fn take_keys(ctx: &egui::Context) {
    if ctx.input_mut(|input| return input.consume_shortcut(&QUIT.shortcut)) {
        QUIT.run(ctx);
    }
}

fn quit(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

fn reset_zoom(ctx: &egui::Context) {
    ctx.set_zoom_factor(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::os::OperatingSystem;
    use std::iter;

    #[test]
    fn the_shortcuts_show_the_keys_of_the_keyboard() {
        let ctx = egui::Context::default();
        for (os, texts) in [
            (
                OperatingSystem::Nix,
                ["Ctrl Q", "Ctrl +", "Ctrl −", "Ctrl 0"],
            ),
            (
                OperatingSystem::Mac,
                ["Cmd Q", "Cmd +", "Cmd −", "Cmd 0"],
            ),
        ] {
            ctx.set_os(os);
            let found = iter::once(QUIT)
                .chain(VIEW)
                .map(|command| return shortcut_text(&ctx, command.shortcut()));
            assert!(found.eq(texts), "{os:?}");
        }
    }
}
