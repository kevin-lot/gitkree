//! The dialog of the folders of the user: the app shows each git repository that they have. It writes nothing: the app
//! keeps the list, and the worker reads the folders.

use std::env;
use std::fs;
use std::path::PathBuf;

use eframe::egui;
use eframe::egui::Frame;
use eframe::egui::RichText;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::ScannedFolder;
use gitkree_core::scan;

use crate::button;
use crate::folder_picker::FolderPicker;
use crate::icons;
use crate::loaded::Loaded;
use crate::theme;
use crate::window;
use crate::window::Answer;
use crate::window::Body;
use crate::window::Content;
use crate::window::Enter;
use crate::window::Layout;
use crate::worker::Request;

/// The height of the list: more folders scroll.
const LIST_H: f32 = 8.0 * ROW_H;
const ROW_H: f32 = 36.0;

pub(crate) struct FoldersDialog {
    home: Option<PathBuf>,
    picker: FolderPicker,
    rows: Vec<Row>,
    /// The folders that the worker must read.
    unread: Vec<ScannedFolder>,
}

impl FoldersDialog {
    /// Adds a folder at the end of the list, one time.
    pub(crate) fn add(
        &mut self,
        folder: ScannedFolder,
    ) {
        let folder = real(folder);
        if self.rows.iter().any(|row| return row.folder == folder) {
            return;
        }
        self.unread.push(folder.clone());
        self.rows.push(Row {
            name: folder.name(self.home.as_deref()),
            folder,
            repositories: Loaded::Loading,
        });
    }

    pub(crate) fn new(
        ctx: egui::Context,
        folders: &[ScannedFolder],
    ) -> Self {
        // Without its symbolic links, as the folders
        let home = env::home_dir().map(|path| return fs::canonicalize(&path).unwrap_or(path));
        let mut dialog = Self {
            home,
            picker: FolderPicker::new(ctx),
            rows: Vec::new(),
            unread: Vec::new(),
        };
        for folder in folders {
            dialog.add(folder.clone());
        }
        return dialog;
    }

    /// Keeps what the worker found in a folder.
    pub(crate) fn receive(
        &mut self,
        folder: &ScannedFolder,
        result: Result<Vec<ProjectPath>, scan::ReadError>,
    ) {
        match self.rows.iter_mut().find(|row| return row.folder == *folder) {
            None => {}
            Some(row) => {
                row.repositories = Loaded::of(result.map(|found| return found.len()));
            }
        }
    }

    /// The first error of the folders.
    fn error(&self) -> Option<&scan::ReadError> {
        return self.rows.iter().find_map(|row| return row.repositories.error());
    }

    fn list(
        &mut self,
        ui: &mut egui::Ui,
    ) {
        let mut removed = None;
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        Frame::new()
            .fill(ui.visuals().panel_fill)
            .stroke(stroke)
            .corner_radius(theme::RADIUS)
            .show(ui, |frame| {
                frame.set_width(frame.available_width());
                frame.spacing_mut().item_spacing.y = 0.0;
                if self.rows.is_empty() {
                    let size = egui::vec2(frame.available_width(), ROW_H);
                    let text = egui::Label::new(RichText::new("No folder").weak());
                    frame.add_sized(size, text);
                }
                egui::ScrollArea::vertical().max_height(LIST_H).show(frame, |list| {
                    for (position, row) in self.rows.iter().enumerate() {
                        if position > 0 {
                            let top = list.cursor().top();
                            list.painter().hline(list.max_rect().x_range(), top, stroke);
                        }
                        if row.show(list) {
                            removed = Some(position);
                        }
                    }
                });
            });
        match removed {
            None => {}
            Some(position) => {
                self.rows.remove(position);
            }
        }
    }
}

impl Content for FoldersDialog {
    fn ask(&mut self) -> Option<Request> {
        return self.unread.pop().map(Request::Scan);
    }

