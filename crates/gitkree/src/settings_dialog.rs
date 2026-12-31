//! The dialog that changes a setting of a project: the name of a branch, its upstream, or the URL of
//! `origin`. It writes nothing: the worker does it.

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
use eframe::egui::RichText;
use git2::Oid;
use gitkree_core::git;
use gitkree_core::git::ItemKind;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::BranchName;
use gitkree_core::names::RemoteUrl;
use gitkree_core::names::Upstream;
use gitkree_core::paths::ProjectPath;
use gitkree_core::settings::Change;

/// The height of the list of the remote branches.
const CHOICES_H: f32 = 200.0;

/// The setting that the dialog changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    /// The name of a new branch at a commit, and the name of the branch that it starts from when the user
    /// dragged one.
    Create(Oid, Option<String>),
    Origin,
    /// The name of a local branch.
    Rename(BranchName),
    /// The upstream of a local branch.
    Upstream(BranchName),
}

pub(crate) struct SettingsDialog {
    /// The remote branches, for an upstream.
    choices: Vec<String>,
    field: Field,
    /// The value that the repository has.
    initial: String,
    /// The project, as the app knows it.
    project: ProjectPath,
    text: NameField,
}

impl SettingsDialog {
    pub(crate) fn new(
        project: &ProjectPath,
        snap: &RepoSnapshot,
        field: Field,
    ) -> Self {
        let initial = match &field {
            Field::Create(..) => String::new(),
            Field::Origin => snap.settings.origin.clone().unwrap_or_default(),
            Field::Rename(branch) => branch.to_string(),
            Field::Upstream(branch) => snap.settings.upstreams.get(branch).map_or_default(Upstream::to_string),
        };
        let (choices, text) = match &field {
            Field::Create(..) | Field::Origin | Field::Rename(_) => (Vec::new(), initial.clone()),
            Field::Upstream(branch) => {
                let same = format!("origin/{branch}");
                let text = match initial.as_str() {
                    "" => same.clone(),
                    known => known.to_owned(),
                };
                (remote_branches(snap, &same), text)
            }
        };
        return Self {
            choices,
            field,
            initial,
            project: project.clone(),
            text: NameField::new(text),
        };
    }

    /// The change to write, or why the app refuses the name. A value that does not change, or an empty name or
    /// URL, gives none. An empty upstream removes it.
    fn change(&self) -> Option<Result<Change, InputError>> {
        let text = self.text.written();
        if text == self.initial {
            return None;
        }
        let filled = (!text.is_empty()).then(|| return text.to_owned());
        match &self.field {
            Field::Create(at, _) => {
                return filled.map(|written| {
                    return with_name(&written, |name| {
                        return Change::Create { at: *at, name };
                    });
                });
            }
            Field::Origin => {
                return filled.map(|url| {
                    return RemoteUrl::new(&url).map(Change::Origin).map_err(InputError::Url);
                });
            }
            Field::Rename(from) => {
                return filled.map(|written| {
                    return with_name(&written, |to| {
                        return Change::Rename { from: from.clone(), to };
                    });
                });
            }
            Field::Upstream(branch) => {
                return Some(Ok(Change::Upstream {
                    branch: branch.clone(),
                    upstream: filled.map(Upstream::new),
                }));
            }
        }
    }

    /// The list of the remote branches: a click puts the name in the text field, and gives it the
    /// focus again for Enter.
    fn choice_list(
        &mut self,
        ui: &mut egui::Ui,
        field: &egui::Response,
    ) {
        egui::ScrollArea::vertical()
            .max_height(CHOICES_H)
            .auto_shrink([false, true])
            .show(ui, |list| {
                for choice in &self.choices {
                    if list.selectable_label(self.text.written() == choice, choice).clicked() {
                        self.text.text_mut().clone_from(choice);
                        field.request_focus();
                    }
                }
            });
    }

