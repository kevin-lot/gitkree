//! The dialog of a rebase or of a stash that has a conflict: nothing has changed, and the user can start it anyway. It
//! writes nothing: the worker does it.

use eframe::egui::{
    self,
    RichText,
};
use gitkree_core::paths::{
    ProjectPath,
    RepoFilePath,
    WorktreePath,
};
use gitkree_core::rebase::{
    Plan,
    Stop,
};
use gitkree_core::resolve::Order;
use gitkree_core::stash::Stash;

use crate::icons;
use crate::sidebar::folder_name;
use crate::theme;
use crate::window::{
    self,
    Answer,
    Body,
    Content,
    Enter,
    Layout,
};
use crate::worker::Request;

/// The most height of the list of the files: a longer one scrolls.
const LIST_H: f32 = 160.0;

/// A conflict that the check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Conflict {
    /// The commit that has the conflict, or the stash.
    pub commit: String,
    pub files: Vec<RepoFilePath>,
    /// The button that starts the action.
    pub main: &'static str,
    /// What starts the action with its conflicts.
    pub order: Order,
    /// What the action does.
    pub summary: String,
    pub title: &'static str,
}

impl Conflict {
    pub(crate) fn of_rebase(worktree: WorktreePath, plan: Plan, stop: &Stop) -> Self {
        return Self {
            commit: format!("Commit {} of {}: {}", stop.number, stop.total, stop.commit),
            files: stop.files.clone(),
            main: "Rebase anyway",
            summary: format!("{} onto {}", plan.branch, plan.onto.short()),
            title: "Conflict in the rebase",
            order: Order::StartRebase(worktree, plan),
        };
    }

    pub(crate) fn of_stash(worktree: WorktreePath, stash: Stash, files: &[RepoFilePath]) -> Self {
        return Self {
            commit: stash.name.clone(),
            files: files.to_vec(),
            main: "Apply anyway",
            summary: format!("Stash onto the last commit of {}", folder_name(&worktree)),
            title: "Conflict in the stash",
            order: Order::ApplyStash(worktree, stash),
        };
    }
}

pub(crate) struct ConflictDialog {
    conflict: Conflict,
    project: ProjectPath,
}

impl ConflictDialog {
    pub(crate) fn new(project: &ProjectPath, conflict: Conflict) -> Self {
        return Self {
            conflict,
            project: project.clone(),
        };
    }
}

impl Content for ConflictDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: "conflict",
            main: self.conflict.main.to_owned(),
            title: self.conflict.title.to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(&mut self, ui: &mut egui::Ui) -> Body {
        ui.label(RichText::new(&self.conflict.commit).strong());
        ui.label(RichText::new(&self.conflict.summary).weak());
        ui.add_space(theme::SMALL);
        egui::ScrollArea::vertical()
            .max_height(LIST_H)
            .show(ui, |list| {
                for file in &self.conflict.files {
                    list.horizontal(|line| {
                        let color = line.visuals().warn_fg_color;
                        line.label(RichText::new(icons::CONFLICT).color(color));
                        line.add(egui::Label::new(file.to_string()).truncate());
                    });
                }
            });
        ui.add_space(theme::SMALL);
        let folder = folder_name(self.conflict.order.worktree());
        let text = format!(
            "Nothing has changed yet. \"{}\" puts the conflicts in the files of {folder}.",
            self.conflict.main
        );
        ui.label(RichText::new(text).weak());
        let request = Request::Resolve(self.project.clone(), self.conflict.order.clone());
        return Body {
            answer: Some(Answer::Run(request)),
            enter: Enter::Click,
        };
    }
}
