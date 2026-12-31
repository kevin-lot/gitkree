//! The number of the added and deleted lines, in a list of files: the ones of the selection, and how they look.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::FontId;
use eframe::egui::Galley;
use eframe::egui::TextFormat;
use eframe::egui::text::LayoutJob;
use gitkree_core::changes::ChangeSet;
use gitkree_core::changes::FilesError;
use gitkree_core::line_counts::FileCount;
use gitkree_core::line_counts::LineCount;
use gitkree_core::line_counts::LineCounts;
use gitkree_core::paths::ProjectPath;

use crate::theme;
use crate::worker::Request;
use crate::worker::Worker;

const FONT: FontId = FontId::proportional(12.0);

/// The counts of the change sets on the screen.
#[derive(Default)]
pub(crate) struct ShownCounts {
    by_set: HashMap<ChangeSet, LineCounts>,
    /// The files can be different since the last request.
    is_old: bool,
    is_running: bool,
    /// The change sets of the last request.
    sets: Vec<ChangeSet>,
}

impl ShownCounts {
    /// Asks for the counts of these change sets, if they are new or old. The numbers of an old request stay until the
    /// new ones come.
    pub(crate) fn ask(
        &mut self,
        worker: &Worker,
        project: &ProjectPath,
        sets: Vec<ChangeSet>,
    ) {
        // A new request stops the last one: with a slow count, the numbers would never come
        let is_known = self.is_running || !self.is_old;
        if self.sets == sets && is_known {
            return;
        }
        self.is_old = false;
        self.is_running = true;
        self.sets.clone_from(&sets);
        worker.send(Request::LineCounts(
            project.clone(),
            sets,
        ));
    }

    /// The files can be different now. A commit does not change, but its last read can have an error.
    pub(crate) fn mark_old(&mut self) {
        self.is_old |= self.sets.iter().any(|change_set| {
            return change_set.worktree().is_some() || !self.by_set.contains_key(change_set);
        });
    }

    pub(crate) fn of(
        &self,
        change_set: &ChangeSet,
    ) -> Option<&LineCounts> {
        return self.by_set.get(change_set);
    }

    /// Keeps the counts of the last request. After an error, the lists have no number.
    pub(crate) fn receive(
        &mut self,
        sets: &[ChangeSet],
        result: Result<HashMap<ChangeSet, LineCounts>, FilesError>,
    ) {
        if self.sets == sets {
            self.by_set = result.unwrap_or_default();
            self.is_running = false;
        }
    }
}

/// The text of a file, such as "+6 −3" or "binary". None without a line.
pub(crate) fn file_text(
    ui: &egui::Ui,
    count: FileCount,
) -> Option<Arc<Galley>> {
    let job = match count {
        FileCount::Binary => {
            let format = TextFormat::simple(FONT, ui.visuals().weak_text_color());
            LayoutJob::single_section("binary".to_owned(), format)
        }
        FileCount::Lines(lines) => lines_job(ui.visuals(), lines),
    };
    return (!job.is_empty()).then(|| return ui.painter().layout_job(job));
}

/// The added lines, then the deleted ones. A zero does not show.
pub(crate) fn lines_job(
    visuals: &egui::Visuals,
    lines: LineCount,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut add = |sign: char, count: usize, color: Color32| {
        if count > 0 {
            let is_second = !job.is_empty();
            let space = " ".repeat(usize::from(is_second));
            let gap = theme::TINY * f32::from(u8::from(is_second));
            let format = TextFormat::simple(FONT, theme::ink(visuals, color));
            job.append(
                &format!("{space}{sign}{count}"),
                gap,
                format,
            );
        }
    };
    add('+', lines.added, theme::GREEN);
    add('−', lines.deleted, theme::RED);
    return job;
}

#[cfg(test)]
mod tests {
    use std::iter;
    use std::slice;
    use std::thread;
    use std::time::Duration;

    use gitkree_core::changes::CommitRange;

    use super::*;
    use crate::commit_menu::tests::oid;
    use crate::worker::Response;

    /// The number of the answers of the worker.
    fn answers(worker: &Worker) -> usize {
        thread::sleep(Duration::from_millis(200));
        return iter::from_fn(|| return worker.next_response())
            .filter(|response| return matches!(response, Response::LineCounts(..)))
            .count();
    }

    #[test]
    fn ask_counts_a_worktree_again_but_not_a_commit() {
        let worker = Worker::spawn(theme::tests::context(), 1).unwrap();
        let project = ProjectPath::new("/shop");
        let commit = CommitRange::one(oid(1)).change_set();
        let worktree = ChangeSet::Unstaged(project.main_worktree());
        for (change_set, again) in [(commit, 0), (worktree, 1)] {
            let sets = vec![change_set.clone()];
            let mut counts = ShownCounts::default();
            counts.ask(&worker, &project, sets.clone());
            counts.ask(&worker, &project, sets.clone());
            assert_eq!(
                answers(&worker),
                1,
                "one request for two frames"
            );
            let found = HashMap::from([(
                change_set.clone(),
                LineCounts::default(),
            )]);
            counts.receive(&sets, Ok(found));
            counts.ask(&worker, &project, sets.clone());
            assert_eq!(
                answers(&worker),
                0,
                "the files are the same"
            );
            counts.mark_old();
            counts.ask(&worker, &project, sets.clone());
            assert_eq!(
                answers(&worker),
                again,
                "{change_set:?}"
            );
            assert!(
                counts.of(&change_set).is_some(),
                "the old numbers stay"
            );
        }
    }

    #[test]
    fn receive_ignores_the_counts_of_an_old_request() {
        let worker = Worker::spawn(theme::tests::context(), 1).unwrap();
        let project = ProjectPath::new("/shop");
        let [old, new] = [1, 2].map(|id| return CommitRange::one(oid(id)).change_set());
        let mut counts = ShownCounts::default();
        counts.ask(&worker, &project, vec![old.clone()]);
        counts.ask(&worker, &project, vec![new]);
        let found = HashMap::from([(old.clone(), LineCounts::default())]);
        counts.receive(slice::from_ref(&old), Ok(found));
        assert!(counts.of(&old).is_none());
    }
}
