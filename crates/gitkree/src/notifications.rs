//! The notifications: one card at a time at the bottom right of the window. A bar shows the time that
//! is left. The pointer on the card stops the time. The next notification comes after it.

use std::collections::VecDeque;

use eframe::egui::{
    self,
    Align2,
    Frame,
    Order,
    ProgressBar,
    RichText,
};

use crate::button;
use crate::worker::Request;

use crate::theme;

/// The seconds that an error stays on the screen.
const ERROR_SECONDS: f32 = 10.0;
/// The seconds that an information stays on the screen.
const INFO_SECONDS: f32 = 5.0;
/// The space between the card and the corner of the window.
const MARGIN: f32 = theme::MEDIUM;
/// The longest time of a frame that counts: a slow frame does not make the card jump.
const MAX_FRAME_SECONDS: f32 = 0.1;
/// The width of the card.
const WIDTH: f32 = 320.0;

pub(crate) enum Kind {
    Error,
    Info,
}

impl Kind {
    const fn seconds(&self) -> f32 {
        match self {
            Self::Error => return ERROR_SECONDS,
            Self::Info => return INFO_SECONDS,
        }
    }
}

pub(crate) struct Notification {
    kind: Kind,
    /// The name of the project that the notification is about.
    project: String,
    text: String,
    /// What puts things back: the card then has a button.
    undo: Option<Request>,
}

impl Notification {
    pub(crate) const fn new(kind: Kind, project: String, text: String) -> Self {
        return Self {
            kind,
            project,
            text,
            undo: None,
        };
    }

    /// Adds the button that sends this request.
    pub(crate) fn with_undo(mut self, undo: Option<Request>) -> Self {
        self.undo = undo;
        return self;
    }

    /// A card with a button stays as long as an error.
    const fn seconds(&self) -> f32 {
        if self.undo.is_some() {
            return ERROR_SECONDS;
        }
        return self.kind.seconds();
    }
}

/// The notifications that wait, and the one on the screen.
#[derive(Default)]
pub(crate) struct Notifications {
    /// The number of the notifications that came on the screen.
    count: u64,
    queue: VecDeque<Notification>,
    shown: Option<Shown>,
}

impl Notifications {
    /// Adds a notification after the others.
    pub(crate) fn push(&mut self, notification: Notification) {
        self.queue.push_back(notification);
    }

    /// Shows the notification of the moment at the bottom right, above the `bottom` pixels of the
    /// footer, then counts the time of the frame. Gives the request of the button after a click.
    pub(crate) fn show(&mut self, ctx: &egui::Context, bottom: f32) -> Option<Request> {
        let seconds = ctx.input(|input| return input.stable_dt.min(MAX_FRAME_SECONDS));
        let card = match &self.shown {
            None => CardResponse::default(),
            Some(shown) => card(ctx, shown, bottom),
        };
        let undo = self
            .shown
            .take_if(|_| return card.is_clicked)
            .and_then(|shown| return shown.notification.undo);
        self.tick(seconds, card.is_hovered);
        if self.shown.is_some() {
            // The bar moves, and the next notification comes without an input
            ctx.request_repaint();
        }
        return undo;
    }

    /// The texts of the notification on the screen, then of the ones that wait.
    #[cfg(test)]
    pub(crate) fn texts(&self) -> Vec<&str> {
        return self
            .shown
            .iter()
            .map(|shown| return &shown.notification)
            .chain(&self.queue)
            .map(|notification| return notification.text.as_str())
            .collect();
    }

    /// The number of the notifications with the button "undo".
    #[cfg(test)]
    pub(crate) fn undos(&self) -> usize {
        return self
            .shown
            .iter()
            .map(|shown| return &shown.notification)
            .chain(&self.queue)
            .filter(|notification| return notification.undo.is_some())
            .count();
    }

    /// Counts the `seconds` of a frame, when the pointer is not on the card. A notification whose
    /// time ends leaves its place to the next one.
    fn tick(&mut self, seconds: f32, is_hovered: bool) {
        match self.shown.as_mut() {
            None => {}
            Some(shown) => {
                if !is_hovered {
                    shown.elapsed += seconds.max(0.0);
                }
                if shown.elapsed >= shown.notification.seconds() {
                    self.shown = None;
                }
            }
        }
        if self.shown.is_none() {
            self.shown = self.queue.pop_front().map(|notification| {
                self.count = self.count.wrapping_add(1);
                return Shown {
                    elapsed: 0.0,
                    id: egui::Id::unique(("notification", self.count)),
                    notification,
                };
            });
        }
    }
}

/// What the pointer does with a card.
#[derive(Default)]
struct CardResponse {
    /// The user clicks the button.
    is_clicked: bool,
    is_hovered: bool,
}

/// The notification on the screen.
struct Shown {
    /// The seconds on the screen, without the time under the pointer.
    elapsed: f32,
    /// Each card has its own area: egui measures a new card before it shows it.
    id: egui::Id,
    notification: Notification,
}

impl Shown {
    /// The part of the time that is left, from 1 to 0.
    fn left(&self) -> f32 {
        let seconds = self.notification.seconds();
        return ((seconds - self.elapsed) / seconds).clamp(0.0, 1.0);
    }
}

