//! The confirmation of a soft reset: the branch, the commit, and what happens to the files. It
//! writes nothing: the worker does it.

use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::git;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::BranchName;
use gitkree_core::reset::Order;

use crate::rebase_dialog::pushed_warning;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;
use gitkree_core::paths::ProjectPath;

pub(crate) struct ResetDialog {
    /// The text on the files: the folder of the worktree that has the branch, or none.
    files_text: String,
    order: Order,
    project: ProjectPath,
    /// The number of the commits that the branch loses and that a remote has.
    pushed: usize,
}

impl ResetDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        snap: &RepoSnapshot,
        order: Order,
    ) -> Self {
        return Self {
            files_text: files_text(snap, &order.branch),
            pushed: snap.pushed_count(order.tip, order.target),
            order,
            project: project.clone(),
        };
    }
}

impl Content for ResetDialog {
    fn layout(&self) -> Layout {
        let target = git::short_id(self.order.target);
        return Layout {
            id: egui::Id::unique("reset"),
            main: "Reset".to_owned(),
            title: format!(
                "Reset {} to {target}",
                self.order.branch
            ),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        ui.label(format!(
            "The branch moves from {} to {}.",
            git::short_id(self.order.tip),
            git::short_id(self.order.target)
        ));
        ui.label(&self.files_text);
        if self.pushed > 0 {
            ui.label(pushed_warning(self.pushed));
        }
        ui.label(RichText::new("The reflog of the branch keeps its old commit.").weak());
        let request = Request::Reset(self.project.clone(), self.order.clone());
        return Body {
            answer: Some(Answer::Run(request)),
            enter: Enter::Read,
        };
    }
}

/// What happens to the files: the worktree that has the branch keeps them, and stages the difference.
fn files_text(
    snap: &RepoSnapshot,
    branch: &BranchName,
) -> String {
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
                    worktree.path
                );
            },
        );
}

#[cfg(test)]
mod tests {
    use gitkree_core::names::WorktreeName;
    use gitkree_core::paths::GitFolder;
    use gitkree_core::paths::WorktreePath;
    use std::collections::HashMap;

    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::WorktreeInfo;
    use gitkree_core::graph;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::branch_name;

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
            git_dir: GitFolder::new("/project/.git"),
            graph: graph::Layout::default(),
            index: HashMap::new(),
            items: Vec::new(),
            name: "project".to_owned(),
            path: ProjectPath::new("/project"),
            settings: Settings::default(),
            stashes: Vec::new(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: vec![WorktreeInfo {
                branch: Some(branch_name("main")),
                changes: WorktreeStatus::default(),
                head: None,
                locked: false,
                name: WorktreeName::new("main".to_owned()),
                path: WorktreePath::new("/project"),
                prunable: false,
                progress: None,
                versus_main: None,
            }],
        };
    }
}
