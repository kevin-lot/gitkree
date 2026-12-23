//! The dialog that changes a setting of a project: the name of a branch, its upstream, or the URL of
//! `origin`. It writes nothing: the worker does it.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Key,
    RichText,
    TextEdit,
};
use git2::Oid;
use gitkree_core::git::{
    self,
    ItemKind,
    RepoSnapshot,
};
use gitkree_core::names::BranchName;
use gitkree_core::settings::{
    Change,
    WriteError,
};

use crate::button;
use crate::theme;

/// The height of the list of the remote branches.
const CHOICES_H: f32 = 200.0;
const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    /// The app refuses the text: why.
    Refuse(String),
    Write(Change),
}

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
    /// The text field takes the focus on the first frame.
    is_new: bool,
    /// The project, as the app knows it.
    project: PathBuf,
    text: String,
}

impl SettingsDialog {
    pub(crate) fn new(project: &Path, snap: &RepoSnapshot, field: Field) -> Self {
        let initial = match &field {
            Field::Create(..) => String::new(),
            Field::Origin => snap.settings.origin.clone().unwrap_or_default(),
            Field::Rename(branch) => branch.to_string(),
            Field::Upstream(branch) => snap
                .settings
                .upstreams
                .get(branch)
                .cloned()
                .unwrap_or_default(),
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
            is_new: true,
            project: project.to_path_buf(),
            text,
        };
    }

    pub(crate) fn project(&self) -> &Path {
        return &self.project;
    }

    /// Shows the dialog over the window. Enter writes the value, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "settings").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    /// The answer of the button that writes. A value that does not change, or an empty name or URL, gives none. An
    /// empty upstream removes it.
    fn answer(&self) -> Option<Answer> {
        let text = self.text.trim();
        if text == self.initial {
            return None;
        }
        let filled = (!text.is_empty()).then(|| return text.to_owned());
        match &self.field {
            Field::Create(at, _) => {
                return filled.map(|written| {
                    return with_name(written, |name| return Change::Create { at: *at, name });
                });
            }
            Field::Origin => return filled.map(|url| return Answer::Write(Change::Origin(url))),
            Field::Rename(from) => {
                return filled.map(|written| {
                    return with_name(written, |to| {
                        return Change::Rename {
                            from: from.clone(),
                            to,
                        };
                    });
                });
            }
            Field::Upstream(branch) => {
                return Some(Answer::Write(Change::Upstream {
                    branch: branch.clone(),
                    upstream: filled,
                }));
            }
        }
    }

