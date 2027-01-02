//! What the tests of the UI add to `egui_kittest`: the style of the app, the answers of the frames, and the texts that
//! the app paints itself. The accessibility tree does not have these texts: `get_by_label` does not find them.

use std::mem;

use eframe::egui;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Vec2;
use egui_kittest::Harness;

use crate::theme;
use crate::zone::GRIP_DOT;

/// A window that is large enough for a dialog.
pub(crate) const WINDOW: Vec2 = Vec2::new(800.0, 600.0);

/// The actions of the user in a window, and what the window then shows. Each action runs the frames until the UI is
/// still, or some frames when it always moves, for example with a spinner.
pub(crate) trait Screen {
    /// The center of the first text that is `wanted`. The test stops without it.
    fn center(
        &self,
        wanted: &str,
    ) -> Pos2 {
        return self.rect(wanted).center();
    }

    fn click_at(
        &mut self,
        pos: Pos2,
    ) {
        self.press_button(pos, egui::PointerButton::Primary);
    }

    fn click_text(
        &mut self,
        wanted: &str,
    ) {
        self.click_at(self.center(wanted));
    }

    /// The cursor of the last frame.
    fn cursor(&self) -> egui::CursorIcon;

    fn double_click_at(
        &mut self,
        pos: Pos2,
    );

    /// Moves the pointer with the button down, from a place to a different one, and keeps the button down.
    fn drag(
        &mut self,
        from: Pos2,
        to: Pos2,
    );

    /// The place of the six dots of a grip in the last frame.
    fn grip(&self) -> Option<Rect>;

    fn has_text(
        &self,
        wanted: &str,
    ) -> bool {
        return !self.rects(wanted).is_empty();
    }

    fn move_to(
        &mut self,
        pos: Pos2,
    );

    /// The texts of the last frame, in the order of the paint.
    fn painted(&self) -> Vec<Painted>;

    fn press(
        &mut self,
        key: egui::Key,
    );

    /// A click with this button.
    fn press_button(
        &mut self,
        pos: Pos2,
        button: egui::PointerButton,
    );

    /// The place of the first text that is `wanted`. The test stops without it.
    fn rect(
        &self,
        wanted: &str,
    ) -> Rect {
        let first = self.rects(wanted).first().copied();
        assert!(
            first.is_some(),
            "no {wanted:?} in {:#?}",
            self.painted()
        );
        return first.unwrap_or(Rect::NOTHING);
    }

    /// The places of all the texts that are `wanted`.
    fn rects(
        &self,
        wanted: &str,
    ) -> Vec<Rect> {
        return self
            .painted()
            .iter()
            .filter(|found| return found.text == wanted)
            .map(|found| return found.rect)
            .collect();
    }

    fn release(
        &mut self,
        pos: Pos2,
    );
}

/// A text of the last frame.
#[derive(Clone, Debug)]
pub(crate) struct Painted {
    /// The alpha of its first letter: a pale text has less.
    pub alpha: u8,
    /// The part of the window that can show it.
    pub clip: Rect,
    /// The end of the text is not shown.
    pub is_cut: bool,
    pub rect: Rect,
    pub rows: usize,
    pub text: String,
}

/// What a window has during a test.
pub(crate) struct Tested<T, A> {
    /// What the frames gave since the last `answers`.
    pub answers: Vec<A>,
    pub data: T,
}

impl<T, A> Tested<T, A> {
    /// The answers of the frames since the last call.
    pub(crate) fn answers(&mut self) -> Vec<A> {
        return mem::take(&mut self.answers);
    }
}

