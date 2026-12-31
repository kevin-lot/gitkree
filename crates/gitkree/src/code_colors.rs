//! The colors of the code: the ones of GitHub, from the package `@primer/primitives` 11.10.

use eframe::egui::Color32;
use eframe::egui::Visuals;
use gitkree_core::syntax::WordKind;

use crate::theme;

const DARK: Palette = Palette {
    comment: Color32::from_rgb(0x91, 0x98, 0xa1),
    constant: Color32::from_rgb(0x79, 0xc0, 0xff),
    entity: Color32::from_rgb(0xd2, 0xa8, 0xff),
    keyword: Color32::from_rgb(0xff, 0x7b, 0x72),
    regex: Color32::from_rgb(0x7e, 0xe7, 0x87),
    tag: Color32::from_rgb(0x7e, 0xe7, 0x87),
    text: Color32::from_rgb(0xa5, 0xd6, 0xff),
    variable: Color32::from_rgb(0xff, 0xa6, 0x57),
};
const DARK_CONTRAST: Palette = Palette {
    comment: Color32::from_rgb(0x91, 0x98, 0xa1),
    constant: Color32::from_rgb(0x91, 0xcb, 0xff),
    entity: Color32::from_rgb(0xdb, 0xb7, 0xff),
    keyword: Color32::from_rgb(0xff, 0x94, 0x92),
    regex: Color32::from_rgb(0x72, 0xf0, 0x88),
    tag: Color32::from_rgb(0x72, 0xf0, 0x88),
    text: Color32::from_rgb(0xad, 0xdc, 0xff),
    variable: Color32::from_rgb(0xff, 0xb7, 0x57),
};
const LIGHT: Palette = Palette {
    comment: Color32::from_rgb(0x59, 0x63, 0x6e),
    constant: Color32::from_rgb(0x05, 0x50, 0xae),
    entity: Color32::from_rgb(0x66, 0x39, 0xba),
    keyword: Color32::from_rgb(0xcf, 0x22, 0x2e),
    regex: Color32::from_rgb(0x11, 0x63, 0x29),
    tag: Color32::from_rgb(0x05, 0x50, 0xae),
    text: Color32::from_rgb(0x0a, 0x30, 0x69),
    variable: Color32::from_rgb(0x95, 0x38, 0x00),
};
const LIGHT_CONTRAST: Palette = Palette {
    comment: Color32::from_rgb(0x59, 0x63, 0x6e),
    constant: Color32::from_rgb(0x02, 0x3b, 0x95),
    entity: Color32::from_rgb(0x51, 0x25, 0x98),
    keyword: Color32::from_rgb(0xa0, 0x11, 0x1f),
    regex: Color32::from_rgb(0x02, 0x4c, 0x1a),
    tag: Color32::from_rgb(0x02, 0x3b, 0x95),
    text: Color32::from_rgb(0x03, 0x25, 0x63),
    variable: Color32::from_rgb(0x70, 0x2c, 0x00),
};

struct Palette {
    comment: Color32,
    constant: Color32,
    entity: Color32,
    keyword: Color32,
    regex: Color32,
    tag: Color32,
    text: Color32,
    variable: Color32,
}

/// The color of a word in the theme.
pub(crate) fn color(
    visuals: &Visuals,
    kind: WordKind,
) -> Color32 {
    let palette = match (
        visuals.dark_mode,
        theme::has_contrast(visuals),
    ) {
        (false, false) => LIGHT,
        (false, true) => LIGHT_CONTRAST,
        (true, false) => DARK,
        (true, true) => DARK_CONTRAST,
    };
    match kind {
        WordKind::Comment => return palette.comment,
        WordKind::Constant => return palette.constant,
        WordKind::Entity => return palette.entity,
        WordKind::Keyword => return palette.keyword,
        WordKind::Regex => return palette.regex,
        WordKind::Tag => return palette.tag,
        WordKind::Text => return palette.text,
        WordKind::Variable => return palette.variable,
    }
}