/// Draws the card above the `bottom` pixels of the window.
fn card(ctx: &egui::Context, shown: &Shown, bottom: f32) -> CardResponse {
    let area = egui::Area::new(shown.id)
        .anchor(Align2::RIGHT_BOTTOM, [-MARGIN, -MARGIN - bottom])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let mut is_clicked = false;
            Frame::popup(ui.style())
                .corner_radius(theme::RADIUS_DIALOG)
                .inner_margin(theme::PANEL_MARGIN)
                .show(ui, |inside| {
                    inside.set_width(WIDTH);
                    let notification = &shown.notification;
                    inside.label(RichText::new(&notification.project).small().weak());
                    let color = match notification.kind {
                        Kind::Error => inside.visuals().error_fg_color,
                        Kind::Info => inside.visuals().text_color(),
                    };
                    inside.add(
                        egui::Label::new(RichText::new(&notification.text).color(color)).wrap(),
                    );
                    if notification.undo.is_some() {
                        is_clicked = inside.add(button::normal("undo")).clicked();
                    }
                    inside.add_space(theme::TINY);
                    inside.add(
                        ProgressBar::new(shown.left())
                            .desired_height(3.0)
                            .corner_radius(1.0)
                            .fill(color),
                    );
                });
            return is_clicked;
        });
    return CardResponse {
        is_clicked: area.inner,
        is_hovered: area.response.contains_pointer(),
    };
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::theme;

    #[test]
    fn an_error_stays_longer_than_an_information() {
        let mut notifications = Notifications::default();
        notifications.push(notification(Kind::Error, "error"));
        notifications.push(notification(Kind::Info, "info"));
        notifications.tick(0.0, false);
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(notifications.texts(), ["error", "info"]);
        notifications.tick(ERROR_SECONDS - INFO_SECONDS, false);
        assert_eq!(notifications.texts(), ["info"]);
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(notifications.texts(), Vec::<&str>::new());
    }

    #[test]
    fn each_card_has_its_own_area() {
        let mut notifications = Notifications::default();
        let mut ids = Vec::new();
        for text in ["first", "second"] {
            notifications.push(notification(Kind::Info, text));
            notifications.tick(INFO_SECONDS, false);
            ids.extend(notifications.shown.as_ref().map(|shown| return shown.id));
        }
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
    }

    fn notification(kind: Kind, text: &str) -> Notification {
        return Notification::new(kind, "demo".to_owned(), text.to_owned());
    }

    #[test]
    fn the_bar_shows_the_time_that_is_left() {
        let mut notifications = Notifications::default();
        notifications.push(notification(Kind::Info, "info"));
        notifications.tick(0.0, false);
        notifications.tick(INFO_SECONDS / 4.0, false);
        let left = notifications.shown.as_ref().map(Shown::left);
        assert!(
            left.is_some_and(|part| return (part - 0.75).abs() < 1e-6),
            "{left:?}"
        );
    }

    #[test]
    fn the_button_gives_its_request_one_time_and_closes_the_card() {
        let ctx = theme::tests::context();
        let mut notifications = Notifications::default();
        let undo = Request::Prune(PathBuf::from("/demo"));
        notifications.push(notification(Kind::Info, "moved").with_undo(Some(undo)));
        notifications.tick(0.0, false);
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(notifications.texts(), ["moved"], "more time for the button");
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let mut request = None;
            let mut output = ctx.run_ui(input, |ui| request = notifications.show(ui.ctx(), 30.0));
            output.textures_delta.clear();
            let place = output
                .shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == "undo");
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center());
            return (request, place);
        };
        frame(Vec::new());
        frame(Vec::new());
        let pos = frame(Vec::new()).1.unwrap();
        let button = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![button(true)]);
        let (request, _) = frame(vec![button(false)]);
        assert!(matches!(request, Some(Request::Prune(_))));
        assert!(frame(Vec::new()).0.is_none());
        assert_eq!(notifications.texts(), Vec::<&str>::new());
    }

    #[test]
    fn the_card_stays_above_the_footer() {
        let ctx = theme::tests::context();
        let mut notifications = Notifications::default();
        notifications.push(notification(Kind::Info, "info"));
        notifications.tick(0.0, false);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        // The first frame measures the card, the second one places it
        for _ in 0..2_u8 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                assert!(notifications.show(ui.ctx(), 30.0).is_none());
            });
            output.textures_delta.clear();
        }
        let id = notifications
            .shown
            .as_ref()
            .map(|shown| return shown.id)
            .unwrap();
        let rect = ctx.memory(|memory| return memory.area_rect(id)).unwrap();
        assert!(rect.bottom() <= 600.0 - 30.0 - MARGIN + 0.5, "{rect:?}");
    }

    #[test]
    fn the_next_notification_comes_at_its_turn_and_the_same_text_stays() {
        let mut notifications = Notifications::default();
        for text in ["first", "first", "second"] {
            notifications.push(notification(Kind::Info, text));
        }
        notifications.tick(0.0, false);
        assert_eq!(notifications.texts(), ["first", "first", "second"]);
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(notifications.texts(), ["first", "second"]);
        // The second one starts when the first one ends: it has all its time
        notifications.tick(INFO_SECONDS - 0.1, false);
        assert_eq!(notifications.texts(), ["first", "second"]);
    }

    #[test]
    fn the_pointer_on_the_card_stops_the_time() {
        let mut notifications = Notifications::default();
        notifications.push(notification(Kind::Info, "info"));
        notifications.tick(0.0, false);
        notifications.tick(1.0, false);
        notifications.tick(60.0, true);
        assert_eq!(
            notifications.texts(),
            ["info"],
            "the time under the pointer does not count"
        );
        notifications.tick(INFO_SECONDS - 1.0, false);
        assert_eq!(notifications.texts(), Vec::<&str>::new());
    }
}
