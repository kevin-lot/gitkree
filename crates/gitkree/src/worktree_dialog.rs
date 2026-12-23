//! The dialog of a new worktree. A branch asks for the name of the folder, and a commit for the name of the new
//! branch. It writes nothing: the worker does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Key,
    RichText,
    TextEdit,
};

use gitkree_core::checkout::Start;
use gitkree_core::git;

use crate::drag::local_name;
use crate::rebase_dialog::short_name;
use crate::theme;
use crate::worktree_pattern;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Create the worktree in this folder.
    Create(Start, PathBuf),
}

pub(crate) struct WorktreeDialog {
    /// The text field takes the focus on the first frame.
    is_new: bool,
    /// The name of the folder, or the name of the new branch at a commit.
    name: String,
    /// The pattern of the folder of the new worktrees.
    pattern: String,
    project: PathBuf,
    start: Start,
}

impl WorktreeDialog {
    pub(crate) fn new(project: &Path, start: Start, pattern: &str) -> Self {
        let name = match &start {
            Start::Branch(full) => worktree_pattern::directory(local_name(full)),
            Start::Commit { name, .. } => name.clone(),
        };
        return Self {
            is_new: true,
            name,
            pattern: pattern.to_owned(),
            project: project.to_path_buf(),
            start,
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Enter creates the worktree, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "worktree").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    /// Where the worktree starts, with the name that the user wrote for the new branch.
    fn chosen_start(&self) -> Start {
        match &self.start {
            Start::Branch(full) => return Start::Branch(full.clone()),
            Start::Commit { at, .. } => {
                return Start::Commit {
                    at: *at,
                    name: self.name.trim().to_owned(),
                };
            }
        }
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        let (title, label, rule) = match &self.start {
            Start::Branch(full) => (
                format!("New worktree for {}", short_name(full)),
                "Worktree name",
                "One name, without /",
            ),
            Start::Commit { at, .. } => (
                format!("New worktree at {}", git::short_id(*at)),
                "Branch name",
                "The worktree gets the name of the branch",
            ),
        };
        theme::title(ui, title);
        ui.label(label);
        let field = ui.add(TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        let folder = self.folder();
        let hint = folder.as_ref().map_or_else(
            || return rule.to_owned(),
            |path| return path.display().to_string(),
        );
        ui.label(RichText::new(hint).weak());
        let is_entered =
            field.lost_focus() && ui.input(|input| return input.key_pressed(Key::Enter));
        if is_entered && folder.is_none() {
            field.request_focus();
        }
        let mut answer = None;
        theme::end_buttons(ui, |line| {
            let create = line.add_enabled(folder.is_some(), theme::main_button("Create"));
            if create.clicked() || is_entered {
                answer = folder.map(|path| return Answer::Create(self.chosen_start(), path));
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// The folder of the worktree. A name that is empty, or that is a path, gives none.
    fn folder(&self) -> Option<PathBuf> {
        let written = self.name.trim();
        let name = match &self.start {
            Start::Branch(_) => written.to_owned(),
            Start::Commit { .. } => worktree_pattern::directory(written),
        };
        let is_name =
            !matches!(name.as_str(), "" | "." | "..") && !name.contains(['/', '\\', '\0']);
        if !is_name {
            return None;
        }
        return worktree_pattern::folder(&self.pattern, &self.project, &name).ok();
    }
}

#[cfg(test)]
mod tests {
    use git2::Oid;

    use super::*;
    use crate::worktree_pattern::DEFAULT;

    #[test]
    fn a_commit_asks_for_the_branch_and_gives_the_folder() {
        let at = Oid::from_bytes(&[1; 20]).unwrap();
        let start = |name: &str| {
            return Start::Commit {
                at,
                name: name.to_owned(),
            };
        };
        let parent = PathBuf::from("/dev/.worktrees/shop");
        let mut shown = WorktreeDialog::new(Path::new("/dev/shop"), start(""), DEFAULT);
        assert_eq!(shown.name, "", "the app does not guess a name");
        assert_eq!(shown.folder(), None);
        " fix/typo ".clone_into(&mut shown.name);
        assert_eq!(shown.folder(), Some(parent.join("fix-typo")));
        assert_eq!(shown.chosen_start(), start("fix/typo"));
    }

    #[test]
    fn folder_is_in_the_parent_and_refuses_a_path() {
        let parent = PathBuf::from("/dev/.worktrees/shop");
        let mut shown = WorktreeDialog::new(
            Path::new("/dev/shop"),
            Start::Branch("refs/heads/feat/cart".to_owned()),
            DEFAULT,
        );
        assert_eq!(shown.folder(), Some(parent.join("feat-cart")));
        for name in ["", " ", ".", "..", "a/b", "../a", "/a"] {
            name.clone_into(&mut shown.name);
            assert_eq!(shown.folder(), None, "{name}");
        }
        let remote = Start::Branch("refs/remotes/origin/feat/cart".to_owned());
        let from_remote = WorktreeDialog::new(Path::new("/dev/shop"), remote, DEFAULT);
        assert_eq!(from_remote.folder(), Some(parent.join("feat-cart")));
    }
}
