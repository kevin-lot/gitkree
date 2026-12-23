//! The message of a commit in the details, when the user changes it. It writes nothing: the worker does it.

use eframe::egui::{
    self,
    Frame,
    Key,
    Modifiers,
    RichText,
    Stroke,
    TextEdit,
};
use git2::Oid;
use gitkree_core::git::{
    CommitRow,
    RepoSnapshot,
};
use gitkree_core::names::BranchName;
use gitkree_core::rewrite::{
    Edit,
    Order,
};
use gitkree_exit::OrNone as _;

use crate::button;
use crate::commit_menu;
use crate::rebase_dialog::pushed_warning;
use crate::rewrite_dialog;
use crate::theme;

/// The most height of the message. A longer one scrolls.
const FIELD_H: f32 = 260.0;
const FIELD_ROWS: usize = 6;

/// What the user does with the message.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Cancel,
    Save(Order),
}

/// The place of a commit that gets a new id, with the commits after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Follow {
    /// The number of the commits after it in the branch.
    pub depth: usize,
    pub new_tip: Oid,
    pub old: Oid,
}

impl Follow {
    /// The new id of the commit, when the snapshot has it.
    pub(crate) fn find(&self, snap: &RepoSnapshot) -> Option<Oid> {
        let mut commit = snap.commit(self.new_tip).or_none()?;
        for _ in 0..self.depth {
            let parent = commit.parents.first().or_none()?;
            commit = snap.commit(*parent).or_none()?;
        }
        return Some(commit.oid);
    }
}

#[derive(Debug)]
pub(crate) struct MessageEdit {
    /// The branch to change, when the user chose one.
    branch: Option<BranchName>,
    commit: Oid,
    /// The text field takes the focus on the first frame.
    is_new: bool,
    /// The number of the commits after this one, during the write.
    saving: Option<usize>,
    text: String,
}

impl MessageEdit {
    pub(crate) const fn commit(&self) -> Oid {
        return self.commit;
    }

    /// The write is refused: the text stays for the next try.
    pub(crate) const fn fail(&mut self) {
        self.saving = None;
    }

    /// Where the commit is after the write.
    pub(crate) fn follow(&self, new_tip: Oid) -> Option<Follow> {
        return self.saving.map(|depth| {
            return Follow {
                depth,
                new_tip,
                old: self.commit,
            };
        });
    }

    pub(crate) fn new(commit: &CommitRow) -> Self {
        return Self {
            branch: None,
            commit: commit.oid,
            is_new: true,
            saving: None,
            text: commit.message.trim_end().to_owned(),
        };
    }

    /// Shows the text field and its buttons. `targets` are the branches that can get the message.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        targets: &[Target],
        old: &str,
    ) -> Option<Answer> {
        let id = egui::Id::unique(("edit message", self.commit));
        // Before the field: it would add a line
        let is_entered = ui.memory(|memory| return memory.has_focus(id))
            && ui.input_mut(|input| return input.consume_key(Modifiers::COMMAND, Key::Enter));
        let is_saving = self.saving.is_some();
        let visuals = ui.visuals();
        // The frame is around the scroll area: a long message does not move it
        let field = Frame::new()
            .fill(visuals.window_fill)
            .stroke(Stroke::new(1.0, theme::BLUE))
            .corner_radius(theme::RADIUS)
            .inner_margin(theme::FIELD_MARGIN)
            .show(ui, |frame| {
                let area = egui::ScrollArea::vertical().id_salt(id).max_height(FIELD_H);
                let text = TextEdit::multiline(&mut self.text)
                    .desired_rows(FIELD_ROWS)
                    .desired_width(f32::INFINITY)
                    .frame(Frame::NONE)
                    .id(id);
                return area
                    .show(frame, |inside| return inside.add_enabled(!is_saving, text))
                    .inner;
            })
            .inner;
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        if targets.len() > 1 {
            self.branch_choice(ui, targets);
        }
        let target = self.target(targets);
        let pushed = target.map_or(0, |found| return found.pushed);
        if pushed > 0 {
            ui.label(pushed_warning(pushed));
        }
        let text = self.text.trim();
        let can_save = !is_saving && target.is_some() && !text.is_empty() && text != old.trim();
        let mut answer = None;
        theme::end_buttons(ui, |line| {
            let save = line
                .add_enabled(can_save, button::main("Save"))
                .on_hover_text("Write the commit again with this message (Ctrl+Enter)");
            if can_save && (save.clicked() || is_entered) {
                answer = target.map(|found| return Answer::Save(self.order(found)));
            }
            if line
                .add_enabled(!is_saving, button::normal("Cancel"))
                .clicked()
            {
                answer = Some(Answer::Cancel);
            }
            if is_saving {
                line.spinner();
            }
            let left = egui::Layout::left_to_right(egui::Align::Center);
            line.with_layout(left, |start| on_branch(start, targets));
        });
        if matches!(answer, Some(Answer::Save(_))) {
            self.saving = target.map(|found| return found.depth);
        }
        return answer;
    }

    /// The branch that gets the message. The user chooses when more than one worktree has the commit.
    fn branch_choice(&mut self, ui: &mut egui::Ui, targets: &[Target]) {
        let chosen = self
            .target(targets)
            .map(|target| return target.branch.clone());
        ui.horizontal_wrapped(|line| {
            line.label(RichText::new("On the branch").weak());
            for target in targets {
                let is_chosen = chosen.as_ref() == Some(&target.branch);
                if line
                    .selectable_label(is_chosen, target.branch.as_str())
                    .clicked()
                {
                    self.branch = Some(target.branch.clone());
                }
            }
        });
    }

    fn order(&self, target: &Target) -> Order {
        return Order {
            branch: target.branch.clone(),
            edit: Edit::Message {
                commit: self.commit,
                text: self.text.clone(),
            },
            tip: target.tip,
        };
    }

    /// The branch that the user chose, else the first one.
    fn target<'list>(&self, targets: &'list [Target]) -> Option<&'list Target> {
        return targets
            .iter()
            .find(|target| return Some(&target.branch) == self.branch.as_ref())
            .or_else(|| return targets.first());
    }
}

