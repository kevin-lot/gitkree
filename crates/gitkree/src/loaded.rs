//! The data that the worker reads for the UI: it loads, it has an error, or it is ready.

use std::fmt::Display;

use eframe::egui;

pub(crate) enum Loaded<T, E> {
    Error(E),
    Loading,
    Ready(T),
}

impl<T, E> Loaded<T, E> {
    /// Why the worker has no data.
    pub(crate) const fn error(&self) -> Option<&E> {
        match self {
            Self::Error(error) => return Some(error),
            Self::Loading | Self::Ready(_) => return None,
        }
    }

    pub(crate) const fn is_error(&self) -> bool {
        return matches!(self, Self::Error(_));
    }

    pub(crate) fn of(result: Result<T, E>) -> Self {
        return result.map_or_else(Self::Error, Self::Ready);
    }

    /// The data, when the worker read it.
    pub(crate) const fn ready(&self) -> Option<&T> {
        match self {
            Self::Error(_) | Self::Loading => return None,
            Self::Ready(data) => return Some(data),
        }
    }
}

impl<T, E: Display> Loaded<T, E> {
    /// Shows a spinner, the error, or the data with `ready`.
    pub(crate) fn show<R>(
        &self,
        ui: &mut egui::Ui,
        ready: impl FnOnce(&mut egui::Ui, &T) -> R,
    ) -> Option<R> {
        return self.show_with(
            ui,
            |waiting| {
                waiting.spinner();
            },
            ready,
        );
    }

    /// Shows the load with `loading`, the error, or the data with `ready`.
    pub(crate) fn show_with<R>(
        &self,
        ui: &mut egui::Ui,
        loading: impl FnOnce(&mut egui::Ui),
        ready: impl FnOnce(&mut egui::Ui, &T) -> R,
    ) -> Option<R> {
        match self {
            Self::Error(error) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    error.to_string(),
                );
                return None;
            }
            Self::Loading => {
                loading(ui);
                return None;
            }
            Self::Ready(data) => return Some(ready(ui, data)),
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Role;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::WINDOW;
    use crate::screen::show;

    /// The text that the data shows.
    struct Case {
        data: Loaded<&'static str, &'static str>,
        text: Option<&'static str>,
    }

    #[test]
    fn it_shows_a_spinner_then_the_error_or_the_data() {
        let cases = [
            Case {
                data: Loaded::Loading,
                text: None,
            },
            Case {
                data: Loaded::of(Err("refused")),
                text: Some("refused"),
            },
            Case {
                data: Loaded::of(Ok("2 files")),
                text: Some("2 files"),
            },
        ];
        for Case { data, text } in cases {
            let (is_loading, ready) = (
                matches!(data, Loaded::Loading),
                data.ready().copied(),
            );
            let mut window = show(WINDOW, data, |ui, shown| {
                return shown.show(ui, |inside, files| {
                    inside.label(*files);
                    return *files;
                });
            });
            assert_eq!(
                window
                    .painted()
                    .first()
                    .map(|found| return found.text.clone())
                    .as_deref(),
                text
            );
            let has_spinner = window.query_by_role(Role::ProgressIndicator).is_some();
            assert_eq!(has_spinner, is_loading);
            assert_eq!(
                window.state_mut().answers().first().copied(),
                ready
            );
        }
    }
}