impl<State> Screen for Harness<'_, State> {
    fn cursor(&self) -> egui::CursorIcon {
        return self.output().platform_output.cursor_icon;
    }

    fn double_click_at(
        &mut self,
        pos: Pos2,
    ) {
        // A frame of the harness takes a quarter of a second
        self.ctx
            .options_mut(|options| return options.input_options.max_double_click_delay = 5.0);
        self.click_at(pos);
        self.click_at(pos);
    }

    fn drag(
        &mut self,
        from: Pos2,
        to: Pos2,
    ) {
        self.hover_at(from);
        self.drag_at(from);
        // egui starts a drag after some points
        self.hover_at(Pos2::new(from.x, from.y + 20.0));
        self.hover_at(to);
        self.run_ok();
    }

    fn grip(&self) -> Option<Rect> {
        let side = (GRIP_DOT * self.ctx.pixels_per_point()).floor() / self.ctx.pixels_per_point();
        let dots: Vec<Rect> = self
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                #[expect(clippy::wildcard_enum_match_arm, reason = "only a dot is a rectangle")]
                match &clipped.shape {
                    egui::Shape::Rect(dot) => return Some(dot.rect),
                    _ => return None,
                }
            })
            .filter(|dot| {
                return [dot.width(), dot.height()]
                    .iter()
                    .all(|length| return (length - side).abs() < 0.01);
            })
            .collect();
        return (dots.len() == 6).then(|| {
            return dots.iter().fold(Rect::NOTHING, |all, dot| {
                return all.union(*dot);
            });
        });
    }

    fn move_to(
        &mut self,
        pos: Pos2,
    ) {
        self.hover_at(pos);
        self.run_ok();
    }

    fn painted(&self) -> Vec<Painted> {
        return self
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                #[expect(clippy::wildcard_enum_match_arm, reason = "only a text has a text")]
                match &clipped.shape {
                    egui::Shape::Text(found) => {
                        return Some(Painted {
                            alpha: found
                                .galley
                                .rows
                                .first()
                                .and_then(|row| return row.visuals.mesh.vertices.first())
                                .map_or(0, |letter| return letter.color.a()),
                            clip: clipped.clip_rect,
                            is_cut: found.galley.elided,
                            rect: clipped.shape.visual_bounding_rect(),
                            rows: found.galley.rows.len(),
                            text: found.galley.text().to_owned(),
                        });
                    }
                    _ => return None,
                }
            })
            .collect();
    }

    fn press(
        &mut self,
        key: egui::Key,
    ) {
        self.key_press(key);
        self.run_ok();
    }

    fn press_button(
        &mut self,
        pos: Pos2,
        button: egui::PointerButton,
    ) {
        self.hover_at(pos);
        for pressed in [true, false] {
            self.event(egui::Event::PointerButton {
                button,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            });
        }
        self.run_ok();
    }

    fn release(
        &mut self,
        pos: Pos2,
    ) {
        self.event(egui::Event::PointerButton {
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
            pos,
            pressed: false,
        });
        self.run_ok();
    }
}

/// A window that shows `data` with `frame`.
pub(crate) fn paint<'frame, T>(
    size: Vec2,
    data: T,
    mut frame: impl FnMut(&mut egui::Ui, &mut T) + 'frame,
) -> Harness<'frame, Tested<T, ()>> {
    return show(size, data, move |ui, shown| {
        frame(ui, shown);
        return None;
    });
}

/// A window that shows `data` with `frame`, and that keeps the answers of `frame`.
pub(crate) fn show<'frame, T, A>(
    size: Vec2,
    data: T,
    mut frame: impl FnMut(&mut egui::Ui, &mut T) -> Option<A> + 'frame,
) -> Harness<'frame, Tested<T, A>> {
    return Harness::builder()
        .with_size(size)
        .with_context_setup(theme::set)
        .build_ui_state(
            move |ui, shown: &mut Tested<T, A>| {
                // The harness puts a margin around the UI, and the window of the app has none
                let window = ui.ctx().content_rect();
                let mut full = ui.new_child(egui::UiBuilder::new().max_rect(window));
                full.set_clip_rect(window);
                shown.answers.extend(frame(&mut full, &mut shown.data));
            },
            Tested {
                answers: Vec::new(),
                data,
            },
        );
}
