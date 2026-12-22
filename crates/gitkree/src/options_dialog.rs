//! The options of the app, and their dialog.

use std::env;
use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Button,
    CornerRadius,
    Frame,
    Key,
    Margin,
    RichText,
    TextEdit,
    Theme,
};
use serde::{
    Deserialize,
    Serialize,
};

use crate::theme::{
    self,
    Choice,
};

/// The themes that the user can choose, in two rows. The user set this order.
const THEMES: [[(Choice, &str); 3]; 2] = [
    [
        (Choice::System, "Auto"),
        (Choice::Light, "Light"),
        (Choice::Dark, "Dark"),
    ],
    [
        (Choice::SystemContrast, "Auto contrast"),
        (Choice::LightContrast, "Light contrast"),
        (Choice::DarkContrast, "Dark contrast"),
    ],
];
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
    pub theme: Choice,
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
    theme: Choice,
    /// The folder of the new worktrees. Empty: next to the project.
    worktrees: String,
}

impl OptionsDialog {
    pub(crate) fn new(options: &Options) -> Self {
        return Self {
            is_new: true,
            theme: options.theme,
            worktrees: options
                .worktrees
                .as_ref()
                .map_or_default(|folder| return folder.display().to_string()),
        };
    }

    /// Shows the dialog over the window. Enter saves the options, and Esc closes the dialog.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let modal = theme::modal(ctx, "options").show(ctx, |ui| return self.content(ui));
        let closes = modal.should_close();
        return modal
            .inner
            .or_else(|| return closes.then_some(Answer::Close));
    }

    /// The theme that the user tries.
    pub(crate) const fn theme(&self) -> Choice {
        return self.theme;
    }

    fn content(&mut self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.set_width(WIDTH);
        ui.heading("Options");
        ui.label("Theme");
        let is_theme_clicked = theme_choice(ui, &mut self.theme);
        let system = ui.ctx().system_theme();
        ui.label(RichText::new(theme_hint(self.theme, system)).weak());
        ui.add_space(8.0);
        ui.label("Folder of the new worktrees");
        let field = ui.add(
            TextEdit::singleline(&mut self.worktrees)
                .hint_text("Next to each project, in .worktrees")
                .desired_width(f32::INFINITY),
        );
        // The click took the focus: Enter must still save
        if self.is_new || is_theme_clicked {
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
            let save = line.add_enabled(options.is_some(), Button::new("Save"));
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
            return Some(Options {
                theme: self.theme,
                worktrees: None,
            });
        }
        let folder = full_path(text, env::home_dir());
        return folder.is_absolute().then(|| {
            return Options {
                theme: self.theme,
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

/// The buttons of the themes: they share the width. True after a click on one of them.
fn theme_choice(ui: &mut egui::Ui, chosen: &mut Choice) -> bool {
    let tray = Frame::new()
        .fill(ui.visuals().widgets.inactive.weak_bg_fill)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3));
    let mut is_clicked = false;
    tray.show(ui, |inside| {
        for row in THEMES {
            inside.columns(row.len(), |columns| {
                for (column, (theme, name)) in columns.iter_mut().zip(row) {
                    let button = Button::selectable(*chosen == theme, name);
                    let shown =
                        column.vertical_centered_justified(|center| return center.add(button));
                    if shown.inner.clicked() {
                        *chosen = theme;
                        is_clicked = true;
                    }
                }
            });
        }
    });
    return is_clicked;
}

const fn theme_hint(chosen: Choice, system: Option<Theme>) -> &'static str {
    match (chosen, system) {
        (Choice::Dark | Choice::DarkContrast, _) => return "Always dark",
        (Choice::Light | Choice::LightContrast, _) => return "Always light",
        (Choice::System | Choice::SystemContrast, None) => {
            return "The system gives no theme: dark";
        }
        (Choice::System | Choice::SystemContrast, Some(Theme::Dark)) => {
            return "Same as the system: dark now";
        }
        (Choice::System | Choice::SystemContrast, Some(Theme::Light)) => {
            return "Same as the system: light now";
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_saves_after_a_click_on_a_theme() {
        let ctx = theme::tests::context();
        let mut shown = OptionsDialog::new(&Options::default());
        let mut run = |events: Vec<egui::Event>| {
            let mut answer = None;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
            let input = egui::RawInput {
                events,
                screen_rect: Some(screen),
                ..egui::RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                answer = shown.show(ui.ctx());
            });
            output.textures_delta.clear();
            let light = output
                .shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == "Light");
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center());
            return (answer, light);
        };
        run(Vec::new());
        let pos = run(Vec::new()).1.expect("the button Light");
        let button = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        run(vec![egui::Event::PointerMoved(pos)]);
        run(vec![button(true)]);
        run(vec![button(false)]);
        run(Vec::new());
        let enter = egui::Event::Key {
            key: Key::Enter,
            modifiers: egui::Modifiers::NONE,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        let saved = Options {
            theme: Choice::Light,
            worktrees: None,
        };
        assert_eq!(run(vec![enter]).0, Some(Answer::Save(saved)));
    }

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
    fn options_have_the_theme_that_the_dialog_shows() {
        let mut shown = OptionsDialog::new(&Options {
            theme: Choice::Dark,
            worktrees: None,
        });
        assert_eq!(shown.theme(), Choice::Dark);
        shown.theme = Choice::Light;
        let saved = shown.options().map(|options| return options.theme);
        assert_eq!(saved, Some(Choice::Light));
    }

    #[test]
    fn options_refuse_a_path_that_is_not_full() {
        let mut shown = OptionsDialog::new(&Options::default());
        assert_eq!(shown.options(), Some(Options::default()), "empty");
        "trees".clone_into(&mut shown.worktrees);
        assert_eq!(shown.options(), None);
        " /trees ".clone_into(&mut shown.worktrees);
        let worktrees = Some(PathBuf::from("/trees"));
        let theme = Choice::default();
        assert_eq!(shown.options(), Some(Options { theme, worktrees }));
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
