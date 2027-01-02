//! Application state and panels: projects/worktrees, graph, commit details.

use gitkree_core::positions::RowIndex;
use gitkree_core::positions::WorktreeIndex;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::iter;
use std::mem;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use std::time::SystemTime;

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Galley;
use eframe::egui::Margin;
use eframe::egui::Rangef;
use eframe::egui::RichText;
use eframe::egui::Stroke;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use git2::Oid;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde::Serialize;

use crate::action::ProjectAction;
use crate::action::PullOrder;
use crate::blame_column;
use crate::blame_column::FileBlame;
use crate::button;
use crate::button::CopyText;
use crate::button::Hint;
use crate::button::Link;
use crate::button::WorkButton;
use crate::commit_form::Asked;
use crate::commit_form::Draft;
use crate::commit_form::Last;
use crate::commit_form::Place;
use crate::commit_menu;
use crate::conflict_dialog::Conflict;
use crate::console;
use crate::dialog::Dialog;
use crate::dialog::Topic;
use crate::diff_rows::LongLines;
use crate::diff_view::DiffLook;
use crate::diff_view::DiffMode;
use crate::diff_view::DiffText;
use crate::diff_view::Seen;
use crate::drag;
use crate::drop_zones;
use crate::folders_dialog;
use crate::folders_dialog::FoldersDialog;
use crate::graph_view;
use crate::graph_view::ACTIVE;
use crate::graph_view::Calculated;
use crate::hidden_projects::HiddenProjects;
use crate::history_list::FileHistory;
use crate::icons;
use crate::ide;
use crate::ide::Ide;
use crate::ide::LineNumber;
use crate::line_counts;
use crate::line_counts::ShownCounts;
#[cfg(target_os = "linux")]
use crate::linux_menu;
use crate::loaded::Loaded;
use crate::main_menu;
use crate::message_edit;
use crate::message_edit::Answer;
use crate::message_edit::Follow;
use crate::message_edit::MessageEdit;
use crate::message_edit::Target;
use crate::notifications::Notification;
use crate::notifications::Notifications;
use crate::options_dialog::Options;
use crate::options_dialog::OptionsDialog;
use crate::project_filter;
use crate::project_filter::ProjectFilter;
use crate::project_order;
use crate::projects;
use crate::projects::Projects;
use crate::rebase_dialog::commits_text;
use crate::report;
use crate::report::Report;
use crate::resolve_panel::Cause;
use crate::resolve_panel::ResolvePanel;
use crate::resolve_panel::Step as ResolveStep;
use crate::search;
use crate::search::Marker;
use crate::search::Query;
use crate::search::Search;
use crate::search::Step;
use crate::settings_dialog::Field;
use crate::side_panel::SidePanel;
use crate::sidebar;
use crate::system_theme::SystemTheme;
use crate::theme;
use crate::touchpad::Touchpad;
use crate::window;
use crate::window::Window;
use crate::worker::Request;
use crate::worker::Response;
use crate::worker::SpawnError;
use crate::worker::Trigger;
use crate::worker::Worker;
use crate::zone::Zone;
use gitkree_core::blame;
use gitkree_core::blame::Blame;
use gitkree_core::changes::ChangeKind;
use gitkree_core::changes::ChangeSet;
use gitkree_core::changes::ChangedFile;
use gitkree_core::changes::CommitRange;
use gitkree_core::changes::FilesError;
use gitkree_core::changes::WorktreeStatus;
use gitkree_core::checkout::SwitchError;
use gitkree_core::commit;
use gitkree_core::delete;
use gitkree_core::delete_remote_branch;
use gitkree_core::discard;
use gitkree_core::file_diff::Context;
use gitkree_core::file_diff::DiffError;
use gitkree_core::file_diff::FileDiff;
use gitkree_core::file_diff::View;
use gitkree_core::file_diff::Whitespace;
use gitkree_core::file_history::Start as HistoryStart;
use gitkree_core::file_history::Version;
use gitkree_core::git;
use gitkree_core::git::CommitRow;
use gitkree_core::git::Item;
use gitkree_core::git::LoadError;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::git::WorktreeInfo;
use gitkree_core::git_command::GitCommand;
use gitkree_core::line_counts::LineCounts;
use gitkree_core::names::BranchName;
use gitkree_core::names::RefName;
use gitkree_core::names::RemoteName;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::RepoFilePath;
use gitkree_core::paths::ScannedFolder;
use gitkree_core::paths::WorktreePath;
use gitkree_core::people::Person;
use gitkree_core::pick;
use gitkree_core::pick::Picked;
use gitkree_core::pull;
use gitkree_core::pull_request::After;
use gitkree_core::pull_request::PageUrl;
use gitkree_core::pull_request::PullRequests;
use gitkree_core::pull_request::ReadError;
use gitkree_core::push;
use gitkree_core::push::ForcePlan;
use gitkree_core::rebase;
use gitkree_core::rebase::Plan;
use gitkree_core::rebase::Rebased;
use gitkree_core::resolve;
use gitkree_core::resolve::Outcome;
use gitkree_core::rewrite;
use gitkree_core::rewrite::Edit;
use gitkree_core::scan;
use gitkree_core::stage;
use gitkree_core::stage::Action;
use gitkree_core::stage::Files;
use gitkree_core::stash;
use gitkree_core::stash::Stash;
use gitkree_core::syntax::Syntax;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

/// The space for the number of the other co-authors.
const COUNTER_W: f32 = 40.0;
/// The first height of the description of a commit.
const DESCRIPTION_H: f32 = 12.0 * DESCRIPTION_ROW_H;
/// The lowest height of the description of a commit: less is not enough to read it.
const DESCRIPTION_MIN_H: f32 = 8.0 * DESCRIPTION_ROW_H;
/// The height that a high description leaves: its line, 3 lines of people and worktrees, a separator, the title of
/// the files and 5 files.
const DESCRIPTION_REST_H: f32 = 9.0 * theme::ROW_H + 2.0 * (theme::MEDIUM + 2.0 * theme::SMALL) + theme::SMALL;
/// The same in a low window, which leaves 2 files.
const DESCRIPTION_REST_MIN_H: f32 = DESCRIPTION_REST_H - 3.0 * theme::ROW_H;
/// The height of a line of the description.
const DESCRIPTION_ROW_H: f32 = 20.0;
/// The name of the panel of the details.
const DETAILS: &str = "details";
/// The first width of the details.
const DETAILS_FIRST_W: f32 = 380.0;
/// The lowest width of the details.
const DETAILS_MIN_W: f32 = 280.0;
/// The width of the names of the details.
const DETAIL_W: f32 = 80.0;
/// The lowest width of the name of the file in the line of the buttons of the diff.
const DIFF_TITLE_MIN_W: f32 = 80.0;
/// The width of the buttons of the diff on one line.
const DIFF_TOOLS_W: f32 = 416.0;
/// The age of an old fetch: the app then fetches the open project again.
const FETCH_INTERVAL: Duration = Duration::from_secs(300);
/// The height of the line that changes the height of the description.
const HANDLE_H: f32 = theme::MEDIUM;
/// The most lines of the titles of the marked commits.
const MARKED_ROWS: f32 = 8.0;
/// The text of the list when no project has the text of the search.
const NOT_FOUND: &str = "No project has this text";
/// What the window shows without a project.
const NO_PROJECT: &str = "Click \"Folders…\", or drop a folder that has git repositories";
/// The space after the scroll bar of the sidebar: the border that changes the width would cover the bar.
const SCROLL_GAP: f32 = theme::TINY;
/// The name of the panel of the projects.
const SIDEBAR: &str = "projects";
/// The largest width that the sidebar takes by itself. The user can make it larger.
const SIDEBAR_FIT_W: f32 = 488.0;
/// The lowest width of the sidebar: three buttons of a drag share it.
const SIDEBAR_MIN_W: f32 = 320.0;
/// The first width of the sidebar.
const SIDEBAR_W: f32 = 348.0;

pub(crate) struct GitkreeApp {
    /// project -> what its graph calculated for the last load.
    calculated: HashMap<ProjectPath, Calculated>,
    /// project -> its last `git` commands, or the equivalent of what libgit2 did.
    commands: HashMap<ProjectPath, Vec<GitCommand>>,
    /// The lines that the files of the details add and delete.
    counts: ShownCounts,
    /// The dialog that is open.
    dialog: Option<Dialog>,
    /// The selected file. Its diff takes the place of the graph when it is shown.
    diff: Option<OpenDiff>,
    /// worktree -> the commit that the user writes. It does not stay after a restart.
    drafts: BTreeMap<WorktreePath, Draft>,
    /// The message that the user changes in the details.
    edit: Option<MessageEdit>,
    /// project -> the start of its last fetch.
    fetches: BTreeMap<ProjectPath, SystemTime>,
    /// The project of each operation that uses the network and is not at its end: see [`Request::network_project`].
    fetching: Vec<ProjectPath>,
    /// The files of the last commits that the details showed.
    files: Option<CommitFiles>,
    /// The search in the list of the projects.
    filter: ProjectFilter,
    /// The selected commit after a change of its message, until the graph has its new id.
    follow: Option<Follow>,
    /// The project whose worktrees the worker reads at a regular interval.
    followed: Option<ProjectPath>,
    /// The window had the focus in the last frame.
    has_focus: bool,
    hidden: HiddenProjects,
    /// The history of the file of the diff, when its list is open above the diff.
    history: Option<FileHistory>,
    /// The IDE of this computer, when the app found it.
    ide: Option<Ide>,
    /// A text field had the focus at the end of the last frame. The field of the search does not count.
    is_typing: bool,
    /// The commits that the user selected together, the last one first. Empty for one commit.
    marked: Vec<Oid>,
    /// The selected commit at the end of the last frame of the graph.
    marked_shown: Option<Oid>,
    /// The notifications: the one on the screen, and the ones that wait.
    notifications: Notifications,
    projects: Projects,
    /// The worktrees whose step of an operation or of a stash is in progress.
    resolving: BTreeSet<WorktreePath>,
    /// The row of the graph to bring into the view with the least scroll.
    reveal_row: Option<RowIndex>,
    /// The file list brings the selected file into the view: the keyboard selected it.
    reveals_file: bool,
    /// The data that stays after a restart.
    saved: Persisted,
    /// The row of the graph to show.
    scroll_to: Option<RowIndex>,
    /// The search that is open in the graph.
    search: Option<Search>,
    selected: Option<ChangeSet>,
    /// worktree -> the stash whose conflicts the user resolves. `git` does not keep it.
    stashing: BTreeMap<WorktreePath, Stash>,
    system_theme: SystemTheme,
    /// The branches that can get a new message for the last commit that the details showed.
    targets: Option<Targets>,
    touchpad: Touchpad,
    worker: Worker,
}

impl GitkreeApp {
    pub(crate) fn new<I>(
        cc: &eframe::CreationContext<'_>,
        open: I,
    ) -> Result<Self, SpawnError>
    where
        I: Iterator<Item = ScannedFolder>,
    {
        let saved: Persisted = match cc.storage {
            None => Persisted::default(),
            Some(storage) => eframe::get_value(storage, eframe::APP_KEY).unwrap_or_default(),
        };
        theme::set(&cc.egui_ctx);
        let mut system_theme = SystemTheme::follow(&cc.egui_ctx);
        if saved.options.theme.follows_system() {
            system_theme.wait();
        }
        theme::choose(&cc.egui_ctx, saved.options.look());
        let worker = Worker::spawn(
            cc.egui_ctx.clone(),
            saved.options.history.commits(),
        )
        .or_error()?;
        let mut app = Self {
            calculated: HashMap::new(),
            commands: HashMap::new(),
            saved,
            projects: Projects::default(),
            has_focus: false,
            hidden: HiddenProjects::default(),
            worker,
            selected: None,
            reveal_row: None,
            reveals_file: false,
            scroll_to: None,
            search: None,
            counts: ShownCounts::default(),
            diff: None,
            dialog: None,
            history: None,
            ide: Ide::find(),
            is_typing: false,
            marked: Vec::new(),
            marked_shown: None,
            drafts: BTreeMap::new(),
            edit: None,
            fetches: BTreeMap::new(),
            fetching: Vec::new(),
            files: None,
            filter: ProjectFilter::new(),
            follow: None,
            followed: None,
            resolving: BTreeSet::new(),
            stashing: BTreeMap::new(),
            notifications: Notifications::default(),
            system_theme,
            targets: None,
            touchpad: Touchpad::default(),
        };
        for project in app.saved.projects.clone() {
            app.request_load(project);
        }
        for folder in open {
            app.open_folder(&cc.egui_ctx, folder);
        }
        return Ok(app);
    }

    /// The snapshot of the open project, when the worker read it. A panel keeps it while it changes the app.
    fn active_snapshot(&self) -> Option<Rc<RepoSnapshot>> {
        let project = self.saved.active.as_ref().or_none()?;
        return self.projects.snapshot(project).cloned();
    }

    /// Opens a page of GitHub in the browser.
    fn browse(
        &mut self,
        project: &ProjectPath,
        page: &PageUrl,
    ) {
        match open_outside(page.as_str(), "page") {
            None => {}
            Some(report) => self.report(project, report),
        }
    }

    /// Forgets the marked commits when the user selects something else.
    fn check_marks(
        &mut self,
        snap: &RepoSnapshot,
    ) {
        let selected = self.selected.as_ref().and_then(graph_view::selected_commit);
        self.marked = commit_menu::valid_marks(
            snap,
            mem::take(&mut self.marked),
            [self.marked_shown, selected],
        );
    }

    /// Does what the user clicks in the panel of the diff.
    fn click_diff(
        &mut self,
        snap: &RepoSnapshot,
        click: Option<DiffClick>,
    ) {
        // One frame is enough: after it, the user can scroll the list
        match &mut self.history {
            None => {}
            Some(history) => history.reveals = false,
        }
        match click {
            None => {}
            Some(DiffClick::Close) => self.hide_diff(),
            Some(DiffClick::History) => self.toggle_history(),
            Some(DiffClick::OpenInIde(line)) => self.open_in_ide(snap, line),
            Some(DiffClick::Version(version)) => self.show_version(snap, version, false),
        }
    }

    /// Closes the diff when the details do not show its changes any more.
    fn close_old_diff(
        &mut self,
        snap: Option<&RepoSnapshot>,
    ) {
        match snap {
            None => {}
            Some(loaded) => self.check_marks(loaded),
        }
        let selected = snap.and_then(|loaded| return self.shown_changes(loaded));
        self.diff = self.diff.take().filter(|diff| {
            return shows_diff(selected.as_ref(), &diff.change_set)
                && snap.is_some_and(|shown| {
                    return shown.path == diff.project && has_changes(shown, &diff.change_set);
                });
        });
        self.history = self.history.take().filter(|_| return self.diff.is_some());
    }

    /// `Esc` closes the diff, then the search in the graph, then the one in the projects.
    fn close_with_key(&mut self) {
        if self.diff.as_ref().is_some_and(|diff| return diff.shown) {
            self.hide_diff();
            return;
        }
        if self.search.take().is_none() {
            self.filter.clear();
        }
    }

    fn commit_details(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        oid: Oid,
    ) {
        let commit = match snap.index.get(&oid).and_then(|&row| return snap.commits.get(row.get())) {
            None => return,
            Some(commit) => commit,
        };
        self.load_targets(snap, commit.oid);
        // The id on the left, and the ids of the parents on the right
        ui.horizontal(|line| {
            commit_id(line, commit);
            let right = egui::Layout::right_to_left(egui::Align::Center);
            line.with_layout(right, |parents| {
                self.parent_links(parents, snap, commit);
            });
        });
        theme::separator(ui);
        self.commit_message(ui, snap, commit);
        // No space between the lines of the people and of the worktrees: they make one block
        ui.scope(|block| {
            let spacing = block.spacing_mut();
            spacing.item_spacing.y = 0.0;
            detail(block, "Author", |line| {
                person_and_date(line, &commit.author, commit.author_time);
            });
            detail(block, "Committer", |line| {
                person_and_date(line, &commit.committer, commit.time);
            });
            match commit.co_authors.as_slice() {
                [] => {}
                [first, others @ ..] => {
                    detail(block, "Co-author", |line| {
                        line.horizontal(|cell| co_author_names(cell, first, others));
                    });
                }
            }
            detail(block, "Worktrees", |line| {
                line.horizontal_wrapped(|cell| worktree_names(cell, snap, commit));
            })
            .on_hover_text("The worktrees whose HEAD contains this commit");
        });
        theme::separator(ui);
        self.commit_files(
            ui,
            &snap.path,
            CommitRange::one(commit.oid),
        );
    }

    /// Shows the files that commits change together. A click on a file shows its diff.
    fn commit_files(
        &mut self,
        ui: &mut egui::Ui,
        project: &ProjectPath,
        range: CommitRange,
    ) {
        self.request_files(project, range);
        self.counts.ask(
            &self.worker,
            project,
            vec![range.change_set()],
        );
        let open = self.diff.as_ref().map(|diff| return &diff.file);
        let reveal = self.reveals_file;
        let clicked = self
            .files
            .as_ref()
            .and_then(|files| return commit_files(ui, files, &self.counts, open, reveal));
        match clicked {
            None => {}
            Some(file) => self.toggle_diff(project, range.change_set(), file),
        }
    }

    /// Shows the message of a commit, or its text field, with a line below it.
    fn commit_message(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        commit: &CommitRow,
    ) {
        let targets = self
            .targets
            .as_ref()
            .map_or_default(|found| return found.list.as_slice());
        let editing = self.edit.as_mut().filter(|edit| return edit.commit() == commit.oid);
        let answer = match editing {
            None => {
                self.commit_title(ui, commit);
                if commit.description.is_empty() {
                    theme::separator(ui);
                    return;
                }
                ui.add_space(theme::SMALL);
                let query = self.search.as_ref().and_then(Search::query);
                description(
                    ui,
                    commit,
                    query.as_ref(),
                    &mut self.saved.description_h,
                );
                return;
            }
            Some(edit) => edit.show(ui, snap, targets, &commit.message),
        };
        theme::separator(ui);
        match answer {
            None => {}
            Some(Answer::Cancel) => self.edit = None,
            Some(Answer::Save(order)) => {
                self.worker.send(Request::Rewrite(
                    snap.path.clone(),
                    order,
                ));
            }
        }
    }

    /// A stash is a commit that the graph does not show.
    fn commit_or_stash_details(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        oid: Oid,
    ) {
        match stash_of(snap, oid) {
            None => self.commit_details(ui, snap, oid),
            Some(stash) => self.stash_details(ui, snap, stash),
        }
    }

    /// The title of a commit. A click on it or on its pencil changes the message, when a branch can get it.
    fn commit_title(
        &mut self,
        ui: &mut egui::Ui,
        commit: &CommitRow,
    ) {
        let can_edit = self.targets.as_ref().is_some_and(|found| return !found.list.is_empty());
        if !can_edit {
            ui.heading(&commit.summary);
            return;
        }
        let title = Link {
            color: ui.visuals().text_color(),
            font: egui::TextStyle::Heading.resolve(ui.style()),
            icon: icons::EDIT,
            is_wrapped: true,
            text: &commit.summary,
        };
        if title.show(ui).on_hover_text("Edit the message").clicked() {
            self.edit = Some(MessageEdit::new(commit));
        }
    }

