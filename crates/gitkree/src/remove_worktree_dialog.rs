//! The confirmation of the removal of a linked worktree: its folder, and its branch that stays. It
//! writes nothing: the worker does it.

use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;
use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::WorktreePath;

pub(crate) struct RemoveWorktreeDialog {
    /// The text on the branch and on the files of the worktree.
    content_text: String,
    folder: WorktreePath,
    project: ProjectPath,
}

impl RemoveWorktreeDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        snap: &RepoSnapshot,
        folder: WorktreePath,
    ) -> Self {
        return Self {
            content_text: content_text(snap, &folder),
            folder,
            project: project.clone(),
        };
    }
}

impl Content for RemoveWorktreeDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("remove_worktree"),
            main: "Remove".to_owned(),
            title: "Remove worktree".to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        ui.label(format!(
            "gitkree deletes the folder {}.",
            self.folder
        ));
        ui.label(&self.content_text);
        ui.label(RichText::new("A worktree with changes that are not committed, or locked, stays.").weak());
        let request = Request::RemoveWorktree(
            self.project.clone(),
            self.folder.clone(),
        );
        return Body {
            answer: Some(Answer::Run(request)),
            enter: Enter::Read,
        };
    }
}

/// What stays: the branch of the worktree, and its changes that stop the removal.
fn content_text(
    snap: &RepoSnapshot,
    folder: &WorktreePath,
) -> String {
    let worktree = snap.worktrees.iter().find(|worktree| return worktree.path == *folder);
    let branch = worktree
        .and_then(|worktree| return worktree.branch.as_ref())
        .map_or_else(
            || return "It has no branch.".to_owned(),
            |branch| return format!("The branch {branch} stays."),
        );
    let count = worktree.map_or(0, |worktree| {
        return worktree.changes.count();
    });
    if count > 0 {
        return format!("{branch} It has {count} changed files: git refuses to remove it.");
    }
    return branch;
}

#[cfg(test)]
mod tests {
    use gitkree_core::names::WorktreeName;
    use gitkree_core::paths::GitFolder;
    use gitkree_core::paths::RepoFilePath;
    use std::collections::HashMap;

    use gitkree_core::changes::ChangeKind;
    use gitkree_core::changes::ChangedFile;
    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::WorktreeInfo;
    use gitkree_core::graph;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::branch_name;

    #[test]
    fn content_text_gives_the_branch_and_the_changes() {
        let mut snap = snapshot();
        let folder = &WorktreePath::new("/linked");
        assert_eq!(
            content_text(&snap, folder),
            "The branch feature stays."
        );
        snap.worktrees[0].changes.unstaged.push(ChangedFile {
            kind: ChangeKind::Added,
            old_path: None,
            path: RepoFilePath::new("new"),
        });
        assert_eq!(
            content_text(&snap, folder),
            "The branch feature stays. It has 1 changed files: git refuses to remove it."
        );
        snap.worktrees[0].branch = None;
        snap.worktrees[0].changes = WorktreeStatus::default();
        assert_eq!(
            content_text(&snap, folder),
            "It has no branch."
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
                branch: Some(branch_name("feature")),
                changes: WorktreeStatus::default(),
                head: None,
                locked: false,
                name: WorktreeName::new("linked".to_owned()),
                path: WorktreePath::new("/linked"),
                prunable: false,
                progress: None,
                versus_main: None,
            }],
        };
    }
}
