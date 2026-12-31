//! The buttons of the app, with one height and one size of text. A new button comes from here.

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::RichText;
use eframe::egui::text::LayoutJob;

use crate::icons;
use crate::theme;
use crate::zone::Zone;

/// The size of the text of a button: the one of the other texts.
pub(crate) const FONT: f32 = 13.0;
/// The height of a button.
pub(crate) const HEIGHT: f32 = theme::ROW_H;
/// The size of an icon alone in its button.
pub(crate) const ICON_FONT: f32 = 16.0;
/// The width of a button with an icon alone.
pub(crate) const ICON_W: f32 = 32.0;

/// The most lines of a full text in a tooltip: a tooltip cannot scroll.
const HINT_ROWS: usize = 12;
/// The width of the full texts in a tooltip.
const HINT_W: f32 = 700.0;
/// The size of the icon of a link.
const LINK_ICON_FONT: f32 = 14.0;
/// The space on each side of the text.
const PAD: f32 = theme::MEDIUM;

/// What the user chooses at the end of a dialog or of a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EndChoice {
    Cancel,
    Main,
    Other,
}

/// How the button that confirms looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    /// Red: the action loses something that nothing brings back.
    Danger,
    /// Blue.
    Normal,
}

/// A text to copy, and what its tooltip shows.
pub(crate) struct CopyText<'text> {
    /// The last line of the tooltip: what the click copies.
    pub action: &'text str,
    pub hints: Vec<Hint<'text>>,
    pub shown: &'text str,
}

/// The end of a dialog or of a form: the button that confirms on the right, and "Cancel" before it.
#[derive(Clone, Copy)]
pub(crate) struct EndButtons<'text> {
    /// False for a form that nothing closes.
    pub has_cancel: bool,
    /// The tooltip of the button that confirms, also when it is off.
    pub hint: Option<&'text str>,
    /// The work is in progress: the buttons are off.
    pub is_busy: bool,
    /// False when there is nothing to confirm yet.
    pub is_ready: bool,
    /// The text of the button that confirms.
    pub main: &'text str,
    /// A second thing to do, before the button that confirms.
    pub other: Option<OtherButton<'text>>,
    pub tone: Tone,
}

impl<'text> EndButtons<'text> {
    /// The buttons of a dialog.
    pub(crate) const fn new(
        main: &'text str,
        is_ready: bool,
    ) -> Self {
        return Self {
            has_cancel: true,
            hint: None,
            is_busy: false,
            is_ready,
            main,
            other: None,
            tone: Tone::Normal,
        };
    }

    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
    ) -> Option<EndChoice> {
        return self.show_after(ui, |_| {});
    }

    /// Shows the buttons with `left` on the same line, in the space that they leave.
    pub(crate) fn show_after(
        self,
        ui: &mut egui::Ui,
        left: impl FnOnce(&mut egui::Ui),
    ) -> Option<EndChoice> {
        let mut choice = None;
        ui.add_space(theme::SMALL);
        let size = egui::vec2(ui.available_width(), HEIGHT);
        let from_right = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, from_right, |line| {
            let main = confirm_button(line.visuals(), self.main, self.tone);
            let mut confirm = line.add_enabled(self.is_ready && !self.is_busy, main);
            match self.hint {
                None => {}
                Some(hint) => {
                    confirm = confirm.on_hover_text(hint).on_disabled_hover_text(hint);
                }
            }
            if confirm.clicked() {
                choice = Some(EndChoice::Main);
            }
            match self.other {
                None => {}
                Some(other) => {
                    let button = line
                        .add_enabled(
                            other.is_ready && !self.is_busy,
                            normal(other.text),
                        )
                        .on_hover_text(other.hint)
                        .on_disabled_hover_text(other.hint);
                    if button.clicked() {
                        choice = Some(EndChoice::Other);
                    }
                }
            }
            if self.has_cancel && line.add_enabled(!self.is_busy, normal("Cancel")).clicked() {
                choice = Some(EndChoice::Cancel);
            }
            if self.is_busy {
                spinner(line);
            }
            line.with_layout(
                egui::Layout::left_to_right(egui::Align::Center),
                left,
            );
        });
        return choice;
    }
}

