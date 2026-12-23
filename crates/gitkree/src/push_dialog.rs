//! The confirmation of a force push: it tells the commits that the remote loses. It writes nothing: the worker
//! does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    RichText,
};
use gitkree_core::git;
use gitkree_core::names::BranchName;
use gitkree_core::push::{
    ForcePlan,
    Refusal,
};

use crate::button;
use crate::rebase_dialog::commits_text;
use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Read what the push replaces.
    Plan,
    /// Do the push of the plan.
    Run(ForcePlan),
}

pub(crate) struct PushDialog {
    branch: BranchName,
    /// The first frame asks for the plan.
    is_new: bool,
    /// What the push replaces, or why it is refused.
    plan: Option<Result<ForcePlan, Refusal>>,
    project: PathBuf,
}

impl PushDialog {
    pub(crate) const fn branch(&self) -> &BranchName {
        return &self.branch;
    }

    pub(crate) fn new(project: &Path, branch: BranchName) -> Self {
        return Self {
            branch,
            is_new: true,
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
        plan: Result<ForcePlan, Refusal>,
    ) {
        if self.project == project && self.branch == *branch {
            self.plan = Some(plan);
        }
    }

    /// Shows the dialog over the window. Esc closes it.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "push").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    /// The push needs a click: Enter does not start it.
    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        theme::title(ui, format!("Force push {}", self.branch));
        self.summary(ui);
        let plan = self
            .plan
            .as_ref()
            .and_then(|plan| return plan.as_ref().ok());
        let mut answer = self.is_new.then_some(Answer::Plan);
        self.is_new = false;
        theme::end_buttons(ui, |line| {
            let push = line.add_enabled(plan.is_some(), button::normal("Force push"));
            if push.clicked() {
                answer = plan.cloned().map(Answer::Run);
            }
            if line.add(button::normal("Cancel")).clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// Tells what the push replaces, or why it is refused.
    fn summary(&self, ui: &mut egui::Ui) {
        match &self.plan {
            None => {
                ui.label(RichText::new("Reading the commits…").weak());
            }
            Some(Err(refusal)) => {
                let color = ui.visuals().error_fg_color;
                ui.label(RichText::new(refusal.to_string()).color(color));
            }
            Some(Ok(plan)) => {
                ui.label(plan_text(plan));
                ui.label(RichText::new(safety_text(plan)).weak());
            }
        }
    }
}

/// What the push replaces.
fn plan_text(plan: &ForcePlan) -> String {
    return format!(
        "{}/{} loses {} and gets {}. A person who already has the old commits must reset the branch.",
        plan.remote,
        plan.branch,
        commits_text(plan.lost),
        commits_text(plan.commits)
    );
}

/// Why no unknown commit is lost.
fn safety_text(plan: &ForcePlan) -> String {
    return format!(
        "The server refuses the push when its last commit is not {} any more (--force-with-lease).",
        git::short_id(plan.old)
    );
}

#[cfg(test)]
mod tests {
    use git2::Oid;

    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        remote_name,
    };

    fn plan() -> ForcePlan {
        return ForcePlan {
            branch: branch_name("feature"),
            commits: 3,
            lost: 1,
            old: Oid::from_bytes(&[1; 20]).unwrap(),
            remote: remote_name("fork"),
            tip: Oid::from_bytes(&[2; 20]).unwrap(),
        };
    }

    #[test]
    fn plan_text_gives_the_two_counts() {
        assert_eq!(
            plan_text(&plan()),
            "fork/feature loses 1 commit and gets 3 commits. A person who already has the old \
             commits must reset the branch."
        );
    }

    #[test]
    fn the_first_frame_asks_for_the_plan_and_enter_does_not_push() {
        let project = Path::new("/project");
        let mut shown = PushDialog::new(project, branch_name("feature"));
        let ctx = theme::tests::context();
        let frame = |dialog: &mut PushDialog| {
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    modifiers: egui::Modifiers::NONE,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                }],
                ..Default::default()
            };
            let mut answer = None;
            let mut output = ctx.run_ui(input, |ui| answer = dialog.show(ui.ctx()));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return answer;
        };
        assert_eq!(frame(&mut shown), Some(Answer::Plan));
        shown.receive(project, &branch_name("other"), Ok(plan()));
        assert!(shown.plan.is_none(), "the plan of an other branch");
        shown.receive(project, &branch_name("feature"), Ok(plan()));
        assert_eq!(frame(&mut shown), None);
        assert_eq!(frame(&mut shown), None);
    }
}
