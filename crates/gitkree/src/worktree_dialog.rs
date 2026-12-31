//! The dialog of a new worktree. A branch asks for the name of the folder, and a commit for the name of the new
//! branch. It writes nothing: the worker does it.

use eframe::egui;
use eframe::egui::RichText;

use git2::Oid;
use gitkree_core::checkout::Start;
use gitkree_core::git;
use gitkree_core::names::BranchName;
use gitkree_core::names::RefName;

use crate::drag::local_name;
use crate::name_field::NameField;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::InputError;
use crate::window::Layout;
use crate::worker::Request;
use crate::worktree_pattern;
use crate::worktree_pattern::WorktreePattern;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::WorktreePath;

/// What the new worktree has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A local or a remote branch.
    Branch(RefName),
    /// A new branch at a commit.
    Commit(Oid),
}

pub(crate) struct WorktreeDialog {
    /// The name of the folder, or the name of the new branch at a commit.
    name: NameField,
    /// The pattern of the folder of the new worktrees.
    pattern: WorktreePattern,
    place: Place,
    project: ProjectPath,
}

impl WorktreeDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        place: Place,
        pattern: WorktreePattern,
    ) -> Self {
        let name = match &place {
            Place::Branch(full) => worktree_pattern::directory(local_name(full)),
            Place::Commit(_) => String::new(),
        };
        return Self {
            name: NameField::new(name),
            pattern,
            place,
            project: project.clone(),
        };
    }

    /// The folder of the worktree. A name that is empty, or that is a path, gives none.
    fn folder(&self) -> Option<WorktreePath> {
        let written = self.name.written();
        let name = match &self.place {
            Place::Branch(_) => written.to_owned(),
            Place::Commit(_) => worktree_pattern::directory(written),
        };
        let is_name = !matches!(name.as_str(), "" | "." | "..") && !name.contains(['/', '\\', '\0']);
        if !is_name {
            return None;
        }
        return self.pattern.folder(&self.project, &name).ok();
    }

    /// Where the worktree starts, or why the app refuses the name of the branch.
    fn start(&self) -> Result<Start, InputError> {
        match &self.place {
            Place::Branch(full) => return Ok(Start::Branch(full.clone())),
            Place::Commit(at) => {
                return BranchName::new(self.name.written())
                    .map(|name| return Start::Commit { at: *at, name })
                    .map_err(InputError::Worktree);
            }
        }
    }
}

impl Content for WorktreeDialog {
    fn layout(&self) -> Layout {
        let title = match &self.place {
            Place::Branch(full) => format!("New worktree for {}", full.short()),
            Place::Commit(at) => format!("New worktree at {}", git::short_id(*at)),
        };
        return Layout {
            id: egui::Id::unique("worktree"),
            main: "Create".to_owned(),
            title,
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        let (label, rule) = match &self.place {
            Place::Branch(_) => ("Worktree name", "One name, without /"),
            Place::Commit(_) => (
                "Branch name",
                "The worktree gets the name of the branch",
            ),
        };
        let name = ui.label(label);
        let field = self.name.show(ui).labelled_by(name.id);
        let folder = self.folder();
        let hint = folder.as_ref().map_or_else(
            || return rule.to_owned(),
            |path| return path.to_string(),
        );
        ui.label(RichText::new(hint).weak());
        let answer = folder.map(|path| {
            let request = self
                .start()
                .map(|start| return Request::AddWorktree(self.project.clone(), start, path));
            return Answer::of(&self.project, request);
        });
        return Body {
            answer,
            enter: Enter::Field(field),
        };
    }
}

#[cfg(test)]
mod tests {
    use git2::Oid;
    use gitkree_core::names::InvalidName;

    use std::path::PathBuf;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::ref_name;

    #[test]
    fn a_commit_asks_for_the_branch_and_gives_the_folder() {
        let at = Oid::from_bytes(&[1; 20]).unwrap();
        let parent = PathBuf::from("/dev/.worktrees/shop");
        let mut shown = WorktreeDialog::new(
            &ProjectPath::new("/dev/shop"),
            Place::Commit(at),
            WorktreePattern::default(),
        );
        assert_eq!(
            shown.name.written(),
            "",
            "the app does not guess a name"
        );
        assert_eq!(shown.folder(), None);
        " fix/typo ".clone_into(shown.name.text_mut());
        assert_eq!(
            shown.folder(),
            Some(WorktreePath::new(
                parent.join("fix-typo")
            ))
        );
        let start = Start::Commit {
            at,
            name: branch_name("fix/typo"),
        };
        assert_eq!(shown.start(), Ok(start));
        "a b".clone_into(shown.name.text_mut());
        let refused = InputError::Worktree(InvalidName("a b".to_owned()));
        assert_eq!(shown.start(), Err(refused));
    }

    #[test]
    fn folder_is_in_the_parent_and_refuses_a_path() {
        let parent = PathBuf::from("/dev/.worktrees/shop");
        let mut shown = WorktreeDialog::new(
            &ProjectPath::new("/dev/shop"),
            Place::Branch(ref_name("refs/heads/feat/cart")),
            WorktreePattern::default(),
        );
        assert_eq!(
            shown.folder(),
            Some(WorktreePath::new(
                parent.join("feat-cart")
            ))
        );
        for name in ["", " ", ".", "..", "a/b", "../a", "/a"] {
            name.clone_into(shown.name.text_mut());
            assert_eq!(shown.folder(), None, "{name}");
        }
        let remote = Place::Branch(ref_name(
            "refs/remotes/origin/feat/cart",
        ));
        let from_remote = WorktreeDialog::new(
            &ProjectPath::new("/dev/shop"),
            remote,
            WorktreePattern::default(),
        );
        assert_eq!(
            from_remote.folder(),
            Some(WorktreePath::new(
                parent.join("feat-cart")
            ))
        );
    }
}
