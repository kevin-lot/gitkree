//! The dialog of a change in the history of a branch: a message to write, or the confirmation of a move of pushed
//! commits. It writes nothing: the worker does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    RichText,
    TextEdit,
};
use git2::Oid;
use gitkree_core::git::{
    self,
    RepoSnapshot,
};
use gitkree_core::rewrite::{
    Edit,
    Order,
};
use gitkree_exit::OrNone as _;

use crate::rebase_dialog::pushed_warning;
use crate::theme;

const MESSAGE_MIN_H: f32 = 60.0;
const MESSAGE_ROWS: usize = 8;
/// The height of the window that the message leaves to the rest of the dialog.
const REST_H: f32 = 260.0;
const WIDTH: f32 = 520.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    Run(Order),
}

pub(crate) struct RewriteDialog {
    /// The text field takes the focus on the first frame.
    is_new: bool,
    order: Order,
    project: PathBuf,
    /// The number of the commits to write again that a remote has.
    pushed: usize,
}

impl RewriteDialog {
    pub(crate) fn new(project: &Path, snap: &RepoSnapshot, order: Order) -> Self {
        return Self {
            is_new: true,
            pushed: pushed(snap, &order),
            order,
            project: project.to_path_buf(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Esc closes it.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "rewrite").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        let Texts { button, title } = texts(&self.order.edit);
        theme::title(ui, title);
        ui.label(RichText::new(format!("On the branch {}", self.order.branch)).weak());
        let is_ready = match text_mut(&mut self.order.edit) {
            None => true,
            Some(text) => {
                // A long message must not push the buttons out of the window
                let height = (ui.ctx().content_rect().height() - REST_H).max(MESSAGE_MIN_H);
                let field = egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |area| {
                        return area.add(
                            TextEdit::multiline(text)
                                .desired_rows(MESSAGE_ROWS)
                                .desired_width(f32::INFINITY),
                        );
                    })
                    .inner;
                if self.is_new {
                    field.request_focus();
                }
                !text.trim().is_empty()
            }
        };
        self.is_new = false;
        if self.pushed > 0 {
            ui.label(pushed_warning(self.pushed));
        }
        let mut answer = None;
        theme::end_buttons(ui, |line| {
            if line
                .add_enabled(is_ready, theme::main_button(button))
                .clicked()
            {
                answer = Some(Answer::Run(self.order.clone()));
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }
}

/// The texts of the dialog that depend on the change.
struct Texts {
    button: &'static str,
    title: String,
}

/// The number of the commits that the change writes again and that a remote has. A revert only adds a commit.
pub(crate) fn pushed(snap: &RepoSnapshot, order: &Order) -> usize {
    let oldest = match &order.edit {
        Edit::Message { commit, .. } | Edit::MoveUp(commit) => Some(*commit),
        Edit::MoveDown(commit) => parent(snap, *commit),
        Edit::Revert { .. } => None,
        Edit::Squash { oldest, .. } => Some(*oldest),
    };
    return oldest
        .and_then(|oid| return parent(snap, oid))
        .map_or(0, |base| return snap.pushed_count(order.tip, base));
}

fn parent(snap: &RepoSnapshot, oid: Oid) -> Option<Oid> {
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
        Edit::Message { commit, .. } => (format!("Message of {}", git::short_id(*commit)), "Save"),
        Edit::MoveDown(commit) => (format!("Move {} down", git::short_id(*commit)), "Move"),
        Edit::MoveUp(commit) => (format!("Move {} up", git::short_id(*commit)), "Move"),
        Edit::Revert { commit, .. } => (format!("Revert {}", git::short_id(*commit)), "Revert"),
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
    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        oid,
        snapshot,
    };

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
        assert_eq!(count(Edit::MoveDown(oid(3))), 1, "2 moves up");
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
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 500.0));
        let long = "line\n".repeat(200);
        for (text, expected) in [(" ", false), ("better", true), (long.as_str(), true)] {
            let edit = Edit::Message {
                commit: oid(3),
                text: text.to_owned(),
            };
            let mut shown = RewriteDialog::new(Path::new("/wt/shop"), &snap, order(edit.clone()));
            let ctx = theme::tests::context();
            let mut frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    events,
                    screen_rect: Some(screen),
                    ..egui::RawInput::default()
                };
                let mut answer = None;
                let mut output = ctx.run_ui(input, |ui| answer = shown.show(ui.ctx()));
                let place = output
                    .shapes
                    .iter()
                    .find(|clipped| {
                        return matches!(&clipped.shape, egui::Shape::Text(found) if found.galley.text() == "Save");
                    })
                    .map(|clipped| return clipped.shape.visual_bounding_rect().center());
                // egui stops the test when nothing draws the textures
                output.textures_delta.clear();
                return (answer, place);
            };
            frame(Vec::new());
            frame(Vec::new());
            let pos = frame(Vec::new()).1.unwrap();
            assert!(screen.contains(pos), "{pos}");
            let button = |pressed| {
                return egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                    pos,
                    pressed,
                };
            };
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            let (answer, _) = frame(vec![button(false)]);
            let run = expected.then(|| return Answer::Run(order(edit)));
            assert_eq!(answer, run, "{text}");
        }
    }
}