    fn details(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
    ) {
        self.follow_rewritten(snap);
        self.check_marks(snap);
        if !self.marked.is_empty() {
            self.marked_details(ui, snap);
            self.reveals_file = false;
            return;
        }
        // A refresh can remove the selected commit from the history (an amend, a rebase)
        let selected = self
            .selected
            .clone()
            .filter(|change_set| return has_changes(snap, change_set));
        match selected {
            None | Some(ChangeSet::Commits(_)) => {
                ui.label(RichText::new("Select a commit").weak());
            }
            Some(ChangeSet::Commit(oid)) => self.commit_or_stash_details(ui, snap, oid),
            Some(ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder)) => {
                self.worktree_details(ui, snap, &folder);
            }
        }
        self.reveals_file = false;
    }

    /// Shows the drop buttons at their place, or at the bottom of the list when the place is below it.
    fn drop_buttons(
        &mut self,
        ctx: &egui::Context,
        place: Option<egui::Rect>,
        list: egui::Rect,
    ) {
        let (project, below) = match (self.saved.active.clone(), place) {
            (None, _) | (_, None) => return,
            (Some(project), Some(below)) => (project, below),
        };
        let shown = drop_zones::pinned(below, list);
        let dropped = self
            .projects
            .snapshot(&project)
            .and_then(|snap| return drop_zones::show(ctx, shown, snap));
        match dropped {
            None => {}
            Some(action) => self.run(&project, action),
        }
    }

    fn fetch(
        &mut self,
        project: ProjectPath,
        trigger: Trigger,
    ) {
        self.fetches.insert(project.clone(), SystemTime::now());
        self.send(Request::Fetch(project, trigger));
    }

    /// Fetches the followed project when its last fetch is old. No project is followed without the focus.
    fn fetch_old(
        &mut self,
        ctx: &egui::Context,
        now: SystemTime,
    ) {
        let project = match &self.followed {
            None => return,
            Some(followed) => followed.clone(),
        };
        // Without a last fetch, or when the clock went back, the time is over
        let age = self
            .fetches
            .get(&project)
            .and_then(|last| return now.duration_since(*last).ok());
        match age.and_then(|passed| return FETCH_INTERVAL.checked_sub(passed)) {
            None | Some(Duration::ZERO) => self.fetch(project, Trigger::Timer),
            Some(rest) => ctx.request_repaint_after(rest),
        }
    }

    /// Ends the change of a message. A refused change keeps the text of the user.
    fn finish_edit(
        &mut self,
        order: &rewrite::Order,
        new_tip: Option<Oid>,
    ) {
        let commit = match &order.edit {
            Edit::Message { commit, .. } => *commit,
            Edit::MoveDown(_) | Edit::MoveUp(_) | Edit::Revert { .. } | Edit::Squash { .. } => {
                return;
            }
        };
        match (
            self.edit.take_if(|edit| return edit.commit() == commit),
            new_tip,
        ) {
            (None, _) => {}
            (Some(mut edit), None) => {
                edit.fail();
                self.edit = Some(edit);
            }
            (Some(edit), Some(tip)) => self.follow = edit.follow(tip),
        }
    }

    /// Asks the worker to follow the active project, when the window has the focus.
    fn follow_active(
        &mut self,
        has_focus: bool,
    ) {
        let followed = self.saved.active.clone().filter(|_| return has_focus);
        if followed == self.followed {
            return;
        }
        self.followed.clone_from(&followed);
        self.worker.send(Request::Follow(followed));
    }

    /// Asks the commits of the lines of the diff, when the user wants them and when the last ones are of another text.
    fn follow_blame(
        &mut self,
        snap: &RepoSnapshot,
    ) {
        let wants = self.saved.blame == blame_column::Choice::Shown;
        let diff = match &mut self.diff {
            None => return,
            Some(diff) => diff,
        };
        if !wants {
            diff.blame = None;
            return;
        }
        if !diff.state.ready().is_some_and(DiffText::has_lines) {
            return;
        }
        let order = blame_order(snap, diff);
        if diff.blame.as_ref().is_some_and(|blame| return blame.order == order) {
            return;
        }
        diff.blame = Some(FileBlame::new(order));
        diff.load_blame(&self.worker);
    }

    /// Selects the new commit after a change of its message, when the graph has it.
    fn follow_rewritten(
        &mut self,
        snap: &RepoSnapshot,
    ) {
        let follow = match self.follow {
            None => return,
            Some(follow) => follow,
        };
        // The user selected something else
        if self.selected != Some(ChangeSet::Commit(follow.old)) {
            self.follow = None;
            return;
        }
        match follow.find(snap) {
            None => {}
            Some(found) => {
                self.selected = Some(ChangeSet::Commit(found));
                self.follow = None;
            }
        }
    }

    /// Reads the open diff again when the user changes its view: the whitespace or the context.
    fn follow_view(&mut self) {
        let wanted = view(&self.saved);
        match &mut self.diff {
            Some(diff) if diff.view != wanted => {
                diff.view = wanted;
                diff.state = Loaded::Loading;
                diff.load(&self.worker);
            }
            None | Some(_) => {}
        }
    }

    /// The line at the bottom of the window: the active project, the branch of its main worktree and
    /// the number of commits on the left, its folder on the right.
    fn footer(
        &mut self,
        ui: &mut egui::Ui,
    ) {
        let snap = match self.active_snapshot() {
            None => {
                // The footer keeps its height without a project
                ui.label(" ");
                return;
            }
            Some(snap) => snap,
        };
        let commands = self.commands.get(&snap.path).map_or_default(Vec::as_slice);
        let mut action = None;
        let mut is_copied = false;
        ui.horizontal(|line| {
            // The text has its own spaces around each "·"
            line.spacing_mut().item_spacing.x = 0.0;
            line.label(RichText::new(format!("{}   ·   ", footer_text(&snap))).weak());
            let mut folder_w = line.available_width();
            // The last command keeps the other half
            if !commands.is_empty() {
                folder_w /= 2.0;
            }
            line.scope(|folder| {
                folder.set_max_width(folder_w);
                action = folder_link(folder, &snap.path);
            });
            // A long command takes all the space after the folder
            line.add_space(theme::MEDIUM);
            let right = egui::Layout::right_to_left(egui::Align::Center);
            line.with_layout(right, |command| {
                is_copied = last_command(command, commands);
            });
        });
        if is_copied {
            let copied = Report::done("Copied the git command".to_owned());
            self.notifications.push(Notification::new(
                snap.name.clone(),
                &snap.path,
                copied,
            ));
        }
        let result = match action {
            None => return,
            Some(FolderAction::Copy) => {
                ui.ctx().copy_text(snap.path.to_string());
                Some(Report::done(
                    "Copied the path of the folder".to_owned(),
                ))
            }
            Some(FolderAction::Open) => open_outside(snap.path.as_path(), "folder"),
        };
        match result {
            None => {}
            Some(report) => {
                self.notifications.push(Notification::new(
                    snap.name.clone(),
                    &snap.path,
                    report,
                ));
            }
        }
    }

    /// The projects of the list whose name has the text of the search. All of them without a search.
    fn found_projects(
        &self,
        query: Option<&Query>,
    ) -> Vec<ProjectPath> {
        return self
            .saved
            .projects
            .iter()
            .filter(|project| {
                let name = projects::name(project, self.projects.get(project));
                return query.is_none_or(|text| return text.finds(&name));
            })
            .cloned()
            .collect();
    }

    /// Shows the graph, with the colors of the branches.
    fn graph(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
    ) {
        self.check_marks(snap);
        let calculated = calculated(&mut self.calculated, snap);
        let uncommitted = uncommitted_rows(snap, ui.visuals());
        let pointed = sidebar::pointed_tip(ui.ctx(), &snap.path);
        let mut action = None;
        graph_view::show(
            ui,
            snap,
            graph_view::ViewState {
                action: &mut action,
                calculated,
                marked: &mut self.marked,
                pointed,
                reveal: &mut self.reveal_row,
                scroll_to: &mut self.scroll_to,
                search: &mut self.search,
                selected: &mut self.selected,
                uncommitted: &uncommitted,
            },
        );
        self.marked_shown = self.selected.as_ref().and_then(graph_view::selected_commit);
        match action {
            None => {}
            Some(asked) => self.run(&snap.path, asked),
        }
    }

    fn handle_dropped_folders(
        &mut self,
        ctx: &egui::Context,
    ) {
        let dropped: Vec<ScannedFolder> = ctx.input(|input| {
            return input
                .raw
                .dropped_files
                .iter()
                .map(|file| return ScannedFolder::new(file.path()))
                .filter(|path| return path.as_path().is_dir())
                .collect();
        });
        for folder in dropped {
            self.open_folder(ctx, folder);
        }
    }

    /// Hides the diff: the file stays selected.
    const fn hide_diff(&mut self) {
        match &mut self.diff {
            None => {}
            Some(diff) => diff.shown = false,
        }
    }

    /// The project leaves the list, and the next scan does not bring it back.
    fn hide_project(
        &mut self,
        path: ProjectPath,
    ) {
        self.remove_project(&path);
        self.saved.hidden.push(path);
    }

    /// A commit, a stash or a step of a rebase is in progress in the worktree.
    fn is_busy(
        &self,
        worktree: &WorktreePath,
    ) -> bool {
        return self.resolving.contains(worktree) || self.drafts.get(worktree).is_some_and(Draft::is_running);
    }

    /// Brings the list up to date for the projects of a `place`: only the ones that are `found` stay, and the new ones
    /// come at the end.
    fn keep_projects(
        &mut self,
        found: &[ProjectPath],
        place: impl Fn(&ProjectPath) -> bool,
    ) {
        let is_gone = |path: &ProjectPath| return place(path) && !found.contains(path);
        self.saved.hidden.retain(|path| return !is_gone(path));
        let known = self.saved.projects.iter();
        let gone: Vec<_> = known.filter(|path| return is_gone(path)).cloned().collect();
        for path in &gone {
            self.remove_project(path);
        }
        for path in found {
            if !self.saved.projects.contains(path) && !self.saved.hidden.contains(path) {
                self.list_project(path.clone());
            }
        }
    }

    /// Puts a project at the end of the list. The first one opens.
    fn list_project(
        &mut self,
        path: ProjectPath,
    ) {
        self.saved.projects.push(path.clone());
        self.saved.active.get_or_insert_with(|| return path.clone());
        self.request_load(path);
    }

    /// Finds the branches that can get a new message for a commit, one time for each load.
    fn load_targets(
        &mut self,
        snap: &RepoSnapshot,
        commit: Oid,
    ) {
        let is_known = self
            .targets
            .as_ref()
            .is_some_and(|found| return found.commit == commit && found.project == snap.path);
        if !is_known {
            self.targets = Some(Targets {
                commit,
                list: message_edit::targets(snap, commit),
                project: snap.path.clone(),
            });
        }
    }

    /// The details of the commits that the user selected together: their titles, and the files that they change.
    fn marked_details(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
    ) {
        theme::title(ui, commits_text(self.marked.len()));
        marked_titles(ui, snap, &self.marked);
        theme::separator(ui);
        match commit_menu::range(snap, &self.marked) {
            None => {
                let text = "No common diff: the commits must follow each other";
                ui.label(RichText::new(text).weak());
            }
            Some(range) => self.commit_files(ui, &snap.path, range),
        }
    }

    /// Moves the selection with the keyboard: a row of the graph, or a file of the selection. Enter
    /// shows the diff of the selected file, or hides it.
    fn navigate(
        &mut self,
        snap: &RepoSnapshot,
        navigation: Navigation,
    ) {
        match navigation {
            Navigation::File(step) => self.navigate_file(snap, step),
            Navigation::Row(step) => self.navigate_row(snap, step),
            Navigation::Toggle => self.navigate_toggle(snap),
        }
    }

    /// Moves the selection of the active project with a key. The keys act on the selection of this
    /// frame, without the diff of an old selection.
    fn navigate_active(
        &mut self,
        key: Option<Navigation>,
    ) {
        let active = self.active_snapshot();
        self.close_old_diff(active.as_deref());
        match (active, key) {
            (None, _) | (_, None) => {}
            (Some(snap), Some(navigation)) => self.navigate(&snap, navigation),
        }
    }

    /// Selects the file before or after the selected file. A shown diff follows the selection.
    fn navigate_file(
        &mut self,
        snap: &RepoSnapshot,
        step: Step,
    ) {
        let files = self.selection_files(snap);
        let current = self.diff.as_ref().map(OpenDiff::listed);
        let shown = self.diff.as_ref().is_some_and(|diff| return diff.shown);
        match neighbor_file(&files, current.as_ref(), step).and_then(|at| return files.get(at)) {
            None => {}
            Some(found) => {
                self.select_file(&snap.path, found.clone(), shown);
                self.reveals_file = true;
            }
        }
    }

    /// Selects the row before or after the selected row of the graph, or of the history of the file.
    fn navigate_row(
        &mut self,
        snap: &RepoSnapshot,
        step: Step,
    ) {
        match (&self.diff, &self.history) {
            (Some(diff), Some(history)) if diff.shown => {
                match history.next(snap, &diff.change_set, step) {
                    None => {}
                    Some(version) => self.show_version(snap, version, true),
                }
                return;
            }
            (None, _) | (_, None) | (Some(_), Some(_)) => {}
        }
        match next_row(snap, self.selected.as_ref(), step) {
            None => {}
            Some(next) => {
                self.selected = Some(next.change_set);
                self.reveal_row = Some(next.row);
            }
        }
    }

    /// Shows the diff of the selected file, or hides it. Without a selected file, selects the first
    /// file and shows its diff.
    fn navigate_toggle(
        &mut self,
        snap: &RepoSnapshot,
    ) {
        if self.diff.is_some() {
            self.toggle_shown();
            return;
        }
        match self.selection_files(snap).into_iter().next() {
            None => {}
            Some(first) => {
                self.select_file(&snap.path, first, true);
                self.reveals_file = true;
            }
        }
    }

    /// The history of the file of the shown diff.
    fn new_history(&self) -> Option<NewHistory> {
        let diff = self.diff.as_ref().filter(|open| return open.shown).or_none()?;
        let snap = self.projects.snapshot(&diff.project).or_none()?;
        return Some(NewHistory {
            project: diff.project.clone(),
            start: history_start(snap, diff),
        });
    }

    /// Lets the user start an action with its conflicts, or tells why not.
    fn offer_conflict(
        &mut self,
        project: &ProjectPath,
        branch: &BranchName,
        mut report: Report,
        make: impl FnOnce(WorktreePath) -> Conflict,
    ) {
        match self.worktree_with(project, branch) {
            None => {
                let advice = ". To resolve it, put the branch in a worktree";
                report.text.push_str(advice);
            }
            // The user can open a different dialog during the check
            Some(folder) if self.dialog.is_none() => {
                self.open_dialog(project, Topic::Conflict(make(folder)));
                return;
            }
            Some(_) => {}
        }
        self.report(project, report);
    }

    /// Opens a dialog for a loaded project.
    fn open_dialog(
        &mut self,
        project: &ProjectPath,
        topic: Topic,
    ) {
        match self.projects.snapshot(project) {
            None => {}
            Some(snap) => {
                self.dialog = Some(Dialog::open(
                    project,
                    snap,
                    &self.saved.options,
                    topic,
                ));
            }
        }
    }

    /// Opens the project of a folder that the user gives, or offers to add the folder to the ones of the user.
    fn open_folder(
        &mut self,
        ctx: &egui::Context,
        given: ScannedFolder,
    ) {
        let folder = folders_dialog::real(given);
        let project = ProjectPath::new(folder.as_path());
        let is_new = !self.saved.projects.contains(&project)
            && self.saved.folders.iter().any(|known| return known.has(&project))
            && scan::is_main_worktree(folder.as_path());
        if is_new {
            // It is hidden, or no scan has found it yet
            self.unhide_project(project.clone());
        }
        if self.saved.projects.contains(&project) {
            self.run(&project, ProjectAction::Activate);
            return;
        }
        // The text of another open dialog must stay
        match &mut self.dialog {
            None if !self.saved.folders.contains(&folder) => {
                let mut dialog = FoldersDialog::new(ctx.clone(), &self.saved.folders);
                dialog.add(folder);
                self.dialog = Some(Dialog::Folders(Window::new(dialog)));
            }
            Some(Dialog::Folders(dialog)) => dialog.content_mut().add(folder),
            _ => {}
        }
    }

    /// Opens the file of the diff in the IDE.
    fn open_in_ide(
        &mut self,
        snap: &RepoSnapshot,
        line: Option<LineNumber>,
    ) {
        let file = self.diff.as_ref().and_then(OpenDiff::disk_file);
        let result = match (&self.ide, file) {
            (None, _) | (_, None) => return,
            (Some(ide), Some(path)) => ide.open(&path, line),
        };
        match result {
            Err(error) => {
                let report = Report::failed(format!("Cannot open the file: {error}"));
                self.notifications.push(Notification::new(
                    snap.name.clone(),
                    &snap.path,
                    report,
                ));
            }
            Ok(()) => {}
        }
    }

    /// The ids of the parents of a commit, in a layout from right to left: the first parent stays
    /// on the left. A click on a parent selects it, when the history has it.
    fn parent_links(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        commit: &CommitRow,
    ) {
        for (rank, parent) in commit.parents.iter().enumerate().rev() {
            let id = git::short_id(*parent);
            let hint = parent_hint(rank, commit.parents.len());
            match snap.graph_row(*parent) {
                None => {
                    let text = format!("{id} {}", icons::PARENT);
                    ui.label(RichText::new(text).monospace().weak())
                        .on_hover_text(format!("{hint}, not loaded"));
                }
                Some(row) => {
                    let link = Link {
                        color: ui.visuals().text_color(),
                        font: egui::TextStyle::Monospace.resolve(ui.style()),
                        icon: icons::PARENT,
                        is_wrapped: false,
                        text: id.as_str(),
                    };
                    let shown = link.show(ui);
                    if shown.on_hover_text(format!("{hint}: click to show it")).clicked() {
                        self.selected = Some(ChangeSet::Commit(*parent));
                        self.scroll_to = Some(row);
                    }
                }
            }
        }
    }

    /// Pulls a branch: the worker moves it forward, or a dialog asks to confirm the rebase.
    fn pull(
        &mut self,
        project: ProjectPath,
        order: PullOrder,
    ) {
        let branch = order.branch;
        match order.rebase_onto {
            None => self.send(Request::Pull(project, branch)),
            Some(onto) => self.open_dialog(&project, Topic::Pull { branch, onto }),
        }
    }

    /// Opens the history that starts at this commit.
    fn read_history(
        &mut self,
        project: ProjectPath,
        start: Option<HistoryStart>,
    ) {
        match &start {
            None => {}
            Some(from) => self.worker.send(Request::FileHistory(
                project.clone(),
                from.clone(),
            )),
        }
        self.history = Some(FileHistory::new(project, start));
    }

    /// Keeps the result of a load. The user can remove a project during its load: its result is then
    /// ignored.
    fn receive(
        &mut self,
        response: Response,
    ) {
        match response {
            Response::Added(project, result) => self.report(&project, report::added(&result)),
            Response::Blame(project, order, end) => self.receive_blame(&project, &order, end),
            Response::Checked(project) => self.receive_check(&project),
            Response::Committed(project, worktree, result) => {
                self.receive_committed(&project, worktree, &result);
            }
            Response::DeletePlanned(project, branch, plan) => {
                self.receive_delete_plan(&project, &branch, plan);
            }
            Response::DeletePlannedOnRemote(project, target, plan) => {
                self.receive_remote_plan(&project, &target, plan);
            }
            Response::Deleted(project, branch, result) => {
                self.report(
                    &project,
                    report::deleted(&branch, &result),
                );
            }
            Response::DeletedOnRemote(project, plan, result) => {
                self.report(
                    &project,
                    report::deleted_on_remote(&plan, &result),
                );
            }
            Response::DeletedTag(project, order, result) => {
                self.report(
                    &project,
                    report::deleted_tag(&order, &result),
                );
            }
            Response::Diff(project, change_set, file, shown_view, result) => {
                self.receive_diff(
                    &project,
                    &change_set,
                    &file,
                    shown_view,
                    result,
                );
            }
            Response::Discarded(project, end) => self.receive_discard(&project, &end),
            Response::Failed(path, error) => self.receive_failure(path, error),
            Response::Fetched(_, Trigger::Timer, _) => {}
            Response::Fetched(project, Trigger::Click, end) => {
                self.report(&project, report::fetched(&end));
            }
            Response::FileHistory(project, at, end) => self.receive_history(&project, &at, end),
            Response::Files(project, range, end) => self.receive_files(&project, range, end),
            Response::ForcePlanned(project, branch, plan) => {
                self.receive_force_plan(&project, &branch, plan);
            }
            Response::Forced(project, plan, result) => {
                self.report(&project, report::forced(&plan, &result));
            }
            Response::LineCounts(sets, result) => self.counts.receive(&sets, result),
            Response::Loaded(requested, snap) => self.receive_load(&requested, snap),
            Response::NetworkEnded(project) => self.receive_network_end(&project),
            Response::Picked(project, commits, branch, result) => {
                self.receive_picked(
                    &project,
                    resolve::Pick { branch, commits },
                    &result,
                );
            }
            Response::Planned(project, branch, onto, plan) => {
                let found = plan.map_err(pull::Refusal::Rebase);
                self.receive_plan(&project, &branch, &onto, found);
            }
            Response::Pruned(project, folder, result) => {
                self.report(
                    &project,
                    report::pruned(&folder, &result),
                );
            }
            Response::PullPlanned(project, branch, onto, plan) => {
                self.receive_plan(&project, &branch, &onto, plan);
            }
            Response::PullRequests(project, after, end) => self.receive_pulls(project, after, end),
            Response::Pulled(project, branch, result) => {
                self.report(
                    &project,
                    report::pulled(&branch, &result),
                );
            }
            Response::Pushed(project, branch, result) => {
                self.report(
                    &project,
                    report::pushed(&branch, &result),
                );
            }
            Response::Ran(project, commands) => {
                if self.saved.projects.contains(&project) {
                    self.commands.insert(project, commands);
                }
            }
            Response::Rebased(project, plan, result) => {
                self.receive_rebased(&project, plan, &result);
            }
            Response::Removed(project, folder, result) => {
                self.report(
                    &project,
                    report::removed(&folder, &result),
                );
            }
            Response::Reset(project, order, result) => {
                self.report(&project, report::reset(&order, &result));
            }
            Response::Resolved(project, order, result) => {
                self.receive_resolved(&project, &order, &result);
            }
            Response::Rewritten(project, order, result) => {
                self.receive_rewritten(&project, &order, &result);
            }
            Response::Scanned(folder, result) => self.receive_scan(&folder, result),
            Response::Set(project, change, result) => {
                self.report(&project, report::set(&change, &result));
            }
            Response::Staged(project, result) => self.receive_stage(&project, &result),
            Response::Stashed(project, order, end) => self.receive_stashed(&project, order, &end),
            Response::Switched(project, result) => self.receive_switch(&project, &result),
            Response::Syntax(project, change_set, file, result) => {
                self.receive_syntax(&project, &change_set, &file, result);
            }
            Response::Tagged(path, order, end) => self.report(&path, report::tagged(&order, &end)),
            Response::Undone(project, order, result) => {
                self.report(
                    &project,
                    report::undone(&order, &result),
                );
            }
        }
    }

    /// Gives the commits of the lines to the diff, if it still shows this text.
    fn receive_blame(
        &mut self,
        project: &ProjectPath,
        order: &blame::Order,
        result: Result<Blame, FilesError>,
    ) {
        let shown = self
            .diff
            .as_mut()
            .filter(|diff| return diff.project == *project)
            .and_then(|diff| return diff.blame.as_mut())
            .filter(|blame| return blame.order.as_ref() == Some(order));
        match shown {
            None => {}
            Some(blame) => blame.state = Loaded::of(result),
        }
    }

    /// The text of the files of a worktree can be different: the open diff and the numbers of the lines are read again.
    fn receive_check(
        &mut self,
        project: &ProjectPath,
    ) {
        self.refresh_diff(project);
        self.counts.mark_old();
    }

    fn receive_committed(
        &mut self,
        project: &ProjectPath,
        worktree: WorktreePath,
        result: &Result<commit::Created, commit::Refusal>,
    ) {
        let error = result.as_ref().err().map(ToString::to_string);
        self.drafts.entry(worktree).or_default().finish(error);
        self.report(project, report::committed(result));
    }

    /// Gives the plan of a deletion to the dialog that asked for it.
    fn receive_delete_plan(
        &mut self,
        project: &ProjectPath,
        branch: &BranchName,
        plan: Result<delete::Unmerged, delete::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::Abort(_)
                | Dialog::Conflict(_)
                | Dialog::DeleteOnRemote(_)
                | Dialog::DeleteTag(_)
                | Dialog::Discard(_)
                | Dialog::DropStash(_)
                | Dialog::Folders(_)
                | Dialog::Options(_)
                | Dialog::Push(_)
                | Dialog::Rebase(_)
                | Dialog::RemoveWorktree(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::Delete(shown)) => shown.content_mut().receive(project, branch, plan),
        }
    }

    /// Keeps the diff of a file, if the center still shows it with this whitespace.
    fn receive_diff(
        &mut self,
        project: &ProjectPath,
        change_set: &ChangeSet,
        file: &ChangedFile,
        shown_view: View,
        result: Result<FileDiff, DiffError>,
    ) {
        match &mut self.diff {
            Some(diff)
                if diff.change_set == *change_set
                    && diff.project == *project
                    && diff.file == *file
                    && diff.view == shown_view =>
            {
                let new = Loaded::of(result.map(DiffText::new));
                let is_new = diff.state.ready() != new.ready();
                // The index can have a new text. The old commits stay on the screen until the new ones come
                if is_new && matches!(change_set, ChangeSet::Unstaged(_)) {
                    diff.load_blame(&self.worker);
                }
                diff.state = new;
                if is_new {
                    diff.load_syntax(&self.worker);
                }
            }
            None | Some(_) => {}
        }
    }

    /// A discard that is done has no text: the files leave the list.
    fn receive_discard(
        &mut self,
        project: &ProjectPath,
        result: &Result<(), discard::Refusal>,
    ) {
        match result {
            Err(refusal) => {
                let text = format!("The changes are not discarded: {refusal}");
                self.report(project, Report::failed(text));
            }
            Ok(()) => {}
        }
    }

    /// Keeps why a project is not loaded.
    fn receive_failure(
        &mut self,
        path: ProjectPath,
        error: LoadError,
    ) {
        if self.saved.projects.contains(&path) {
            self.projects.receive(path, Err(error));
        }
    }

    /// Keeps the files of the commits, if the details still show them.
    fn receive_files(
        &mut self,
        project: &ProjectPath,
        range: CommitRange,
        result: Result<Vec<ChangedFile>, FilesError>,
    ) {
        match &mut self.files {
            Some(files) if files.range == range && files.project == *project => {
                files.state = Loaded::of(result);
            }
            None | Some(_) => {}
        }
    }

    /// Gives the plan of a force push to its dialog, if the user did not close it.
    fn receive_force_plan(
        &mut self,
        project: &ProjectPath,
        branch: &BranchName,
        plan: Result<ForcePlan, push::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::Abort(_)
                | Dialog::Conflict(_)
                | Dialog::Delete(_)
                | Dialog::DeleteOnRemote(_)
                | Dialog::DeleteTag(_)
                | Dialog::Discard(_)
                | Dialog::DropStash(_)
                | Dialog::Folders(_)
                | Dialog::Options(_)
                | Dialog::Rebase(_)
                | Dialog::RemoveWorktree(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::Push(shown)) => shown.content_mut().receive(project, branch, plan),
        }
    }

    /// Gives the commits of a file to their list, if it still shows this file.
    fn receive_history(
        &mut self,
        project: &ProjectPath,
        start: &HistoryStart,
        result: Result<Vec<Version>, FilesError>,
    ) {
        match &mut self.history {
            Some(history) if history.project == *project && history.start.as_ref() == Some(start) => {
                history.state = Loaded::of(result);
                history.reveals = true;
            }
            None | Some(_) => {}
        }
    }

    /// Keeps the snapshot of a project. The user can hide the project during its load.
    fn receive_load(
        &mut self,
        requested: &ProjectPath,
        snap: Box<RepoSnapshot>,
    ) {
        if self.saved.projects.contains(requested) {
            self.receive_snapshot(requested, snap);
        }
    }

    /// One operation of the project is at its end: the others keep the spinner.
    fn receive_network_end(
        &mut self,
        project: &ProjectPath,
    ) {
        match self.fetching.iter().position(|path| return path == project) {
            None => {}
            Some(ended) => {
                self.fetching.swap_remove(ended);
            }
        }
    }

    /// Tells what the cherry-pick did, or lets the user start it with its conflicts.
    fn receive_picked(
        &mut self,
        project: &ProjectPath,
        pick: resolve::Pick,
        result: &Result<Picked, pick::Refusal>,
    ) {
        let report = report::picked(&pick.commits, &pick.branch, result);
        match result {
            Err(pick::Refusal::Rebase(rebase::Refusal::Stopped(stop))) => {
                let branch = pick.branch.clone();
                self.offer_conflict(project, &branch, report, |folder| {
                    return Conflict::of_pick(folder, pick, stop);
                });
            }
            Err(_) | Ok(_) => self.report(project, report),
        }
    }

    /// Gives the plan to the dialog that asked for it.
    fn receive_plan(
        &mut self,
        project: &ProjectPath,
        branch: &BranchName,
        onto: &RefName,
        plan: Result<Plan, pull::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::Abort(_)
                | Dialog::Conflict(_)
                | Dialog::Delete(_)
                | Dialog::DeleteOnRemote(_)
                | Dialog::DeleteTag(_)
                | Dialog::Discard(_)
                | Dialog::DropStash(_)
                | Dialog::Folders(_)
                | Dialog::Options(_)
                | Dialog::Push(_)
                | Dialog::RemoveWorktree(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::Rebase(shown)) => shown.content_mut().receive(project, branch, onto, plan),
        }
    }

    /// Tells what the rebase did, or lets the user start it with its conflicts.
    /// Keeps the pull requests of a project. An error is not a report: the fetch or the push is done.
    fn receive_pulls(
        &mut self,
        project: ProjectPath,
        after: After,
        result: Result<Option<PullRequests>, ReadError>,
    ) {
        let read = match result {
            Err(error) => {
                console::error(&format!(
                    "cannot read the pull requests: {error} ({project})"
                ));
                return;
            }
            Ok(None) => return,
            Ok(Some(read)) => read,
        };
        if !self.saved.projects.contains(&project) {
            return;
        }
        let known = self
            .saved
            .pull_requests
            .get(&project)
            .filter(|_| return after == After::Push);
        let kept = match known {
            None => read,
            Some(known) => read.with_known(known),
        };
        self.saved.pull_requests.insert(project, kept);
    }

    fn receive_rebased(
        &mut self,
        project: &ProjectPath,
        plan: Plan,
        result: &Result<Rebased, rebase::Refusal>,
    ) {
        let report = report::rebased(&plan, result);
        match result {
            Err(rebase::Refusal::Stopped(stop)) => {
                let branch = plan.branch.clone();
                self.offer_conflict(project, &branch, report, |folder| {
                    return Conflict::of_rebase(folder, plan, stop);
                });
            }
            Err(_) | Ok(_) => self.report(project, report),
        }
    }

    /// Gives the plan of a deletion on a remote to its dialog, if the user did not close it.
    fn receive_remote_plan(
        &mut self,
        project: &ProjectPath,
        target: &delete_remote_branch::Target,
        plan: Result<delete_remote_branch::Plan, delete_remote_branch::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::Abort(_)
                | Dialog::Conflict(_)
                | Dialog::Delete(_)
                | Dialog::DeleteTag(_)
                | Dialog::Discard(_)
                | Dialog::DropStash(_)
                | Dialog::Folders(_)
                | Dialog::Options(_)
                | Dialog::Push(_)
                | Dialog::Rebase(_)
                | Dialog::RemoveWorktree(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::DeleteOnRemote(shown)) => {
                shown.content_mut().receive(project, target, plan);
            }
        }
    }

    fn receive_resolved(
        &mut self,
        project: &ProjectPath,
        order: &resolve::Order,
        result: &Result<Outcome, resolve::Refusal>,
    ) {
        let worktree = order.worktree();
        self.resolving.remove(worktree);
        match (result, order) {
            (Ok(Outcome::Stopped(_)), resolve::Order::ApplyStash(_, stash)) => {
                self.stashing.insert(worktree.clone(), stash.clone());
                self.show_changes(project, worktree);
            }
            (Ok(Outcome::Stopped(_)), _) => self.show_changes(project, worktree),
            (Err(_) | Ok(_), _) => {}
        }
        self.report(project, report::resolved(order, result));
    }

    fn receive_rewritten(
        &mut self,
        project: &ProjectPath,
        order: &rewrite::Order,
        result: &Result<Oid, rewrite::Refusal>,
    ) {
        self.finish_edit(order, result.as_ref().ok().copied());
        let report = report::rewritten(order, result);
        match (&order.edit, result) {
            (
                Edit::Revert { commit, text },
                Err(rewrite::Refusal::Rebase(rebase::Refusal::Conflict { commit: name, files })),
            ) => {
                let revert = resolve::Revert {
                    branch: order.branch.clone(),
                    commit: *commit,
                    text: text.clone(),
                    tip: order.tip,
                };
                self.offer_conflict(
                    project,
                    &order.branch,
                    report,
                    |folder| {
                        return Conflict::of_revert(folder, revert, name, files);
                    },
                );
            }
            (_, Err(_) | Ok(_)) => self.report(project, report),
        }
    }

    /// Brings the list up to date with the repositories of a folder. A folder that the app cannot read keeps its
    /// projects.
    fn receive_scan(
        &mut self,
        folder: &ScannedFolder,
        result: Result<Vec<ProjectPath>, scan::ReadError>,
    ) {
        match &result {
            Ok(found) if self.saved.folders.contains(folder) => {
                self.keep_projects(found, |path| return folder.has(path));
            }
            Err(_) | Ok(_) => {}
        }
        // The other dialogs do not show the folders
        match &mut self.dialog {
            Some(Dialog::Folders(dialog)) => dialog.content_mut().receive(folder, result),
            _ => {}
        }
    }

    fn receive_snapshot(
        &mut self,
        requested: &ProjectPath,
        snap: Box<RepoSnapshot>,
    ) {
        // git can have the main worktree in another folder: `core.worktree`
        let root = snap.path.clone();
        if root != *requested {
            self.projects.remove(requested);
            self.worker.send(Request::Forget(requested.clone()));
            self.saved.projects.retain(|project| return project != requested);
            if !self.saved.projects.contains(&root) {
                self.saved.projects.push(root.clone());
            }
            if self.saved.active.as_ref() == Some(requested) {
                self.saved.active = Some(root.clone());
            }
            self.worker.send(Request::Load(root.clone()));
        }
        for worktree in &snap.worktrees {
            if worktree.changes.conflicts().is_empty() {
                self.stashing.remove(&worktree.path);
            }
        }
        self.calculated.remove(&root);
        self.targets = None;
        // The change can correct an error: the details then ask for the files again
        self.files = self.files.take().filter(|files| {
            return files.project != root || !files.state.is_error();
        });
        self.counts.mark_old();
        self.reload_diff(&snap);
        self.reload_history(&snap);
        self.projects.receive(root, Ok(snap));
    }

    fn receive_stage(
        &mut self,
        project: &ProjectPath,
        result: &Result<usize, stage::Refusal>,
    ) {
        match result {
            Err(refusal) => {
                let text = format!("No change of the index: {refusal}");
                self.report(project, Report::failed(text));
            }
            Ok(_) => {}
        }
    }

    fn receive_stashed(
        &mut self,
        project: &ProjectPath,
        order: stash::Order,
        result: &Result<(), stash::Refusal>,
    ) {
        let mut report = report::stashed(&order, result);
        match (&order, result) {
            (stash::Order::Apply(worktree, stash), Err(stash::Refusal::Conflict(files))) => {
                let is_clean = self.projects.snapshot(project).is_some_and(|snap| {
                    return worktree_changes(snap, worktree).is_some_and(WorktreeStatus::is_empty);
                });
                if is_clean && self.dialog.is_none() {
                    let conflict = Conflict::of_stash(worktree.clone(), stash.clone(), files);
                    self.open_dialog(project, Topic::Conflict(conflict));
                    return;
                }
                if !is_clean {
                    let advice = ". To resolve it, commit or stash the other changes first";
                    report.text.push_str(advice);
                }
            }
            (_, Err(_) | Ok(())) => {}
        }
        self.report(project, report);
        match order {
            stash::Order::Apply(..) | stash::Order::Drop(_) => {}
            stash::Order::Create(worktree, _) => {
                let error = result.as_ref().err().map(ToString::to_string);
                self.drafts.entry(worktree).or_default().finish(error);
            }
        }
    }

    fn receive_switch(
        &mut self,
        project: &ProjectPath,
        result: &Result<BranchName, SwitchError>,
    ) {
        match result {
            Err(SwitchError::CheckedOut(_, worktree)) => self.show_worktree(project, worktree),
            Err(_) | Ok(_) => {}
        }
        self.report(project, report::switched(result));
    }

    /// Gives the words that have a color to the diff, if it still shows this file. After an error the diff has no
    /// color: the diff itself tells the error.
    fn receive_syntax(
        &mut self,
        project: &ProjectPath,
        change_set: &ChangeSet,
        file: &ChangedFile,
        result: Result<Syntax, DiffError>,
    ) {
        let shown = self.diff.as_mut().filter(|diff| {
            return diff.project == *project && diff.change_set == *change_set && diff.file == *file;
        });
        match shown {
            None => {}
            Some(diff) => diff.syntax = result.ok(),
        }
    }

    /// Reads the open diff again when its file is not committed: its text can be different.
    fn refresh_diff(
        &self,
        project: &ProjectPath,
    ) {
        match &self.diff {
            Some(diff) if diff.project == *project && diff.change_set.worktree().is_some() => {
                diff.load(&self.worker);
            }
            None | Some(_) => {}
        }
    }

    /// Updates the open diff after a load. A commit does not change: only an error is asked again. A
    /// file that is not committed can have a new kind of change, or no change any more.
    fn reload_diff(
        &mut self,
        snap: &RepoSnapshot,
    ) {
        let mut diff = match self.diff.take_if(|diff| return diff.project == snap.path) {
            None => return,
            Some(diff) => diff,
        };
        let is_error = diff.state.is_error();
        let file = match &diff.change_set {
            ChangeSet::Commit(_) | ChangeSet::Commits(_) if is_error => {
                diff.state = Loaded::Loading;
                diff.load(&self.worker);
                self.diff = Some(diff);
                return;
            }
            ChangeSet::Commit(_) | ChangeSet::Commits(_) => Some(diff.file.clone()),
            ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder) => {
                worktree_changes(snap, folder)
                    .and_then(|changes| {
                        return changes
                            .of(&diff.change_set)
                            .iter()
                            .find(|file| return file.path == diff.file.path);
                    })
                    .cloned()
            }
        };
        match file {
            None => {}
            Some(found) => {
                diff.file = found;
                if diff.blame.as_ref().is_some_and(|blame| return blame.state.is_error()) {
                    diff.load_blame(&self.worker);
                }
                self.diff = Some(diff);
                self.refresh_diff(&snap.path);
            }
        }
    }

    /// Reads the history again when the worktree of the file has a new last commit.
    fn reload_history(
        &mut self,
        snap: &RepoSnapshot,
    ) {
        let start = match &self.diff {
            Some(diff) if diff.project == snap.path && diff.change_set.worktree().is_some() => {
                history_start(snap, diff)
            }
            None | Some(_) => return,
        };
        if self
            .history
            .as_ref()
            .is_some_and(|history| return history.start != start)
        {
            self.read_history(snap.path.clone(), start);
        }
    }

    fn remove_project(
        &mut self,
        path: &ProjectPath,
    ) {
        self.saved.projects.retain(|project| return project != path);
        self.calculated.remove(path);
        self.commands.remove(path);
        self.fetches.remove(path);
        self.projects.remove(path);
        self.saved.pull_requests.remove(path);
        self.worker.send(Request::Forget(path.clone()));
        if self.saved.active.as_ref() == Some(path) {
            self.saved.active = self.saved.projects.first().cloned();
        }
    }

    /// Shows what an action did.
    fn report(
        &mut self,
        project: &ProjectPath,
        report: Report,
    ) {
        let name = self.projects.snapshot(project).map_or_else(
            || return project.to_string(),
            |snap| return snap.name.clone(),
        );
        self.notifications.push(Notification::new(name, project, report));
    }

    /// Asks the worker for the files of the commits, one time.
    fn request_files(
        &mut self,
        project: &ProjectPath,
        range: CommitRange,
    ) {
        if self
            .files
            .as_ref()
            .is_some_and(|files| return files.range == range && files.project == *project)
        {
            return;
        }
        self.files = Some(CommitFiles {
            project: project.clone(),
            range,
            state: Loaded::Loading,
        });
        self.worker.send(Request::Files(project.clone(), range));
    }

    fn request_load(
        &mut self,
        path: ProjectPath,
    ) {
        self.projects.start(path.clone());
        self.worker.send(Request::Load(path));
    }

    /// Starts a step of an operation or of a stash. False when the worktree must wait.
    fn resolve(
        &mut self,
        project: ProjectPath,
        order: resolve::Order,
    ) -> bool {
        let worktree = order.worktree().clone();
        if self.is_busy(&worktree) {
            let folder = sidebar::folder_name(&worktree);
            let text = format!("Wait for the end of the action in {folder}");
            self.report(&project, Report::failed(text));
            return false;
        }
        self.resolving.insert(worktree);
        self.worker.send(Request::Resolve(project, order));
        return true;
    }

    /// The panel of an operation or of a stash that has a conflict. False when the worktree has none.
    fn resolve_panel(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        folder: &WorktreePath,
    ) -> bool {
        let is_busy = self.is_busy(folder);
        let changes = worktree_changes(snap, folder).cloned().unwrap_or_default();
        let cause = match conflict_cause(
            ui.visuals(),
            snap,
            &self.stashing,
            folder,
        ) {
            None => return false,
            Some(found) => found,
        };
        let step = ResolvePanel {
            cause,
            conflicts: changes.conflicts().len(),
            has_unstaged: changes
                .not_staged()
                .iter()
                .any(|file| return file.kind != ChangeKind::Added),
            is_busy,
        }
        .show(ui);
        let worktree = folder.clone();
        let action = match (step, cause) {
            (None, _) | (Some(_), Cause::Unknown) | (Some(ResolveStep::Continue), Cause::Stash(_)) => return true,
            (Some(ResolveStep::Abort), Cause::Operation(progress, _)) => {
                let order = resolve::Order::Abort(worktree, progress.operation);
                ProjectAction::Open(Topic::Abort(order))
            }
            (Some(ResolveStep::Abort), Cause::Stash(stash)) => {
                let order = resolve::Order::AbortStash(worktree, stash.clone());
                ProjectAction::Open(Topic::Abort(order))
            }
            (Some(ResolveStep::Continue), Cause::Operation(progress, _)) => ProjectAction::Resolve(
                resolve::Order::Continue(worktree, progress.operation),
            ),
        };
        self.run(&snap.path, action);
        return true;
    }

    /// Nothing watches a folder that is not a repository: only the user can load it again.
    fn retry(
        &mut self,
        path: ProjectPath,
    ) {
        self.projects.remove(&path);
        self.request_load(path);
    }

    /// Does what the user asks for with a project.
    fn run(
        &mut self,
        project: &ProjectPath,
        action: ProjectAction,
    ) {
        let path = project.clone();
        match action {
            ProjectAction::Activate => {
                if self.saved.active.as_ref() != Some(project) {
                    self.selected = None;
                }
                self.saved.active = Some(path);
            }
            ProjectAction::Browse(page) => self.browse(project, &page),
            ProjectAction::Fetch => self.fetch(path, Trigger::Click),
            ProjectAction::Hide => self.hide_project(path),
            ProjectAction::Open(topic) => self.open_dialog(project, topic),
            ProjectAction::Pick(commits, branch) => {
                self.worker.send(Request::Pick(path, commits, branch));
            }
            ProjectAction::Prune(folder) => self.worker.send(Request::Prune(path, folder)),
            ProjectAction::Pull(order) => self.pull(path, order),
            ProjectAction::Push(branch) => self.send(Request::Push(path, branch)),
            ProjectAction::Resolve(order) => {
                self.resolve(path, order);
            }
            ProjectAction::Retry => self.retry(path),
            ProjectAction::Rewrite(order) => self.worker.send(Request::Rewrite(path, order)),
            ProjectAction::Show(tip) => self.show_tip(path, tip),
            // The new files of the stash would go in the commit
            ProjectAction::Stash(stash::Order::Apply(worktree, stash)) if self.is_busy(&worktree) => {
                let folder = sidebar::folder_name(&worktree);
                let text = format!(
                    "\"{}\" not applied in {folder}: wait for the end of the action in progress",
                    stash.name
                );
                self.report(project, Report::failed(text));
            }
            ProjectAction::Stash(order) => self.worker.send(Request::Stash(path, order)),
            ProjectAction::Switch(full) => self.switch_main(project, full),
            ProjectAction::SwitchIn(worktree, full) => {
                self.worker.send(Request::Switch(path, worktree, full));
            }
            ProjectAction::Unhide => self.unhide_project(path),
        }
    }

    /// Keeps the folders. The projects that are in none of them leave the list.
    fn save_folders(
        &mut self,
        folders: Vec<ScannedFolder>,
    ) {
        self.keep_projects(&[], |path| {
            return !folders.iter().any(|folder| return folder.has(path));
        });
        self.saved.folders = folders;
        self.scan_folders();
    }

    /// Keeps the options. A new limit of the history loads the projects again.
    fn save_options(
        &mut self,
        options: Options,
    ) {
        let is_same_history = options.history == self.saved.options.history;
        self.saved.options = options;
        if is_same_history {
            return;
        }
        let limit = self.saved.options.history.commits();
        self.worker.send(Request::LimitHistory(limit));
        for project in self.saved.projects.clone() {
            self.request_load(project);
        }
    }

    /// Asks for the repositories of the folders of the user.
    fn scan_folders(&self) {
        for folder in &self.saved.folders {
            self.worker.send(Request::Scan(folder.clone()));
        }
    }

    /// Reads the folders each time the window gets the focus, also at the start: they can have a new repository.
    fn scan_on_focus(
        &mut self,
        has_focus: bool,
    ) {
        let is_back = has_focus && !self.has_focus;
        self.has_focus = has_focus;
        if is_back {
            self.scan_folders();
        }
    }

    /// Selects a file of a change set. Its diff takes the place of the graph when it is `shown`.
    fn select_file(
        &mut self,
        project: &ProjectPath,
        ListedFile { change_set, file }: ListedFile,
        shown: bool,
    ) {
        let diff = OpenDiff {
            blame: None,
            change_set,
            file,
            project: project.clone(),
            shown,
            state: Loaded::Loading,
            syntax: None,
            view: view(&self.saved),
        };
        diff.load(&self.worker);
        let is_other = self
            .history
            .as_ref()
            .is_some_and(|history| return !history.has(&diff.change_set, &diff.file));
        self.diff = Some(diff);
        if is_other {
            self.history = None;
            self.toggle_history();
        }
    }

    /// The files of the selection, in the order of the details: the files of a commit, or the unstaged
    /// then the staged files of a worktree. The files of a commit come when the worker read them.
    fn selection_files(
        &self,
        snap: &RepoSnapshot,
    ) -> Vec<ListedFile> {
        let shown = match self.shown_changes(snap) {
            None => return Vec::new(),
            Some(shown) => shown,
        };
        match &shown {
            ChangeSet::Commit(_) | ChangeSet::Commits(_) => {
                let files = self.files.as_ref().filter(|files| {
                    return files.range.change_set() == shown && files.project == snap.path;
                });
                return files.map_or_default(|files| return commit_file_list(files));
            }
            ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder) => {
                let changes = worktree_changes(snap, folder).cloned().unwrap_or_default();
                let staged = changes.staged.into_iter().map(|file| {
                    return ListedFile {
                        change_set: ChangeSet::Staged(folder.clone()),
                        file,
                    };
                });
                let unstaged = changes.unstaged.into_iter().map(|file| {
                    return ListedFile {
                        change_set: ChangeSet::Unstaged(folder.clone()),
                        file,
                    };
                });
                return unstaged.chain(staged).collect();
            }
        }
    }

    /// Sends a request to the worker. The spinner of the project turns until the end of an operation that uses the
    /// network.
    fn send(
        &mut self,
        request: Request,
    ) {
        self.fetching.extend(request.network_project().cloned());
        self.worker.send(request);
    }

    /// Sends the request of a dialog. False when it must wait: the dialog then stays open.
    fn send_answer(
        &mut self,
        request: Request,
    ) -> bool {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "the app has nothing to do for the other requests"
        )]
        match request {
            Request::Resolve(project, order) => return self.resolve(project, order),
            other => self.send(other),
        }
        return true;
    }

    /// Selects the uncommitted changes of a worktree of the project on the screen. The next load has their row.
    fn show_changes(
        &mut self,
        project: &ProjectPath,
        worktree: &WorktreePath,
    ) {
        if self.saved.active.as_ref() != Some(project) {
            return;
        }
        self.diff = None;
        self.marked = Vec::new();
        self.selected = Some(ChangeSet::Worktree(worktree.clone()));
        self.scroll_to = Some(RowIndex::new(0));
    }

    /// Shows the open dialog, and sends its request to the worker.
    fn show_dialog(
        &mut self,
        ctx: &egui::Context,
    ) {
        let answer = match &mut self.dialog {
            None => return,
            Some(shown) => shown.show(ctx),
        };
        match answer {
            None => return,
            Some(window::Answer::Ask(request)) => {
                self.send(request);
                return;
            }
            Some(window::Answer::Close) => {}
            Some(window::Answer::Refuse { project, reason }) => {
                self.report(
                    &project,
                    Report::failed(reason.to_string()),
                );
            }
            Some(window::Answer::Run(request)) => {
                if !self.send_answer(request) {
                    return;
                }
            }
            Some(window::Answer::Save(options)) => self.save_options(options),
            Some(window::Answer::SaveFolders(folders)) => self.save_folders(folders),
        }
        self.dialog = None;
    }

    /// Activates a project, then selects the last commit of a branch or of a worktree, and scrolls to
    /// it.
    fn show_tip(
        &mut self,
        project: ProjectPath,
        tip: Oid,
    ) {
        let row = self
            .projects
            .snapshot(&project)
            .and_then(|snap| return snap.graph_row(tip));
        self.diff = None;
        self.saved.active = Some(project);
        self.selected = Some(ChangeSet::Commit(tip));
        self.scroll_to = row;
    }

    /// Selects a commit of the history of the file, and shows its diff of the file. The list stays the same.
    fn show_version(
        &mut self,
        snap: &RepoSnapshot,
        version: Version,
        reveals: bool,
    ) {
        let change_set = ChangeSet::Commit(version.commit);
        // A click on the commit of the diff keeps the place of the scroll
        let is_shown = self.diff.as_ref().is_some_and(|diff| {
            return diff.change_set == change_set && diff.file.path == version.file.path;
        });
        if is_shown {
            return;
        }
        self.marked = Vec::new();
        self.selected = Some(change_set.clone());
        self.reveal_row = snap.graph_row(version.commit);
        self.reveals_file = true;
        let file = version.file;
        self.select_file(
            &snap.path,
            ListedFile { change_set, file },
            true,
        );
        match &mut self.history {
            None => {}
            Some(history) => history.reveals = reveals,
        }
    }

    /// Selects the last commit of a worktree, and shows its row.
    fn show_worktree(
        &mut self,
        project: &ProjectPath,
        worktree: &WorktreePath,
    ) {
        let found = self
            .projects
            .snapshot(project)
            .and_then(|snap| return worktree_item(snap, worktree));
        match found {
            None => {}
            Some(found_item) => {
                self.selected = Some(ChangeSet::Commit(found_item.item.tip));
                self.scroll_to = found_item.row;
            }
        }
    }

    /// The changes that the details show: the ones of the marked commits together, else the selection. None when the
    /// marked commits do not follow each other.
    fn shown_changes(
        &self,
        snap: &RepoSnapshot,
    ) -> Option<ChangeSet> {
        if self.marked.is_empty() {
            return self.selected.clone();
        }
        return commit_menu::range(snap, &self.marked).map(CommitRange::change_set);
    }

    fn sidebar(
        &mut self,
        ui: &mut egui::Ui,
    ) {
        // The rows touch each other, and the sides of the panel
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.spacing_mut().scroll.bar_outer_margin = SCROLL_GAP;
        // Before the list: it takes the space that stays
        egui::Panel::bottom("sidebar bar")
            .frame(Frame::new().inner_margin(theme::BAR_MARGIN))
            .show(ui, |bar| self.sidebar_bar(bar));
        let is_entered = self.filter.show(ui);
        // At the height of the line of the graph
        let line = ui.cursor().top() - 0.5;
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter().hline(ui.max_rect().x_range(), line, stroke);
        if self.saved.projects.is_empty() && self.saved.hidden.is_empty() {
            empty_list(ui, NO_PROJECT);
        }
        let query = self.filter.query();
        let projects = self.found_projects(query.as_ref());
        let is_filter_end = self.filter.takes_end();

        let mut action = None;
        let mut place = None;
        let mut moved = None;
        let side = ui.max_rect();
        let shown = egui::ScrollArea::vertical().show(ui, |list| {
            let mut rows = Vec::new();
            for project in &projects {
                let top = list.cursor().top();
                let state = self.projects.get(project);
                // An accordion: only the active project is open
                if self.saved.active.as_ref() != Some(project) {
                    action = project_title(
                        list,
                        project,
                        state,
                        false,
                        false,
                        query.as_ref(),
                    )
                    .map(|asked| return (project.clone(), asked))
                    .or_else(|| return action.take());
                    rows.push(Rangef::new(
                        top,
                        list.min_rect().bottom(),
                    ));
                    continue;
                }
                let is_fetching = self.fetching.contains(project);
                let pulls = self.saved.pull_requests.get(project);
                // Its own ids: the titles below do not change with its rows
                let card = list
                    .push_id(project, |inside| {
                        return project_card(
                            inside,
                            project,
                            state,
                            pulls,
                            is_fetching,
                            query.as_ref(),
                        );
                    })
                    .inner;
                action = card
                    .action
                    .map(|asked| return (project.clone(), asked))
                    .or_else(|| return action.take());
                place = card.drop_place;
                rows.push(Rangef::new(
                    top,
                    list.min_rect().bottom(),
                ));
                if is_filter_end {
                    // It can be far from the top in the full list
                    let start = egui::pos2(list.min_rect().left(), top);
                    let title = egui::Rect::from_min_size(start, egui::vec2(1.0, theme::TITLE_H));
                    list.scroll_to_rect(title, Some(egui::Align::Min));
                }
            }
            drag::scroll(list, side);
            moved = project_order::show(list, &self.saved.projects, &rows, side);
            action = self
                .hidden
                .show(list, &self.saved.hidden, query.as_ref())
                .map(|project| return (project, ProjectAction::Unhide))
                .or_else(|| return action.take());
            if query.is_some() && list.min_rect().height() < 1.0 {
                empty_list(list, NOT_FOUND);
            }
        });
        match moved {
            None => {}
            Some(order) => {
                project_order::move_to(
                    &mut self.saved.projects,
                    &order.project,
                    order.place,
                );
            }
        }

        self.drop_buttons(ui.ctx(), place, shown.inner_rect);
        if is_entered {
            action = projects
                .first()
                .map(|project| return (project.clone(), ProjectAction::Activate));
        }
        match action {
            None => {}
            Some((project, asked)) => self.run(&project, asked),
        }
    }

    /// The bottom of the sidebar: the folders of the user, the menu of the app and the options.
    fn sidebar_bar(
        &mut self,
        ui: &mut egui::Ui,
    ) {
        ui.horizontal(|line| {
            let text = format!("{} Folders…", icons::FOLDERS);
            if button::bar(line, RichText::new(text)).clicked() {
                let dialog = FoldersDialog::new(line.ctx().clone(), &self.saved.folders);
                self.dialog = Some(Dialog::Folders(Window::new(dialog)));
            }
            let right = egui::Layout::right_to_left(egui::Align::Center);
            line.with_layout(right, |end| {
                end.spacing_mut().item_spacing.x = 0.0;
                let gear = button::bar_icon(end, icons::OPTIONS);
                if gear.on_hover_text("Options").clicked() {
                    let dialog = OptionsDialog::new(&self.saved.options);
                    self.dialog = Some(Dialog::Options(Window::new(dialog)));
                }
                #[cfg(target_os = "linux")]
                linux_menu::show(end);
            });
        });
    }

    /// Shows the sidebar in its panel, and gives the width of the panel.
    fn sidebar_panel(
        &mut self,
        ui: &mut egui::Ui,
        frame: Frame,
    ) -> f32 {
        let lowest = self.sidebar_width(ui);
        let side = SidePanel {
            first: SIDEBAR_W,
            lowest,
            name: SIDEBAR,
            panel: egui::Panel::left(SIDEBAR).frame(frame),
        };
        let mut chosen = self.saved.sidebar_w;
        let width = side.show(ui, &mut chosen, |panel| {
            self.sidebar(panel);
        });
        self.saved.sidebar_w = chosen;
        return width;
    }

    /// The lowest width of the sidebar: it shows the names of the active project without a cut, up to
    /// a limit.
    fn sidebar_width(
        &self,
        ui: &egui::Ui,
    ) -> f32 {
        let content = self.active_snapshot().map_or(0.0, |snap| {
            return sidebar::content_width(ui, &snap);
        });
        let sides = ui.spacing().scroll.allocated_width() + SCROLL_GAP;
        return (content + sides).clamp(SIDEBAR_MIN_W, SIDEBAR_FIT_W);
    }

    /// The details of a stash: where it comes from, and its files.
    fn stash_details(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        stash: &Stash,
    ) {
        theme::title(ui, "Stash");
        ui.label(&stash.name);
        theme::separator(ui);
        ui.scope(|block| {
            block.spacing_mut().item_spacing.y = 0.0;
            detail(block, "Branch", |line| {
                let branch = stash.branch.as_ref().map_or("no branch", BranchName::as_str);
                line.horizontal(|cell| return cell.add(egui::Label::new(branch).truncate()));
            });
            detail(block, "Date", |line| {
                line.horizontal(|cell| return cell.label(date_text(stash.time)));
            });
        });
        if stash.has_untracked {
            let text = "It also has new files that git did not track. This list does not show them.";
            ui.label(RichText::new(text).weak());
        }
        theme::separator(ui);
        self.commit_files(
            ui,
            &snap.path,
            CommitRange::one(stash.oid),
        );
    }

    /// Asks the worker to switch the main worktree of a loaded project to a branch. The branch of the main worktree
    /// needs no switch.
    fn switch_main(
        &self,
        project: &ProjectPath,
        full: RefName,
    ) {
        let main = match self.projects.snapshot(project) {
            None => return,
            Some(snap) => snap.worktrees.first(),
        };
        let branch = main.and_then(|worktree| return worktree.branch.as_ref());
        if branch.is_some_and(|current| return full == current.full()) {
            return;
        }
        let folder = main.map_or_else(
            || return project.main_worktree(),
            |worktree| return worktree.path.clone(),
        );
        self.worker.send(Request::Switch(
            project.clone(),
            folder,
            full,
        ));
    }

    /// Selects a file and shows its diff. A click on the selected file shows its diff or hides it.
    /// Does what the keys ask, when no dialog is open.
    fn take_keys(
        &mut self,
        ctx: &egui::Context,
    ) {
        // `Esc` in a text field only leaves the field
        if !self.is_typing && is_escaped(ctx) {
            self.close_with_key();
        }
        if search::is_asked(ctx) {
            self.hide_diff();
            self.search.get_or_insert_with(Search::new).restart();
        }
        if project_filter::is_asked(ctx) {
            self.filter.restart();
        }
        self.navigate_active(navigation_key(ctx));
    }

    fn toggle_diff(
        &mut self,
        project: &ProjectPath,
        change_set: ChangeSet,
        file: ChangedFile,
    ) {
        let is_selected = self
            .diff
            .as_ref()
            .is_some_and(|open| return open.change_set == change_set && open.file == file);
        if is_selected {
            self.toggle_shown();
            return;
        }
        self.select_file(
            project,
            ListedFile { change_set, file },
            true,
        );
    }

    /// Opens the history of the file of a shown diff, or closes it.
    fn toggle_history(&mut self) {
        if self.history.take().is_some() {
            return;
        }
        match self.new_history() {
            None => {}
            Some(NewHistory { project, start }) => self.read_history(project, start),
        }
    }

    /// Shows the diff of the selected file, or hides it. The diff of a hidden file is read when it
    /// comes on the screen.
    fn toggle_shown(&mut self) {
        let wanted = view(&self.saved);
        match &mut self.diff {
            None => {}
            Some(diff) => {
                diff.shown = !diff.shown;
                // The file of a worktree can change while its diff is hidden
                if diff.view != wanted || diff.change_set.worktree().is_some() {
                    diff.view = wanted;
                    diff.state = Loaded::Loading;
                }
                if diff.state.ready().is_none() {
                    diff.state = Loaded::Loading;
                    diff.load(&self.worker);
                }
            }
        }
    }

    /// Puts a hidden project back in the list.
    fn unhide_project(
        &mut self,
        path: ProjectPath,
    ) {
        self.saved.hidden.retain(|hidden| return *hidden != path);
        self.list_project(path);
    }

    /// The details of the changes of a worktree that are not committed.
    fn worktree_details(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        folder: &WorktreePath,
    ) {
        // Before the lists: their length does not move it
        if !self.resolve_panel(ui, snap, folder) {
            self.worktree_form(ui, snap, folder);
        }
        theme::separator(ui);
        self.worktree_lists(ui, snap, folder);
    }

    /// The form of the commit and of the stash of a worktree.
    fn worktree_form(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        folder: &WorktreePath,
    ) {
        theme::title(ui, "Uncommitted changes");
        ui.horizontal_wrapped(|line| {
            line.label(RichText::new("Worktree").weak());
            match uncommitted_rows(snap, line.visuals())
                .iter()
                .find(|row| return row.folder == folder)
            {
                None => {}
                Some(row) => {
                    line.label(RichText::new(row.name).color(row.color))
                        .on_hover_text(folder.to_string());
                }
            }
        });
        theme::separator(ui);
        let is_resolving = self.resolving.contains(folder);
        let draft = self.drafts.entry(folder.clone()).or_default();
        let known = calculated(&mut self.calculated, snap);
        // Only an amend needs to know it
        let is_amend = draft.is_amend();
        let place = commit_place(snap, folder, |oid| {
            return is_amend && known.is_pushed(snap, oid);
        });
        let asked = ui
            .add_enabled_ui(!is_resolving, |form| {
                return draft.show(form, folder, &place);
            })
            .inner;
        let (project, worktree) = (snap.path.clone(), folder.clone());
        match asked {
            None => {}
            Some(Asked::Commit(order)) => {
                self.worker.send(Request::Commit(
                    project,
                    worktree,
                    order,
                ));
            }
            Some(Asked::Stash(message)) => {
                let order = stash::Order::Create(worktree, message);
                self.worker.send(Request::Stash(project, order));
            }
        }
    }

    /// The files of a worktree that are not committed: the conflicts, then the other lists.
    fn worktree_lists(
        &mut self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        folder: &WorktreePath,
    ) {
        let worktree = match worktree_of(snap, folder) {
            None => return,
            Some(found) => found,
        };
        let changes = &worktree.changes;
        let sets = vec![
            ChangeSet::Unstaged(folder.clone()),
            ChangeSet::Staged(folder.clone()),
        ];
        self.counts.ask(&self.worker, &snap.path, sets);
        if worktree.progress.is_some() && changes.conflicts().is_empty() {
            all_resolved(ui);
        }
        // A change of the index during the hooks would go in the commit
        let can_stage = !self.is_busy(folder);
        let lists = [
            (
                "Conflicts",
                Action::Stage,
                changes.conflicts(),
            ),
            (
                "Not staged",
                Action::Stage,
                changes.not_staged(),
            ),
            (
                "Staged",
                Action::Unstage,
                changes.staged.as_slice(),
            ),
        ];
        let mut shown = lists
            .into_iter()
            .filter(|(_, _, files)| return !files.is_empty())
            .peekable();
        let mut clicked = None;
        while let Some((title, action, files)) = shown.next() {
            let change_set = match action {
                Action::Stage => ChangeSet::Unstaged(folder.clone()),
                Action::Unstage => ChangeSet::Staged(folder.clone()),
            };
            let open = self
                .diff
                .as_ref()
                .filter(|diff| return diff.change_set == change_set)
                .map(|diff| return &diff.file);
            // The user resolves the files in conflict one by one
            let has_all = files.iter().all(|file| return !file.kind.is_conflict());
            let list = FileList {
                action: can_stage.then_some(action),
                change_set: &change_set,
                counts: self.counts.of(&change_set),
                files,
                has_all,
                has_discard: can_stage && has_all && action == Action::Stage,
                max_height: list_height(ui, files.len(), shown.peek().is_none()),
                reveals_open: self.reveals_file,
                title,
            };
            let found = file_list(ui, &list, open);
            clicked = clicked.or_else(|| {
                return found.map(|click| return (change_set.clone(), action, click));
            });
        }
        match clicked {
            None => {}
            Some((_, _, ListClick::Discard(files))) => {
                let order = match files {
                    Files::All => discard::Order::all(folder, changes),
                    Files::One(file) => discard::Order::one(folder, &file, changes),
                };
                self.open_dialog(&snap.path, Topic::Discard(order));
            }
            Some((change_set, _, ListClick::Open(file))) => {
                self.toggle_diff(&snap.path, change_set, file);
            }
            Some((_, action, ListClick::Stage(files))) => {
                let order = stage::Order {
                    action,
                    files,
                    worktree: folder.clone(),
                };
                self.worker.send(Request::Stage(snap.path.clone(), order));
            }
        }
    }

    /// The worktree that has this branch in the project, when its folder exists.
    fn worktree_with(
        &self,
        project: &ProjectPath,
        branch: &BranchName,
    ) -> Option<WorktreePath> {
        return self
            .projects
            .snapshot(project)
            .or_none()?
            .worktrees
            .iter()
            .filter(|worktree| return !worktree.prunable)
            .find(|worktree| return worktree.branch.as_ref() == Some(branch))
            .map(|worktree| return worktree.path.clone());
    }
}

