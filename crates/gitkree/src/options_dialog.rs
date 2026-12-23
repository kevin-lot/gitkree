//! The options of the app, and their dialog.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::text::{
    CCursor,
    CharIndex,
};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::text_selection::CCursorRange;
use eframe::egui::text_selection::text_cursor_state::byte_index_from_char_index;
use eframe::egui::{
    self,
    Button,
    Key,
    RichText,
    TextEdit,
    ThemePreference,
};
use gitkree_core::git::{
    LOCAL_PREFIX,
    RepoSnapshot,
};
use gitkree_exit::OrNone as _;
use serde::{
    Deserialize,
    Serialize,
};

use crate::theme::{
    self,
    Choice,
};
use crate::worktree_pattern::{
    self,
    PatternError,
};

/// The contrasts of the themes: true for the ones with more contrast.
const CONTRASTS: [ListChoice<bool>; 2] = [
    ListChoice {
        text: "Normal",
        value: false,
    },
    ListChoice {
        text: "High",
        value: true,
    },
];
/// The width of the two lists.
const LIST_W: f32 = 160.0;
/// The themes that the user can choose. The user set this order.
const MODES: [ListChoice<ThemePreference>; 3] = [
    ListChoice {
        text: "Auto",
        value: ThemePreference::System,
    },
    ListChoice {
        text: "Light",
        value: ThemePreference::Light,
    },
    ListChoice {
        text: "Dark",
        value: ThemePreference::Dark,
    },
];
const PATTERN_FONT: f32 = 11.0;
const WIDTH: f32 = 420.0;

/// What the user does with the dialog.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Close,
    Save(Options),
}

/// The branch that shows where a new worktree goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Example {
    /// The short name of the branch.
    pub branch: String,
    pub project: PathBuf,
}

impl Example {
    /// A local branch of the project, one without a worktree if possible.
    pub(crate) fn of(snap: &RepoSnapshot) -> Self {
        let branch = snap
            .items
            .iter()
            .filter_map(|item| {
                let name = item.key.strip_prefix(LOCAL_PREFIX).or_none()?;
                return Some((item.worktree.is_some(), name));
            })
            .min_by_key(|(has_worktree, _)| return *has_worktree)
            .map_or_else(
                || return Self::default().branch,
                |(_, name)| return name.to_owned(),
            );
        return Self {
            branch,
            project: snap.path.clone(),
        };
    }
}

impl Default for Example {
    fn default() -> Self {
        return Self {
            branch: "feat/cart".to_owned(),
            project: PathBuf::from("/dev/shop"),
        };
    }
}

/// The choices of the user for all the projects. eframe saves them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    pub theme: Choice,
    /// The pattern of the folder of the new worktrees. None gives the pattern by default.
    pub worktrees: Option<String>,
}

impl Options {
    /// The pattern of the folder of the new worktrees. A saved one that is not correct is not used.
    pub(crate) fn worktrees_pattern(&self) -> &str {
        let is_correct = |text: &&str| {
            return worktree_pattern::folder(text, Path::new("/project"), "branch").is_ok();
        };
        return self
            .worktrees
            .as_deref()
            .filter(is_correct)
            .unwrap_or(worktree_pattern::DEFAULT);
    }
}

pub(crate) struct OptionsDialog {
    example: Example,
    /// The text field takes the focus on the first frame.
    is_new: bool,
    theme: Choice,
    /// The pattern of the folder of the new worktrees. Empty: the one by default.
    worktrees: String,
}

