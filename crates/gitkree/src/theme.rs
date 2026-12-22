//! The look of the app: the fonts, the colors and the frame of the dialogs. A color of the app is one strong
//! color: [`tint`] gives its background, and [`ink`] its text, in the light and the dark mode.

use std::sync::Arc;

use eframe::egui::style::ScrollStyle;
use eframe::egui::{
    self,
    Color32,
    CornerRadius,
    CursorIcon,
    FontData,
    FontDefinitions,
    FontFamily,
    FontId,
    Margin,
    RichText,
    Stroke,
    Theme,
    ThemePreference,
};
use egui_phosphor::Variant;

pub(crate) const AMBER: Color32 = Color32::from_rgb(239, 159, 39);
pub(crate) const BLUE: Color32 = Color32::from_rgb(55, 138, 221);
pub(crate) const GREEN: Color32 = Color32::from_rgb(29, 158, 117);
pub(crate) const RED: Color32 = Color32::from_rgb(226, 75, 74);

const DARK: Grays = Grays {
    button: Color32::from_rgb(0x2a, 0x2a, 0x2e),
    field: Color32::from_rgb(0x0a, 0x0a, 0x0a),
    hover: Color32::from_rgb(0x30, 0x30, 0x36),
    line: Color32::from_rgb(0x2c, 0x2c, 0x30),
    page: Color32::from_rgb(0x16, 0x16, 0x18),
    surface: Color32::from_rgb(0x1f, 0x1f, 0x22),
    text: Color32::from_rgb(0xed, 0xed, 0xee),
    weak: Color32::from_rgb(0xa0, 0xa0, 0xa8),
};
/// The name that `egui_phosphor` gives to the font of the icons.
const ICONS: &str = "phosphor";
/// How near a text is to white, or to black in the light mode.
const INK: f32 = 0.5;
const LIGHT: Grays = Grays {
    button: Color32::from_rgb(0xec, 0xec, 0xef),
    field: Color32::from_rgb(0xec, 0xec, 0xef),
    hover: Color32::from_rgb(0xe4, 0xe4, 0xe8),
    line: Color32::from_rgb(0xdf, 0xdf, 0xe3),
    page: Color32::from_rgb(0xf6, 0xf6, 0xf8),
    surface: Color32::WHITE,
    text: Color32::from_rgb(0x1c, 0x1c, 0x1f),
    weak: Color32::from_rgb(0x66, 0x66, 0x6e),
};
const MODAL_MARGIN: i8 = 20;
const REGULAR: &str = "inter";
const STRONG: &str = "inter-strong";
/// How near a background is to its color.
const TINT: f32 = 0.25;

/// The colors of a mode that are not the color of a thing.
struct Grays {
    button: Color32,
    /// The background of a text field.
    field: Color32,
    hover: Color32,
    line: Color32,
    page: Color32,
    /// The cards, the dialogs and the menus.
    surface: Color32,
    text: Color32,
    weak: Color32,
}

/// Changes the theme. The next frame shows it.
pub(crate) fn choose(ctx: &egui::Context, wanted: ThemePreference) {
    if ctx.options(|options| return options.theme_preference) == wanted {
        return;
    }
    ctx.set_theme(wanted);
    ctx.request_repaint();
}

/// The color of a text or of an icon on a [`tint`], or on the page.
pub(crate) fn ink(visuals: &egui::Visuals, color: Color32) -> Color32 {
    if visuals.dark_mode {
        return color.lerp_to_gamma(Color32::WHITE, INK);
    }
    return color.lerp_to_gamma(Color32::BLACK, INK);
}

/// A dialog over the window, with space around its content.
pub(crate) fn modal(ctx: &egui::Context, name: &str) -> egui::Modal {
    let frame = egui::Frame::popup(&ctx.global_style())
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(MODAL_MARGIN));
    return egui::Modal::new(egui::Id::unique(name)).frame(frame);
}

/// The color of a small text or of an icon on the page: the light page needs a darker one.
pub(crate) fn readable(visuals: &egui::Visuals, color: Color32) -> Color32 {
    if visuals.dark_mode {
        return color;
    }
    return color.lerp_to_gamma(Color32::BLACK, 0.4);
}

/// Sets the fonts, the colors and the spaces of the app.
pub(crate) fn set(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.style_mut_of(Theme::Dark, |style| set_style(style, &DARK));
    ctx.style_mut_of(Theme::Light, |style| set_style(style, &LIGHT));
}

/// A text that stands out: the name of a project or of a worktree.
pub(crate) fn strong(text: impl Into<String>) -> RichText {
    return RichText::new(text)
        .family(FontFamily::Name(STRONG.into()))
        .strong();
}

/// The soft background of a thing that has this color.
pub(crate) fn tint(visuals: &egui::Visuals, color: Color32) -> Color32 {
    return visuals.panel_fill.lerp_to_gamma(color, TINT);
}

