//! The confirmation of the deletion of a branch: it tells the commits that no other place has. It writes
//! nothing: the worker does it.

use std::mem;
use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Key,
    RichText,
};
use git2::Oid;
use gitkree_core::delete::{
    Refusal,
    Unmerged,
};
use gitkree_core::git;
use gitkree_core::names::BranchName;

use crate::button::{
    EndButtons,
    EndChoice,
};
use crate::rebase_dialog::{
    changes_places,
    commits_text,
};
use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Read the commits that the deletion loses.
    Plan,
    /// Delete the branch, when its last commit is still this one.
    Run(Oid),
}

pub(crate) struct DeleteDialog {
    branch: BranchName,
    /// The first frame asks for the plan.
    is_new: bool,
    /// A frame showed the plan: Enter confirms only what the user can read.
    is_read: bool,
    /// The commits that the deletion loses, or why it is refused.
    plan: Option<Result<Unmerged, Refusal>>,
    project: PathBuf,
}

impl DeleteDialog {
    pub(crate) const fn branch(&self) -> &BranchName {
        return &self.branch;
    }

    pub(crate) fn new(project: &Path, branch: BranchName) -> Self {
        return Self {
            branch,
            is_new: true,
            is_read: false,
            plan: None,
            project: project.to_path_buf(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Keeps the plan, when it is the one of this dialog.
    pub(crate) fn receive(
        &mut self,
        project: &Path,
        branch: &BranchName,
        plan: Result<Unmerged, Refusal>,
    ) {
        if self.project == project && self.branch == *branch {
            self.plan = Some(plan);
        }
    }

    /// Shows the dialog over the window. Enter confirms, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "delete").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        theme::title(ui, format!("Delete {}", self.branch));
        self.summary(ui);
        let tip = self
            .plan
            .as_ref()
            .and_then(|plan| return plan.as_ref().ok())
            .map(|unmerged| return unmerged.tip);
        let is_entered = self.is_read && ui.input(|input| return input.key_pressed(Key::Enter));
        self.is_read = tip.is_some();
        let asked = mem::take(&mut self.is_new).then_some(Answer::Plan);
        let choice = EndButtons::new("Delete", tip.is_some())
            .show(ui)
            .or_else(|| return is_entered.then_some(EndChoice::Main));
        match choice {
            None => return asked,
            Some(EndChoice::Cancel) => return Some(Answer::Close),
            Some(EndChoice::Main) => return tip.map(Answer::Run),
        }
    }

    /// Tells what the deletion loses, or why it is refused.
    fn summary(&self, ui: &mut egui::Ui) {
        match &self.plan {
            None => {
                ui.label(RichText::new("Reading the commits…").weak());
            }
            Some(Err(refusal)) => {
                let color = ui.visuals().error_fg_color;
                ui.label(RichText::new(refusal.to_string()).color(color));
            }
            Some(Ok(unmerged)) => {
                ui.label(loss_text(unmerged));
                ui.label(RichText::new(undo_text(&self.branch, unmerged.tip)).weak());
            }
        }
    }
}

/// What the deletion loses: the commits that only the branch has.
fn loss_text(unmerged: &Unmerged) -> String {
    let main = &unmerged.main;
    let places = changes_places(&unmerged.skipped);
    let lost = format!(
        "{} of the branch are not in {main} or in its upstream. Only the reflog keeps them after the \
         deletion.",
        commits_text(unmerged.count)
    );
    match (unmerged.count, unmerged.skipped.len()) {
        (0, 0) => {
            return format!(
                "No commit is lost: all of them are in {main} or in the upstream of the branch."
            );
        }
        (0, _) if unmerged.is_in_main => {
            return format!("No change is lost: {main} has the ones of the branch, in {places}.");
        }
        (0, skipped) => {
            return format!(
                "No change is lost: {main} has the ones of {}, in {places}. Only the upstream of the \
                 branch has the others.",
                commits_text(skipped)
            );
        }
        (_, 0) => return lost,
        (_, skipped) => {
            return format!(
                "{lost}\n\n{main} already has the changes of {}, in {places}.",
                commits_text(skipped)
            );
        }
    }
}

/// How the user brings the branch back.
fn undo_text(branch: &BranchName, tip: Oid) -> String {
    let id = git::short_id(tip);
    return format!(
        "The notification gives its last commit, {id}: git branch {branch} {id} brings it back."
    );
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gitkree_core::squash::Skipped;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::screen::{
        Tested,
        WINDOW,
        show,
    };

    #[test]
    fn enter_confirms_only_a_plan_that_a_frame_showed() {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        let project = Path::new("/project");
        let opened = DeleteDialog::new(project, branch_name("feature"));
        let mut window = show(WINDOW, opened, |ui, dialog| return dialog.show(ui.ctx()));
        let enter = |shown: &mut Harness<'_, Tested<DeleteDialog, Answer>>| {
            shown.key_down(Key::Enter);
            shown.step();
            return shown.state_mut().answers();
        };
        assert_eq!(window.state_mut().answers(), [Answer::Plan]);
        assert_eq!(enter(&mut window), [], "one request only, and no plan");
        let (feature, other) = (branch_name("feature"), branch_name("other"));
        for (branch, plan, reason) in [
            (&other, Ok(unmerged()), "the plan of an other branch"),
            (&feature, Err(Refusal::Head), "a refusal"),
        ] {
            window.state_mut().data.receive(project, branch, plan);
            assert_eq!(enter(&mut window), [], "{reason}");
            assert_eq!(enter(&mut window), [], "{reason}");
        }
        let dialog = &mut window.state_mut().data;
        dialog.receive(project, &feature, Ok(unmerged()));
        assert_eq!(enter(&mut window), [], "the first frame with the plan");
        assert_eq!(enter(&mut window), [Answer::Run(tip)]);
    }

    #[test]
    fn loss_text_gives_the_count_and_the_main_branch() {
        assert_eq!(
            loss_text(&unmerged()),
            "2 commits of the branch are not in main or in its upstream. Only the reflog keeps them \
             after the deletion."
        );
        let mut squashed = unmerged();
        squashed.skipped = vec![Skipped {
            into: Oid::from_bytes(&[2; 20]).unwrap(),
            oid: squashed.tip,
            summary: "login form".to_owned(),
        }];
        let some = loss_text(&squashed);
        assert!(
            some.ends_with("main already has the changes of 1 commit, in 02020202."),
            "{some}"
        );
        squashed.count = 0;
        assert_eq!(
            loss_text(&squashed),
            "No change is lost: main has the ones of 1 commit, in 02020202. Only the upstream of the \
             branch has the others."
        );
        squashed.is_in_main = true;
        assert_eq!(
            loss_text(&squashed),
            "No change is lost: main has the ones of the branch, in 02020202."
        );
    }

    fn unmerged() -> Unmerged {
        return Unmerged {
            count: 2,
            is_in_main: false,
            main: "main".to_owned(),
            skipped: Vec::new(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
    }
}