    fn layout(&self) -> Layout {
        return Layout {
            id: egui::Id::unique("folders"),
            main: "Save".to_owned(),
            title: "Folders".to_owned(),
            width: window::WIDTH,
        };
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Body {
        match self.picker.take_folder() {
            None => {}
            Some(folder) => self.add(folder),
        }
        ui.label(RichText::new("gitkree shows each git repository of these folders.").weak());
        ui.add_space(theme::SMALL);
        self.list(ui);
        let add = button::normal(format!("{} Add folder…", icons::ADD));
        if ui.add_enabled(!self.picker.is_open(), add).clicked() {
            self.picker.open();
        }
        match self.error() {
            None => {}
            Some(reason) => {
                let error = RichText::new(reason.to_string()).color(ui.visuals().error_fg_color);
                ui.add(egui::Label::new(error).truncate());
            }
        }
        let folders = self.rows.iter().map(|row| return row.folder.clone());
        return Body {
            answer: Some(Answer::SaveFolders(folders.collect())),
            enter: Enter::Read,
        };
    }
}

/// A folder of the list.
struct Row {
    folder: ScannedFolder,
    /// The path to show.
    name: String,
    /// The number of its repositories.
    repositories: Loaded<usize, scan::ReadError>,
}

impl Row {
    /// Shows the folder and the number of its repositories. True after a click on the cross.
    fn show(
        &self,
        ui: &mut egui::Ui,
    ) -> bool {
        let size = egui::vec2(ui.available_width(), ROW_H);
        // From the right: a long path takes the width that stays
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        return ui
            .allocate_ui_with_layout(size, layout, |line| {
                line.add_space(theme::TINY);
                let is_removed = button::icon(line, icons::CLOSE, false)
                    .on_hover_text("Remove from the list: the folder stays")
                    .clicked();
                let mut path = RichText::new(format!(
                    "{}  {}",
                    icons::FOLDER,
                    self.name
                ));
                match &self.repositories {
                    Loaded::Error(_) => path = path.color(line.visuals().error_fg_color),
                    Loaded::Loading => {
                        button::spinner(line);
                    }
                    Loaded::Ready(count) => {
                        line.label(RichText::new(count_text(*count)).weak());
                    }
                }
                let left = egui::Layout::left_to_right(egui::Align::Center);
                line.with_layout(left, |start| {
                    start.add_space(theme::SMALL);
                    start.add(egui::Label::new(path).truncate());
                });
                return is_removed;
            })
            .inner;
    }
}

/// The folder without its symbolic links: the paths of its repositories are then the ones of git.
pub(crate) fn real(folder: ScannedFolder) -> ScannedFolder {
    return fs::canonicalize(folder.as_path()).map_or(folder, ScannedFolder::new);
}

fn count_text(count: usize) -> String {
    if count == 1 {
        return "1 repository".to_owned();
    }
    return format!("{count} repositories");
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::slice;

    use eframe::egui::Key;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::screen::Screen as _;
    use crate::screen::WINDOW;
    use crate::screen::show;
    use crate::window::Window;

    #[test]
    fn a_folder_that_the_app_cannot_read_shows_why() {
        let disk = ScannedFolder::new("/missing-disk");
        let mut dialog = FoldersDialog::new(
            egui::Context::default(),
            slice::from_ref(&disk),
        );
        let error = io::Error::from(io::ErrorKind::NotFound);
        dialog.receive(
            &disk,
            Err(scan::ReadError(disk.clone(), error)),
        );
        assert!(dialog.error().is_some());
    }

    #[test]
    fn save_gives_the_folders_that_stay_in_the_list() {
        let [dev, shop] = ["/dev-folder", "/dev-folder/shop"].map(ScannedFolder::new);
        let mut dialog = FoldersDialog::new(
            egui::Context::default(),
            slice::from_ref(&dev),
        );
        dialog.add(shop.clone());
        dialog.add(shop.clone());
        assert_eq!(
            dialog.rows.len(),
            2,
            "a folder is in the list one time"
        );
        let mut window = show(
            WINDOW,
            Window::new(dialog),
            |ui, shown| {
                return shown.show(ui.ctx());
            },
        );
        let asked = window.state_mut().answers();
        assert_eq!(
            asked,
            [&shop, &dev].map(|folder| return Answer::Ask(Request::Scan(folder.clone())))
        );
        let content = window.state_mut().data.content_mut();
        content.receive(
            &dev,
            Ok(vec![ProjectPath::new(
                "/dev-folder/shop",
            )]),
        );
        content.receive(&shop, Ok(Vec::new()));
        window.run_ok();
        assert!(window.has_text("1 repository"));
        assert!(
            window.has_text("0 repositories"),
            "it has no other one"
        );
        let label = format!("{} Add folder…", icons::ADD);
        let side = window.get_by_label(&label).rect().left();
        let title = window.rect("Folders").left();
        assert!(
            (side - title).abs() < 2.0,
            "{side} {title}"
        );
        window.click_text("Save");
        assert_eq!(
            window.state_mut().answers(),
            [Answer::SaveFolders(vec![
                dev.clone(),
                shop
            ])]
        );
        let cross = window.rects(icons::CLOSE)[1].center();
        window.click_at(cross);
        window.press(Key::Enter);
        assert_eq!(
            window.state_mut().answers(),
            [Answer::SaveFolders(vec![dev])]
        );
    }
}