/// A full text in the tooltip of a text to copy.
pub(crate) struct Hint<'text> {
    /// More information, under the text.
    pub note: Option<&'text str>,
    pub text: String,
}

/// A text without a background, with its icon after it. The pointer or the focus of the keyboard underlines the text.
pub(crate) struct Link<'text> {
    pub color: Color32,
    pub font: egui::FontId,
    /// Empty for a text alone.
    pub icon: &'static str,
    /// A long text goes on the next line. False cuts it with "…".
    pub is_wrapped: bool,
    pub text: &'text str,
}

impl Link<'_> {
    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
    ) -> egui::Response {
        let Self {
            color,
            font,
            icon,
            is_wrapped,
            text,
        } = self;
        let icon_w = link_icon_width(icon);
        let mut job = LayoutJob::simple(
            text.to_owned(),
            font,
            color,
            (ui.available_width() - icon_w).max(0.0),
        );
        if !is_wrapped {
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
        }
        let galley = ui.painter().layout_job(job);
        let size = egui::vec2(
            galley.size().x + icon_w,
            galley.size().y,
        );
        let response = Zone::click(()).allocate(ui, size).response;
        let rect = response.rect;
        response.widget_info(|| {
            // A commit can have an empty title
            let name = Some(text).filter(|title| return !title.is_empty()).unwrap_or(icon);
            return egui::WidgetInfo::labeled(egui::Role::Link, true, name);
        });
        let is_pointed = response.hovered() || response.has_focus();
        let mut last = rect;
        for row in &galley.rows {
            last = row.rect().translate(rect.min.to_vec2());
            if is_pointed {
                let line = egui::Stroke::new(1.0, color);
                ui.painter().hline(last.x_range(), last.bottom(), line);
            }
        }
        ui.painter().galley(rect.min, galley, color);
        if !icon.is_empty() {
            // The icon follows the last word
            ui.painter().text(
                egui::pos2(
                    last.right() + theme::SMALL,
                    last.center().y,
                ),
                egui::Align2::LEFT_CENTER,
                icon,
                egui::FontId::proportional(LINK_ICON_FONT),
                link_icon_color(ui.visuals(), is_pointed),
            );
        }
        return response;
    }
}

/// A button of a form that does not confirm it.
#[derive(Clone, Copy)]
pub(crate) struct OtherButton<'text> {
    /// The tooltip, also when it is off.
    pub hint: &'text str,
    pub is_ready: bool,
    pub text: &'text str,
}

/// A button without a frame that starts a long work. Its icon becomes a spinner during the work: the text does not
/// move.
pub(crate) struct WorkButton<'text> {
    pub color: Color32,
    pub height: f32,
    pub icon: &'static str,
    /// The work is in progress. A click asks for it again.
    pub is_busy: bool,
    pub text: &'text str,
}

impl WorkButton<'_> {
    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
    ) -> egui::Response {
        let Self {
            color,
            height,
            icon,
            is_busy,
            text,
        } = self;
        let place = egui::IdSalt::new("icon of the work");
        let icon_size = egui::Vec2::splat(ICON_FONT);
        let words = RichText::new(text).size(FONT).color(color);
        let button = egui::Button::new((
            egui::Atom::custom(place, icon_size),
            words,
        ))
        .frame_when_inactive(false)
        .min_size(egui::vec2(0.0, height));
        let shown = button.atom_ui(ui);
        let rect = shown.rect(place).unwrap_or(shown.response.rect);
        if is_busy {
            ui.new_child(egui::UiBuilder::new().max_rect(rect))
                .add(egui::Spinner::new().size(ICON_FONT).color(color));
            return shown.response;
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(LINK_ICON_FONT),
            color,
        );
        return shown.response;
    }
}

