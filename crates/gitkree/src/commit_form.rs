//! The form under the staged files: the message of the commit and its button.

use std::mem;
use std::path::Path;

use eframe::egui::{
    self,
    RichText,
};
use git2::Oid;
use gitkree_core::commit::Order;
use gitkree_core::names::BranchName;

use crate::button::{
    self,
    EndButtons,
};
use crate::message_field::MessageField;
use crate::rebase_dialog::pushed_warning;
use crate::theme;

/// The most height of the messages of a commit that fails.
const ERROR_H: f32 = 96.0;
/// The height that a long message leaves: the line of the button, a separator, and the title and 2 files of each list.
const REST_H: f32 = button::HEIGHT + 6.0 * theme::ROW_H + 4.0 * theme::MEDIUM;

/// The commit that the user writes for a worktree.
#[derive(Debug, Default)]
pub(crate) struct Draft {
    /// The last commit, when the new one replaces it.
    amended: Option<Oid>,
    /// All the messages of the last try, when it failed.
    error: Option<String>,
    is_running: bool,
    message: String,
    /// The message of the new commit, during an amend.
    put_aside: String,
}

impl Draft {
    /// The end of the commit. A commit that fails keeps its message for the next try, and an amend gives back
    /// the message of the new commit.
    pub(crate) fn finish(&mut self, error: Option<String>) {
        if error.is_none() {
            *self = Self {
                message: mem::take(&mut self.put_aside),
                ..Self::default()
            };
            return;
        }
        self.error = error;
        self.is_running = false;
    }

    pub(crate) const fn is_amend(&self) -> bool {
        return self.amended.is_some();
    }

    /// git reads the index again after the hooks: a file staged during them goes in the commit.
    pub(crate) const fn is_running(&self) -> bool {
        return self.is_running;
    }

    /// A long message, for the tests of the panel.
    #[cfg(test)]
    pub(crate) fn long() -> Self {
        return Self {
            message: "line\n".repeat(40),
            ..Self::default()
        };
    }

    /// A commit in progress, for the tests of the panel.
    #[cfg(test)]
    pub(crate) fn running() -> Self {
        return Self {
            is_running: true,
            ..Self::default()
        };
    }

