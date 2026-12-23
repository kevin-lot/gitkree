//! The dialog of a new tag: its name, and the remote that gets it. It writes nothing: the worker does it.

use std::path::{
    Path,
    PathBuf,
};

use crate::window::{
    self,
    Answer,
    Body,
    Content,
    Enter,
    Layout,
};
use crate::worker::Request;
use eframe::egui::{
    self,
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

    /// The tag to create, or why the app refuses its name. An empty name gives none.
    fn order(&self) -> Option<Result<Order, String>> {
        let written = self.name.trim();
        if written.is_empty() {
            return None;
        }
        return Some(TagName::new(written).map_or_else(
            |InvalidName(name)| {
                let refusal = Refusal::InvalidName(name.clone());
                return Err(format!("Tag {name}: {refusal}"));
            },
            |name| {
                return Ok(Order {
                    at: self.at,
                    name,
                    remote: self.remote.clone(),
                });
            },
        ));
    }
}

impl Content for TagDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: "tag",
            main: "Create".to_owned(),
            title: format!("New tag at {}", git::short_id(self.at)),
            width: window::WIDTH,
        };
    }

    fn show(&mut self, ui: &mut egui::Ui) -> Body {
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
        let answer = self.order().map(|order| {
            let request = order.map(|valid| return Request::Tag(self.project.clone(), valid));
            return Answer::of(&self.project, request);
        });
        return Body {
            answer,
            enter: Enter::Field(field),
        };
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
            name: TagName::new("v1.0").unwrap(),
            remote: Some(remote_name("origin")),
        };
        assert_eq!(shown.order(), Some(Ok(expected)));
        "a b".clone_into(&mut shown.name);
        let refused = "Tag a b: a b is not a valid name for a tag".to_owned();
        assert_eq!(shown.order(), Some(Err(refused)));
    }
}
