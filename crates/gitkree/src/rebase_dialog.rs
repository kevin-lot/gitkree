//! The dialog that rebases a branch onto the one of a drop: the user reads what the rebase does, then
//! confirms it. The worker calculates the plan and does the rebase.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    RichText,
};
use gitkree_core::pull::Refusal;
use gitkree_core::rebase::Plan;

use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Calculate the plan for the other branch: its full name.
    Plan(String),
    /// Fetch, then calculate the plan for the upstream: its full name.
    PlanPull(String),
    /// Do the rebase of the plan.
    Run(Plan),
}

pub(crate) struct RebaseDialog {
    branch: String,
    /// The first frame asks for the plan.
    is_new: bool,
    /// The dialog is for a pull: the plan comes after a fetch.
    is_pull: bool,
    /// The full name of the other branch.
    onto: String,
    /// The plan, or why the rebase is refused.
    plan: Option<Result<Plan, Refusal>>,
    /// The project, as the app knows it.
    project: PathBuf,
}

impl RebaseDialog {
    pub(crate) fn branch(&self) -> &str {
        return &self.branch;
    }

    pub(crate) fn new(project: &Path, branch: String, onto: String) -> Self {
        return Self {
            branch,
            is_new: true,
            is_pull: false,
            onto,
            plan: None,
            project: project.to_path_buf(),
        };
    }

    /// The dialog of the pull of a branch that has commits of its own: `onto` is its upstream.
    pub(crate) fn of_pull(project: &Path, branch: String, onto: String) -> Self {
        let mut dialog = Self::new(project, branch, onto);
        dialog.is_pull = true;
        return dialog;
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Keeps the plan, when it is the one of this dialog.
    pub(crate) fn receive(
        &mut self,
        project: &Path,
        branch: &str,
        onto: &str,
        plan: Result<Plan, Refusal>,
    ) {
        if self.project == project && self.branch == branch && self.onto == onto {
            self.plan = Some(plan);
        }
    }

    /// Shows the dialog over the window. Esc closes it.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "rebase").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    /// The buttons. The rebase needs a click: Enter does not start it.
    fn buttons(&self, ui: &mut egui::Ui) -> Option<Answer> {
        let plan = self
            .plan
            .as_ref()
            .and_then(|plan| return plan.as_ref().ok());
        let mut answer = None;
        theme::end_buttons(ui, |line| {
            let run = line.add_enabled(plan.is_some(), theme::main_button("Rebase"));
            if run.clicked() {
                answer = plan.cloned().map(Answer::Run);
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        ui.heading(format!(
            "Rebase {} onto {}",
            self.branch,
            short_name(&self.onto)
        ));
        self.summary(ui);
        let asked = self.is_new.then(|| return self.question());
        self.is_new = false;
        return self.buttons(ui).or(asked);
    }

    /// The request for the plan.
    fn question(&self) -> Answer {
        if self.is_pull {
            return Answer::PlanPull(self.onto.clone());
        }
        return Answer::Plan(self.onto.clone());
    }

    /// Tells what the rebase does, or why it is refused.
    fn summary(&self, ui: &mut egui::Ui) {
        match &self.plan {
            None => ui.label(RichText::new(waiting_text(self.is_pull)).weak()),
            Some(Err(refusal)) => {
                let color = ui.visuals().error_fg_color;
                ui.label(RichText::new(refusal.to_string()).color(color))
            }
            Some(Ok(plan)) => ui.label(plan_text(plan)),
        };
    }
}

/// The number of commits as a text.
pub(crate) fn commits_text(count: usize) -> String {
    if count == 1 {
        return "1 commit".to_owned();
    }
    return format!("{count} commits");
}

/// The warning for commits that a remote has and that the branch loses or writes again.
pub(crate) fn pushed_warning(count: usize) -> String {
    return format!(
        "Warning: {} already pushed. The next push needs git push --force-with-lease.",
        commits_text(count)
    );
}

/// The name of a branch without the start of its full name.
pub(crate) fn short_name(full: &str) -> &str {
    return full
        .strip_prefix("refs/heads/")
        .or_else(|| return full.strip_prefix("refs/remotes/"))
        .unwrap_or(full);
}

/// What the rebase of a plan does. It warns when a remote has the commits.
fn plan_text(plan: &Plan) -> String {
    let onto = short_name(&plan.onto);
    if plan.commits == 0 {
        return format!(
            "{} has no commit of its own: it moves forward to {onto}.",
            plan.branch
        );
    }
    let text = format!(
        "{} of {} will be written again after {onto}, with new ids.",
        commits_text(plan.commits),
        plan.branch
    );
    if plan.pushed == 0 {
        return text;
    }
    return format!("{text}\n\n{}", pushed_warning(plan.pushed));
}

/// What the dialog waits for.
const fn waiting_text(is_pull: bool) -> &'static str {
    if is_pull {
        return "Fetching origin…";
    }
    return "Reading the commits…";
}

#[cfg(test)]
mod tests {
    use git2::Oid;

    use super::*;

    const MAIN: &str = "refs/heads/main";

    #[test]
    fn a_plan_of_a_different_branch_is_ignored() {
        let mut shown = dialog();
        let project = Path::new("/project");
        shown.receive(project, "feature", "refs/heads/dev", Ok(plan(1, 0)));
        shown.receive(Path::new("/other"), "feature", MAIN, Ok(plan(1, 0)));
        shown.receive(project, "dev", MAIN, Ok(plan(1, 0)));
        assert!(shown.plan.is_none());
        shown.receive(project, "feature", MAIN, Ok(plan(1, 0)));
        assert!(matches!(shown.plan, Some(Ok(_))));
    }

    fn dialog() -> RebaseDialog {
        return RebaseDialog::new(Path::new("/project"), "feature".to_owned(), MAIN.to_owned());
    }

    fn plan(commits: usize, pushed: usize) -> Plan {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        return Plan {
            branch: "feature".to_owned(),
            commits,
            onto: MAIN.to_owned(),
            onto_tip: tip,
            pushed,
            tip,
        };
    }

    #[test]
    fn plan_text_warns_when_the_commits_are_pushed() {
        assert!(plan_text(&plan(0, 0)).contains("moves forward to main"));
        let local = plan_text(&plan(1, 0));
        assert!(local.starts_with("1 commit of feature"), "{local}");
        assert!(!local.contains("Warning"), "{local}");
        let pushed = plan_text(&plan(3, 2));
        assert!(
            pushed.contains("Warning: 2 commits already pushed"),
            "{pushed}"
        );
    }

    #[test]
    fn the_first_frame_asks_for_the_plan() {
        let main = MAIN.to_owned();
        let pull = RebaseDialog::of_pull(Path::new("/project"), "feature".to_owned(), main.clone());
        let cases = [
            (dialog(), Answer::Plan(main.clone())),
            (pull, Answer::PlanPull(main)),
        ];
        for (mut shown, expected) in cases {
            let ctx = theme::tests::context();
            let mut frame = || {
                let mut answer = None;
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    answer = shown.show(ui.ctx());
                });
                // egui stops the test when nothing draws the textures
                output.textures_delta.clear();
                return answer;
            };
            assert_eq!(frame(), Some(expected));
            assert_eq!(frame(), None, "one request only");
        }
    }
}
