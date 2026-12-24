//! What a dialog asks the worker before the user can confirm: it waits, it is refused, or it is ready.

use std::fmt::Display;
use std::mem;

use eframe::egui::{
    self,
    RichText,
};
use gitkree_exit::OrNone as _;

pub(crate) struct Planned<T, E> {
    is_asked: bool,
    /// The plan, or why the action is refused.
    result: Option<Result<T, E>>,
}

impl<T, E: Display> Planned<T, E> {
    pub(crate) const fn new() -> Self {
        return Self {
            is_asked: false,
            result: None,
        };
    }

    /// The plan that the user can confirm.
    pub(crate) fn ready(&self) -> Option<&T> {
        return self.result.as_ref().or_none()?.as_ref().ok();
    }

    pub(crate) fn receive(&mut self, result: Result<T, E>) {
        self.result = Some(result);
    }

    /// Shows the text to wait, the refusal, or the plan.
    pub(crate) fn show(
        &self,
        ui: &mut egui::Ui,
        waiting: &str,
        ready: impl FnOnce(&mut egui::Ui, &T),
    ) {
        match &self.result {
            None => {
                ui.label(RichText::new(waiting).weak());
            }
            Some(Err(refusal)) => {
                let color = ui.visuals().error_fg_color;
                ui.label(RichText::new(refusal.to_string()).color(color));
            }
            Some(Ok(plan)) => ready(ui, plan),
        }
    }

    /// True one time: the dialog then asks for the plan.
    pub(crate) const fn starts(&mut self) -> bool {
        return !mem::replace(&mut self.is_asked, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{
        Screen as _,
        WINDOW,
        paint,
    };

    #[test]
    fn it_starts_one_time() {
        let mut planned: Planned<(), &str> = Planned::new();
        assert!(planned.starts());
        assert!(!planned.starts());
    }

    #[test]
    fn it_waits_then_shows_the_refusal_or_the_plan() {
        let planned: Planned<&str, &str> = Planned::new();
        let mut window = paint(WINDOW, planned, |ui, shown| {
            shown.show(ui, "waiting", |inside, plan| {
                inside.label(*plan);
            });
        });
        assert!(window.has_text("waiting"));
        assert_eq!(window.state().data.ready(), None);
        window.state_mut().data.receive(Err("refused"));
        window.run();
        assert!(window.has_text("refused") && !window.has_text("waiting"));
        assert_eq!(window.state().data.ready(), None);
        window.state_mut().data.receive(Ok("2 commits"));
        window.run();
        assert!(window.has_text("2 commits") && !window.has_text("refused"));
        assert_eq!(window.state().data.ready(), Some(&"2 commits"));
    }
}
