//! The dialog that rebases a branch: the user chooses the other branch, reads what the rebase does,
//! then confirms it. The worker calculates the plan and does the rebase.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    RichText,
    TextEdit,
};
use gitkree_core::git::RepoSnapshot;
use gitkree_core::rebase::{
    Plan,
    Refusal,
};

/// The height of the list of the branches.
const CHOICES_H: f32 = 200.0;
const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Calculate the plan for the chosen branch: its full name.
    Plan(String),
    /// Do the rebase of the plan.
    Run(Plan),
}

pub(crate) struct RebaseDialog {
    branch: String,
    /// The other branches.
    choices: Vec<Choice>,
    /// The text that the names of the list contain.
    filter: String,
    /// The text field takes the focus on the first frame, and the dialog asks for the plan of a
    /// branch chosen before.
    is_new: bool,
    /// The full name of the chosen branch.
    onto: Option<String>,
    /// The plan for the chosen branch, or why the rebase is refused.
    plan: Option<Result<Plan, Refusal>>,
    /// The project, as the app knows it.
    project: PathBuf,
}

impl RebaseDialog {
    pub(crate) fn branch(&self) -> &str {
        return &self.branch;
    }

    pub(crate) fn new(
        project: &Path,
        snap: &RepoSnapshot,
        branch: String,
        onto: Option<String>,
    ) -> Self {
        let own = format!("refs/heads/{branch}");
        let mut choices: Vec<Choice> = snap
            .items
            .iter()
            .filter(|item| return item.key.starts_with("refs/") && item.key != own)
            .map(|item| {
                return Choice {
                    full: item.key.clone(),
                    name: item.name.clone(),
                };
            })
            .collect();
        // The main branch is the usual choice. The sort keeps the order of the others.
        choices.sort_by_key(|choice| {
            let short = choice.name.strip_prefix("origin/").unwrap_or(&choice.name);
            return !matches!(short, "main" | "master");
        });
        return Self {
            branch,
            choices,
            filter: String::new(),
            is_new: true,
            onto,
            plan: None,
            project: project.to_path_buf(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Keeps the plan, when it is the one of the chosen branch.
    pub(crate) fn receive(
        &mut self,
        project: &Path,
        branch: &str,
        onto: &str,
        plan: Result<Plan, Refusal>,
    ) {
        if self.project == project && self.branch == branch && self.onto.as_deref() == Some(onto) {
            self.plan = Some(plan);
        }
    }

    /// Shows the dialog over the window. Esc closes it.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal =
            egui::Modal::new(egui::Id::unique("rebase")).show(ctx, |ui| return self.content(ui));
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
        ui.horizontal(|line| {
            let run = line.add_enabled(plan.is_some(), egui::Button::new("Rebase"));
            if run.clicked() {
                answer = plan.cloned().map(Answer::Run);
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// The list of the branches. A click on a name chooses it, and asks for its plan.
    fn choice_list(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        let filter = self.filter.trim().to_lowercase();
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .max_height(CHOICES_H)
            .auto_shrink([false, true])
            .show(ui, |list| {
                for choice in &self.choices {
                    let is_shown = choice.name.to_lowercase().contains(&filter);
                    let is_chosen = self.onto.as_ref() == Some(&choice.full);
                    if is_shown && list.selectable_label(is_chosen, &choice.name).clicked() {
                        chosen = Some(choice.full.clone());
                    }
                }
            });
        if chosen.is_some() {
            self.onto.clone_from(&chosen);
            self.plan = None;
        }
        return chosen.map(Answer::Plan);
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        ui.heading(format!("Rebase {} onto…", self.branch));
        let field = ui.add(
            TextEdit::singleline(&mut self.filter)
                .hint_text("Find a branch")
                .desired_width(f32::INFINITY),
        );
        let chosen_before = self
            .is_new
            .then(|| return self.onto.clone().map(Answer::Plan))
            .flatten();
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        let asked = self.choice_list(ui).or(chosen_before);
        self.summary(ui);
        return self.buttons(ui).or(asked);
    }

    /// Tells what the rebase does, or why it is refused.
    fn summary(&self, ui: &mut egui::Ui) {
        match (&self.onto, &self.plan) {
            (None, _) => ui.label(RichText::new("Choose a branch.").weak()),
            (Some(_), None) => ui.label(RichText::new("Reading the commits…").weak()),
            (Some(_), Some(Err(refusal))) => {
                let color = ui.visuals().error_fg_color;
                ui.label(RichText::new(refusal.to_string()).color(color))
            }
            (Some(_), Some(Ok(plan))) => ui.label(plan_text(plan)),
        };
    }
}

/// A branch of the list.
struct Choice {
    full: String,
    name: String,
}

/// The number of commits as a text.
pub(crate) fn commits_text(count: usize) -> String {
    if count == 1 {
        return "1 commit".to_owned();
    }
    return format!("{count} commits");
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
    return format!(
        "{text}\n\nWarning: {} already pushed. The next push needs git push --force-with-lease.",
        commits_text(plan.pushed)
    );
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use git2::Oid;
    use gitkree_core::git::{
        Item,
        ItemKind,
    };
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;

    const MAIN: &str = "refs/heads/main";

    #[test]
    fn a_branch_chosen_before_asks_for_its_plan_in_the_first_frame() {
        let mut shown = dialog();
        shown.onto = Some(MAIN.to_owned());
        let ctx = egui::Context::default();
        let mut frame = || {
            let mut answer = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                answer = shown.show(ui.ctx());
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return answer;
        };
        assert_eq!(frame(), Some(Answer::Plan(MAIN.to_owned())));
        assert_eq!(frame(), None, "one request only");
    }

    #[test]
    fn a_plan_of_a_different_branch_is_ignored() {
        let mut shown = dialog();
        shown.onto = Some(MAIN.to_owned());
        let project = Path::new("/project");
        shown.receive(project, "feature", "refs/heads/dev", Ok(plan(1, 0)));
        shown.receive(Path::new("/other"), "feature", MAIN, Ok(plan(1, 0)));
        shown.receive(project, "dev", MAIN, Ok(plan(1, 0)));
        assert!(shown.plan.is_none());
        shown.receive(project, "feature", MAIN, Ok(plan(1, 0)));
        assert!(matches!(shown.plan, Some(Ok(_))));
    }

    fn dialog() -> RebaseDialog {
        let item = |key: &str| {
            return Item {
                divergence: None,
                key: key.to_owned(),
                kind: ItemKind::LocalBranch,
                name: short_name(key).to_owned(),
                tip: Oid::from_bytes(&[1; 20]).unwrap(),
                worktree: None,
            };
        };
        let keys = [
            "refs/heads/dev",
            "refs/heads/feature",
            MAIN,
            "refs/remotes/origin/main",
            "worktree:/linked",
        ];
        let snap = RepoSnapshot {
            commits: Vec::new(),
            git_dir: PathBuf::new(),
            graph: Layout::default(),
            index: HashMap::new(),
            items: keys.map(item).to_vec(),
            name: String::new(),
            path: PathBuf::new(),
            settings: Settings::default(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: Vec::new(),
        };
        return RebaseDialog::new(Path::new("/project"), &snap, "feature".to_owned(), None);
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
    fn the_list_has_the_other_branches_and_the_main_ones_first() {
        let names: Vec<String> = dialog()
            .choices
            .into_iter()
            .map(|choice| return choice.name)
            .collect();
        assert_eq!(names, ["main", "origin/main", "dev"]);
    }
}