    /// Shows the form, and gives the order when the user commits. Without a branch, no commit is possible.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        worktree: &Path,
        place: &Place<'_>,
    ) -> Option<Order> {
        let branch = place.branch;
        let id = egui::Id::unique(("commit message", worktree));
        let ButtonTexts { hint, text } = button_texts(self.is_amend());
        let missing = self.missing(place);
        let can_commit = missing.is_none() && !self.is_running;
        let field = MessageField {
            hint: "Commit message",
            id,
            is_enabled: !self.is_running,
            rest_h: REST_H,
        }
        .show(ui, &mut self.message);
        match self.warning(place) {
            None => {}
            Some(warning) => {
                ui.label(warning);
            }
        }
        let buttons = EndButtons {
            has_cancel: false,
            hint: Some(missing.unwrap_or(hint)),
            is_busy: self.is_running,
            ..EndButtons::new(text, can_commit)
        };
        let choice = buttons.show_after(ui, |left| {
            self.amend_choice(left, place);
            let on_branch = branch.map_or_else(
                || return "no branch".to_owned(),
                |name| return format!("on {name}"),
            );
            // A long name must not make the panel wider
            left.add(egui::Label::new(RichText::new(on_branch).weak()).truncate());
        });
        match &self.error {
            None => {}
            Some(error) => {
                egui::ScrollArea::both()
                    .id_salt(("commit error", worktree))
                    .max_height(ERROR_H)
                    .show(ui, |area| {
                        let color = area.visuals().error_fg_color;
                        area.add(
                            egui::Label::new(RichText::new(error).monospace().color(color))
                                .extend(),
                        );
                    });
            }
        }
        if !can_commit || !(choice.is_some() || field.is_entered) {
            return None;
        }
        self.error = None;
        self.is_running = true;
        return Some(Order {
            amended: self.amended,
            message: self.message.clone(),
        });
    }

    /// The box that replaces the last commit. A branch without a commit has it only to leave an amend.
    fn amend_choice(&mut self, ui: &mut egui::Ui, place: &Place<'_>) {
        if place.last.is_none() && !self.is_amend() {
            return;
        }
        let mut is_amend = self.is_amend();
        let response = ui
            .add_enabled(
                !self.is_running,
                egui::Checkbox::new(&mut is_amend, "amend"),
            )
            .on_hover_text("Add the staged files to the last commit, in place of a new commit");
        if response.changed() {
            self.set_amend(place.last.as_ref().filter(|_| return is_amend));
        }
    }

    /// What the commit still needs, for the tooltip of its button.
    fn missing(&self, place: &Place<'_>) -> Option<&'static str> {
        if self.is_running {
            return Some("The commit is in progress");
        }
        if place.branch.is_none() {
            return Some("The worktree has no branch: create one first");
        }
        if !place.has_staged {
            return Some("Stage a file first");
        }
        return self
            .message
            .trim()
            .is_empty()
            .then_some("Write a message first");
    }

    /// Starts an amend with the message of the last commit, or goes back to the new commit.
    fn set_amend(&mut self, last: Option<&Last<'_>>) {
        self.amended = last.map(|commit| return commit.oid);
        match last {
            None => self.message = mem::take(&mut self.put_aside),
            Some(commit) => {
                let old = commit.message.trim_end().to_owned();
                self.put_aside = mem::replace(&mut self.message, old);
            }
        }
    }

    /// The warning of an amend of a commit that a remote has.
    fn warning(&self, place: &Place<'_>) -> Option<String> {
        let is_pushed = self.is_amend()
            && place
                .last
                .as_ref()
                .is_some_and(|last| return last.is_pushed);
        return is_pushed.then(|| return pushed_warning(1));
    }
}

/// The last commit of the branch.
pub(crate) struct Last<'snap> {
    /// A remote has the commit.
    pub is_pushed: bool,
    pub message: &'snap str,
    pub oid: Oid,
}

/// Where the commit goes.
#[derive(Default)]
pub(crate) struct Place<'snap> {
    pub branch: Option<&'snap BranchName>,
    /// A commit needs a staged file, also an amend.
    pub has_staged: bool,
    /// None before the first commit.
    pub last: Option<Last<'snap>>,
}

struct ButtonTexts {
    /// The tooltip.
    hint: &'static str,
    text: &'static str,
}

const fn button_texts(is_amend: bool) -> ButtonTexts {
    if is_amend {
        return ButtonTexts {
            hint: "Replace the last commit: git commit --amend (Ctrl+Enter)",
            text: "Amend",
        };
    }
    return ButtonTexts {
        hint: "Commit the staged files (Ctrl+Enter)",
        text: "Commit",
    };
}

#[cfg(test)]
mod tests {
    use eframe::egui::{
        Key,
        Modifiers,
    };

    use super::*;
    use crate::commit_menu::tests::branch_name;