impl OptionsDialog {
    pub(crate) fn new(options: &Options, example: Example) -> Self {
        return Self {
            example,
            is_new: true,
            theme: options.theme,
            worktrees: options
                .worktrees
                .clone()
                .unwrap_or_else(|| return worktree_pattern::DEFAULT.to_owned()),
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
        theme::title(ui, "Options");
        let mut mode = self.theme.mode();
        let mut has_contrast = self.theme.has_contrast();
        let is_mode_clicked = choice_line(ui, "Theme", &MODES, &mut mode);
        let is_contrast_clicked = choice_line(ui, "Contrast", &CONTRASTS, &mut has_contrast);
        self.theme = Choice::new(mode, has_contrast);
        theme::separator(ui);
        let id = egui::Id::unique("worktrees pattern");
        let is_inserted = pattern_line(ui, id, &mut self.worktrees);
        let field = ui.add(
            TextEdit::singleline(&mut self.worktrees)
                .font(egui::TextStyle::Monospace)
                .hint_text(worktree_pattern::DEFAULT)
                .desired_width(f32::INFINITY)
                .id(id),
        );
        // The click took the focus: Enter must still save
        if self.is_new || is_mode_clicked || is_contrast_clicked || is_inserted {
            field.request_focus();
            self.is_new = false;
        }
        let folder = self.folder();
        example_lines(ui, &self.example, folder.as_ref());
        let options = folder.is_ok().then(|| return self.options());
        let is_entered =
            field.lost_focus() && ui.input(|input| return input.key_pressed(Key::Enter));
        if is_entered && options.is_none() {
            field.request_focus();
        }
        let mut answer = None;
        theme::end_buttons(ui, |line| {
            let save = line.add_enabled(options.is_some(), theme::main_button("Save"));
            if save.clicked() || is_entered {
                answer = options.map(Answer::Save);
            }
            if line.button("Cancel").clicked() {
                answer = Some(Answer::Close);
            }
        });
        return answer;
    }

    /// The folder of the example, or why the pattern gives none.
    fn folder(&self) -> Result<PathBuf, PatternError> {
        let name = worktree_pattern::directory(&self.example.branch);
        return worktree_pattern::folder(self.pattern(), &self.example.project, &name);
    }

    fn options(&self) -> Options {
        let pattern = self.pattern();
        return Options {
            theme: self.theme,
            worktrees: (pattern != worktree_pattern::DEFAULT).then(|| return pattern.to_owned()),
        };
    }

    fn pattern(&self) -> &str {
        let text = self.worktrees.trim();
        if text.is_empty() {
            return worktree_pattern::DEFAULT;
        }
        return text;
    }
}

/// A choice of a list, and its text.
struct ListChoice<T> {
    text: &'static str,
    value: T,
}

/// A name, and the list of its choices on the right. True after a click on a choice.
fn choice_line<T>(ui: &mut egui::Ui, name: &str, choices: &[ListChoice<T>], chosen: &mut T) -> bool
where
    T: Copy + PartialEq,
{
    let mut is_clicked = false;
    ui.horizontal(|line| {
        line.label(name);
        let right = egui::Layout::right_to_left(egui::Align::Center);
        line.with_layout(right, |end| {
            let shown = choices
                .iter()
                .find(|choice| return choice.value == *chosen)
                .map_or_default(|choice| return choice.text);
            egui::ComboBox::from_id_salt(name)
                .selected_text(shown)
                .width(LIST_W)
                .show_ui(end, |list| {
                    for choice in choices {
                        let row = list.selectable_value(chosen, choice.value, choice.text);
                        is_clicked |= row.clicked();
                    }
                });
        });
    });
    return is_clicked;
}

/// Where the worktree of the example goes, or why the pattern is not correct. Always two lines: the dialog keeps
/// its height.
fn example_lines(ui: &mut egui::Ui, example: &Example, folder: Result<&PathBuf, &PatternError>) {
    let (first, second) = match folder {
        Err(error) => {
            let color = ui.visuals().error_fg_color;
            (
                RichText::new(error.to_string()).color(color),
                RichText::new(""),
            )
        }
        Ok(path) => {
            let project = example.project.file_name().unwrap_or_default();
            let text = format!("{} of {} goes in", example.branch, project.display());
            (
                RichText::new(text).weak(),
                RichText::new(worktree_pattern::short_path(path)),
            )
        }
    };
    ui.scope(|lines| {
        lines.spacing_mut().item_spacing.y = theme::TINY;
        lines.add(egui::Label::new(first).truncate());
        lines.add(egui::Label::new(second).truncate());
    });
}

/// Puts a word at the cursor of a text field, in place of the selected text.
fn insert(ctx: &egui::Context, id: egui::Id, text: &mut String, word: &str) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let end = CharIndex(text.chars().count());
    let range = state.cursor.char_range().map_or(end..end, |cursors| {
        return cursors.as_sorted_char_range();
    });
    let [from, to] = [range.start, range.end]
        .map(|at| return byte_index_from_char_index(text, at).0.min(text.len()));
    text.replace_range(from..to, word);
    let after = range.start.0.saturating_add(word.chars().count());
    let cursor = CCursorRange::one(CCursor::new(after));
    state.cursor.set_char_range(Some(cursor));
    state.store(ctx, id);
}

