//! The window of a dialog: its title, its buttons, and the rules for Enter and for Esc.

use std::mem;

use eframe::egui;
use eframe::egui::Key;

use crate::button::EndButtons;
use crate::button::EndChoice;
use crate::button::Tone;
use crate::options_dialog::Options;
use crate::theme;
use crate::worker::Request;
use gitkree_core::checkout::SwitchError;
use gitkree_core::names::InvalidName;
use gitkree_core::names::InvalidUrl;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::ScannedFolder;
use gitkree_core::settings;
use gitkree_core::tag;

/// The most height of a list in a dialog: a longer one scrolls.
pub(crate) const LIST_H: f32 = 160.0;
/// The width of most of the dialogs.
pub(crate) const WIDTH: f32 = 420.0;

/// What is different in each dialog. A dialog writes nothing in the repository: the worker does it.
pub(crate) trait Content {
    /// What the first frame asks for.
    fn ask(&mut self) -> Option<Request> {
        return None;
    }

    /// False when the main button only closes the dialog.
    fn has_cancel(&self) -> bool {
        return true;
    }

    fn layout(&self) -> Layout;

    /// Draws the content between the title and the buttons.
    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body;

    /// The look of the main button.
    fn tone(&self) -> Tone {
        return Tone::Normal;
    }
}

/// What the app does after a frame of a dialog. Only `Ask` keeps the dialog open.
#[derive(Debug, PartialEq)]
pub(crate) enum Answer {
    /// Ask the worker for what the dialog must show.
    Ask(Request),
    Close,
    /// Tell why the app refuses the text of the user.
    Refuse {
        project: ProjectPath,
        reason: InputError,
    },
    Run(Request),
    Save(Options),
    SaveFolders(Vec<ScannedFolder>),
}

impl Answer {
    /// The answer of a text of the user: its request, or why the app refuses it.
    pub(crate) fn of(
        project: &ProjectPath,
        written: Result<Request, InputError>,
    ) -> Self {
        return written.map_or_else(
            |reason| {
                return Self::Refuse {
                    project: project.clone(),
                    reason,
                };
            },
            Self::Run,
        );
    }
}

/// What Enter does.
pub(crate) enum Enter {
    /// Nothing: the action needs a click.
    Click,
    /// Confirms in this text field. The field keeps the focus when there is no answer.
    Field(egui::Response),
    /// Adds a line in the message: Ctrl+Enter confirms. True when the user pressed it in this frame.
    Message(bool),
    /// Confirms what a frame before showed: not the Enter that opened the dialog.
    Read,
}

/// Why the app refuses a text of the user. The messages are those of the worker for the same names.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum InputError {
    #[error("{}", settings::WriteError::InvalidName(.0.0.clone()))]
    Branch(InvalidName),
    #[error("Tag {}: {}", .0.0, tag::Refusal::InvalidName(.0.0.clone()))]
    Tag(InvalidName),
    #[error(transparent)]
    Url(#[from] InvalidUrl),
    /// The name of the new branch of a worktree.
    #[error("No worktree: {}", SwitchError::InvalidName(.0.0.clone()))]
    Worktree(InvalidName),
}

/// What a frame of the content gives to its window.
pub(crate) struct Body {
    /// The answer of the main button. The button is off without it.
    pub answer: Option<Answer>,
    pub enter: Enter,
}

/// The texts of a window, and its size.
pub(crate) struct Layout {
    pub id: egui::Id,
    /// The text of the main button.
    pub main: String,
    pub title: String,
    pub width: f32,
}

/// A content in its window, over the window of the app.
pub(crate) struct Window<C> {
    content: C,
    /// The frame before showed the answer of the main button.
    is_read: bool,
}

impl<C: Content> Window<C> {
    pub(crate) const fn content(&self) -> &C {
        return &self.content;
    }

    pub(crate) const fn content_mut(&mut self) -> &mut C {
        return &mut self.content;
    }

    pub(crate) const fn new(content: C) -> Self {
        return Self {
            content,
            is_read: false,
        };
    }

    /// Esc, "Cancel" and a click out of the window close it.
    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<Answer> {
        let layout = self.content.layout();
        let modal = theme::modal(ctx, layout.id).show(ctx, |ui| {
            ui.set_width(layout.width);
            theme::title(ui, layout.title);
            return self.body(ui, &layout.main);
        });
        let closes = modal.should_close();
        return modal.inner.or_else(|| return closes.then_some(Answer::Close));
    }

    fn body(
        &mut self,
        ui: &mut egui::Ui,
        main: &str,
    ) -> Option<Answer> {
        let Body { answer, enter } = self.content.show(ui);
        let is_entered = self.is_entered(ui, &enter, answer.is_some());
        let buttons = EndButtons {
            has_cancel: self.content.has_cancel(),
            tone: self.content.tone(),
            ..EndButtons::new(main, answer.is_some())
        };
        let choice = buttons
            .show(ui)
            .or_else(|| return is_entered.then_some(EndChoice::Main));
        match choice {
            // No dialog has another button
            None | Some(EndChoice::Other) => return self.content.ask().map(Answer::Ask),
            Some(EndChoice::Cancel) => return Some(Answer::Close),
            Some(EndChoice::Main) => return answer,
        }
    }

    /// True when Enter confirms the dialog in this frame.
    fn is_entered(
        &mut self,
        ui: &egui::Ui,
        enter: &Enter,
        is_ready: bool,
    ) -> bool {
        let was_read = mem::replace(&mut self.is_read, is_ready);
        let is_pressed = ui.input(|input| return input.key_pressed(Key::Enter));
        match enter {
            Enter::Click => return false,
            Enter::Field(field) => {
                let is_entered = is_pressed && field.lost_focus();
                if is_entered && !is_ready {
                    field.request_focus();
                }
                return is_entered;
            }
            Enter::Message(is_entered) => return *is_entered,
            Enter::Read => return is_pressed && was_read,
        }
    }
}
