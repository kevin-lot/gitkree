//! The form under the staged files: the message of the commit and its button.

use std::path::Path;

use eframe::egui::{
    self,
    Key,
    Modifiers,
    RichText,
    TextEdit,
};

/// The most height of the messages of a commit that fails.
const ERROR_H: f32 = 96.0;
/// The most height of the message. A longer one scrolls.
const FIELD_H: f32 = 76.0;

/// The commit that the user writes for a worktree.
#[derive(Debug, Default)]
pub(crate) struct Draft {
    /// All the messages of the last try, when it failed.
    error: Option<String>,
    is_running: bool,
    message: String,
}

impl Draft {
    /// The end of the commit. A commit that fails keeps its message for the next try.
    pub(crate) fn finish(&mut self, error: Option<String>) {
        if error.is_none() {
            *self = Self::default();
            return;
        }
        self.error = error;
        self.is_running = false;
    }

    /// The most height that the form takes.
    pub(crate) fn height(&self, ui: &egui::Ui) -> f32 {
        let gap = ui.spacing().item_spacing.y;
        let form_h = FIELD_H + ui.spacing().interact_size.y + gap * 3.0;
        return form_h + self.error.as_ref().map_or(0.0, |_| return ERROR_H + gap);
    }

    /// git reads the index again after the hooks: a file staged during them goes in the commit.
    pub(crate) const fn is_running(&self) -> bool {
        return self.is_running;
    }

    /// A commit in progress, for the tests of the panel.
    #[cfg(test)]
    pub(crate) fn running() -> Self {
        return Self {
            is_running: true,
            ..Self::default()
        };
    }

    /// Shows the form, and gives the message when the user commits. `branch` is the branch of the
    /// worktree: without one, no commit is possible.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        worktree: &Path,
        branch: Option<&str>,
    ) -> Option<String> {
        let id = egui::Id::unique(("commit message", worktree));
        let can_commit = branch.is_some() && !self.is_running && !self.message.trim().is_empty();
        // Before the field: it would add a line
        let is_entered = ui.memory(|memory| return memory.has_focus(id))
            && ui.input_mut(|input| return input.consume_key(Modifiers::COMMAND, Key::Enter));
        egui::ScrollArea::vertical()
            .id_salt(("commit field", worktree))
            .max_height(FIELD_H)
            .show(ui, |area| {
                area.add_enabled(
                    !self.is_running,
                    TextEdit::multiline(&mut self.message)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Commit message")
                        .id(id),
                );
            });
        let mut is_clicked = false;
        ui.horizontal(|line| {
            is_clicked = line
                .add_enabled(can_commit, egui::Button::new("Commit"))
                .on_hover_text("Commit the staged files (Ctrl+Enter)")
                .on_disabled_hover_text(disabled_hint(branch, self.is_running))
                .clicked();
            if self.is_running {
                line.spinner();
            }
            let place = branch.map_or_else(
                || return "no branch".to_owned(),
                |name| return format!("on {name}"),
            );
            // A long name must not make the panel wider
            line.add(egui::Label::new(RichText::new(place).weak()).truncate());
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
        if !can_commit || !(is_clicked || is_entered) {
            return None;
        }
        self.error = None;
        self.is_running = true;
        return Some(self.message.clone());
    }
}

/// Why the button does nothing.
const fn disabled_hint(branch: Option<&str>, is_running: bool) -> &'static str {
    if is_running {
        return "The commit is in progress";
    }
    if branch.is_none() {
        return "The worktree has no branch: create one first";
    }
    return "Write a message first";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    #[test]
    fn a_long_branch_name_does_not_make_the_form_wider() {
        let ctx = theme::tests::context();
        let mut widths = Vec::new();
        for branch in ["main".to_owned(), "long-name-".repeat(30)] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(300.0);
                let block = ui.scope(|form| {
                    return Draft::default().show(form, Path::new("/a"), Some(&branch));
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
            error: None,
            is_running: true,
            message: "feat: a".to_owned(),
        };
        draft.finish(Some("no key".to_owned()));
        assert_eq!(draft.message, "feat: a");
        assert!(!draft.is_running);
        draft.finish(None);
        assert!(draft.message.is_empty() && draft.error.is_none());
    }

    /// The size of the form, and the message that it gives.
    fn frame(
        ctx: &egui::Context,
        draft: &mut Draft,
        branch: Option<&str>,
        events: Vec<egui::Event>,
    ) -> (f32, Option<String>) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut shown = (0.0, None);
        let mut output = ctx.run_ui(input, |ui| {
            let top = ui.next_widget_position().y;
            let limit = draft.height(ui);
            let message = draft.show(ui, Path::new("/a"), branch);
            let used = ui.next_widget_position().y - top;
            assert!(used <= limit, "{used} is more than {limit}");
            shown = (used, message);
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        return shown;
    }

    #[test]
    fn show_commits_with_the_keyboard_once_and_only_on_a_branch() {
        let ctx = theme::tests::context();
        let mut draft = Draft {
            error: Some("line\n".repeat(40)),
            is_running: false,
            message: "long\n".repeat(40),
        };
        frame(&ctx, &mut draft, None, Vec::new());
        ctx.memory_mut(|memory| {
            memory.request_focus(egui::Id::unique(("commit message", Path::new("/a"))));
        });
        assert_eq!(frame(&ctx, &mut draft, None, enter()).1, None, "no branch");
        let message = draft.message.clone();
        let given = frame(&ctx, &mut draft, Some("main"), enter()).1;
        assert_eq!(given.as_deref(), Some(message.as_str()), "no line is added");
        assert!(draft.is_running && draft.error.is_none());
        let again = frame(&ctx, &mut draft, Some("main"), enter()).1;
        assert_eq!(again, None, "in progress");
    }
}