/// The background and the text of a drop button.
struct DropColors {
    fill: Color32,
    text: Color32,
}

/// Shows a button at the bottom of the sidebar. Its text has the same space on its sides as the field of the top.
pub(crate) fn bar(
    ui: &mut egui::Ui,
    text: RichText,
) -> egui::Response {
    let padding = ui.spacing().button_padding;
    ui.spacing_mut().button_padding.x = f32::from(theme::BAR_TEXT);
    let button = egui::Button::new(text)
        .frame_when_inactive(false)
        .min_size(egui::vec2(0.0, HEIGHT));
    let response = ui.add(button);
    ui.spacing_mut().button_padding = padding;
    return response;
}

/// Shows [`bar`] with an icon alone.
pub(crate) fn bar_icon(
    ui: &mut egui::Ui,
    icon: &str,
) -> egui::Response {
    let color = ui.visuals().weak_text_color();
    return bar(
        ui,
        RichText::new(icon).size(ICON_FONT).color(color),
    );
}

/// Shows a text with the copy icon after it, and its tooltip. A click copies what `copied` gives. A long text is cut
/// before the icon.
pub(crate) fn copy(
    ui: &mut egui::Ui,
    text: &CopyText<'_>,
    copied: impl FnOnce() -> String,
) -> egui::Response {
    let link = Link {
        color: ui.visuals().text_color(),
        font: egui::TextStyle::Monospace.resolve(ui.style()),
        icon: icons::COPY,
        is_wrapped: false,
        text: text.shown,
    };
    let response = link.show(ui).on_hover_ui(|hint| copy_hint(hint, text));
    if response.clicked() {
        ui.copy_text(copied());
    }
    return response;
}

/// Draws a button that accepts a dragged thing. Without a color, it is off.
pub(crate) fn drop(
    ui: &egui::Ui,
    response: &egui::Response,
    label: &str,
    color: Option<Color32>,
) {
    let DropColors { fill, text } = drop_colors(
        ui.visuals(),
        color,
        response.contains_pointer(),
    );
    ui.painter().rect_filled(response.rect, theme::RADIUS, fill);
    ui.painter().text(
        response.rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(FONT),
        text,
    );
}

/// Shows a button with an icon alone. A button that is on has the background of a selection.
pub(crate) fn icon(
    ui: &mut egui::Ui,
    icon: &str,
    is_on: bool,
) -> egui::Response {
    let mut text = RichText::new(icon).size(ICON_FONT);
    if !is_on {
        text = text.color(ui.visuals().weak_text_color());
    }
    let button = egui::Button::new(text)
        .selected(is_on)
        .frame_when_inactive(is_on)
        .min_size(egui::vec2(ICON_W, HEIGHT));
    let padding = ui.spacing().button_padding;
    // The space of a text makes the button too wide
    ui.spacing_mut().button_padding.x = (ICON_W - ICON_FONT) / 2.0;
    let response = ui.add(button);
    ui.spacing_mut().button_padding = padding;
    return response;
}

/// A button with a background. The text can have its own color.
pub(crate) fn normal(text: impl Into<RichText>) -> egui::Button<'static> {
    return egui::Button::new(text.into().size(FONT));
}

/// The button that the user came for: a bright blue. A fixed background: the pointer does not change it.
pub(crate) fn primary(text: &str) -> egui::Button<'static> {
    return normal(RichText::new(text).color(theme::ON_BLUE)).fill(theme::BLUE);
}

/// A button without a frame, such as "fetch": only the pointer shows its background.
pub(crate) fn quiet(
    text: &str,
    color: Color32,
) -> egui::Button<'static> {
    return egui::Button::new(RichText::new(text).size(FONT).color(color)).frame_when_inactive(false);
}

