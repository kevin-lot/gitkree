//! The dialog of a change in the history of a branch: a message to write, or the confirmation of a move of pushed
//! commits. It writes nothing: the worker does it.

use std::mem;

use eframe::egui;
use eframe::egui::RichText;
use git2::Oid;
use gitkree_core::git;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::rewrite::Edit;
use gitkree_core::rewrite::Order;
use gitkree_exit::OrNone as _;

use crate::message_field::MessageField;
use crate::rebase_dialog::pushed_warning;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;
use gitkree_core::paths::ProjectPath;

/// The height of the window that the message leaves to the rest of the dialog.
const REST_H: f32 = 260.0;
const WIDTH: f32 = 520.0;

pub(crate) struct RewriteDialog {
    /// The text field takes the focus on the first frame.
    is_new: bool,
    order: Order,
    project: ProjectPath,
    /// The number of the commits to write again that a remote has.
    pushed: usize,
}

impl RewriteDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        snap: &RepoSnapshot,
        order: Order,
    ) -> Self {
        return Self {
            is_new: true,
            pushed: pushed(snap, &order),
            order,
            project: project.clone(),
        };
    }
}

impl Content for RewriteDialog {
    fn layout(&self) -> Layout {
        let Texts { button, title } = texts(&self.order.edit);
        return Layout {
            id: egui::Id::unique("rewrite"),
            main: button.to_owned(),
            title,
            width: WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        ui.label(
            RichText::new(format!(
                "On the branch {}",
                self.order.branch
            ))
            .weak(),
        );
        let id = egui::Id::unique(("rewrite message", self.order.tip));
        let mut enter = Enter::Click;
        let is_ready = match text_mut(&mut self.order.edit) {
            None => true,
            Some(text) => {
                let field = MessageField {
                    hint: "",
                    id,
                    is_enabled: true,
                    is_new: mem::replace(&mut self.is_new, false),
                    // A long message must not push the buttons out of the window
                    space_h: ui.ctx().content_rect().height() - REST_H,
                };
                enter = Enter::Message(field.show(ui, text));
                !text.trim().is_empty()
            }
        };
        if self.pushed > 0 {
            ui.label(pushed_warning(self.pushed));
        }
        let request = Request::Rewrite(self.project.clone(), self.order.clone());
        return Body {
            answer: is_ready.then_some(Answer::Run(request)),
            enter,
        };
    }
}

/// The texts of the dialog that depend on the change.
struct Texts {
    button: &'static str,
    title: String,
}

/// The number of the commits that the change writes again and that a remote has. A revert only adds a commit.
pub(crate) fn pushed(
    snap: &RepoSnapshot,
    order: &Order,
) -> usize {
    let oldest = match &order.edit {
        Edit::Message { commit, .. } | Edit::MoveUp(commit) => Some(*commit),
        Edit::MoveDown(commit) => parent(snap, *commit),
        Edit::Revert { .. } => None,
        Edit::Squash { oldest, .. } => Some(*oldest),
    };
    return oldest.and_then(|oid| return parent(snap, oid)).map_or(0, |base| {
        return snap.pushed_count(order.tip, base);
    });
}

fn parent(
    snap: &RepoSnapshot,
    oid: Oid,
) -> Option<Oid> {
    let commit = snap.commit(oid).or_none()?;
    return commit.parents.first().copied();
}

/// The message that the user writes. A move has none.
const fn text_mut(edit: &mut Edit) -> Option<&mut String> {
    match edit {
        Edit::Message { text, .. } | Edit::Revert { text, .. } | Edit::Squash { text, .. } => {
            return Some(text);
        }
        Edit::MoveDown(_) | Edit::MoveUp(_) => return None,
    }
}

fn texts(edit: &Edit) -> Texts {
    let (title, button) = match edit {
        Edit::Message { commit, .. } => (
            format!("Message of {}", git::short_id(*commit)),
            "Save",
        ),
        Edit::MoveDown(commit) => (
            format!("Move {} down", git::short_id(*commit)),
            "Move",
        ),
        Edit::MoveUp(commit) => (
            format!("Move {} up", git::short_id(*commit)),
            "Move",
        ),
        Edit::Revert { commit, .. } => (
            format!("Revert {}", git::short_id(*commit)),
            "Revert",
        ),
        Edit::Squash { newest, oldest, .. } => {
            let title = format!(
                "Squash from {} to {}",
                git::short_id(*oldest),
                git::short_id(*newest)
            );
            (title, "Squash")
        }
    };
    return Texts { button, title };
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::oid;
    use crate::commit_menu::tests::snapshot;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::show;
    use crate::window::Window;

    #[test]
    fn ctrl_enter_confirms_and_enter_adds_a_line() {
        let snap = snapshot();
        let revert = |text: &str| {
            return order(Edit::Revert {
                commit: oid(3),
                text: text.to_owned(),
            });
        };
        let project = ProjectPath::new("/wt/shop");
        let dialog = RewriteDialog::new(&project, &snap, revert(""));
        let size = egui::vec2(800.0, 500.0);
        let mut window = show(
            size,
            Window::new(dialog),
            |ui, shown| {
                return shown.show(ui.ctx());
            },
        );
        let confirm = |shown: &mut Harness<'_, Tested<Window<RewriteDialog>, Answer>>| {
            shown.key_press_modifiers(
                egui::Modifiers::COMMAND,
                egui::Key::Enter,
            );
            shown.run_ok();
            return shown.state_mut().answers();
        };
        assert_eq!(confirm(&mut window), [], "no message");
        // The field has the focus from the first frame
        window.event(egui::Event::Text("undo".to_owned()));
        window.press(egui::Key::Enter);
        assert_eq!(window.state_mut().answers(), []);
        let run = Answer::Run(Request::Rewrite(
            project,
            revert("undo\n"),
        ));
        assert_eq!(confirm(&mut window), [run]);
    }

