//! The menu of macOS: it is in the menu bar of the system.

use std::iter;
use std::sync::Arc;

use eframe::egui;
use eframe::egui::KeyboardShortcut;
use gitkree_exit::OrError as _;
use muda::Menu;
use muda::MenuEvent;
use muda::MenuItem;
use muda::PredefinedMenuItem;
use muda::Submenu;
use muda::accelerator::Key;
use muda::accelerator::KeyAccelerator;
use muda::accelerator::Modifiers;
use objc2::MainThreadMarker;
use objc2_app_kit::NSWindow;

use crate::main_menu;
use crate::main_menu::Command;

/// Puts the menus in the menu bar.
pub(crate) fn install(ctx: &egui::Context) -> muda::Result<()> {
    let called = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(
        move |event: MenuEvent| {
            let asked = iter::once(main_menu::QUIT)
                .chain(main_menu::VIEW)
                .find(|command| return event.id == command.name());
            match asked {
                None => {}
                Some(command) => command.run(&called),
            }
        },
    )));
    // macOS adds "Show Tab Bar" to the menu "View" of an app whose windows can be tabs
    match MainThreadMarker::new() {
        None => {}
        Some(main_thread) => NSWindow::setAllowsAutomaticWindowTabbing(false, main_thread),
    }
    // macOS writes the name of the app over the first menu
    let app = Submenu::with_items(
        "Gitkree",
        true,
        &[
            &PredefinedMenuItem::about(None, None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &item(&main_menu::QUIT).or_error()?,
        ],
    )
    .or_error()?;
    let view = Submenu::new("View", true);
    for command in &main_menu::VIEW {
        view.append(&item(command).or_error()?).or_error()?;
    }
    let menu = Menu::with_items(&[&app, &view]).or_error()?;
    // Without the leak, the end of this function takes the menus out of the menu bar
    Box::leak(Box::new(menu)).init_for_nsapp();
    return Ok(());
}

/// macOS wants the character of a key, and egui has a longer sign for the minus.
fn accelerator(shortcut: KeyboardShortcut) -> KeyAccelerator {
    let character = shortcut
        .logical_key
        .symbol_or_name()
        .replace('\u{2212}', "-")
        .to_lowercase();
    return KeyAccelerator::new(
        Modifiers::META,
        Key::Character(character),
    );
}

fn item(command: &Command) -> muda::Result<MenuItem> {
    let item = MenuItem::with_id(
        command.name(),
        command.name(),
        true,
        None,
    );
    item.set_key_accelerator(Some(accelerator(command.shortcut())))
        .or_error()?;
    return Ok(item);
}
