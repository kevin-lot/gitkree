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
use gitkree_core::git;
use gitkree_core::names::{
    BranchName,
    RefName,
};
use gitkree_core::pull::Refusal;
use gitkree_core::rebase::Plan;
use gitkree_core::squash::Skipped;

use crate::button;
use crate::theme;

/// The most height of the list of the commits: a longer one scrolls.
const LIST_H: f32 = 160.0;
const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Calculate the plan for the other branch.
    Plan(RefName),
    /// Fetch, then calculate the plan for the upstream.
    PlanPull(RefName),
    /// Do the rebase of the plan.
    Run(Plan),
}

pub(crate) struct RebaseDialog {
    branch: BranchName,
    /// The first frame asks for the plan.
    is_new: bool,
    /// The dialog is for a pull: the plan comes after a fetch.
    is_pull: bool,
    /// The full name of the other branch.
    onto: RefName,
    /// The plan, or why the rebase is refused.
    plan: Option<Result<Plan, Refusal>>,
    /// The project, as the app knows it.
    project: PathBuf,
}

impl RebaseDialog {
    pub(crate) const fn branch(&self) -> &BranchName {
        return &self.branch;
    }

    pub(crate) fn new(project: &Path, branch: BranchName, onto: RefName) -> Self {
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
    pub(crate) fn of_pull(project: &Path, branch: BranchName, onto: RefName) -> Self {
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
        branch: &BranchName,
        onto: &RefName,
        plan: Result<Plan, Refusal>,
    ) {
        if self.project == project && self.branch == *branch && self.onto == *onto {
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
            let run = line.add_enabled(plan.is_some(), button::main("Rebase"));
            if run.clicked() {
                answer = plan.cloned().map(Answer::Run);
            }
            if line.add(button::normal("Cancel")).clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        theme::title(
            ui,
            format!("Rebase {} onto {}", self.branch, self.onto.short()),
        );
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
            Some(Ok(plan)) => {
                let text = ui.label(plan_text(plan));
                commit_list(ui, plan);
                text
            }
        };
    }
}

/// The short ids of the commits that have the changes of the skipped ones, without a double.
pub(crate) fn changes_places(skipped: &[Skipped]) -> String {
    let mut places: Vec<String> = skipped
        .iter()
        .map(|commit| return git::short_id(commit.into))
        .collect();
    places.dedup();
    return places.join(", ");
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

/// The skipped commits, then the ones to write again. Without a skipped commit, the text is sufficient.
fn commit_list(ui: &mut egui::Ui, plan: &Plan) {
    if plan.skipped.is_empty() {
        return;
    }
    let skipped = plan.skipped.iter().map(|commit| {
        return RichText::new(&commit.summary).weak().strikethrough();
    });
    let written = plan.written.iter().map(RichText::new);
    egui::ScrollArea::vertical()
        .max_height(LIST_H)
        .show(ui, |list| {
            for text in skipped.chain(written) {
                list.add(egui::Label::new(text).truncate());
            }
        });
}

/// What the rebase of a plan does. It warns when a remote has the commits.
fn plan_text(plan: &Plan) -> String {
    let onto = plan.onto.short();
    let branch = &plan.branch;
    let places = changes_places(&plan.skipped);
    let written = commits_text(plan.written.len());
    let text = match (plan.skipped.len(), plan.written.len()) {
        (0, 0) => return format!("{branch} has no commit of its own: it moves forward to {onto}."),
        (0, _) => {
            format!("{written} of {branch} will be written again after {onto}, with new ids.")
        }
        (_, 0) => format!(
            "{onto} already has all the changes of {branch}, in {places}. The branch moves forward to {onto}."
        ),
        (skipped, _) => format!(
            "{written} of {branch} will be written again after {onto}, with new ids.\n\nSkipped: {}. {onto} \
             already has the changes, in {places}.",
            commits_text(skipped)
        ),
    };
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
    use crate::commit_menu::tests::{
        branch_name,
        ref_name,
    };

    const MAIN: &str = "refs/heads/main";

    #[test]
    fn a_plan_of_a_different_branch_is_ignored() {
        let mut shown = dialog();
        let project = Path::new("/project");
        shown.receive(
            project,
            &branch_name("feature"),
            &ref_name("refs/heads/dev"),
            Ok(plan(1, 0)),
        );
        shown.receive(
            Path::new("/other"),
            &branch_name("feature"),
            &ref_name(MAIN),
            Ok(plan(1, 0)),
        );
        shown.receive(
            project,
            &branch_name("dev"),
            &ref_name(MAIN),
            Ok(plan(1, 0)),
        );
        assert!(shown.plan.is_none());
        shown.receive(
            project,
            &branch_name("feature"),
            &ref_name(MAIN),
            Ok(plan(1, 0)),
        );
        assert!(matches!(shown.plan, Some(Ok(_))));
    }

    fn dialog() -> RebaseDialog {
        return RebaseDialog::new(
            Path::new("/project"),
            branch_name("feature"),
            ref_name(MAIN),
        );
    }

    fn plan(commits: usize, pushed: usize) -> Plan {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        return Plan {
            branch: branch_name("feature"),
            onto: ref_name(MAIN),
            onto_tip: tip,
            pushed,
            skipped: Vec::new(),
            tip,
            written: vec!["commit".to_owned(); commits],
        };
    }

    #[test]
    fn plan_text_tells_the_skipped_commits() {
        let skipped = |place: u8| {
            return Skipped {
                into: Oid::from_bytes(&[place; 20]).unwrap(),
                oid: Oid::from_bytes(&[9; 20]).unwrap(),
                summary: "login form".to_owned(),
            };
        };
        let mut shown = plan(0, 2);
        shown.skipped = vec![skipped(2), skipped(2)];
        let all = plan_text(&shown);
        assert!(
            all.starts_with("main already has all the changes of feature, in 02020202."),
            "{all}"
        );
        assert!(all.contains("Warning: 2 commits"), "{all}");
        shown.written = vec!["cart".to_owned()];
        shown.skipped.push(skipped(3));
        let some = plan_text(&shown);
        assert!(some.starts_with("1 commit of feature"), "{some}");
        assert!(
            some.contains(
                "Skipped: 3 commits. main already has the changes, in 02020202, 03030303."
            ),
            "{some}"
        );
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
        let pull = RebaseDialog::of_pull(
            Path::new("/project"),
            branch_name("feature"),
            ref_name(&main),
        );
        let cases = [
            (dialog(), Answer::Plan(ref_name(&main))),
            (pull, Answer::PlanPull(ref_name(&main))),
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
