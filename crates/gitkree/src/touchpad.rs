//! The scroll of a touchpad on Wayland. winit does not tell how the content continues when the
//! fingers leave it. Remove this module when winit or egui does it.

use std::mem;
use std::time::Duration;

use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::Modifiers;
use eframe::egui::MouseWheelSource;
use eframe::egui::MouseWheelUnit;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::TouchPhase;
use eframe::egui::Vec2;

/// The time constant of the glide, in seconds: its speed is divided by e in this time.
const DECAY_TIME: f32 = 0.325;
/// The highest speed of a glide, in points per second.
const MAX_SPEED: f32 = 8000.0;
/// The distance of the pointer that stops a glide: the fingers are on the touchpad again.
const POINTER_SLOP: f32 = 8.0;
/// After this time without a move, in seconds, the fingers rest. egui then makes the next moves
/// smooth, and late: its limit is 0.15 s.
const REST_TIME: f64 = 0.1;
/// A glide under this speed stops, in points per second.
const STOP_SPEED: f32 = 15.0;

/// Corrects the scroll events before egui reads them.
#[derive(Default)]
pub(crate) struct Touchpad {
    glide: Option<Glide>,
    /// The last moves of the fingers.
    moves: Vec<Move>,
}

impl Touchpad {
    /// Asks for the next frame of the glide. The glide stops when the user does something different:
    /// the content must not move under it. Call it before the panels.
    pub(crate) fn continue_glide(
        &mut self,
        ctx: &Context,
    ) {
        let glide = match &mut self.glide {
            None => return,
            Some(glide) => glide,
        };
        let is_stopped = ctx.input(|input| {
            let pointer = &input.pointer;
            let is_near = pointer.latest_pos().is_some_and(|position| {
                let origin = *glide.origin.get_or_insert(position);
                return origin.distance(position) <= POINTER_SLOP;
            });
            return !is_near || pointer.any_pressed() || !input.keys_down.is_empty();
        });
        if is_stopped {
            glide.velocity = Vec2::ZERO;
            ctx.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
        }
        ctx.request_repaint();
    }

    /// Adds the events of the glide to an input.
    pub(crate) fn correct(
        &mut self,
        input: &mut RawInput,
    ) {
        for event in mem::take(&mut input.events) {
            self.handle(input.time, event, &mut input.events);
        }
        match input.time {
            None => {}
            Some(time) => self.step(time, &mut input.events),
        }
    }

    /// The speed of the fingers when they leave the touchpad, in points per second.
    fn end_speed(
        &self,
        time: f64,
    ) -> Vec2 {
        let recent: Vec<&Move> = self
            .moves
            .iter()
            .filter(|found| return time - found.time < REST_TIME)
            .collect();
        let (start, others) = match recent.as_slice() {
            [] => return Vec2::ZERO,
            [first, others @ ..] => (first.time, others),
        };
        // The distance of the first move comes from the time before it
        let (x, y, end) = others.iter().fold((0.0, 0.0, start), |(x, y, _), found| {
            return (
                x + found.distance.x,
                y + found.distance.y,
                found.time,
            );
        });
        let duration = seconds(end - start);
        if duration <= 0.0 {
            return Vec2::ZERO;
        }
        let speed = Vec2::new(x / duration, y / duration);
        return scale(
            speed,
            (MAX_SPEED / speed.length().max(1.0)).min(1.0),
        );
    }

    /// The first speed of a glide. Ctrl and the scroll change the zoom: it must not continue.
    fn glide_speed(
        &self,
        time: f64,
        modifiers: Modifiers,
    ) -> Vec2 {
        if modifiers.command || modifiers.ctrl {
            return Vec2::ZERO;
        }
        return self.end_speed(time);
    }

    /// Corrects an event of a touchpad, and keeps the others.
    fn handle(
        &mut self,
        now: Option<f64>,
        event: Event,
        events: &mut Vec<Event>,
    ) {
        match (event, now) {
            (
                Event::MouseWheel {
                    delta,
                    modifiers,
                    phase,
                    source: MouseWheelSource::Unknown,
                    unit: MouseWheelUnit::Point,
                },
                Some(time),
            ) => self.handle_fingers(time, delta, phase, modifiers, events),
            (other, _) => events.push(other),
        }
    }

    fn handle_fingers(
        &mut self,
        time: f64,
        delta: Vec2,
        phase: TouchPhase,
        modifiers: Modifiers,
        events: &mut Vec<Event>,
    ) {
        match phase {
            TouchPhase::Cancel | TouchPhase::End if self.moves.is_empty() => {
                events.push(wheel(delta, phase, modifiers));
            }
            TouchPhase::Cancel | TouchPhase::End => {
                let velocity = self.glide_speed(time, modifiers);
                self.moves.clear();
                // egui drops the moves of the input that has the end: the glide sends it later
                self.glide = Some(Glide {
                    modifiers,
                    origin: None,
                    time,
                    velocity,
                });
            }
            TouchPhase::Move | TouchPhase::Start => {
                self.stop(events);
                let is_rested = self
                    .moves
                    .last()
                    .is_none_or(|found| return time - found.time >= REST_TIME);
                // egui ignores the distance of a start
                if is_rested || phase == TouchPhase::Start {
                    self.moves.clear();
                    events.push(wheel(
                        Vec2::ZERO,
                        TouchPhase::Start,
                        modifiers,
                    ));
                }
                events.push(wheel(
                    delta,
                    TouchPhase::Move,
                    modifiers,
                ));
                self.record(time, delta);
            }
        }
    }

