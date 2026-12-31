//! The look of the app: the fonts, the colors and the frame of the dialogs. A color of the app is one strong
//! color: [`tint`] gives its background, and [`ink`] its text, in the light and the dark mode.

use std::sync::Arc;

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::CursorIcon;
use eframe::egui::FontData;
use eframe::egui::FontDefinitions;
use eframe::egui::FontFamily;
use eframe::egui::FontId;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::Stroke;
use eframe::egui::Theme;
use eframe::egui::ThemePreference;
use eframe::egui::style::ScrollStyle;
use egui_phosphor::Variant;
use serde::Deserialize;
use serde::Serialize;

pub(crate) const AMBER: Color32 = Color32::from_rgb(239, 159, 39);
/// The space around the content of the top and of the bottom of the sidebar.
pub(crate) const BAR_MARGIN: Margin = Margin::symmetric(8, 16);
/// The space on the sides of the text of a button or of a field there: it starts over the names of the projects.
pub(crate) const BAR_TEXT: i8 = 12;
pub(crate) const BLUE: Color32 = Color32::from_rgb(55, 138, 221);
/// The space around the text of a field that has its own frame.
pub(crate) const FIELD_MARGIN: Margin = Margin::same(8);
/// The space around the content of the footer: it is a thin line.
pub(crate) const FOOTER_MARGIN: Margin = Margin::symmetric(16, 4);
pub(crate) const GREEN: Color32 = Color32::from_rgb(29, 158, 117);
/// The height of the first line of a panel, with the space above its line: the lines of the panels are aligned.
pub(crate) const HEADER_H: f32 = ROW_H + MEDIUM;
/// The space around the content of a dialog.
pub(crate) const LARGE: f32 = 24.0;
/// The space between two blocks.
pub(crate) const MEDIUM: f32 = 16.0;
/// The text on a background of [`BLUE`].
pub(crate) const ON_BLUE: Color32 = Color32::from_rgb(0x03, 0x14, 0x22);
/// The space around the content of a panel.
pub(crate) const PANEL_MARGIN: Margin = Margin::same(16);
/// The corners of a button, of a field and of a row.
pub(crate) const RADIUS: CornerRadius = CornerRadius::same(8);
/// The corners of a dialog and of a notification.
pub(crate) const RADIUS_DIALOG: CornerRadius = CornerRadius::same(12);
/// The corners of a menu, of its rows and of a tooltip.
pub(crate) const RADIUS_MENU: CornerRadius = CornerRadius::same(4);
pub(crate) const RED: Color32 = Color32::from_rgb(226, 75, 74);
/// Around the rows of a section, under its title.
pub(crate) const ROWS_MARGIN: Margin = Margin::same(4);
/// The height of a row, of a button and of a field.
pub(crate) const ROW_H: f32 = 28.0;
/// The space around the content of a section of the sidebar.
pub(crate) const SECTION_MARGIN: Margin = Margin::same(8);
/// The space inside a block.
pub(crate) const SMALL: f32 = 8.0;
/// The space between two things that go together.
pub(crate) const TINY: f32 = 4.0;
/// The height of the title of a project.
pub(crate) const TITLE_H: f32 = 32.0;

