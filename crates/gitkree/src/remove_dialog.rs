//! The confirmation of the removal of a linked worktree: its folder, and its branch that stays. It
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
use gitkree_core::git::RepoSnapshot;

use crate::button::{
    EndButtons,
    EndChoice,
};
use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Remove the worktree in this folder.
    Run(PathBuf),
}

pub(crate) struct RemoveDialog {
    /// The text on the branch and on the files of the worktree.
    content_text: String,
    folder: PathBuf,
    /// True until the first frame ends: the Enter that opened the dialog does not confirm it.
    is_new: bool,
    project: PathBuf,
}

impl RemoveDialog {
    pub(crate) fn new(project: &Path, snap: &RepoSnapshot, folder: PathBuf) -> Self {
        return Self {
            content_text: content_text(snap, &folder),
            folder,
            is_new: true,
            project: project.to_path_buf(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Enter confirms, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "remove").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        theme::title(ui, "Remove worktree");
        ui.label(format!(
            "gitkree deletes the folder {}.",
            self.folder.display()
        ));
        ui.label(&self.content_text);
        ui.label(
            RichText::new("A worktree with changes that are not committed, or locked, stays.")
                .weak(),
        );
        let is_entered = !self.is_new && ui.input(|input| return input.key_pressed(Key::Enter));
        self.is_new = false;
        let choice = EndButtons::new("Remove", true)
            .show(ui)
            .or_else(|| return is_entered.then_some(EndChoice::Main));
        match choice {
            None => return None,
            Some(EndChoice::Cancel) => return Some(Answer::Close),
            Some(EndChoice::Main) => return Some(Answer::Run(self.folder.clone())),
        }
    }
}

/// What stays: the branch of the worktree, and its changes that stop the removal.
fn content_text(snap: &RepoSnapshot, folder: &Path) -> String {
    let worktree = snap
        .worktrees
        .iter()
        .find(|worktree| return worktree.path == folder);
    let branch = worktree
        .and_then(|worktree| return worktree.branch.as_ref())
        .map_or_else(
            || return "It has no branch.".to_owned(),
            |branch| return format!("The branch {branch} stays."),
        );
    let count = worktree.map_or(0, |worktree| return worktree.changes.count());
    if count > 0 {
        return format!("{branch} It has {count} changed files: git refuses to remove it.");
    }
    return branch;
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use gitkree_core::changes::{
        ChangeKind,
        ChangedFile,
        WorktreeStatus,
    };
    use gitkree_core::git::WorktreeInfo;
    use gitkree_core::graph;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::branch_name;

    #[test]
    fn content_text_gives_the_branch_and_the_changes() {
        let mut snap = snapshot();
        let folder = Path::new("/linked");
        assert_eq!(content_text(&snap, folder), "The branch feature stays.");
        snap.worktrees[0].changes.unstaged.push(ChangedFile {
            kind: ChangeKind::Added,
            old_path: None,
            path: PathBuf::from("new"),
        });
        assert_eq!(
            content_text(&snap, folder),
            "The branch feature stays. It has 1 changed files: git refuses to remove it."
        );
        snap.worktrees[0].branch = None;
        snap.worktrees[0].changes = WorktreeStatus::default();
        assert_eq!(content_text(&snap, folder), "It has no branch.");
    }

    #[test]
    fn enter_confirms_only_after_the_first_frame() {
        let folder = PathBuf::from("/linked");
        let mut shown = RemoveDialog::new(Path::new("/project"), &snapshot(), folder.clone());
        let ctx = theme::tests::context();
        let mut frame = || {
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Enter,
                    modifiers: egui::Modifiers::NONE,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                }],
                ..Default::default()
            };
            let mut answer = None;
            let mut output = ctx.run_ui(input, |ui| answer = shown.show(ui.ctx()));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return answer;
        };
        assert_eq!(frame(), None, "the Enter that opened the dialog");
        assert_eq!(frame(), Some(Answer::Run(folder)));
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
                branch: Some(branch_name("feature")),
                changes: WorktreeStatus::default(),
                head: None,
                locked: false,
                name: "linked".to_owned(),
                path: PathBuf::from("/linked"),
                prunable: false,
                versus_main: None,
            }],
        };
    }
}