    /// Keeps a move of the fingers. All the moves of an input have the same time.
    fn record(
        &mut self,
        time: f64,
        delta: Vec2,
    ) {
        match self.moves.last_mut() {
            Some(last) if last.time >= time => {
                last.distance = Vec2::new(
                    last.distance.x + delta.x,
                    last.distance.y + delta.y,
                );
                return;
            }
            None | Some(_) => {}
        }
        self.moves.retain(|found| return time - found.time < REST_TIME);
        self.moves.push(Move { distance: delta, time });
    }

    /// Moves the content for the time since the last input.
    fn step(
        &mut self,
        time: f64,
        events: &mut Vec<Event>,
    ) {
        let glide = match &mut self.glide {
            Some(glide) if glide.time < time => glide,
            None | Some(_) => return,
        };
        if glide.velocity.length() < STOP_SPEED {
            self.stop(events);
            return;
        }
        // The exact distance: it does not change with the number of frames
        let left = (-seconds(time - glide.time) / DECAY_TIME).exp();
        let distance = scale(
            glide.velocity,
            DECAY_TIME * (1.0 - left),
        );
        glide.velocity = scale(glide.velocity, left);
        glide.time = time;
        events.push(wheel(
            distance,
            TouchPhase::Move,
            glide.modifiers,
        ));
    }

    fn stop(
        &mut self,
        events: &mut Vec<Event>,
    ) {
        match self.glide.take() {
            None => {}
            Some(glide) => events.push(wheel(
                Vec2::ZERO,
                TouchPhase::End,
                glide.modifiers,
            )),
        }
    }
}

/// The movement of the content after the fingers leave the touchpad.
struct Glide {
    modifiers: Modifiers,
    /// The place of the pointer at the first frame.
    origin: Option<Pos2>,
    /// The time of the last step.
    time: f64,
    /// In points per second.
    velocity: Vec2,
}

/// A move of the fingers.
struct Move {
    distance: Vec2,
    time: f64,
}

fn scale(
    vector: Vec2,
    factor: f32,
) -> Vec2 {
    return Vec2::new(vector.x * factor, vector.y * factor);
}

/// A time between two events, for a calculation in pixels.
fn seconds(time: f64) -> f32 {
    return Duration::try_from_secs_f64(time).unwrap_or_default().as_secs_f32();
}

