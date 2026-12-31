//! The options of the app, and their dialog.

use eframe::egui;
use eframe::egui::Button;
use eframe::egui::RichText;
use eframe::egui::ThemePreference;
use eframe::egui::text::CCursor;
use eframe::egui::text::CharIndex;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::text_selection::CCursorRange;
use eframe::egui::text_selection::text_cursor_state::byte_index_from_char_index;
use serde::Deserialize;
use serde::Serialize;

use crate::history_limit::HistoryLimit;
use crate::name_field::NameField;
use crate::theme;
use crate::theme::Choice;
use crate::theme::Look;
use crate::theme::TextEdges;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worktree_pattern;
use crate::worktree_pattern::WorktreePattern;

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
/// How the letters are drawn, the default first.
const TEXTS: [ListChoice<TextEdges>; 2] = [
    ListChoice {
        text: "Sharp",
        value: TextEdges::Sharp,
    },
    ListChoice {
        text: "Smooth",
        value: TextEdges::Smooth,
    },
];

/// The choices of the user for all the projects. eframe saves them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    pub history: HistoryLimit,
    pub text: TextEdges,
    pub theme: Choice,
    /// The pattern of the folder of the new worktrees. None gives the pattern by default.
    pub worktrees: Option<String>,
}

impl Options {
    pub(crate) const fn look(&self) -> Look {
        return Look {
            text: self.text,
            theme: self.theme,
        };
    }

    /// The pattern of the folder of the new worktrees. A saved one that is not correct is not used.
    pub(crate) fn worktrees_pattern(&self) -> WorktreePattern {
        return self
            .worktrees
            .as_deref()
            .and_then(|text| return WorktreePattern::usable(text).ok())
            .unwrap_or_default();
    }
}

pub(crate) struct OptionsDialog {
    history: HistoryLimit,
    look: Look,
    /// The pattern of the folder of the new worktrees. Empty: the one by default.
    worktrees: NameField,
}

impl OptionsDialog {
    /// The look that the user tries.
    pub(crate) const fn look(&self) -> Look {
        return self.look;
    }

    pub(crate) fn new(options: &Options) -> Self {
        return Self {
            history: options.history,
            look: options.look(),
            worktrees: NameField::new(
                options.worktrees.clone().unwrap_or_else(|| {
                    return worktree_pattern::DEFAULT.to_owned();
                }),
            ),
        };
    }

    fn options(&self) -> Options {
        let pattern = self.pattern();
        return Options {
            history: self.history,
            text: self.look.text,
            theme: self.look.theme,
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
            id: egui::Id::unique("options"),
            main: "Save".to_owned(),
            title: "Options".to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        let mut mode = self.look.theme.mode();
        let mut has_contrast = self.look.theme.has_contrast();
        let is_mode_clicked = choice_line(ui, "Theme", &MODES, &mut mode);
        let is_contrast_clicked = choice_line(
            ui,
            "Contrast",
            &CONTRASTS,
            &mut has_contrast,
        );
        self.look.theme = Choice::new(mode, has_contrast);
        let is_text_clicked = choice_line(ui, "Text", &TEXTS, &mut self.look.text);
        theme::separator(ui);
        let is_limit_clicked = choice_line(
            ui,
            "Commits",
            &HISTORY_LIMITS,
            &mut self.history,
        );
        ui.label(RichText::new("The most commits that each project loads.").weak());
        theme::separator(ui);
        let id = egui::Id::unique("worktrees pattern");
        let is_inserted = pattern_line(ui, id, self.worktrees.text_mut());
        if is_mode_clicked || is_contrast_clicked || is_text_clicked || is_limit_clicked || is_inserted {
            self.worktrees.focus();
        }
        let field = self.worktrees.show_with(ui, |edit| {
            return edit
                .font(egui::TextStyle::Monospace)
                .hint_text(worktree_pattern::DEFAULT)
                .id(id);
        });
        let error = WorktreePattern::usable(self.pattern()).err();
        let reason = error.as_ref().map_or_default(|found| return found.to_string());
        // Also without an error: the dialog keeps its height
        let color = ui.visuals().error_fg_color;
        ui.add(egui::Label::new(RichText::new(reason).color(color)).truncate());
        return Body {
            answer: error.is_none().then(|| return Answer::Save(self.options())),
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
fn choice_line<T>(
    ui: &mut egui::Ui,
    name: &str,
    choices: &[ListChoice<T>],
    chosen: &mut T,
) -> bool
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
                    theme::menu_list(list, |rows| {
                        for choice in choices {
                            let row = rows.selectable_value(chosen, choice.value, choice.text);
                            is_clicked |= row.clicked();
                        }
                    });
                })
                .response
                .labelled_by(label.id);
        });
    });
    return is_clicked;
}

/// Puts a word at the cursor of a text field, in place of the selected text.
fn insert(
    ctx: &egui::Context,
    id: egui::Id,
    text: &mut String,
    word: &str,
) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let end = CharIndex(text.chars().count());
    let range = state.cursor.char_range().map_or(end..end, |cursors| {
        return cursors.as_sorted_char_range();
    });
    let [from, to] = [range.start, range.end].map(|at| return byte_index_from_char_index(text, at).0.min(text.len()));
    text.replace_range(from..to, word);
    let after = range.start.0.saturating_add(word.chars().count());
    let cursor = CCursorRange::one(CCursor::new(after));
    state.cursor.set_char_range(Some(cursor));
    state.store(ctx, id);
}

