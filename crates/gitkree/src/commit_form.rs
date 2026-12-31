//! The form under the staged files: the message of the commit and its button.

use std::mem;

use eframe::egui;
use eframe::egui::RichText;
use git2::Oid;
use gitkree_core::commit::Order;
use gitkree_core::names::BranchName;

use crate::button;
use crate::button::EndButtons;
use crate::button::EndChoice;
use crate::button::OtherButton;
use crate::message_field::MessageField;
use crate::rebase_dialog::pushed_warning;
use crate::theme;
use gitkree_core::paths::WorktreePath;

/// The most height of the messages of a commit that fails.
const ERROR_H: f32 = 96.0;
/// The height that a long message leaves: the line of the button, a separator, and the title and 2 files of each list.
const REST_H: f32 = button::HEIGHT + 6.0 * theme::ROW_H + 4.0 * theme::MEDIUM;

/// What the user does with the staged files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Commit(Order),
    /// Its message. Empty when the user wrote none.
    Stash(String),
}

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
    /// The end of the commit or of the stash. One that fails keeps its message for the next try, and an amend gives back
    /// the message of the new commit.
    pub(crate) fn finish(
        &mut self,
        error: Option<String>,
    ) {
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

    /// Shows the form, and gives what the user asks for. Without a branch, no commit is possible.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        worktree: &WorktreePath,
        place: &Place<'_>,
    ) -> Option<Asked> {
        let branch = place.branch;
        let id = egui::Id::unique(("commit message", worktree));
        let ButtonTexts { hint, text } = button_texts(self.is_amend());
        let missing = self.missing(place);
        let can_commit = missing.is_none() && !self.is_running;
        let is_entered = MessageField {
            hint: "Commit message",
            id,
            is_enabled: !self.is_running,
            is_new: false,
            space_h: ui.available_height() - REST_H,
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
            other: Some(self.stash_button(place)),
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
                        area.add(egui::Label::new(RichText::new(error).monospace().color(color)).extend());
                    });
            }
        }
        let asked = match choice {
            Some(EndChoice::Other) => Asked::Stash(self.message.trim().to_owned()),
            Some(EndChoice::Main) => self.order(),
            None if can_commit && is_entered => self.order(),
            None | Some(EndChoice::Cancel) => return None,
        };
        self.error = None;
        self.is_running = true;
        return Some(asked);
    }

    /// The box that replaces the last commit. A branch without a commit has it only to leave an amend.
    fn amend_choice(
        &mut self,
        ui: &mut egui::Ui,
        place: &Place<'_>,
    ) {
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
    fn missing(
        &self,
        place: &Place<'_>,
    ) -> Option<&'static str> {
        if self.is_running {
            return Some("The commit or the stash is in progress");
        }
        if place.branch.is_none() {
            return Some("The worktree has no branch: create one first");
        }
        if !place.has_staged {
            return Some("Stage a file first");
        }
        return self.message.trim().is_empty().then_some("Write a message first");
    }

    fn order(&self) -> Asked {
        return Asked::Commit(Order {
            amended: self.amended,
            message: self.message.clone(),
        });
    }

    /// Starts an amend with the message of the last commit, or goes back to the new commit.
    fn set_amend(
        &mut self,
        last: Option<&Last<'_>>,
    ) {
        self.amended = last.map(|commit| return commit.oid);
        match last {
            None => self.message = mem::take(&mut self.put_aside),
            Some(commit) => {
                let old = commit.message.trim_end().to_owned();
                self.put_aside = mem::replace(&mut self.message, old);
            }
        }
    }

    /// The button that puts the staged files in a stash. The message of an amend is the one of a commit.
    const fn stash_button(
        &self,
        place: &Place<'_>,
    ) -> OtherButton<'static> {
        let missing = match (
            self.is_running,
            self.is_amend(),
            place.has_staged,
        ) {
            (true, _, _) => Some("The commit or the stash is in progress"),
            (false, true, _) => Some("Uncheck \"amend\" first"),
            (false, false, false) => Some("Stage a file first"),
            (false, false, true) => None,
        };
        let hint = match missing {
            None => "Put the staged files in a stash, with or without a message",
            Some(reason) => reason,
        };
        return OtherButton {
            hint,
            is_ready: missing.is_none(),
            text: "Stash",
        };
    }

    /// The warning of an amend of a commit that a remote has.
    fn warning(
        &self,
        place: &Place<'_>,
    ) -> Option<String> {
        let is_pushed = self.is_amend() && place.last.as_ref().is_some_and(|last| return last.is_pushed);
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
    use eframe::egui::Key;
    use eframe::egui::Modifiers;
    use egui_kittest::Harness;
    use std::path::Path;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::paint;
    use crate::screen::show;

    /// What the form shows.
    struct Form<'place> {
        draft: Draft,
        place: Place<'place>,
    }

    #[test]
    fn a_long_branch_name_does_not_make_the_form_wider() {
        for branch in [
            "main".to_owned(),
            "long-name-".repeat(30),
        ] {
            let name = branch_name(&branch);
            let window = paint(WINDOW, 0.0, |ui, width| {
                ui.set_max_width(300.0);
                let block = ui.scope(|form| {
                    return Draft::default().show(
                        form,
                        &WorktreePath::new("/a"),
                        &on(Some(&name)),
                    );
                });
                *width = block.response.rect.width();
            });
            let width = window.state().data;
            assert!(width <= 300.5, "{branch} {width}");
        }
    }

    #[test]
    fn an_amend_has_the_last_message_and_gives_the_new_one_back() {
        let oid = Oid::from_bytes(&[1; 20]).unwrap();
        let main = branch_name("main");
        let place = Place {
            branch: Some(&main),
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
        assert!(
            draft.warning(&place).is_some(),
            "a remote has it"
        );
        draft.set_amend(None);
        assert_eq!(draft.message, "feat: next");
        draft.set_amend(place.last.as_ref());
        let mut window = form(draft, place);
        focus(&mut window);
        let expected = Asked::Commit(Order {
            amended: Some(oid),
            message: "feat: old".to_owned(),
        });
        assert_eq!(enter(&mut window), [expected]);
        let shown = &mut window.state_mut().data.draft;
        shown.finish(None);
        assert!(!shown.is_amend() && shown.message == "feat: next");
    }

    #[test]
    fn an_amend_keeps_its_box_on_a_branch_without_a_commit() {
        let width = |amended: Option<Oid>| {
            let draft = Draft {
                amended,
                ..Draft::default()
            };
            let window = paint(
                WINDOW,
                (draft, 0.0),
                |ui, (shown, found)| {
                    let block = ui.horizontal(|line| shown.amend_choice(line, &on(Some(&branch_name("docs")))));
                    *found = block.response.rect.width();
                },
            );
            return window.state().data.1;
        };
        assert!(width(None) < 1.0, "nothing to amend");
        let amended = Some(Oid::from_bytes(&[1; 20]).unwrap());
        assert!(
            width(amended) > 1.0,
            "the user can leave the amend"
        );
    }

    /// Presses Ctrl+Enter, and gives the orders. A commit in progress has a spinner: its frames never stop.
    fn enter(window: &mut Harness<'_, Tested<Form<'_>, Asked>>) -> Vec<Asked> {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        window.run_ok();
        return window.state_mut().answers();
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

    fn focus(window: &mut Harness<'_, Tested<Form<'_>, Asked>>) {
        window.ctx.memory_mut(|memory| {
            memory.request_focus(egui::Id::unique((
                "commit message",
                Path::new("/a"),
            )));
        });
        window.run();
    }

    fn form(
        draft: Draft,
        place: Place<'_>,
    ) -> Harness<'_, Tested<Form<'_>, Asked>> {
        return show(
            WINDOW,
            Form { draft, place },
            |ui, shown| {
                return shown.draft.show(
                    ui,
                    &WorktreePath::new("/a"),
                    &shown.place,
                );
            },
        );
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
        let main = branch_name("main");
        let draft = Draft {
            error: Some("line\n".repeat(40)),
            message: "long\n".repeat(40),
            ..Draft::default()
        };
        let message = draft.message.clone();
        let mut window = form(draft, on(None));
        focus(&mut window);
        assert_eq!(enter(&mut window), [], "no branch");
        window.state_mut().data.place = Place {
            has_staged: false,
            ..on(Some(&main))
        };
        assert_eq!(enter(&mut window), [], "no staged file");
        window.state_mut().data.place = on(Some(&main));
        let expected = Asked::Commit(Order { amended: None, message });
        assert_eq!(
            enter(&mut window),
            [expected],
            "no line is added"
        );
        let shown = &window.state().data.draft;
        assert!(shown.is_running && shown.error.is_none());
        assert_eq!(enter(&mut window), [], "in progress");
    }

    #[test]
    fn show_stashes_the_staged_files_without_a_message_or_with_one() {
        let main = branch_name("main");
        for (message, expected) in [("", ""), ("new form\n", "new form")] {
            let draft = Draft {
                message: message.to_owned(),
                ..Draft::default()
            };
            let mut window = form(draft, on(Some(&main)));
            window.state_mut().data.place.has_staged = false;
            window.run();
            window.click_text("Stash");
            assert_eq!(
                window.state_mut().answers(),
                [],
                "no staged file"
            );
            window.state_mut().data.place.has_staged = true;
            window.run();
            window.click_text("Stash");
            let stash = Asked::Stash(expected.to_owned());
            assert_eq!(window.state_mut().answers(), [stash]);
            window.state_mut().data.draft.finish(None);
            assert_eq!(window.state().data.draft.message, "");
        }
    }
}