    fn texts(&self) -> Texts {
        let (title, hint) = match &self.field {
            Field::Create(at, from) => (
                create_title(*at, from.as_deref()),
                "No worktree changes: double-click the branch to switch to it.",
            ),
            Field::Origin => (
                "Remote origin".to_owned(),
                "The URL of the repository. A separate push URL (pushurl) stays the same.",
            ),
            Field::Rename(branch) => (
                format!("Rename {branch}"),
                "The branch of the remote keeps its name.",
            ),
            Field::Upstream(branch) => (
                format!("Upstream of {branch}"),
                "The branch can be missing on the remote: the first push creates it. Empty: no upstream.",
            ),
        };
        return Texts { hint, title };
    }
}

impl Content for SettingsDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("settings"),
            main: save_label(&self.field).to_owned(),
            title: self.texts().title,
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        let Texts { hint, title } = self.texts();
        ui.label(RichText::new(hint).weak());
        let field = self.text.show(ui).accessible_name(title);
        if !self.choices.is_empty() {
            self.choice_list(ui, &field);
        }
        let answer = self.change().map(|change| {
            let request = change.map(|valid| return Request::Set(self.project.clone(), valid));
            return Answer::of(&self.project, request);
        });
        return Body {
            answer,
            enter: Enter::Field(field),
        };
    }
}

/// The texts of the dialog that depend on the setting.
struct Texts {
    hint: &'static str,
    title: String,
}

fn create_title(
    at: Oid,
    from: Option<&str>,
) -> String {
    return from.map_or_else(
        || {
            return format!(
                "Create a branch at {}",
                git::short_id(at)
            );
        },
        |branch| return format!("New branch from {branch}"),
    );
}

/// The names of the remote branches, `first` before the others.
fn remote_branches(
    snap: &RepoSnapshot,
    first: &str,
) -> Vec<String> {
    let mut names: Vec<String> = snap
        .items
        .iter()
        .filter(|item| return item.kind == ItemKind::RemoteBranch)
        .map(|item| return item.name.clone())
        .collect();
    names.sort_by_key(|name| return name != first);
    return names;
}

/// The text of the button that writes the value.
const fn save_label(field: &Field) -> &'static str {
    match field {
        Field::Create(..) => return "Create",
        Field::Origin | Field::Rename(_) | Field::Upstream(_) => return "Save",
    }
}

/// The change with the name that the user wrote.
fn with_name(
    written: &str,
    change: impl FnOnce(BranchName) -> Change,
) -> Result<Change, InputError> {
    return BranchName::new(written).map(change).map_err(InputError::Branch);
}

#[cfg(test)]
mod tests {
    use gitkree_core::names::InvalidName;
    use gitkree_core::names::InvalidUrl;
    use gitkree_core::names::Upstream;
    use gitkree_core::paths::GitFolder;
    use std::collections::HashMap;

    use std::path::PathBuf;

    use eframe::egui::Key;

    use egui_kittest::Harness;
    use git2::Oid;
    use gitkree_core::git::Item;
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::item_key;
    use crate::commit_menu::tests::remote_name;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::show;
    use crate::window::Window;

    const URL: &str = "git@example.invalid:me/repo.git";

    #[test]
    fn a_click_on_a_choice_keeps_the_focus_of_the_field() {
        let mut window = window(Field::Upstream(branch_name("feature")));
        window.click_text("origin/main");
        window.press(Key::Enter);
        let expected = Change::Upstream {
            branch: branch_name("feature"),
            upstream: Some(Upstream::new("origin/main")),
        };
        assert_eq!(
            window.state_mut().answers(),
            [set(expected)]
        );
    }

    #[test]
    fn a_dialog_starts_with_the_value_of_the_repository() {
        let text = |field: Field| return dialog(field).text.written().to_owned();
        assert_eq!(text(Field::Origin), URL);
        assert_eq!(
            text(Field::Rename(branch_name("main"))),
            "main"
        );
        assert_eq!(
            text(Field::Upstream(branch_name("main"))),
            "origin/main"
        );
        let free = dialog(Field::Upstream(branch_name("feature")));
        assert_eq!(
            free.text.written(),
            "origin/feature",
            "the same name on origin"
        );
        assert_eq!(
            free.choices,
            ["origin/feature", "origin/main"]
        );
        assert!(
            free.change().is_some(),
            "a new upstream"
        );
    }

