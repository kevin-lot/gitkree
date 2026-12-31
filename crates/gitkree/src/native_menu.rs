//! The menus of the app in the menu bar of macOS.

use std::iter;
use std::sync::Arc;

use eframe::egui;
use gitkree_exit::OrError as _;
use muda::Menu;
use muda::MenuEvent;
use muda::MenuItem;
use muda::PredefinedMenuItem;
use muda::Submenu;
use muda::accelerator::Key;
use muda::accelerator::KeyAccelerator;
use muda::accelerator::Modifiers;

use crate::main_menu::Command;

/// Puts the menus in the menu bar.
pub(crate) fn install(ctx: &egui::Context) -> muda::Result<()> {
    let called = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let asked = iter::once(Command::Quit)
            .chain(Command::VIEW)
            .find(|command| return event.id == command.name());
        match asked {
            None => {}
            Some(command) => command.run(&called),
        }
    })));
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
            &item(Command::Quit).or_error()?,
        ],
    )
    .or_error()?;
    let view = Submenu::new("View", true);
    for command in Command::VIEW {
        view.append(&item(command).or_error()?).or_error()?;
    }
    let menu = Menu::with_items(&[&app, &view]).or_error()?;
    // Without the leak, the end of this function takes the menus out of the menu bar
    Box::leak(Box::new(menu)).init_for_nsapp();
    return Ok(());
}

/// The character of the shortcut, not the place of its key: the keyboards are different.
const fn character(command: Command) -> &'static str {
    match command {
        Command::Quit => return "q",
        Command::ZoomIn => return "+",
        Command::ZoomOut => return "-",
        Command::ZoomReset => return "0",
    }
}

fn item(command: Command) -> muda::Result<MenuItem> {
    let key = Key::Character(character(command).to_owned());
    let item = MenuItem::with_id(command.name(), command.name(), true, None);
    item.set_key_accelerator(Some(KeyAccelerator::new(Modifiers::META, key)))
        .or_error()?;
    return Ok(item);
}
