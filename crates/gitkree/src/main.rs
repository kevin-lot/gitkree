//! Gitkree: git history viewer for many projects, with a focus on worktrees.

mod abort_dialog;
mod action;
mod app;
mod blame_column;
mod button;
mod change_marks;
mod code_colors;
mod commit_form;
mod commit_line;
mod commit_menu;
mod conflict_dialog;
mod console;
mod delete_dialog;
mod delete_remote_branch_dialog;
mod delete_tag_dialog;
mod dialog;
mod diff_rows;
mod diff_view;
mod discard_dialog;
mod drag;
mod drop_stash_dialog;
mod drop_zones;
mod dump;
mod folder_picker;
mod folders_dialog;
mod graph_view;
mod hidden_projects;
mod history_limit;
mod history_list;
mod icons;
mod ide;
mod line_counts;
#[cfg(target_os = "linux")]
mod linux_menu;
mod loaded;
#[cfg(target_os = "macos")]
mod macos_menu;
mod main_menu;
mod message_edit;
mod message_field;
mod name_field;
mod network_queues;
mod notifications;
mod options_dialog;
mod planned;
mod project_filter;
mod project_order;
mod projects;
mod push_dialog;
mod rebase_dialog;
mod remove_worktree_dialog;
mod report;
mod reset_dialog;
mod resolve_panel;
mod rewrite_dialog;
#[cfg(test)]
mod screen;
mod search;
mod settings_dialog;
mod side_panel;
mod sidebar;
mod system_theme;
mod tag_dialog;
mod theme;
mod time_marks;
mod touchpad;
mod window;
mod worker;
mod worktree_dialog;
mod worktree_pattern;
mod zone;

use std::env;
use std::fmt;
use std::io;
use std::process::ExitCode;

use eframe::egui;
use eframe::icon_data;
use gitkree_core::git;
use gitkree_core::git::LoadError;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::ScannedFolder;
use gitkree_exit::OrError as _;

use crate::app::GitkreeApp;

/// The id of the window. The desktop uses it to find the menu entry, and eframe to find its data.
const APP_ID: AppId = AppId("me.kevinlot.gitkree");

/// The number of commits of a dump.
const DUMP_COMMITS: usize = 50;

/// The icon of the window. Wayland ignores it: the desktop takes the icon of the menu entry.
const ICON: &[u8] = include_bytes!("../icons/gitkree-256.png");

/// The version of the package: `<version>-<release>`, from `mise run local:package`. A build from
/// the sources without it gives `0.0.0`.
const VERSION: &str = match option_env!("GITKREE_BUILD") {
    None => env!("CARGO_PKG_VERSION"),
    Some(version) => version,
};

/// Why the program stops with a failure.
#[derive(Debug, thiserror::Error)]
enum CommandError {
    #[error("cannot write the model as a text: {0}")]
    Dump(#[source] fmt::Error),
    #[error(transparent)]
    Load(#[from] LoadError),
    #[error("cannot write on the terminal: {0}")]
    Print(#[source] io::Error),
    #[error("the window failed: {0}")]
    Window(#[source] eframe::Error),
}

/// The id of an app for the desktop.
struct AppId(&'static str);

fn dump(project: &ProjectPath) -> Result<(), CommandError> {
    let snap = git::load(project, DUMP_COMMITS).or_error()?;
    let text = dump::text(&snap).map_err(CommandError::Dump).or_error()?;
    return console::print(&text).map_err(CommandError::Print);
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        // `gitkree --dump <path>`: prints the loaded model, with no GUI
        Some("--dump") => dump(&ProjectPath::new(
            args.get(1).map_or(".", String::as_str),
        )),
        Some("--version") => console::print(&format!("gitkree {VERSION}\n")).map_err(CommandError::Print),
        None | Some(_) => show_window(args).map_err(CommandError::Window),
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
    let icon = icon_data::from_png_bytes(ICON)
        .map_err(|error| return eframe::Error::AppCreation(error.into()))
        .or_error()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gitkree")
            .with_app_id(APP_ID.0)
            .with_icon(icon)
            .with_inner_size([1400.0, 850.0])
            .with_min_inner_size([900.0, 500.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    return eframe::run_native(
        "Gitkree",
        options,
        // `gitkree path1 path2…` opens a known project, or offers to add these folders
        Box::new(move |cc| {
            #[cfg(target_os = "macos")]
            macos_menu::install(&cc.egui_ctx).or_error()?;
            let app = GitkreeApp::new(cc, args.iter().map(ScannedFolder::new)).or_error()?;
            return Ok(Box::new(app));
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dump_of_a_folder_without_repository_is_a_load_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let error = dump(&ProjectPath::new(dir.path())).unwrap_err();
        assert!(
            matches!(
                error,
                CommandError::Load(LoadError::Open(_))
            ),
            "{error}"
        );
        assert!(
            error.to_string().starts_with("cannot open the repository: "),
            "{error}"
        );
    }

    #[test]
    fn icon_is_a_square_png() {
        let icon = icon_data::from_png_bytes(ICON).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
    }

    #[test]
    fn menu_entry_has_the_id_of_the_window() {
        let entry = include_str!("../icons/me.kevinlot.gitkree.desktop");
        let expected = format!("StartupWMClass={}", APP_ID.0);
        assert!(entry.lines().any(|line| return line == expected));
    }
}
