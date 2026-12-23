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

#[cfg(test)]
mod tests {
    use eframe::egui::Key;
    use egui_kittest::Harness;
    use gitkree_core::checkout::Start;
    use gitkree_core::delete::Unmerged;
    use gitkree_core::push::ForcePlan;
    use gitkree_core::rebase::Plan;
    use gitkree_core::rewrite::Edit;
    use gitkree_core::settings::Change;
    use gitkree_core::{
        delete_remote_branch,
        tag,
    };

    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        oid,
        ref_name,
        remote_name,
        snapshot,
        tag_name,
    };
    use crate::options_dialog::Example;
    use crate::screen::{
        Screen as _,
        Tested,
        WINDOW,
        show,
    };

    const PROJECT: &str = "/wt/shop";

    /// What the app does after a frame.
    #[derive(Debug, PartialEq)]
    enum Answer {
        Ask(Request),
        Close,
        Refuse { project: PathBuf, text: String },
        Run(Request),
        Save(Options),
    }

    #[test]
    fn a_name_that_is_not_valid_closes_the_dialog_with_the_reason() {
        let cases = [
            (
                Topic::NewWorktree(Place::Commit(oid(4))),
                "No worktree: a b is not a valid name for a branch",
            ),
            (
                Topic::Setting(Field::Create(oid(4), None)),
                "\"a b\" is not a valid branch name",
            ),
            (
                Topic::Tag(oid(4)),
                "Tag a b: a b is not a valid name for a tag",
            ),
        ];
        for (topic, reason) in cases {
            let mut window = window(topic);
            write(&mut window, "a b");
            window.press(Key::Enter);
            let refused = Answer::Refuse {
                project: project(),
                text: reason.to_owned(),
            };
            assert_eq!(window.state_mut().answers(), [refused]);
        }
    }

    fn ask(topic: &Topic) -> Option<Answer> {
        let request = match topic {
            Topic::DeleteBranch(branch) => Request::PlanDelete(project(), branch.clone()),
            Topic::DeleteOnRemote(target) => Request::PlanDeleteOnRemote(project(), target.clone()),
            Topic::ForcePush(branch) => Request::PlanForce(project(), branch.clone()),
            Topic::NewWorktree(_)
            | Topic::RemoveWorktree(_)
            | Topic::Reset(_)
            | Topic::Rewrite(_)
            | Topic::Setting(_)
            | Topic::Tag(_) => return None,
            Topic::Pull { branch, onto } => {
                Request::PlanPull(project(), branch.clone(), onto.clone())
            }
            Topic::Rebase { branch, onto } => {
                Request::PlanRebase(project(), branch.clone(), onto.clone())
            }
        };
        return Some(Answer::Ask(request));
    }

    #[test]
    fn enter_confirms_only_what_a_frame_showed() {
        let folder = PathBuf::from("/wt/shop-cart");
        let order = reset_order();
        let cases = [
            (
                Topic::DeleteBranch(branch_name("shop-cart")),
                Request::DeleteBranch(project(), branch_name("shop-cart"), oid(4)),
            ),
            (
                Topic::RemoveWorktree(folder.clone()),
                Request::RemoveWorktree(project(), folder),
            ),
            (
                Topic::Reset(order.clone()),
                Request::Reset(project(), order),
            ),
        ];
        for (topic, request) in cases {
            let asked = ask(&topic);
            let mut dialog = open(topic);
            receive_plan(&mut dialog);
            // The dialog opens in a frame that has an Enter
            let mut window = show(WINDOW, (false, dialog), |ui, (is_open, shown)| {
                return is_open.then(|| return frame(shown, ui)).flatten();
            });
            window.state_mut().data.0 = true;
            window.key_down(Key::Enter);
            window.step();
            assert_eq!(window.state_mut().answers(), Vec::from_iter(asked));
            window.key_down(Key::Enter);
            window.step();
            assert_eq!(window.state_mut().answers(), [Answer::Run(request)]);
        }
    }

    #[test]
    fn enter_in_the_field_confirms_only_a_text() {
        let at = oid(4);
        let cases = [
            (
                Topic::NewWorktree(Place::Commit(at)),
                Request::AddWorktree(
                    project(),
                    Start::Commit {
                        at,
                        name: branch_name("v1"),
                    },
                    PathBuf::from("/wt/.worktrees/shop/v1"),
                ),
            ),
            (
                Topic::Setting(Field::Create(at, None)),
                Request::Set(
                    project(),
                    Change::Create {
                        at,
                        name: branch_name("v1"),
                    },
                ),
            ),
            (
                Topic::Tag(at),
                Request::Tag(
                    project(),
                    tag::Order {
                        at,
                        name: tag_name("v1"),
                        remote: None,
                    },
                ),
            ),
        ];
        for (topic, request) in cases {
            let mut window = window(topic);
            window.press(Key::Enter);
            assert_eq!(window.state_mut().answers(), [], "no text");
            write(&mut window, "v1");
            window.press(Key::Enter);
            let answers = window.state_mut().answers();
            assert_eq!(answers, [Answer::Run(request)], "the field kept the focus");
        }
    }

    #[test]
    fn esc_and_cancel_close_each_dialog() {
        let topics = [
            Topic::DeleteBranch(branch_name("shop-cart")),
            Topic::DeleteOnRemote(target()),
            Topic::ForcePush(branch_name("shop-cart")),
            Topic::NewWorktree(Place::Commit(oid(4))),
            Topic::Pull {
                branch: branch_name("shop-cart"),
                onto: ref_name("refs/remotes/origin/shop-cart"),
            },
            Topic::Rebase {
                branch: branch_name("shop-cart"),
                onto: ref_name("refs/heads/shop"),
            },
            Topic::RemoveWorktree(PathBuf::from("/wt/shop-cart")),
            Topic::Reset(reset_order()),
            Topic::Rewrite(rewrite_order()),
            Topic::Setting(Field::Origin),
            Topic::Tag(oid(4)),
        ];
        let dialogs = || {
            let options = OptionsDialog::new(&Options::default(), Example::default());
            return topics
                .iter()
                .map(|topic| return (ask(topic), open(topic.clone())))
                .chain([(None, Dialog::Options(options))]);
        };
        for (asked, dialog) in dialogs() {
            let mut window = show(WINDOW, dialog, |ui, shown| return frame(shown, ui));
            window.run_steps(2);
            let answers = window.state_mut().answers();
            assert_eq!(answers, Vec::from_iter(asked), "one time");
            window.press(Key::Escape);
            assert_eq!(window.state_mut().answers(), [Answer::Close]);
        }
        for (_, dialog) in dialogs() {
            let mut window = show(WINDOW, dialog, |ui, shown| return frame(shown, ui));
            window.state_mut().answers();
            window.click_text("Cancel");
            assert_eq!(window.state_mut().answers(), [Answer::Close]);
        }
    }

    /// Shows a frame of the dialog.
    fn frame(dialog: &mut Dialog, ui: &egui::Ui) -> Option<Answer> {
        let outcome = dialog.show(ui.ctx());
        match (outcome.request, outcome.options, outcome.error) {
            (Some(request), ..) if outcome.closes => return Some(Answer::Run(request)),
            (Some(request), ..) => return Some(Answer::Ask(request)),
            (None, Some(options), _) => return Some(Answer::Save(options)),
            (None, None, Some(Refused { project, text })) => {
                return Some(Answer::Refuse { project, text });
            }
            (None, None, None) => return outcome.closes.then_some(Answer::Close),
        }
    }

    fn open(topic: Topic) -> Dialog {
        return Dialog::open(&project(), &snapshot(), &Options::default(), topic);
    }

    #[test]
    fn options_are_saved_with_enter() {
        let dialog = OptionsDialog::new(&Options::default(), Example::default());
        let opened = Dialog::Options(dialog);
        let mut window = show(WINDOW, opened, |ui, shown| return frame(shown, ui));
        window.press(Key::Enter);
        let saved = Answer::Save(Options::default());
        assert_eq!(window.state_mut().answers(), [saved]);
    }

    fn project() -> PathBuf {
        return PathBuf::from(PROJECT);
    }

    fn push_plan() -> ForcePlan {
        return ForcePlan {
            branch: branch_name("shop-cart"),
            commits: 1,
            lost: 1,
            old: oid(3),
            remote: remote_name("origin"),
            tip: oid(4),
        };
    }

    fn rebase_plan() -> Plan {
        return Plan {
            branch: branch_name("shop-cart"),
            onto: ref_name("refs/heads/shop"),
            onto_tip: oid(6),
            pushed: 0,
            skipped: Vec::new(),
            tip: oid(4),
            written: vec!["cart".to_owned()],
        };
    }

    /// Gives its plan to a dialog that waits for one.
    fn receive_plan(dialog: &mut Dialog) {
        let (shop, cart) = (project(), branch_name("shop-cart"));
        match dialog {
            Dialog::Delete(shown) => {
                let unmerged = Unmerged {
                    count: 1,
                    is_in_main: false,
                    main: "main".to_owned(),
                    skipped: Vec::new(),
                    tip: oid(4),
                };
                shown.receive(&shop, &cart, Ok(unmerged));
            }
            Dialog::DeleteOnRemote(shown) => shown.receive(&shop, &target(), Ok(remote_plan())),
            Dialog::Options(_)
            | Dialog::Remove(_)
            | Dialog::Reset(_)
            | Dialog::Rewrite(_)
            | Dialog::Setting(_)
            | Dialog::Tag(_)
            | Dialog::Worktree(_) => {}
            Dialog::Push(shown) => shown.receive(&shop, &cart, Ok(push_plan())),
            Dialog::Rebase(shown) => {
                let onto = ref_name("refs/heads/shop");
                shown.receive(&shop, &cart, &onto, Ok(rebase_plan()));
            }
        }
    }

    fn remote_plan() -> delete_remote_branch::Plan {
        return delete_remote_branch::Plan {
            keeper: None,
            lost: 1,
            target: target(),
            tip: oid(4),
        };
    }

    fn reset_order() -> reset::Order {
        return reset::Order {
            branch: branch_name("shop-cart"),
            target: oid(2),
            tip: oid(4),
        };
    }

    fn rewrite_order() -> rewrite::Order {
        return rewrite::Order {
            branch: branch_name("shop-cart"),
            edit: Edit::MoveUp(oid(3)),
            tip: oid(4),
        };
    }

    #[test]
    fn some_actions_need_a_click() {
        let cases = [
            (
                Topic::DeleteOnRemote(target()),
                "Delete on origin",
                Request::DeleteOnRemote(project(), remote_plan()),
            ),
            (
                Topic::ForcePush(branch_name("shop-cart")),
                "Force push",
                Request::ForcePush(project(), push_plan()),
            ),
            (
                Topic::Rebase {
                    branch: branch_name("shop-cart"),
                    onto: ref_name("refs/heads/shop"),
                },
                "Rebase",
                Request::Rebase(project(), rebase_plan()),
            ),
            (
                Topic::Rewrite(rewrite_order()),
                "Move",
                Request::Rewrite(project(), rewrite_order()),
            ),
        ];
        for (topic, main, request) in cases {
            let mut window = window(topic);
            receive_plan(&mut window.state_mut().data);
            // Only the deletion on a remote has a field
            write(&mut window, "shop-cart");
            for _ in 0..2_u8 {
                window.press(Key::Enter);
                assert_eq!(window.state_mut().answers(), [], "{main}");
            }
            window.click_text(main);
            assert_eq!(window.state_mut().answers(), [Answer::Run(request)]);
        }
    }

    fn target() -> Target {
        return Target {
            branch: branch_name("shop-cart"),
            remote: remote_name("origin"),
        };
    }

    /// The window of a dialog, after its first answer.
    fn window(topic: Topic) -> Harness<'static, Tested<Dialog, Answer>> {
        let mut window = show(WINDOW, open(topic), |ui, shown| return frame(shown, ui));
        window.state_mut().answers();
        return window;
    }

    fn write(window: &mut Harness<'_, Tested<Dialog, Answer>>, text: &str) {
        window.event(egui::Event::Text(text.to_owned()));
        window.run();
    }
}
