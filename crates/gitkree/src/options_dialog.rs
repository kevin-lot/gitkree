//! The options of the app, and their dialog.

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
    RichText,
    ThemePreference,
};
use gitkree_core::git::RepoSnapshot;
use gitkree_exit::OrNone as _;
use serde::{
    Deserialize,
    Serialize,
};

use crate::history_limit::HistoryLimit;
use crate::name_field::NameField;
use crate::theme::{
    self,
    Choice,
};
use crate::window::{
    self,
    Answer,
    Body,
    Content,
    Enter,
    Layout,
};
use crate::worktree_pattern::{
    self,
    PatternError,
    WorktreePattern,
};
use gitkree_core::paths::{
    ProjectPath,
    WorktreePath,
};
use gitkree_exit::OrError as _;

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
/// The numbers of commits that a project can load, the smallest first.
const HISTORY_LIMITS: [ListChoice<HistoryLimit>; 3] = [
    ListChoice {
        text: HistoryLimit::Commits20000.text(),
        value: HistoryLimit::Commits20000,
    },
    ListChoice {
        text: HistoryLimit::Commits100000.text(),
        value: HistoryLimit::Commits100000,
    },
    ListChoice {
        text: HistoryLimit::Commits1000000.text(),
        value: HistoryLimit::Commits1000000,
    },
];
/// The width of the lists.
const LIST_W: f32 = 240.0;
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

/// The branch that shows where a new worktree goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Example {
    pub branch: String,
    pub project: ProjectPath,
}

impl Example {
    /// A local branch of the project, one without a worktree if possible.
    pub(crate) fn of(snap: &RepoSnapshot) -> Self {
        let branch = snap
            .items
            .iter()
            .filter_map(|item| {
                let branch = item.local_branch().or_none()?;
                return Some((item.worktree.is_some(), branch));
            })
            .min_by_key(|(has_worktree, _)| return *has_worktree)
            .map_or_else(
                || return Self::default().branch,
                |(_, branch)| return branch.to_string(),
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
            project: ProjectPath::new("/dev/shop"),
        };
    }
}

/// The choices of the user for all the projects. eframe saves them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    pub history: HistoryLimit,
    pub theme: Choice,
    /// The pattern of the folder of the new worktrees. None gives the pattern by default.
    pub worktrees: Option<String>,
}

impl Options {
    /// The pattern of the folder of the new worktrees. A saved one that is not correct is not used.
    pub(crate) fn worktrees_pattern(&self) -> WorktreePattern {
        // A computer without a home folder cannot use `~/`
        let gives_a_folder = |pattern: &WorktreePattern| {
            return pattern
                .folder(&ProjectPath::new("/project"), "branch")
                .is_ok();
        };
        return self
            .worktrees
            .as_deref()
            .and_then(|text| return WorktreePattern::new(text).ok())
            .filter(gives_a_folder)
            .unwrap_or_default();
    }
}

pub(crate) struct OptionsDialog {
    example: Example,
    history: HistoryLimit,
    theme: Choice,
    /// The pattern of the folder of the new worktrees. Empty: the one by default.
    worktrees: NameField,
}

impl OptionsDialog {
    pub(crate) fn new(options: &Options, example: Example) -> Self {
        return Self {
            example,
            history: options.history,
            theme: options.theme,
            worktrees: NameField::new(options.worktrees.clone().unwrap_or_else(|| {
                return worktree_pattern::DEFAULT.to_owned();
            })),
        };
    }

    /// The theme that the user tries.
    pub(crate) const fn theme(&self) -> Choice {
        return self.theme;
    }

    /// The folder of the example, or why the pattern gives none.
    fn folder(&self) -> Result<WorktreePath, PatternError> {
        let name = worktree_pattern::directory(&self.example.branch);
        return WorktreePattern::new(self.pattern())
            .or_error()?
            .folder(&self.example.project, &name);
    }

    fn options(&self) -> Options {
        let pattern = self.pattern();
        return Options {
            history: self.history,
            theme: self.theme,
            worktrees: (pattern != worktree_pattern::DEFAULT).then(|| return pattern.to_owned()),
        };
    }

    fn pattern(&self) -> &str {
        let text = self.worktrees.written();
        if text.is_empty() {
            return worktree_pattern::DEFAULT;
        }
        return text;
    }
}

