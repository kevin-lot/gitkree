//! The confirmation of the deletion of a tag: the user types its name. It writes nothing: the worker does it.

use eframe::egui;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::RemoteName;
use gitkree_core::names::TagName;
use gitkree_core::paths::ProjectPath;
use gitkree_core::tag::Deletion;

use crate::name_field::NameField;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;

pub(crate) struct DeleteTagDialog {
    project: ProjectPath,
    /// The remote that has the tags.
    remote: Option<RemoteName>,
    /// The tags of the commit: the typed name tells which one goes away.
    tags: Vec<TagName>,
    typed: NameField,
}

impl DeleteTagDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        snap: &RepoSnapshot,
        tags: Vec<TagName>,
    ) -> Self {
        return Self {
            project: project.clone(),
            remote: snap.settings.tags_remote().cloned(),
            tags,
            typed: NameField::new(String::new()),
        };
    }

    /// The deletion of the tag whose name is typed.
    fn order(&self) -> Option<Deletion> {
        let written = self.typed.written();
        return self.tags.iter().find(|tag| return tag.as_str() == written).map(|tag| {
            return Deletion {
                name: tag.clone(),
                remote: self.remote.clone(),
            };
        });
    }

    /// What the user must type.
    fn question(&self) -> String {
        match self.tags.as_slice() {
            [alone] => return format!("Type {alone} to confirm"),
            several => {
                let names: Vec<&str> = several.iter().map(TagName::as_str).collect();
                return format!(
                    "Type the name of the tag to delete: {}",
                    names.join(", ")
                );
            }
        }
    }

    fn title(&self) -> String {
        match self.tags.as_slice() {
            [alone] => return format!("Delete the tag {alone}"),
            _ => return "Delete a tag".to_owned(),
        }
    }
}

impl Content for DeleteTagDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("delete_tag"),
            main: self.remote.as_ref().map_or_else(
                || return "Delete".to_owned(),
                |remote| return format!("Delete on {remote}"),
            ),
            title: self.title(),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        if self.remote.is_some() {
            ui.label("The tag goes away for the whole team.");
        }
        let label = ui.label(self.question());
        self.typed.show(ui).labelled_by(label.id);
        let answer = self.order().map(|order| {
            return Answer::Run(Request::DeleteTag(
                self.project.clone(),
                order,
            ));
        });
        return Body {
            answer,
            enter: Enter::Click,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::snapshot;
    use crate::commit_menu::tests::tag_name;

    fn dialog(
        remotes: &[&str],
        tags: &[&str],
    ) -> DeleteTagDialog {
        let mut snap = snapshot();
        snap.settings.remotes = remotes.iter().copied().map(remote_name).collect();
        let names = tags.iter().copied().map(tag_name).collect();
        return DeleteTagDialog::new(
            &ProjectPath::new("/wt/shop"),
            &snap,
            names,
        );
    }

    #[test]
    fn order_is_the_tag_whose_name_is_typed() {
        let mut shown = dialog(
            &["fork", "origin"],
            &["meteok-v0.4.0", "podkast-v1.10.0"],
        );
        for typed in ["", "podkast", "v9"] {
            typed.clone_into(shown.typed.text_mut());
            assert_eq!(shown.order(), None, "{typed}");
        }
        " podkast-v1.10.0 ".clone_into(shown.typed.text_mut());
        let expected = Deletion {
            name: tag_name("podkast-v1.10.0"),
            remote: Some(remote_name("origin")),
        };
        assert_eq!(shown.order(), Some(expected));
    }

    #[test]
    fn texts_tell_the_tags_and_the_remote() {
        let alone = dialog(&["origin"], &["v1"]);
        assert_eq!(alone.question(), "Type v1 to confirm");
        assert_eq!(
            alone.layout().title,
            "Delete the tag v1"
        );
        assert_eq!(alone.layout().main, "Delete on origin");
        let several = dialog(&[], &["v1", "v2"]);
        assert_eq!(
            several.question(),
            "Type the name of the tag to delete: v1, v2"
        );
        assert_eq!(several.layout().title, "Delete a tag");
        assert_eq!(several.layout().main, "Delete");
    }
}
