//! The dialog of a new tag: its name. The tag goes on `origin`. It writes nothing: the worker does it.

use crate::name_field::NameField;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::InputError;
use crate::window::Layout;
use crate::worker::Request;
use eframe::egui;
use git2::Oid;
use gitkree_core::git;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::RemoteName;
use gitkree_core::names::TagName;
use gitkree_core::paths::ProjectPath;
use gitkree_core::tag::Order;

pub(crate) struct TagDialog {
    at: Oid,
    name: NameField,
    project: ProjectPath,
    /// The remote that gets the tag.
    remote: Option<RemoteName>,
}

impl TagDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        snap: &RepoSnapshot,
        at: Oid,
    ) -> Self {
        return Self {
            at,
            name: NameField::new(String::new()),
            project: project.clone(),
            remote: snap.settings.tags_remote().cloned(),
        };
    }

    /// The tag to create, or why the app refuses its name. An empty name gives none.
    fn order(&self) -> Option<Result<Order, InputError>> {
        let written = self.name.written();
        if written.is_empty() {
            return None;
        }
        let order = TagName::new(written).map(|name| {
            return Order {
                at: self.at,
                name,
                remote: self.remote.clone(),
            };
        });
        return Some(order.map_err(InputError::Tag));
    }
}

impl Content for TagDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("tag"),
            main: self.remote.as_ref().map_or_else(
                || return "Create".to_owned(),
                |remote| return format!("Create on {remote}"),
            ),
            title: format!("New tag at {}", git::short_id(self.at)),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        let label = ui.label("Tag name");
        let field = self.name.show(ui).labelled_by(label.id);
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
    use gitkree_core::names::InvalidName;

    use super::*;
    use crate::commit_menu::tests::oid;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::snapshot;

    #[test]
    fn order_needs_a_name() {
        let mut snap = snapshot();
        snap.settings.remotes = vec![
            remote_name("fork"),
            remote_name("origin"),
        ];
        let mut shown = TagDialog::new(
            &ProjectPath::new("/wt/shop"),
            &snap,
            oid(4),
        );
        assert_eq!(shown.layout().main, "Create on origin");
        assert_eq!(shown.order(), None);
        " v1.0 ".clone_into(shown.name.text_mut());
        let expected = Order {
            at: oid(4),
            name: TagName::new("v1.0").unwrap(),
            remote: Some(remote_name("origin")),
        };
        assert_eq!(shown.order(), Some(Ok(expected)));
        "a b".clone_into(shown.name.text_mut());
        let refused = InputError::Tag(InvalidName("a b".to_owned()));
        assert_eq!(shown.order(), Some(Err(refused)));
    }
}
