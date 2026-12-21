//! The dialog that is open over the window, and the menu of a branch that opens it.

use std::path::Path;

use eframe::egui;
use git2::Oid;
use gitkree_core::git::RepoSnapshot;

use crate::rebase_dialog::{self, RebaseDialog};
use crate::settings_dialog::{self, Field, SettingsDialog};
use crate::worker::Request;

pub(crate) enum Dialog {
    Rebase(RebaseDialog),
    Setting(SettingsDialog),
}

impl Dialog {
    pub(crate) fn new(project: &Path, snap: &RepoSnapshot, topic: Topic) -> Self {
        match topic {
            Topic::Rebase(branch) => {
                return Self::Rebase(RebaseDialog::new(project, snap, branch));
            }
            Topic::Setting(field) => {
                return Self::Setting(SettingsDialog::new(project, snap, field));
            }
        }
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Outcome {
        match self {
            Self::Rebase(dialog) => return show_rebase(dialog, ctx),
            Self::Setting(dialog) => return show_setting(dialog, ctx),
        }
    }
}

/// What the app does after a frame of the dialog.
#[derive(Default)]
pub(crate) struct Outcome {
    pub closes: bool,
    /// A request for the worker.
    pub request: Option<Request>,
}

/// What a dialog is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    /// The rebase of a local branch: its short name.
    Rebase(String),
    Setting(Field),
}

/// The menu of a local branch. It gives the dialog that the user wants.
pub(crate) fn branch_menu(ui: &mut egui::Ui, branch: &str) -> Option<Topic> {
    let mut topic = None;
    if ui.button("Rebase onto…").clicked() {
        topic = Some(Topic::Rebase(branch.to_owned()));
        ui.close();
    }
    if ui.button("Rename…").clicked() {
        topic = Some(Topic::Setting(Field::Rename(branch.to_owned())));
        ui.close();
    }
    if ui.button("Set upstream…").clicked() {
        topic = Some(Topic::Setting(Field::Upstream(branch.to_owned())));
        ui.close();
    }
    return topic;
}

/// The menu of a commit. It gives the dialog that the user wants.
pub(crate) fn commit_menu(ui: &mut egui::Ui, at: Oid) -> Option<Topic> {
    if ui.button("Create branch…").clicked() {
        ui.close();
        return Some(Topic::Setting(Field::Create(at)));
    }
    return None;
}

fn show_rebase(dialog: &mut RebaseDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let project = dialog.project().to_path_buf();
    match answer {
        rebase_dialog::Answer::Close => {
            return Outcome {
                closes: true,
                request: None,
            };
        }
        rebase_dialog::Answer::Plan(onto) => {
            let branch = dialog.branch().to_owned();
            return Outcome {
                closes: false,
                request: Some(Request::PlanRebase(project, branch, onto)),
            };
        }
        rebase_dialog::Answer::Run(plan) => {
            return Outcome {
                closes: true,
                request: Some(Request::Rebase(project, plan)),
            };
        }
    }
}

fn show_setting(dialog: &mut SettingsDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let project = dialog.project().to_path_buf();
    let request = match answer {
        settings_dialog::Answer::Close => None,
        settings_dialog::Answer::Write(change) => Some(Request::Set(project, change)),
    };
    return Outcome {
        closes: true,
        request,
    };
}