    fn order(edit: Edit) -> Order {
        return Order {
            branch: branch_name("shop-cart"),
            edit,
            tip: oid(4),
        };
    }

    #[test]
    fn pushed_counts_the_commits_that_are_written_again() {
        let snap = snapshot();
        let count = |edit: Edit| return pushed(&snap, &order(edit));
        assert_eq!(count(Edit::MoveUp(oid(3))), 0);
        assert_eq!(count(Edit::MoveDown(oid(4))), 0);
        assert_eq!(
            count(Edit::MoveDown(oid(3))),
            1,
            "2 moves up"
        );
        let text = String::new;
        assert_eq!(
            count(Edit::Revert {
                commit: oid(2),
                text: text()
            }),
            0
        );
        assert_eq!(
            count(Edit::Squash {
                newest: oid(4),
                oldest: oid(2),
                text: text()
            }),
            1
        );
    }

    #[test]
    fn the_button_needs_a_message() {
        let snap = snapshot();
        let size = egui::vec2(800.0, 500.0);
        let long = "line\n".repeat(200);
        for (text, expected) in [
            (" ", false),
            ("better", true),
            (long.as_str(), true),
        ] {
            let edit = Edit::Message {
                commit: oid(3),
                text: text.to_owned(),
            };
            let project = ProjectPath::new("/wt/shop");
            let dialog = RewriteDialog::new(&project, &snap, order(edit.clone()));
            let mut window = show(
                size,
                Window::new(dialog),
                |ui, shown| {
                    return shown.show(ui.ctx());
                },
            );
            let save = window.center("Save");
            assert!(
                save.x < size.x && save.y < size.y,
                "{save}"
            );
            window.click_at(save);
            let run = expected.then(|| return Answer::Run(Request::Rewrite(project, order(edit))));
            assert_eq!(
                window.state_mut().answers(),
                Vec::from_iter(run),
                "{text}"
            );
        }
    }
}