const DARK: Grays = Grays {
    button: Color32::from_rgb(0x2a, 0x2a, 0x2e),
    field: Color32::from_rgb(0x0a, 0x0a, 0x0a),
    hover: Color32::from_rgb(0x30, 0x30, 0x36),
    line: Color32::from_rgb(0x2c, 0x2c, 0x30),
    outline: Stroke::NONE,
    page: Color32::from_rgb(0x16, 0x16, 0x18),
    surface: Color32::from_rgb(0x1f, 0x1f, 0x22),
    text: Color32::from_rgb(0xed, 0xed, 0xee),
    weak: Color32::from_rgb(0xa0, 0xa0, 0xa8),
};
const DARK_CONTRAST: Grays = Grays {
    button: Color32::from_rgb(0x2a, 0x2a, 0x30),
    field: Color32::from_rgb(0x00, 0x00, 0x00),
    hover: Color32::from_rgb(0x3a, 0x3a, 0x42),
    line: Color32::from_rgb(0x5a, 0x5a, 0x63),
    outline: Stroke {
        color: Color32::from_rgb(0x5a, 0x5a, 0x63),
        width: 1.0,
    },
    page: Color32::from_rgb(0x0e, 0x0e, 0x10),
    surface: Color32::from_rgb(0x17, 0x17, 0x1a),
    text: Color32::from_rgb(0xf6, 0xf6, 0xf7),
    weak: Color32::from_rgb(0xbc, 0xbc, 0xc4),
};
/// The name that `egui_phosphor` gives to the font of the icons.
const ICONS: &str = "phosphor";
/// How near a text is to white, or to black in the light mode.
const INK: f32 = 0.5;
const LIGHT: Grays = Grays {
    button: Color32::from_rgb(0xd8, 0xd8, 0xde),
    field: Color32::from_rgb(0xdd, 0xdd, 0xe3),
    hover: Color32::from_rgb(0xcb, 0xcb, 0xd3),
    line: Color32::from_rgb(0xb4, 0xb4, 0xbd),
    outline: Stroke::NONE,
    page: Color32::from_rgb(0xe9, 0xe9, 0xed),
    surface: Color32::from_rgb(0xf7, 0xf7, 0xf9),
    text: Color32::from_rgb(0x16, 0x16, 0x1a),
    weak: Color32::from_rgb(0x4a, 0x4a, 0x52),
};
const LIGHT_CONTRAST: Grays = Grays {
    button: Color32::from_rgb(0xde, 0xde, 0xe4),
    field: Color32::from_rgb(0xe6, 0xe6, 0xeb),
    hover: Color32::from_rgb(0xcf, 0xcf, 0xd8),
    line: Color32::from_rgb(0x8a, 0x8a, 0x95),
    outline: Stroke {
        color: Color32::from_rgb(0x8a, 0x8a, 0x95),
        width: 1.0,
    },
    page: Color32::from_rgb(0xf1, 0xf1, 0xf4),
    surface: Color32::WHITE,
    text: Color32::from_rgb(0x0c, 0x0c, 0x0f),
    weak: Color32::from_rgb(0x3a, 0x3a, 0x42),
};
/// The background of a row of a menu goes out of the row: less space to the side of the menu, and between two rows.
const MENU_ROW_OUT: Margin = Margin::same(2);
/// Around a text of a menu: with the part of the background that goes out of the row, it is [`SMALL`].
const MENU_TEXT_MARGIN: Margin = Margin::symmetric(6, 0);
const MODAL_MARGIN: Margin = Margin::same(24);
const REGULAR: &str = "inter";
const STRONG: &str = "inter-strong";
/// How near a background is to its color.
const TINT: f32 = 0.25;

/// The theme that the user chooses. The names are in the saved options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Choice {
    Dark,
    DarkContrast,
    Light,
    LightContrast,
    #[default]
    System,
    SystemContrast,
}

impl Choice {
    pub(crate) const fn follows_system(self) -> bool {
        return matches!(
            self,
            Self::System | Self::SystemContrast
        );
    }

    pub(crate) const fn has_contrast(self) -> bool {
        return matches!(
            self,
            Self::DarkContrast | Self::LightContrast | Self::SystemContrast
        );
    }

    /// The mode, without the contrast.
    pub(crate) const fn mode(self) -> ThemePreference {
        match self {
            Self::Dark | Self::DarkContrast => return ThemePreference::Dark,
            Self::Light | Self::LightContrast => return ThemePreference::Light,
            Self::System | Self::SystemContrast => return ThemePreference::System,
        }
    }

    pub(crate) const fn new(
        mode: ThemePreference,
        has_contrast: bool,
    ) -> Self {
        match (mode, has_contrast) {
            (ThemePreference::Dark, false) => return Self::Dark,
            (ThemePreference::Dark, true) => return Self::DarkContrast,
            (ThemePreference::Light, false) => return Self::Light,
            (ThemePreference::Light, true) => return Self::LightContrast,
            (ThemePreference::System, false) => return Self::System,
            (ThemePreference::System, true) => return Self::SystemContrast,
        }
    }

    /// The colors of the dark mode, then the ones of the light mode.
    const fn grays(self) -> [&'static Grays; 2] {
        if self.has_contrast() {
            return [&DARK_CONTRAST, &LIGHT_CONTRAST];
        }
        return [&DARK, &LIGHT];
    }
}

