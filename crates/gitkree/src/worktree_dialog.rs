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

use git2::Oid;
use gitkree_core::checkout::{
    Start,
    SwitchError,
};
use gitkree_core::git;
use gitkree_core::names::{
    BranchName,
    InvalidName,
    RefName,
};

use crate::button::{
    EndButtons,
    EndChoice,
};
use crate::drag::local_name;
use crate::theme;
use crate::worktree_pattern;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Create the worktree in this folder.
    Create(Start, PathBuf),
    /// The app refuses the name of the branch: why.
    Refuse(String),
}

/// What the new worktree has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A local or a remote branch.
    Branch(RefName),
    /// A new branch at a commit.
    Commit(Oid),
}

pub(crate) struct WorktreeDialog {
    /// The text field takes the focus on the first frame.
    is_new: bool,
    /// The name of the folder, or the name of the new branch at a commit.
    name: String,
    /// The pattern of the folder of the new worktrees.
    pattern: String,
    place: Place,
    project: PathBuf,
}

impl WorktreeDialog {
    pub(crate) fn new(project: &Path, place: Place, pattern: &str) -> Self {
        let name = match &place {
            Place::Branch(full) => worktree_pattern::directory(local_name(full)),
            Place::Commit(_) => String::new(),
        };
        return Self {
            is_new: true,
            name,
            pattern: pattern.to_owned(),
            place,
            project: project.to_path_buf(),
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

    /// The answer of the button that creates the worktree in the folder.
    fn answer(&self, folder: PathBuf) -> Answer {
        match &self.place {
            Place::Branch(full) => return Answer::Create(Start::Branch(full.clone()), folder),
            Place::Commit(at) => {
                return BranchName::new(self.name.trim()).map_or_else(
                    |InvalidName(name)| {
                        let error = SwitchError::InvalidName(name);
                        return Answer::Refuse(format!("No worktree: {error}"));
                    },
                    |name| return Answer::Create(Start::Commit { at: *at, name }, folder),
                );
            }
        }
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        let (title, label, rule) = match &self.place {
            Place::Branch(full) => (
                format!("New worktree for {}", full.short()),
                "Worktree name",
                "One name, without /",
            ),
            Place::Commit(at) => (
                format!("New worktree at {}", git::short_id(*at)),
                "Branch name",
                "The worktree gets the name of the branch",
            ),
        };
        theme::title(ui, title);
        let name = ui.label(label);
        let field = ui
            .add(TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY))
            .labelled_by(name.id);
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
        let choice = EndButtons::new("Create", folder.is_some())
            .show(ui)
            .or_else(|| return is_entered.then_some(EndChoice::Main));
        match choice {
            None => return None,
            Some(EndChoice::Cancel) => return Some(Answer::Close),
            Some(EndChoice::Main) => return folder.map(|path| return self.answer(path)),
        }
    }

    /// The folder of the worktree. A name that is empty, or that is a path, gives none.
    fn folder(&self) -> Option<PathBuf> {
        let written = self.name.trim();
        let name = match &self.place {
            Place::Branch(_) => written.to_owned(),
            Place::Commit(_) => worktree_pattern::directory(written),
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
    use crate::commit_menu::tests::{
        branch_name,
        ref_name,
    };
    use crate::worktree_pattern::DEFAULT;

    #[test]
    fn a_commit_asks_for_the_branch_and_gives_the_folder() {
        let at = Oid::from_bytes(&[1; 20]).unwrap();
        let parent = PathBuf::from("/dev/.worktrees/shop");
        let mut shown = WorktreeDialog::new(Path::new("/dev/shop"), Place::Commit(at), DEFAULT);
        assert_eq!(shown.name, "", "the app does not guess a name");
        assert_eq!(shown.folder(), None);
        " fix/typo ".clone_into(&mut shown.name);
        assert_eq!(shown.folder(), Some(parent.join("fix-typo")));
        let start = Start::Commit {
            at,
            name: branch_name("fix/typo"),
        };
        let folder = parent.join("fix-typo");
        assert_eq!(
            shown.answer(folder.clone()),
            Answer::Create(start, folder.clone())
        );
        "a b".clone_into(&mut shown.name);
        let refused = "No worktree: a b is not a valid name for a branch".to_owned();
        assert_eq!(shown.answer(folder), Answer::Refuse(refused));
    }

    #[test]
    fn folder_is_in_the_parent_and_refuses_a_path() {
        let parent = PathBuf::from("/dev/.worktrees/shop");
        let mut shown = WorktreeDialog::new(
            Path::new("/dev/shop"),
            Place::Branch(ref_name("refs/heads/feat/cart")),
            DEFAULT,
        );
        assert_eq!(shown.folder(), Some(parent.join("feat-cart")));
        for name in ["", " ", ".", "..", "a/b", "../a", "/a"] {
            name.clone_into(&mut shown.name);
            assert_eq!(shown.folder(), None, "{name}");
        }
        let remote = Place::Branch(ref_name("refs/remotes/origin/feat/cart"));
        let from_remote = WorktreeDialog::new(Path::new("/dev/shop"), remote, DEFAULT);
        assert_eq!(from_remote.folder(), Some(parent.join("feat-cart")));
    }
}