/// The name of the field, and the names that a pattern can have: a click puts one in the field. True after a click.
fn pattern_line(ui: &mut egui::Ui, id: egui::Id, text: &mut String) -> bool {
    let mut is_clicked = false;
    ui.horizontal(|line| {
        line.label("Worktrees folder");
        let right = egui::Layout::right_to_left(egui::Align::Center);
        line.with_layout(right, |names| {
            names.spacing_mut().button_padding = egui::Vec2::ZERO;
            // A quiet text, clearer under the pointer
            let weak = names.visuals().weak_text_color();
            names.visuals_mut().widgets.inactive.fg_stroke.color = weak;
            for word in [worktree_pattern::BRANCH, worktree_pattern::PROJECT] {
                let name = RichText::new(word).monospace().size(PATTERN_FONT);
                if names.add(Button::new(name).frame(false)).clicked() {
                    insert(names.ctx(), id, text, word);
                    is_clicked = true;
                }
            }
        });
    });
    return is_clicked;
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::commit_menu;

    struct ShownFrame {
        answer: Option<Answer>,
        /// The center of each text.
        places: HashMap<String, egui::Pos2>,
    }

    /// Clicks a text of the dialog.
    fn click(ctx: &egui::Context, shown: &mut OptionsDialog, text: &str) {
        let pos = frame(ctx, shown, Vec::new()).places[text];
        let button = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        for event in [egui::Event::PointerMoved(pos), button(true), button(false)] {
            frame(ctx, shown, vec![event]);
        }
        // A list needs one frame to know its size, and one to show itself
        frame(ctx, shown, Vec::new());
    }

    #[test]
    fn enter_saves_after_a_click_on_a_theme_and_on_a_contrast() {
        let ctx = theme::tests::context();
        let mut shown = OptionsDialog::new(&Options::default(), Example::default());
        frame(&ctx, &mut shown, Vec::new());
        click(&ctx, &mut shown, "Auto");
        click(&ctx, &mut shown, "Light");
        assert_eq!(shown.theme(), Choice::Light, "the contrast stays");
        click(&ctx, &mut shown, "Normal");
        click(&ctx, &mut shown, "High");
        let enter = egui::Event::Key {
            key: Key::Enter,
            modifiers: egui::Modifiers::NONE,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        let saved = Options {
            theme: Choice::LightContrast,
            worktrees: None,
        };
        let answer = frame(&ctx, &mut shown, vec![enter]).answer;
        assert_eq!(answer, Some(Answer::Save(saved)));
    }

    /// Shows the dialog one time.
    fn frame(
        ctx: &egui::Context,
        shown: &mut OptionsDialog,
        events: Vec<egui::Event>,
    ) -> ShownFrame {
        let mut answer = None;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let input = egui::RawInput {
            events,
            screen_rect: Some(screen),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| answer = shown.show(ui.ctx()));
        output.textures_delta.clear();
        let mut places = HashMap::new();
        for clipped in &output.shapes {
            let center = clipped.shape.visual_bounding_rect().center();
            #[expect(clippy::wildcard_enum_match_arm, reason = "only a text has a text")]
            match &clipped.shape {
                egui::Shape::Text(text) => {
                    places.insert(text.galley.text().to_owned(), center);
                }
                _ => {}
            }
        }
        return ShownFrame { answer, places };
    }

    #[test]
    fn insert_puts_the_word_at_the_cursor() {
        let ctx = theme::tests::context();
        let id = egui::Id::unique("field");
        let mut text = "é/".to_owned();
        insert(&ctx, id, &mut text, "{project}");
        assert_eq!(text, "é/{project}", "at the end without a cursor");
        insert(&ctx, id, &mut text, "-");
        assert_eq!(text, "é/{project}-", "the cursor is after the word");
        let mut state = TextEditState::load(&ctx, id).unwrap();
        let selected = CCursorRange::two(CCursor::new(0), CCursor::new(1));
        state.cursor.set_char_range(Some(selected));
        state.store(&ctx, id);
        insert(&ctx, id, &mut text, "~");
        assert_eq!(text, "~/{project}-", "in place of the selection");
    }

    #[test]
    fn options_have_the_theme_that_the_dialog_shows() {
        let mut shown = OptionsDialog::new(
            &Options {
                theme: Choice::Dark,
                worktrees: None,
            },
            Example::default(),
        );
        assert_eq!(shown.theme(), Choice::Dark);
        shown.theme = Choice::Light;
        assert_eq!(shown.options().theme, Choice::Light);
    }

    #[test]
    fn options_keep_a_pattern_that_is_not_the_one_by_default() {
        let mut shown = OptionsDialog::new(&Options::default(), Example::default());
        assert_eq!(shown.options(), Options::default());
        shown.worktrees.clear();
        assert_eq!(shown.options(), Options::default(), "empty");
        " /trees/{branch} ".clone_into(&mut shown.worktrees);
        assert_eq!(shown.folder(), Ok(PathBuf::from("/trees/feat-cart")));
        assert_eq!(shown.options().worktrees_pattern(), "/trees/{branch}");
        "/trees".clone_into(&mut shown.worktrees);
        assert_eq!(shown.folder(), Err(PatternError::NoBranch));
    }

    #[test]
    fn the_example_is_a_branch_without_a_worktree() {
        let snap = commit_menu::tests::snapshot();
        let example = Example::of(&snap);
        assert_eq!(example.project, snap.path);
        assert_eq!(example.branch, "fix/typo");
    }

    #[test]
    fn worktrees_pattern_ignores_a_folder_without_a_branch() {
        let options = Options {
            theme: Choice::default(),
            worktrees: Some("/trees".to_owned()),
        };
        assert_eq!(options.worktrees_pattern(), worktree_pattern::DEFAULT);
    }
}
