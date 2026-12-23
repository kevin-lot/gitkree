//! The confirmation of a force push: it tells the commits that the remote loses. It writes nothing: the worker
//! does it.

use std::mem;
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

use crate::rebase_dialog::commits_text;
use crate::window::{
    self,
    Answer,
    Body,
    Content,
    Enter,
    Layout,
};
use crate::worker::Request;

pub(crate) struct PushDialog {
    branch: BranchName,
    /// The first frame asks for the plan.
    is_new: bool,
    /// What the push replaces, or why it is refused.
    plan: Option<Result<ForcePlan, Refusal>>,
    project: PathBuf,
}

impl PushDialog {
    pub(crate) fn new(project: &Path, branch: BranchName) -> Self {
        return Self {
            branch,
            is_new: true,
            plan: None,
            project: project.to_path_buf(),
        };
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

impl Content for PushDialog {
    fn ask(&mut self) -> Option<Request> {
        return mem::take(&mut self.is_new)
            .then(|| return Request::PlanForce(self.project.clone(), self.branch.clone()));
    }

    fn layout(&self) -> Layout {
        return Layout {
            id: "push",
            main: "Force push".to_owned(),
            title: format!("Force push {}", self.branch),
            width: window::WIDTH,
        };
    }

    fn show(&mut self, ui: &mut egui::Ui) -> Body {
        self.summary(ui);
        let answer = self
            .plan
            .as_ref()
            .and_then(|plan| return plan.as_ref().ok())
            .map(|plan| {
                return Answer::Run(Request::ForcePush(self.project.clone(), plan.clone()));
            });
        return Body {
            answer,
            enter: Enter::Click,
        };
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
    fn receive_ignores_the_plan_of_an_other_branch() {
        let project = Path::new("/project");
        let mut shown = PushDialog::new(project, branch_name("feature"));
        shown.receive(project, &branch_name("other"), Ok(plan()));
        assert!(shown.plan.is_none());
        shown.receive(project, &branch_name("feature"), Ok(plan()));
        assert!(matches!(shown.plan, Some(Ok(_))));
    }
}
