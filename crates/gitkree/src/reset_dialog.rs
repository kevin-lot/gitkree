//! The confirmation of a soft reset: the branch, the commit, and what happens to the files. It
//! writes nothing: the worker does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Key,
    RichText,
};
use gitkree_core::git::{
    self,
    RepoSnapshot,
};
use gitkree_core::names::BranchName;
use gitkree_core::reset::Order;

use crate::button::{
    EndButtons,
    EndChoice,
};
use crate::rebase_dialog::pushed_warning;
use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    Run(Order),
}

pub(crate) struct ResetDialog {
    /// The text on the files: the folder of the worktree that has the branch, or none.
    files_text: String,
    /// True until the first frame ends: the Enter that opened the dialog does not confirm it.
    is_new: bool,
    order: Order,
    project: PathBuf,
    /// The number of the commits that the branch loses and that a remote has.
    pushed: usize,
}

impl ResetDialog {
    pub(crate) fn new(project: &Path, snap: &RepoSnapshot, order: Order) -> Self {
        return Self {
            files_text: files_text(snap, &order.branch),
            is_new: true,
            pushed: snap.pushed_count(order.tip, order.target),
            order,
            project: project.to_path_buf(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Enter confirms, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "reset").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        let order = &self.order;
        theme::title(
            ui,
            format!("Reset {} to {}", order.branch, git::short_id(order.target)),
        );
        ui.label(format!(
            "The branch moves from {} to {}.",
            git::short_id(order.tip),
            git::short_id(order.target)
        ));
        ui.label(&self.files_text);
        if self.pushed > 0 {
            ui.label(pushed_warning(self.pushed));
        }
        ui.label(RichText::new("The reflog of the branch keeps its old commit.").weak());
        let is_entered = !self.is_new && ui.input(|input| return input.key_pressed(Key::Enter));
        self.is_new = false;
        let choice = EndButtons::new("Reset", true)
            .show(ui)
            .or_else(|| return is_entered.then_some(EndChoice::Main));
        match choice {
            None => return None,
            Some(EndChoice::Cancel) => return Some(Answer::Close),
            Some(EndChoice::Main) => return Some(Answer::Run(order.clone())),
        }
    }
}

/// What happens to the files: the worktree that has the branch keeps them, and stages the difference.
fn files_text(snap: &RepoSnapshot, branch: &BranchName) -> String {
    return snap
        .worktrees
        .iter()
        .find(|worktree| return worktree.branch.as_ref() == Some(branch))
        .map_or_else(
            || return "No worktree has this branch: no file changes.".to_owned(),
            |worktree| {
                return format!(
                    "The files of {} stay. Their difference with the new commit shows as staged \
                     changes.",
                    worktree.path.display()
                );
            },
        );
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use git2::Oid;
    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::WorktreeInfo;
    use gitkree_core::graph;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::screen::{
        WINDOW,
        show,
    };

    #[test]
    fn enter_confirms_only_after_the_first_frame() {
        let order = Order {
            branch: branch_name("main"),
            target: Oid::from_bytes(&[2; 20]).unwrap(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
        let opened = ResetDialog::new(Path::new("/project"), &snapshot(), order.clone());
        // The dialog opens in a frame that has an Enter
        let mut window = show(WINDOW, (false, opened), |ui, (is_open, dialog)| {
            return is_open.then(|| return dialog.show(ui.ctx())).flatten();
        });
        window.state_mut().data.0 = true;
        window.key_down(Key::Enter);
        window.step();
        let first = window.state_mut().answers();
        assert_eq!(first, [], "the Enter that opened the dialog");
        window.key_down(Key::Enter);
        window.step();
        assert_eq!(window.state_mut().answers(), [Answer::Run(order)]);
    }

    #[test]
    fn files_text_names_the_worktree_of_the_branch() {
        let snap = snapshot();
        assert_eq!(
            files_text(&snap, &branch_name("main")),
            "The files of /project stay. Their difference with the new commit shows as staged changes."
        );
        assert_eq!(
            files_text(&snap, &branch_name("free")),
            "No worktree has this branch: no file changes."
        );
    }

    fn snapshot() -> RepoSnapshot {
        return RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: PathBuf::from("/project/.git"),
            graph: graph::Layout::default(),
            index: HashMap::new(),
            items: Vec::new(),
            name: "project".to_owned(),
            path: PathBuf::from("/project"),
            settings: Settings::default(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: vec![WorktreeInfo {
                branch: Some(branch_name("main")),
                changes: WorktreeStatus::default(),
                head: None,
                locked: false,
                name: "main".to_owned(),
                path: PathBuf::from("/project"),
                prunable: false,
                versus_main: None,
            }],
        };
    }
}