/// Shows that a work is in progress, with the size of an icon.
pub(crate) fn spinner(ui: &mut egui::Ui) -> egui::Response {
    return ui.add(egui::Spinner::new().size(ICON_FONT));
}

/// The width of a drop button that is as wide as its text.
pub(crate) fn width(
    ui: &egui::Ui,
    label: &str,
) -> f32 {
    let font = egui::FontId::proportional(FONT);
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        font,
        Color32::PLACEHOLDER,
    );
    return galley.size().x + 2.0 * PAD;
}

/// A word on the line of a project: only the pointer shows its background. True after a click.
pub(crate) fn word(
    ui: &mut egui::Ui,
    text: &str,
    hint: &str,
) -> bool {
    let color = ui.visuals().selection.stroke.color;
    return ui.add(quiet(text, color)).on_hover_text(hint).clicked();
}

/// The button that confirms: blue, or red.
fn confirm_button(
    visuals: &egui::Visuals,
    text: &str,
    tone: Tone,
) -> egui::Button<'static> {
    match tone {
        Tone::Danger => {
            let color = theme::ink(visuals, theme::RED);
            return normal(RichText::new(text).color(color)).fill(theme::tint(visuals, theme::RED));
        }
        Tone::Normal => return primary(text),
    }
}

/// The full texts, then what the click does. A very long text is cut: the copy has all of it.
fn copy_hint(
    ui: &mut egui::Ui,
    text: &CopyText<'_>,
) {
    ui.set_max_width(HINT_W);
    for hint in &text.hints {
        let mut job = LayoutJob::simple(
            hint.text.clone(),
            egui::TextStyle::Monospace.resolve(ui.style()),
            ui.visuals().text_color(),
            ui.available_width(),
        );
        job.wrap.max_rows = HINT_ROWS;
        let galley = ui.painter().layout_job(job);
        ui.label(galley);
        match hint.note {
            None => {}
            Some(note) => {
                ui.label(RichText::new(note).weak());
            }
        }
    }
    ui.add_space(theme::SMALL);
    ui.label(text.action);
}

fn drop_colors(
    visuals: &egui::Visuals,
    color: Option<Color32>,
    is_pointed: bool,
) -> DropColors {
    let color = match color {
        None => {
            return DropColors {
                fill: visuals.widgets.inactive.weak_bg_fill,
                text: visuals.weak_text_color().gamma_multiply(0.6),
            };
        }
        Some(color) => color,
    };
    let fill = theme::tint(visuals, color);
    if is_pointed {
        return DropColors {
            fill: fill.lerp_to_gamma(color, 0.35),
            text: visuals.strong_text_color(),
        };
    }
    return DropColors {
        fill,
        text: theme::ink(visuals, color),
    };
}

fn link_icon_color(
    visuals: &egui::Visuals,
    is_pointed: bool,
) -> Color32 {
    if is_pointed {
        return visuals.strong_text_color();
    }
    return visuals.weak_text_color();
}

