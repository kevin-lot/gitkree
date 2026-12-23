//! The dialog of a new tag: its name, and the remote that gets it. It writes nothing: the worker does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Key,
    TextEdit,
};
use git2::Oid;
use gitkree_core::git::{
    self,
    RepoSnapshot,
};
use gitkree_core::names::{
    InvalidName,
    RemoteName,
    TagName,
};
use gitkree_core::tag::{
    Order,
    Refusal,
};

use crate::button::{
    EndButtons,
    EndChoice,
};
use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    Create(Order),
    /// The app refuses the name: why.
    Refuse(String),
}

pub(crate) struct TagDialog {
    at: Oid,
    /// The text field takes the focus on the first frame.
    is_new: bool,
    name: String,
    project: PathBuf,
    /// The remote that gets the tag.
    remote: Option<RemoteName>,
    remotes: Vec<RemoteName>,
}

impl TagDialog {
    pub(crate) fn new(project: &Path, snap: &RepoSnapshot, at: Oid) -> Self {
        return Self {
            at,
            is_new: true,
            name: String::new(),
            project: project.to_path_buf(),
            remote: None,
            remotes: snap.settings.remotes.clone(),
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Enter creates the tag, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "tag").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    /// The answer of the button that creates the tag. An empty name gives none.
    fn answer(&self) -> Option<Answer> {
        let written = self.name.trim();
        if written.is_empty() {
            return None;
        }
        return Some(TagName::new(written).map_or_else(
            |InvalidName(name)| {
                let refusal = Refusal::InvalidName(name.clone());
                return Answer::Refuse(format!("Tag {name}: {refusal}"));
            },
            |name| {
                return Answer::Create(Order {
                    at: self.at,
                    name,
                    remote: self.remote.clone(),
                });
            },
        ));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        theme::title(ui, format!("New tag at {}", git::short_id(self.at)));
        let label = ui.label("Tag name");
        let field = ui
            .add(TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY))
            .labelled_by(label.id);
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        for remote in &self.remotes {
            let mut is_chosen = self.remote.as_ref() == Some(remote);
            if ui
                .checkbox(&mut is_chosen, format!("Push it to {remote}"))
                .changed()
            {
                self.remote = is_chosen.then(|| return remote.clone());
            }
        }
        let answered = self.answer();
        let is_entered =
            field.lost_focus() && ui.input(|input| return input.key_pressed(Key::Enter));
        if is_entered && answered.is_none() {
            field.request_focus();
        }
        let choice = EndButtons::new("Create", answered.is_some())
            .show(ui)
            .or_else(|| return is_entered.then_some(EndChoice::Main));
        match choice {
            None => return None,
            Some(EndChoice::Cancel) => return Some(Answer::Close),
            Some(EndChoice::Main) => return answered,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit_menu::tests::{
        oid,
        remote_name,
        snapshot,
    };

    #[test]
    fn answer_needs_a_name() {
        let mut shown = TagDialog::new(Path::new("/wt/shop"), &snapshot(), oid(4));
        assert_eq!(shown.answer(), None);
        " v1.0 ".clone_into(&mut shown.name);
        shown.remote = Some(remote_name("origin"));
        let expected = Order {
            at: oid(4),
            name: TagName::new("v1.0").unwrap(),
            remote: Some(remote_name("origin")),
        };
        assert_eq!(shown.answer(), Some(Answer::Create(expected)));
        "a b".clone_into(&mut shown.name);
        let refused = "Tag a b: a b is not a valid name for a tag".to_owned();
        assert_eq!(shown.answer(), Some(Answer::Refuse(refused)));
    }
}
