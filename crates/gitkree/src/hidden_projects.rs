//! The projects that the user does not want in the list. They are at its end, behind a line with their number.

use eframe::egui;
use eframe::egui::RichText;
use gitkree_core::paths::ProjectPath;

use crate::button;
use crate::icons;
use crate::projects;
use crate::sidebar;
use crate::theme;
use crate::zone::Zone;

#[derive(Default)]
pub(crate) struct HiddenProjects {
    /// The names show under the line. It does not stay after a restart.
    is_open: bool,
}

impl HiddenProjects {
    /// Shows the line, and the names when it is open. Gives the project that the user wants back in the list.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        hidden: &[ProjectPath],
    ) -> Option<ProjectPath> {
        if hidden.is_empty() {
            self.is_open = false;
            return None;
        }
        if self.is_clicked(ui, hidden.len()) {
            self.is_open = !self.is_open;
        }
        let mut wanted = None;
        for project in hidden.iter().filter(|_| return self.is_open) {
            if row(ui, project) {
                wanted = Some(project.clone());
            }
        }
        return wanted;
    }

    const fn icon(&self) -> &'static str {
        if self.is_open {
            return icons::CHOICES;
        }
        return icons::CLOSED;
    }

    /// Shows the line with the number of the projects.
    fn is_clicked(&self, ui: &mut egui::Ui, count: usize) -> bool {
        let text = format!("{} {count} hidden", self.icon());
        // The empty text on the right puts the number on the left
        let line = button::quiet(&text, ui.visuals().weak_text_color())
            .corner_radius(0)
            .right_text("");
        let size = egui::vec2(ui.available_width(), theme::TITLE_H);
        return ui
            .scope(|scope| {
                scope.spacing_mut().button_padding.x = sidebar::TITLE_LEFT;
                let id = scope.scope_id().with("hidden");
                return Zone::click(()).button(scope, size, id, line).action;
            })
            .inner
            .is_some();
    }
}

/// Shows the name of a hidden project. True after a click on "show".
fn row(ui: &mut egui::Ui, project: &ProjectPath) -> bool {
    let size = egui::vec2(ui.available_width(), theme::TITLE_H);
    // From the right: the name takes the width that the word leaves
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    return ui
        .allocate_ui_with_layout(size, layout, |line| {
            let is_wanted = button::word(line, "show", "Put the project at the end of the list");
            let left = egui::Layout::left_to_right(egui::Align::Center);
            line.with_layout(left, |start| {
                start.add_space(sidebar::TITLE_LEFT);
                let name = RichText::new(projects::name(project, None)).weak();
                start
                    .add(egui::Label::new(name).truncate())
                    .on_hover_text(project.to_string());
            });
            return is_wanted;
        })
        .inner;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::WINDOW;
    use crate::screen::show;

    #[test]
    fn a_click_on_the_line_opens_and_closes_the_names() {
        let hidden = ["/dev-folder/api", "/dev-folder/shop"].map(ProjectPath::new);
        let list = hidden.to_vec();
        let mut window = show(WINDOW, HiddenProjects::default(), move |ui, shown| {
            return shown.show(ui, &list);
        });
        for (icon, is_open) in [(icons::CLOSED, false), (icons::CHOICES, true)] {
            assert_eq!(window.has_text("api"), is_open);
            window.click_text(&format!("{icon} 2 hidden"));
        }
        assert!(!window.has_text("api"));
        window.click_text(&format!("{} 2 hidden", icons::CLOSED));
        let second = window.rects("show")[1].center();
        window.click_at(second);
        assert_eq!(window.state_mut().answers(), hidden[1..]);
    }

    #[test]
    fn no_line_shows_without_a_hidden_project() {
        let window = show(WINDOW, HiddenProjects::default(), |ui, shown| {
            return shown.show(ui, &[]);
        });
        assert_eq!(window.painted().len(), 0);
    }
}
