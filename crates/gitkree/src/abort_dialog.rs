//! The confirmation of an abort: the files that the user resolved are lost. It writes nothing: the worker does it.

use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::paths::ProjectPath;
use gitkree_core::resolve::Order;

use crate::sidebar::folder_name;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;

pub(crate) struct AbortDialog {
    order: Order,
    project: ProjectPath,
}

impl AbortDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        order: Order,
    ) -> Self {
        return Self {
            order,
            project: project.clone(),
        };
    }
}

impl Content for AbortDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("abort"),
            main: "Abort".to_owned(),
            title: "Abort".to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        let folder = folder_name(self.order.worktree());
        ui.label(back_text(&self.order));
        ui.label(format!(
            "All the changes of {folder} that are not committed are lost, also the files that you resolved."
        ));
        ui.label(RichText::new(stays_text(&self.order)).weak());
        let request = Request::Resolve(self.project.clone(), self.order.clone());
        return Body {
            answer: Some(Answer::Run(request)),
            enter: Enter::Read,
        };
    }
}

/// What comes back.
fn back_text(order: &Order) -> String {
    return order.operation().map_or_else(
        || return "The files go back to the last commit. The stash stays.".to_owned(),
        |operation| {
            let name = operation.name();
            return format!("The branch goes back to its last commit before the {name}.");
        },
    );
}

/// What does not go away.
const fn stays_text(order: &Order) -> &'static str {
    match order.operation() {
        None => return "The files that git does not track stay, without the ones of the stash.",
        Some(_) => return "The files that git does not track stay.",
    }
}
