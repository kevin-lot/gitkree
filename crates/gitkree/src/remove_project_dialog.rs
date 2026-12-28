//! The confirmation of the removal of a project from the list. It writes nothing: the app does it.

use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::paths::ProjectPath;

use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;

pub(crate) struct RemoveProjectDialog {
    name: String,
    project: ProjectPath,
}

impl RemoveProjectDialog {
    pub(crate) fn new(project: &ProjectPath, name: String) -> Self {
        return Self {
            name,
            project: project.clone(),
        };
    }
}

impl Content for RemoveProjectDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("remove_project"),
            main: "Remove".to_owned(),
            title: "Remove project".to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(&mut self, ui: &mut egui::Ui) -> Body {
        ui.label(format!("gitkree removes {} from the list.", self.name));
        ui.label(format!("The folder {} stays.", self.project));
        ui.label(RichText::new("\"Add repository…\" brings it back.").weak());
        return Body {
            answer: Some(Answer::RemoveProject(self.project.clone())),
            enter: Enter::Read,
        };
    }
}
