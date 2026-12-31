//! The message of a commit in the details, when the user changes it. It writes nothing: the worker does it.

use std::mem;

use eframe::egui;
use eframe::egui::RichText;
use eframe::egui::containers::menu::MenuButton;
use git2::Oid;
use gitkree_core::git::CommitRow;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::BranchName;
use gitkree_core::rewrite::Edit;
use gitkree_core::rewrite::Order;
use gitkree_exit::OrNone as _;

use crate::button;
use crate::button::EndButtons;
use crate::button::EndChoice;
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
    pub(crate) fn find(
        &self,
        snap: &RepoSnapshot,
    ) -> Option<Oid> {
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
    pub(crate) fn follow(
        &self,
        new_tip: Oid,
    ) -> Option<Follow> {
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
        let is_entered = MessageField {
            hint: "",
            id,
            is_enabled: !is_saving,
            is_new: mem::replace(&mut self.is_new, false),
            space_h: ui.available_height() - button::HEIGHT - theme::LARGE,
        }
        .show(ui, &mut self.text);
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
            .or_else(|| return (can_save && is_entered).then_some(EndChoice::Main));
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

    fn order(
        &self,
        target: &Target,
    ) -> Order {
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
    fn target<'list>(
        &self,
        targets: &'list [Target],
    ) -> Option<&'list Target> {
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
pub(crate) fn targets(
    snap: &RepoSnapshot,
    commit: Oid,
) -> Vec<Target> {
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
    ui.painter().circle_filled(dot.center(), sidebar::DOT_R, color);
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
    use eframe::egui::Key;
    use eframe::egui::Modifiers;
    use egui_kittest::Harness;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::commit;
    use crate::commit_menu::tests::oid;
    use crate::commit_menu::tests::snapshot;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::show;

    #[test]
    fn a_long_name_keeps_the_arrow_and_shows_in_a_tooltip() {
        let long = "feat/a-very-long-name-of-a-branch-for-the-cart-of-the-shop";
        let all = [long, "feat/login"].map(|name| {
            return Target {
                branch: branch_name(name),
                depth: 0,
                pushed: 0,
                tip: oid(4),
            };
        });
        let mut window = window(
            MessageEdit::new(&commit(4, &[3])),
            all.to_vec(),
            "message 4",
        );
        window.ctx.all_styles_mut(|style| {
            style.interaction.show_tooltips_only_when_still = false;
            style.interaction.tooltip_delay = 0.0;
        });
        let (arrow, cancel) = (
            window.rect(icons::CHOICES),
            window.rect("Cancel"),
        );
        assert!(
            arrow.right() < cancel.left(),
            "{arrow} {cancel}"
        );
        let is_whole = |shown: &Harness<'_, Tested<MessageEdit, Answer>>| {
            let texts = shown.painted();
            return texts.iter().any(|found| return found.text == long && !found.is_cut);
        };
        assert!(
            !is_whole(&window),
            "the line has no space for it"
        );
        window.move_to(arrow.center());
        assert!(is_whole(&window), "the tooltip");
    }

    #[test]
    fn a_save_needs_a_new_text_and_a_branch() {
        let all = targets(&snapshot(), oid(3));
        for (text, branches, expected) in [
            ("better", all.clone(), true),
            ("better", Vec::new(), false),
            (" \n", all.clone(), false),
            ("message 3", all, false),
        ] {
            let mut edit = MessageEdit::new(&commit(3, &[2]));
            text.clone_into(&mut edit.text);
            let mut window = window(edit, branches, "message 3\n");
            let order = Order {
                branch: branch_name("shop-cart"),
                edit: Edit::Message {
                    commit: oid(3),
                    text: text.to_owned(),
                },
                tip: oid(4),
            };
            let answers = Vec::from_iter(expected.then_some(Answer::Save(order)));
            assert_eq!(enter(&mut window), answers, "{text}");
            assert_eq!(enter(&mut window), [], "one time");
            let follow = Follow {
                depth: 1,
                new_tip: oid(9),
                old: oid(3),
            };
            let shown = &mut window.state_mut().data;
            assert_eq!(
                shown.follow(oid(9)),
                expected.then_some(follow)
            );
            shown.fail();
            assert_eq!(
                (
                    shown.follow(oid(9)),
                    shown.text.as_str()
                ),
                (None, text)
            );
        }
    }

    /// Presses Ctrl+Enter, and gives the answers. A save has a spinner: its frames never stop.
    fn enter(window: &mut Harness<'_, Tested<MessageEdit, Answer>>) -> Vec<Answer> {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        window.run_ok();
        return window.state_mut().answers();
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

    #[test]
    fn targets_are_the_checked_out_branches_without_a_merge_in_the_way() {
        let snap = snapshot();
        let of = |id: u8| {
            return targets(&snap, oid(id))
                .into_iter()
                .map(|target| {
                    return (
                        target.branch,
                        target.depth,
                        target.pushed,
                    );
                })
                .collect::<Vec<_>>();
        };
        assert_eq!(
            of(3),
            [(branch_name("shop-cart"), 1, 0)]
        );
        assert_eq!(
            of(2),
            [(branch_name("shop-cart"), 2, 1)],
            "a remote has it"
        );
        assert_eq!(of(5), [], "fix/typo has no worktree");
    }

    #[test]
    fn the_list_of_the_branches_changes_the_one_that_gets_the_message() {
        let mut all = targets(&snapshot(), oid(3));
        all.push(Target {
            branch: branch_name("feat/login"),
            depth: 2,
            pushed: 0,
            tip: oid(6),
        });
        let mut edit = MessageEdit::new(&commit(3, &[2]));
        "better".clone_into(&mut edit.text);
        let mut window = window(edit, all, "message 3");
        window.click_text("shop-cart");
        window.click_text("feat/login");
        let order = Order {
            branch: branch_name("feat/login"),
            edit: Edit::Message {
                commit: oid(3),
                text: "better".to_owned(),
            },
            tip: oid(6),
        };
        // The field has the focus again
        assert_eq!(
            enter(&mut window),
            [Answer::Save(order)]
        );
    }

    fn window(
        edit: MessageEdit,
        targets: Vec<Target>,
        old: &'static str,
    ) -> Harness<'static, Tested<MessageEdit, Answer>> {
        return show(
            egui::vec2(360.0, 600.0),
            edit,
            move |ui, shown| {
                return shown.show(ui, &snapshot(), &targets, old);
            },
        );
    }
}