impl eframe::App for GitkreeApp {
    fn logic(
        &mut self,
        ctx: &egui::Context,
        _frame: &mut eframe::Frame,
    ) {
        while let Some(response) = self.worker.next_response() {
            self.receive(response);
        }
        self.handle_dropped_folders(ctx);
        let has_focus = ctx.input(|input| return input.focused);
        self.scan_on_focus(has_focus);
        self.follow_active(has_focus);
        self.fetch_old(ctx, SystemTime::now());
        self.touchpad.continue_glide(ctx);
    }

    fn raw_input_hook(
        &mut self,
        _ctx: &egui::Context,
        raw_input: &mut egui::RawInput,
    ) {
        self.system_theme.correct(raw_input);
        self.touchpad.correct(raw_input);
    }

    fn save(
        &mut self,
        storage: &mut dyn eframe::Storage,
    ) {
        eframe::set_value(storage, eframe::APP_KEY, &self.saved);
    }

    fn ui(
        &mut self,
        ui: &mut egui::Ui,
        _frame: &mut eframe::Frame,
    ) {
        main_menu::take_keys(ui.ctx());
        // An open dialog keeps the keys
        if self.dialog.is_none() {
            self.take_keys(ui.ctx());
        }
        let panel_frame = Frame::side_top_panel(ui.style()).inner_margin(theme::PANEL_MARGIN);
        // The footer takes the full width of the window
        let footer_h = egui::Panel::bottom("footer")
            .frame(Frame::side_top_panel(ui.style()).inner_margin(theme::FOOTER_MARGIN))
            .show(ui, |panel| self.footer(panel))
            .response
            .rect
            .height();

        self.sidebar_panel(ui, panel_frame.inner_margin(0));

        let active = self.active_snapshot();

        match &active {
            None => {}
            Some(snap) => {
                let side = SidePanel {
                    first: DETAILS_FIRST_W,
                    lowest: DETAILS_MIN_W,
                    name: DETAILS,
                    panel: egui::Panel::right(DETAILS).frame(panel_frame),
                };
                let mut chosen = self.saved.details_w;
                side.show(ui, &mut chosen, |panel| {
                    self.details(panel, snap);
                });
                self.saved.details_w = chosen;
            }
        }
        self.close_old_diff(active.as_deref());

        egui::CentralPanel::default()
            .frame(Frame::central_panel(ui.style()).inner_margin(theme::PANEL_MARGIN))
            .show(ui, |panel| {
                match (&self.diff, &active) {
                    (Some(diff), Some(snap)) if diff.shown => {
                        let shown = ShownDiff {
                            commits: self.marked.len(),
                            diff,
                            has_ide: self.ide.is_some(),
                            history: self.history.as_ref(),
                            snap,
                        };
                        let click = diff_panel(panel, &shown, &mut self.saved);
                        self.click_diff(snap, click);
                        self.follow_view();
                        self.follow_blame(snap);
                        return;
                    }
                    (None | Some(_), _) => {}
                }
                match &active {
                    None => {}
                    Some(snap) => {
                        self.graph(panel, snap);
                        return;
                    }
                }
                let state = self
                    .saved
                    .active
                    .as_ref()
                    .and_then(|project| return self.projects.get(project));
                empty_view(panel, state);
            });
        drag::ghost(ui.ctx());

        self.show_dialog(ui.ctx());
        // The open dialog shows the look before the user saves it
        let shown = self.dialog.as_ref().and_then(Dialog::look);
        theme::choose(
            ui.ctx(),
            shown.unwrap_or_else(|| return self.saved.options.look()),
        );
        self.is_typing = ui.ctx().egui_wants_keyboard_input() && !Search::has_focus(ui.ctx());
        match self.notifications.show(ui.ctx(), footer_h) {
            None => {}
            Some(undo) => self.worker.send(undo),
        }
    }
}

/// What the user clicks in the panel of a diff.
enum DiffClick {
    Close,
    History,
    /// The line of the first change on the screen.
    OpenInIde(Option<LineNumber>),
    Version(Version),
}

/// What the user asks with the folder in the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FolderAction {
    Copy,
    Open,
}

/// What the user does in a list of files.
enum ListClick {
    /// Asks to discard the changes of files: the unstaged ones.
    Discard(Files),
    /// Shows or hides the diff of a file.
    Open(ChangedFile),
    /// Stages or unstages files: the action of the list.
    Stage(Files),
}

/// What a key asks: move in the rows of the graph, move in the files, or show the diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Navigation {
    /// ← and →: the file before or after the selected file.
    File(Step),
    /// ↑ and ↓: the row before or after the selected row.
    Row(Step),
    /// Enter: shows the diff of the selected file, or hides it.
    Toggle,
}

/// How the UI shows a kind of change.
struct ChangeLabel {
    color: Color32,
    icon: &'static str,
    name: &'static str,
}

/// The files that commits change together.
struct CommitFiles {
    project: ProjectPath,
    range: CommitRange,
    state: Loaded<Vec<ChangedFile>, FilesError>,
}

/// The buttons of a diff: what the user clicks, and the button of the IDE, which waits for the line.
struct DiffTools {
    click: Option<DiffClick>,
    ide: Option<egui::Response>,
}

/// A list of files of a change set, with its title and the most height that it takes.
struct FileList<'files> {
    /// The button of each row: none for the files of a commit.
    action: Option<Action>,
    change_set: &'files ChangeSet,
    /// None until the worker counted the lines.
    counts: Option<&'files LineCounts>,
    files: &'files [ChangedFile],
    /// The title has the button that acts on all the files.
    has_all: bool,
    /// Each row has the button that discards its changes.
    has_discard: bool,
    max_height: f32,
    /// The list brings the open file into the view.
    reveals_open: bool,
    title: &'static str,
}

/// A file of a list, and the list that has it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedFile {
    change_set: ChangeSet,
    file: ChangedFile,
}

/// The history that the user opens.
struct NewHistory {
    project: ProjectPath,
    start: Option<HistoryStart>,
}

/// A row of the graph, and what it selects: the uncommitted changes of a worktree, or a commit.
struct NextRow {
    change_set: ChangeSet,
    row: RowIndex,
}

/// The selected file, and its diff.
struct OpenDiff {
    /// The commits of the lines, when the user wants them.
    blame: Option<FileBlame>,
    change_set: ChangeSet,
    file: ChangedFile,
    project: ProjectPath,
    /// The diff takes the place of the graph. A hidden diff keeps the file selected.
    shown: bool,
    state: Loaded<DiffText, DiffError>,
    /// The words that have a color, when the worker found them.
    syntax: Option<Syntax>,
    /// The whitespace and the context of the diff that the worker reads.
    view: View,
}

impl OpenDiff {
    /// The file on the disk. None for a commit, whose text can be different, and for a deleted file.
    fn disk_file(&self) -> Option<PathBuf> {
        return self
            .change_set
            .worktree()
            .filter(|_| return self.file.kind != ChangeKind::Deleted)
            .map(|folder| return folder.as_path().join(self.file.path.as_path()));
    }

    fn listed(&self) -> ListedFile {
        return ListedFile {
            change_set: self.change_set.clone(),
            file: self.file.clone(),
        };
    }

    /// Asks the worker to read the diff, when it is on the screen.
    fn load(
        &self,
        worker: &Worker,
    ) {
        if self.shown {
            worker.send(self.request());
        }
    }

    /// Asks the worker to find the commit of each line.
    fn load_blame(
        &self,
        worker: &Worker,
    ) {
        match self.blame.as_ref().and_then(|blame| return blame.order.as_ref()) {
            None => {}
            Some(order) => worker.send(Request::Blame(
                self.project.clone(),
                order.clone(),
            )),
        }
    }

    /// Asks the worker to find the words that have a color. The text of a commit does not change: one time is enough.
    fn load_syntax(
        &self,
        worker: &Worker,
    ) {
        let is_fixed = matches!(
            self.change_set,
            ChangeSet::Commit(_) | ChangeSet::Commits(_)
        );
        if !self.state.ready().is_some_and(DiffText::has_lines) || is_fixed && self.syntax.is_some() {
            return;
        }
        worker.send(Request::Syntax(
            self.project.clone(),
            self.change_set.clone(),
            self.file.clone(),
        ));
    }

    /// The request that reads this diff.
    fn request(&self) -> Request {
        return Request::Diff(
            self.project.clone(),
            self.change_set.clone(),
            self.file.clone(),
            self.view,
        );
    }
}

/// The data that stays after a restart (eframe saves it).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Persisted {
    active: Option<ProjectPath>,
    /// The diffs show the commit of each line.
    blame: blame_column::Choice,
    /// The height of the description of a commit that the user chose.
    description_h: Option<f32>,
    /// The width of the details that the user chose.
    details_w: Option<f32>,
    diff_mode: DiffMode,
    /// The diffs show in gray the lines that only change their place.
    dims_moved: bool,
    /// The folders whose repositories are the projects.
    folders: Vec<ScannedFolder>,
    /// The projects that the user does not want in the list.
    hidden: Vec<ProjectPath>,
    /// The diffs hide the changes of the whitespace and the blank lines.
    hides_whitespace: bool,
    /// The diffs show the end of a long line below its start.
    long_lines: LongLines,
    options: Options,
    /// project -> its pull requests, as the last fetch or push saw them.
    pull_requests: HashMap<ProjectPath, PullRequests>,
    /// The diffs show all the lines of the file.
    shows_file: bool,
    /// In the order of the sidebar.
    projects: Vec<ProjectPath>,
    /// The width of the sidebar that the user chose.
    sidebar_w: Option<f32>,
}

/// What the frame of the open project gives.
struct ProjectCard {
    action: Option<ProjectAction>,
    /// The place of the drop buttons.
    drop_place: Option<egui::Rect>,
}

/// The row of a file, and the clicks on its buttons.
struct RowResponse {
    acted: bool,
    discarded: bool,
    row: egui::Response,
}

/// What the panel of a diff shows.
struct ShownDiff<'app> {
    /// The number of the marked commits.
    commits: usize,
    diff: &'app OpenDiff,
    /// The app can open a file in the IDE.
    has_ide: bool,
    history: Option<&'app FileHistory>,
    snap: &'app RepoSnapshot,
}

/// The branches that can get a new message for a commit.
struct Targets {
    commit: Oid,
    list: Vec<Target>,
    project: ProjectPath,
}

/// The item of a worktree, and the row of its last commit.
struct WorktreeItem<'snap> {
    item: &'snap Item,
    row: Option<RowIndex>,
}

/// The small button that stages or unstages the file of a row.
fn action_button(
    ui: &mut egui::Ui,
    action: Action,
) -> egui::Response {
    let button = icons::stage_button(action);
    return ui
        .add(egui::Button::new(button.icon).frame(false))
        .on_hover_text(button.hint);
}

/// The commits of the branches that a worktree has: its last commit and its first parents.
fn active_commits(snap: &RepoSnapshot) -> HashSet<Oid> {
    let mut found = HashSet::new();
    for head in snap.worktrees.iter().filter_map(|worktree| return worktree.head) {
        let mut next = snap.commit(head);
        while let Some(commit) = next.filter(|commit| return found.insert(commit.oid)) {
            next = commit.parents.first().and_then(|parent| return snap.commit(*parent));
        }
    }
    return found;
}

/// The list of the conflicts of an operation when it is empty.
fn all_resolved(ui: &mut egui::Ui) {
    ui.label(RichText::new("Conflicts (0)").strong());
    let green = theme::ink(ui.visuals(), theme::GREEN);
    ui.label(RichText::new("All resolved").color(green));
    ui.add_space(theme::MEDIUM);
}

/// Shows why the commits of the lines are missing.
fn blame_error(
    ui: &mut egui::Ui,
    diff: &OpenDiff,
) {
    match diff.blame.as_ref().map(|blame| return &blame.state) {
        None | Some(Loaded::Loading | Loaded::Ready(_)) => {}
        Some(Loaded::Error(error)) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                error.to_string(),
            );
        }
    }
}

/// The tooltip of the button of the authors.
const fn blame_hint(is_shown: bool) -> &'static str {
    if is_shown {
        return "Hide the commit of each line";
    }
    return "Show the commit of each line";
}

/// The text of the diff whose lines have a commit. None in a repository without a commit.
fn blame_order(
    snap: &RepoSnapshot,
    diff: &OpenDiff,
) -> Option<blame::Order> {
    let source = match &diff.change_set {
        ChangeSet::Commit(_) | ChangeSet::Commits(_) => blame::Source::Commit,
        ChangeSet::Staged(_) | ChangeSet::Worktree(_) => blame::Source::LastCommit,
        ChangeSet::Unstaged(worktree) => blame::Source::Index(blame::StagedFile {
            path: diff.file.path.clone(),
            worktree: worktree.clone(),
        }),
    };
    return history_start(snap, diff).map(|start| return blame::Order { source, start });
}

/// What the graph of a project calculated for the last load.
fn calculated<'app>(
    known: &'app mut HashMap<ProjectPath, Calculated>,
    snap: &RepoSnapshot,
) -> &'app mut Calculated {
    return known
        .entry(snap.path.clone())
        .or_insert_with(|| return Calculated::new(snap, row_masks(snap)));
}

fn change_label(
    visuals: &egui::Visuals,
    kind: ChangeKind,
) -> ChangeLabel {
    let (name, color) = match kind {
        ChangeKind::Added => (
            "Added",
            Color32::from_rgb(0x5c, 0xb8, 0x5c),
        ),
        ChangeKind::Conflicted { has_marks: false } => ("In conflict", theme::AMBER),
        ChangeKind::Conflicted { has_marks: true } => (
            "In conflict, with the marks of git",
            theme::AMBER,
        ),
        ChangeKind::Deleted => (
            "Deleted",
            Color32::from_rgb(0xe0, 0x5a, 0x5a),
        ),
        ChangeKind::Modified => (
            "Modified",
            Color32::from_rgb(0xd4, 0xa0, 0x3f),
        ),
        ChangeKind::Renamed => (
            "Renamed",
            Color32::from_rgb(0x4e, 0x9a, 0xf1),
        ),
    };
    return ChangeLabel {
        color: theme::readable(visuals, color),
        icon: icons::change_icon(kind),
        name,
    };
}

/// The first co-author, and a counter of the others. Their names are on the counter.
fn co_author_names(
    ui: &mut egui::Ui,
    first: &Person,
    others: &[Person],
) {
    let counter = format!("+{}", others.len());
    if others.is_empty() {
        person_name(ui, first);
        return;
    }
    // The counter stays visible after a long name
    ui.scope(|name| {
        name.set_max_width((name.available_width() - COUNTER_W).max(0.0));
        person_name(name, first);
    });
    let names: Vec<String> = others.iter().map(person_text).collect();
    ui.label(RichText::new(counter).weak()).on_hover_text(names.join("\n"));
}

const fn command_origin(command: &GitCommand) -> &'static str {
    if command.is_run() {
        return "run by git";
    }
    return "equivalent command: gitkree did it with libgit2";
}

/// The files of the commits with their change set, when the worker read them.
fn commit_file_list(commit: &CommitFiles) -> Vec<ListedFile> {
    return commit
        .state
        .ready()
        .into_iter()
        .flatten()
        .map(|file| {
            return ListedFile {
                change_set: commit.range.change_set(),
                file: file.clone(),
            };
        })
        .collect();
}

