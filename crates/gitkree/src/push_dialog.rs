//! The confirmation of a force push: it tells the commits that the remote loses. It writes nothing: the worker
//! does it.

use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::git;
use gitkree_core::names::BranchName;
use gitkree_core::push::ForcePlan;
use gitkree_core::push::Refusal;

use crate::planned::Planned;
use crate::rebase_dialog::commits_text;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;
use gitkree_core::paths::ProjectPath;

pub(crate) struct PushDialog {
    branch: BranchName,
    /// What the push replaces, or why it is refused.
    plan: Planned<ForcePlan, Refusal>,
    project: ProjectPath,
}

impl PushDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        branch: BranchName,
    ) -> Self {
        return Self {
            branch,
            plan: Planned::new(),
            project: project.clone(),
        };
    }

    /// Keeps the plan, when it is the one of this dialog.
    pub(crate) fn receive(
        &mut self,
        project: &ProjectPath,
        branch: &BranchName,
        plan: Result<ForcePlan, Refusal>,
    ) {
        if self.project == *project && self.branch == *branch {
            self.plan.receive(plan);
        }
    }
}

impl Content for PushDialog {
    fn ask(&mut self) -> Option<Request> {
        return self.plan.starts().then(|| {
            return Request::PlanForce(
                self.project.clone(),
                self.branch.clone(),
            );
        });
    }

    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("push"),
            main: "Force push".to_owned(),
            title: format!("Force push {}", self.branch),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        self.plan.show(
            ui,
            "Reading the commits…",
            |inside, plan| {
                inside.label(plan_text(plan));
                inside.label(RichText::new(safety_text(plan)).weak());
            },
        );
        let answer = self.plan.ready().map(|plan| {
            return Answer::Run(Request::ForcePush(
                self.project.clone(),
                plan.clone(),
            ));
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
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::remote_name;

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
        let project = &ProjectPath::new("/project");
        let mut shown = PushDialog::new(project, branch_name("feature"));
        shown.receive(
            project,
            &branch_name("other"),
            Ok(plan()),
        );
        assert_eq!(shown.plan.ready(), None);
        shown.receive(
            project,
            &branch_name("feature"),
            Ok(plan()),
        );
        assert!(shown.plan.ready().is_some());
    }
}
