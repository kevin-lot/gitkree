//! The dialog that is open over the window, and the menu of a branch that opens it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui;
use git2::Oid;
use gitkree_core::delete_remote_branch::Target;
use gitkree_core::git::{
    Item,
    LOCAL_PREFIX,
    RepoSnapshot,
};
use gitkree_core::reset::Order;

use crate::delete_dialog::{
    self,
    DeleteDialog,
};
use crate::delete_remote_branch_dialog::{
    self,
    DeleteRemoteBranchDialog,
};
use crate::options_dialog::{
    self,
    Options,
    OptionsDialog,
};
use crate::push_dialog::{
    self,
    PushDialog,
};
use crate::rebase_dialog::{
    self,
    RebaseDialog,
};
use crate::remove_dialog::{
    self,
    RemoveDialog,
};
use crate::reset_dialog::{
    self,
    ResetDialog,
};
use crate::settings_dialog::{
    self,
    Field,
    SettingsDialog,
};
use crate::worker::Request;
use crate::worktree_dialog::{
    self,
    WorktreeDialog,
};

pub(crate) enum Dialog {
    Delete(DeleteDialog),
    DeleteOnRemote(DeleteRemoteBranchDialog),
    Options(OptionsDialog),
    Push(PushDialog),
    Rebase(RebaseDialog),
    Remove(RemoveDialog),
    Reset(ResetDialog),
    Setting(SettingsDialog),
    Worktree(WorktreeDialog),
}

impl Dialog {
    /// Opens the dialog of a topic.
    pub(crate) fn open(
        project: &Path,
        snap: &RepoSnapshot,
        options: &Options,
        topic: Topic,
    ) -> Self {
        match topic {
            Topic::DeleteBranch(branch) => {
                return Self::Delete(DeleteDialog::new(project, branch));
            }
            Topic::DeleteOnRemote(target) => {
                return Self::DeleteOnRemote(DeleteRemoteBranchDialog::new(project, target));
            }
            Topic::ForcePush(branch) => return Self::Push(PushDialog::new(project, branch)),
            Topic::NewWorktree(branch) => {
                let parent = options.worktrees_of(project);
                return Self::Worktree(WorktreeDialog::new(project, branch, parent));
            }
            Topic::Pull { branch, onto } => {
                return Self::Rebase(RebaseDialog::of_pull(project, branch, onto));
            }
            Topic::Rebase { branch, onto } => {
                return Self::Rebase(RebaseDialog::new(project, branch, onto));
            }
            Topic::RemoveWorktree(folder) => {
                return Self::Remove(RemoveDialog::new(project, snap, folder));
            }
            Topic::Reset(order) => return Self::Reset(ResetDialog::new(project, snap, order)),
            Topic::Setting(field) => {
                return Self::Setting(SettingsDialog::new(project, snap, field));
            }
        }
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Outcome {
        match self {
            Self::Delete(dialog) => return show_delete(dialog, ctx),
            Self::DeleteOnRemote(dialog) => return show_delete_on_remote(dialog, ctx),
            Self::Options(dialog) => return show_options(dialog, ctx),
            Self::Push(dialog) => return show_push(dialog, ctx),
            Self::Rebase(dialog) => return show_rebase(dialog, ctx),
            Self::Remove(dialog) => return show_remove(dialog, ctx),
            Self::Reset(dialog) => return show_reset(dialog, ctx),
            Self::Setting(dialog) => return show_setting(dialog, ctx),
            Self::Worktree(dialog) => return show_worktree(dialog, ctx),
        }
    }
}

/// What the app does after a frame of the dialog.
#[derive(Default)]
pub(crate) struct Outcome {
    pub closes: bool,
    /// The new options of the app.
    pub options: Option<Options>,
    /// A request for the worker.
    pub request: Option<Request>,
}

/// What a dialog is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    /// The deletion of a local branch: its short name.
    DeleteBranch(String),
    /// The deletion of a branch of a remote.
    DeleteOnRemote(Target),
    /// The force push of a local branch: its short name.
    ForcePush(String),
    /// A new worktree for a branch: its full name.
    NewWorktree(String),
    /// The pull of a local branch that has commits of its own: its short name, and the full name of its
    /// upstream.
    Pull {
        branch: String,
        onto: String,
    },
    /// The rebase of a local branch: its short name, and the full name of the other branch.
    Rebase {
        branch: String,
        onto: String,
    },
    /// The removal of a linked worktree: its folder.
    RemoveWorktree(PathBuf),
    /// The soft reset of a local branch to a commit.
    Reset(Order),
    Setting(Field),
}

