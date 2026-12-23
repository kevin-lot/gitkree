//! The dialog that is open over the window.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui;
use git2::Oid;
use gitkree_core::delete_remote_branch::Target;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::{
    BranchName,
    RefName,
};
use gitkree_core::{
    reset,
    rewrite,
};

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
use crate::rewrite_dialog::{
    self,
    RewriteDialog,
};
use crate::settings_dialog::{
    self,
    Field,
    SettingsDialog,
};
use crate::tag_dialog::{
    self,
    TagDialog,
};
use crate::theme;
use crate::worker::Request;
use crate::worktree_dialog::{
    self,
    Place,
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
    Rewrite(RewriteDialog),
    Setting(SettingsDialog),
    Tag(TagDialog),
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
            Topic::NewWorktree(place) => {
                let pattern = options.worktrees_pattern();
                return Self::Worktree(WorktreeDialog::new(project, place, pattern));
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
            Topic::Rewrite(order) => {
                return Self::Rewrite(RewriteDialog::new(project, snap, order));
            }
            Topic::Setting(field) => {
                return Self::Setting(SettingsDialog::new(project, snap, field));
            }
            Topic::Tag(at) => return Self::Tag(TagDialog::new(project, snap, at)),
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
            Self::Rewrite(dialog) => return show_rewrite(dialog, ctx),
            Self::Setting(dialog) => return show_setting(dialog, ctx),
            Self::Tag(dialog) => return show_tag(dialog, ctx),
            Self::Worktree(dialog) => return show_worktree(dialog, ctx),
        }
    }

    /// The theme that the user tries in the options.
    pub(crate) const fn theme(&self) -> Option<theme::Choice> {
        match self {
            Self::Delete(_)
            | Self::DeleteOnRemote(_)
            | Self::Push(_)
            | Self::Rebase(_)
            | Self::Remove(_)
            | Self::Reset(_)
            | Self::Rewrite(_)
            | Self::Setting(_)
            | Self::Tag(_)
            | Self::Worktree(_) => return None,
            Self::Options(dialog) => return Some(dialog.theme()),
        }
    }
}

/// What a dialog is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    /// The deletion of a local branch.
    DeleteBranch(BranchName),
    /// The deletion of a branch of a remote.
    DeleteOnRemote(Target),
    /// The force push of a local branch.
    ForcePush(BranchName),
    /// A new worktree for a branch, or for a new branch at a commit.
    NewWorktree(Place),
    /// The pull of a local branch that has commits of its own, and the full name of its upstream.
    Pull {
        branch: BranchName,
        onto: RefName,
    },
    /// The rebase of a local branch, and the full name of the other branch.
    Rebase {
        branch: BranchName,
        onto: RefName,
    },
    /// The removal of a linked worktree: its folder.
    RemoveWorktree(PathBuf),
    /// The soft reset of a local branch to a commit.
    Reset(reset::Order),
    /// A change in the history of a local branch.
    Rewrite(rewrite::Order),
    Setting(Field),
    /// A new tag at a commit.
    Tag(Oid),
}

/// What the app does after a frame of the dialog.
#[derive(Default)]
pub(crate) struct Outcome {
    pub closes: bool,
    /// Why the app refuses what the user wrote.
    pub error: Option<Refused>,
    /// The new options of the app.
    pub options: Option<Options>,
    /// A request for the worker.
    pub request: Option<Request>,
}

/// A text of a dialog that the app refuses.
pub(crate) struct Refused {
    pub project: PathBuf,
    /// The text of the notification.
    pub text: String,
}

/// Closes the dialog, and tells why the app refuses its text.
fn refused(project: &Path, text: String) -> Outcome {
    return Outcome {
        closes: true,
        error: Some(Refused {
            project: project.to_path_buf(),
            text,
        }),
        options: None,
        request: None,
    };
}

fn show_delete(dialog: &mut DeleteDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let project = dialog.project().to_path_buf();
    let branch = dialog.branch().clone();
    let (closes, request) = match answer {
        delete_dialog::Answer::Close => (true, None),
        delete_dialog::Answer::Plan => (false, Some(Request::PlanDelete(project, branch))),
        delete_dialog::Answer::Run(tip) => {
            (true, Some(Request::DeleteBranch(project, branch, tip)))
        }
    };
    return Outcome {
        closes,
        error: None,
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
        error: None,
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
        error: None,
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
            let branch = dialog.branch().clone();
            (false, Some(Request::PlanForce(project, branch)))
        }
        push_dialog::Answer::Run(plan) => (true, Some(Request::ForcePush(project, plan))),
    };
    return Outcome {
        closes,
        error: None,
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
                error: None,
                options: None,
                request: None,
            };
        }
        rebase_dialog::Answer::Plan(onto) => {
            let branch = dialog.branch().clone();
            return Outcome {
                closes: false,
                error: None,
                options: None,
                request: Some(Request::PlanRebase(project, branch, onto)),
            };
        }
        rebase_dialog::Answer::PlanPull(onto) => {
            let branch = dialog.branch().clone();
            return Outcome {
                closes: false,
                error: None,
                options: None,
                request: Some(Request::PlanPull(project, branch, onto)),
            };
        }
        rebase_dialog::Answer::Run(plan) => {
            return Outcome {
                closes: true,
                error: None,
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
        error: None,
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
        error: None,
        options: None,
        request,
    };
}

fn show_rewrite(dialog: &mut RewriteDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let request = match answer {
        rewrite_dialog::Answer::Close => None,
        rewrite_dialog::Answer::Run(order) => {
            Some(Request::Rewrite(dialog.project().to_path_buf(), order))
        }
    };
    return Outcome {
        closes: true,
        error: None,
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
        settings_dialog::Answer::Refuse(text) => return refused(dialog.project(), text),
        settings_dialog::Answer::Write(change) => Some(Request::Set(project, change)),
    };
    return Outcome {
        closes: true,
        error: None,
        options: None,
        request,
    };
}

fn show_tag(dialog: &mut TagDialog, ctx: &egui::Context) -> Outcome {
    let answer = match dialog.show(ctx) {
        None => return Outcome::default(),
        Some(answer) => answer,
    };
    let request = match answer {
        tag_dialog::Answer::Close => None,
        tag_dialog::Answer::Create(order) => {
            Some(Request::Tag(dialog.project().to_path_buf(), order))
        }
        tag_dialog::Answer::Refuse(text) => return refused(dialog.project(), text),
    };
    return Outcome {
        closes: true,
        error: None,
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
        worktree_dialog::Answer::Create(start, folder) => Some(Request::AddWorktree(
            dialog.project().to_path_buf(),
            start,
            folder,
        )),
        worktree_dialog::Answer::Refuse(text) => return refused(dialog.project(), text),
    };
    return Outcome {
        closes: true,
        error: None,
        options: None,
        request,
    };
}