/// Shows the files of the commits, and gives the one that the user clicks.
fn commit_files(
    ui: &mut egui::Ui,
    commit: &CommitFiles,
    counts: &ShownCounts,
    open: Option<&ChangedFile>,
    reveals_open: bool,
) -> Option<ChangedFile> {
    let change_set = commit.range.change_set();
    return commit
        .state
        .show(ui, |list_ui, files| {
            let list = FileList {
                action: None,
                change_set: &change_set,
                counts: counts.of(&change_set),
                files,
                has_all: false,
                has_discard: false,
                max_height: f32::INFINITY,
                reveals_open,
                title: "Files",
            };
            let click = file_list(list_ui, &list, open).or_none()?;
            return opened(click);
        })
        .flatten();
}

/// The short id of a commit. A click copies the full id.
fn commit_id(
    ui: &mut egui::Ui,
    commit: &CommitRow,
) -> egui::Response {
    let full = commit.oid.to_string();
    let text = CopyText {
        action: "Click to copy the full id",
        hints: vec![Hint {
            note: None,
            text: full.clone(),
        }],
        shown: commit.short.as_str(),
    };
    return button::copy(ui, &text, || return full);
}

/// Where the commit of a worktree goes. `is_pushed` tells if a remote has the last commit.
fn commit_place<'snap>(
    snap: &'snap RepoSnapshot,
    folder: &WorktreePath,
    is_pushed: impl FnOnce(Oid) -> bool,
) -> Place<'snap> {
    let worktree = match snap.worktrees.iter().find(|worktree| return worktree.path == *folder) {
        None => return Place::default(),
        Some(worktree) => worktree,
    };
    let last = worktree.head.and_then(|oid| return snap.commit(oid)).map(|commit| {
        return Last {
            is_pushed: is_pushed(commit.oid),
            message: &commit.message,
            oid: commit.oid,
        };
    });
    return Place {
        branch: worktree.branch.as_ref(),
        has_staged: !worktree.changes.staged.is_empty(),
        last,
    };
}

/// What put the conflicts in the files of a worktree. None without an operation and without a conflict.
fn conflict_cause<'app>(
    visuals: &egui::Visuals,
    snap: &'app RepoSnapshot,
    stashing: &'app BTreeMap<WorktreePath, Stash>,
    folder: &WorktreePath,
) -> Option<Cause<'app>> {
    let worktree = worktree_of(snap, folder).or_none()?;
    match &worktree.progress {
        None if worktree.changes.conflicts().is_empty() => return None,
        None => return Some(stashing.get(folder).map_or(Cause::Unknown, Cause::Stash)),
        Some(progress) => {
            let color = worktree_item(snap, folder).map_or_else(
                || return visuals.weak_text_color(),
                |found| return sidebar::dot_color(visuals, snap, found.item.tip),
            );
            return Some(Cause::Operation(progress, color));
        }
    }
}

/// What the diffs show around the changes.
const fn context(shows_file: bool) -> Context {
    if shows_file {
        return Context::File;
    }
    return Context::Changes;
}

/// The tooltip of the button that shows all the file.
const fn context_hint(shows_file: bool) -> &'static str {
    if shows_file {
        return "Show only the lines near the changes";
    }
    return "Show all the lines of the file";
}

/// The commands on one line for a shell: nothing runs before the user presses Enter.
fn copied_commands(commands: &[GitCommand]) -> String {
    let lines: Vec<String> = commands.iter().map(|command| return command.full()).collect();
    return lines.join(" && ");
}

/// The time of a commit, then its day. Empty when the time is out of range.
fn date_text(seconds: i64) -> String {
    return Timestamp::from_second(seconds).map_or_default(|time| {
        return time
            .to_zoned_datetime(TimeZone::system())
            .strftime("%H:%M, %Y-%m-%d")
            .to_string();
    });
}

/// The description of a commit. The user changes its height with the line below it. A small space
/// makes it lower, but the height that the user chose stays for a larger space.
fn description(
    ui: &mut egui::Ui,
    commit: &CommitRow,
    query: Option<&Query>,
    chosen: &mut Option<f32>,
) {
    let space = ui.available_height();
    // In a low window, the files count more than the lowest height
    let low = (space - DESCRIPTION_REST_MIN_H).clamp(DESCRIPTION_ROW_H, DESCRIPTION_MIN_H);
    let max_height = (space - DESCRIPTION_REST_H).max(low);
    let height = description_height(*chosen, max_height);
    let line = ui.visuals().widgets.noninteractive.bg_stroke;
    let margin = Margin {
        left: 8,
        ..Margin::ZERO
    };
    let shown = Frame::new().inner_margin(margin).show(ui, |frame| {
        return egui::ScrollArea::vertical()
            .id_salt(commit.oid)
            .auto_shrink([false, true])
            .min_scrolled_height(height)
            .max_height(height)
            .show(frame, |area| {
                let font = egui::TextStyle::Body.resolve(area.style());
                let mut format = TextFormat::simple(font, area.visuals().text_color());
                format.line_height = Some(DESCRIPTION_ROW_H);
                let mut job = LayoutJob::default();
                Marker::new(area.visuals(), query).append(
                    &mut job,
                    &commit.description,
                    0.0,
                    &format,
                );
                return area.label(job);
            });
    });
    // The line on the left separates the description from the title
    let rect = shown.response.rect;
    let bar = Stroke::new(2.0, line.color);
    ui.painter().vline(rect.left() + 1.0, rect.y_range(), bar);
    let (shown_h, text_h) = (
        shown.inner.inner_rect.height(),
        shown.inner.content_size.y,
    );
    let size = egui::vec2(ui.available_width(), HANDLE_H);
    // A short description has nothing to hide: its line does not move
    if text_h <= DESCRIPTION_MIN_H {
        theme::separator(ui);
        return;
    }
    let (place, handle) = ui.allocate_exact_size(size, egui::Sense::drag());
    let handle = handle.on_hover_cursor(CursorIcon::ResizeVertical);
    let moved = handle.drag_delta().y;
    // The space after the text stays empty: the height that the user chose before stays
    if moved < 0.0 || (moved > 0.0 && shown_h < text_h) {
        *chosen = Some(description_height(
            Some(shown_h + moved),
            max_height,
        ));
    }
    let stroke = match (handle.dragged(), handle.hovered()) {
        (false, false) => line,
        (true, _) | (_, true) => ui.visuals().widgets.active.fg_stroke,
    };
    ui.painter().hline(
        place.x_range(),
        place.center().y,
        stroke,
    );
}

/// The height of the description: the one that the user chose, in the space.
fn description_height(
    chosen: Option<f32>,
    max_height: f32,
) -> f32 {
    return chosen.unwrap_or(DESCRIPTION_H).clamp(
        DESCRIPTION_MIN_H.min(max_height),
        max_height,
    );
}

/// A line of the details: its name, then its content. Gives the name.
fn detail(
    ui: &mut egui::Ui,
    name: &str,
    content: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    return ui
        .horizontal_top(|line| {
            let size = egui::vec2(DETAIL_W, line.spacing().interact_size.y);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            let label = line.allocate_ui_with_layout(size, layout, |cell| {
                cell.set_min_width(DETAIL_W);
                return cell.label(RichText::new(name).weak());
            });
            content(line);
            return label.inner;
        })
        .inner;
}

/// The name of the file, and the buttons of the diff at the right. In a narrow center, the buttons have their own
/// lines.
fn diff_bar(
    ui: &mut egui::Ui,
    shown: &ShownDiff<'_>,
    saved: &mut Persisted,
) -> DiffTools {
    let from_left = egui::Layout::left_to_right(egui::Align::Center);
    let from_right = egui::Layout::right_to_left(egui::Align::Center);
    let size = egui::vec2(ui.available_width(), theme::ROW_H);
    let has_history = shown.history.is_some();
    let has_ide = shown.has_ide && shown.diff.disk_file().is_some();
    let ide_button = |bar: &mut egui::Ui| {
        return has_ide.then(|| return button::icon(bar, icons::OPEN_IN_IDE, false));
    };
    if size.x < DIFF_TOOLS_W + DIFF_TITLE_MIN_W {
        // The line of the buttons is full: the one of the IDE goes with the name
        let ide = ui
            .allocate_ui_with_layout(size, from_right, |right| {
                let ide = ide_button(right);
                right.with_layout(from_left, |title| {
                    diff_title(title, shown);
                });
                return ide;
            })
            .inner;
        // A line that is too long moves the start of the diff under the left panel
        let click = ui
            .allocate_ui_with_layout(
                size,
                from_right.with_main_wrap(true),
                |right| {
                    return diff_tools(right, saved, has_history);
                },
            )
            .inner;
        return DiffTools { click, ide };
    }
    return ui
        .allocate_ui_with_layout(size, from_right, |right| {
            let click = diff_tools(right, saved, has_history);
            if has_ide {
                tool_line(right);
            }
            let ide = ide_button(right);
            right.add_space(theme::SMALL);
            // The path takes the space that is left
            right.with_layout(from_left, |title| {
                diff_title(title, shown);
            });
            return DiffTools { click, ide };
        })
        .inner;
}

/// Shows the diff of a file in the center, with the history of the file above it. The buttons change the
/// mode and the whitespace of the diffs in `saved`.
fn diff_panel(
    ui: &mut egui::Ui,
    shown: &ShownDiff<'_>,
    saved: &mut Persisted,
) -> Option<DiffClick> {
    let diff = shown.diff;
    let tools = diff_bar(ui, shown, saved);
    theme::separator(ui);
    let version = history_panel(ui, shown);
    blame_error(ui, diff);
    let look = DiffLook {
        blame: diff.blame.as_ref(),
        dims_moved: saved.dims_moved,
        kind: diff.file.kind,
        long_lines: saved.long_lines,
        mode: saved.diff_mode,
        snap: shown.snap,
        syntax: diff.syntax.as_ref(),
    };
    // Each file has its own scroll position
    let seen = diff.state.show(ui, |center, text| {
        return center
            .push_id(
                (&diff.change_set, &diff.file.path),
                |body| {
                    return text.show(body, &look);
                },
            )
            .inner;
    });
    let Seen { line, version: author } = seen.unwrap_or_default();
    // The tooltip comes after the diff: it has the line that the diff shows in this frame
    let opened = tools
        .ide
        .is_some_and(|button| return button.on_hover_text(ide_hint(line)).clicked());
    return tools
        .click
        .or_else(|| return opened.then_some(DiffClick::OpenInIde(line)))
        .or_else(|| return version.or(author).map(DiffClick::Version));
}

/// The name of the file of the diff, with the kind of its change.
fn diff_title(
    ui: &mut egui::Ui,
    shown: &ShownDiff<'_>,
) {
    let file = &shown.diff.file;
    let ChangeLabel { color, icon, name } = change_label(ui.visuals(), file.kind);
    ui.label(RichText::new(icon).color(color)).on_hover_text(name);
    if shown.commits > 1 {
        ui.label(RichText::new(commits_text(shown.commits)).weak());
    }
    ui.add(egui::Label::new(path_text(ui, file)).truncate());
}

/// The buttons of a diff, from the right: they have the same height, and a line between two groups.
fn diff_tools(
    ui: &mut egui::Ui,
    saved: &mut Persisted,
    has_history: bool,
) -> Option<DiffClick> {
    ui.spacing_mut().item_spacing.x = theme::TINY;
    let is_closed = button::icon(ui, icons::CLOSE, false)
        .on_hover_text("Close (Esc)")
        .clicked();
    tool_line(ui);
    let file = button::icon(ui, icons::FULL_FILE, saved.shows_file);
    if file.on_hover_text(context_hint(saved.shows_file)).clicked() {
        saved.shows_file = !saved.shows_file;
    }
    let moved = button::icon(ui, icons::MOVED_LINES, saved.dims_moved);
    if moved.on_hover_text(moved_hint(saved.dims_moved)).clicked() {
        saved.dims_moved = !saved.dims_moved;
    }
    let toggle = button::icon(
        ui,
        icons::WHITESPACE,
        saved.hides_whitespace,
    );
    if toggle.on_hover_text(whitespace_hint(saved.hides_whitespace)).clicked() {
        saved.hides_whitespace = !saved.hides_whitespace;
    }
    let wrap = button::icon(
        ui,
        icons::WRAP,
        saved.long_lines == LongLines::Wrapped,
    );
    if wrap.on_hover_text(wrap_hint(saved.long_lines)).clicked() {
        saved.long_lines = saved.long_lines.toggle();
    }
    tool_line(ui);
    for (mode, icon, hint) in [
        (
            DiffMode::Split,
            icons::SPLIT,
            "Split: the old text on the left",
        ),
        (
            DiffMode::Unified,
            icons::UNIFIED,
            "Unified: one column",
        ),
    ] {
        let button = button::icon(ui, icon, saved.diff_mode == mode);
        if button.on_hover_text(hint).clicked() {
            saved.diff_mode = mode;
        }
    }
    tool_line(ui);
    let history = button::icon(ui, icons::HISTORY, has_history);
    let is_history = history.on_hover_text(history_hint(has_history)).clicked();
    let has_blame = saved.blame == blame_column::Choice::Shown;
    let blame = button::icon(ui, icons::BLAME, has_blame);
    if blame.on_hover_text(blame_hint(has_blame)).clicked() {
        saved.blame = saved.blame.toggle();
    }
    return is_closed
        .then_some(DiffClick::Close)
        .or_else(|| return is_history.then_some(DiffClick::History));
}

/// The button at the end of a row that discards the changes of its file. It shows only under the pointer.
fn discard_button(
    ui: &egui::Ui,
    row: egui::Rect,
    path: &RepoFilePath,
) -> egui::Response {
    let rect = row.with_min_x(row.right() - theme::ROW_H);
    let response = Zone::click(())
        .interact(
            ui,
            rect,
            ui.scope_id().with(("discard", path)),
        )
        .hint("Discard the changes")
        .response;
    if !ui.rect_contains_pointer(row) {
        return response;
    }
    let visuals = ui.visuals();
    // A long path goes under the button
    ui.painter().rect_filled(
        rect,
        theme::RADIUS,
        visuals.widgets.hovered.weak_bg_fill,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icons::DISCARD,
        egui::TextStyle::Body.resolve(ui.style()),
        visuals.error_fg_color,
    );
    return response;
}

/// Keeps the place of the drop buttons under the items of the project, during a drag that has some.
fn drop_place(
    ui: &mut egui::Ui,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
) -> Option<egui::Rect> {
    let snap = state.and_then(Loaded::ready).or_none()?;
    let height = drop_zones::height(ui.ctx(), snap).or_none()?;
    return Some(sidebar::section(ui, |part| {
        let size = egui::vec2(part.available_width(), height);
        return part.allocate_exact_size(size, egui::Sense::hover()).0;
    }));
}

/// Tells why the list of the projects is empty.
fn empty_list(
    ui: &mut egui::Ui,
    text: &str,
) {
    Frame::new().inner_margin(theme::PANEL_MARGIN).show(ui, |empty| {
        empty.label(RichText::new(text).weak());
    });
}

/// What the center shows when no repository is ready.
fn empty_view(
    ui: &mut egui::Ui,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
) {
    ui.centered_and_justified(|center| match state {
        None | Some(Loaded::Ready(_)) => {
            return center.label(RichText::new(NO_PROJECT).weak());
        }
        Some(Loaded::Error(error)) => {
            return center.colored_label(
                center.visuals().error_fg_color,
                error.to_string(),
            );
        }
        Some(Loaded::Loading) => return center.spinner(),
    });
}

/// Shows the button that fetches the remotes, and tells if the user clicks it.
fn fetch_button(
    ui: &mut egui::Ui,
    is_fetching: bool,
) -> bool {
    let fetch = WorkButton {
        // The color of the name, on the same background
        color: ui.visuals().selection.stroke.color,
        height: theme::TITLE_H,
        icon: icons::FETCH,
        is_busy: is_fetching,
        text: "fetch",
    };
    return fetch.show(ui).on_hover_text("git fetch --all --prune").clicked();
}

/// Shows the files of a change set, and gives the one that the user clicks. Only the visible rows are
/// drawn: a commit can change thousands of files.
fn file_list(
    ui: &mut egui::Ui,
    list: &FileList<'_>,
    open: Option<&ChangedFile>,
) -> Option<ListClick> {
    let files = list.files;
    let mut clicked = None;
    ui.horizontal(|line| {
        line.label(
            RichText::new(format!(
                "{} ({})",
                list.title,
                files.len()
            ))
            .strong(),
        );
        match list.counts.map(|counts| return counts.total(files)) {
            None => {}
            Some(total) => {
                let text = line_counts::lines_job(line.visuals(), total);
                line.add(egui::Label::new(text).selectable(false));
            }
        }
        let right = egui::Layout::right_to_left(egui::Align::Center);
        line.with_layout(right, |end| {
            let all = list.action.filter(|_| return list.has_all).map(|action| {
                return end.add(button::normal(icons::stage_all(action)));
            });
            if all.is_some_and(|response| return response.clicked()) {
                clicked = Some(ListClick::Stage(Files::All));
            }
            // On the left of "stage all": the same files, and the buttons of their rows do the same
            let discard = list
                .has_discard
                .then(|| return end.add(button::normal(icons::DISCARD_ALL)));
            if discard.is_some_and(|response| return response.clicked()) {
                clicked = Some(ListClick::Discard(Files::All));
            }
        });
    });
    // A file can be in the two lists of a worktree: its rows need their own id in each one
    ui.push_id((list.change_set, list.title), |block| {
        block.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::both()
            .id_salt("files")
            .auto_shrink([false, false])
            .max_height(list.max_height)
            .show_rows(
                block,
                theme::ROW_H,
                files.len(),
                |rows, range| {
                    let position = open.filter(|_| return list.reveals_open).and_then(|shown| {
                        return files.iter().position(|file| return file == shown);
                    });
                    match position {
                        None => {}
                        Some(row) => graph_view::reveal_row(rows, range.start, row, theme::ROW_H),
                    }
                    for file in files.get(range).unwrap_or_default() {
                        let shown = file_row(rows, file, open == Some(file), list);
                        if shown.acted {
                            clicked = Some(ListClick::Stage(Files::One(
                                file.clone(),
                            )));
                        }
                        if shown.discarded {
                            clicked = Some(ListClick::Discard(Files::One(
                                file.clone(),
                            )));
                        }
                        if shown.row.clicked() {
                            clicked = Some(ListClick::Open(file.clone()));
                        }
                    }
                },
            );
    });
    return clicked;
}

/// Draws one row of the file list, with its buttons. Its height must be
/// [`theme::ROW_H`]: the list calculates the visible rows with it.
fn file_row(
    ui: &mut egui::Ui,
    file: &ChangedFile,
    is_open: bool,
    list: &FileList<'_>,
) -> RowResponse {
    let ChangeLabel { color, icon, name } = change_label(ui.visuals(), file.kind);
    ui.spacing_mut().interact_size.y = theme::ROW_H;
    let background = ui.painter().add(egui::Shape::Noop);
    let count = list
        .counts
        .and_then(|counts| return counts.of(file))
        .and_then(|found| return line_counts::file_text(ui, found));
    let mut button = None;
    let row = ui
        .horizontal(|line| {
            button = list.action.map(|act| return action_button(line, act));
            if button.is_none() {
                line.add_space(theme::SMALL);
            }
            // A text that can be selected takes the clicks of the row
            for text in [
                RichText::new(icon).color(color),
                RichText::new(file_text(file)),
            ] {
                line.add(egui::Label::new(text).extend().selectable(false));
            }
            // With a scroll to the end, the path is not under the numbers
            let count_w = count.as_ref().map_or(0.0, |text| {
                return text.size().x + theme::SMALL;
            });
            line.add_space(count_w);
        })
        .response;
    let right = row.rect.right().max(ui.clip_rect().right());
    match file.kind {
        ChangeKind::Added
        | ChangeKind::Conflicted { has_marks: false }
        | ChangeKind::Deleted
        | ChangeKind::Modified
        | ChangeKind::Renamed => {}
        ChangeKind::Conflicted { has_marks: true } => marks_left(ui, row.rect, color),
    }
    // The row starts after the button: the later widget takes the click
    let left = button.as_ref().map_or_else(
        || return row.rect.left(),
        |shown| return shown.rect.right(),
    );
    let rect = row.rect.with_max_x(right).with_min_x(left);
    let response = Zone::click(())
        .interact(ui, rect, ui.scope_id().with(&file.path))
        .hint(name)
        .response;
    let discard = list.has_discard.then(|| {
        return discard_button(
            ui,
            rect.with_max_x(ui.clip_rect().right()),
            &file.path,
        );
    });
    let is_discard = discard.as_ref().is_some_and(egui::Response::hovered);
    let visuals = ui.visuals();
    let tint = match (
        is_open,
        response.hovered() || is_discard,
    ) {
        (true, _) => visuals.selection.bg_fill.gamma_multiply(0.5),
        (false, true) => visuals.widgets.hovered.weak_bg_fill,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().set(
        background,
        egui::Shape::rect_filled(rect, theme::RADIUS, tint),
    );
    match count {
        None => {}
        Some(text) => {
            let has_button = discard.is_some() && ui.rect_contains_pointer(rect);
            let button_w = theme::ROW_H * f32::from(u8::from(has_button));
            let end = theme::SMALL + button_w;
            row_count(ui, rect.y_range(), end, text, tint);
        }
    }
    return RowResponse {
        acted: button.is_some_and(|shown| return shown.clicked()),
        discarded: discard.is_some_and(|shown| return shown.clicked()),
        row: response,
    };
}

/// The path of a file, with the old one before it when the file has a new name.
fn file_text(file: &ChangedFile) -> String {
    let path = &file.path;
    return file.old_path.as_ref().map_or_else(
        || return path.to_string(),
        |old_path| return format!("{old_path} → {path}"),
    );
}

/// Draws the folder of the project as a link, and gives what the user asks: a click opens the folder
/// in the file manager, and the menu of a right-click copies its path.
fn folder_link(
    ui: &mut egui::Ui,
    project: &ProjectPath,
) -> Option<FolderAction> {
    let folder = project.to_string();
    let link = Link {
        color: ui.visuals().weak_text_color(),
        font: egui::TextStyle::Body.resolve(ui.style()),
        icon: "",
        is_wrapped: false,
        text: &folder,
    };
    // The path can be cut: the tooltip has all of it
    let response = link.show(ui).on_hover_text(format!(
        "{folder}\nOpen the folder. Right-click to copy its path."
    ));
    let mut action = response.clicked().then_some(FolderAction::Open);
    response.context_menu(|menu| {
        theme::menu_rows(menu);
        if menu.button("Copy path").clicked() {
            action = Some(FolderAction::Copy);
            menu.close();
        }
    });
    return action;
}

/// The text on the left of the footer: the name of the project, the branch of its main worktree
/// and the number of its commits.
fn footer_text(snap: &RepoSnapshot) -> String {
    let branch = snap
        .worktrees
        .first()
        .and_then(git::WorktreeInfo::head_text)
        .unwrap_or("no commit");
    let count = snap.commits.len();
    let text = format!(
        "{}   ·   {branch}   ·   {count} commits",
        snap.name
    );
    if snap.truncated {
        return format!("{text} (limited)");
    }
    return text;
}

/// Tells if the snapshot still has these changes.
fn has_changes(
    snap: &RepoSnapshot,
    change_set: &ChangeSet,
) -> bool {
    match change_set {
        ChangeSet::Commit(oid) => {
            return snap.index.contains_key(oid) || stash_of(snap, *oid).is_some();
        }
        ChangeSet::Commits(range) => {
            return [range.newest, range.oldest]
                .iter()
                .all(|oid| return snap.index.contains_key(oid));
        }
        ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder) => {
            let worktree = worktree_of(snap, folder);
            return worktree.is_some_and(|found| {
                let changes = &found.changes;
                return match change_set {
                    ChangeSet::Commit(_) | ChangeSet::Commits(_) | ChangeSet::Worktree(_) => found.has_row(),
                    ChangeSet::Staged(_) | ChangeSet::Unstaged(_) => !changes.of(change_set).is_empty(),
                };
            });
        }
    }
}

/// The tooltip of the button of the history.
const fn history_hint(is_open: bool) -> &'static str {
    if is_open {
        return "Hide the commits that change this file";
    }
    return "Show the commits that change this file";
}

/// Shows the history of the file when it is open, and gives the version that the user clicks.
fn history_panel(
    ui: &mut egui::Ui,
    shown: &ShownDiff<'_>,
) -> Option<Version> {
    let history = shown.history.or_none()?;
    let version = history.show(ui, shown.snap, &shown.diff.change_set);
    theme::separator(ui);
    return version;
}

/// Where the history of the file of a diff starts: the commit of the diff, or the last one of the worktree. None in
/// a repository without a commit.
fn history_start(
    snap: &RepoSnapshot,
    diff: &OpenDiff,
) -> Option<HistoryStart> {
    let path = &diff.file.path;
    match &diff.change_set {
        ChangeSet::Commit(commit) => {
            return Some(HistoryStart {
                commit: *commit,
                path: path.clone(),
            });
        }
        ChangeSet::Commits(range) => {
            return Some(HistoryStart {
                commit: range.newest,
                path: path.clone(),
            });
        }
        ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder) => {
            let worktree = worktree_of(snap, folder).or_none()?;
            let commit = worktree.head.or_none()?;
            // The last commit does not have the new name. A file with a staged new name can also have other changes
            let old = iter::once(&diff.file)
                .chain(&worktree.changes.staged)
                .filter(|file| return file.path == diff.file.path)
                .find_map(|file| return file.old_path.as_ref());
            return Some(HistoryStart {
                commit,
                path: old.unwrap_or(path).clone(),
            });
        }
    }
}

/// What the button of the IDE does.
fn ide_hint(line: Option<LineNumber>) -> String {
    let open = format!("Open in {}", ide::NAME);
    return line.map_or_else(
        || return open.clone(),
        |number| return format!("{open}, line {number}"),
    );
}

/// Tells if the user closes the diff or the search with the keyboard. Call it before the panels: with an open menu,
/// `Esc` closes only the menu.
fn is_escaped(ctx: &egui::Context) -> bool {
    return !egui::Popup::is_any_open(ctx) && ctx.input(|input| return input.key_pressed(egui::Key::Escape));
}

/// Draws the last `git` command of the project from the right, and tells if the user copies it. The full command is
/// in the tooltip.
fn last_command(
    ui: &mut egui::Ui,
    commands: &[GitCommand],
) -> bool {
    let last = match commands.last() {
        None => return false,
        Some(last) => last,
    };
    let mut shown = last.short();
    let others = commands.len().saturating_sub(1);
    if others > 0 {
        shown = format!("{shown}  +{others}");
    }
    let text = CopyText {
        action: "Click to copy the full command",
        hints: commands
            .iter()
            .map(|command| {
                return Hint {
                    note: Some(command_origin(command)),
                    text: command.full(),
                };
            })
            .collect(),
        shown: &shown,
    };
    return button::copy(ui, &text, || {
        return copied_commands(commands);
    })
    .clicked();
}

/// The most height of a list of a worktree, from the space that is left: a list with another one under it takes half of
/// the space at most.
fn list_height(
    ui: &egui::Ui,
    files: usize,
    is_last: bool,
) -> f32 {
    let space = ui.available_height().max(0.0);
    let title_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y * 2.0;
    if is_last {
        return (space - title_h).max(theme::ROW_H);
    }
    let rows_h = f32::from(u16::try_from(files).unwrap_or(u16::MAX)) * theme::ROW_H;
    // A long path adds a horizontal bar, which takes its own height
    let bar_h = ui.spacing().scroll.allocated_width();
    return (rows_h + bar_h).min((space / 2.0 - title_h).max(theme::ROW_H));
}

/// The ids and the summaries of the marked commits, on some lines at most: a longer list scrolls.
fn marked_titles(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    marked: &[Oid],
) {
    ui.scope(|block| {
        block.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("marked")
            .auto_shrink([false, true])
            .max_height(MARKED_ROWS * theme::ROW_H)
            .show_rows(
                block,
                theme::ROW_H,
                marked.len(),
                |rows, range| {
                    rows.spacing_mut().interact_size.y = theme::ROW_H;
                    for commit in marked
                        .get(range)
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|oid| return snap.commit(*oid))
                    {
                        rows.horizontal(|line| {
                            line.label(RichText::new(commit.short.as_str()).monospace().weak());
                            line.add(egui::Label::new(&commit.summary).truncate());
                        });
                    }
                },
            );
    });
}

/// Tells, on the right of the row, that the file still has the marks of a conflict. A long path moves it.
fn marks_left(
    ui: &egui::Ui,
    row: egui::Rect,
    color: Color32,
) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text = ui.painter().layout_no_wrap("marks left".to_owned(), font, color);
    let end = ui.clip_rect().right() - theme::SMALL - text.size().x;
    let left = end.max(row.right() + theme::MEDIUM);
    let top = row.center().y - text.size().y / 2.0;
    ui.painter().galley(egui::pos2(left, top), text, color);
}

/// The tooltip of the button of the moved lines.
const fn moved_hint(dims: bool) -> &'static str {
    if dims {
        return "Show the moved lines in green and red";
    }
    return "Show the moved lines in gray";
}

/// Gives the move that a key asks, and takes the key. A text field or an open menu keeps the keys.
fn navigation_key(ctx: &egui::Context) -> Option<Navigation> {
    let has_modifier = ctx.input(|input| return !input.modifiers.is_none());
    if has_modifier || egui::Popup::is_any_open(ctx) || ctx.egui_wants_keyboard_input() {
        return None;
    }
    let keys = [
        (
            egui::Key::ArrowDown,
            Navigation::Row(Step::Forward),
        ),
        (
            egui::Key::ArrowLeft,
            Navigation::File(Step::Back),
        ),
        (
            egui::Key::ArrowRight,
            Navigation::File(Step::Forward),
        ),
        (
            egui::Key::ArrowUp,
            Navigation::Row(Step::Back),
        ),
        (egui::Key::Enter, Navigation::Toggle),
    ];
    return ctx.input_mut(|input| {
        return keys
            .into_iter()
            .find(|(key, _)| return input.consume_key(egui::Modifiers::NONE, *key))
            .map(|(_, navigation)| return navigation);
    });
}

/// The position of the file before or after the `current` file. Without a current file, the first
/// step forward gives the first file. The list does not go round.
fn neighbor_file(
    files: &[ListedFile],
    current: Option<&ListedFile>,
    step: Step,
) -> Option<usize> {
    let position = current.and_then(|file| return files.iter().position(|found| return found == file));
    match (position, step) {
        (None, Step::Back) => return None,
        (None, Step::Forward) => return (!files.is_empty()).then_some(0),
        (Some(at), Step::Back) => return at.checked_sub(1),
        (Some(at), Step::Forward) => {
            return Some(at.saturating_add(1)).filter(|next| return *next < files.len());
        }
    }
}

/// The row before or after the selection. Without a selection, a step gives the first row. The rows do not go round.
fn next_row(
    snap: &RepoSnapshot,
    selected: Option<&ChangeSet>,
    step: Step,
) -> Option<NextRow> {
    let current = selected.and_then(|change_set| return row_of(snap, change_set));
    let row = match (current, step) {
        (None, _) => 0,
        (Some(at), Step::Back) => at.get().checked_sub(1).or_none()?,
        (Some(at), Step::Forward) => at.get().saturating_add(1),
    };
    let change_set = match row.checked_sub(snap.uncommitted.len()) {
        None => snap
            .uncommitted
            .get(row)
            .and_then(|uncommitted| return snap.worktrees.get(uncommitted.worktree.get()))
            .map(|worktree| return ChangeSet::Worktree(worktree.path.clone())),
        Some(position) => snap
            .commits
            .get(position)
            .map(|commit| return ChangeSet::Commit(commit.oid)),
    };
    return change_set.map(|found| {
        return NextRow {
            change_set: found,
            row: RowIndex::new(row),
        };
    });
}

/// Opens a folder or a page in the program that the system has for it, without waiting for it. Gives the
/// report of an error.
fn open_outside<T>(
    target: T,
    kind: &str,
) -> Option<Report>
where
    T: AsRef<OsStr>,
{
    match open::that_detached(&target) {
        Err(error) => {
            let text = format!("Cannot open the {kind}: {error}");
            console::error(&format!(
                "{text} ({})",
                target.as_ref().display()
            ));
            return Some(Report::failed(text));
        }
        Ok(()) => return None,
    }
}

/// The file of a click that opens a diff. The files of a commit have no other click.
fn opened(click: ListClick) -> Option<ChangedFile> {
    match click {
        ListClick::Discard(_) | ListClick::Stage(_) => return None,
        ListClick::Open(file) => return Some(file),
    }
}

/// The tooltip of a parent: the first parent of a merge is the branch that it goes on.
fn parent_hint(
    rank: usize,
    count: usize,
) -> String {
    match (count, rank) {
        (0 | 1, _) => return "Parent".to_owned(),
        (_, 0) => return "First parent".to_owned(),
        (_, _) => return format!("Parent {}", rank.saturating_add(1)),
    }
}

/// The path of a file: its name stands out from its folder.
fn path_text(
    ui: &egui::Ui,
    file: &ChangedFile,
) -> LayoutJob {
    let text = file_text(file);
    let name_at = text.rfind('/').map_or(0, |slash| {
        return slash.saturating_add(1);
    });
    let (folder, name) = text.split_at_checked(name_at).unwrap_or(("", &text));
    let mut job = LayoutJob::default();
    let visuals = ui.visuals();
    for (part, color) in [
        (folder, visuals.weak_text_color()),
        (name, visuals.strong_text_color()),
    ] {
        let format = TextFormat::simple(
            egui::TextStyle::Body.resolve(ui.style()),
            color,
        );
        job.append(part, 0.0, format);
    }
    return job;
}

