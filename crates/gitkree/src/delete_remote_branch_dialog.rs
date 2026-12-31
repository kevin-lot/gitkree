//! The confirmation of the deletion of a branch of a remote: the user types its name. It writes nothing: the
//! worker does it.

use eframe::egui;
use gitkree_core::delete_remote_branch::Plan;
use gitkree_core::delete_remote_branch::Refusal;
use gitkree_core::delete_remote_branch::Target;

use crate::name_field::NameField;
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

pub(crate) struct DeleteRemoteBranchDialog {
    /// What the deletion loses, or why it is refused.
    plan: Planned<Plan, Refusal>,
    project: ProjectPath,
    target: Target,
    /// The name that the user types to confirm.
    typed: NameField,
}

impl DeleteRemoteBranchDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        target: Target,
    ) -> Self {
        return Self {
            plan: Planned::new(),
            project: project.clone(),
            target,
            typed: NameField::new(String::new()),
        };
    }

    /// Keeps the plan, when it is the one of this dialog.
    pub(crate) fn receive(
        &mut self,
        project: &ProjectPath,
        target: &Target,
        plan: Result<Plan, Refusal>,
    ) {
        if self.project == *project && self.target == *target {
            self.plan.receive(plan);
        }
    }

    /// The plan, when the user typed the name of the branch.
    fn confirmed(&self) -> Option<&Plan> {
        return self
            .plan
            .ready()
            .filter(|_| return self.typed.written() == self.target.branch.as_str());
    }

    /// True when the fetch of the dialog found that the remote does not have the branch any more.
    const fn is_gone(&self) -> bool {
        return matches!(self.plan.refusal(), Some(Refusal::Gone));
    }

    /// The field for the name, when there is a plan to confirm.
    fn show_field(
        &mut self,
        ui: &mut egui::Ui,
    ) {
        if self.plan.ready().is_none() {
            return;
        }
        let label = ui.label(format!(
            "Type {} to confirm",
            self.target.branch
        ));
        self.typed.show(ui).labelled_by(label.id);
    }
}

impl Content for DeleteRemoteBranchDialog {
    fn ask(&mut self) -> Option<Request> {
        return self.plan.starts().then(|| {
            return Request::PlanDeleteOnRemote(
                self.project.clone(),
                self.target.clone(),
            );
        });
    }

    fn has_cancel(&self) -> bool {
        return !self.is_gone();
    }

    fn layout(&self) -> Layout {
        let id = egui::Id::unique("delete_remote_branch");
        if self.is_gone() {
            return Layout {
                id,
                main: "Close".to_owned(),
                title: "Nothing to delete".to_owned(),
                width: window::WIDTH,
            };
        }
        return Layout {
            id,
            main: format!("Delete on {}", self.target.remote),
            title: format!(
                "Delete {} on {}",
                self.target.branch, self.target.remote
            ),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        if self.is_gone() {
            let Target { branch, remote } = &self.target;
            ui.label(format!(
                "{branch} was already deleted on {remote}."
            ));
            return Body {
                answer: Some(Answer::Close),
                enter: Enter::Read,
            };
        }
        let waiting = format!("Fetching {}…", self.target.remote);
        self.plan.show(ui, &waiting, |inside, plan| {
            inside.label("The branch goes away for the whole team. Its open pull request closes.");
            inside.label(loss_text(plan));
        });
        self.show_field(ui);
        let answer = self.confirmed().map(|plan| {
            return Answer::Run(Request::DeleteOnRemote(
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
    use egui_kittest::Harness;
    use git2::Oid;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::remote_name;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::show;
    use crate::window::Window;

    #[test]
    fn a_branch_that_is_already_gone_leaves_only_a_button_to_close() {
        for is_click in [false, true] {
            let mut window = received(Err(Refusal::Gone));
            assert!(window.has_text("feature was already deleted on fork."));
            for text in [
                "Cancel",
                "Delete on fork",
                "Type feature to confirm",
            ] {
                assert!(!window.has_text(text), "{text}");
            }
            assert_eq!(
                window.state_mut().answers(),
                [],
                "it stays open"
            );
            if is_click {
                window.click_text("Close");
            }
            if !is_click {
                window.press(egui::Key::Enter);
            }
            assert_eq!(
                window.state_mut().answers(),
                [Answer::Close]
            );
        }
    }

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

    /// The dialog that waits for its plan.
    fn opened() -> Harness<'static, Tested<Window<DeleteRemoteBranchDialog>, Answer>> {
        let project = &ProjectPath::new("/project");
        let dialog = Window::new(DeleteRemoteBranchDialog::new(
            project,
            target("feature"),
        ));
        let mut window = show(WINDOW, dialog, |ui, shown| {
            return shown.show(ui.ctx());
        });
        let asked = Request::PlanDeleteOnRemote(project.clone(), target("feature"));
        assert_eq!(
            window.state_mut().answers(),
            [Answer::Ask(asked)]
        );
        return window;
    }

    fn plan() -> Plan {
        return Plan {
            keeper: None,
            lost: 2,
            target: target("feature"),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
    }

    /// The dialog after the answer of the worker.
    fn received(plan: Result<Plan, Refusal>) -> Harness<'static, Tested<Window<DeleteRemoteBranchDialog>, Answer>> {
        let mut window = opened();
        let project = &ProjectPath::new("/project");
        let dialog = window.state_mut().data.content_mut();
        dialog.receive(project, &target("feature"), plan);
        window.run();
        return window;
    }

    fn target(branch: &str) -> Target {
        return Target {
            branch: branch_name(branch),
            remote: remote_name("fork"),
        };
    }

    #[test]
    fn the_field_waits_for_the_plan() {
        let text = "Type feature to confirm";
        assert!(
            !opened().has_text(text),
            "during the fetch"
        );
        assert!(!received(Err(Refusal::MainBranch)).has_text(text));
        assert!(received(Ok(plan())).has_text(text));
    }

    #[test]
    fn the_name_and_the_plan_are_necessary_to_confirm() {
        let project = &ProjectPath::new("/project");
        let mut shown = DeleteRemoteBranchDialog::new(project, target("feature"));
        "feature".clone_into(shown.typed.text_mut());
        assert_eq!(shown.confirmed(), None, "no plan");
        shown.receive(project, &target("other"), Ok(plan()));
        assert_eq!(
            shown.confirmed(),
            None,
            "the plan of an other branch"
        );
        shown.receive(
            project,
            &target("feature"),
            Err(Refusal::MainBranch),
        );
        assert_eq!(shown.confirmed(), None, "a refusal");
        shown.receive(project, &target("feature"), Ok(plan()));
        assert_eq!(shown.confirmed(), Some(&plan()));
        for typed in ["", "feat", "Feature", "origin/feature"] {
            typed.clone_into(shown.typed.text_mut());
            assert_eq!(shown.confirmed(), None, "{typed}");
        }
    }

    #[test]
    fn typing_goes_to_the_field_and_enter_does_not_delete() {
        let mut window = received(Ok(plan()));
        window.event(egui::Event::Text("feature".to_owned()));
        window.run();
        let typed = window.state().data.content().typed.written();
        assert_eq!(
            typed, "feature",
            "the field has the focus"
        );
        window.press(egui::Key::Enter);
        assert_eq!(window.state_mut().answers(), []);
    }
}