impl Content for OptionsDialog {
    fn layout(&self) -> Layout {
        return Layout {
            id: "options",
            main: "Save".to_owned(),
            title: "Options".to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(&mut self, ui: &mut egui::Ui) -> Body {
        let mut mode = self.theme.mode();
        let mut has_contrast = self.theme.has_contrast();
        let is_mode_clicked = choice_line(ui, "Theme", &MODES, &mut mode);
        let is_contrast_clicked = choice_line(ui, "Contrast", &CONTRASTS, &mut has_contrast);
        self.theme = Choice::new(mode, has_contrast);
        theme::separator(ui);
        let is_limit_clicked = choice_line(ui, "Commits", &HISTORY_LIMITS, &mut self.history);
        ui.label(RichText::new("The most commits that each project loads.").weak());
        theme::separator(ui);
        let id = egui::Id::unique("worktrees pattern");
        let is_inserted = pattern_line(ui, id, self.worktrees.text_mut());
        if is_mode_clicked || is_contrast_clicked || is_limit_clicked || is_inserted {
            self.worktrees.focus();
        }
        let field = self.worktrees.show_with(ui, |edit| {
            return edit
                .font(egui::TextStyle::Monospace)
                .hint_text(worktree_pattern::DEFAULT)
                .id(id);
        });
        let folder = self.folder();
        example_lines(ui, &self.example, folder.as_ref());
        return Body {
            answer: folder.is_ok().then(|| return Answer::Save(self.options())),
            enter: Enter::Field(field),
        };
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
        let label = line.label(name);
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
                    theme::menu_rows(list);
                    for choice in choices {
                        let row = list.selectable_value(chosen, choice.value, choice.text);
                        is_clicked |= row.clicked();
                    }
                })
                .response
                .labelled_by(label.id);
        });
    });
    return is_clicked;
}

/// Where the worktree of the example goes, or why the pattern is not correct. Always two lines: the dialog keeps
/// its height.
fn example_lines(
    ui: &mut egui::Ui,
    example: &Example,
    folder: Result<&WorktreePath, &PatternError>,
) {
    let (first, second) = match folder {
        Err(error) => {
            let color = ui.visuals().error_fg_color;
            (
                RichText::new(error.to_string()).color(color),
                RichText::new(""),
            )
        }
        Ok(path) => {
            let project = example.project.as_path().file_name().unwrap_or_default();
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
    use eframe::egui::Key;

    use super::*;
    use crate::commit_menu;
    use crate::screen::{
        Screen as _,
        WINDOW,
        show,
    };
    use crate::window::Window;

    #[test]
    fn enter_saves_after_a_click_on_a_theme_and_on_a_contrast() {
        let opened = Window::new(OptionsDialog::new(&Options::default(), Example::default()));
        let mut window = show(WINDOW, opened, |ui, shown| return shown.show(ui.ctx()));
        window.click_text("Auto");
        window.click_text("Light");
        let theme = window.state().data.content().theme();
        assert_eq!(theme, Choice::Light, "the contrast stays");
        window.click_text("Normal");
        window.click_text("High");
        window.press(Key::Enter);
        let saved = Options {
            history: HistoryLimit::default(),
            theme: Choice::LightContrast,
            worktrees: None,
        };
        assert_eq!(window.state_mut().answers(), [Answer::Save(saved)]);
    }

    #[test]
    fn enter_saves_the_number_of_commits_that_the_user_chose() {
        let opened = Window::new(OptionsDialog::new(&Options::default(), Example::default()));
        let mut window = show(WINDOW, opened, |ui, shown| return shown.show(ui.ctx()));
        window.click_text(HistoryLimit::Commits100000.text());
        window.click_text(HistoryLimit::Commits1000000.text());
        window.press(Key::Enter);
        let saved = Options {
            history: HistoryLimit::Commits1000000,
            ..Options::default()
        };
        assert_eq!(window.state_mut().answers(), [Answer::Save(saved)]);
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
                history: HistoryLimit::default(),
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
        shown.worktrees.text_mut().clear();
        assert_eq!(shown.options(), Options::default(), "empty");
        " /trees/{branch} ".clone_into(shown.worktrees.text_mut());
        assert_eq!(shown.folder(), Ok(WorktreePath::new("/trees/feat-cart")));
        assert_eq!(
            shown.options().worktrees_pattern().as_str(),
            "/trees/{branch}"
        );
        "/trees".clone_into(shown.worktrees.text_mut());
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
            history: HistoryLimit::default(),
            theme: Choice::default(),
            worktrees: Some("/trees".to_owned()),
        };
        assert_eq!(options.worktrees_pattern(), WorktreePattern::default());
    }
}