/// The name of a person on the left, and the date on the right.
fn person_and_date(
    ui: &mut egui::Ui,
    person: &Person,
    seconds: i64,
) {
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let size = egui::vec2(
        ui.available_width(),
        ui.spacing().interact_size.y,
    );
    ui.allocate_ui_with_layout(size, layout, |right| {
        right.label(RichText::new(date_text(seconds)).weak());
        let left = egui::Layout::left_to_right(egui::Align::Center);
        right.with_layout(left, |name| person_name(name, person));
    });
}

/// The name of a person. Its email is on the name.
fn person_name(
    ui: &mut egui::Ui,
    person: &Person,
) {
    ui.add(egui::Label::new(&person.name).truncate())
        .on_hover_text(person_text(person));
}

/// The name and the email of a person. A co-author can have no email.
fn person_text(person: &Person) -> String {
    if person.email.is_empty() {
        return person.name.clone();
    }
    return format!("{} <{}>", person.name, person.email);
}

/// Shows the items of a project, its error or its load, and gives what the user asks for.
fn project_body(
    ui: &mut egui::Ui,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
    pulls: Option<&PullRequests>,
) -> Option<ProjectAction> {
    match state {
        None | Some(Loaded::Loading) => {
            sidebar::section(ui, |part| {
                part.horizontal(|line| {
                    button::spinner(line);
                    line.label("Loading…");
                });
            });
            return None;
        }
        Some(Loaded::Error(error)) => {
            return sidebar::section(ui, |part| {
                part.colored_label(
                    part.visuals().error_fg_color,
                    error.to_string(),
                );
                return part
                    .add(button::normal("Retry"))
                    .clicked()
                    .then(|| return ProjectAction::Retry);
            });
        }
        Some(Loaded::Ready(snap)) => {
            return sidebar::project_items(ui, snap, pulls);
        }
    }
}

/// Shows the buttons of a project. "hide" shows under the pointer. The open project also has "fetch" with a remote, and
/// "add origin" without an `origin`.
fn project_buttons(
    line: &mut egui::Ui,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
    is_active: bool,
    is_fetching: bool,
    is_pointed: bool,
) -> Option<ProjectAction> {
    let remotes = state
        .filter(|_| return is_active)
        .and_then(Loaded::ready)
        .map(|snap| return &snap.settings.remotes);
    let has_remote = remotes.is_some_and(|names| return !names.is_empty());
    let fetch = (has_remote && fetch_button(line, is_fetching)).then(|| return ProjectAction::Fetch);
    let has_no_origin = remotes.is_some_and(|names| {
        return !names.iter().any(RemoteName::is_origin);
    });
    let add = (has_no_origin
        && button::word(
            line,
            "add origin",
            "Give the URL of origin",
        ))
    .then(|| {
        let topic = Topic::Setting(Field::Origin);
        return ProjectAction::Open(topic);
    });
    let hint = "Hide the project: \"show\", at the end of the list, brings it back";
    let hide = (is_pointed && button::word(line, "hide", hint)).then(|| return ProjectAction::Hide);
    return fetch.or(add).or(hide);
}

/// Shows the open project on one background: its title, then its items.
fn project_card(
    ui: &mut egui::Ui,
    project: &ProjectPath,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
    pulls: Option<&PullRequests>,
    is_fetching: bool,
    query: Option<&Query>,
) -> ProjectCard {
    let shown = Frame::new().fill(ui.visuals().window_fill).show(ui, |card| {
        card.spacing_mut().item_spacing.y = 0.0;
        let title = project_title(
            card,
            project,
            state,
            true,
            is_fetching,
            query,
        );
        return ProjectCard {
            action: project_body(card, state, pulls).or(title),
            drop_place: drop_place(card, state),
        };
    });
    // No line on the sides: the card touches them
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let rect = shown.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        stroke,
    );
    return shown.inner;
}

/// Shows the name of a project over the available width, and gives what the user asks for. A click opens
/// the project, and closes the others.
fn project_header(
    ui: &mut egui::Ui,
    project: &ProjectPath,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
    is_active: bool,
    query: Option<&Query>,
) -> Option<ProjectAction> {
    let title = projects::name(project, state);
    // The same look when it is open: only the frame changes
    let color = title_color(ui.visuals(), state);
    let font = theme::strong_font(ui.style());
    let format = TextFormat::simple(font.clone(), color);
    let text = Marker::new(ui.visuals(), query).job(&title, &format);
    // The empty text on the right puts the name on the left
    // No line around it in a theme with more contrast: the title touches the sides
    let button = egui::Button::selectable(is_active, text)
        .corner_radius(0)
        .right_text("")
        .stroke(Stroke::NONE)
        .truncate();
    // An open project has nothing to open: only the drag stays. A part of the list has no order to change
    let zone = Zone {
        click: (!is_active).then_some(ProjectAction::Activate),
        is_movable: query.is_none(),
    };
    let size = egui::vec2(ui.available_width(), theme::TITLE_H);
    let id = ui.scope_id().with(("name", project));
    ui.spacing_mut().button_padding.x = sidebar::TITLE_LEFT;
    let touched = zone.button(ui, size, id, button);
    let rect = touched.response.rect;
    let letters = sidebar::letters_middle(ui, font, rect.center().y);
    touched.show_grip(
        ui,
        egui::pos2(
            rect.left() + sidebar::TITLE_LEFT,
            letters,
        ),
    );
    project_order::start(&touched, &title, project);
    return touched.hint(project.to_string()).action;
}

/// Shows the line of a project: its name, and its buttons. During its drag, a word takes their
/// place.
fn project_title(
    ui: &mut egui::Ui,
    project: &ProjectPath,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
    is_active: bool,
    is_fetching: bool,
    query: Option<&Query>,
) -> Option<ProjectAction> {
    let size = egui::vec2(ui.available_width(), theme::TITLE_H);
    let rect = egui::Rect::from_min_size(ui.cursor().min, size);
    // During a drag, a title is only a place for the drop
    let is_pointed = ui.rect_contains_pointer(rect) && !egui::DragAndDrop::has_any_payload(ui.ctx());
    ui.painter().rect_filled(
        rect,
        0,
        title_fill(ui.visuals(), is_active, is_pointed),
    );
    // From the right: the name takes the width that the buttons leave
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let action = ui
        .allocate_ui_with_layout(size, layout, |line| {
            if project_order::is_dragged(line.ctx(), project) {
                let word_w = sidebar::dragged_word(line, rect);
                line.add_space(word_w);
                return project_header(line, project, state, is_active, query);
            }
            let button = project_buttons(
                line,
                state,
                is_active,
                is_fetching,
                is_pointed,
            );
            return project_header(line, project, state, is_active, query).or(button);
        })
        .inner;
    // Two closed projects have the same background
    let gap = Stroke::new(1.0, ui.visuals().panel_fill);
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, gap);
    return action;
}

/// Draws the numbers of a file, `end` before the right side of the list. A long path goes under them.
fn row_count(
    ui: &egui::Ui,
    row: Rangef,
    end: f32,
    text: Arc<Galley>,
    tint: Color32,
) {
    let right = ui.clip_rect().right() - end;
    // The path does not show again between the numbers and the side, or the button
    let columns = Rangef::new(
        right - text.size().x - theme::SMALL,
        right + theme::SMALL,
    );
    let rect = egui::Rect::from_x_y_ranges(columns, row);
    for color in [ui.visuals().panel_fill, tint] {
        ui.painter().rect_filled(rect, 0.0, color);
    }
    let top = rect.center().y - text.size().y / 2.0;
    let start = egui::pos2(rect.left() + theme::SMALL, top);
    ui.painter().galley(start, text, Color32::PLACEHOLDER);
}

/// For each row, the mask of the color of its branch, and the mark of a branch that a worktree has. The
/// uncommitted changes have none.
fn row_masks(snap: &RepoSnapshot) -> Vec<u64> {
    let active = active_commits(snap);
    let commits = snap.commits.iter().map(|commit| {
        let color = snap.color(commit).map_or(0, |found| {
            return git::mask_bit(found.get());
        });
        if active.contains(&commit.oid) {
            return color | ACTIVE;
        }
        return color;
    });
    return iter::repeat_n(0, snap.uncommitted.len()).chain(commits).collect();
}

/// The row of the graph of a selection.
fn row_of(
    snap: &RepoSnapshot,
    change_set: &ChangeSet,
) -> Option<RowIndex> {
    match change_set {
        ChangeSet::Commit(oid) => return snap.graph_row(*oid),
        ChangeSet::Commits(range) => return snap.graph_row(range.newest),
        ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder) => {
            return snap
                .uncommitted
                .iter()
                .position(|uncommitted| {
                    return snap
                        .worktrees
                        .get(uncommitted.worktree.get())
                        .is_some_and(|worktree| return worktree.path == *folder);
                })
                .map(RowIndex::new);
        }
    }
}

/// Tells if the details of the selection show the file list of a diff: a diff of a staged or an
/// unstaged file belongs to the changes of its worktree.
fn shows_diff(
    selected: Option<&ChangeSet>,
    change_set: &ChangeSet,
) -> bool {
    match (selected, change_set) {
        (Some(ChangeSet::Worktree(folder)), ChangeSet::Staged(_) | ChangeSet::Unstaged(_)) => {
            return change_set.worktree() == Some(folder);
        }
        (None, _) => return false,
        (Some(shown), _) => return shown == change_set,
    }
}

/// The stash that a commit id is. The graph does not show the stashes.
fn stash_of(
    snap: &RepoSnapshot,
    oid: Oid,
) -> Option<&Stash> {
    return snap.stashes.iter().find(|stash| return stash.oid == oid);
}

/// The color of the name of a project.
fn title_color(
    visuals: &egui::Visuals,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
) -> Color32 {
    // The error itself shows only when the project is open
    if state.is_some_and(Loaded::is_error) {
        return visuals.error_fg_color;
    }
    return visuals.strong_text_color();
}

/// The background of the title of a project, also under its buttons.
const fn title_fill(
    visuals: &egui::Visuals,
    is_active: bool,
    is_pointed: bool,
) -> Color32 {
    if is_active {
        return visuals.selection.bg_fill;
    }
    if is_pointed {
        return visuals.widgets.hovered.weak_bg_fill;
    }
    return theme::band(visuals);
}

/// The line between two groups of tool buttons.
fn tool_line(ui: &mut egui::Ui) {
    ui.add(egui::Separator::default().vertical().shrink(theme::SMALL));
}

/// The rows of the worktrees with changes, with the name of their items and the color of their last
/// commit. `gray` is the color of the main branch.
fn uncommitted_rows<'snap>(
    snap: &'snap RepoSnapshot,
    visuals: &egui::Visuals,
) -> Vec<graph_view::UncommittedRow<'snap>> {
    return snap
        .uncommitted
        .iter()
        .filter_map(|uncommitted| {
            let worktree = snap.worktrees.get(uncommitted.worktree.get()).or_none()?;
            let item = snap
                .items
                .iter()
                .find(|item| return item.worktree == Some(uncommitted.worktree))
                .or_none()?;
            return Some(graph_view::UncommittedRow {
                color: sidebar::tip_color(visuals, snap, item.tip).unwrap_or_else(|| return visuals.weak_text_color()),
                count: worktree.changes.count(),
                folder: &worktree.path,
                line_end: uncommitted.line_end,
                name: &item.name,
                progress: worktree.progress.as_ref(),
            });
        })
        .collect();
}

/// How the diffs show a file: the choice of the user.
const fn view(saved: &Persisted) -> View {
    return View {
        context: context(saved.shows_file),
        whitespace: whitespace(saved.hides_whitespace),
    };
}

/// What the diffs do with the whitespace.
const fn whitespace(hides: bool) -> Whitespace {
    if hides {
        return Whitespace::Hidden;
    }
    return Whitespace::Shown;
}

/// The tooltip of the whitespace button.
const fn whitespace_hint(hides: bool) -> &'static str {
    if hides {
        return "Show the whitespace changes and the blank lines";
    }
    return "Hide the whitespace changes and the blank lines";
}

/// The files of a worktree that are not committed.
fn worktree_changes<'snap>(
    snap: &'snap RepoSnapshot,
    folder: &WorktreePath,
) -> Option<&'snap WorktreeStatus> {
    return worktree_of(snap, folder).map(|worktree| return &worktree.changes);
}

fn worktree_item<'snap>(
    snap: &'snap RepoSnapshot,
    folder: &WorktreePath,
) -> Option<WorktreeItem<'snap>> {
    let position = snap
        .worktrees
        .iter()
        .position(|worktree| return worktree.path == *folder)
        .map(WorktreeIndex::new)
        .or_none()?;
    let item = snap
        .items
        .iter()
        .find(|item| return item.worktree == Some(position))
        .or_none()?;
    return Some(WorktreeItem {
        item,
        row: snap.graph_row(item.tip),
    });
}

/// The names of the worktrees whose HEAD contains the commit.
fn worktree_names(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    commit: &CommitRow,
) {
    for (position, worktree) in snap.worktrees.iter().enumerate() {
        if commit.wt_mask & git::mask_bit(position) != 0 {
            let color = snap
                .items
                .iter()
                .find(|item| return item.worktree == Some(WorktreeIndex::new(position)))
                .and_then(|item| return sidebar::tip_color(ui.visuals(), snap, item.tip))
                .unwrap_or_else(|| return ui.visuals().text_color());
            ui.label(RichText::new(worktree.name.as_str()).color(color))
                .on_hover_text(worktree.path.to_string());
        }
    }
}

fn worktree_of<'snap>(
    snap: &'snap RepoSnapshot,
    folder: &WorktreePath,
) -> Option<&'snap WorktreeInfo> {
    return snap.worktrees.iter().find(|worktree| return worktree.path == *folder);
}

/// The tooltip of the button of the long lines.
const fn wrap_hint(lines: LongLines) -> &'static str {
    match lines {
        LongLines::Scrolled => return "Wrap the long lines",
        LongLines::Wrapped => return "Show each line on one line",
    }
}

#[cfg(test)]
mod tests {
    use gitkree_core::names::WorktreeName;
    use gitkree_core::paths::GitFolder;
    use gitkree_core::paths::RepoFilePath;
    use gitkree_core::positions::ColorIndex;
    use gitkree_core::positions::CommitIndex;
    use gitkree_core::positions::ItemIndex;
    use gitkree_core::positions::RowIndex;
    use gitkree_core::positions::WorktreeIndex;
    use std::fs;
    use std::io;
    use std::path::Path;
    use std::path::PathBuf;
    use std::thread;
    use std::time::Instant;

    use eframe::App as _;
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use crate::graph_view::branch_color;
    use gitkree_core::fetch;
    use gitkree_core::git::Divergence;
    use gitkree_core::git::ItemKind;
    use gitkree_core::git::LoadError;
    use gitkree_core::git::RefKind;
    use gitkree_core::git::RefLabel;
    use gitkree_core::git::Uncommitted;
    use gitkree_core::git::WorktreeInfo;
    use gitkree_core::git_command;
    use gitkree_core::graph;
    use gitkree_core::line_counts::FileCount;
    use gitkree_core::line_counts::LineCount;
    use gitkree_core::people::Person;
    use gitkree_core::reset::Order;
    use gitkree_core::settings::Settings;
    use gitkree_core::undo;

    use std::slice;

    use gitkree_core::resolve::Operation;
    use gitkree_core::resolve::Progress;

    use super::*;
    use gitkree_core::file_diff::Line;
    use gitkree_core::file_diff::LineKind;
    use gitkree_core::file_diff::TextDiff;
    use gitkree_core::pull_request::GitHubRepository;

    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::item_key;
    use crate::commit_menu::tests::oid;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::stash;
    use crate::history_limit::HistoryLimit;
    use crate::screen::Screen;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::paint;
    use crate::screen::show;

    /// The project of [`shop_app`].
    const SHOP: &str = "/wt/shop";

    /// The value of one key, as the file of eframe has it.
    #[derive(Default)]
    struct SavedText(Option<String>);

    impl eframe::Storage for SavedText {
        fn flush(&mut self) {}

        fn get_string(
            &self,
            _: &str,
        ) -> Option<String> {
            return self.0.clone();
        }

        fn remove_string(
            &mut self,
            _: &str,
        ) {
            self.0 = None;
        }

        fn set_string(
            &mut self,
            _: &str,
            value: String,
        ) {
            self.0 = Some(value);
        }
    }

