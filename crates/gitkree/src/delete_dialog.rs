//! The confirmation of the deletion of a branch: it tells the commits that no other place has. It writes
//! nothing: the worker does it.

use eframe::egui;
use eframe::egui::RichText;
use git2::Oid;
use gitkree_core::delete::Refusal;
use gitkree_core::delete::Unmerged;
use gitkree_core::git;
use gitkree_core::names::BranchName;

use crate::planned::Planned;
use crate::rebase_dialog::changes_places;
use crate::rebase_dialog::commits_text;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;
use gitkree_core::paths::ProjectPath;

pub(crate) struct DeleteDialog {
    branch: BranchName,
    /// The commits that the deletion loses, or why it is refused.
    plan: Planned<Unmerged, Refusal>,
    project: ProjectPath,
}

impl DeleteDialog {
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
        plan: Result<Unmerged, Refusal>,
    ) {
        if self.project == *project && self.branch == *branch {
            self.plan.receive(plan);
        }
    }
}

impl Content for DeleteDialog {
    fn ask(&mut self) -> Option<Request> {
        return self.plan.starts().then(|| {
            return Request::PlanDelete(
                self.project.clone(),
                self.branch.clone(),
            );
        });
    }

    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("delete"),
            main: "Delete".to_owned(),
            title: format!("Delete {}", self.branch),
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
            |inside, unmerged| {
                inside.label(loss_text(unmerged));
                inside.label(RichText::new(undo_text(&self.branch, unmerged.tip)).weak());
            },
        );
        let answer = self.plan.ready().map(|unmerged| {
            return Answer::Run(Request::DeleteBranch(
                self.project.clone(),
                self.branch.clone(),
                unmerged.tip,
            ));
        });
        return Body {
            answer,
            enter: Enter::Read,
        };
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
            return format!("No commit is lost: all of them are in {main} or in the upstream of the branch.");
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
fn undo_text(
    branch: &BranchName,
    tip: Oid,
) -> String {
    let id = git::short_id(tip);
    return format!("The notification gives its last commit, {id}: git branch {branch} {id} brings it back.");
}

#[cfg(test)]
mod tests {
    use eframe::egui::Key;
    use egui_kittest::Harness;
    use gitkree_core::squash::Skipped;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::show;
    use crate::window::Window;

    #[test]
    fn enter_confirms_only_a_plan_that_a_frame_showed() {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        let project = &ProjectPath::new("/project");
        let opened = Window::new(DeleteDialog::new(
            project,
            branch_name("feature"),
        ));
        let mut window = show(WINDOW, opened, |ui, dialog| {
            return dialog.show(ui.ctx());
        });
        let enter = |shown: &mut Harness<'_, Tested<Window<DeleteDialog>, Answer>>| {
            shown.key_down(Key::Enter);
            shown.step();
            return shown.state_mut().answers();
        };
        let asked = Request::PlanDelete(project.clone(), branch_name("feature"));
        assert_eq!(
            window.state_mut().answers(),
            [Answer::Ask(asked)]
        );
        assert_eq!(
            enter(&mut window),
            [],
            "one request only, and no plan"
        );
        let (feature, other) = (
            branch_name("feature"),
            branch_name("other"),
        );
        for (branch, plan, reason) in [
            (
                &other,
                Ok(unmerged()),
                "the plan of an other branch",
            ),
            (
                &feature,
                Err(Refusal::Head),
                "a refusal",
            ),
        ] {
            window.state_mut().data.content_mut().receive(project, branch, plan);
            assert_eq!(enter(&mut window), [], "{reason}");
            assert_eq!(enter(&mut window), [], "{reason}");
        }
        let dialog = window.state_mut().data.content_mut();
        dialog.receive(project, &feature, Ok(unmerged()));
        assert_eq!(
            enter(&mut window),
            [],
            "the first frame with the plan"
        );
        let deleted = Request::DeleteBranch(project.clone(), feature, tip);
        assert_eq!(
            enter(&mut window),
            [Answer::Run(deleted)]
        );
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