/// Inter for the texts, then the fonts of egui for the characters that it does not have, then the icons.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, Variant::Regular);
    let regular = FontData::from_static(include_bytes!("../fonts/Inter-Regular.ttf"));
    let strong = FontData::from_static(include_bytes!("../fonts/Inter-SemiBold.ttf"));
    fonts
        .font_data
        .insert(REGULAR.to_owned(), Arc::new(regular));
    fonts.font_data.insert(STRONG.to_owned(), Arc::new(strong));
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    let mut stronger = proportional.clone();
    proportional.insert(0, REGULAR.to_owned());
    stronger.insert(0, STRONG.to_owned());
    fonts
        .families
        .insert(FontFamily::Name(STRONG.into()), stronger);
    // `add_to_fonts` adds the icons to the proportional texts only
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push(ICONS.to_owned());
    return fonts;
}

/// Gives more space to the widgets than the egui defaults, and the colors of the app.
fn set_style(style: &mut egui::Style, grays: &Grays) {
    set_visuals(&mut style.visuals, grays);
    let heading = FontId::new(16.0, FontFamily::Name(STRONG.into()));
    style.text_styles.insert(egui::TextStyle::Heading, heading);
    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(10.0, 8.0);
    spacing.button_padding = egui::vec2(12.0, 5.0);
    spacing.interact_size.y = 26.0;
    spacing.indent = 22.0;
    // A fixed bar: the floating one of egui only shows itself on a hover, with an animation
    spacing.scroll = ScrollStyle::solid();
}

fn set_visuals(visuals: &mut egui::Visuals, grays: &Grays) {
    // No vertical line on the left of an indented list
    visuals.indent_has_left_vline = false;
    // A hand on the buttons and on the other widgets that do an action
    visuals.interact_cursor = Some(CursorIcon::PointingHand);
    visuals.panel_fill = grays.page;
    visuals.text_edit_bg_color = Some(grays.field);
    visuals.window_fill = grays.surface;
    visuals.window_stroke = Stroke::new(1.0, grays.line);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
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
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke = Stroke::new(1.0, grays.text);
        widget.corner_radius = CornerRadius::same(8);
        widget.expansion = 0.0;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::icons;

    /// A context with the fonts and the style of the app: a text in a font that egui does not know stops the
    /// test.
    pub(crate) fn context() -> egui::Context {
        let ctx = egui::Context::default();
        set(&ctx);
        return ctx;
    }

    /// The contrast of WCAG 2 between two opaque colors, from 1 to 21.
    pub(crate) fn contrast(first: Color32, second: Color32) -> f32 {
        let light = |color: Color32| {
            let [red, green, blue, _] = egui::Rgba::from(color).to_array();
            return 0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05;
        };
        let (one, other) = (light(first), light(second));
        return one.max(other) / one.min(other);
    }

    #[test]
    fn each_text_font_has_the_icons() {
        let mut found = Vec::new();
        let mut output = context().run_ui(egui::RawInput::default(), |ui| {
            found = [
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
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        assert_eq!(found, [true, true, true]);
    }

    #[test]
    fn inter_has_no_icon() {
        let ctx = egui::Context::default();
        let mut only_text = fonts();
        for family in only_text.families.values_mut() {
            family.retain(|font| return font == REGULAR || font == STRONG);
        }
        only_text
            .families
            .retain(|_, family| return !family.is_empty());
        only_text
            .families
            .insert(FontFamily::Monospace, vec![REGULAR.to_owned()]);
        ctx.set_fonts(only_text);
        let mut found = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for family in [FontFamily::Proportional, FontFamily::Name(STRONG.into())] {
                let font = FontId::new(13.0, family);
                for icon in [icons::AHEAD, icons::BEHIND, icons::OPTIONS] {
                    found.push(ui.fonts_mut(|fonts| return fonts.has_glyphs(&font, icon)));
                }
            }
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        assert_eq!(found, [false; 6], "Phosphor draws them");
    }

    #[test]
    fn the_scroll_bar_stays_on_the_screen() {
        let ctx = context();
        assert!(!ctx.style_of(Theme::Dark).spacing.scroll.floating);
        assert!(!ctx.style_of(Theme::Light).spacing.scroll.floating);
    }

    #[test]
    fn the_texts_are_readable_in_the_two_modes() {
        let ctx = context();
        for mode in [Theme::Dark, Theme::Light] {
            let style = ctx.style_of(mode);
            let visuals = &style.visuals;
            for color in [AMBER, BLUE, GREEN, RED] {
                let found = contrast(ink(visuals, color), tint(visuals, color));
                assert!(found >= 4.5, "{mode:?} {color:?} {found}");
            }
            for back in [visuals.panel_fill, visuals.window_fill] {
                let found = contrast(visuals.weak_text_color(), back);
                assert!(found >= 4.5, "{mode:?} {back:?} {found}");
            }
        }
    }
}
