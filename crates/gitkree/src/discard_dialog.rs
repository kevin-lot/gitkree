//! The confirmation of a discard. It writes nothing: the worker does it.

use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::discard::Effect;
use gitkree_core::discard::Order;
use gitkree_core::paths::ProjectPath;

use crate::button::Tone;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;

pub(crate) struct DiscardDialog {
    order: Order,
    project: ProjectPath,
}

impl DiscardDialog {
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

impl Content for DiscardDialog {
    fn layout(&self) -> Layout {
        let texts = texts(self.order.effect);
        return Layout {
            id: egui::Id::unique("discard"),
            main: texts.main.to_owned(),
            title: texts.title.to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        let texts = texts(self.order.effect);
        ui.label(format!(
            "{} {}",
            self.order.path, texts.result
        ));
        ui.label(RichText::new(texts.warning).weak());
        let request = Request::Discard(self.project.clone(), self.order.clone());
        return Body {
            answer: Some(Answer::Run(request)),
            // There is no undo
            enter: Enter::Click,
        };
    }

    fn tone(&self) -> Tone {
        return Tone::Danger;
    }
}

struct Texts {
    main: &'static str,
    /// The end of the sentence that starts with the path.
    result: &'static str,
    title: &'static str,
    warning: &'static str,
}

const fn texts(effect: Effect) -> Texts {
    let changes = Texts {
        main: "Discard",
        result: "goes back to the last commit.",
        title: "Discard changes",
        warning: "There is no undo: git has no copy of these changes.",
    };
    match effect {
        Effect::Delete => {
            return Texts {
                main: "Delete",
                result: "is new: gitkree deletes it from the disk.",
                title: "Delete file",
                warning: "There is no undo: git has no copy of this file.",
            };
        }
        Effect::LastCommit => return changes,
        Effect::Staged => {
            return Texts {
                result: "goes back to its staged version.",
                ..changes
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use gitkree_core::paths::RepoFilePath;
    use gitkree_core::paths::WorktreePath;

    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::WINDOW;
    use crate::screen::show;
    use crate::window::Window;

    #[test]
    fn the_dialog_tells_what_the_file_becomes() {
        let cases = [
            (
                Effect::Delete,
                "Delete file",
                "is new: gitkree deletes it from the disk.",
            ),
            (
                Effect::LastCommit,
                "Discard changes",
                "goes back to the last commit.",
            ),
            (
                Effect::Staged,
                "Discard changes",
                "goes back to its staged version.",
            ),
        ];
        for (effect, title, result) in cases {
            let order = Order {
                effect,
                path: RepoFilePath::new("cart.rs"),
                worktree: WorktreePath::new("/shop"),
            };
            let dialog = Window::new(DiscardDialog::new(
                &ProjectPath::new("/shop"),
                order,
            ));
            let window = show(WINDOW, dialog, |ui, shown| {
                return shown.show(ui.ctx());
            });
            assert!(window.has_text(title));
            assert!(window.has_text(&format!("cart.rs {result}")));
        }
    }
}
