//! The confirmation of the deletion of a branch of a remote: the user types its name. It writes nothing: the
//! worker does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    RichText,
    TextEdit,
};
use gitkree_core::delete_remote_branch::{
    Plan,
    Refusal,
    Target,
};

use crate::button;
use crate::rebase_dialog::commits_text;
use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Fetch, then read what the deletion loses.
    Plan,
    /// Do the deletion of the plan.
    Run(Plan),
}

pub(crate) struct DeleteRemoteBranchDialog {
    /// The first frame asks for the plan, and gives the focus to the text field.
    is_new: bool,
    /// What the deletion loses, or why it is refused.
    plan: Option<Result<Plan, Refusal>>,
    project: PathBuf,
    target: Target,
    /// The name that the user types to confirm.
    typed: String,
}

impl DeleteRemoteBranchDialog {
    pub(crate) fn new(project: &Path, target: Target) -> Self {
        return Self {
            is_new: true,
            plan: None,
            project: project.to_path_buf(),
            target,
            typed: String::new(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Keeps the plan, when it is the one of this dialog.
    pub(crate) fn receive(&mut self, project: &Path, target: &Target, plan: Result<Plan, Refusal>) {
        if self.project == project && self.target == *target {
            self.plan = Some(plan);
        }
    }

    /// Shows the dialog over the window. Esc closes it.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal =
            theme::modal(ctx, "delete_remote_branch").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    pub(crate) const fn target(&self) -> &Target {
        return &self.target;
    }

    /// The plan, when the user typed the name of the branch.
    fn confirmed(&self) -> Option<&Plan> {
        return self
            .plan
            .as_ref()
            .and_then(|plan| return plan.as_ref().ok())
            .filter(|_| return self.typed.trim() == self.target.branch.as_str());
    }

    /// The deletion needs a click: Enter does not start it.
    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        theme::title(
            ui,
            format!("Delete {} on {}", self.target.branch, self.target.remote),
        );
        self.summary(ui);
        ui.label(format!("Type {} to confirm", self.target.branch));
        // Its own id: the lines above change with the plan, and the field must keep the focus
        let field = ui.add(
            TextEdit::singleline(&mut self.typed)
                .id_salt("typed")
                .desired_width(f32::INFINITY),
        );
        let mut answer = self.is_new.then_some(Answer::Plan);
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        let confirmed = self.confirmed();
        theme::end_buttons(ui, |line| {
            let text = RichText::new(format!("Delete on {}", self.target.remote))
                .color(line.visuals().error_fg_color);
            let delete = line.add_enabled(confirmed.is_some(), button::normal(text));
            if delete.clicked() {
                answer = confirmed.cloned().map(Answer::Run);
            }
            if line.add(button::normal("Cancel")).clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// Tells what the deletion loses, or why it is refused.
    fn summary(&self, ui: &mut egui::Ui) {
        match &self.plan {
            None => {
                ui.label(RichText::new(format!("Fetching {}…", self.target.remote)).weak());
            }
            Some(Err(refusal)) => {
                let color = ui.visuals().error_fg_color;
                ui.label(RichText::new(refusal.to_string()).color(color));
            }
            Some(Ok(plan)) => {
                ui.label("The branch goes away for the whole team. Its open pull request closes.");
                ui.label(loss_text(plan));
            }
        }
    }
}

/// The commits that the remote loses, and the local branch that keeps them.
fn loss_text(plan: &Plan) -> String {
    let remote = &plan.target.remote;
    if plan.lost == 0 {
        return format!("No commit is lost: the other branches of {remote} have all of them.");
    }
    let lost = format!(
        "{remote} loses {} that no other branch of {remote} has.",
        commits_text(plan.lost)
    );
    return plan.keeper.as_ref().map_or_else(
        || return format!("{lost} No local branch keeps them."),
        |keeper| return format!("{lost} Your local branch {keeper} keeps them."),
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

    #[test]
    fn loss_text_tells_who_keeps_the_commits() {
        let mut shown = plan();
        assert_eq!(
            loss_text(&shown),
            "fork loses 2 commits that no other branch of fork has. No local branch keeps them."
        );
        shown.keeper = Some(branch_name("feature"));
        assert_eq!(
            loss_text(&shown),
            "fork loses 2 commits that no other branch of fork has. Your local branch feature \
             keeps them."
        );
        shown.lost = 0;
        assert_eq!(
            loss_text(&shown),
            "No commit is lost: the other branches of fork have all of them."
        );
    }

    fn plan() -> Plan {
        return Plan {
            keeper: None,
            lost: 2,
            target: target("feature"),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
    }

    fn target(branch: &str) -> Target {
        return Target {
            branch: branch_name(branch),
            remote: remote_name("fork"),
        };
    }

    #[test]
    fn the_name_and_the_plan_are_necessary_to_confirm() {
        let project = Path::new("/project");
        let mut shown = DeleteRemoteBranchDialog::new(project, target("feature"));
        "feature".clone_into(&mut shown.typed);
        assert_eq!(shown.confirmed(), None, "no plan");
        shown.receive(project, &target("other"), Ok(plan()));
        assert_eq!(shown.confirmed(), None, "the plan of an other branch");
        shown.receive(project, &target("feature"), Err(Refusal::MainBranch));
        assert_eq!(shown.confirmed(), None, "a refusal");
        shown.receive(project, &target("feature"), Ok(plan()));
        assert_eq!(shown.confirmed(), Some(&plan()));
        for typed in ["", "feat", "Feature", "origin/feature"] {
            typed.clone_into(&mut shown.typed);
            assert_eq!(shown.confirmed(), None, "{typed}");
        }
    }

    #[test]
    fn typing_goes_to_the_field_and_enter_does_not_delete() {
        let project = Path::new("/project");
        let mut shown = DeleteRemoteBranchDialog::new(project, target("feature"));
        let ctx = theme::tests::context();
        let frame = |dialog: &mut DeleteRemoteBranchDialog, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut answer = None;
            let mut output = ctx.run_ui(input, |ui| answer = dialog.show(ui.ctx()));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return answer;
        };
        assert_eq!(frame(&mut shown, Vec::new()), Some(Answer::Plan));
        shown.receive(project, &target("feature"), Ok(plan()));
        frame(&mut shown, vec![egui::Event::Text("feature".to_owned())]);
        assert_eq!(shown.typed, "feature", "the field has the focus");
        let enter = egui::Event::Key {
            key: egui::Key::Enter,
            modifiers: egui::Modifiers::NONE,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        assert_eq!(frame(&mut shown, vec![enter]), None);
        assert_eq!(frame(&mut shown, Vec::new()), None);
    }
}