    /// The list of the remote branches: a click puts the name in the text field, and gives it the
    /// focus again for Enter.
    fn choice_list(&mut self, ui: &mut egui::Ui, field: &egui::Response) {
        egui::ScrollArea::vertical()
            .max_height(CHOICES_H)
            .auto_shrink([false, true])
            .show(ui, |list| {
                for choice in &self.choices {
                    if list
                        .selectable_label(self.text == *choice, choice)
                        .clicked()
                    {
                        self.text.clone_from(choice);
                        field.request_focus();
                    }
                }
            });
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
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
        theme::title(ui, title);
        ui.label(RichText::new(hint).weak());
        let field = ui.add(TextEdit::singleline(&mut self.text).desired_width(f32::INFINITY));
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        let is_entered =
            field.lost_focus() && ui.input(|input| return input.key_pressed(Key::Enter));
        if !self.choices.is_empty() {
            self.choice_list(ui, &field);
        }
        let saved = self.answer();
        if is_entered && saved.is_none() {
            field.request_focus();
        }
        let mut answer = None;
        theme::end_buttons(ui, |line| {
            let save = line.add_enabled(saved.is_some(), button::main(save_label(&self.field)));
            if save.clicked() || is_entered {
                answer = saved;
            }
            if line.add(button::normal("Cancel")).clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }
}

fn create_title(at: Oid, from: Option<&str>) -> String {
    return from.map_or_else(
        || return format!("Create a branch at {}", git::short_id(at)),
        |branch| return format!("New branch from {branch}"),
    );
}

/// The names of the remote branches, `first` before the others.
fn remote_branches(snap: &RepoSnapshot, first: &str) -> Vec<String> {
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
fn with_name(written: String, change: impl FnOnce(BranchName) -> Change) -> Answer {
    match BranchName::new(&written) {
        Err(_) => return Answer::Refuse(WriteError::InvalidName(written).to_string()),
        Ok(name) => return Answer::Write(change(name)),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use git2::Oid;
    use gitkree_core::git::Item;
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        item_key,
        remote_name,
    };

    const URL: &str = "git@example.invalid:me/repo.git";

    #[test]
    fn a_click_on_a_choice_keeps_the_focus_of_the_field() {
        let ctx = theme::tests::context();
        let mut shown = dialog(Field::Upstream(branch_name("feature")));
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..egui::RawInput::default()
            };
            let mut answer = None;
            let mut output = ctx.run_ui(input, |ui| answer = shown.show(ui.ctx()));
            let place = output
                .shapes
                .iter()
                .map(|shape| return &shape.shape)
                .find(|shape| {
                    return matches!(shape, egui::Shape::Text(text) if text.galley.text() == "origin/main");
                })
                .map(|shape| return shape.visual_bounding_rect().center());
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return (answer, place);
        };
        frame(Vec::new());
        frame(Vec::new());
        let pos = frame(Vec::new()).1.unwrap();
        let button = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(vec![button(false)]);
        let (answer, _) = frame(vec![egui::Event::Key {
            key: Key::Enter,
            modifiers: egui::Modifiers::NONE,
            physical_key: None,
            pressed: true,
            repeat: false,
        }]);
        let expected = Change::Upstream {
            branch: branch_name("feature"),
            upstream: Some("origin/main".to_owned()),
        };
        assert_eq!(answer, Some(Answer::Write(expected)));
    }

    #[test]
    fn a_dialog_starts_with_the_value_of_the_repository() {
        let text = |field: Field| return dialog(field).text;
        assert_eq!(text(Field::Origin), URL);
        assert_eq!(text(Field::Rename(branch_name("main"))), "main");
        assert_eq!(text(Field::Upstream(branch_name("main"))), "origin/main");
        let free = dialog(Field::Upstream(branch_name("feature")));
        assert_eq!(free.text, "origin/feature", "the same name on origin");
        assert_eq!(free.choices, ["origin/feature", "origin/main"]);
        assert!(free.answer().is_some(), "a new upstream");
    }

    #[test]
    fn answer_is_none_without_a_new_value_and_refuses_a_name() {
        let written = |field: Field, text: &str| {
            let mut shown = dialog(field);
            text.clone_into(&mut shown.text);
            return shown.answer();
        };
        let (rename, upstream) = (
            Field::Rename(branch_name("main")),
            Field::Upstream(branch_name("main")),
        );
        assert_eq!(written(rename.clone(), " main "), None);
        assert_eq!(written(rename, " "), None);
        assert_eq!(written(Field::Origin, URL), None);
        let at = Oid::from_bytes(&[2; 20]).unwrap();
        assert_eq!(written(Field::Create(at, None), " "), None);
        let created = Change::Create {
            at,
            name: branch_name("fix"),
        };
        assert_eq!(
            written(Field::Create(at, None), " fix "),
            Some(Answer::Write(created))
        );
        let refused = Answer::Refuse("\"a b\" is not a valid branch name".to_owned());
        assert_eq!(written(Field::Create(at, None), "a b"), Some(refused));
        assert_eq!(written(Field::Origin, ""), None);
        assert_eq!(written(upstream.clone(), "origin/main"), None);
        let removed = Change::Upstream {
            branch: branch_name("main"),
            upstream: None,
        };
        assert_eq!(written(upstream, ""), Some(Answer::Write(removed)));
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
            git_dir: PathBuf::new(),
            graph: Layout::default(),
            index: HashMap::new(),
            items: vec![item("origin/main"), item("origin/feature")],
            name: String::new(),
            path: PathBuf::new(),
            settings: Settings {
                origin: Some(URL.to_owned()),
                remotes: vec![remote_name("origin")],
                upstreams: HashMap::from([(branch_name("main"), "origin/main".to_owned())]),
            },
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: Vec::new(),
        };
        return SettingsDialog::new(Path::new("/project"), &snap, field);
    }

    #[test]
    fn enter_writes_the_text_and_esc_closes() {
        let press = |key: Key| {
            return egui::Event::Key {
                key,
                modifiers: egui::Modifiers::NONE,
                physical_key: None,
                pressed: true,
                repeat: false,
            };
        };
        let answer = |events: &[egui::Event]| {
            let ctx = theme::tests::context();
            let mut shown = dialog(Field::Rename(branch_name("main")));
            let mut last = None;
            // The first frames measure the dialog and give the focus to the field
            let frames = [None, None].into_iter().chain(events.iter().map(Some));
            for event in frames {
                let input = egui::RawInput {
                    events: event.cloned().into_iter().collect(),
                    ..egui::RawInput::default()
                };
                let mut output = ctx.run_ui(input, |ui| last = shown.show(ui.ctx()));
                // egui stops the test when nothing draws the textures
                output.textures_delta.clear();
            }
            return last;
        };
        assert_eq!(answer(&[press(Key::Enter)]), None, "the same name");
        assert_eq!(answer(&[press(Key::Escape)]), Some(Answer::Close));
        let typed = egui::Event::Text("x".to_owned());
        match answer(&[typed, press(Key::Enter)]) {
            Some(Answer::Write(Change::Rename { from, to })) => {
                assert_eq!((from.as_str(), to.as_str().len()), ("main", 5));
            }
            other => assert_eq!(other, None, "a rename"),
        }
    }
}