    #[test]
    fn a_long_branch_name_does_not_make_the_form_wider() {
        let ctx = theme::tests::context();
        let mut widths = Vec::new();
        for branch in ["main".to_owned(), "long-name-".repeat(30)] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(300.0);
                let block = ui.scope(|form| {
                    return Draft::default().show(
                        form,
                        Path::new("/a"),
                        &on(Some(&branch_name(&branch))),
                    );
                });
                widths.push(block.response.rect.width());
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
        }
        assert!(
            widths.iter().all(|width| return *width <= 300.5),
            "{widths:?}"
        );
    }

    #[test]
    fn an_amend_has_the_last_message_and_gives_the_new_one_back() {
        let oid = Oid::from_bytes(&[1; 20]).unwrap();
        let place = Place {
            branch: Some(&branch_name("main")),
            has_staged: true,
            last: Some(Last {
                is_pushed: true,
                message: "feat: old\n",
                oid,
            }),
        };
        let mut draft = Draft {
            message: "feat: next".to_owned(),
            ..Draft::default()
        };
        assert_eq!(draft.warning(&place), None);
        draft.set_amend(place.last.as_ref());
        assert_eq!(draft.message, "feat: old");
        assert!(draft.warning(&place).is_some(), "a remote has it");
        draft.set_amend(None);
        assert_eq!(draft.message, "feat: next");
        draft.set_amend(place.last.as_ref());
        let ctx = theme::tests::context();
        frame(&ctx, &mut draft, &place, Vec::new());
        ctx.memory_mut(|memory| {
            memory.request_focus(egui::Id::unique(("commit message", Path::new("/a"))));
        });
        let given = frame(&ctx, &mut draft, &place, enter()).unwrap();
        assert_eq!(
            (given.amended, given.message.as_str()),
            (Some(oid), "feat: old")
        );
        draft.finish(None);
        assert!(!draft.is_amend() && draft.message == "feat: next");
    }

    #[test]
    fn an_amend_keeps_its_box_on_a_branch_without_a_commit() {
        let mut draft = Draft::default();
        let width = |shown: &mut Draft| {
            let ctx = theme::tests::context();
            let mut found = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let block =
                    ui.horizontal(|line| shown.amend_choice(line, &on(Some(&branch_name("docs")))));
                found = block.response.rect.width();
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return found;
        };
        assert!(width(&mut draft) < 1.0, "nothing to amend");
        draft.amended = Some(Oid::from_bytes(&[1; 20]).unwrap());
        assert!(width(&mut draft) > 1.0, "the user can leave the amend");
    }

    fn enter() -> Vec<egui::Event> {
        return vec![egui::Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::COMMAND,
            physical_key: None,
            pressed: true,
            repeat: false,
        }];
    }

    #[test]
    fn finish_keeps_the_message_of_a_commit_that_fails() {
        let mut draft = Draft {
            is_running: true,
            message: "feat: a".to_owned(),
            ..Draft::default()
        };
        draft.finish(Some("no key".to_owned()));
        assert_eq!(draft.message, "feat: a");
        assert!(!draft.is_running);
        draft.finish(None);
        assert!(draft.message.is_empty() && draft.error.is_none());
    }

    /// Shows the form one time, and gives its order.
    fn frame(
        ctx: &egui::Context,
        draft: &mut Draft,
        place: &Place<'_>,
        events: Vec<egui::Event>,
    ) -> Option<Order> {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut order = None;
        let mut output = ctx.run_ui(input, |ui| {
            order = draft.show(ui, Path::new("/a"), place);
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        return order;
    }

    fn on(branch: Option<&BranchName>) -> Place<'_> {
        return Place {
            branch,
            has_staged: true,
            last: None,
        };
    }

    #[test]
    fn show_commits_with_the_keyboard_once_and_only_on_a_branch() {
        let ctx = theme::tests::context();
        let mut draft = Draft {
            error: Some("line\n".repeat(40)),
            message: "long\n".repeat(40),
            ..Draft::default()
        };
        frame(&ctx, &mut draft, &on(None), Vec::new());
        ctx.memory_mut(|memory| {
            memory.request_focus(egui::Id::unique(("commit message", Path::new("/a"))));
        });
        assert_eq!(
            frame(&ctx, &mut draft, &on(None), enter()),
            None,
            "no branch"
        );
        let main = branch_name("main");
        let unstaged = Place {
            has_staged: false,
            ..on(Some(&main))
        };
        let refused = frame(&ctx, &mut draft, &unstaged, enter());
        assert_eq!(refused, None, "no staged file");
        let message = draft.message.clone();
        let given = frame(&ctx, &mut draft, &on(Some(&branch_name("main"))), enter());
        let expected = Order {
            amended: None,
            message,
        };
        assert_eq!(given, Some(expected), "no line is added");
        assert!(draft.is_running && draft.error.is_none());
        let again = frame(&ctx, &mut draft, &on(Some(&branch_name("main"))), enter());
        assert_eq!(again, None, "in progress");
    }
}
