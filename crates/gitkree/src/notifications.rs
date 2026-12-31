//! The notifications: one card at a time at the bottom right of the window. A bar shows the time that
//! is left. The pointer on the card stops the time. The next notification comes after it.

use std::collections::VecDeque;

use eframe::egui;
use eframe::egui::Align2;
use eframe::egui::Frame;
use eframe::egui::Order;
use eframe::egui::ProgressBar;
use eframe::egui::RichText;

use crate::button;
use crate::report::Kind;
use crate::report::Report;
use crate::theme;
use crate::worker::Request;
use gitkree_core::paths::ProjectPath;
use gitkree_exit::OrNone as _;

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

/// The report of an action, for its card.
pub(crate) struct Notification {
    /// The name of the project.
    name: String,
    project: ProjectPath,
    report: Report,
}

impl Notification {
    pub(crate) fn new(
        name: String,
        project: &ProjectPath,
        report: Report,
    ) -> Self {
        return Self {
            name,
            project: project.clone(),
            report,
        };
    }

    /// A card with a button stays as long as an error.
    const fn seconds(&self) -> f32 {
        match (&self.report.kind, &self.report.undo) {
            (Kind::Error, _) | (Kind::Info, Some(_)) => return ERROR_SECONDS,
            (Kind::Info, None) => return INFO_SECONDS,
        }
    }

    /// The request of the button.
    fn undo(self) -> Option<Request> {
        let order = self.report.undo.or_none()?;
        return Some(Request::Undo(self.project, order));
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
    pub(crate) fn push(
        &mut self,
        notification: Notification,
    ) {
        self.queue.push_back(notification);
    }

    /// Shows the notification of the moment at the bottom right, above the `bottom` pixels of the
    /// footer, then counts the time of the frame. Gives the request of the button after a click.
    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        bottom: f32,
    ) -> Option<Request> {
        let seconds = ctx.input(|input| return input.stable_dt.min(MAX_FRAME_SECONDS));
        let card = match &self.shown {
            None => CardResponse::default(),
            Some(shown) => card(ctx, shown, bottom),
        };
        let undo = self
            .shown
            .take_if(|_| return card.is_clicked)
            .and_then(|shown| return shown.notification.undo());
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
            .map(|notification| return notification.report.text.as_str())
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
            .filter(|notification| return notification.report.undo.is_some())
            .count();
    }

