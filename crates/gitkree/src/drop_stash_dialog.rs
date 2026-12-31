//! The confirmation of the deletion of a stash. It writes nothing: the worker does it.

use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::paths::ProjectPath;
use gitkree_core::stash::Order;
use gitkree_core::stash::Stash;

use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;

pub(crate) struct DropStashDialog {
    project: ProjectPath,
    stash: Stash,
}

impl DropStashDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        stash: Stash,
    ) -> Self {
        return Self {
            project: project.clone(),
            stash,
        };
    }
}

impl Content for DropStashDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("drop_stash"),
            main: "Drop".to_owned(),
            title: "Drop stash".to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        ui.label(format!(
            "gitkree deletes the stash \"{}\".",
            self.stash.name
        ));
        let undo = "The notification gives the command that brings it back.";
        ui.label(RichText::new(undo).weak());
        let request = Request::Stash(
            self.project.clone(),
            Order::Drop(self.stash.clone()),
        );
        return Body {
            answer: Some(Answer::Run(request)),
            enter: Enter::Read,
        };
    }
}
