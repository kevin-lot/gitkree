//! The message of a commit in the details, when the user changes it. It writes nothing: the worker does it.

use eframe::egui::containers::menu::MenuButton;
use eframe::egui::{
    self,
    RichText,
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

use crate::button::{
    self,
    EndButtons,
    EndChoice,
};
use crate::commit_menu;
use crate::icons;
use crate::message_field::MessageField;
use crate::rebase_dialog::pushed_warning;
use crate::rewrite_dialog;
use crate::sidebar;
use crate::theme;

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
    /// The text field takes the focus on the next frame.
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
        snap: &RepoSnapshot,
        targets: &[Target],
        old: &str,
    ) -> Option<Answer> {
        let id = egui::Id::unique(("edit message", self.commit));
        let is_saving = self.saving.is_some();
        let field = MessageField {
            hint: "",
            id,
            is_enabled: !is_saving,
            rest_h: button::HEIGHT + theme::LARGE,
        }
        .show(ui, &mut self.text);
        if self.is_new {
            field.response.request_focus();
            self.is_new = false;
        }
        let target = self.target(targets);
        let pushed = target.map_or(0, |found| return found.pushed);
        if pushed > 0 {
            ui.label(pushed_warning(pushed));
        }
        let text = self.text.trim();
        let can_save = !is_saving && target.is_some() && !text.is_empty() && text != old.trim();
        let buttons = EndButtons {
            hint: Some("Write the commit again with this message (Ctrl+Enter)"),
            is_busy: is_saving,
            ..EndButtons::new("Save", can_save)
        };
        let mut chosen = None;
        let choice = buttons
            .show_after(ui, |left| {
                chosen = target.and_then(|found| return branch_choice(left, snap, targets, found));
            })
            .or_else(|| return (can_save && field.is_entered).then_some(EndChoice::Main));
        let is_cancelled = choice == Some(EndChoice::Cancel);
        let answer = choice
            .and(target)
            .map(|found| return Answer::Save(self.order(found)))
            .filter(|_| return !is_cancelled)
            .or_else(|| return is_cancelled.then_some(Answer::Cancel));
        if matches!(answer, Some(Answer::Save(_))) {
            self.saving = target.map(|found| return found.depth);
        }
        if chosen.is_some() {
            self.branch = chosen;
            // The user goes on with the text, or with Ctrl+Enter
            self.is_new = true;
        }
        return answer;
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

/// The branch that gets the message, on the left of the buttons. With more than one branch, a click on its name opens the
/// list of them, and this gives the one that the user chooses.
fn branch_choice(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    targets: &[Target],
    current: &Target,
) -> Option<BranchName> {
    ui.label(RichText::new("on").weak());
    let size = egui::vec2(sidebar::DOT_R * 2.0, button::HEIGHT);
    let (dot, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let color = sidebar::dot_color(ui.visuals(), snap, current.tip);
    ui.painter()
        .circle_filled(dot.center(), sidebar::DOT_R, color);
    let name = current.branch.as_str();
    // A long name must not hide the buttons
    if targets.len() < 2 {
        ui.add(egui::Label::new(name).truncate());
        return None;
    }
    // The name stays near its dot
    ui.spacing_mut().button_padding.x = theme::SMALL / 2.0;
    // Only the first text of a button gets shorter: the arrow stays
    let button = egui::Button::new((name, icons::CHOICES))
        .frame_when_inactive(false)
        .truncate();
    let (shown, list) = MenuButton::from_button(button).ui(ui, |menu| {
        theme::menu_rows(menu);
        menu.spacing_mut().button_padding.x = theme::SMALL;
        let mut chosen = None;
        for target in targets {
            let is_current = target.branch == current.branch;
            let row = menu.selectable_label(is_current, target.branch.as_str());
            if row.clicked() {
                chosen = Some(target.branch.clone());
            }
        }
        return chosen;
    });
    let is_cut = shown
        .intrinsic_size()
        .is_some_and(|full| return full.x > shown.rect.width() + 0.5);
    if is_cut {
        shown.on_hover_text(name);
    }
    return list.or_none()?.inner;
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::ClippedShape;
    use eframe::egui::{
        Key,
        Modifiers,
    };

    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        commit,
        oid,
        snapshot,
    };

    #[test]
    fn a_long_name_keeps_the_arrow_and_shows_in_a_tooltip() {
        let snap = snapshot();
        let long = "feat/a-very-long-name-of-a-branch-for-the-cart-of-the-shop";
        let all: Vec<Target> = [long, "feat/login"]
            .into_iter()
            .map(|name| {
                return Target {
                    branch: branch_name(name),
                    depth: 0,
                    pushed: 0,
                    tip: oid(4),
                };
            })
            .collect();
        let ctx = theme::tests::context();
        ctx.all_styles_mut(|style| {
            style.interaction.show_tooltips_only_when_still = false;
            style.interaction.tooltip_delay = 0.0;
        });
        let mut shown = MessageEdit::new(&commit(4, &[3]));
        let mut run = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                ui.set_max_width(360.0);
                shown.show(ui, &snap, &all, "message 4");
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return output.shapes.clone();
        };
        let place = |shapes: &[ClippedShape], wanted: &str| {
            return shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted && !text.galley.elided);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect());
        };
        run(Vec::new());
        let shapes = run(Vec::new());
        let arrow = place(&shapes, icons::CHOICES).unwrap();
        let cancel = place(&shapes, "Cancel").unwrap();
        assert!(arrow.right() < cancel.left(), "{arrow} {cancel}");
        assert_eq!(place(&shapes, long), None, "the line has no space for it");
        // The first frame of a tooltip only measures it
        run(vec![egui::Event::PointerMoved(arrow.center())]);
        run(Vec::new());
        let hovered = run(Vec::new());
        assert!(place(&hovered, long).is_some(), "the tooltip");
    }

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
        let mut output = ctx.run_ui(input, |ui| {
            answer = shown.show(ui, &snapshot(), targets, old);
        });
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

    #[test]
    fn the_list_of_the_branches_changes_the_one_that_gets_the_message() {
        let snap = snapshot();
        let mut all = targets(&snap, oid(3));
        all.push(Target {
            branch: branch_name("feat/login"),
            depth: 2,
            pushed: 0,
            tip: oid(6),
        });
        let ctx = theme::tests::context();
        let mut shown = MessageEdit::new(&commit(3, &[2]));
        "better".clone_into(&mut shown.text);
        let mut run = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut answer = None;
            let mut output = ctx.run_ui(input, |ui| {
                ui.set_max_width(360.0);
                answer = shown.show(ui, &snap, &all, "message 3");
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return (answer, output.shapes.clone());
        };
        run(Vec::new());
        for wanted in ["shop-cart", "feat/login"] {
            // The first frame of a menu only measures it
            run(Vec::new());
            let (_, shapes) = run(Vec::new());
            let pos = shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center())
                .unwrap();
            for pressed in [true, false] {
                run(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        modifiers: Modifiers::NONE,
                        pos,
                        pressed,
                    },
                ]);
            }
        }
        // The field has the focus again
        run(Vec::new());
        let order = Order {
            branch: branch_name("feat/login"),
            edit: Edit::Message {
                commit: oid(3),
                text: "better".to_owned(),
            },
            tip: oid(6),
        };
        assert_eq!(run(enter()).0, Some(Answer::Save(order)));
    }
}
