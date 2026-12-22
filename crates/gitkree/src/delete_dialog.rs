//! The confirmation of the deletion of a branch: it tells the commits that no other place has. It writes
//! nothing: the worker does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Key,
    RichText,
};
use git2::Oid;
use gitkree_core::delete::Unmerged;
use gitkree_core::git;

use crate::rebase_dialog::commits_text;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// Delete the branch, when its last commit is still this one.
    Run(Oid),
}

pub(crate) struct DeleteDialog {
    branch: String,
    /// True until the first frame ends: the Enter that opened the dialog does not confirm it.
    is_new: bool,
    project: PathBuf,
    unmerged: Unmerged,
}

impl DeleteDialog {
    pub(crate) fn branch(&self) -> &str {
        return &self.branch;
    }

    pub(crate) fn new(project: &Path, branch: String, unmerged: Unmerged) -> Self {
        return Self {
            branch,
            is_new: true,
            project: project.to_path_buf(),
            unmerged,
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Enter confirms, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal =
            egui::Modal::new(egui::Id::unique("delete")).show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        ui.heading(format!("Delete {}", self.branch));
        ui.label(loss_text(&self.unmerged));
        ui.label(
            RichText::new(format!(
                "The notification gives its last commit, {}: git branch {} {} brings it back.",
                git::short_id(self.unmerged.tip),
                self.branch,
                git::short_id(self.unmerged.tip)
            ))
            .weak(),
        );
        let is_entered = !self.is_new && ui.input(|input| return input.key_pressed(Key::Enter));
        self.is_new = false;
        let mut answer = None;
        ui.horizontal(|line| {
            if line.button("Delete").clicked() || is_entered {
                answer = Some(Answer::Run(self.unmerged.tip));
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }
}

/// What the deletion loses: the commits that only the branch has.
fn loss_text(unmerged: &Unmerged) -> String {
    if unmerged.count == 0 {
        return format!(
            "No commit is lost: all of them are in {} or in the upstream of the branch.",
            unmerged.main
        );
    }
    return format!(
        "{} of the branch are not in {} or in its upstream. Only the reflog keeps them after the \
         deletion.",
        commits_text(unmerged.count),
        unmerged.main
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_confirms_only_after_the_first_frame() {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        let mut shown = DeleteDialog::new(Path::new("/project"), "feature".to_owned(), unmerged());
        let ctx = egui::Context::default();
        let mut frame = || {
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Enter,
                    modifiers: egui::Modifiers::NONE,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                }],
                ..Default::default()
            };
            let mut answer = None;
            let mut output = ctx.run_ui(input, |ui| answer = shown.show(ui.ctx()));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return answer;
        };
        assert_eq!(frame(), None, "the Enter that opened the dialog");
        assert_eq!(frame(), Some(Answer::Run(tip)));
    }

    #[test]
    fn loss_text_gives_the_count_and_the_main_branch() {
        assert_eq!(
            loss_text(&unmerged()),
            "2 commits of the branch are not in main or in its upstream. Only the reflog keeps them \
             after the deletion."
        );
    }

    fn unmerged() -> Unmerged {
        return Unmerged {
            count: 2,
            main: "main".to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
    }
}