    #[test]
    fn change_is_none_without_a_new_value_and_refuses_a_name() {
        let written = |field: Field, text: &str| {
            let mut shown = dialog(field);
            text.clone_into(shown.text.text_mut());
            return shown.change();
        };
        let (rename, upstream) = (
            Field::Rename(branch_name("main")),
            Field::Upstream(branch_name("main")),
        );
        assert_eq!(written(rename.clone(), " main "), None);
        assert_eq!(written(rename, " "), None);
        assert_eq!(written(Field::Origin, URL), None);
        let at = Oid::from_bytes(&[2; 20]).unwrap();
        assert_eq!(
            written(Field::Create(at, None), " "),
            None
        );
        let created = Change::Create {
            at,
            name: branch_name("fix"),
        };
        assert_eq!(
            written(Field::Create(at, None), " fix "),
            Some(Ok(created))
        );
        let refused = Err(InputError::Branch(InvalidName(
            "a b".to_owned(),
        )));
        assert_eq!(
            written(Field::Create(at, None), "a b"),
            Some(refused)
        );
        assert_eq!(written(Field::Origin, ""), None);
        let wrong_url = InputError::Url(InvalidUrl);
        assert_eq!(
            wrong_url.to_string(),
            "the URL is empty, or has a character that is not valid"
        );
        assert_eq!(
            written(Field::Origin, "-x"),
            Some(Err(wrong_url))
        );
        assert_eq!(
            written(upstream.clone(), "origin/main"),
            None
        );
        let removed = Change::Upstream {
            branch: branch_name("main"),
            upstream: None,
        };
        assert_eq!(written(upstream, ""), Some(Ok(removed)));
    }

    fn dialog(field: Field) -> SettingsDialog {
        let item = |name: &str| {
            return Item {
                divergence: None,
                is_rewritten: false,
                key: item_key(&format!("refs/remotes/{name}")),
                kind: ItemKind::RemoteBranch,
                name: name.to_owned(),
                tip: Oid::from_bytes(&[1; 20]).unwrap(),
                worktree: None,
            };
        };
        let snap = RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: GitFolder::new(""),
            graph: Layout::default(),
            index: HashMap::new(),
            items: vec![
                item("origin/main"),
                item("origin/feature"),
            ],
            name: String::new(),
            path: ProjectPath::new(PathBuf::new()),
            settings: Settings {
                origin: Some(URL.to_owned()),
                remotes: vec![remote_name("origin")],
                upstreams: HashMap::from([(
                    branch_name("main"),
                    Upstream::new("origin/main"),
                )]),
                ..Settings::default()
            },
            stashes: Vec::new(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: Vec::new(),
        };
        return SettingsDialog::new(
            &ProjectPath::new("/project"),
            &snap,
            field,
        );
    }

    #[test]
    fn enter_writes_the_text_and_esc_closes() {
        let mut window = window(Field::Rename(branch_name("main")));
        window.press(Key::Enter);
        assert_eq!(
            window.state_mut().answers(),
            [],
            "the same name"
        );
        window.event(egui::Event::Text("x".to_owned()));
        window.press(Key::Enter);
        let rename = Change::Rename {
            from: branch_name("main"),
            to: branch_name("mainx"),
        };
        assert_eq!(
            window.state_mut().answers(),
            [set(rename)]
        );
        window.press(Key::Escape);
        assert_eq!(
            window.state_mut().answers(),
            [Answer::Close]
        );
    }

    fn set(change: Change) -> Answer {
        return Answer::Run(Request::Set(
            ProjectPath::new("/project"),
            change,
        ));
    }

    fn window(field: Field) -> Harness<'static, Tested<Window<SettingsDialog>, Answer>> {
        return show(
            WINDOW,
            Window::new(dialog(field)),
            |ui, shown| {
                return shown.show(ui.ctx());
            },
        );
    }
}
