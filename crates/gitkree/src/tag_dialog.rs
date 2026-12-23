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
use gitkree_core::names::RemoteName;
use gitkree_core::tag::Order;

use crate::theme;

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    Create(Order),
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

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        theme::title(ui, format!("New tag at {}", git::short_id(self.at)));
        ui.label("Tag name");
        let field = ui.add(TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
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
        let order = self.order();
        let is_entered =
            field.lost_focus() && ui.input(|input| return input.key_pressed(Key::Enter));
        if is_entered && order.is_none() {
            field.request_focus();
        }
        let mut answer = None;
        theme::end_buttons(ui, |line| {
            let create = line.add_enabled(order.is_some(), theme::main_button("Create"));
            if create.clicked() || is_entered {
                answer = order.map(Answer::Create);
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// The tag to create. An empty name gives none.
    fn order(&self) -> Option<Order> {
        let name = self.name.trim();
        return (!name.is_empty()).then(|| {
            return Order {
                at: self.at,
                name: name.to_owned(),
                remote: self.remote.clone(),
            };
        });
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
    fn order_needs_a_name() {
        let mut shown = TagDialog::new(Path::new("/wt/shop"), &snapshot(), oid(4));
        assert_eq!(shown.order(), None);
        " v1.0 ".clone_into(&mut shown.name);
        shown.remote = Some(remote_name("origin"));
        let expected = Order {
            at: oid(4),
            name: "v1.0".to_owned(),
            remote: Some(remote_name("origin")),
        };
        assert_eq!(shown.order(), Some(expected));
    }
}