/// A checked out branch that can get a new message for a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub branch: BranchName,
    /// The number of the commits after this one in the branch.
    pub depth: usize,
    /// The number of the commits to write again that a remote has.
    pub pushed: usize,
    pub tip: Oid,
}

/// The branches that can get a new message for a commit: a merge after it is in the way.
pub(crate) fn targets(snap: &RepoSnapshot, commit: Oid) -> Vec<Target> {
    return snap
        .items
        .iter()
        .filter_map(|item| {
            let branch = commit_menu::checked_out(snap, item).or_none()?;
            let line = snap.commit_line(item.tip, commit).or_none()?;
            let order = Order {
                branch,
                edit: Edit::Message {
                    commit,
                    text: String::new(),
                },
                tip: item.tip,
            };
            return Some(Target {
                pushed: rewrite_dialog::pushed(snap, &order),
                branch: order.branch,
                depth: line.len().saturating_sub(1),
                tip: item.tip,
            });
        })
        .collect();
}

/// The name of the only branch that can get the message. A long name must not hide the buttons.
fn on_branch(ui: &mut egui::Ui, targets: &[Target]) {
    match targets {
        [target] => {
            let text = RichText::new(format!("on {}", target.branch)).weak();
            ui.add(egui::Label::new(text).truncate());
        }
        [] | [_, _, ..] => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        commit,
        oid,
        snapshot,
    };

    #[test]
    fn a_save_needs_a_new_text_and_a_branch() {
        let snap = snapshot();
        let all = targets(&snap, oid(3));
        let old = "message 3\n";
        for (text, branches, expected) in [
            ("better", all.as_slice(), true),
            ("better", &[], false),
            (" \n", &all, false),
            ("message 3", &all, false),
        ] {
            let ctx = theme::tests::context();
            let mut shown = MessageEdit::new(&commit(3, &[2]));
            text.clone_into(&mut shown.text);
            frame(&ctx, &mut shown, branches, old, Vec::new());
            let answer = frame(&ctx, &mut shown, branches, old, enter());
            let order = Order {
                branch: branch_name("shop-cart"),
                edit: Edit::Message {
                    commit: oid(3),
                    text: text.to_owned(),
                },
                tip: oid(4),
            };
            assert_eq!(answer, expected.then_some(Answer::Save(order)), "{text}");
            let again = frame(&ctx, &mut shown, branches, old, enter());
            assert_eq!(again, None, "one time");
            let follow = Follow {
                depth: 1,
                new_tip: oid(9),
                old: oid(3),
            };
            assert_eq!(shown.follow(oid(9)), expected.then_some(follow));
            shown.fail();
            assert_eq!((shown.follow(oid(9)), shown.text.as_str()), (None, text));
        }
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
    fn follow_finds_the_commit_below_the_new_tip() {
        let snap = snapshot();
        let find = |depth: usize, tip: u8| {
            let follow = Follow {
                depth,
                new_tip: oid(tip),
                old: oid(8),
            };
            return follow.find(&snap);
        };
        assert_eq!(find(0, 4), Some(oid(4)));
        assert_eq!(find(2, 4), Some(oid(2)));
        assert_eq!(find(0, 9), None, "not loaded yet");
    }

    fn frame(
        ctx: &egui::Context,
        shown: &mut MessageEdit,
        targets: &[Target],
        old: &str,
        events: Vec<egui::Event>,
    ) -> Option<Answer> {
        let input = egui::RawInput {
            events,
            ..egui::RawInput::default()
        };
        let mut answer = None;
        let mut output = ctx.run_ui(input, |ui| answer = shown.show(ui, targets, old));
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        return answer;
    }

    #[test]
    fn targets_are_the_checked_out_branches_without_a_merge_in_the_way() {
        let snap = snapshot();
        let of = |id: u8| {
            return targets(&snap, oid(id))
                .into_iter()
                .map(|target| return (target.branch, target.depth, target.pushed))
                .collect::<Vec<_>>();
        };
        assert_eq!(of(3), [(branch_name("shop-cart"), 1, 0)]);
        assert_eq!(of(2), [(branch_name("shop-cart"), 2, 1)], "a remote has it");
        assert_eq!(of(5), [], "fix/typo has no worktree");
    }
}