/// How the letters are drawn. The names are in the saved options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum TextEdges {
    /// The lines of the letters are on the pixels. A screen with few pixels changes their shape.
    #[default]
    Sharp,
    /// The letters keep the shape of the font.
    Smooth,
}

impl TextEdges {
    const fn follows_pixels(self) -> bool {
        match self {
            Self::Sharp => return true,
            Self::Smooth => return false,
        }
    }
}

/// What the user chooses for the look of the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub text: TextEdges,
    pub theme: Choice,
}

/// The colors of a mode that are not the color of a thing.
struct Grays {
    button: Color32,
    /// The background of a text field.
    field: Color32,
    hover: Color32,
    line: Color32,
    /// The line around a button and a text field.
    outline: Stroke,
    page: Color32,
    /// The cards, the dialogs and the menus.
    surface: Color32,
    text: Color32,
    weak: Color32,
}

/// The background of the title of a project that is not open.
pub(crate) const fn band(visuals: &egui::Visuals) -> Color32 {
    return visuals.widgets.inactive.weak_bg_fill;
}

/// Changes the look. The next frame shows it.
pub(crate) fn choose(
    ctx: &egui::Context,
    wanted: Look,
) {
    let id = egui::Id::unique("look");
    if ctx.data(|data| return data.get_temp(id)) == Some(wanted) {
        return;
    }
    ctx.data_mut(|data| return data.insert_temp(id, wanted));
    let [dark, light] = wanted.theme.grays();
    for (mode, grays) in [
        (Theme::Dark, dark),
        (Theme::Light, light),
    ] {
        ctx.style_mut_of(mode, |style| {
            set_visuals(&mut style.visuals, grays);
            style.visuals.text_options.font_hinting = wanted.text.follows_pixels();
        });
    }
    ctx.set_theme(wanted.theme.mode());
    ctx.request_repaint();
}

/// The color, nearer to the color of the texts in a theme with more contrast.
pub(crate) fn contrasted(
    visuals: &egui::Visuals,
    color: Color32,
) -> Color32 {
    if has_contrast(visuals) {
        return color.lerp_to_gamma(visuals.text_color(), 0.25);
    }
    return color;
}

/// The visuals of egui have no place for the choice: the color of the page tells it.
pub(crate) fn has_contrast(visuals: &egui::Visuals) -> bool {
    return [DARK_CONTRAST.page, LIGHT_CONTRAST.page].contains(&visuals.panel_fill);
}

/// The color of a text or of an icon on a [`tint`], or on the page.
pub(crate) fn ink(
    visuals: &egui::Visuals,
    color: Color32,
) -> Color32 {
    if visuals.dark_mode {
        return color.lerp_to_gamma(Color32::WHITE, INK);
    }
    return color.lerp_to_gamma(Color32::BLACK, INK);
}

/// Shows the rows of a list that scrolls. It cuts what goes out of it: the first and the last backgrounds need a space.
pub(crate) fn menu_list(
    ui: &mut egui::Ui,
    rows: impl FnOnce(&mut egui::Ui),
) {
    menu_rows(ui);
    egui::Frame::new()
        .inner_margin(Margin {
            left: 0,
            right: 0,
            ..MENU_ROW_OUT
        })
        .show(ui, rows);
}

/// Gives the rows of a menu the same corners as the menu, and their margins. Each submenu needs it.
pub(crate) fn menu_rows(ui: &mut egui::Ui) {
    ui.spacing_mut().button_padding.x = MENU_TEXT_MARGIN.leftf();
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = RADIUS_MENU;
        widget.expansion = MENU_ROW_OUT.topf();
    }
}

/// A text of a menu that is not a button. It starts over the texts of the rows.
pub(crate) fn menu_text(
    ui: &mut egui::Ui,
    text: RichText,
) {
    egui::Frame::new().inner_margin(MENU_TEXT_MARGIN).show(ui, |inside| {
        return inside.label(text.weak());
    });
}