/// The menu of a local branch: the actions that no drag and drop does. It gives the dialog that the user wants.
pub(crate) fn branch_menu(ui: &mut egui::Ui, branch: &str) -> Option<Topic> {
    let mut topic = None;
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

/// The menu of a commit: a new branch, or the reset of a local branch of `items` to it. It gives the
/// dialog that the user wants.
pub(crate) fn commit_menu(ui: &mut egui::Ui, at: Oid, items: &[Item]) -> Option<Topic> {
    let create = ui.button("Create branch…").clicked();
    if create {
        ui.close();
    }
    let reset = ui
        .menu_button("Reset branch to here", |branches| {
            return reset_menu(branches, at, items);
        })
        .inner
        .flatten();
    return create
        .then_some(Topic::Setting(Field::Create(at, None)))
        .or(reset);
}

/// The local branches that can move to the commit `at`: the ones that are not on it.
fn reset_menu(ui: &mut egui::Ui, at: Oid, items: &[Item]) -> Option<Topic> {
    let mut topic = None;
    let movable = items
        .iter()
        .filter(|item| return item.tip != at)
        .filter_map(|item| {
            return item
                .key
                .strip_prefix(LOCAL_PREFIX)
                .map(|branch| return (branch, item.tip));
        });
    for (branch, tip) in movable {
        if ui.button(format!("{branch}…")).clicked() {
            ui.close();
            topic = Some(Topic::Reset(Order {
                branch: branch.to_owned(),
                target: at,
                tip,
            }));
        }
    }
    return topic;
}

fn show_delete(dialog: &mut DeleteDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let project = dialog.project().to_path_buf();
    let branch = dialog.branch().to_owned();
    let (closes, request) = match answer {
        delete_dialog::Answer::Close => (true, None),
        delete_dialog::Answer::Plan => (false, Some(Request::PlanDelete(project, branch))),
        delete_dialog::Answer::Run(tip) => {
            (true, Some(Request::DeleteBranch(project, branch, tip)))
        }
    };
    return Outcome {
        closes,
        options: None,
        request,
    };
}

fn show_delete_on_remote(dialog: &mut DeleteRemoteBranchDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let project = dialog.project().to_path_buf();
    let (closes, request) = match answer {
        delete_remote_branch_dialog::Answer::Close => (true, None),
        delete_remote_branch_dialog::Answer::Plan => {
            let target = dialog.target().clone();
            (false, Some(Request::PlanDeleteOnRemote(project, target)))
        }
        delete_remote_branch_dialog::Answer::Run(plan) => {
            (true, Some(Request::DeleteOnRemote(project, plan)))
        }
    };
    return Outcome {
        closes,
        options: None,
        request,
    };
}

fn show_options(dialog: &mut OptionsDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let options = match answer {
        options_dialog::Answer::Close => None,
        options_dialog::Answer::Save(options) => Some(options),
    };
    return Outcome {
        closes: true,
        options,
        request: None,
    };
}

fn show_push(dialog: &mut PushDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let project = dialog.project().to_path_buf();
    let (closes, request) = match answer {
        push_dialog::Answer::Close => (true, None),
        push_dialog::Answer::Plan => {
            let branch = dialog.branch().to_owned();
            (false, Some(Request::PlanForce(project, branch)))
        }
        push_dialog::Answer::Run(plan) => (true, Some(Request::ForcePush(project, plan))),
    };
    return Outcome {
        closes,
        options: None,
        request,
    };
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
                options: None,
                request: None,
            };
        }
        rebase_dialog::Answer::Plan(onto) => {
            let branch = dialog.branch().to_owned();
            return Outcome {
                closes: false,
                options: None,
                request: Some(Request::PlanRebase(project, branch, onto)),
            };
        }
        rebase_dialog::Answer::PlanPull(onto) => {
            let branch = dialog.branch().to_owned();
            return Outcome {
                closes: false,
                options: None,
                request: Some(Request::PlanPull(project, branch, onto)),
            };
        }
        rebase_dialog::Answer::Run(plan) => {
            return Outcome {
                closes: true,
                options: None,
                request: Some(Request::Rebase(project, plan)),
            };
        }
    }
}

fn show_remove(dialog: &mut RemoveDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let request = match answer {
        remove_dialog::Answer::Close => None,
        remove_dialog::Answer::Run(folder) => Some(Request::RemoveWorktree(
            dialog.project().to_path_buf(),
            folder,
        )),
    };
    return Outcome {
        closes: true,
        options: None,
        request,
    };
}

fn show_reset(dialog: &mut ResetDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let request = match answer {
        reset_dialog::Answer::Close => None,
        reset_dialog::Answer::Run(order) => {
            Some(Request::Reset(dialog.project().to_path_buf(), order))
        }
    };
    return Outcome {
        closes: true,
        options: None,
        request,
    };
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
        options: None,
        request,
    };
}

fn show_worktree(dialog: &mut WorktreeDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let request = match answer {
        worktree_dialog::Answer::Close => None,
        worktree_dialog::Answer::Create(folder) => Some(Request::AddWorktree(
            dialog.project().to_path_buf(),
            dialog.branch().to_owned(),
            folder,
        )),
    };
    return Outcome {
        closes: true,
        options: None,
        request,
    };
}
