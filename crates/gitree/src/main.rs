//! Gitree: git history viewer for many projects, with a focus on worktrees.

mod app;
mod console;
mod dump;
mod graph_view;
mod icons;
mod worker;

use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use eframe::egui;
use gitree_core::git;

use crate::app::GitreeApp;

/// The number of commits of a dump.
const DUMP_COMMITS: usize = 50;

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
    // `gitree --dump <path>`: prints the loaded model, with no GUI
    let args: Vec<String> = env::args().skip(1).collect();
    let result = if args.first().map(String::as_str) == Some("--dump") {
        dump(Path::new(args.get(1).map_or(".", String::as_str)))
    } else {
        show_window(args).map_err(Into::into)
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gitree")
            .with_app_id("dev.kevin.gitree")
            .with_inner_size([1400.0, 850.0])
            .with_min_inner_size([900.0, 500.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    return eframe::run_native(
        "Gitree",
        options,
        // `gitree path1 path2…` adds these repositories at startup
        Box::new(
            move |cc| match GitreeApp::new(cc, args.iter().map(PathBuf::from)) {
                Err(error) => return Err(error.into()),
                Ok(app) => return Ok(Box::new(app)),
            },
        ),
    );
}