/// A dialog over the window, with space around its content.
pub(crate) fn modal(
    ctx: &egui::Context,
    id: egui::Id,
) -> egui::Modal {
    let frame = egui::Frame::popup(&ctx.global_style())
        .corner_radius(RADIUS_DIALOG)
        .inner_margin(MODAL_MARGIN);
    return egui::Modal::new(id).frame(frame);
}

/// The color of a small text or of an icon on the page: the light page needs a darker one.
pub(crate) fn readable(
    visuals: &egui::Visuals,
    color: Color32,
) -> Color32 {
    if visuals.dark_mode {
        return contrasted(visuals, color);
    }
    return contrasted(
        visuals,
        color.lerp_to_gamma(Color32::BLACK, 0.5),
    );
}

/// A line between two blocks, with [`MEDIUM`] above and below it.
pub(crate) fn separator(ui: &mut egui::Ui) {
    // The space between two widgets gives the other half
    ui.add(egui::Separator::default().spacing(MEDIUM));
}

/// Sets the fonts, the colors and the spaces of the app.
pub(crate) fn set(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.style_mut_of(Theme::Dark, |style| {
        set_style(style, &DARK);
    });
    ctx.style_mut_of(Theme::Light, |style| {
        set_style(style, &LIGHT);
    });
}

/// The font of a text that stands out: the name of a project or of a worktree.
pub(crate) fn strong_font(style: &egui::Style) -> FontId {
    let size = egui::TextStyle::Button.resolve(style).size;
    return FontId::new(size, FontFamily::Name(STRONG.into()));
}

/// The soft background of a thing that has this color.
pub(crate) fn tint(
    visuals: &egui::Visuals,
    color: Color32,
) -> Color32 {
    return visuals.panel_fill.lerp_to_gamma(color, TINT);
}

/// The title of a dialog or of a panel, with the space below it.
pub(crate) fn title(
    ui: &mut egui::Ui,
    text: impl Into<RichText>,
) {
    ui.heading(text);
    ui.add_space(SMALL);
}

/// Inter for the texts, then the fonts of egui for the characters that it does not have, then the icons.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, Variant::Regular);
    let regular = FontData::from_static(include_bytes!(
        "../fonts/Inter-Regular.ttf"
    ));
    let strong = FontData::from_static(include_bytes!(
        "../fonts/Inter-SemiBold.ttf"
    ));
    fonts.font_data.insert(REGULAR.to_owned(), Arc::new(regular));
    fonts.font_data.insert(STRONG.to_owned(), Arc::new(strong));
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    let mut stronger = proportional.clone();
    proportional.insert(0, REGULAR.to_owned());
    stronger.insert(0, STRONG.to_owned());
    fonts.families.insert(
        FontFamily::Name(STRONG.into()),
        stronger,
    );
    // `add_to_fonts` adds the icons to the proportional texts only
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push(ICONS.to_owned());
    return fonts;
}

/// Gives more space to the widgets than the egui defaults, and the colors of the app.
fn set_style(
    style: &mut egui::Style,
    grays: &Grays,
) {
    set_visuals(&mut style.visuals, grays);
    let heading = FontId::new(16.0, FontFamily::Name(STRONG.into()));
    style.text_styles.insert(egui::TextStyle::Heading, heading);
    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(SMALL, SMALL);
    spacing.button_padding = egui::vec2(MEDIUM, TINY);
    spacing.interact_size.y = ROW_H;
    spacing.indent = LARGE;
    // A fixed bar: the floating one of egui only shows itself on a hover, with an animation
    spacing.scroll = ScrollStyle::solid();
}

