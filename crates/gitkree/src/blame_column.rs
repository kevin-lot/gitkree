//! The column of a diff that shows the commit of each line.

use eframe::egui;
use eframe::egui::FontId;
use eframe::egui::Rect;
use gitkree_core::blame::Author;
use gitkree_core::blame::Blame;
use gitkree_core::blame::Order;
use gitkree_core::changes::FilesError;
use gitkree_core::file_diff::Line;
use gitkree_core::file_history::Version;
use gitkree_core::git::RepoSnapshot;
use jiff::Timestamp;
use serde::Deserialize;
use serde::Serialize;

use crate::commit_line;
use crate::loaded::Loaded;
use crate::theme;
use crate::time_marks;
use crate::zone::Zone;

pub(crate) const WIDTH: f32 = 208.0;

const FONT: FontId = FontId::proportional(12.0);
/// The characters of the id of a commit that the graph does not have.
const ID_CHARS: usize = 7;

/// The choice of the user for all the diffs.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) enum Choice {
    #[default]
    Hidden,
    Shown,
}

impl Choice {
    pub(crate) const fn toggle(self) -> Self {
        match self {
            Self::Hidden => return Self::Shown,
            Self::Shown => return Self::Hidden,
        }
    }
}

/// The visible part of the column. Without a `blame`, it only keeps its place.
pub(crate) struct Column<'view> {
    pub blame: Option<&'view Blame>,
    pub lines: &'view [Line],
    pub now: i64,
    pub snap: &'view RepoSnapshot,
}

impl<'view> Column<'view> {
    pub(crate) fn new(
        snap: &'view RepoSnapshot,
        blame: Option<&'view Blame>,
        lines: &'view [Line],
    ) -> Self {
        return Self {
            blame,
            lines,
            now: Timestamp::now().as_second(),
            snap,
        };
    }

    /// Shows the author of the line `at` in `rect`, and gives its commit when the user clicks it.
    pub(crate) fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        at: usize,
        first: usize,
    ) -> Option<Version> {
        let weak = ui.visuals().weak_text_color();
        let write = |text: &str| {
            let start = egui::pos2(
                rect.left() + theme::SMALL,
                rect.center().y,
            );
            ui.painter().text(
                start,
                egui::Align2::LEFT_CENTER,
                text,
                FONT,
                weak,
            );
        };
        let oid = match self.author(at, first) {
            None | Some(Author::Nobody) => return None,
            Some(Author::Uncommitted) => {
                write("Uncommitted");
                return None;
            }
            Some(Author::Commit(oid)) => oid,
        };
        let commit = match self.snap.commit(oid) {
            None => {
                let id: String = oid.to_string().chars().take(ID_CHARS).collect();
                write(&id);
                return None;
            }
            Some(commit) => commit,
        };
        let age = time_marks::age(commit.time, self.now);
        let hint = format!(
            "{}\n{}, {age}",
            commit.summary, commit.author.name
        );
        let zone = Zone {
            click: self.blame.and_then(|blame| return blame.version(oid)),
            is_movable: false,
        };
        let touched = zone
            .interact(
                ui,
                rect,
                ui.scope_id().with(("blame", at)),
            )
            .hint(hint);
        if touched.is_pointed {
            let fill = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(rect, theme::RADIUS_MENU, fill);
        }
        let ends = [time_marks::short_age(
            commit.time,
            self.now,
        )];
        commit_line::show(
            ui,
            rect,
            self.snap,
            commit,
            &FONT,
            &ends,
        );
        return touched.action.cloned();
    }

    /// The author of a line, when the line above has a different one. The line `first` always has its author: it is
    /// the first one on the screen.
    fn author(
        &self,
        at: usize,
        first: usize,
    ) -> Option<Author> {
        let author = |position: usize| {
            let line = self.lines.get(position);
            return self.blame.zip(line).map(|(blame, found)| return blame.author(found));
        };
        let above = at.checked_sub(1).filter(|_| return at != first).and_then(author);
        return author(at).filter(|found| return Some(*found) != above);
    }
}

/// The blame of the open diff.
pub(crate) struct FileBlame {
    /// None in a repository without a commit: all the lines are not committed.
    pub order: Option<Order>,
    pub state: Loaded<Blame, FilesError>,
}

impl FileBlame {
    pub(crate) fn new(order: Option<Order>) -> Self {
        let state = match order {
            None => Loaded::Ready(Blame::default()),
            Some(_) => Loaded::Loading,
        };
        return Self { order, state };
    }
}