    #[test]
    fn a_branch_under_the_pointer_lights_its_history_in_the_graph() {
        // fix/typo is at 5, whose parent is 1. 6 is a merge, and 4 is on another line
        let mut window = window(shop_app(|_| {}));
        window.run_steps(2);
        let alpha = |shown: &Harness<'static, Tested<GitkreeApp, ()>>, text: &str| {
            return shown
                .painted()
                .into_iter()
                .find(|painted| return painted.text == text)
                .unwrap()
                .alpha;
        };
        assert_eq!(alpha(&window, "message 6"), u8::MAX);
        assert_eq!(alpha(&window, "message 5"), u8::MAX);
        // The sidebar is on the left of the label in the graph
        let row = window
            .rects("fix/typo")
            .into_iter()
            .min_by(|one, other| return one.left().total_cmp(&other.left()))
            .unwrap();
        window.move_to(row.center());
        window.run_steps(2);
        assert!(
            alpha(&window, "message 6") < 128_u8,
            "another branch is pale"
        );
        assert!(
            alpha(&window, "message 4") < 128_u8,
            "another line is pale"
        );
        assert_eq!(
            alpha(&window, "message 1"),
            u8::MAX,
            "its history stays lit"
        );
        assert_eq!(
            alpha(&window, "message 5"),
            u8::MAX,
            "the branch stays lit"
        );
        window.move_to(egui::pos2(900.0, 700.0));
        window.run_steps(2);
        assert_eq!(
            alpha(&window, "message 6"),
            u8::MAX,
            "all comes back"
        );
    }

    #[test]
    fn a_changed_message_selects_the_new_commit_after_the_load() {
        let snap = commit_menu::tests::snapshot();
        let [old, new_tip] = [3, 4].map(commit_menu::tests::oid);
        let order = rewrite::Order {
            branch: branch_name("shop-cart"),
            edit: Edit::Message {
                commit: old,
                text: "better".to_owned(),
            },
            tip: old,
        };
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Commit(old));
        app.edit = Some(MessageEdit::new(
            snap.commit(old).unwrap(),
        ));
        app.finish_edit(&order, None);
        assert!(
            app.edit.is_some(),
            "the text stays after a refusal"
        );
        app.finish_edit(&order, Some(new_tip));
        assert!(app.edit.is_none());
        let follow = Follow { depth: 0, new_tip, old };
        app.follow = Some(follow);
        app.follow_rewritten(&empty_snapshot(&ProjectPath::new(
            "/project",
        )));
        assert_eq!(
            app.follow,
            Some(follow),
            "not loaded yet"
        );
        app.follow_rewritten(&snap);
        assert_eq!(
            app.selected,
            Some(ChangeSet::Commit(new_tip))
        );
        app.follow = Some(follow);
        app.follow_rewritten(&snap);
        assert_eq!(
            app.follow, None,
            "the user selected another commit"
        );
    }

    #[test]
    fn a_cherry_pick_with_a_conflict_goes_from_the_dialog_to_the_panel() {
        let project = ProjectPath::new(SHOP);
        let cart = WorktreePath::new("/wt/shop-cart");
        let at = Oid::from_bytes(&[9; 20]).unwrap();
        let branch = branch_name("shop-cart");
        let mut window = window(shop_app(|_| {}));
        let stop = rebase::Stop {
            commit: "Count the items".to_owned(),
            files: vec![RepoFilePath::new("cart.rs")],
            number: 2,
            total: 3,
        };
        let pick = resolve::Pick {
            branch: branch.clone(),
            commits: vec![at, at, at],
        };
        let refused = Err(rebase::Refusal::Stopped(stop).into());
        receive(
            &mut window,
            Response::Picked(
                project.clone(),
                pick.commits.clone(),
                branch,
                refused,
            ),
        );
        assert!(window.has_text("Commit 2 of 3: Count the items"));
        assert!(window.has_text("3 commits onto shop-cart"));
        window.click_text("Cherry-pick anyway");
        assert!(window.state().data.is_busy(&cart));
        let start = resolve::Order::StartPick(cart, pick);
        let picking = Progress {
            onto: None,
            operation: Operation::CherryPick,
            ..rebasing()
        };
        let stopped = Ok(Outcome::Stopped(Some(picking.clone())));
        receive(
            &mut window,
            Response::Resolved(project.clone(), start, stopped),
        );
        let mut snap = rebase_snapshot(true);
        snap.worktrees[1].progress = Some(picking);
        receive(
            &mut window,
            Response::Loaded(project, snap),
        );
        for text in [
            "Cherry-pick in progress",
            "onto",
            "Commit 2 of 3:",
            "Cherry-pick in progress (2 / 3)",
        ] {
            assert!(
                window.has_text(text),
                "{text}: {:#?}",
                window.painted()
            );
        }
        window.click_text("Abort");
        assert!(window.has_text("The branch goes back to its last commit before the cherry-pick."));
        window.press(egui::Key::Escape);
    }

    #[test]
    fn a_diff_error_is_asked_again_after_a_load() {
        let project = ProjectPath::new("/project");
        let change_set = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(
            &project,
            change_set.clone(),
            file.clone(),
        );
        app.receive_diff(
            &project,
            &change_set,
            &changed_file("b"),
            View::default(),
            Ok(FileDiff::Binary),
        );
        let is_loading = |shown_app: &GitkreeApp| {
            return shown_app
                .diff
                .as_ref()
                .is_some_and(|diff| return matches!(diff.state, Loaded::Loading));
        };
        assert!(
            is_loading(&app),
            "the diff of another file is ignored"
        );
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Err(DiffError::NoChange),
        );
        assert!(!is_loading(&app), "the error");
        app.receive_snapshot(&project, empty_snapshot(&project));
        assert!(is_loading(&app), "asked again");
    }

    #[test]
    fn a_diff_hides_with_a_second_click_and_closes_with_another_commit() {
        let project = ProjectPath::new("/project");
        let [shown, other] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let mut snap = empty_snapshot(&project);
        snap.index = HashMap::from([
            (shown, CommitIndex::new(0)),
            (other, CommitIndex::new(1)),
        ]);
        let mut app = empty_app();
        let open_path = |shown_app: &GitkreeApp| {
            return shown_app
                .diff
                .as_ref()
                .map(|diff| return (diff.file.path.clone(), diff.shown));
        };
        app.selected = Some(ChangeSet::Commit(shown));
        app.toggle_diff(
            &project,
            ChangeSet::Commit(shown),
            changed_file("a"),
        );
        app.toggle_diff(
            &project,
            ChangeSet::Commit(shown),
            changed_file("b"),
        );
        app.close_old_diff(Some(&snap));
        assert_eq!(
            open_path(&app),
            Some((RepoFilePath::new("b"), true)),
            "another file"
        );
        app.toggle_diff(
            &project,
            ChangeSet::Commit(shown),
            changed_file("b"),
        );
        assert_eq!(
            open_path(&app),
            Some((RepoFilePath::new("b"), false)),
            "a second click hides the diff, the file stays selected"
        );
        app.toggle_diff(
            &project,
            ChangeSet::Commit(shown),
            changed_file("a"),
        );
        app.selected = Some(ChangeSet::Commit(other));
        app.close_old_diff(Some(&snap));
        assert_eq!(open_path(&app), None, "another commit");
    }

    #[test]
    fn a_diff_is_read_again_with_a_new_view() {
        const NEW_VIEW: View = View {
            context: Context::File,
            whitespace: Whitespace::Hidden,
        };
        let project = ProjectPath::new("/project");
        let change_set = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(
            &project,
            change_set.clone(),
            file.clone(),
        );
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Ok(FileDiff::Binary),
        );
        app.saved.hides_whitespace = true;
        app.saved.shows_file = true;
        app.follow_view();
        let state = |shown_app: &GitkreeApp| {
            return shown_app.diff.as_ref().map(|diff| {
                return (
                    diff.view,
                    matches!(diff.state, Loaded::Loading),
                );
            });
        };
        assert_eq!(
            state(&app),
            Some((NEW_VIEW, true)),
            "asked again"
        );
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Ok(FileDiff::Binary),
        );
        assert_eq!(
            state(&app),
            Some((NEW_VIEW, true)),
            "the old diff is ignored"
        );
        app.receive_diff(
            &project,
            &change_set,
            &file,
            NEW_VIEW,
            Ok(FileDiff::Whitespace),
        );
        assert_eq!(state(&app), Some((NEW_VIEW, false)));
    }

    #[test]
    fn a_double_click_switches_only_in_the_sidebar() {
        for (place, is_switch) in [
            ("the sidebar", true),
            ("the graph", false),
        ] {
            // A new window: more clicks in the same one are a triple click
            let mut window = window(shop_app(|_| {}));
            // The sidebar is painted first, and the graph last: the details also show the branch
            let shown = window.rects("fix/typo");
            let name = match place {
                "the graph" => shown.last(),
                _ => shown.first(),
            };
            window.double_click_at(name.unwrap().center());
            let is_asked = is_answered(&window.state().data, |response| {
                return matches!(response, Response::Switched(project, Err(_)) if project.as_path() == Path::new(SHOP));
            });
            assert_eq!(is_asked, is_switch, "{place}");
        }
    }

    #[test]
    fn a_drop_on_delete_branch_opens_the_dialog_also_during_a_fetch() {
        let mut window = window(shop_app(|_| {}));
        let project = ProjectPath::new(SHOP);
        window.state_mut().data.fetching = vec![project.clone()];
        window.drag(
            window.center("new"),
            egui::pos2(600.0, 300.0),
        );
        let target = window.center("delete branch");
        window.move_to(target);
        window.release(target);
        let app = &window.state().data;
        assert!(matches!(
            app.dialog,
            Some(Dialog::DeleteOnRemote(_))
        ));
        assert_eq!(
            app.fetching,
            [project.clone(), project],
            "its plan waits"
        );
    }

    #[test]
    fn a_fetch_reports_only_after_a_click() {
        let mut app = empty_app();
        for (trigger, reports) in [(Trigger::Timer, 0), (Trigger::Click, 1)] {
            let refused = Err(fetch::Refusal::NoRemote);
            app.receive(Response::Fetched(
                ProjectPath::new("/repo"),
                trigger,
                refused,
            ));
            assert_eq!(
                app.notifications.texts().len(),
                reports,
                "{trigger:?}"
            );
        }
    }

    #[test]
    fn a_file_in_the_two_lists_opens_the_diff_of_its_list() {
        let project = ProjectPath::new("/repo");
        let mut snap = changed_snapshot(&project, vec![changed_file("cart")]);
        snap.worktrees[0].changes.staged = vec![changed_file("cart")];
        let expected = [
            ChangeSet::Unstaged(project.main_worktree()),
            ChangeSet::Staged(project.main_worktree()),
        ];
        for (row, change_set) in expected.into_iter().enumerate() {
            let mut window = paint(
                egui::vec2(380.0, 700.0),
                empty_app(),
                |ui, app| {
                    app.worktree_details(ui, &snap, &project.main_worktree());
                },
            );
            window.click_at(window.rects("cart")[row].center());
            let diff = window.state().data.diff.as_ref();
            assert_eq!(
                diff.map(|open| return &open.change_set),
                Some(&change_set)
            );
        }
    }

    #[test]
    fn a_file_that_is_not_staged_has_a_discard_under_the_pointer() {
        let project = ProjectPath::new(SHOP);
        let mut window = window(shop_app(|snap| {
            snap.worktrees[0].changes = WorktreeStatus {
                staged: vec![changed_file("staged.rs")],
                unstaged: vec![changed_file("cart.rs")],
            };
        }));
        window.state_mut().data.selected = Some(ChangeSet::Worktree(
            project.main_worktree(),
        ));
        window.run_steps(2);
        assert!(!window.has_text(icons::DISCARD));
        let staged = window.center("staged.rs");
        window.move_to(staged);
        assert!(
            !window.has_text(icons::DISCARD),
            "unstage it first"
        );
        let row = window.center("cart.rs");
        window.move_to(row);
        let button = window.center(icons::DISCARD);
        window.click_at(button);
        let dialog = window.state().data.dialog.as_ref();
        assert!(matches!(
            dialog,
            Some(Dialog::Discard(_))
        ));
        assert!(window.has_text("cart.rs goes back to the last commit."));
    }

    #[test]
    fn a_files_error_is_asked_again_after_a_load() {
        let (project, range) = (
            PathBuf::from("/project"),
            CommitRange::one(Oid::from_bytes(&[1; 20]).unwrap()),
        );
        let mut app = empty_app();
        app.request_files(&ProjectPath::new(&project), range);
        app.receive_files(
            &ProjectPath::new(&project),
            range,
            Ok(Vec::new()),
        );
        app.receive_snapshot(
            &ProjectPath::new(&project),
            empty_snapshot(&ProjectPath::new(&project)),
        );
        assert!(
            app.files.is_some(),
            "the files of a commit do not change"
        );
        app.files = None;
        app.request_files(&ProjectPath::new(&project), range);
        app.receive_files(
            &ProjectPath::new(&project),
            range,
            Err(FilesError::ReadParent(
                git2::Error::from_str("no parent"),
            )),
        );
        app.receive_snapshot(
            &ProjectPath::new(&project),
            empty_snapshot(&ProjectPath::new(&project)),
        );
        assert!(
            app.files.is_none(),
            "the error is cleared"
        );
    }

    #[test]
    fn a_force_push_opens_its_dialog_also_during_a_fetch() {
        let mut window = window(shop_app(|snap| {
            snap.items[0].divergence = Some(Divergence { ahead: 2, behind: 5 });
            snap.items[0].is_rewritten = true;
        }));
        let ahead = format!("{} 2", icons::AHEAD);
        let arrow = window.center(&ahead);
        window.state_mut().data.fetching = vec![ProjectPath::new(SHOP)];
        window.move_to(arrow);
        assert!(window.has_text(&format!("force push… {ahead}")));
        window.click_at(arrow);
        assert!(matches!(
            window.state().data.dialog,
            Some(Dialog::Push(_))
        ));
    }

    #[test]
    fn a_hidden_diff_stays_hidden_after_a_load() {
        let project = ProjectPath::new("/project");
        let change_set = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(
            &project,
            change_set.clone(),
            file.clone(),
        );
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Err(DiffError::NoChange),
        );
        app.hide_diff();
        app.receive_snapshot(&project, empty_snapshot(&project));
        let shown = app.diff.as_ref().map(|diff| return diff.shown);
        assert_eq!(shown, Some(false));
    }

    #[test]
    fn a_hidden_worktree_diff_is_read_again_when_it_is_shown() {
        let project = ProjectPath::new("/project");
        let change_set = ChangeSet::Unstaged(project.main_worktree());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(
            &project,
            change_set.clone(),
            file.clone(),
        );
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Ok(FileDiff::Binary),
        );
        app.hide_diff();
        app.navigate(
            &changed_snapshot(&project, vec![file]),
            Navigation::Toggle,
        );
        let state = app.diff.as_ref().map(|diff| {
            return (
                diff.shown,
                matches!(diff.state, Loaded::Loading),
            );
        });
        assert_eq!(
            state,
            Some((true, true)),
            "the file can change on the disk"
        );
    }

    #[test]
    fn a_list_of_unstaged_files_discards_all_its_files() {
        let project = ProjectPath::new(SHOP);
        let mut window = window(shop_app(|snap| {
            snap.worktrees[0].changes = WorktreeStatus {
                staged: vec![changed_file("staged.rs")],
                unstaged: vec![
                    changed_file("cart.rs"),
                    changed_file("menu.rs"),
                ],
            };
        }));
        window.state_mut().data.selected = Some(ChangeSet::Worktree(
            project.main_worktree(),
        ));
        window.run_steps(2);
        assert_eq!(
            window.rects(icons::DISCARD_ALL).len(),
            1,
            "only the list of the unstaged files"
        );
        let button = window.center(icons::DISCARD_ALL);
        window.click_at(button);
        let dialog = window.state().data.dialog.as_ref();
        assert!(matches!(
            dialog,
            Some(Dialog::Discard(_))
        ));
        assert!(window.has_text("cart.rs goes back to the last commit."));
        assert!(window.has_text("menu.rs goes back to the last commit."));
        assert!(
            !window.has_text("staged.rs goes back to the last commit."),
            "the staged changes stay"
        );
    }

    #[test]
    fn a_new_limit_of_the_history_loads_the_projects_again() {
        let folder = ProjectPath::new("/project");
        let mut app = empty_app();
        app.saved.projects.push(folder.clone());
        let options = Options {
            history: HistoryLimit::Commits20000,
            ..Options::default()
        };
        app.save_options(options.clone());
        assert_eq!(app.saved.options, options);
        assert!(is_answered(&app, |response| {
            return matches!(response, Response::Failed(path, _) if *path == folder);
        }));
    }

    #[test]
    fn a_project_is_loading_after_a_retry() {
        let project = ProjectPath::new("/project");
        let mut app = empty_app();
        app.projects.receive(
            project.clone(),
            Err(LoadError::NoMainWorktree),
        );
        app.retry(project.clone());
        assert!(matches!(
            app.projects.get(&project),
            Some(Loaded::Loading)
        ));
        assert!(is_answered(&app, |response| {
            return matches!(response, Response::Failed(path, _) if *path == project);
        }));
    }

    #[test]
    fn a_project_removed_during_its_load_does_not_come_back() {
        let project = ProjectPath::new("/project");
        let mut app = empty_app();
        let failed = || {
            return Response::Failed(
                project.clone(),
                LoadError::NoMainWorktree,
            );
        };
        app.receive(failed());
        assert!(
            app.projects.get(&project).is_none(),
            "not in the list"
        );
        app.saved.projects.push(project.clone());
        app.receive(failed());
        assert!(matches!(
            app.projects.get(&project),
            Some(Loaded::Error(_))
        ));
    }

    #[test]
    fn a_project_shows_its_load_then_its_error_then_its_graph() {
        let project = ProjectPath::new("/wt/shop");
        let snap = named_snapshot(&project);
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        app.saved.active = Some(project.clone());
        app.request_load(project.clone());
        let mut window = window(app);
        assert!(window.has_text("Loading…"));
        assert_eq!(
            spinners(&window),
            2,
            "in the sidebar and in the center"
        );
        let failed = Response::Failed(
            project.clone(),
            LoadError::NoMainWorktree,
        );
        window.state_mut().data.receive(failed);
        window.run_ok();
        let error = LoadError::NoMainWorktree.to_string();
        assert_eq!(
            window.rects(&error).len(),
            2,
            "in the two places"
        );
        assert_eq!(spinners(&window), 0);
        window.click_text("Retry");
        assert!(window.has_text("Loading…") && !window.has_text(&error));
        let tip = snap.commits.first().unwrap().clone();
        window.state_mut().data.receive(Response::Loaded(
            project,
            Box::new(snap),
        ));
        for _ in 0..2_u8 {
            window.run_ok();
            assert!(
                window.has_text(&tip.summary),
                "the graph stays"
            );
            assert_eq!(spinners(&window), 0);
        }
    }

    #[test]
    fn a_rebase_with_a_conflict_goes_from_the_dialog_to_its_end() {
        let project = ProjectPath::new(SHOP);
        let cart = WorktreePath::new("/wt/shop-cart");
        let mut window = window(shop_app(|_| {}));
        let plan = rebase_plan();
        let stop = rebase::Stop {
            commit: "Count the items".to_owned(),
            files: vec![RepoFilePath::new("cart.rs")],
            number: 2,
            total: 3,
        };
        let refused = Err(rebase::Refusal::Stopped(stop));
        receive(
            &mut window,
            Response::Rebased(project.clone(), plan.clone(), refused),
        );
        assert!(window.has_text("Commit 2 of 3: Count the items"));
        window.click_text("Rebase anyway");
        assert!(window.state().data.is_busy(&cart) && !window.has_text("Rebase anyway"));
        let start = resolve::Order::StartRebase(cart.clone(), plan);
        let stopped = Ok(Outcome::Stopped(Some(rebasing())));
        receive(
            &mut window,
            Response::Resolved(project.clone(), start, stopped),
        );
        receive(
            &mut window,
            Response::Loaded(project.clone(), rebase_snapshot(true)),
        );
        for text in [
            "Rebase in progress",
            "Conflicts (1)",
            "marks left",
        ] {
            assert!(
                window.has_text(text),
                "{text}: {:#?}",
                window.painted()
            );
        }
        assert!(
            window.has_text("Rebase in progress (2 / 3)"),
            "the graph"
        );
        assert!(!window.has_text("stage all"));
        window.click_text("Abort");
        assert!(window.has_text("The branch goes back to its last commit before the rebase."));
        window.press(egui::Key::Escape);
        receive(
            &mut window,
            Response::Loaded(project.clone(), rebase_snapshot(false)),
        );
        assert!(
            window.has_text("All resolved"),
            "no file has a change"
        );
        window.click_text("Continue");
        assert!(window.state().data.is_busy(&cart));
        let end = resolve::Order::Continue(cart.clone(), Operation::Rebase);
        receive(
            &mut window,
            Response::Resolved(project, end, Ok(Outcome::Done(None))),
        );
        assert!(!window.state().data.is_busy(&cart));
    }

    #[test]
    fn a_rebase_without_a_worktree_only_tells_the_conflict() {
        let mut app = shop_app(|snap| snap.worktrees[1].branch = None);
        let stop = rebase::Stop {
            commit: "Count".to_owned(),
            files: vec![RepoFilePath::new("cart.rs")],
            number: 1,
            total: 1,
        };
        let refused = Err(rebase::Refusal::Stopped(stop));
        let project = ProjectPath::new(SHOP);
        app.receive(Response::Rebased(
            project,
            rebase_plan(),
            refused,
        ));
        assert!(app.dialog.is_none());
        let text =
            "No rebase of shop-cart: Count has a conflict in: cart.rs. To resolve it, put the branch in a worktree";
        let mut shown = window(app);
        shown.run_ok();
        assert!(
            shown.has_text(text),
            "{:#?}",
            shown.painted()
        );
    }

    #[test]
    fn a_revert_with_a_conflict_goes_from_the_dialog_to_the_panel() {
        let project = ProjectPath::new(SHOP);
        let cart = WorktreePath::new("/wt/shop-cart");
        let [at, tip] = [9, 4].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let branch = branch_name("shop-cart");
        let mut window = window(shop_app(|_| {}));
        let order = rewrite::Order {
            branch: branch.clone(),
            edit: Edit::Revert {
                commit: at,
                text: "Undo".to_owned(),
            },
            tip,
        };
        let conflict = rebase::Refusal::Conflict {
            commit: "Add the total".to_owned(),
            files: vec![RepoFilePath::new("cart.rs")],
        };
        receive(
            &mut window,
            Response::Rewritten(
                project.clone(),
                order,
                Err(conflict.into()),
            ),
        );
        assert!(window.has_text("Revert on shop-cart"));
        window.click_text("Revert anyway");
        let revert = resolve::Revert {
            branch,
            commit: at,
            text: "Undo".to_owned(),
            tip,
        };
        let reverting = Progress {
            number: 1,
            onto: None,
            operation: Operation::Revert,
            total: 1,
            ..rebasing()
        };
        let mut resolved = rebase_snapshot(false);
        resolved.worktrees[1].progress = Some(reverting.clone());
        receive(
            &mut window,
            Response::Resolved(
                project.clone(),
                resolve::Order::StartRevert(cart, revert),
                Ok(Outcome::Stopped(Some(reverting))),
            ),
        );
        receive(
            &mut window,
            Response::Loaded(project, resolved),
        );
        for text in ["All resolved", "Commit:", "on"] {
            assert!(
                window.has_text(text),
                "{text}: {:#?}",
                window.painted()
            );
        }
        assert_eq!(
            window.rects("Revert in progress").len(),
            2,
            "the panel and the graph"
        );
    }

    #[test]
    fn a_selected_commit_shows_the_load_the_error_and_the_text_of_its_files() {
        let project = ProjectPath::new("/wt/shop");
        let snap = named_snapshot(&project);
        let oid = snap.commits.first().unwrap().oid;
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        app.receive(Response::Loaded(
            project.clone(),
            Box::new(snap),
        ));
        app.show_tip(project.clone(), oid);
        let mut window = window(app);
        assert_eq!(spinners(&window), 1, "the files");
        let range = CommitRange::one(oid);
        let files = |result| return Response::Files(project.clone(), range, result);
        let error = FilesError::ReadHead(git2::Error::from_str("broken"));
        let reason = error.to_string();
        window.state_mut().data.receive(files(Err(error)));
        window.run_ok();
        assert!(window.has_text(&reason));
        assert_eq!(spinners(&window), 0);
        window.state_mut().data.receive(files(Ok(vec![changed_file("cart")])));
        window.run_ok();
        assert!(!window.has_text(&reason));
        window.click_text("cart");
        assert_eq!(spinners(&window), 1, "the diff");
        let diff = |result| {
            return Response::Diff(
                project.clone(),
                ChangeSet::Commit(oid),
                changed_file("cart"),
                View::default(),
                result,
            );
        };
        window.state_mut().data.receive(diff(Err(DiffError::NoChange)));
        window.run_ok();
        assert!(window.has_text("this file has no change"));
        window.state_mut().data.receive(diff(Ok(FileDiff::Binary)));
        window.run_ok();
        assert!(!window.has_text("this file has no change"));
        assert_eq!(spinners(&window), 0);
    }

    #[test]
    fn a_stash_shows_its_files_until_it_is_dropped() {
        let mut window = window(shop_app(|snap| {
            let mut found = stash("form");
            found.has_untracked = true;
            snap.stashes = vec![found];
        }));
        let project = ProjectPath::new(SHOP);
        let oid = stash("form").oid;
        window.click_text("form");
        let files = Ok(vec![changed_file("cart")]);
        let range = CommitRange::one(oid);
        let app = &mut window.state_mut().data;
        app.receive(Response::Files(
            project.clone(),
            range,
            files,
        ));
        window.run_ok();
        assert_eq!(
            window.rects("form").len(),
            2,
            "the sidebar and the details"
        );
        assert!(window.has_text("Stash") && window.has_text("cart"));
        let without = shop_app(|_| {}).projects.snapshot(&project).cloned();
        let snap = Rc::into_inner(without.unwrap()).unwrap();
        window.state_mut().data.receive(Response::Loaded(
            project,
            Box::new(snap),
        ));
        window.run_ok();
        assert!(!window.has_text("form") && window.has_text("Select a commit"));
    }

    #[test]
    fn a_stash_that_fails_keeps_its_message() {
        let mut app = empty_app();
        let project = ProjectPath::new("/repo");
        let folder = project.main_worktree();
        app.drafts.insert(folder.clone(), Draft::running());
        let order = stash::Order::Create(folder.clone(), String::new());
        let result = Err(stash::Refusal::NoStagedFile);
        app.receive(Response::Stashed(
            project,
            order,
            result,
        ));
        assert!(
            !app.drafts[&folder].is_running(),
            "the next try"
        );
    }

    #[test]
    fn a_stash_waits_for_the_end_of_the_commit() {
        let mut app = empty_app();
        let project = ProjectPath::new("/repo");
        let folder = project.main_worktree();
        app.drafts.insert(folder.clone(), Draft::running());
        let order = stash::Order::Apply(folder, stash("form"));
        app.run(&project, ProjectAction::Stash(order));
        let mut shown = window(app);
        shown.run_ok();
        let text = "\"form\" not applied in repo: wait for the end of the action in progress";
        assert!(shown.has_text(text));
    }

    #[test]
    fn a_stash_with_a_conflict_is_kept_until_the_files_are_resolved() {
        let project = ProjectPath::new(SHOP);
        let cart = WorktreePath::new("/wt/shop-cart");
        let refuse = |app: &mut GitkreeApp| {
            let order = stash::Order::Apply(cart.clone(), stash("form"));
            let files = vec![RepoFilePath::new("cart.rs")];
            let refused = Err(stash::Refusal::Conflict(files));
            app.receive(Response::Stashed(
                project.clone(),
                order,
                refused,
            ));
        };
        let mut dirty = shop_app(|snap| {
            snap.worktrees[1].changes.unstaged = vec![changed_file("other")];
        });
        refuse(&mut dirty);
        assert!(
            dirty.dialog.is_none(),
            "an abort would lose the other file"
        );
        let mut app = shop_app(|_| {});
        refuse(&mut app);
        let mut window = window(app);
        window.run_ok();
        window.click_text("Apply anyway");
        let order = resolve::Order::ApplyStash(cart.clone(), stash("form"));
        let stopped = Ok(Outcome::Stopped(None));
        receive(
            &mut window,
            Response::Resolved(project.clone(), order, stopped),
        );
        let mut snap = rebase_snapshot(true);
        snap.worktrees[1].progress = None;
        receive(
            &mut window,
            Response::Loaded(project.clone(), snap),
        );
        assert!(window.has_text("Stash in progress") && !window.has_text("Continue"));
        window.click_text("Abort");
        assert!(window.has_text("The files go back to the last commit. The stash stays."));
        window.press(egui::Key::Escape);
        let mut resolved = rebase_snapshot(false);
        resolved.worktrees[1].progress = None;
        resolved.worktrees[1].changes.staged = vec![changed_file("cart.rs")];
        receive(
            &mut window,
            Response::Loaded(project, resolved),
        );
        assert!(window.has_text("Uncommitted changes") && window.has_text("Commit"));
        assert_eq!(
            window.state().data.stashing,
            BTreeMap::new()
        );
    }

    /// The saved data, written then read as a restart does.
    fn after_restart(saved: &Persisted) -> Persisted {
        let mut storage = SavedText::default();
        eframe::set_value(&mut storage, eframe::APP_KEY, saved);
        return eframe::get_value(&storage, eframe::APP_KEY).unwrap();
    }

    #[test]
    fn an_undo_has_no_undo() {
        let mut app = empty_app();
        let project = &ProjectPath::new("/repo");
        let [target, tip] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let order = Order {
            branch: branch_name("shop"),
            target,
            tip,
        };
        app.receive(Response::Reset(
            project.clone(),
            order,
            Ok(()),
        ));
        let back = undo::Order {
            branch: branch_name("shop"),
            from: target,
            is_soft: true,
            to: tip,
        };
        app.receive(Response::Undone(
            project.clone(),
            back,
            Ok(()),
        ));
        assert_eq!(
            app.notifications.undos(),
            1,
            "only the reset has one"
        );
    }

    fn changed_file(path: &str) -> ChangedFile {
        return ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: RepoFilePath::new(path),
        };
    }

    /// A snapshot whose main worktree has one commit and these changes.
    fn changed_snapshot(
        path: &ProjectPath,
        unstaged: Vec<ChangedFile>,
    ) -> Box<RepoSnapshot> {
        let mut snap = empty_snapshot(path);
        snap.items = vec![item("main", Some(0))];
        snap.uncommitted = vec![Uncommitted {
            line_end: RowIndex::new(1),
            worktree: WorktreeIndex::MAIN,
        }];
        snap.worktrees = vec![WorktreeInfo {
            branch: None,
            changes: WorktreeStatus {
                staged: Vec::new(),
                unstaged,
            },
            head: None,
            locked: false,
            name: WorktreeName::new("main".to_owned()),
            path: path.main_worktree(),
            prunable: false,
            progress: None,
            versus_main: None,
        }];
        return snap;
    }

    #[test]
    fn commit_id_copies_the_full_id_on_a_click() {
        let oid = Oid::from_bytes(&[0xab; 20]).unwrap();
        let commit = CommitRow {
            author: Person::default(),
            author_time: 0,
            co_authors: Vec::new(),
            committer: Person::default(),
            description: String::new(),
            message: String::new(),
            heads_of: Vec::new(),
            oid,
            owner: None,
            parents: Vec::new(),
            refs: Vec::new(),
            short: git::short_id(oid),
            summary: String::new(),
            time: 0,
            wt_mask: 0,
        };
        // The commands of a frame are lost with the next one
        let mut window = show(WINDOW, egui::Pos2::ZERO, |ui, place| {
            *place = commit_id(ui, &commit).rect.center();
            return ui.output(|output| return output.commands.first().cloned());
        });
        window.click_at(window.state().data);
        let copied = window.state_mut().answers();
        assert!(
            matches!(copied.as_slice(), [egui::OutputCommand::CopyText(text)] if *text == oid.to_string()),
            "{copied:?}"
        );
    }

    #[test]
    fn commits_that_follow_each_other_show_their_common_files() {
        let snap = commit_menu::tests::snapshot();
        let [newest, middle, oldest] = [4, 3, 2].map(commit_menu::tests::oid);
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Commit(oldest));
        app.marked_shown = Some(oldest);
        app.marked = vec![newest, middle, oldest];
        let range = CommitRange { newest, oldest };
        app.request_files(&snap.path, range);
        app.receive_files(
            &snap.path,
            range,
            Ok(vec![changed_file("a")]),
        );
        let expected = ListedFile {
            change_set: ChangeSet::Commits(range),
            file: changed_file("a"),
        };
        assert_eq!(
            app.selection_files(&snap),
            slice::from_ref(&expected)
        );
        app.toggle_diff(
            &snap.path,
            expected.change_set,
            expected.file,
        );
        app.close_old_diff(Some(&snap));
        assert!(app.diff.is_some());
        app.marked = vec![newest, oldest];
        app.close_old_diff(Some(&snap));
        assert!(
            app.diff.is_none(),
            "a commit between them is missing"
        );
        app.navigate_row(&snap, Step::Back);
        app.check_marks(&snap);
        assert!(
            app.marked.is_empty(),
            "the keyboard selects one commit"
        );
    }

    #[test]
    fn date_text_has_the_time_then_the_day_and_is_empty_out_of_range() {
        let text = date_text(0);
        assert_eq!(text.len(), "01:00, 1970-01-01".len());
        assert_eq!(text.find(", "), Some(5));
        assert_eq!(date_text(i64::MAX), "");
    }

    #[test]
    fn description_height_keeps_the_choice_of_the_user_in_the_space() {
        let heights = [
            (None, 500.0),
            (Some(300.0), 200.0),
            (Some(300.0), 500.0),
            (Some(0.0), 500.0),
            (Some(300.0), 50.0),
        ]
        .map(|(chosen, max_height)| return description_height(chosen, max_height));
        let expected = [
            DESCRIPTION_H,
            200.0,
            300.0,
            DESCRIPTION_MIN_H,
            50.0,
        ];
        for (height, wanted) in heights.into_iter().zip(expected) {
            assert!(
                (height - wanted).abs() < 0.1,
                "{height}"
            );
        }
    }

    #[test]
    fn description_leaves_space_for_five_files() {
        let mut app = empty_app();
        app.saved.description_h = Some(5000.0);
        let mut snap = commit_menu::tests::snapshot();
        let commit = snap.commits.first_mut().unwrap();
        commit.description = "a line\n".repeat(200);
        let oid = commit.oid;
        app.files = Some(CommitFiles {
            project: snap.path.clone(),
            range: CommitRange::one(oid),
            state: Loaded::Ready(numbered_files("cart")),
        });
        let window = paint(
            egui::vec2(380.0, 900.0),
            app,
            |ui, shown| {
                shown.commit_details(ui, &snap, oid);
            },
        );
        let files = window
            .painted()
            .iter()
            .filter(|found| {
                return found.text.starts_with("cart") && found.clip.contains_rect(found.rect);
            })
            .count();
        assert_eq!(files, 5);
    }

    #[test]
    fn drop_of_a_commit_on_a_button_of_the_graph_opens_its_dialog() {
        let mut window = window(shop_app(|_| {}));
        let row = window.center("message 3");
        window.drag(row, row + egui::vec2(20.0, 20.0));
        let target = window.center("new branch");
        window.move_to(target);
        window.release(target);
        assert!(matches!(
            window.state().data.dialog,
            Some(Dialog::Setting(_))
        ));
    }

    fn empty_app() -> GitkreeApp {
        return GitkreeApp {
            calculated: HashMap::new(),
            commands: HashMap::new(),
            counts: ShownCounts::default(),
            diff: None,
            dialog: None,
            history: None,
            ide: None,
            drafts: BTreeMap::new(),
            edit: None,
            fetches: BTreeMap::new(),
            fetching: Vec::new(),
            files: None,
            filter: ProjectFilter::new(),
            follow: None,
            followed: None,
            resolving: BTreeSet::new(),
            stashing: BTreeMap::new(),
            is_typing: false,
            marked: Vec::new(),
            marked_shown: None,
            notifications: Notifications::default(),
            has_focus: false,
            hidden: HiddenProjects::default(),
            system_theme: SystemTheme::default(),
            targets: None,
            touchpad: Touchpad::default(),
            projects: Projects::default(),
            reveal_row: None,
            reveals_file: false,
            saved: Persisted::default(),
            scroll_to: None,
            search: None,
            selected: None,
            worker: Worker::spawn(theme::tests::context(), 1).unwrap(),
        };
    }

    fn empty_snapshot(path: &ProjectPath) -> Box<RepoSnapshot> {
        return Box::new(RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: GitFolder::new(path.as_path().join(".git")),
            graph: graph::Layout::default(),
            index: HashMap::new(),
            items: Vec::new(),
            name: String::new(),
            path: path.clone(),
            settings: Settings::default(),
            stashes: Vec::new(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: Vec::new(),
        });
    }

    #[test]
    fn fetch_old_fetches_only_the_followed_project_after_the_interval() {
        let mut app = empty_app();
        let ctx = egui::Context::default();
        let [shop, other] = ["/wt/shop", "/wt/other"].map(ProjectPath::new);
        let now = SystemTime::now();
        app.saved.active = Some(shop.clone());
        app.fetch_old(&ctx, now);
        assert!(
            app.fetching.is_empty(),
            "the window does not have the focus"
        );
        app.follow_active(true);
        for _ in 0..2_u8 {
            app.fetch_old(&ctx, now + Duration::from_secs(60));
            assert_eq!(
                app.fetching,
                slice::from_ref(&shop),
                "one fetch when it opens"
            );
        }
        app.run(&other, ProjectAction::Fetch);
        app.saved.active = Some(other);
        app.follow_active(true);
        app.fetch_old(&ctx, now + Duration::from_secs(60));
        assert_eq!(
            app.fetching.len(),
            2,
            "a click is also a fetch"
        );
        app.saved.active = Some(shop.clone());
        app.follow_active(true);
        app.fetch_old(
            &ctx,
            now + FETCH_INTERVAL + Duration::from_secs(60),
        );
        assert_eq!(app.fetching.last(), Some(&shop));
        assert_eq!(app.fetching.len(), 3);
    }

    #[test]
    fn file_list_shows_the_lines_of_each_file_and_their_total() {
        let files = [
            "cart",
            "new",
            "picture",
            "moved",
            "link",
        ]
        .map(changed_file);
        let lines = |added, deleted| return FileCount::Lines(LineCount { added, deleted });
        let mut counts = LineCounts::default();
        for (file, count) in files.iter().zip([
            lines(6, 3),
            lines(20, 0),
            FileCount::Binary,
            lines(0, 0),
        ]) {
            counts.insert(file.path.clone(), count);
        }
        let change_set = ChangeSet::Unstaged(WorktreePath::new(SHOP));
        let mut window = paint(
            WINDOW,
            None,
            |ui, shown: &mut Option<LineCounts>| {
                let list = FileList {
                    counts: shown.as_ref(),
                    files: &files,
                    ..unstaged_list(&change_set)
                };
                file_list(ui, &list, None);
            },
        );
        assert!(
            !window.has_text("+6 −3"),
            "the list shows before the counts"
        );
        window.state_mut().data = Some(counts);
        window.run_ok();
        let (title, total) = (
            window.rect("Not staged (5)"),
            window.rect("+26 −3"),
        );
        assert!(total.left() > title.right() && total.right() < title.right() + 80.0);
        for (path, numbers) in [
            ("cart", "+6 −3"),
            ("new", "+20"),
            ("picture", "binary"),
        ] {
            let (name, end) = (window.rect(path), window.rect(numbers));
            assert!(
                (name.center().y - end.center().y).abs() < 2.0,
                "{path}"
            );
            assert!(
                end.right() > WINDOW.x - theme::MEDIUM,
                "{path}"
            );
        }
        let signs = window
            .painted()
            .iter()
            .filter(|found| return found.text.starts_with(['+', '−']))
            .count();
        assert_eq!(
            signs, 3,
            "nothing for a file without a line or a count"
        );
        let before = window.rect("+6 −3");
        window.move_to(before.center());
        let after = window.rect("+6 −3");
        assert!(
            after.right() < before.right() - 20.0,
            "the arrow has its place"
        );
    }

    #[test]
    fn file_row_gives_the_click_of_its_button_apart() {
        let file = changed_file("doc/usage.md");
        let mut window = show(
            WINDOW,
            egui::Rect::NOTHING,
            |ui, rect| {
                let shown = file_row(
                    ui,
                    &file,
                    false,
                    &unstaged_list(&ChangeSet::Unstaged(WorktreePath::new(
                        SHOP,
                    ))),
                );
                *rect = shown.row.rect;
                let clicks = [
                    shown.acted,
                    shown.row.clicked(),
                    shown.discarded,
                ];
                return clicks.contains(&true).then_some(clicks);
            },
        );
        let rect = window.state().data;
        window.click_at(egui::pos2(
            rect.left() - 6.0,
            rect.center().y,
        ));
        let stage = window.state_mut().answers();
        assert_eq!(
            stage,
            [[true, false, false]],
            "the button stages"
        );
        window.click_at(rect.center());
        let open = window.state_mut().answers();
        assert_eq!(
            open,
            [[false, true, false]],
            "the row opens the diff"
        );
        window.click_at(rect.right_center() - egui::vec2(8.0, 0.0));
        let discard = window.state_mut().answers();
        assert_eq!(
            discard,
            [[false, false, true]],
            "the end discards"
        );
    }

    #[test]
    fn file_row_has_the_height_that_the_list_expects() {
        let file = changed_file("doc/usage.md");
        let window = paint(WINDOW, 0.0, |ui, height| {
            *height = file_row(
                ui,
                &file,
                false,
                &unstaged_list(&ChangeSet::Unstaged(WorktreePath::new(
                    SHOP,
                ))),
            )
            .row
            .rect
            .height();
        });
        let height = window.state().data;
        assert!(
            (height - theme::ROW_H).abs() < 0.1,
            "{height}"
        );
    }

    #[test]
    fn file_row_keeps_the_place_of_its_numbers_after_a_long_path() {
        let path = "cart/".repeat(100);
        let file = changed_file(&path);
        let mut counts = LineCounts::default();
        let lines = LineCount { added: 20, deleted: 0 };
        counts.insert(
            file.path.clone(),
            FileCount::Lines(lines),
        );
        let change_set = ChangeSet::Unstaged(WorktreePath::new(SHOP));
        let window = paint(WINDOW, 0.0, |ui, right| {
            let list = FileList {
                counts: Some(&counts),
                ..unstaged_list(&change_set)
            };
            *right = file_row(ui, &file, false, &list).row.rect.right();
        });
        let end = window.state().data - window.rect(&path).right();
        let covered = window.rect("+20").width() + 2.0 * theme::SMALL;
        assert!(end >= covered - 1.0, "{end} {covered}");
    }

    #[test]
    fn file_text_shows_the_old_path_of_a_renamed_file() {
        let mut file = ChangedFile {
            kind: ChangeKind::Added,
            old_path: None,
            path: RepoFilePath::new("doc/new.md"),
        };
        assert_eq!(file_text(&file), "doc/new.md");
        file.kind = ChangeKind::Renamed;
        file.old_path = Some(RepoFilePath::new("doc/old.md"));
        assert_eq!(
            file_text(&file),
            "doc/old.md → doc/new.md"
        );
    }

    #[test]
    fn files_of_another_commit_or_project_are_ignored() {
        let [shown, other] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let mut app = empty_app();
        let project = &ProjectPath::new("/project");
        app.request_files(project, CommitRange::one(shown));
        app.receive_files(
            project,
            CommitRange::one(other),
            Ok(Vec::new()),
        );
        app.receive_files(
            &ProjectPath::new("/other"),
            CommitRange::one(shown),
            Ok(Vec::new()),
        );
        let is_ready = |shown_app: &GitkreeApp| {
            return shown_app
                .files
                .as_ref()
                .is_some_and(|files| return files.state.ready().is_some());
        };
        assert!(
            !is_ready(&app),
            "the files of another commit or project"
        );
        app.receive_files(
            project,
            CommitRange::one(shown),
            Ok(Vec::new()),
        );
        assert!(
            is_ready(&app),
            "the files of the commit"
        );
    }

    /// The place of the button "fetch".
    fn find_fetch(
        window: &Harness<'_, Tested<Loaded<Rc<RepoSnapshot>, LoadError>, ProjectAction>>
    ) -> Option<egui::Pos2> {
        return window
            .painted()
            .iter()
            .find(|found| return found.text.ends_with("fetch"))
            .map(|found| return found.rect.center());
    }

    #[test]
    fn folder_link_opens_with_a_click() {
        let mut window = show(
            WINDOW,
            egui::Rect::NOTHING,
            |ui, rect| {
                let top = ui.cursor().min;
                let action = folder_link(ui, &ProjectPath::new("/project"));
                *rect = egui::Rect::from_min_max(top, ui.min_rect().max);
                return action;
            },
        );
        assert_eq!(window.state_mut().answers(), []);
        window.click_at(window.state().data.center());
        assert_eq!(
            window.state_mut().answers(),
            [FolderAction::Open]
        );
    }

    #[test]
    fn follow_active_stops_without_the_focus() {
        let mut app = empty_app();
        app.saved.active = Some(ProjectPath::new("/project"));
        app.follow_active(true);
        assert_eq!(app.followed, app.saved.active);
        app.follow_active(false);
        assert_eq!(app.followed, None);
    }

    #[test]
    fn footer_cuts_a_long_folder_before_the_last_command() {
        let project = ProjectPath::new(format!("/{}", "folder/".repeat(60)));
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        app.saved.active = Some(project.clone());
        app.projects.receive(
            project.clone(),
            Ok(empty_snapshot(&project)),
        );
        let name = "a-long-name-".repeat(20);
        app.receive(Response::Ran(
            project.clone(),
            git_command::delete_branch(&project, &branch_name(&name)),
        ));
        let size = egui::vec2(1000.0, 100.0);
        let window = paint(size, app, |ui, shown| shown.footer(ui));
        let mut rects: Vec<egui::Rect> = window.painted().iter().map(|found| return found.rect).collect();
        rects.sort_by(|one, other| return one.left().total_cmp(&other.left()));
        assert_eq!(
            rects.len(),
            4,
            "the text, the folder, the command, the icon"
        );
        for (one, next) in rects.iter().zip(rects.iter().skip(1)) {
            assert!(one.right() <= next.left(), "{rects:?}");
        }
        assert!(rects[3].right() <= size.x, "{rects:?}");
        assert!(rects[2].width() > 200.0, "{rects:?}");
        let gap = rects[2].left() - rects[1].right();
        assert!(gap >= theme::MEDIUM, "{gap}");
    }

    #[test]
    fn footer_shows_the_last_command_and_copies_all_of_them() {
        let project = ProjectPath::new("/project");
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        app.saved.active = Some(project.clone());
        app.projects.receive(
            project.clone(),
            Ok(empty_snapshot(&project)),
        );
        let mut commands = git_command::remove_worktree(&project, &WorktreePath::new("/wt/cart"));
        commands.extend(git_command::delete_branch(
            &project,
            &branch_name("fix"),
        ));
        app.receive(Response::Ran(project, commands));
        // The commands of a frame are lost with the next one
        let mut window = show(WINDOW, app, |ui, shown| {
            shown.footer(ui);
            return ui.output(|output| return output.commands.first().cloned());
        });
        let last = "git branch -D fix  +1";
        let [folder, command, copy] = ["/project", last, icons::COPY].map(|text| return window.center(text).x);
        assert!(
            folder < command && command < copy,
            "{folder} {command} {copy}"
        );
        for part in [last, icons::COPY] {
            window.click_text(part);
            let text = "git -C /project worktree remove /wt/cart && git -C /project branch -D fix";
            let copied = window.state_mut().answers();
            assert_eq!(
                copied,
                [egui::OutputCommand::CopyText(
                    text.to_owned()
                )]
            );
        }
    }

    #[test]
    fn footer_text_has_the_name_the_branch_and_the_count() {
        let project = ProjectPath::new("/project");
        let mut snap = empty_snapshot(&project);
        snap.name = "gitkree".to_owned();
        let main = WorktreeInfo {
            branch: Some(branch_name("main")),
            changes: WorktreeStatus::default(),
            head: None,
            locked: false,
            name: WorktreeName::new("main".to_owned()),
            path: project.main_worktree(),
            prunable: false,
            progress: None,
            versus_main: None,
        };
        snap.worktrees = vec![main];
        let text = footer_text(&snap);
        assert!(text.contains("gitkree"), "{text}");
        assert!(
            text.contains("main   ·   0 commits"),
            "{text}"
        );
        snap.worktrees[0].branch = None;
        snap.worktrees[0].head = Some(Oid::from_bytes(&[1; 20]).unwrap());
        assert!(footer_text(&snap).contains("detached HEAD"));
        snap.truncated = true;
        assert!(footer_text(&snap).ends_with("0 commits (limited)"));
        snap.worktrees.clear();
        assert!(footer_text(&snap).contains("no commit"));
    }

    fn git_commit(oid: Oid) -> CommitRow {
        return CommitRow {
            author: Person::default(),
            author_time: 0,
            co_authors: Vec::new(),
            committer: Person::default(),
            description: String::new(),
            message: String::new(),
            heads_of: Vec::new(),
            oid,
            owner: None,
            parents: Vec::new(),
            refs: Vec::new(),
            short: git::short_id(oid),
            summary: String::new(),
            time: 0,
            wt_mask: 0,
        };
    }

    #[test]
    fn hide_puts_a_project_at_the_end_until_show() {
        let project = ProjectPath::new(SHOP);
        let other = ProjectPath::new("/wt/other");
        let mut start = shop_app(|_| {});
        start.saved.projects.push(other.clone());
        let mut window = window(start);
        assert!(
            !window.has_text("hide"),
            "only under the pointer"
        );
        for (name, hidden, active) in [
            ("shop", &project, &other),
            ("other", &other, &project),
        ] {
            window.move_to(window.center(name));
            window.click_text("hide");
            let app = &window.state().data;
            assert_eq!(
                app.saved.hidden,
                slice::from_ref(hidden)
            );
            assert_eq!(
                app.saved.projects,
                slice::from_ref(active)
            );
            assert_eq!(app.saved.active.as_ref(), Some(active));
            assert_eq!(
                after_restart(&app.saved).hidden,
                slice::from_ref(hidden)
            );
            let title = format!("{} 1 hidden", icons::CLOSED);
            window.click_text(&title);
            window.click_text("show");
            let saved = &window.state().data.saved;
            assert_eq!(saved.hidden, []);
            assert_eq!(saved.projects.last(), Some(hidden));
            assert!(
                !window.has_text("show"),
                "no hidden project: no line"
            );
        }
    }

    #[test]
    fn history_start_of_a_worktree_is_its_last_commit_with_the_old_name() {
        let project = ProjectPath::new(SHOP);
        let mut snap = named_snapshot(&project);
        let folder = snap.worktrees[1].path.clone();
        let mut diff = OpenDiff {
            blame: None,
            change_set: ChangeSet::Staged(folder),
            file: changed_file("basket"),
            project,
            shown: true,
            state: Loaded::Loading,
            syntax: None,
            view: View::default(),
        };
        diff.file.old_path = Some(changed_file("cart").path);
        let staged = diff.file.clone();
        let expected = HistoryStart {
            commit: oid(4),
            path: changed_file("cart").path,
        };
        assert_eq!(
            history_start(&snap, &diff),
            Some(expected.clone())
        );
        diff.file.old_path = None;
        snap.worktrees[1].changes.staged = vec![staged];
        assert_eq!(
            history_start(&snap, &diff),
            Some(expected),
            "staged name"
        );
        snap.worktrees[1].head = None;
        assert_eq!(
            history_start(&snap, &diff),
            None,
            "no commit"
        );
    }

    /// Waits for an answer of the worker: it proves what the app asked.
    fn is_answered(
        app: &GitkreeApp,
        is_wanted: impl Fn(&Response) -> bool,
    ) -> bool {
        let end = Instant::now().checked_add(Duration::from_secs(10)).unwrap();
        while Instant::now() < end {
            if app
                .worker
                .next_response()
                .is_some_and(|response| return is_wanted(&response))
            {
                return true;
            }
            thread::sleep(Duration::from_millis(1));
        }
        return false;
    }

    #[test]
    fn is_escaped_with_the_key_and_without_a_menu() {
        let is_escaped = |key: egui::Key, has_menu: bool| {
            let mut window = show(WINDOW, (), |ui, ()| {
                let is_escaped = is_escaped(ui.ctx());
                let button = ui.button("menu");
                egui::Popup::menu(&button)
                    .open_memory(has_menu.then_some(egui::SetOpenCommand::Bool(true)))
                    .show(|menu| return menu.label("text"));
                return is_escaped.then_some(());
            });
            window.press(key);
            return !window.state_mut().answers().is_empty();
        };
        assert!(is_escaped(egui::Key::Escape, false));
        assert!(
            !is_escaped(egui::Key::Escape, true),
            "an open menu"
        );
        assert!(
            !is_escaped(egui::Key::A, false),
            "a different key"
        );
    }

    /// The panel of the text shows all of it.
    fn is_whole(
        window: &impl Screen,
        text: &str,
    ) -> bool {
        return window
            .painted()
            .iter()
            .any(|found| return found.text == text && found.clip.contains_rect(found.rect));
    }

    fn item(
        name: &str,
        worktree: Option<usize>,
    ) -> Item {
        return Item {
            divergence: None,
            is_rewritten: false,
            key: item_key(name),
            kind: ItemKind::Worktree,
            name: name.to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree: worktree.map(WorktreeIndex::new),
        };
    }

    #[test]
    fn item_color_is_the_color_of_the_branch_of_its_last_commit() {
        let mut snap = empty_snapshot(&ProjectPath::new("/project"));
        let (feature, main) = (
            Oid::from_bytes(&[1; 20]).unwrap(),
            Oid::from_bytes(&[2; 20]).unwrap(),
        );
        let row = |oid: Oid, owner: Option<usize>| {
            let mut found = git_commit(oid);
            found.owner = owner.map(ItemIndex::new);
            return found;
        };
        snap.commits = vec![row(feature, Some(0)), row(main, None)];
        snap.index = HashMap::from([
            (feature, CommitIndex::new(0)),
            (main, CommitIndex::new(1)),
        ]);
        let tip = |name: &str, oid: Oid| {
            let mut found = item(name, None);
            found.tip = oid;
            return found;
        };
        snap.items = vec![
            tip("feature", feature),
            tip("main", main),
            tip("origin/feature", feature),
        ];
        snap.colors = vec![Some(ColorIndex::new(3)), None, None];
        let visuals = egui::Visuals::dark();
        let color = Some(branch_color(
            &visuals,
            ColorIndex::new(3),
        ));
        let colors: Vec<_> = snap
            .items
            .iter()
            .map(|found| return sidebar::tip_color(&visuals, &snap, found.tip))
            .collect();
        // A remote branch on the same commit has the same color
        assert_eq!(colors, [color, None, color]);
        assert_eq!(row_masks(&snap), [git::mask_bit(3), 0]);
    }

    #[test]
    fn list_height_leaves_space_for_the_staged_files() {
        paint(WINDOW, (), |ui, ()| {
            let bar_h = ui.spacing().scroll.allocated_width();
            let space = ui.available_height();
            let title_h = theme::ROW_H + ui.spacing().item_spacing.y * 2.0;
            let last = list_height(ui, 2, true);
            assert!(
                (last - (space - title_h)).abs() < 0.01,
                "{last}"
            );
            for (unstaged, expected) in [
                (2, 2.0 * theme::ROW_H + bar_h),
                (1000, space / 2.0 - title_h),
            ] {
                let found = list_height(ui, unstaged, false);
                assert!(
                    (found - expected).abs() < 0.01,
                    "{found} {expected}"
                );
            }
        });
    }

    /// A snapshot with commits, for the full window.
    fn named_snapshot(path: &ProjectPath) -> RepoSnapshot {
        let mut snap = commit_menu::tests::snapshot();
        "shop".clone_into(&mut snap.name);
        snap.path = path.clone();
        snap.graph.rows = vec![graph::Row::default(); snap.commits.len()];
        return snap;
    }

    #[test]
    fn navigation_key_takes_an_arrow_without_a_modifier() {
        let mut window = show(WINDOW, (), |ui, ()| {
            return navigation_key(ui.ctx());
        });
        window.press(egui::Key::ArrowDown);
        let down = Navigation::Row(Step::Forward);
        assert_eq!(window.state_mut().answers(), [down]);
        window.key_press_modifiers(
            egui::Modifiers::SHIFT,
            egui::Key::ArrowDown,
        );
        window.run();
        let extended = window.state_mut().answers();
        assert_eq!(
            extended,
            [],
            "Shift extends a text selection"
        );
    }

    #[test]
    fn neighbor_file_goes_from_the_unstaged_files_to_the_staged_ones() {
        let folder = WorktreePath::new("/project");
        let files = [
            (ChangeSet::Unstaged(folder.clone()), "a"),
            (ChangeSet::Staged(folder.clone()), "a"),
            (ChangeSet::Staged(folder), "b"),
        ]
        .map(|(change_set, name)| {
            return ListedFile {
                change_set,
                file: changed_file(name),
            };
        });
        let at = |position: usize| return files.get(position);
        assert_eq!(
            neighbor_file(&files, None, Step::Forward),
            Some(0)
        );
        assert_eq!(
            neighbor_file(&files, None, Step::Back),
            None
        );
        assert_eq!(
            neighbor_file(&files, at(0), Step::Back),
            None,
            "no round"
        );
        assert_eq!(
            neighbor_file(&files, at(0), Step::Forward),
            Some(1),
            "same path"
        );
        assert_eq!(
            neighbor_file(&files, at(2), Step::Forward),
            None,
            "no round"
        );
        assert_eq!(
            neighbor_file(&[], None, Step::Forward),
            None
        );
    }

    /// Two hundred files: a list that needs a scroll.
    fn numbered_files(name: &str) -> Vec<ChangedFile> {
        return (0_u8..200)
            .map(|index| return changed_file(&format!("{name}{index}")))
            .collect();
    }

    /// A diff on the screen, before the worker reads it.
    fn open_diff(
        project: &ProjectPath,
        change_set: ChangeSet,
        file: ChangedFile,
    ) -> OpenDiff {
        return OpenDiff {
            blame: None,
            change_set,
            file,
            project: project.clone(),
            shown: true,
            state: Loaded::Loading,
            syntax: None,
            view: View::default(),
        };
    }

    #[test]
    fn open_folder_opens_a_known_project_or_the_dialog() {
        let ctx = egui::Context::default();
        let other = ProjectPath::new("/wt/other");
        let folders = |app: &GitkreeApp| return matches!(app.dialog, Some(Dialog::Folders(_)));
        let mut app = shop_app(|_| {});
        app.saved.projects.push(other.clone());
        app.saved.folders = vec![ScannedFolder::new("/wt")];
        app.open_folder(
            &ctx,
            ScannedFolder::new(other.as_path()),
        );
        assert_eq!(app.saved.active, Some(other));
        app.open_folder(&ctx, ScannedFolder::new("/wt"));
        assert!(
            !folders(&app),
            "the folder is in the list"
        );
        app.open_folder(&ctx, ScannedFolder::new("/new"));
        assert!(folders(&app));
        assert_eq!(
            app.saved.folders.len(),
            1,
            "\"Save\" adds it"
        );
        app.dialog = Some(Dialog::Options(Window::new(
            OptionsDialog::new(&app.saved.options),
        )));
        app.open_folder(&ctx, ScannedFolder::new("/new"));
        assert!(!folders(&app), "an open dialog stays");
    }

    #[test]
    fn open_folder_opens_a_new_or_a_hidden_repository_of_a_known_folder() {
        let dir = tempfile::tempdir().unwrap();
        let dev = folders_dialog::real(ScannedFolder::new(dir.path()));
        let [new, shop] = ["new", "shop"].map(|name| return ProjectPath::new(dev.as_path().join(name)));
        fs::create_dir_all(new.as_path().join(".git")).unwrap();
        fs::create_dir_all(shop.as_path().join(".git")).unwrap();
        fs::create_dir_all(dev.as_path().join("old")).unwrap();
        let ctx = egui::Context::default();
        let mut app = empty_app();
        app.saved.folders = vec![dev.clone()];
        app.saved.hidden = vec![shop.clone()];
        for project in [&new, &shop] {
            app.open_folder(
                &ctx,
                ScannedFolder::new(project.as_path()),
            );
            assert_eq!(app.saved.active.as_ref(), Some(project));
        }
        assert_eq!(app.saved.projects, [new, shop]);
        assert_eq!(app.saved.hidden, []);
        assert!(app.dialog.is_none());
        app.open_folder(
            &ctx,
            ScannedFolder::new(dev.as_path().join("old")),
        );
        assert!(
            app.dialog.is_some(),
            "it can have repositories"
        );
    }

    #[test]
    fn open_in_ide_gives_the_file_of_the_worktree_of_the_diff() {
        let folder = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|name| {
            let path = folder.path().join(name);
            fs::create_dir_all(&path).unwrap();
            return path;
        });
        fs::write(second.join("cart"), "").unwrap();
        let project = ProjectPath::new(first.clone());
        let snap = named_snapshot(&project);
        let mut app = empty_app();
        app.ide = Some(ide::tests::fake(folder.path()));
        let mut open = |place: &Path| {
            let change_set = ChangeSet::Unstaged(WorktreePath::new(place));
            app.diff = Some(open_diff(
                &project,
                change_set,
                changed_file("cart"),
            ));
            app.open_in_ide(&snap, LineNumber::parse(42));
        };
        open(&second);
        let file = second.join("cart");
        assert_eq!(
            ide::tests::opened(folder.path()),
            format!("--line 42 {}\n", file.display())
        );
        open(&first);
        assert_eq!(
            app.notifications.texts(),
            ["Cannot open the file: the file is not on the disk"]
        );
    }

    #[test]
    fn parent_hint_names_the_first_parent_of_a_merge() {
        assert_eq!(parent_hint(0, 1), "Parent");
        assert_eq!(parent_hint(0, 2), "First parent");
        assert_eq!(parent_hint(1, 2), "Parent 2");
    }

    #[test]
    fn person_text_has_the_email_only_when_there_is_one() {
        let texts = [
            ("ann@e.com", "Ann <ann@e.com>"),
            ("", "Ann"),
        ]
        .map(|(email, expected)| {
            let person = Person {
                email: email.to_owned(),
                name: "Ann".to_owned(),
            };
            return (
                person_text(&person),
                expected.to_owned(),
            );
        });
        for (text, expected) in texts {
            assert_eq!(text, expected);
        }
    }

    #[test]
    fn project_title_has_a_background_open_or_closed() {
        let project = ProjectPath::new("/project");
        for is_active in [false, true] {
            let window = title(&project, None, is_active, false);
            let wanted = title_fill(
                &window.ctx.global_style().visuals,
                is_active,
                false,
            );
            let has_fill = window.output().shapes.iter().any(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Rect(back)
                    if back.fill == wanted && back.rect.width() >= WINDOW.x);
            });
            assert!(has_fill, "{is_active}");
        }
    }

    #[test]
    fn project_title_has_a_fetch_button_only_with_a_remote() {
        let project = ProjectPath::new("/project");
        let local = title(&project, None, true, false);
        assert!(
            find_fetch(&local).is_none(),
            "no remote"
        );
        let mut fetching = title(&project, Some("fork"), true, true);
        let place = find_fetch(&fetching).unwrap();
        fetching.click_at(place);
        let waiting = fetching.state_mut().answers();
        assert!(
            matches!(
                waiting.as_slice(),
                [ProjectAction::Fetch]
            ),
            "a click waits for its turn"
        );
        let mut window = title(&project, Some("fork"), true, false);
        assert_eq!(
            find_fetch(&window),
            Some(place),
            "the word does not move"
        );
        window.click_at(place);
        let actions = window.state_mut().answers();
        assert!(
            matches!(
                actions.as_slice(),
                [ProjectAction::Fetch]
            ),
            "a click fetches"
        );
    }

    #[test]
    fn project_title_has_a_finger_only_on_what_a_click_does() {
        let project = ProjectPath::new("/project");
        let name = egui::pos2(20.0, 20.0);
        let mut closed = title(&project, Some("origin"), false, false);
        closed.move_to(name);
        assert_eq!(
            closed.cursor(),
            CursorIcon::PointingHand
        );
        closed.click_at(name);
        let actions = closed.state_mut().answers();
        assert_eq!(actions, [ProjectAction::Activate]);
        let mut open = title(&project, Some("origin"), true, false);
        open.move_to(name);
        assert_eq!(
            open.cursor(),
            CursorIcon::Grab,
            "only a drag"
        );
        open.click_at(name);
        assert_eq!(open.state_mut().answers(), []);
        for place in [
            open.center("hide"),
            find_fetch(&open).unwrap(),
        ] {
            open.move_to(place);
            assert_eq!(open.cursor(), CursorIcon::PointingHand);
        }
        // "hide" goes away with the pointer: the drag must stay
        open.drag(name, name + egui::vec2(0.0, 60.0));
        assert_eq!(open.cursor(), CursorIcon::Grabbing);
        assert!(egui::DragAndDrop::has_any_payload(
            &open.ctx
        ));
    }

    #[test]
    fn project_title_has_its_grip_at_the_middle_of_its_letters() {
        let project = ProjectPath::new("/project");
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut window = title(&project, Some("origin"), true, false);
            window.set_pixels_per_point(scale);
            window.move_to(egui::pos2(40.0, 20.0));
            let (grip, name) = (
                window.grip().unwrap(),
                window.rect("shop"),
            );
            let above = (grip.top() - name.top()) * scale;
            assert!(
                (-1.1..1.1).contains(&above),
                "{scale}: {above}"
            );
            // The tail of the "p" has 3 pixels at least: the grip ends over the line of the letters
            let below = (name.bottom() - grip.bottom()) * scale;
            assert!(below > 3.9, "{scale}: {below}");
        }
    }

    #[test]
    fn project_title_has_one_background_under_the_pointer() {
        let project = ProjectPath::new("/project");
        let mut closed = title(&project, Some("origin"), false, false);
        let hovered = closed.ctx.global_style().visuals.widgets.hovered;
        closed.move_to(egui::pos2(40.0, 20.0));
        for place in [
            closed.center("shop"),
            closed.center("hide"),
        ] {
            closed.move_to(place);
            let is_full = closed.output().shapes.iter().any(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Rect(back)
                    if back.fill == hovered.weak_bg_fill && back.rect.width() >= WINDOW.x);
            });
            assert!(is_full, "{place:?}");
        }
    }

    #[test]
    fn project_title_shows_its_words_when_they_are_useful() {
        let project = ProjectPath::new("/project");
        let words = |window: &Harness<'_, Tested<Loaded<Rc<RepoSnapshot>, LoadError>, ProjectAction>>| {
            return ["add origin", "hide"].map(|word| return window.has_text(word));
        };
        assert_eq!(
            words(&title(&project, None, true, false)),
            [true, false]
        );
        assert_eq!(
            words(&title(&project, None, false, false)),
            [false; 2]
        );
        let origin = Some("origin");
        let pointer = egui::pos2(20.0, 20.0);
        let mut closed = title(&project, origin, false, false);
        closed.move_to(pointer);
        assert_eq!(
            words(&closed),
            [false, true],
            "a closed project only hides"
        );
        let mut open = title(&project, origin, true, false);
        assert_eq!(words(&open), [false; 2]);
        open.move_to(pointer);
        assert_eq!(
            words(&open),
            [false, true],
            "under the pointer"
        );
        open.click_text("hide");
        let actions = open.state_mut().answers();
        assert!(matches!(
            actions.as_slice(),
            [ProjectAction::Hide]
        ));
    }

    #[test]
    fn project_title_shows_only_dragged_during_its_drag() {
        let project = ProjectPath::new("/project");
        let name = egui::pos2(20.0, 20.0);
        let words = ["fetch", "add origin", "hide", "dragged"];
        let shown = |window: &Harness<'_, Tested<Loaded<Rc<RepoSnapshot>, LoadError>, ProjectAction>>| {
            let texts = window.painted();
            return words.map(|word| {
                return texts.iter().any(|found| return found.text.contains(word));
            });
        };
        for is_active in [true, false] {
            // "fork" is a remote, but there is no origin: the open project has all the words
            let mut window = title(&project, Some("fork"), is_active, false);
            window.move_to(name);
            assert_eq!(
                shown(&window),
                [is_active, is_active, true, false]
            );
            let end = name + egui::vec2(0.0, 60.0);
            window.drag(name, end);
            assert_eq!(
                shown(&window),
                [false, false, false, true]
            );
            assert!(window.grip().is_some());
            window.release(end);
            window.move_to(name);
            assert_eq!(
                shown(&window),
                [is_active, is_active, true, false]
            );
        }
    }

    #[test]
    fn pull_asks_the_worker_or_opens_the_dialog() {
        let mut app = empty_app();
        let project = ProjectPath::new("/repo");
        let ready = Ok(empty_snapshot(&project));
        app.projects.receive(project.clone(), ready);
        let order = |rebase_onto: Option<&str>| {
            return PullOrder {
                branch: branch_name("feature"),
                rebase_onto: rebase_onto.map(ref_name),
            };
        };
        app.pull(project.clone(), order(None));
        assert!(
            app.dialog.is_none(),
            "no question to move forward"
        );
        app.pull(
            project,
            order(Some("refs/remotes/origin/feature")),
        );
        assert!(matches!(
            app.dialog,
            Some(Dialog::Rebase(_))
        ));
        assert_eq!(
            app.fetching.len(),
            1,
            "the dialog asks for its plan when it shows"
        );
    }

    fn rebase_plan() -> Plan {
        return Plan {
            branch: branch_name("shop-cart"),
            onto: ref_name("refs/heads/shop"),
            onto_tip: Oid::from_bytes(&[6; 20]).unwrap(),
            pushed: 0,
            skipped: Vec::new(),
            tip: Oid::from_bytes(&[4; 20]).unwrap(),
            written: vec!["Count the items".to_owned()],
        };
    }

    /// The project `shop` during a rebase of `shop-cart`.
    fn rebase_snapshot(has_conflict: bool) -> Box<RepoSnapshot> {
        let app = shop_app(|snap| {
            let cart = &mut snap.worktrees[1];
            cart.branch = None;
            cart.progress = Some(rebasing());
            if has_conflict {
                let mut file = changed_file("cart.rs");
                file.kind = ChangeKind::Conflicted { has_marks: true };
                cart.changes.unstaged = vec![file];
            }
            snap.graph.rows.push(graph::Row::default());
            snap.uncommitted = vec![Uncommitted {
                line_end: RowIndex::new(1),
                worktree: WorktreeIndex::new(1),
            }];
        });
        let snap = app.projects.snapshot(&ProjectPath::new(SHOP)).cloned();
        drop(app);
        return Box::new(Rc::into_inner(snap.unwrap()).unwrap());
    }

    fn rebasing() -> Progress {
        return Progress {
            branch: Some(branch_name("shop-cart")),
            commit: Some("Count the items".to_owned()),
            number: 2,
            onto: Some("shop".to_owned()),
            operation: Operation::Rebase,
            total: 3,
        };
    }

    fn receive(
        window: &mut Harness<'_, Tested<GitkreeApp, ()>>,
        response: Response,
    ) {
        window.state_mut().data.receive(response);
        window.run_ok();
    }

    #[test]
    fn receive_delete_plan_opens_no_dialog() {
        let mut app = empty_app();
        let project = &ProjectPath::new("/repo");
        let ready = Ok(empty_snapshot(project));
        app.projects.receive(project.clone(), ready);
        app.receive_delete_plan(
            project,
            &branch_name("fix"),
            Err(delete::Refusal::Head),
        );
        assert!(
            app.dialog.is_none(),
            "the user closed it"
        );
        app.open_dialog(
            project,
            Topic::DeleteBranch(branch_name("fix")),
        );
        assert!(
            matches!(app.dialog, Some(Dialog::Delete(_))),
            "at once"
        );
    }

    #[test]
    fn receive_diff_asks_the_blame_again_when_an_unstaged_text_changes() {
        let mut app = shop_app(|_| {});
        let project = ProjectPath::new(SHOP);
        let unstaged = ChangeSet::Unstaged(project.main_worktree());
        for (change_set, asked) in [
            (unstaged, [1, 0, 1]),
            (ChangeSet::Commit(oid(6)), [0; 3]),
        ] {
            let file = changed_file("cart");
            let mut diff = OpenDiff {
                blame: None,
                change_set: change_set.clone(),
                file: file.clone(),
                project: project.clone(),
                shown: true,
                state: Loaded::Loading,
                syntax: None,
                view: View::default(),
            };
            let order = blame::Order {
                source: blame::Source::Commit,
                start: HistoryStart {
                    commit: oid(6),
                    path: file.path.clone(),
                },
            };
            diff.blame = Some(FileBlame::new(Some(order)));
            app.diff = Some(diff);
            let counts = [
                FileDiff::SameText,
                FileDiff::SameText,
                FileDiff::Binary,
            ]
            .map(|text| {
                app.receive_diff(
                    &project,
                    &change_set,
                    &file,
                    View::default(),
                    Ok(text),
                );
                thread::sleep(Duration::from_millis(300));
                return iter::from_fn(|| return app.worker.next_response())
                    .filter(|response| return matches!(response, Response::Blame(..)))
                    .count();
            });
            assert_eq!(counts, asked, "{change_set:?}");
        }
    }

    #[test]
    fn receive_diff_asks_the_colors_again_only_when_the_text_can_change() {
        let mut app = shop_app(|_| {});
        let project = ProjectPath::new(SHOP);
        let text = |content: &str| {
            let line = Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved: false,
                kind: LineKind::Added,
                new_number: Some(1),
                old_number: None,
                text: content.to_owned(),
            };
            return FileDiff::Text(TextDiff {
                is_cut: false,
                lines: vec![line],
            });
        };
        let unstaged = ChangeSet::Unstaged(project.main_worktree());
        for (change_set, asked) in [
            (unstaged, [1, 0, 1, 0]),
            (ChangeSet::Commit(oid(6)), [1, 0, 0, 0]),
        ] {
            let file = changed_file("cart");
            app.diff = Some(OpenDiff {
                blame: None,
                change_set: change_set.clone(),
                file: file.clone(),
                project: project.clone(),
                shown: true,
                state: Loaded::Loading,
                syntax: None,
                view: View::default(),
            });
            let counts = [
                text("a"),
                text("a"),
                text("b"),
                FileDiff::Binary,
            ]
            .map(|diff| {
                app.receive_diff(
                    &project,
                    &change_set,
                    &file,
                    View::default(),
                    Ok(diff),
                );
                thread::sleep(Duration::from_millis(300));
                let count = iter::from_fn(|| return app.worker.next_response())
                    .filter(|response| return matches!(response, Response::Syntax(..)))
                    .count();
                app.receive_syntax(
                    &project,
                    &change_set,
                    &file,
                    Ok(Syntax::default()),
                );
                return count;
            });
            assert_eq!(counts, asked, "{change_set:?}");
        }
    }

    #[test]
    fn receive_pull_requests_keeps_the_known_ones_after_a_push_only() {
        let project = ProjectPath::new(SHOP);
        let shop = GitHubRepository::parse("git@github.com:ann/shop.git").unwrap();
        let read = |text: &str| {
            return Ok(Some(PullRequests::parse(
                shop.clone(),
                text,
            )));
        };
        let known = "1\trefs/heads/feat/cart\n1\trefs/pull/42/head";
        let moved = "2\trefs/heads/feat/cart\n1\trefs/pull/42/head";
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        let mut number = |after: After, result: Result<Option<PullRequests>, ReadError>| {
            app.receive(Response::PullRequests(
                project.clone(),
                after,
                result,
            ));
            let saved = after_restart(&app.saved);
            return saved
                .pull_requests
                .get(&project)
                .and_then(|found| return found.number(&branch_name("feat/cart")))
                .map(|found| return found.to_string());
        };
        let cart = Some("42".to_owned());
        assert_eq!(number(After::Fetch, read(known)), cart);
        assert_eq!(
            number(After::Push, read(moved)),
            cart,
            "GitHub is late"
        );
        let failed = Err(ReadError::Failed(
            "no network".to_owned(),
        ));
        assert_eq!(number(After::Fetch, failed), cart);
        assert_eq!(number(After::Fetch, Ok(None)), cart);
        assert_eq!(number(After::Fetch, read(moved)), None);
        app.receive(Response::PullRequests(
            ProjectPath::new("/removed"),
            After::Fetch,
            read(known),
        ));
        assert_eq!(app.saved.pull_requests.len(), 1);
        app.remove_project(&ProjectPath::new(SHOP));
        assert!(app.saved.pull_requests.is_empty());
    }

    #[test]
    fn receive_scan_keeps_the_order_the_hidden_ones_and_the_other_folders() {
        let [dev, work] = ["/dev-folder", "/work"].map(ScannedFolder::new);
        let [api, shop, new] = ["api", "shop", "new"].map(|name| return ProjectPath::new(dev.as_path().join(name)));
        let billing = ProjectPath::new("/work/billing");
        let mut app = empty_app();
        let scan = |shown: &mut GitkreeApp, found: &[&ProjectPath]| {
            let found = found.iter().copied().cloned().collect();
            shown.receive(Response::Scanned(
                dev.clone(),
                Ok(found),
            ));
        };
        scan(&mut app, &[&api]);
        assert_eq!(
            app.saved.projects,
            [],
            "the folder is not saved"
        );
        app.save_folders(vec![dev.clone(), work.clone()]);
        app.receive(Response::Scanned(
            work.clone(),
            Ok(vec![billing.clone()]),
        ));
        scan(&mut app, &[&api, &shop]);
        let listed = [&billing, &api, &shop].map(ProjectPath::clone);
        assert_eq!(app.saved.projects, listed);
        assert_eq!(
            app.saved.active,
            Some(billing.clone()),
            "the first one opens"
        );
        app.hide_project(api.clone());
        scan(&mut app, &[&api, &new, &shop]);
        let kept = [&billing, &shop, &new].map(ProjectPath::clone);
        assert_eq!(app.saved.projects, kept);
        let error = io::Error::from(io::ErrorKind::NotFound);
        let unread = scan::ReadError(dev.clone(), error);
        app.receive(Response::Scanned(
            dev.clone(),
            Err(unread),
        ));
        assert_eq!(
            app.saved.projects, kept,
            "the disk can come back"
        );
        scan(&mut app, &[&shop]);
        assert_eq!(
            app.saved.projects,
            [billing.clone(), shop]
        );
        assert_eq!(
            app.saved.hidden,
            [],
            "its folder is gone"
        );
        app.save_folders(vec![work]);
        assert_eq!(app.saved.projects, [billing]);
    }

    #[test]
    fn receive_switch_shows_the_worktree_that_has_the_branch() {
        let project = ProjectPath::new("/project");
        let mut snap = empty_snapshot(&project);
        snap.worktrees = ["/project", "/linked"]
            .map(|folder| {
                return WorktreeInfo {
                    branch: None,
                    changes: WorktreeStatus::default(),
                    head: None,
                    locked: false,
                    name: WorktreeName::new(folder.to_owned()),
                    path: WorktreePath::new(folder),
                    prunable: false,
                    progress: None,
                    versus_main: None,
                };
            })
            .to_vec();
        let linked = item("refs/heads/feat-w", Some(1));
        let tip = linked.tip;
        snap.items = vec![linked];
        let mut app = empty_app();
        app.projects.receive(project.clone(), Ok(snap));
        app.receive_switch(&project, &Ok(branch_name("feature")));
        assert_eq!(
            app.notifications.texts(),
            ["Switched to feature"]
        );
        let refused = SwitchError::CheckedOut(
            branch_name("feat-w"),
            WorktreePath::new("/linked"),
        );
        app.receive_switch(&project, &Err(refused));
        assert_eq!(
            app.selected,
            Some(ChangeSet::Commit(tip))
        );
        assert_eq!(
            app.notifications.texts().len(),
            2,
            "the refusal comes after the switch"
        );
    }

    #[test]
    fn row_masks_mark_the_first_parents_of_the_worktrees() {
        // `shop` is a merge of 2 and 5: 5 is not one of its first parents
        let mut snap = commit_menu::tests::snapshot();
        snap.worktrees.truncate(1);
        let active: Vec<_> = snap
            .commits
            .iter()
            .zip(row_masks(&snap))
            .filter(|(_, mask)| return mask & ACTIVE != 0)
            .map(|(commit, _)| return commit.oid)
            .collect();
        assert_eq!(
            active,
            [6, 2, 1].map(commit_menu::tests::oid)
        );
    }

    #[test]
    fn scan_on_focus_finds_a_new_repository_when_the_window_comes_back() {
        let dir = tempfile::TempDir::new().unwrap();
        let folder = folders_dialog::real(ScannedFolder::new(dir.path()));
        let mut app = empty_app();
        app.saved.folders = vec![folder.clone()];
        for (has_focus, name) in [
            (true, "api"),
            (false, "shop"),
            (true, "website"),
        ] {
            fs::create_dir_all(dir.path().join(name).join(".git")).unwrap();
            app.scan_on_focus(has_focus);
            app.scan_on_focus(has_focus);
            let is_scan = |response: &Response| {
                return matches!(response, Response::Scanned(path, Ok(found))
                    if *path == folder && found.last().is_some_and(|last| return last.as_path().ends_with(name)));
            };
            if has_focus {
                assert!(is_answered(&app, is_scan), "{name}");
            }
        }
    }

    /// The app with one project that has commits, and with what `change` puts in it.
    fn shop_app(change: impl FnOnce(&mut RepoSnapshot)) -> GitkreeApp {
        let project = ProjectPath::new(SHOP);
        let mut snap = named_snapshot(&project);
        snap.commits[1].refs = vec![RefLabel {
            kind: RefKind::LocalBranch,
            name: ref_name("refs/heads/fix/typo"),
        }];
        let mut remote = snap.items[0].clone();
        remote.key = item_key("refs/remotes/origin/new");
        remote.kind = ItemKind::RemoteBranch;
        snap.items.push(remote);
        for item in &mut snap.items {
            item.name = item.full_name().unwrap().short().to_owned();
        }
        snap.settings.remotes = vec![remote_name("origin")];
        change(&mut snap);
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        app.saved.active = Some(project.clone());
        app.receive(Response::Loaded(
            project,
            Box::new(snap),
        ));
        return app;
    }

    #[test]
    fn shows_diff_ties_the_diff_of_a_file_to_its_worktree() {
        let (here, other) = (
            ProjectPath::new("/here"),
            ProjectPath::new("/other"),
        );
        let worktree = Some(ChangeSet::Worktree(
            here.main_worktree(),
        ));
        assert!(shows_diff(
            worktree.as_ref(),
            &ChangeSet::Staged(here.main_worktree())
        ));
        assert!(shows_diff(
            worktree.as_ref(),
            &ChangeSet::Unstaged(here.main_worktree())
        ));
        assert!(!shows_diff(
            worktree.as_ref(),
            &ChangeSet::Unstaged(other.main_worktree())
        ));
        let commit = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        assert!(shows_diff(Some(&commit), &commit));
        assert!(!shows_diff(
            None,
            &ChangeSet::Staged(here.main_worktree())
        ));
    }

    #[test]
    fn sidebar_bar_has_the_same_space_on_its_two_sides() {
        let mut app = empty_app();
        app.saved.projects = vec![ProjectPath::new("/shop")];
        let window = paint(WINDOW, app, |ui, shown| {
            shown.sidebar(ui);
        });
        let folders = window.rect(&format!("{} Folders…", icons::FOLDERS));
        let [gear, menu] = [icons::OPTIONS, icons::MENU].map(|icon| return window.rect(icon));
        let name = window.rect("shop");
        assert!(
            (folders.left() - name.left()).abs() < 3.0,
            "{folders} {name}"
        );
        assert!(
            (WINDOW.x - gear.right() - sidebar::TITLE_LEFT).abs() < 2.0,
            "{gear}"
        );
        assert!(
            menu.right() < gear.left(),
            "{menu} {gear}"
        );
        assert!(
            folders.top() > name.bottom(),
            "at the bottom"
        );
        assert!((folders.center().y - gear.center().y).abs() < 1.0);
    }

    #[test]
    fn sidebar_filters_the_projects_with_the_keyboard() {
        let project = |name: &str| return ProjectPath::new(format!("/dev-folder/{name}"));
        let mut app = empty_app();
        app.saved.projects = ["shop", "billing-api", "Billing-web"].map(project).to_vec();
        app.saved.hidden = ["old-billing", "kata"].map(project).to_vec();
        app.saved.active = Some(project("shop"));
        let mut window = paint(WINDOW, app, |ui, shown| {
            shown.take_keys(ui.ctx());
            shown.sidebar(ui);
            shown.is_typing = ui.ctx().egui_wants_keyboard_input();
        });
        window.event(egui::Event::Text("bill".to_owned()));
        window.run_ok();
        assert!(
            window.has_text("shop"),
            "the field waits for its key"
        );
        window.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
        window.run_ok();
        window.event(egui::Event::Text("bill".to_owned()));
        window.run_ok();
        let has = |shown: &Harness<'_, Tested<GitkreeApp, ()>>, names: [&str; 5]| {
            return names.map(|name| return shown.has_text(name));
        };
        let (icon, name) = (
            window.rect(icons::SEARCH),
            window.rect("billing-api"),
        );
        assert!(
            (icon.left() - name.left()).abs() < 3.0,
            "{icon} {name}"
        );
        let names = [
            "shop",
            "billing-api",
            "Billing-web",
            "old-billing",
            "kata",
        ];
        assert_eq!(
            has(&window, names),
            [false, true, true, true, false]
        );
        window.press(egui::Key::Enter);
        let active = window.state().data.saved.active.clone();
        assert_eq!(
            active,
            Some(project("billing-api")),
            "the first one opens"
        );
        assert_eq!(
            has(&window, names),
            [false, true, true, true, false]
        );
        window.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
        window.run_ok();
        window.event(egui::Event::Text("zzz".to_owned()));
        window.run_ok();
        assert!(
            window.has_text(NOT_FOUND),
            "it takes the place of the text"
        );
        window.press(egui::Key::Escape);
        assert_eq!(
            has(&window, names),
            [true, true, true, false, false]
        );
    }

    #[test]
    fn sidebar_has_space_for_three_drop_buttons() {
        let window = paint(WINDOW, 0.0, |ui, text_w| {
            *text_w = button::width(ui, "delete branch") - 2.0 * theme::MEDIUM;
        });
        let gaps = 2.0 * theme::SMALL;
        let button_w = (SIDEBAR_MIN_W - theme::SECTION_MARGIN.sum().x - gaps) / 3.0;
        let space = button_w - window.state().data;
        assert!(space >= 2.0 * theme::TINY, "{space}");
    }

    #[test]
    fn sidebar_header_has_its_line_at_the_height_of_the_graph() {
        let mut snap = commit_menu::tests::snapshot();
        snap.graph.rows = vec![graph::Row::default(); snap.commits.len()];
        let first_line = |is_graph: bool| {
            let window = paint(WINDOW, empty_app(), |ui, app| {
                if is_graph {
                    // The margin of the center
                    ui.add_space(theme::PANEL_MARGIN.topf());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    app.graph(ui, &snap);
                    return;
                }
                app.sidebar(ui);
            });
            let lines = window.output().shapes.iter().filter_map(|clipped| {
                #[expect(clippy::wildcard_enum_match_arm, reason = "only a line has two points")]
                match &clipped.shape {
                    egui::Shape::LineSegment { points, .. } => {
                        let [start, end] = *points;
                        let is_flat = (start.y - end.y).abs() < 0.1 && end.x - start.x > 100.0;
                        return is_flat.then_some(start.y);
                    }
                    _ => return None,
                }
            });
            return lines.fold(f32::INFINITY, f32::min);
        };
        let [sidebar, graph] = [false, true].map(first_line);
        assert!(sidebar.is_finite());
        assert!(
            (sidebar - graph).abs() < 0.1,
            "{sidebar} {graph}"
        );
    }

    #[test]
    fn sidebar_moves_a_project_with_a_drag_of_its_title() {
        let [first, second, third] = ["/first", "/second", "/third"].map(ProjectPath::new);
        let mut app = empty_app();
        app.saved.projects = vec![
            first.clone(),
            second.clone(),
            third.clone(),
        ];
        let mut window = paint(WINDOW, app, |ui, shown| {
            shown.sidebar(ui);
        });
        let list = theme::PANEL_MARGIN.topf() + theme::HEADER_H;
        let end = egui::pos2(20.0, 200.0);
        window.drag(
            egui::pos2(20.0, list + theme::TITLE_H / 2.0),
            end,
        );
        window.release(end);
        let saved = &window.state().data.saved;
        assert_eq!(saved.projects, [second, third, first]);
        assert_eq!(
            saved.active, None,
            "a drag is not a click"
        );
    }

    #[test]
    fn sidebar_opens_only_the_active_project() {
        let [first, second, third] = ["/first", "/second", "/third"].map(ProjectPath::new);
        let mut app = empty_app();
        app.saved.projects = vec![
            first.clone(),
            second.clone(),
            third.clone(),
        ];
        app.saved.active = Some(first.clone());
        for project in [&first, &second, &third] {
            let mut snap = empty_snapshot(project);
            let name = project.as_path().file_name().unwrap().to_string_lossy();
            snap.name = format!("title-{name}");
            snap.items = vec![Item {
                divergence: None,
                is_rewritten: false,
                key: item_key(&format!("refs/heads/branch-{name}")),
                kind: ItemKind::LocalBranch,
                name: format!("branch-{name}"),
                tip: Oid::from_bytes(&[1; 20]).unwrap(),
                worktree: None,
            }];
            app.projects.receive(project.clone(), Ok(snap));
        }
        let mut window = paint(WINDOW, app, |ui, shown| {
            shown.sidebar(ui);
        });
        // Without the mark of the accordion
        let find = |shown: &Harness<'_, Tested<GitkreeApp, ()>>, wanted: &str| {
            return shown
                .painted()
                .iter()
                .find(|found| return found.text.ends_with(wanted))
                .map(|found| return found.rect.center());
        };
        assert!(
            find(&window, "branch-first").is_some(),
            "open"
        );
        assert!(
            find(&window, "branch-second").is_none(),
            "closed"
        );
        let title = find(&window, "title-second").unwrap();
        let gap = find(&window, "title-third").unwrap().y - title.y;
        assert!(
            gap > theme::TITLE_H - 1.0,
            "the rows of the open project do not bring the titles together: {gap}"
        );
        // Far from the text: the title takes the full width
        window.click_at(egui::pos2(20.0, title.y));
        let second_branch = find(&window, "branch-second");
        assert!(
            second_branch.is_some(),
            "the click opens it"
        );
        let first_branch = find(&window, "branch-first");
        assert!(
            first_branch.is_none(),
            "the other one closes"
        );
    }

    #[test]
    fn sidebar_panel_keeps_its_first_width_without_a_project() {
        let window = paint(
            WINDOW,
            (empty_app(), 0.0),
            |ui, (app, width)| {
                *width = app.sidebar_panel(ui, Frame::new());
            },
        );
        let width = window.state().data.1;
        assert!(
            (width - SIDEBAR_W).abs() < 2.0,
            "{width}"
        );
    }

    #[test]
    fn sidebar_panel_keeps_its_width_when_the_user_drags_the_scroll_bar() {
        let mut app = empty_app();
        app.saved.projects = (0..40_u8)
            .map(|name| return ProjectPath::new(format!("/project-{name}")))
            .collect();
        let mut window = paint(
            egui::vec2(1000.0, 500.0),
            app,
            |ui, shown| {
                shown.sidebar_panel(ui, Frame::new());
            },
        );
        let before = window.center("project-10").y;
        // The side of the bar that is near the border
        let list = theme::PANEL_MARGIN.topf() + theme::HEADER_H;
        let start = egui::pos2(
            SIDEBAR_W - SCROLL_GAP - 1.0,
            list + 10.0,
        );
        let end = start + egui::vec2(30.0, 40.0);
        window.drag(start, end);
        window.release(end);
        let chosen = window.state().data.saved.sidebar_w;
        assert_eq!(
            chosen, None,
            "the panel keeps its width"
        );
        assert!(
            window.center("project-10").y < before,
            "the list moves"
        );
    }

    #[test]
    fn sidebar_shows_the_open_project_when_the_search_ends() {
        let mut app = empty_app();
        app.saved.projects = (0..64_u8)
            .map(|name| return ProjectPath::new(format!("/project-{name}")))
            .collect();
        let mut window = paint(
            egui::vec2(1000.0, 500.0),
            app,
            |ui, shown| {
                shown.sidebar(ui);
            },
        );
        window.state_mut().data.filter.restart();
        window.run_ok();
        window.event(egui::Event::Text("ject-40".to_owned()));
        window.run_ok();
        window.click_text("project-40");
        window.click_text(icons::CLOSE);
        let list = theme::PANEL_MARGIN.topf() + theme::HEADER_H;
        let top = window.rect("project-40").top();
        assert!(
            (list..list + theme::TITLE_H).contains(&top),
            "{top}"
        );
        assert!(
            window.has_text("project-41"),
            "the list is full again"
        );
    }

    /// The number of the spinners on the screen.
    fn spinners(window: &Harness<'_, Tested<GitkreeApp, ()>>) -> usize {
        return window.query_all_by_role(Role::ProgressIndicator).count();
    }

    #[test]
    fn the_arrows_select_the_files_and_enter_shows_the_diff() {
        let project = ProjectPath::new("/project");
        let snap = changed_snapshot(
            &project,
            vec![changed_file("a"), changed_file("b")],
        );
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Worktree(
            project.main_worktree(),
        ));
        let state = |shown_app: &GitkreeApp| {
            return shown_app.diff.as_ref().map(|diff| {
                return (diff.file.path.clone(), diff.shown);
            });
        };
        app.navigate(&snap, Navigation::File(Step::Forward));
        assert_eq!(
            state(&app),
            Some((RepoFilePath::new("a"), false)),
            "selected, not shown"
        );
        assert!(app.reveals_file);
        app.navigate(&snap, Navigation::File(Step::Forward));
        app.navigate(&snap, Navigation::Toggle);
        assert_eq!(
            state(&app),
            Some((RepoFilePath::new("b"), true)),
            "shown"
        );
        app.navigate(&snap, Navigation::File(Step::Forward));
        app.navigate(&snap, Navigation::File(Step::Back));
        assert_eq!(
            state(&app),
            Some((RepoFilePath::new("a"), true)),
            "the diff follows"
        );
        app.hide_diff();
        assert_eq!(
            state(&app),
            Some((RepoFilePath::new("a"), false)),
            "Esc keeps the file"
        );
        app.toggle_diff(
            &project,
            ChangeSet::Unstaged(project.main_worktree()),
            changed_file("a"),
        );
        assert_eq!(
            state(&app),
            Some((RepoFilePath::new("a"), true)),
            "a click shows it again"
        );
    }

    #[test]
    fn the_arrows_up_and_down_select_the_rows_of_the_graph() {
        let project = ProjectPath::new("/project");
        let mut snap = changed_snapshot(&project, vec![changed_file("a")]);
        let (first, second) = (
            Oid::from_bytes(&[1; 20]).unwrap(),
            Oid::from_bytes(&[2; 20]).unwrap(),
        );
        snap.commits = vec![git_commit(first), git_commit(second)];
        snap.index = HashMap::from([
            (first, CommitIndex::new(0)),
            (second, CommitIndex::new(1)),
        ]);
        let worktree = ChangeSet::Worktree(project.main_worktree());
        let mut app = empty_app();
        app.navigate(&snap, Navigation::Row(Step::Forward));
        assert_eq!(
            app.selected,
            Some(worktree.clone()),
            "the first row"
        );
        app.navigate(&snap, Navigation::Row(Step::Back));
        assert_eq!(
            app.selected,
            Some(worktree),
            "no row before the first one"
        );
        app.navigate(&snap, Navigation::File(Step::Forward));
        app.navigate(&snap, Navigation::Row(Step::Forward));
        assert_eq!(
            app.selected,
            Some(ChangeSet::Commit(first))
        );
        assert_eq!(app.reveal_row, Some(RowIndex::new(1)));
        app.close_old_diff(Some(&snap));
        assert!(
            app.diff.is_none(),
            "a new row has no selected file"
        );
        app.navigate(&snap, Navigation::Row(Step::Forward));
        app.navigate(&snap, Navigation::Row(Step::Forward));
        assert_eq!(
            app.selected,
            Some(ChangeSet::Commit(second)),
            "no row after the last one"
        );
        let staged = ChangeSet::Staged(project.main_worktree());
        assert_eq!(
            next_row(&snap, Some(&staged), Step::Forward).map(|next| return next.row),
            Some(RowIndex::new(1))
        );
    }

    #[test]
    fn the_blame_shows_the_commit_of_each_group_of_lines() {
        let mut app = shop_app(|_| {});
        app.saved.blame = blame_column::Choice::Shown;
        let project = ProjectPath::new(SHOP);
        let (last, before) = (oid(6), oid(3));
        let cart = || return changed_file("cart");
        let change_set = ChangeSet::Commit(last);
        app.selected = Some(change_set.clone());
        app.select_file(
            &project,
            ListedFile {
                change_set: change_set.clone(),
                file: cart(),
            },
            true,
        );
        let line = |number: u32, kind: LineKind| {
            return Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved: false,
                kind,
                new_number: (kind != LineKind::Deleted).then_some(number),
                old_number: (kind != LineKind::Added).then_some(number),
                text: format!("line {number}"),
            };
        };
        let text = FileDiff::Text(TextDiff {
            is_cut: false,
            lines: vec![
                line(1, LineKind::Context),
                line(2, LineKind::Context),
                line(3, LineKind::Deleted),
                line(3, LineKind::Added),
                line(4, LineKind::Context),
            ],
        });
        let mut window = window(app);
        receive(
            &mut window,
            Response::Diff(
                project.clone(),
                change_set,
                cart(),
                View::default(),
                Ok(text),
            ),
        );
        let start = HistoryStart {
            commit: last,
            path: cart().path,
        };
        let version = |commit: Oid| {
            return Version { commit, file: cart() };
        };
        let blame = Blame {
            lines: vec![
                Some(before),
                Some(before),
                Some(last),
                Some(oid(99)),
            ],
            reads_new: true,
            versions: vec![version(before), version(last)],
        };
        let order = blame::Order {
            source: blame::Source::Commit,
            start,
        };
        receive(
            &mut window,
            Response::Blame(project, order, Ok(blame)),
        );
        for mode in [DiffMode::Split, DiffMode::Unified] {
            window.state_mut().data.saved.diff_mode = mode;
            window.run_ok();
            assert_eq!(
                window.rects("message 3").len(),
                1,
                "two lines, one title"
            );
            assert!(
                window.has_text("6363636"),
                "a commit that is not loaded"
            );
        }
        // The left panel must not hide the start of the diff
        for width in [900.0, 1000.0, 1100.0, 1200.0] {
            window.set_size(egui::vec2(width, 600.0));
            window.run_ok();
            for shown in [
                "cart",
                "message 3",
                icons::BLAME,
                icons::CLOSE,
            ] {
                assert!(
                    is_whole(&window, shown),
                    "{shown} at {width}"
                );
            }
        }
        window.set_size(egui::vec2(1000.0, 600.0));
        window.run_ok();
        window.click_text("message 3");
        let shown = &window.state().data;
        assert_eq!(
            shown.selected,
            Some(ChangeSet::Commit(before))
        );
        assert_eq!(
            shown.diff.as_ref().unwrap().file,
            cart()
        );
        window.click_text(icons::BLAME);
        assert_eq!(
            window.state().data.saved.blame,
            blame_column::Choice::Hidden
        );
        assert!(window.state().data.diff.as_ref().unwrap().blame.is_none());
    }

    #[test]
    fn the_commit_form_is_above_the_files_and_stays_at_its_place() {
        let project = ProjectPath::new("/repo");
        let many = numbered_files("file");
        let (stage_all, unstage_all) = (
            icons::stage_all(Action::Stage),
            icons::stage_all(Action::Unstage),
        );
        for unstaged in [Vec::new(), many.clone()] {
            let is_alone = unstaged.is_empty();
            let shown = (
                empty_app(),
                changed_snapshot(&project, unstaged),
            );
            let mut window = paint(
                egui::vec2(380.0, 700.0),
                shown,
                |ui, (app, snap)| {
                    app.worktree_details(ui, snap, &project.main_worktree());
                },
            );
            let before = window.center("Commit");
            window.state_mut().data.1.worktrees[0].changes.staged = many.clone();
            window.run();
            let place = window.center("Commit");
            assert_eq!(
                before, place,
                "a staged file does not move it"
            );
            assert!(place.x > 300.0, "on the right: {place}");
            let staged = window.center(unstage_all);
            assert!(
                place.y < staged.y && staged.y < 680.0,
                "under the form: {staged}"
            );
            assert!(
                (staged.x - place.x).abs() < 40.0,
                "on the right: {staged}"
            );
            match window.rects(stage_all).first() {
                None => assert!(is_alone, "the unstaged files show"),
                Some(first) => {
                    assert!(
                        first.center().y < staged.y,
                        "the unstaged files are first"
                    );
                }
            }
            let drafts = &mut window.state_mut().data.0.drafts;
            drafts.insert(
                project.main_worktree(),
                Draft::running(),
            );
            // A commit in progress has a spinner: its frames never stop
            window.run_ok();
            assert!(
                !window.has_text(unstage_all),
                "in progress"
            );
        }
    }

    #[test]
    fn the_diff_of_an_uncommitted_file_follows_the_worktree() {
        let project = ProjectPath::new("/project");
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Worktree(
            project.main_worktree(),
        ));
        let change_set = ChangeSet::Unstaged(project.main_worktree());
        app.toggle_diff(&project, change_set, changed_file("a"));
        let mut deleted = changed_file("a");
        deleted.kind = ChangeKind::Deleted;
        let snap = changed_snapshot(&project, vec![deleted]);
        app.close_old_diff(Some(&snap));
        app.receive_snapshot(&project, snap);
        let kind = app.diff.as_ref().map(|diff| return diff.file.kind);
        assert_eq!(
            kind,
            Some(ChangeKind::Deleted),
            "a new kind of change"
        );
        let other = changed_snapshot(&project, vec![changed_file("b")]);
        app.receive_snapshot(&project, other);
        assert!(
            app.diff.is_none(),
            "the file has no change any more"
        );
    }

    #[test]
    fn the_history_of_a_file_shows_the_diff_of_each_commit() {
        let mut window = window(shop_app(|_| {}));
        let project = ProjectPath::new(SHOP);
        let (last, before) = (oid(6), oid(3));
        window.state_mut().data.select_file(
            &project,
            ListedFile {
                change_set: ChangeSet::Commit(last),
                file: changed_file("cart"),
            },
            true,
        );
        window.state_mut().data.selected = Some(ChangeSet::Commit(last));
        window.run_ok();
        window.click_text(icons::HISTORY);
        let start = HistoryStart {
            commit: last,
            path: changed_file("cart").path,
        };
        let versions = [last, before, oid(99)].map(|commit| {
            return Version {
                commit,
                file: changed_file("cart"),
            };
        });
        let other = HistoryStart {
            commit: before,
            ..start.clone()
        };
        for (from, found) in [
            (start, versions.to_vec()),
            (other, Vec::new()),
        ] {
            receive(
                &mut window,
                Response::FileHistory(project.clone(), from, Ok(found)),
            );
        }
        let shown = |shown_window: &Harness<'_, Tested<GitkreeApp, ()>>| {
            let app = &shown_window.state().data;
            let diff = app.diff.as_ref().unwrap();
            assert_eq!(
                app.selected.as_ref(),
                Some(&diff.change_set)
            );
            assert!(diff.shown && app.history.is_some());
            return graph_view::selected_commit(&diff.change_set).unwrap();
        };
        window.click_text("message 3");
        assert_eq!(shown(&window), before);
        window.press(egui::Key::ArrowUp);
        assert_eq!(shown(&window), last);
        window.press(egui::Key::ArrowUp);
        assert_eq!(shown(&window), last, "no round");
        window.press(egui::Key::ArrowDown);
        window.press(egui::Key::ArrowDown);
        assert_eq!(
            shown(&window),
            before,
            "the next commit is not loaded"
        );
        window.state_mut().data.select_file(
            &project,
            ListedFile {
                change_set: ChangeSet::Commit(before),
                file: changed_file("form"),
            },
            true,
        );
        let history = window.state().data.history.as_ref().unwrap();
        assert_eq!(
            history.start,
            Some(HistoryStart {
                commit: before,
                path: changed_file("form").path,
            }),
            "the history of the other file"
        );
        window.run_ok();
        window.click_text(icons::HISTORY);
        assert!(window.state().data.history.is_none());
    }

    #[test]
    fn the_ide_has_a_button_only_for_a_file_of_the_disk() {
        let project = ProjectPath::new(SHOP);
        let worktree = || return ChangeSet::Unstaged(project.main_worktree());
        let commit = ChangeSet::Commit(oid(6));
        let narrow = 340.0;
        for (change_set, kind, has_ide, width, is_shown) in [
            (
                worktree(),
                ChangeKind::Modified,
                true,
                WINDOW.x,
                true,
            ),
            (
                worktree(),
                ChangeKind::Modified,
                true,
                narrow,
                true,
            ),
            (
                worktree(),
                ChangeKind::Modified,
                false,
                WINDOW.x,
                false,
            ),
            (
                worktree(),
                ChangeKind::Deleted,
                true,
                WINDOW.x,
                false,
            ),
            (
                commit,
                ChangeKind::Modified,
                true,
                WINDOW.x,
                false,
            ),
        ] {
            let file = ChangedFile {
                kind,
                ..changed_file("cart")
            };
            let mut diff = open_diff(&project, change_set, file);
            let lines = vec![Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved: false,
                kind: LineKind::Added,
                new_number: Some(42),
                old_number: None,
                text: "text".to_owned(),
            }];
            let text = FileDiff::Text(TextDiff { is_cut: false, lines });
            diff.state = Loaded::of(Ok(DiffText::new(text)));
            let snap = named_snapshot(&project);
            // The two sizes have a different place for the button
            let size = egui::vec2(width, WINDOW.y);
            let mut window = show(
                size,
                Persisted::default(),
                move |ui, saved| {
                    let shown = ShownDiff {
                        commits: 0,
                        diff: &diff,
                        has_ide,
                        history: None,
                        snap: &snap,
                    };
                    return diff_panel(ui, &shown, saved);
                },
            );
            assert_eq!(
                window.has_text(icons::OPEN_IN_IDE),
                is_shown
            );
            if !is_shown {
                continue;
            }
            let button = window.rect(icons::OPEN_IN_IDE);
            assert!(
                button.left() > width - DIFF_TOOLS_W,
                "{button}"
            );
            let is_with_name = button.y_range().contains(window.rect("cart").center().y);
            assert!(is_with_name, "{button}");
            window.move_to(button.center());
            assert!(window.has_text("Open in IntelliJ IDEA, line 42"));
            window.click_at(button.center());
            let clicks = window.state_mut().answers();
            assert!(matches!(
                clicks.as_slice(),
                [DiffClick::OpenInIde(Some(line))] if line.to_string() == "42"
            ));
        }
    }

    #[test]
    fn the_long_lines_have_a_toggle_in_the_bar_of_a_diff() {
        let mut window = paint(
            WINDOW,
            Persisted::default(),
            |ui, saved| {
                // As in the bar: from the right
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |bar| {
                        diff_tools(bar, saved, false);
                    },
                );
            },
        );
        for lines in [LongLines::Wrapped, LongLines::Scrolled] {
            window.click_text(icons::WRAP);
            assert_eq!(window.state().data.long_lines, lines);
        }
    }

    #[test]
    fn the_menu_of_a_commit_changes_the_history_or_opens_a_dialog() {
        let mut window = window(shop_app(|_| {}));
        let mut choose = |action: &str| {
            // The title of the details is painted before the graph
            let row = window.rects("message 3").last().unwrap().center();
            window.press_button(row, egui::PointerButton::Secondary);
            window.click_text(action);
        };
        choose("Move up");
        choose("Revert…");
        let app = &window.state().data;
        assert!(matches!(
            app.dialog,
            Some(Dialog::Rewrite(_))
        ));
        let is_asked = is_answered(app, |response| {
            return matches!(response, Response::Rewritten(project, order, Err(_))
                if project.as_path() == Path::new(SHOP) && matches!(order.edit, Edit::MoveUp(_)));
        });
        assert!(is_asked);
    }

    #[test]
    fn the_moved_lines_have_a_toggle_in_the_bar_of_a_diff() {
        let mut window = paint(
            WINDOW,
            Persisted::default(),
            |ui, saved| {
                // As in the bar: from the right
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |bar| {
                        diff_tools(bar, saved, false);
                    },
                );
            },
        );
        for is_on in [true, false] {
            window.click_text(icons::MOVED_LINES);
            assert_eq!(window.state().data.dims_moved, is_on);
        }
    }

    #[test]
    fn the_saved_projects_are_plain_texts() {
        let saved = SavedText(Some(
            "(active:Some(\"/b\"),projects:[\"/a\",\"/b\"])".to_owned(),
        ));
        let read: Persisted = eframe::get_value(&saved, eframe::APP_KEY).unwrap();
        let [first, second] = ["/a", "/b"].map(ProjectPath::new);
        assert_eq!(read.active.as_ref(), Some(&second));
        assert_eq!(read.projects, [first, second]);
        let mut written = SavedText::default();
        eframe::set_value(&mut written, eframe::APP_KEY, &read);
        let text = written.0.unwrap();
        assert!(
            text.contains("projects:[\"/a\",\"/b\"]"),
            "{text}"
        );
    }

    #[test]
    fn the_search_goes_from_a_commit_to_the_next_one() {
        let mut window = window(shop_app(|snap| {
            snap.commits[1].summary = "Fix the cart".to_owned();
            snap.commits[4].description = "For the cart".to_owned();
        }));
        let tips = [1, 4].map(|at| {
            let snap = window.state().data.active_snapshot().unwrap();
            return Some(ChangeSet::Commit(snap.commits[at].oid));
        });
        let [first, second] = tips;
        window.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
        window.run_ok();
        assert!(
            !window.has_text("branch"),
            "the search takes the place of the titles"
        );
        window.event(egui::Event::Text("cart".to_owned()));
        window.run_ok();
        assert_eq!(window.state().data.selected, first);
        assert!(
            window.has_text("1 / 2"),
            "{:#?}",
            window.painted()
        );
        window.press(egui::Key::Enter);
        assert_eq!(window.state().data.selected, second);
        assert!(window.has_text("2 / 2"));
        window.press(egui::Key::ArrowDown);
        assert_eq!(
            window.state().data.selected,
            first,
            "the search goes round"
        );
        window.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
        window.run_ok();
        assert_eq!(window.state().data.selected, second);
        window.click_text(icons::NEXT);
        assert_eq!(window.state().data.selected, first);
        window.event(egui::Event::Text("zzz".to_owned()));
        window.run_ok();
        assert!(
            window.has_text("0 / 0 in 6 commits"),
            "the field has the focus again"
        );
        assert_eq!(window.state().data.selected, first);
        window.press(egui::Key::Escape);
        assert!(window.has_text("branch"));
        assert_eq!(
            window.state().data.selected,
            first,
            "the commit stays selected"
        );
    }

    #[test]
    fn the_search_leaves_a_selection_of_several_commits() {
        let mut window = window(shop_app(|_| {}));
        window.click_text("message 6");
        let last = window.center("message 4");
        window.event(egui::Event::ModifiersChanged(
            egui::Modifiers::COMMAND,
        ));
        window.click_at(last);
        window.event(egui::Event::ModifiersChanged(
            egui::Modifiers::NONE,
        ));
        assert_eq!(window.state().data.marked.len(), 2);
        // The first one is in the field of the projects
        let search = window.rects(icons::SEARCH)[1].center();
        window.click_at(search);
        window.event(egui::Event::Text(
            "message 6".to_owned(),
        ));
        window.run_ok();
        assert_eq!(window.state().data.marked, []);
    }

    #[test]
    fn the_search_opens_over_a_diff_and_selects_its_old_text() {
        let mut window = window(shop_app(|_| {}));
        // The first one is in the field of the projects
        let search = window.rects(icons::SEARCH)[1].center();
        window.click_at(search);
        window.event(egui::Event::Text(
            "message 3".to_owned(),
        ));
        window.run_ok();
        assert!(window.has_text("1 / 1"));
        window.click_text("message 5");
        assert!(window.has_text("– / 1"));
        window.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
        window.run_ok();
        window.event(egui::Event::Text("message".to_owned()));
        window.run_ok();
        assert!(
            window.has_text("2 / 6"),
            "{:#?}",
            window.painted()
        );
        window.click_text(icons::CLOSE);
        assert!(window.state().data.search.is_none());
    }

    #[test]
    fn the_smallest_window_shows_the_files() {
        // The window without the footer and the margins of the panel
        let size = egui::vec2(360.0, 440.0);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let visible = |window: &Harness<'_, Tested<GitkreeApp, ()>>| {
            return window
                .painted()
                .into_iter()
                .filter(|found| {
                    return found.clip.contains_rect(found.rect) && screen.contains_rect(found.rect);
                })
                .map(|found| return found.text)
                .collect::<Vec<_>>();
        };
        let mut app = empty_app();
        let mut snap = commit_menu::tests::snapshot();
        let commit = snap.commits.first_mut().unwrap();
        commit.description = "a line\n".repeat(200);
        let oid = commit.oid;
        app.files = Some(CommitFiles {
            project: snap.path.clone(),
            range: CommitRange::one(oid),
            state: Loaded::Ready(numbered_files("cart")),
        });
        let details = visible(&paint(size, app, |ui, shown| {
            shown.commit_details(ui, &snap, oid);
        }));
        assert!(
            details.iter().any(|text| return text == "cart0"),
            "{details:?}"
        );

        let project = ProjectPath::new("/repo");
        let mut changed = changed_snapshot(&project, numbered_files("a"));
        changed.worktrees[0].changes.staged = numbered_files("b");
        let mut drafted = empty_app();
        drafted.drafts.insert(project.main_worktree(), Draft::long());
        let lists = visible(&paint(size, drafted, |ui, shown| {
            shown.worktree_details(ui, &changed, &project.main_worktree());
        }));
        for wanted in ["a0", "b0", "Commit"] {
            assert!(
                lists.iter().any(|text| return text == wanted),
                "{wanted}: {lists:?}"
            );
        }
    }

    #[test]
    fn the_spinner_turns_until_the_end_of_the_last_operation() {
        let mut app = empty_app();
        let [shop, other] = ["/wt/shop", "/wt/other"].map(ProjectPath::new);
        for project in [&shop, &other, &shop] {
            app.run(project, ProjectAction::Fetch);
        }
        app.run(
            &shop,
            ProjectAction::Push(branch_name("feat/login")),
        );
        for _ in 0..3_u8 {
            assert!(app.fetching.contains(&shop));
            app.receive(Response::NetworkEnded(shop.clone()));
        }
        assert_eq!(app.fetching, [other]);
        app.receive(Response::NetworkEnded(shop));
        assert_eq!(
            app.fetching.len(),
            1,
            "an unknown end changes nothing"
        );
    }

    /// The title of a project with this remote.
    #[test]
    fn the_title_and_its_pencil_open_the_edit() {
        for summary in ["short", &"a long title ".repeat(20)] {
            let mut snap = commit_menu::tests::snapshot();
            // The commit 3 of the branch shop-cart
            let commit = &mut snap.commits[3];
            summary.clone_into(&mut commit.summary);
            let oid = commit.oid;
            let mut window = paint(
                egui::vec2(360.0, 600.0),
                empty_app(),
                |ui, app| {
                    app.commit_details(ui, &snap, oid);
                },
            );
            for part in [summary, icons::EDIT] {
                window.click_text(part);
                assert!(
                    window.state().data.edit.is_some(),
                    "{part}"
                );
                window.state_mut().data.edit = None;
                window.run_ok();
            }
        }
    }

    fn title<'path>(
        project: &'path ProjectPath,
        remote: Option<&str>,
        is_active: bool,
        is_fetching: bool,
    ) -> Harness<'path, Tested<Loaded<Rc<RepoSnapshot>, LoadError>, ProjectAction>> {
        let mut snap = empty_snapshot(project);
        "shop".clone_into(&mut snap.name);
        snap.settings.remotes = remote.map(remote_name).into_iter().collect();
        return show(
            WINDOW,
            Loaded::Ready(Rc::from(snap)),
            move |ui, state| {
                return project_title(
                    ui,
                    project,
                    Some(state),
                    is_active,
                    is_fetching,
                    None,
                );
            },
        );
    }

    #[test]
    fn uncommitted_rows_have_the_name_of_the_item_and_the_color_of_its_branch() {
        let mut snap = changed_snapshot(
            &ProjectPath::new("/project"),
            vec![changed_file("a")],
        );
        snap.items.insert(0, item("dev", None));
        let visuals = egui::Visuals::dark();
        let rows: Vec<_> = uncommitted_rows(&snap, &visuals)
            .iter()
            .map(|row| {
                return (
                    row.name.to_owned(),
                    row.color,
                    row.count,
                );
            })
            .collect();
        // The last commit of the worktree is not in a branch: gray
        let gray = visuals.weak_text_color();
        assert_eq!(rows, [("main".to_owned(), gray, 1)]);
    }

    /// A list whose rows have the two buttons.
    const fn unstaged_list(change_set: &ChangeSet) -> FileList<'_> {
        return FileList {
            action: Some(Action::Stage),
            change_set,
            counts: None,
            files: &[],
            has_all: true,
            has_discard: true,
            max_height: f32::INFINITY,
            reveals_open: false,
            title: "Not staged",
        };
    }

    /// The full window of the app.
    fn window(app: GitkreeApp) -> Harness<'static, Tested<GitkreeApp, ()>> {
        return paint(
            egui::vec2(1200.0, 800.0),
            app,
            |ui, shown| {
                shown.ui(ui, &mut eframe::Frame::_new_kittest());
            },
        );
    }
}