fn set_visuals(
    visuals: &mut egui::Visuals,
    grays: &Grays,
) {
    // No vertical line on the left of an indented list
    visuals.indent_has_left_vline = false;
    // A hand on the buttons and on the other widgets that do an action
    visuals.interact_cursor = Some(CursorIcon::PointingHand);
    visuals.panel_fill = grays.page;
    visuals.text_edit_bg_color = Some(grays.field);
    visuals.window_fill = grays.surface;
    visuals.window_stroke = Stroke::new(1.0, grays.line);
    visuals.window_corner_radius = RADIUS_DIALOG;
    visuals.menu_corner_radius = RADIUS_MENU;
    visuals.weak_text_color = Some(grays.weak);
    visuals.error_fg_color = ink(visuals, RED);
    visuals.warn_fg_color = ink(visuals, AMBER);
    visuals.selection.bg_fill = tint(visuals, BLUE);
    visuals.selection.stroke = Stroke::new(1.0, ink(visuals, BLUE));
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, grays.line);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, grays.text);
    for (widget, fill) in [
        (&mut widgets.inactive, grays.button),
        (&mut widgets.hovered, grays.hover),
        (&mut widgets.active, grays.hover),
        (&mut widgets.open, grays.hover),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = grays.outline;
        widget.fg_stroke = Stroke::new(1.0, grays.text);
        widget.corner_radius = RADIUS;
        widget.expansion = 0.0;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::icons;
    use crate::screen::Screen as _;
    use crate::screen::WINDOW;
    use crate::screen::paint;

    pub(crate) struct ThemeCase {
        pub choice: Choice,
        /// The least contrast of its small texts.
        pub least: f32,
        pub visuals: egui::Visuals,
    }

    /// A context with the fonts and the style of the app: a text in a font that egui does not know stops the
    /// test.
    pub(crate) fn context() -> egui::Context {
        let ctx = egui::Context::default();
        set(&ctx);
        return ctx;
    }

    /// The contrast of WCAG 2 between two opaque colors, from 1 to 21.
    pub(crate) fn contrast(
        first: Color32,
        second: Color32,
    ) -> f32 {
        let light = |color: Color32| {
            let [red, green, blue, _] = egui::Rgba::from(color).to_array();
            return 0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05;
        };
        let (one, other) = (light(first), light(second));
        return one.max(other) / one.min(other);
    }

    pub(crate) fn each_theme() -> Vec<ThemeCase> {
        return [
            (Choice::Dark, 4.5, Theme::Dark),
            (Choice::DarkContrast, 7.0, Theme::Dark),
            (Choice::Light, 5.0, Theme::Light),
            (Choice::LightContrast, 7.0, Theme::Light),
        ]
        .into_iter()
        .map(|(choice, least, mode)| {
            let ctx = context();
            choose(
                &ctx,
                Look {
                    theme: choice,
                    ..Look::default()
                },
            );
            return ThemeCase {
                choice,
                least,
                visuals: ctx.style_of(mode).visuals.clone(),
            };
        })
        .collect();
    }

    #[test]
    fn a_choice_is_a_mode_and_a_contrast() {
        for choice in [
            Choice::Dark,
            Choice::DarkContrast,
            Choice::Light,
            Choice::LightContrast,
            Choice::System,
            Choice::SystemContrast,
        ] {
            assert_eq!(
                Choice::new(choice.mode(), choice.has_contrast()),
                choice
            );
        }
    }

    #[test]
    fn choose_changes_the_colors_and_back() {
        let ctx = context();
        let page = |theme| {
            choose(
                &ctx,
                Look {
                    theme,
                    ..Look::default()
                },
            );
            return ctx.style_of(Theme::Light).visuals.panel_fill;
        };
        assert_eq!(
            page(Choice::SystemContrast),
            LIGHT_CONTRAST.page
        );
        assert_eq!(page(Choice::System), LIGHT.page);
    }

    #[test]
    fn choose_changes_the_letters_in_the_two_modes_and_back() {
        let ctx = context();
        for (text, has_hinting) in [
            (TextEdges::Smooth, false),
            (TextEdges::Sharp, true),
        ] {
            choose(
                &ctx,
                Look {
                    text,
                    ..Look::default()
                },
            );
            for mode in [Theme::Dark, Theme::Light] {
                let options = ctx.style_of(mode).visuals.text_options;
                assert_eq!(
                    options.font_hinting, has_hinting,
                    "{text:?} {mode:?}"
                );
            }
        }
    }

    #[test]
    fn contrast_themes_have_more_contrast() {
        for (soft, strong) in [
            (&DARK, &DARK_CONTRAST),
            (&LIGHT, &LIGHT_CONTRAST),
        ] {
            for part in [
                |grays: &Grays| return grays.line,
                |grays: &Grays| return grays.text,
                |grays: &Grays| return grays.weak,
            ] {
                let less = contrast(part(soft), soft.page);
                assert!(
                    contrast(part(strong), strong.page) > less + 1.0,
                    "{less}"
                );
            }
        }
    }

    #[test]
    fn each_text_font_has_the_icons() {
        let window = paint(WINDOW, Vec::new(), |ui, found| {
            *found = [
                FontFamily::Monospace,
                FontFamily::Name(STRONG.into()),
                FontFamily::Proportional,
            ]
            .map(|family| {
                let font = FontId::new(13.0, family);
                return ui.fonts_mut(|fonts| return fonts.has_glyphs(&font, icons::COPY));
            })
            .to_vec();
        });
        assert_eq!(window.state().data, [true, true, true]);
    }

    #[test]
    fn inter_has_no_icon() {
        let ctx = egui::Context::default();
        let mut only_text = fonts();
        for family in only_text.families.values_mut() {
            family.retain(|font| return font == REGULAR || font == STRONG);
        }
        only_text.families.retain(|_, family| return !family.is_empty());
        only_text.families.insert(
            FontFamily::Monospace,
            vec![REGULAR.to_owned()],
        );
        ctx.set_fonts(only_text);
        let mut found = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for family in [
                FontFamily::Proportional,
                FontFamily::Name(STRONG.into()),
            ] {
                let font = FontId::new(13.0, family);
                for icon in [
                    icons::AHEAD,
                    icons::BEHIND,
                    icons::OPTIONS,
                ] {
                    found.push(ui.fonts_mut(|fonts| return fonts.has_glyphs(&font, icon)));
                }
            }
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        assert_eq!(found, [false; 6], "Phosphor draws them");
    }

    #[test]
    fn menu_list_does_not_cut_the_backgrounds_of_its_rows() {
        let mut window = paint(WINDOW, (), |ui, ()| {
            egui::ScrollArea::vertical().show(ui, |list| {
                menu_list(list, |rows| {
                    for name in ["Auto", "Dark"] {
                        let _row = rows.button(name);
                    }
                });
            });
        });
        let hovered = window.ctx.global_style().visuals.widgets.hovered.weak_bg_fill;
        for name in ["Auto", "Dark"] {
            window.move_to(window.center(name));
            let is_full = window.output().shapes.iter().any(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Rect(back)
                    if back.fill == hovered && clipped.clip_rect.y_range().intersection(back.rect.y_range()) == back.rect.y_range());
            });
            assert!(is_full, "{name}");
        }
    }

    #[test]
    fn menu_rows_have_more_space_around_the_text_than_around_the_background() {
        let mut window = paint(WINDOW, (), |ui, ()| {
            menu_rows(ui);
            menu_text(ui, RichText::new("Zoom"));
            let _row = ui.button("Zoom in");
        });
        let text = window.rect("Zoom in");
        assert!((window.rect("Zoom").left() - text.left()).abs() < 1.0);
        window.move_to(text.center());
        let hovered = window.ctx.global_style().visuals.widgets.hovered.weak_bg_fill;
        let has_space = window.output().shapes.iter().any(|clipped| {
            return matches!(&clipped.shape, egui::Shape::Rect(back) if back.fill == hovered
                && (text.left() - back.rect.left() - SMALL).abs() < 1.5);
        });
        assert!(has_space);
    }

    #[test]
    fn the_scroll_bar_stays_on_the_screen() {
        let ctx = context();
        assert!(!ctx.style_of(Theme::Dark).spacing.scroll.floating);
        assert!(!ctx.style_of(Theme::Light).spacing.scroll.floating);
    }

    #[test]
    fn the_texts_are_readable_in_each_theme() {
        assert!(contrast(ON_BLUE, BLUE) >= 4.5);
        for ThemeCase { choice, least, visuals } in each_theme() {
            for color in [AMBER, BLUE, GREEN, RED] {
                let found = contrast(
                    ink(&visuals, color),
                    tint(&visuals, color),
                );
                assert!(
                    found >= 4.5,
                    "{choice:?} {color:?} {found}"
                );
            }
            for back in [
                visuals.panel_fill,
                visuals.window_fill,
                band(&visuals),
            ] {
                let found = contrast(visuals.weak_text_color(), back);
                assert!(
                    found >= least,
                    "{choice:?} {back:?} {found}"
                );
            }
        }
    }
}
