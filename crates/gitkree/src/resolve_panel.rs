//! The panel of a rebase or of a stash that has a conflict: it takes the place of the commit form. The user resolves the
//! files in their IDE.

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::RichText;
use gitkree_core::resolve::Operation;
use gitkree_core::resolve::Progress;
use gitkree_core::stash::Stash;

use crate::button;
use crate::theme;

/// What put the conflicts in the files.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Cause<'snap> {
    /// The rebase, and the color of its branch.
    Operation(&'snap Progress, Color32),
    Stash(&'snap Stash),
    /// An action of a terminal, or a stash before a restart of the app.
    Unknown,
}

/// What the user asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Abort,
    Continue,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ResolvePanel<'snap> {
    pub cause: Cause<'snap>,
    /// The number of the files in conflict.
    pub conflicts: usize,
    /// A changed file is not staged: `git` does not continue.
    pub has_unstaged: bool,
    /// A step is in progress.
    pub is_busy: bool,
}

impl ResolvePanel<'_> {
    pub(crate) fn show(
        &self,
        ui: &mut egui::Ui,
    ) -> Option<Step> {
        match self.cause {
            Cause::Operation(progress, color) => {
                let name = progress.operation.title();
                theme::title(ui, format!("{name} in progress"));
                branch_text(ui, progress, color);
                commit_text(ui, progress);
            }
            Cause::Stash(stash) => {
                theme::title(ui, "Stash in progress");
                ui.label(RichText::new(&stash.name).weak());
                let text = "Resolve the files, then commit when you want";
                ui.label(RichText::new(text).weak());
            }
            Cause::Unknown => {
                theme::title(ui, "Conflicts");
                let text = "Resolve the files, then stage each one";
                ui.label(RichText::new(text).weak());
            }
        }
        return self.buttons(ui);
    }

    /// The buttons of the steps, from the right.
    fn buttons(
        &self,
        ui: &mut egui::Ui,
    ) -> Option<Step> {
        if matches!(self.cause, Cause::Unknown) {
            return None;
        }
        let mut step = None;
        ui.add_space(theme::SMALL);
        let size = egui::vec2(ui.available_width(), button::HEIGHT);
        let from_right = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, from_right, |line| {
            if matches!(self.cause, Cause::Operation(..)) {
                let missing = self.missing();
                let hint = missing.unwrap_or("Write the commit, then go on with the next ones");
                let go = line
                    .add_enabled(
                        missing.is_none() && !self.is_busy,
                        button::primary("Continue"),
                    )
                    .on_hover_text(hint)
                    .on_disabled_hover_text(hint);
                if go.clicked() {
                    step = Some(Step::Continue);
                }
            }
            let red = theme::ink(line.visuals(), theme::RED);
            let abort = button::normal(RichText::new("Abort").color(red));
            let end = line
                .add_enabled(!self.is_busy, abort)
                .on_hover_text("Put the files back, after a confirmation");
            if end.clicked() {
                step = Some(Step::Abort);
            }
            if self.is_busy {
                button::spinner(line);
            }
        });
        return step;
    }

    /// What the operation still needs.
    const fn missing(&self) -> Option<&'static str> {
        match (self.conflicts, self.has_unstaged) {
            (0, false) => return None,
            (0, true) => return Some("Stage the changed files first"),
            (_, _) => return Some("Resolve and stage the files in conflict first"),
        }
    }
}

/// The branch that gets the commits, and the place of a rebase.
fn branch_text(
    ui: &mut egui::Ui,
    progress: &Progress,
    color: Color32,
) {
    let name = progress.branch.as_ref().map_or_else(
        || return "detached HEAD".to_owned(),
        ToString::to_string,
    );
    let before = match progress.operation {
        Operation::CherryPick => Some("onto".to_owned()),
        Operation::Rebase => None,
        Operation::Revert => Some("on".to_owned()),
    };
    let after = progress.onto.as_ref().map(|onto| return format!("onto {onto}"));
    ui.horizontal_wrapped(|line| {
        weak_label(line, before);
        line.label(RichText::new(name).color(color));
        weak_label(line, after);
    });
}

/// The commit where the operation stopped.
fn commit_text(
    ui: &mut egui::Ui,
    progress: &Progress,
) {
    let place = progress.place().map_or_else(
        || return "Commit:".to_owned(),
        |[number, total]| return format!("Commit {number} of {total}:"),
    );
    ui.horizontal_wrapped(|line| {
        line.label(RichText::new(place).weak());
        line.label(progress.commit.as_deref().unwrap_or("no title"));
    });
}

fn weak_label(
    ui: &mut egui::Ui,
    text: Option<String>,
) {
    match text {
        None => {}
        Some(found) => {
            ui.label(RichText::new(found).weak());
        }
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::stash;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::show;

    #[test]
    fn a_rebase_continues_only_when_all_is_staged() {
        for (conflicts, has_unstaged, is_busy, expected) in [
            (1, false, false, None),
            (0, true, false, None),
            (0, false, true, None),
            (0, false, false, Some(Step::Continue)),
        ] {
            let mut window = window(conflicts, has_unstaged, is_busy);
            assert!(window.has_text("Commit 2 of 3:") && window.has_text("Count the items"));
            window.click_text("Continue");
            assert_eq!(
                window.state_mut().answers(),
                Vec::from_iter(expected)
            );
        }
        let mut stuck = window(1, true, false);
        stuck.click_text("Abort");
        assert_eq!(
            stuck.state_mut().answers(),
            [Step::Abort]
        );
    }

    #[test]
    fn a_stash_has_no_continue_and_an_unknown_cause_has_no_button() {
        for (is_known, buttons) in [
            (true, [true, false]),
            (false, [false, false]),
        ] {
            let shown = show(
                WINDOW,
                stash("form"),
                move |ui, found| {
                    let cause = if_known(is_known, found);
                    return ResolvePanel {
                        cause,
                        conflicts: 1,
                        has_unstaged: false,
                        is_busy: false,
                    }
                    .show(ui);
                },
            );
            let found = ["Abort", "Continue"].map(|text| return shown.has_text(text));
            assert_eq!(found, buttons);
        }
    }

    const fn if_known(
        is_known: bool,
        found: &Stash,
    ) -> Cause<'_> {
        if is_known {
            return Cause::Stash(found);
        }
        return Cause::Unknown;
    }

    fn window(
        conflicts: usize,
        has_unstaged: bool,
        is_busy: bool,
    ) -> Harness<'static, Tested<Progress, Step>> {
        let rebase = Progress {
            branch: Some(branch_name("feat/cart")),
            commit: Some("Count the items".to_owned()),
            number: 2,
            onto: Some("feat/login".to_owned()),
            operation: Operation::Rebase,
            total: 3,
        };
        return show(WINDOW, rebase, move |ui, found| {
            return ResolvePanel {
                cause: Cause::Operation(found, Color32::WHITE),
                conflicts,
                has_unstaged,
                is_busy,
            }
            .show(ui);
        });
    }
}