/// The width of the icon of a link, with the space before it.
fn link_icon_width(icon: &str) -> f32 {
    if icon.is_empty() {
        return 0.0;
    }
    return LINK_ICON_FONT + theme::SMALL;
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::paint;

    #[test]
    fn copy_hint_cuts_a_very_long_text() {
        let hint = |text: &str, note| {
            return Hint {
                note,
                text: text.to_owned(),
            };
        };
        let text = CopyText {
            action: "Click to copy",
            hints: vec![
                hint("git switch fix", Some("run by git")),
                hint(&"0123456789 ".repeat(400), None),
                hint(&"line\n".repeat(400), None),
            ],
            shown: "",
        };
        let window = paint(WINDOW, text, |ui, shown| {
            copy_hint(ui, shown);
        });
        let rows: Vec<usize> = window.painted().iter().map(|found| return found.rows).collect();
        assert_eq!(rows, [1, 1, HINT_ROWS, HINT_ROWS, 1]);
    }

    #[test]
    fn end_buttons_put_the_blue_one_on_the_right() {
        let shown = |buttons: EndButtons<'static>| {
            let window = paint(WINDOW, buttons, |ui, end| {
                end.show_after(ui, |left| {
                    left.label("on main");
                });
            });
            let mut texts = window.painted();
            texts.sort_by(|one, other| return one.rect.left().total_cmp(&other.rect.left()));
            return texts.into_iter().map(|found| return found.text).collect::<Vec<_>>();
        };
        let dialog = EndButtons::new("Delete", true);
        assert_eq!(
            shown(dialog),
            ["on main", "Cancel", "Delete"]
        );
        let form = EndButtons {
            has_cancel: false,
            ..EndButtons::new("Commit", false)
        };
        assert_eq!(shown(form), ["on main", "Commit"]);
    }

    #[test]
    fn link_puts_its_icon_after_the_last_word_and_the_pointer_underlines_each_line() {
        let long = "a title with a lot of words ".repeat(8);
        for is_wrapped in [false, true] {
            let mut window = paint(
                egui::vec2(400.0, 300.0),
                long.clone(),
                |ui, text| {
                    let link = Link {
                        color: ui.visuals().text_color(),
                        font: egui::TextStyle::Body.resolve(ui.style()),
                        icon: icons::EDIT,
                        is_wrapped,
                        text,
                    };
                    link.show(ui);
                },
            );
            let lines = |shown: &Harness<'_, Tested<String, ()>>| {
                return shown
                    .output()
                    .shapes
                    .iter()
                    .filter(|clipped| {
                        return matches!(
                            clipped.shape,
                            egui::Shape::LineSegment { .. }
                        );
                    })
                    .count();
            };
            let texts = window.painted();
            let (title, pencil) = (&texts[0], &texts[1]);
            assert_eq!(title.is_cut, !is_wrapped);
            assert_eq!(title.rows > 1, is_wrapped);
            assert!(
                pencil.rect.right() <= 400.0,
                "{:?}",
                pencil.rect
            );
            assert!(pencil.rect.bottom() <= title.rect.bottom() + 2.0);
            assert!(pencil.rect.bottom() > title.rect.bottom() - 16.0);
            assert_eq!(
                lines(&window),
                0,
                "no line without the pointer"
            );
            let rows = title.rows;
            let (inside, outside) = (
                title.rect.center(),
                egui::pos2(390.0, 290.0),
            );
            window.move_to(inside);
            assert_eq!(lines(&window), rows);
            window.click_at(inside);
            window.move_to(outside);
            assert_eq!(
                lines(&window),
                0,
                "a click leaves no line"
            );
            window.press(egui::Key::Tab);
            assert_eq!(lines(&window), rows, "the focus");
        }
    }

    #[test]
    fn spinner_has_the_size_of_an_icon() {
        let window = paint(WINDOW, (), |ui, ()| {
            spinner(ui);
        });
        let shown = window.get_by_role(egui::Role::ProgressIndicator);
        assert_eq!(
            shown.rect().size(),
            egui::Vec2::splat(ICON_FONT)
        );
    }

    #[test]
    fn the_buttons_have_one_height_and_one_width_for_a_text() {
        let window = paint(WINDOW, Vec::new(), |ui, sizes| {
            let color = ui.visuals().weak_text_color();
            let text = "new branch";
            let texts = egui::vec2(width(ui, text), HEIGHT);
            *sizes = [
                primary(text),
                normal(text),
                quiet(text, color),
            ]
            .into_iter()
            .map(|button| return (ui.add(button).rect.size(), texts))
            .collect();
            let options = icon(ui, icons::OPTIONS, false).rect.size();
            sizes.push((options, egui::vec2(ICON_W, HEIGHT)));
        });
        for (size, expected) in &window.state().data {
            assert!(
                (*size - *expected).length() < 1.0,
                "{size} {expected}"
            );
        }
    }
}