/// A corrected event. Its source is not the one of winit: eframe can give it again, when the window
/// is hidden, and it must not change again.
const fn wheel(
    delta: Vec2,
    phase: TouchPhase,
    modifiers: Modifiers,
) -> Event {
    return Event::MouseWheel {
        delta,
        modifiers,
        phase,
        source: MouseWheelSource::Wheel,
        unit: MouseWheelUnit::Point,
    };
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    /// Plays one input for each frame, and gives the vertical scroll that egui sees in each.
    struct Player {
        ctx: egui::Context,
        time: f64,
        touchpad: Touchpad,
    }

    impl Player {
        fn fingers(
            &mut self,
            phase: TouchPhase,
            distance: f32,
        ) -> f32 {
            return self.play(vec![touch(
                Vec2::new(0.0, distance),
                phase,
                Modifiers::NONE,
            )]);
        }

        fn glide(&mut self) -> f32 {
            let mut total = 0.0;
            for _ in 0..600_u16 {
                total += self.play(Vec::new());
            }
            return total;
        }

        fn new() -> Self {
            let mut player = Self {
                ctx: egui::Context::default(),
                time: 1.0,
                touchpad: Touchpad::default(),
            };
            player.play(vec![Event::PointerMoved(Pos2::ZERO)]);
            return player;
        }

        fn play(
            &mut self,
            events: Vec<Event>,
        ) -> f32 {
            self.time += FRAME;
            let mut input = RawInput {
                events,
                time: Some(self.time),
                ..Default::default()
            };
            self.touchpad.correct(&mut input);
            let mut scroll = 0.0;
            let touchpad = &mut self.touchpad;
            let mut output = self.ctx.run_ui(input, |ui| {
                touchpad.continue_glide(ui.ctx());
                scroll = ui.input(|state| return state.smooth_scroll_delta().y);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return scroll;
        }

        /// Moves the fingers 20 points in each of 6 frames, then lifts them.
        fn swipe(&mut self) {
            self.fingers(TouchPhase::Start, 20.0);
            for _ in 0..5_u16 {
                self.fingers(TouchPhase::Move, 20.0);
            }
            self.fingers(TouchPhase::End, 0.0);
        }
    }

    #[test]
    fn a_click_a_key_or_a_far_pointer_stops_the_glide() {
        let click = Event::PointerButton {
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
            pos: Pos2::ZERO,
            pressed: true,
        };
        let key = Event::Key {
            key: egui::Key::Escape,
            modifiers: Modifiers::NONE,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        let far = Event::PointerMoved(Pos2::new(50.0, 0.0));
        for event in [click, key, far] {
            let mut player = Player::new();
            player.swipe();
            assert!(player.play(Vec::new()) > 0.0);
            assert!(player.play(vec![event]).abs() < 0.01);
            assert!(player.glide().abs() < 0.01);
            assert!(player.touchpad.glide.is_none());
        }
    }

    #[test]
    fn a_glide_continues_the_speed_of_the_fingers_then_stops() {
        let mut player = Player::new();
        player.swipe();
        let first = player.play(Vec::new());
        assert!(
            (15.0..=20.0).contains(&first),
            "{first}"
        );
        // 1200 points per second, for the time constant
        let total = first + player.glide();
        assert!(
            (380.0..=391.0).contains(&total),
            "{total}"
        );
        assert!(player.touchpad.glide.is_none());
    }

    #[test]
    fn a_glide_has_the_same_length_with_more_events_in_a_frame() {
        let mut player = Player::new();
        for phase in [
            TouchPhase::Start,
            TouchPhase::Move,
            TouchPhase::Move,
        ] {
            let half = Vec2::new(0.0, 10.0);
            player.play(vec![
                touch(half, phase, Modifiers::NONE),
                touch(half, TouchPhase::Move, Modifiers::NONE),
            ]);
        }
        player.fingers(TouchPhase::End, 0.0);
        let total = player.glide();
        assert!(
            (380.0..=391.0).contains(&total),
            "{total}"
        );
    }

    #[test]
    fn a_hidden_window_does_not_start_the_glide_again() {
        let mut player = Player::new();
        player.swipe();
        // eframe gives the events again while the window is hidden
        let mut input = RawInput::default();
        for _ in 0..600_u16 {
            player.time += FRAME;
            input.time = Some(player.time);
            player.touchpad.correct(&mut input);
        }
        assert!(player.touchpad.glide.is_none());
        let count = input.events.len();
        input.time = Some(player.time + FRAME);
        player.touchpad.correct(&mut input);
        assert_eq!(input.events.len(), count);
    }

    #[test]
    fn a_wheel_of_a_mouse_is_not_changed() {
        let notch = Event::MouseWheel {
            delta: Vec2::new(0.0, 1.0),
            modifiers: Modifiers::NONE,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            unit: MouseWheelUnit::Line,
        };
        let mut input = RawInput {
            events: vec![notch.clone()],
            time: Some(FRAME),
            ..Default::default()
        };
        Touchpad::default().correct(&mut input);
        assert_eq!(input.events, [notch]);
    }

    #[test]
    fn a_zoom_does_not_glide() {
        let mut input = RawInput::default();
        let mut touchpad = Touchpad::default();
        for (time, phase) in [
            (FRAME, TouchPhase::Start),
            (2.0_f64 * FRAME, TouchPhase::Move),
            (3.0_f64 * FRAME, TouchPhase::End),
        ] {
            input.time = Some(time);
            input.events = vec![touch(
                Vec2::new(0.0, 20.0),
                phase,
                Modifiers::COMMAND,
            )];
            touchpad.correct(&mut input);
        }
        input.time = Some(4.0_f64 * FRAME);
        input.events.clear();
        touchpad.correct(&mut input);
        assert_eq!(
            input.events,
            [wheel(
                Vec2::ZERO,
                TouchPhase::End,
                Modifiers::COMMAND
            )]
        );
    }

    #[test]
    fn fingers_that_rest_before_they_leave_do_not_glide() {
        let mut player = Player::new();
        player.fingers(TouchPhase::Start, 20.0);
        player.fingers(TouchPhase::Move, 20.0);
        player.glide();
        player.fingers(TouchPhase::End, 0.0);
        assert!(player.glide().abs() < 0.01);
    }

    #[test]
    fn the_content_follows_the_fingers_also_after_a_rest() {
        let mut player = Player::new();
        let mut scrolls = vec![player.fingers(TouchPhase::Start, 20.0)];
        for _ in 0..12_u16 {
            player.play(Vec::new());
        }
        for _ in 0..3_u16 {
            scrolls.push(player.fingers(TouchPhase::Move, 20.0));
        }
        assert_eq!(scrolls, [20.0; 4]);
    }

    /// An event of a touchpad, as winit gives it.
    const fn touch(
        delta: Vec2,
        phase: TouchPhase,
        modifiers: Modifiers,
    ) -> Event {
        return Event::MouseWheel {
            delta,
            modifiers,
            phase,
            source: MouseWheelSource::Unknown,
            unit: MouseWheelUnit::Point,
        };
    }
}