/// The name of the field, and the names that a pattern can have: a click puts one in the field. True after a click.
fn pattern_line(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut String,
) -> bool {
    let mut is_clicked = false;
    ui.horizontal(|line| {
        line.label("Worktrees folder");
        let right = egui::Layout::right_to_left(egui::Align::Center);
        line.with_layout(right, |names| {
            names.spacing_mut().button_padding = egui::Vec2::ZERO;
            // A quiet text, clearer under the pointer
            let weak = names.visuals().weak_text_color();
            names.visuals_mut().widgets.inactive.fg_stroke.color = weak;
            for word in [
                worktree_pattern::BRANCH,
                worktree_pattern::PROJECT,
            ] {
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
    use crate::screen::Screen as _;
    use crate::screen::WINDOW;
    use crate::screen::show;
    use crate::window::Window;

    #[test]
    fn enter_saves_after_a_click_on_each_choice_of_the_look() {
        let opened = Window::new(OptionsDialog::new(&Options::default()));
        let mut window = show(WINDOW, opened, |ui, shown| {
            return shown.show(ui.ctx());
        });
        window.click_text("Auto");
        window.click_text("Light");
        let theme = window.state().data.content().look().theme;
        assert_eq!(
            theme,
            Choice::Light,
            "the contrast stays"
        );
        window.click_text("Normal");
        window.click_text("High");
        window.click_text("Sharp");
        window.click_text("Smooth");
        window.press(Key::Enter);
        let saved = Options {
            history: HistoryLimit::default(),
            text: TextEdges::Smooth,
            theme: Choice::LightContrast,
            worktrees: None,
        };
        assert_eq!(
            window.state_mut().answers(),
            [Answer::Save(saved)]
        );
    }

    #[test]
    fn enter_saves_the_number_of_commits_that_the_user_chose() {
        let opened = Window::new(OptionsDialog::new(&Options::default()));
        let mut window = show(WINDOW, opened, |ui, shown| {
            return shown.show(ui.ctx());
        });
        window.click_text(HistoryLimit::Commits100000.text());
        window.click_text(HistoryLimit::Commits1000000.text());
        window.press(Key::Enter);
        let saved = Options {
            history: HistoryLimit::Commits1000000,
            ..Options::default()
        };
        assert_eq!(
            window.state_mut().answers(),
            [Answer::Save(saved)]
        );
    }

    #[test]
    fn insert_puts_the_word_at_the_cursor() {
        let ctx = theme::tests::context();
        let id = egui::Id::unique("field");
        let mut text = "é/".to_owned();
        insert(&ctx, id, &mut text, "{project}");
        assert_eq!(
            text, "é/{project}",
            "at the end without a cursor"
        );
        insert(&ctx, id, &mut text, "-");
        assert_eq!(
            text, "é/{project}-",
            "the cursor is after the word"
        );
        let mut state = TextEditState::load(&ctx, id).unwrap();
        let selected = CCursorRange::two(CCursor::new(0), CCursor::new(1));
        state.cursor.set_char_range(Some(selected));
        state.store(&ctx, id);
        insert(&ctx, id, &mut text, "~");
        assert_eq!(
            text, "~/{project}-",
            "in place of the selection"
        );
    }

    #[test]
    fn options_have_the_look_that_the_dialog_shows() {
        let saved = Look {
            text: TextEdges::Smooth,
            theme: Choice::Dark,
        };
        let mut shown = OptionsDialog::new(&Options {
            text: saved.text,
            theme: saved.theme,
            ..Options::default()
        });
        assert_eq!(shown.look(), saved);
        shown.look = Look {
            text: TextEdges::Sharp,
            theme: Choice::Light,
        };
        assert_eq!(shown.options().look(), shown.look);
    }

    #[test]
    fn options_keep_a_pattern_that_is_not_the_one_by_default() {
        let mut shown = OptionsDialog::new(&Options::default());
        assert_eq!(shown.options(), Options::default());
        shown.worktrees.text_mut().clear();
        assert_eq!(
            shown.options(),
            Options::default(),
            "empty"
        );
        " /trees/{branch} ".clone_into(shown.worktrees.text_mut());
        assert_eq!(
            shown.options().worktrees_pattern().as_str(),
            "/trees/{branch}"
        );
    }

    #[test]
    fn the_reason_of_a_wrong_pattern_shows_and_the_dialog_keeps_its_height() {
        let opened = Window::new(OptionsDialog::new(&Options::default()));
        let mut window = show(WINDOW, opened, |ui, shown| {
            return shown.show(ui.ctx());
        });
        let save = window.center("Save");
        window.event(egui::Event::Text("{".to_owned()));
        window.run();
        assert!(window.has_text("Unknown pattern {"));
        assert_eq!(window.center("Save"), save);
        window.press(Key::Enter);
        assert_eq!(window.state_mut().answers(), []);
    }

    #[test]
    fn worktrees_pattern_ignores_a_folder_without_a_branch() {
        let options = Options {
            worktrees: Some("/trees".to_owned()),
            ..Options::default()
        };
        assert_eq!(
            options.worktrees_pattern(),
            WorktreePattern::default()
        );
    }
}
