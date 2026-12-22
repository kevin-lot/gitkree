//! The confirmation of the deletion of a branch of `origin`: the user types its name. It writes nothing: the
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
use gitkree_core::delete_origin::{
    Plan,
    Refusal,
};

use crate::rebase_dialog::commits_text;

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

pub(crate) struct DeleteOriginDialog {
    /// The short name of the branch, without `origin/`.
    branch: String,
    /// The first frame asks for the plan, and gives the focus to the text field.
    is_new: bool,
    /// What the deletion loses, or why it is refused.
    plan: Option<Result<Plan, Refusal>>,
    project: PathBuf,
    /// The name that the user types to confirm.
    typed: String,
}

impl DeleteOriginDialog {
    pub(crate) fn branch(&self) -> &str {
        return &self.branch;
    }

    pub(crate) fn new(project: &Path, branch: String) -> Self {
        return Self {
            branch,
            is_new: true,
            plan: None,
            project: project.to_path_buf(),
            typed: String::new(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Keeps the plan, when it is the one of this dialog.
    pub(crate) fn receive(&mut self, project: &Path, branch: &str, plan: Result<Plan, Refusal>) {
        if self.project == project && self.branch == branch {
            self.plan = Some(plan);
        }
    }

    /// Shows the dialog over the window. Esc closes it.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = egui::Modal::new(egui::Id::unique("delete_origin"))
            .show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    /// The plan, when the user typed the name of the branch.
    fn confirmed(&self) -> Option<&Plan> {
        return self
            .plan
            .as_ref()
            .and_then(|plan| return plan.as_ref().ok())
            .filter(|_| return self.typed.trim() == self.branch);
    }

    /// The deletion needs a click: Enter does not start it.
    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        ui.heading(format!("Delete {} on origin", self.branch));
        self.summary(ui);
        ui.label(format!("Type {} to confirm", self.branch));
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
        ui.horizontal(|line| {
            let text = RichText::new("Delete on origin").color(line.visuals().error_fg_color);
            let delete = line.add_enabled(confirmed.is_some(), egui::Button::new(text));
            if delete.clicked() {
                answer = confirmed.cloned().map(Answer::Run);
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// Tells what the deletion loses, or why it is refused.
    fn summary(&self, ui: &mut egui::Ui) {
        match &self.plan {
            None => {
                ui.label(RichText::new("Fetching origin…").weak());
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

/// The commits that `origin` loses, and the local branch that keeps them.
fn loss_text(plan: &Plan) -> String {
    if plan.lost == 0 {
        return "No commit is lost: the other branches of origin have all of them.".to_owned();
    }
    let lost = format!(
        "origin loses {} that no other branch of origin has.",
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

    #[test]
    fn loss_text_tells_who_keeps_the_commits() {
        let mut shown = plan();
        assert_eq!(
            loss_text(&shown),
            "origin loses 2 commits that no other branch of origin has. No local branch keeps them."
        );
        shown.keeper = Some("feature".to_owned());
        assert_eq!(
            loss_text(&shown),
            "origin loses 2 commits that no other branch of origin has. Your local branch feature \
             keeps them."
        );
        shown.lost = 0;
        assert_eq!(
            loss_text(&shown),
            "No commit is lost: the other branches of origin have all of them."
        );
    }

    fn plan() -> Plan {
        return Plan {
            branch: "feature".to_owned(),
            keeper: None,
            lost: 2,
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
    }

    #[test]
    fn the_name_and_the_plan_are_necessary_to_confirm() {
        let project = Path::new("/project");
        let mut shown = DeleteOriginDialog::new(project, "feature".to_owned());
        "feature".clone_into(&mut shown.typed);
        assert_eq!(shown.confirmed(), None, "no plan");
        shown.receive(project, "other", Ok(plan()));
        assert_eq!(shown.confirmed(), None, "the plan of an other branch");
        shown.receive(project, "feature", Err(Refusal::MainBranch));
        assert_eq!(shown.confirmed(), None, "a refusal");
        shown.receive(project, "feature", Ok(plan()));
        assert_eq!(shown.confirmed(), Some(&plan()));
        for typed in ["", "feat", "Feature", "origin/feature"] {
            typed.clone_into(&mut shown.typed);
            assert_eq!(shown.confirmed(), None, "{typed}");
        }
    }

    #[test]
    fn typing_goes_to_the_field_and_enter_does_not_delete() {
        let project = Path::new("/project");
        let mut shown = DeleteOriginDialog::new(project, "feature".to_owned());
        let ctx = egui::Context::default();
        let frame = |dialog: &mut DeleteOriginDialog, events: Vec<egui::Event>| {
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
        shown.receive(project, "feature", Ok(plan()));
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