    /// Counts the `seconds` of a frame, when the pointer is not on the card. A notification whose
    /// time ends leaves its place to the next one.
    fn tick(
        &mut self,
        seconds: f32,
        is_hovered: bool,
    ) {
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
fn card(
    ctx: &egui::Context,
    shown: &Shown,
    bottom: f32,
) -> CardResponse {
    let area = egui::Area::new(shown.id)
        .anchor(
            Align2::RIGHT_BOTTOM,
            [-MARGIN, -MARGIN - bottom],
        )
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let mut is_clicked = false;
            Frame::popup(ui.style())
                .corner_radius(theme::RADIUS_DIALOG)
                .inner_margin(theme::PANEL_MARGIN)
                .show(ui, |inside| {
                    inside.set_width(WIDTH);
                    let Notification { name, report, .. } = &shown.notification;
                    inside.label(RichText::new(name).small().weak());
                    let color = match report.kind {
                        Kind::Error => inside.visuals().error_fg_color,
                        Kind::Info => inside.visuals().text_color(),
                    };
                    inside.add(egui::Label::new(RichText::new(&report.text).color(color)).wrap());
                    if report.undo.is_some() {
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
    use egui_kittest::Harness;
    use git2::Oid;
    use gitkree_core::undo;
    use std::path::Path;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::show;

    #[test]
    fn an_error_stays_longer_than_an_information() {
        let mut notifications = Notifications::default();
        notifications.push(notification(Report::failed(
            "error".to_owned(),
        )));
        notifications.push(notification(Report::done(
            "info".to_owned(),
        )));
        notifications.tick(0.0, false);
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(notifications.texts(), ["error", "info"]);
        notifications.tick(ERROR_SECONDS - INFO_SECONDS, false);
        assert_eq!(notifications.texts(), ["info"]);
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(
            notifications.texts(),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn each_card_has_its_own_area() {
        let mut notifications = Notifications::default();
        let mut ids = Vec::new();
        for text in ["first", "second"] {
            notifications.push(notification(Report::done(
                text.to_owned(),
            )));
            notifications.tick(INFO_SECONDS, false);
            ids.extend(notifications.shown.as_ref().map(|shown| return shown.id));
        }
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
    }

    fn notification(report: Report) -> Notification {
        return Notification::new(
            "demo".to_owned(),
            &ProjectPath::new("/demo"),
            report,
        );
    }

    #[test]
    fn the_bar_shows_the_time_that_is_left() {
        let mut notifications = Notifications::default();
        notifications.push(notification(Report::done(
            "info".to_owned(),
        )));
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
        let mut notifications = Notifications::default();
        let oid = Oid::from_bytes(&[1; 20]).unwrap();
        let order = undo::Order {
            branch: branch_name("shop"),
            from: oid,
            is_soft: false,
            to: oid,
        };
        let moved = Report::done("moved".to_owned()).with_undo(order.clone());
        notifications.push(notification(moved));
        notifications.tick(0.0, false);
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(
            notifications.texts(),
            ["moved"],
            "more time for the button"
        );
        let mut window = window(notifications);
        window.move_to(window.center("undo"));
        assert_eq!(window.state_mut().answers(), []);
        window.click_text("undo");
        let requests = window.state_mut().answers();
        assert!(
            matches!(requests.as_slice(), [Request::Undo(project, back)] if project.as_path() == Path::new("/demo") && *back == order)
        );
        assert_eq!(
            window.state().data.texts(),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn the_card_stays_above_the_footer() {
        let mut notifications = Notifications::default();
        notifications.push(notification(Report::done(
            "info".to_owned(),
        )));
        notifications.tick(0.0, false);
        let mut window = window(notifications);
        assert_eq!(window.state_mut().answers(), []);
        let shown = window.state().data.shown.as_ref();
        let id = shown.map(|card| return card.id).unwrap();
        let rect = window.ctx.memory(|memory| return memory.area_rect(id)).unwrap();
        assert!(
            rect.bottom() <= WINDOW.y - 30.0 - MARGIN + 0.5,
            "{rect:?}"
        );
    }

    #[test]
    fn the_next_notification_comes_at_its_turn_and_the_same_text_stays() {
        let mut notifications = Notifications::default();
        for text in ["first", "first", "second"] {
            notifications.push(notification(Report::done(
                text.to_owned(),
            )));
        }
        notifications.tick(0.0, false);
        assert_eq!(
            notifications.texts(),
            ["first", "first", "second"]
        );
        notifications.tick(INFO_SECONDS, false);
        assert_eq!(
            notifications.texts(),
            ["first", "second"]
        );
        // The second one starts when the first one ends: it has all its time
        notifications.tick(INFO_SECONDS - 0.1, false);
        assert_eq!(
            notifications.texts(),
            ["first", "second"]
        );
    }

    #[test]
    fn the_pointer_on_the_card_stops_the_time() {
        let mut notifications = Notifications::default();
        notifications.push(notification(Report::done(
            "info".to_owned(),
        )));
        notifications.tick(0.0, false);
        notifications.tick(1.0, false);
        notifications.tick(60.0, true);
        assert_eq!(
            notifications.texts(),
            ["info"],
            "the time under the pointer does not count"
        );
        notifications.tick(INFO_SECONDS - 1.0, false);
        assert_eq!(
            notifications.texts(),
            Vec::<&str>::new()
        );
    }

    /// The notifications over a footer of 30 points.
    fn window(shown: Notifications) -> Harness<'static, Tested<Notifications, Request>> {
        return show(WINDOW, shown, |ui, cards| {
            return cards.show(ui.ctx(), 30.0);
        });
    }
}
