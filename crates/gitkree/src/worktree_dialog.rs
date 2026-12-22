//! The dialog of a new worktree: the name of its folder. It writes nothing: the worker does it.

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

use crate::drag::local_name;
use crate::rebase_dialog::short_name;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Create the worktree in this folder.
    Create(PathBuf),
}

pub(crate) struct WorktreeDialog {
    /// The full name of the branch.
    branch: String,
    /// The text field takes the focus on the first frame.
    is_new: bool,
    /// The name of the folder.
    name: String,
    /// The folder of the worktrees of the project.
    parent: PathBuf,
    project: PathBuf,
}

impl WorktreeDialog {
    pub(crate) fn branch(&self) -> &str {
        return &self.branch;
    }

    pub(crate) fn new(project: &Path, branch: String, parent: PathBuf) -> Self {
        return Self {
            is_new: true,
            name: local_name(&branch).replace('/', "-"),
            parent,
            project: project.to_path_buf(),
            branch,
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Enter creates the worktree, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal =
            egui::Modal::new(egui::Id::unique("worktree")).show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        ui.heading(format!("New worktree for {}", short_name(&self.branch)));
        ui.label("Directory name");
        let field = ui.add(TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        let folder = self.folder();
        let hint = folder.as_ref().map_or_else(
            || return "One name, without /".to_owned(),
            |path| return path.display().to_string(),
        );
        ui.label(RichText::new(hint).weak());
        let is_entered =
            field.lost_focus() && ui.input(|input| return input.key_pressed(Key::Enter));
        if is_entered && folder.is_none() {
            field.request_focus();
        }
        let mut answer = None;
        ui.horizontal(|line| {
            let create = line.add_enabled(folder.is_some(), egui::Button::new("Create"));
            if create.clicked() || is_entered {
                answer = folder.map(Answer::Create);
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// The folder of the worktree. A name that is empty, or that is a path, gives none.
    fn folder(&self) -> Option<PathBuf> {
        let name = self.name.trim();
        let is_name = !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', '\0']);
        return is_name.then(|| return self.parent.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_is_in_the_parent_and_refuses_a_path() {
        let parent = PathBuf::from("/dev/.worktrees/shop");
        let mut shown = WorktreeDialog::new(
            Path::new("/dev/shop"),
            "refs/heads/feat/cart".to_owned(),
            parent.clone(),
        );
        assert_eq!(shown.folder(), Some(parent.join("feat-cart")));
        for name in ["", " ", ".", "..", "a/b", "../a", "/a"] {
            name.clone_into(&mut shown.name);
            assert_eq!(shown.folder(), None, "{name}");
        }
        let remote = "refs/remotes/origin/feat/cart".to_owned();
        let from_remote = WorktreeDialog::new(Path::new("/dev/shop"), remote, parent.clone());
        assert_eq!(from_remote.folder(), Some(parent.join("feat-cart")));
    }
}
