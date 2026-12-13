//! Gitkree: git history viewer for many projects, with a focus on worktrees.

mod app;
mod console;
mod dump;
mod folder_picker;
mod graph_view;
mod icons;
mod worker;

use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use eframe::{egui, icon_data};
use gitkree_core::git;

use crate::app::GitkreeApp;

/// The id of the window. The desktop uses it to find the menu entry, and eframe to find its data.
const APP_ID: &str = "dev.kevin.gitkree";

/// The number of commits of a dump.
const DUMP_COMMITS: usize = 50;

/// The icon of the window. Wayland ignores it: the desktop takes the icon of the menu entry.
const ICON: &[u8] = include_bytes!("../icons/gitkree-256.png");

/// The version of the package: `<version>-<release>`. `mise run local:package` reads it from the git
/// tag. A build from the sources without it gives `0.0.0`.
const VERSION: &str = match option_env!("GITKREE_BUILD") {
    None => env!("CARGO_PKG_VERSION"),
    Some(version) => version,
};

fn dump(path: &Path) -> Result<(), Box<dyn Error>> {
    let snap = match git::load(path, DUMP_COMMITS) {
        Err(error) => return Err(error.into()),
        Ok(snap) => snap,
    };
    match dump::text(&snap) {
        Err(error) => return Err(error.into()),
        Ok(text) => return console::print(&text).map_err(Into::into),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        // `gitkree --dump <path>`: prints the loaded model, with no GUI
        Some("--dump") => dump(Path::new(args.get(1).map_or(".", String::as_str))),
        Some("--version") => console::print(&format!("gitkree {VERSION}\n")).map_err(Into::into),
        None | Some(_) => show_window(args).map_err(Into::into),
    };
    match result {
        Err(error) => {
            console::error(&format!("error: {error}"));
            return ExitCode::FAILURE;
        }
        Ok(()) => return ExitCode::SUCCESS,
    }
}

/// Runs the app until the user closes the window.
fn show_window(args: Vec<String>) -> eframe::Result {
    let icon = match icon_data::from_png_bytes(ICON) {
        Err(error) => return Err(eframe::Error::AppCreation(error.into())),
        Ok(icon) => icon,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gitkree")
            .with_app_id(APP_ID)
            .with_icon(icon)
            .with_inner_size([1400.0, 850.0])
            .with_min_inner_size([900.0, 500.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    return eframe::run_native(
        "Gitkree",
        options,
        // `gitkree path1 path2…` adds these repositories at startup
        Box::new(
            move |cc| match GitkreeApp::new(cc, args.iter().map(PathBuf::from)) {
                Err(error) => return Err(error.into()),
                Ok(app) => return Ok(Box::new(app)),
            },
        ),
    );
}

#[cfg(test)]
mod tests {
    use eframe::icon_data;

    use super::{APP_ID, ICON};

    #[test]
    fn icon_is_a_square_png() {
        let icon = icon_data::from_png_bytes(ICON).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
    }

    #[test]
    fn menu_entry_has_the_id_of_the_window() {
        let entry = include_str!("../icons/gitkree.desktop");
        let expected = format!("StartupWMClass={APP_ID}");
        assert!(entry.lines().any(|line| return line == expected));
    }
}
