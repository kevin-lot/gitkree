//! The options of the app, and their dialog.

use std::env;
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
use serde::{
    Deserialize,
    Serialize,
};

const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    Save(Options),
}

/// The choices of the user for all the projects. eframe saves them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    /// The folder of the new worktrees: each project has its own folder in it. None gives the folder
    /// `.worktrees` next to the project.
    pub worktrees: Option<PathBuf>,
}

impl Options {
    /// The folder of the new worktrees of a project.
    pub(crate) fn worktrees_of(&self, project: &Path) -> PathBuf {
        let parent = self
            .worktrees
            .clone()
            .unwrap_or_else(|| return project.with_file_name(".worktrees"));
        return parent.join(project.file_name().unwrap_or_default());
    }
}

pub(crate) struct OptionsDialog {
    /// The text field takes the focus on the first frame.
    is_new: bool,
    /// The folder of the new worktrees. Empty: next to the project.
    worktrees: String,
}

impl OptionsDialog {
    pub(crate) fn new(options: &Options) -> Self {
        return Self {
            is_new: true,
            worktrees: options
                .worktrees
                .as_ref()
                .map_or_default(|folder| return folder.display().to_string()),
        };
    }

    /// Shows the dialog over the window. Enter saves the options, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal =
            egui::Modal::new(egui::Id::unique("options")).show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        ui.heading("Options");
        ui.label("Folder of the new worktrees");
        let field = ui.add(
            TextEdit::singleline(&mut self.worktrees)
                .hint_text("Next to each project, in .worktrees")
                .desired_width(f32::INFINITY),
        );
        if self.is_new {
            field.request_focus();
            self.is_new = false;
        }
        let options = self.options();
        ui.label(RichText::new(hint(options.as_ref())).weak());
        let is_entered =
            field.lost_focus() && ui.input(|input| return input.key_pressed(Key::Enter));
        if is_entered && options.is_none() {
            field.request_focus();
        }
        let mut answer = None;
        ui.horizontal(|line| {
            let save = line.add_enabled(options.is_some(), egui::Button::new("Save"));
            if save.clicked() || is_entered {
                answer = options.map(Answer::Save);
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// The options to save. A folder that is not a full path gives none.
    fn options(&self) -> Option<Options> {
        let text = self.worktrees.trim();
        if text.is_empty() {
            return Some(Options::default());
        }
        let folder = full_path(text, env::home_dir());
        return folder.is_absolute().then(|| {
            return Options {
                worktrees: Some(folder),
            };
        });
    }
}

/// A path with the home folder in place of `~`.
fn full_path(text: &str, home: Option<PathBuf>) -> PathBuf {
    let rest = match text {
        "~" => Some(""),
        _ => text.strip_prefix("~/"),
    };
    return rest.zip(home).map_or_else(
        || return PathBuf::from(text),
        |(end, start)| return start.join(end),
    );
}

/// The place of a new worktree with these options.
fn hint(options: Option<&Options>) -> String {
    return options.map_or_else(
        || return "A full path, such as ~/worktrees".to_owned(),
        |chosen| {
            let example = chosen.worktrees_of(Path::new("<parent>/<project>"));
            return format!("A new worktree goes in {}/<name>", example.display());
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_path_knows_the_home_folder() {
        let home = Some(PathBuf::from("/home/ann"));
        for (text, expected) in [
            ("~", "/home/ann/"),
            ("~/trees", "/home/ann/trees"),
            ("~bob/trees", "~bob/trees"),
            ("/trees", "/trees"),
        ] {
            assert_eq!(full_path(text, home.clone()), Path::new(expected), "{text}");
        }
        assert_eq!(full_path("~/trees", None), Path::new("~/trees"));
    }

    #[test]
    fn options_refuse_a_path_that_is_not_full() {
        let mut shown = OptionsDialog::new(&Options::default());
        assert_eq!(shown.options(), Some(Options::default()), "empty");
        "trees".clone_into(&mut shown.worktrees);
        assert_eq!(shown.options(), None);
        " /trees ".clone_into(&mut shown.worktrees);
        let worktrees = Some(PathBuf::from("/trees"));
        assert_eq!(shown.options(), Some(Options { worktrees }));
    }

    #[test]
    fn worktrees_of_gives_one_folder_for_each_project() {
        let project = Path::new("/dev/shop");
        let mut options = Options::default();
        assert_eq!(
            options.worktrees_of(project),
            Path::new("/dev/.worktrees/shop")
        );
        options.worktrees = Some(PathBuf::from("/trees"));
        assert_eq!(options.worktrees_of(project), Path::new("/trees/shop"));
    }
}
