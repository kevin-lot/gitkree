//! Background thread: loads the repositories, so that the UI never blocks.
//! It reads the followed project at an interval: nothing watches the files of its worktrees.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::io;
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use eframe::egui;
use notify::Config;
use notify::EventKindMask;
use notify::RecommendedWatcher;
use notify::RecursiveMode;
use notify::Watcher as _;

use git2::Oid;
use gitkree_core::blame;
use gitkree_core::blame::Blame;
use gitkree_core::changes;
use gitkree_core::changes::ChangeSet;
use gitkree_core::changes::ChangedFile;
use gitkree_core::changes::CommitRange;
use gitkree_core::changes::FilesError;
use gitkree_core::changes::WorktreeStatus;
use gitkree_core::checkout;
use gitkree_core::checkout::Start;
use gitkree_core::checkout::SwitchError;
use gitkree_core::commit;
use gitkree_core::delete;
use gitkree_core::delete_remote_branch;
use gitkree_core::discard;
use gitkree_core::fetch;
use gitkree_core::file_diff;
use gitkree_core::file_diff::DiffError;
use gitkree_core::file_diff::FileDiff;
use gitkree_core::file_diff::View;
use gitkree_core::file_history;
use gitkree_core::file_history::Version;
use gitkree_core::git;
use gitkree_core::git::LoadError;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::git_command;
use gitkree_core::git_command::GitCommand;
use gitkree_core::git_program::RunError;
use gitkree_core::line_counts;
use gitkree_core::line_counts::LineCounts;
use gitkree_core::names::BranchName;
use gitkree_core::names::ORIGIN;
use gitkree_core::names::RefName;
use gitkree_core::pick;
use gitkree_core::pick::Picked;
use gitkree_core::pull;
use gitkree_core::pull_request;
use gitkree_core::pull_request::After;
use gitkree_core::pull_request::PullRequests;
use gitkree_core::pull_request::ReadError;
use gitkree_core::push;
use gitkree_core::push::ForcePlan;
use gitkree_core::rebase;
use gitkree_core::rebase::Plan;
use gitkree_core::rebase::Rebased;
use gitkree_core::rebase::Refusal;
use gitkree_core::reset;
use gitkree_core::reset::Order;
use gitkree_core::resolve;
use gitkree_core::rewrite;
use gitkree_core::scan;
use gitkree_core::settings;
use gitkree_core::settings::Change;
use gitkree_core::settings::WriteError;
use gitkree_core::stage;
use gitkree_core::stash;
use gitkree_core::syntax;
use gitkree_core::syntax::Syntax;
use gitkree_core::tag;
use gitkree_core::undo;
use gitkree_core::worktree;
use gitkree_exit::OrError as _;

use crate::console;
use crate::network_queues::NetworkQueues;
use gitkree_core::paths::GitFolder;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::RepoFilePath;
use gitkree_core::paths::ScannedFolder;
use gitkree_core::paths::WorktreePath;

/// The time between two reads of the worktrees of the followed project.
const CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// Time to group file events (one `git commit` makes tens of them).
const DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Debug, PartialEq)]
pub(crate) enum Request {
    /// Create a worktree of this repository: where it starts, and the folder.
    AddWorktree(ProjectPath, Start, WorktreePath),
    /// Find the commit of each line of a file of this repository.
    Blame(ProjectPath, blame::Order),
    /// Commit the staged files of a worktree of this repository.
    Commit(ProjectPath, WorktreePath, commit::Order),
    /// Delete a local branch of this repository: its short name, and the last commit that the user
    /// confirmed.
    DeleteBranch(ProjectPath, BranchName, Oid),
    /// Do the deletion of a branch of a remote that the user confirmed.
    DeleteOnRemote(ProjectPath, delete_remote_branch::Plan),
    /// Delete a tag of this repository, on its remote first.
    DeleteTag(ProjectPath, tag::Deletion),
    /// Read the diff of a file of a change set of this repository.
    Diff(
        ProjectPath,
        ChangeSet,
        ChangedFile,
        View,
    ),
    /// Discard the changes of a file of a worktree of this repository.
    Discard(ProjectPath, discard::Order),
    /// Fetch the remotes of this repository.
    Fetch(ProjectPath, Trigger),
    /// Read the commits that change a file of this repository. It stops the read of the request before.
    FileHistory(ProjectPath, file_history::Start),
    /// Read the files that commits of this repository change together.
    Files(ProjectPath, CommitRange),
    /// Read the worktrees of this repository now, then at a regular interval. It replaces the one
    /// before.
    Follow(Option<ProjectPath>),
    /// Do the force push that the user confirmed.
    ForcePush(ProjectPath, ForcePlan),
    /// Stop watching this repository.
    Forget(ProjectPath),
    /// Load this number of commits at most, from the next load of each repository.
    LimitHistory(usize),
    /// Count the lines of the files of change sets of this repository. It stops the count of the request before.
    LineCounts(ProjectPath, Vec<ChangeSet>),
    /// Load (or load again) the repository at this path.
    Load(ProjectPath),
    /// Apply commits of this repository on a local branch, the oldest first.
    Pick(ProjectPath, Vec<Oid>, BranchName),
    /// Tell what the deletion of a local branch of this repository loses.
    PlanDelete(ProjectPath, BranchName),
    /// Fetch the remote of the branch, then tell what its deletion loses.
    PlanDeleteOnRemote(
        ProjectPath,
        delete_remote_branch::Target,
    ),
    /// Tell what the force push of a local branch of this repository replaces.
    PlanForce(ProjectPath, BranchName),
    /// Fetch the remote of the upstream, then tell what the rebase of a local branch onto its upstream
    /// does: the short name of the branch, and the full name of the upstream.
    PlanPull(ProjectPath, BranchName, RefName),
    /// Tell what the rebase of a local branch of this repository does: its short name, and the full
    /// name of the other branch.
    PlanRebase(ProjectPath, BranchName, RefName),
    /// Forget a linked worktree of this repository whose folder is missing.
    Prune(ProjectPath, WorktreePath),
    /// Fetch the remote of the upstream, then move a local branch of this repository forward to it: its short
    /// name.
    Pull(ProjectPath, BranchName),
    /// Push a local branch of this repository to its upstream.
    Push(ProjectPath, BranchName),
    /// Do the rebase that the user confirmed.
    Rebase(ProjectPath, Plan),
    /// Remove a linked worktree of this repository: its folder.
    RemoveWorktree(ProjectPath, WorktreePath),
    /// Do the soft reset that the user confirmed.
    Reset(ProjectPath, Order),
    /// Do a step of a rebase or of a stash that has a conflict.
    Resolve(ProjectPath, resolve::Order),
    /// Change the history of a local branch.
    Rewrite(ProjectPath, rewrite::Order),
    /// Find the repositories of a folder.
    Scan(ScannedFolder),
    /// Write a setting of this repository.
    Set(ProjectPath, Change),
    /// Change the index of a worktree of this repository.
    Stage(ProjectPath, stage::Order),
    /// Do something with a stash.
    Stash(ProjectPath, stash::Order),
    /// Switch a worktree of this repository to a branch: the folder of the worktree, and the full
    /// name of the branch.
    Switch(ProjectPath, WorktreePath, RefName),
    /// Read the words of a file of a change set that have a color. It stops the read of the request before.
    Syntax(ProjectPath, ChangeSet, ChangedFile),
    /// Create a tag, and push it when it has a remote.
    Tag(ProjectPath, tag::Order),
    /// Put a local branch back where it was before an action.
    Undo(ProjectPath, undo::Order),
}

impl Request {
    /// The project of an operation that waits for its turn, because it uses the network. None for the other requests.
    pub(crate) const fn network_project(&self) -> Option<&ProjectPath> {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "the other requests do not use the network"
        )]
        match self {
            Self::DeleteOnRemote(project, _)
            | Self::DeleteTag(project, tag::Deletion { remote: Some(_), .. })
            | Self::Fetch(project, _)
            | Self::ForcePush(project, _)
            | Self::PlanDeleteOnRemote(project, _)
            | Self::PlanPull(project, ..)
            | Self::Pull(project, _)
            | Self::Push(project, _)
            | Self::Tag(project, tag::Order { remote: Some(_), .. }) => return Some(project),
            _ => return None,
        }
    }
}

pub(crate) enum Response {
    /// The new worktree of this repository, or the error.
    Added(
        ProjectPath,
        Result<AddedWorktree, SwitchError>,
    ),
    /// The commit of each line of a file of this repository, or the error.
    Blame(
        ProjectPath,
        blame::Order,
        Result<Blame, FilesError>,
    ),
    /// The worktrees of the followed repository are read: the text of their files can be different.
    Checked(ProjectPath),
    /// The commit of a worktree of this repository, or the refusal.
    Committed(
        ProjectPath,
        WorktreePath,
        Result<commit::Created, commit::Refusal>,
    ),
    /// What the deletion of a local branch of this repository loses: its short name, and the commits or
    /// the refusal.
    DeletePlanned(
        ProjectPath,
        BranchName,
        Result<delete::Unmerged, delete::Refusal>,
    ),
    /// What the deletion of a branch of a remote loses, or why it is refused.
    DeletePlannedOnRemote(
        ProjectPath,
        delete_remote_branch::Target,
        Result<delete_remote_branch::Plan, delete_remote_branch::Refusal>,
    ),
    /// The deletion of a local branch of this repository: its short name, and its last commit or the
    /// refusal.
    Deleted(
        ProjectPath,
        BranchName,
        Result<Oid, delete::Refusal>,
    ),
    /// The deletion of a branch of a remote is done, or is refused.
    DeletedOnRemote(
        ProjectPath,
        delete_remote_branch::Plan,
        Result<(), delete_remote_branch::Refusal>,
    ),
    /// The deletion of a tag, and the object that it had or the refusal.
    DeletedTag(
        ProjectPath,
        tag::Deletion,
        Result<Oid, tag::Refusal>,
    ),
    /// The diff of a file of a change set of this repository, or the error.
    Diff(
        ProjectPath,
        ChangeSet,
        ChangedFile,
        View,
        Result<FileDiff, DiffError>,
    ),
    /// The changes of a file of this repository are discarded, or the refusal.
    Discarded(
        ProjectPath,
        RepoFilePath,
        Result<(), discard::Refusal>,
    ),
    Failed(ProjectPath, LoadError),
    /// The fetch of the remotes of this repository: the number of their branches that changed, or the
    /// refusal.
    Fetched(
        ProjectPath,
        Trigger,
        Result<fetch::Changed, fetch::Refusal>,
    ),
    /// The commits that change a file of this repository, the last one first, or the error.
    FileHistory(
        ProjectPath,
        file_history::Start,
        Result<Vec<Version>, FilesError>,
    ),
    /// The files that commits of this repository change together, or the error.
    Files(
        ProjectPath,
        CommitRange,
        Result<Vec<ChangedFile>, FilesError>,
    ),
    /// What the force push of a local branch replaces, or why it is refused.
    ForcePlanned(
        ProjectPath,
        BranchName,
        Result<ForcePlan, push::Refusal>,
    ),
    /// The force push of the plan is done, or is refused.
    Forced(
        ProjectPath,
        ForcePlan,
        Result<(), push::Refusal>,
    ),
    /// The counts of the lines of change sets, or the error.
    LineCounts(
        Vec<ChangeSet>,
        Result<HashMap<ChangeSet, LineCounts>, FilesError>,
    ),
    /// The requested path, and the result.
    Loaded(ProjectPath, Box<RepoSnapshot>),
    /// An operation that uses the network is at its end, after its response: see [`Request::network_project`].
    NetworkEnded(ProjectPath),
    /// The cherry-pick of commits of this repository on a branch: its short name, and the result.
    Picked(
        ProjectPath,
        Vec<Oid>,
        BranchName,
        Result<Picked, pick::Refusal>,
    ),
    /// The plan of a rebase: the repository, the branch and the other branch of the request.
    Planned(
        ProjectPath,
        BranchName,
        RefName,
        Result<Plan, Refusal>,
    ),
    /// The prune of a linked worktree of this repository: its folder, and the result.
    Pruned(
        ProjectPath,
        WorktreePath,
        Result<(), worktree::Refusal>,
    ),
    /// The plan of a pull with a rebase: the project, the branch, its upstream, and the plan or the
    /// refusal.
    PullPlanned(
        ProjectPath,
        BranchName,
        RefName,
        Result<Plan, pull::Refusal>,
    ),
    /// The pull requests of this repository, or the error. None when its `origin` is not on GitHub.
    PullRequests(
        ProjectPath,
        After,
        Result<Option<PullRequests>, ReadError>,
    ),
    /// The pull of a local branch of this repository: its short name, and what it did or the refusal.
    Pulled(
        ProjectPath,
        BranchName,
        Result<pull::Pulled, pull::Refusal>,
    ),
    /// The push of a local branch of this repository: its short name, and the number of the pushed commits
    /// or the refusal.
    Pushed(
        ProjectPath,
        BranchName,
        Result<usize, push::Refusal>,
    ),
    /// The last `git` commands of this repository, or the equivalent of what libgit2 did.
    Ran(ProjectPath, Vec<GitCommand>),
    /// The rebase of a plan, and what it did.
    Rebased(
        ProjectPath,
        Plan,
        Result<Rebased, Refusal>,
    ),
    /// The removal of a linked worktree of this repository: its folder, and the result.
    Removed(
        ProjectPath,
        WorktreePath,
        Result<(), worktree::Refusal>,
    ),
    /// The soft reset of an order, and its result.
    Reset(
        ProjectPath,
        Order,
        Result<(), reset::Refusal>,
    ),
    /// A step of a rebase or of a stash that has a conflict, and what it did.
    Resolved(
        ProjectPath,
        resolve::Order,
        Result<resolve::Outcome, resolve::Refusal>,
    ),
    /// The change in the history of a branch: its new last commit, or the refusal.
    Rewritten(
        ProjectPath,
        rewrite::Order,
        Result<Oid, rewrite::Refusal>,
    ),
    /// The repositories of a folder, or the error.
    Scanned(
        ScannedFolder,
        Result<Vec<ProjectPath>, scan::ReadError>,
    ),
    /// The change of a setting of this repository, and its result.
    Set(
        ProjectPath,
        Change,
        Result<(), WriteError>,
    ),
    /// The change of the index of a worktree of this repository: the number of the paths, or the
    /// refusal.
    Staged(
        ProjectPath,
        Result<usize, stage::Refusal>,
    ),
    Stashed(
        ProjectPath,
        stash::Order,
        Result<(), stash::Refusal>,
    ),
    /// The switch of the main worktree of this repository to a branch: the local branch, or the
    /// error.
    Switched(
        ProjectPath,
        Result<BranchName, SwitchError>,
    ),
    /// The words of a file of a change set that have a color, or the error.
    Syntax(
        ProjectPath,
        ChangeSet,
        ChangedFile,
        Result<Syntax, DiffError>,
    ),
    /// The creation of a tag, and its push, or the refusal.
    Tagged(
        ProjectPath,
        tag::Order,
        Result<(), tag::Refusal>,
    ),
    /// A local branch is back where it was, or the refusal.
    Undone(
        ProjectPath,
        undo::Order,
        Result<(), undo::Refusal>,
    ),
}

/// What starts a fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trigger {
    Click,
    /// The last fetch is old. The fetch says nothing to the user, also when it fails.
    Timer,
}

/// The new worktree of a branch.
pub(crate) struct AddedWorktree {
    pub branch: BranchName,
    pub folder: WorktreePath,
}

/// The system refuses the thread of the worker.
#[derive(Debug, thiserror::Error)]
#[error("cannot start the worker thread: {0}")]
pub(crate) struct SpawnError(#[source] io::Error);

pub(crate) struct Worker {
    rx: Receiver<Response>,
    tx: Sender<Msg>,
}

impl Worker {
    /// The next response, if one is ready.
    pub(crate) fn next_response(&self) -> Option<Response> {
        return self.rx.try_recv().ok();
    }

    pub(crate) fn send(
        &self,
        request: Request,
    ) {
        if self.tx.send(Msg::Ui(request)).is_err() {
            console::error("the worker is stopped: the request is lost");
        }
    }

    pub(crate) fn spawn(
        ctx: egui::Context,
        max_commits: usize,
    ) -> Result<Self, SpawnError> {
        let (tx, messages) = mpsc::channel::<Msg>();
        let (response_tx, rx) = mpsc::channel::<Response>();
        let watcher = start_watcher(tx.clone());
        let state = State {
            blame_next: None,
            is_blaming: false,
            changes: BTreeMap::new(),
            check_at: None,
            counts_stop: Arc::default(),
            ctx,
            followed: None,
            history_stop: Arc::default(),
            load_by: None,
            max_commits,
            messages: tx.clone(),
            network: NetworkQueues::default(),
            pending: BTreeSet::new(),
            syntax_stop: Arc::default(),
            tx: response_tx,
            watched: BTreeMap::new(),
            watcher,
        };
        thread::Builder::new()
            .name("gitkree-worker".into())
            .spawn(move || run(&messages, state))
            .map_err(SpawnError)
            .or_error()?;
        return Ok(Self { rx, tx });
    }
}

impl Drop for Worker {
    /// The thread has a sender of its own channel: without this message, it keeps its watcher until the end of the app.
    fn drop(&mut self) {
        // Without a receiver, the thread is already at its end
        drop(self.tx.send(Msg::Closed));
    }
}

enum Msg {
    /// The commits of the lines of a file are found: the project, the file and the result.
    Blamed(
        ProjectPath,
        blame::Order,
        Result<Blame, FilesError>,
    ),
    /// The UI does not use the worker any more.
    Closed,
    /// A commit is at its end: the project, the worktree and the result.
    Committed(
        ProjectPath,
        WorktreePath,
        Result<commit::Created, commit::Refusal>,
    ),
    /// The fetch and the plan of a deletion on a remote are at their end: the project, the branch and the
    /// plan.
    DeletePlannedOnRemote(
        ProjectPath,
        delete_remote_branch::Target,
        Result<delete_remote_branch::Plan, delete_remote_branch::Refusal>,
    ),
    /// A deletion on a remote is at its end: the project, the plan and the result.
    DeletedOnRemote(
        ProjectPath,
        delete_remote_branch::Plan,
        Result<(), delete_remote_branch::Refusal>,
    ),
    /// The deletion of a tag on its remote is at its end: the project, the tag, and its object or the refusal.
    DeletedTag(
        ProjectPath,
        tag::Deletion,
        Result<Oid, tag::Refusal>,
    ),
    EventsLost,
    /// A fetch is at its end: the project and the result.
    Fetched(
        ProjectPath,
        Trigger,
        Result<fetch::Changed, fetch::Refusal>,
    ),
    /// The history of a file is read: the project, where it starts, its commits, and if a later request
    /// stopped the read.
    FileHistory(
        ProjectPath,
        file_history::Start,
        Result<Vec<Version>, FilesError>,
        Arc<AtomicBool>,
    ),
    /// A force push is at its end: the project, the plan and the result.
    Forced(
        ProjectPath,
        ForcePlan,
        Result<(), push::Refusal>,
    ),
    FsChanged(PathBuf),
    /// The counts of the lines of change sets: the result, and if a new request stopped the count.
    LineCounts(
        Vec<ChangeSet>,
        Result<HashMap<ChangeSet, LineCounts>, FilesError>,
        Arc<AtomicBool>,
    ),
    /// An operation that uses the network is at its end: the next one of the project can start.
    NetworkEnded(ProjectPath),
    /// The fetch of a pull is at its end: the project, the branch, its commands and the result.
    PullFetched(
        ProjectPath,
        BranchName,
        Vec<GitCommand>,
        Result<(), pull::Refusal>,
    ),
    /// The fetch and the plan of a pull with a rebase are at their end: the project, the branch, its
    /// upstream and the plan.
    PullPlanned(
        ProjectPath,
        BranchName,
        RefName,
        Result<Plan, pull::Refusal>,
    ),
    /// The pull requests of the project are read, after a fetch or a push.
    PullRequests(
        ProjectPath,
        After,
        Result<Option<PullRequests>, ReadError>,
    ),
    /// A push is at its end: the project, the branch and the result.
    Pushed(
        ProjectPath,
        BranchName,
        Result<usize, push::Refusal>,
    ),
    /// The `git` commands that a thread ran for this project.
    Ran(ProjectPath, Vec<GitCommand>),
    /// A step of a rebase or of a stash is at its end: the project, the step and the result.
    Resolved(
        ProjectPath,
        resolve::Order,
        Result<resolve::Outcome, resolve::Refusal>,
    ),
    /// The words of a file: the project, the change set, the file, the result, and if a new request stopped the read.
    Syntax(
        ProjectPath,
        ChangeSet,
        ChangedFile,
        Result<Syntax, DiffError>,
        Arc<AtomicBool>,
    ),
    /// The push of a tag is at its end: the project, the tag and the result.
    Tagged(
        ProjectPath,
        tag::Order,
        Result<(), tag::Refusal>,
    ),
    Ui(Request),
}

/// A file whose lines wait for their commits.
struct BlameJob {
    order: blame::Order,
    project: ProjectPath,
}

/// What the worker thread keeps between two messages.
struct State {
    /// The next file to blame, and its state. libgit2 cannot stop a blame: one runs at a time, and only the last
    /// request waits.
    blame_next: Option<BlameJob>,
    /// project -> the changes of its worktrees, at the last load.
    changes: BTreeMap<ProjectPath, Vec<WorktreeChanges>>,
    /// The time of the next read of the worktrees of the followed project.
    check_at: Option<Instant>,
    /// Stops the last count of the lines.
    counts_stop: Arc<AtomicBool>,
    ctx: egui::Context,
    followed: Option<ProjectPath>,
    /// Stops the last read of the history of a file.
    history_stop: Arc<AtomicBool>,
    is_blaming: bool,
    /// The end of the wait for a request of the UI: continuous events must not delay it.
    load_by: Option<Instant>,
    max_commits: usize,
    /// The channel of the worker, for the threads that it starts.
    messages: Sender<Msg>,
    network: NetworkQueues,
    /// The projects to load at the end of the debounce window.
    pending: BTreeSet<ProjectPath>,
    /// Stops the last read of the words of a file.
    syntax_stop: Arc<AtomicBool>,
    tx: Sender<Response>,
    /// The watched .git folder -> the project path as the UI knows it.
    watched: BTreeMap<GitFolder, ProjectPath>,
    watcher: Option<RecommendedWatcher>,
}

impl State {
    /// Does a request of the UI. An operation that uses the network waits for its turn.
    fn answer(
        &mut self,
        request: Request,
    ) {
        let ready = match request.network_project().cloned() {
            None => Some(request),
            Some(project) => self.network.add(project, request),
        };
        match ready {
            None => {}
            Some(next) => self.execute(next),
        }
    }

    /// Starts the next blame in a thread of its own, when no other one is running. A new one takes the place of the
    /// one that waits.
    fn blame(
        &mut self,
        new: Option<BlameJob>,
    ) {
        self.blame_next = new.or_else(|| return self.blame_next.take());
        let job = match self.blame_next.take_if(|_| return !self.is_blaming) {
            None => return,
            Some(job) => job,
        };
        let BlameJob { order, project } = job;
        let (folder, wanted) = (project.clone(), order.clone());
        self.is_blaming = self.start(
            project.clone(),
            "gitkree-blame",
            move || {
                let result = blame::read(&folder, &wanted);
                return Msg::Blamed(folder, wanted, result);
            },
            |error| {
                return Response::Blame(
                    project,
                    order,
                    Err(FilesError::Start(error)),
                );
            },
        );
    }

    /// Reads the worktrees of the followed project, and loads the project when a change is new.
    fn check(&mut self) {
        self.check_at = None;
        let project = match &self.followed {
            None => return,
            Some(followed) => followed.clone(),
        };
        let has_new_change = self.changes.get(&project).is_some_and(|worktrees| {
            // The main worktree is the first one: without its folder, the project has an error
            let has_new_folder = worktrees.iter().skip(1).any(|worktree| {
                return worktree.is_missing == worktree.folder.as_path().exists();
            });
            return has_new_folder
                || worktrees.iter().any(|worktree| {
                    let found = changes::uncommitted_files(&worktree.folder).unwrap_or_default();
                    return found != worktree.status;
                });
        });
        if has_new_change {
            self.pending.insert(project.clone());
        }
        self.reply(Response::Checked(project));
        self.check_at = Instant::now().checked_add(CHECK_INTERVAL);
    }

    /// Commits in a thread of its own: a hook can take minutes, and the worker must not wait.
    fn commit(
        &self,
        project: ProjectPath,
        worktree: WorktreePath,
        order: commit::Order,
    ) {
        let (owner, folder) = (project.clone(), worktree.clone());
        self.start(
            project.clone(),
            "gitkree-commit",
            move || {
                let result = commit::create(&folder, &order);
                return Msg::Committed(owner, folder, result);
            },
            |error| {
                return Response::Committed(project, worktree, Err(error.into()));
            },
        );
    }

    /// The time to wait for the next message before the load of the pending projects.
    fn delay(&self) -> Duration {
        return self.load_by.map_or(DEBOUNCE, |end| {
            return end.saturating_duration_since(Instant::now());
        });
    }

    /// Deletes a branch of a remote in a thread of its own, as [`State::push`].
    fn delete_on_remote(
        &self,
        project: ProjectPath,
        plan: delete_remote_branch::Plan,
    ) {
        let (folder, confirmed) = (project.clone(), plan.clone());
        self.start_network(
            project.clone(),
            "gitkree-delete",
            move || {
                let result = delete_remote_branch::branch(&folder, &confirmed);
                return Msg::DeletedOnRemote(folder, confirmed, result);
            },
            |error| {
                let refusal = push::Refusal::from(error).into();
                return Response::DeletedOnRemote(project, plan, Err(refusal));
            },
        );
    }

    /// Deletes a tag. Its remote is first, in a thread of its own, as [`State::push`].
    fn delete_tag(
        &mut self,
        project: ProjectPath,
        order: tag::Deletion,
        commands: Vec<GitCommand>,
    ) {
        if order.remote.is_none() {
            let result = tag::delete(&project, &order);
            self.finish(&project, result.is_ok(), commands);
            self.reply(Response::DeletedTag(
                project,
                order,
                result,
            ));
            return;
        }
        let (folder, wanted) = (project.clone(), order.clone());
        self.start_network(
            project.clone(),
            "gitkree-delete",
            move || {
                let result = tag::delete(&folder, &wanted);
                return Msg::DeletedTag(folder, wanted, result);
            },
            |error| {
                let refusal = push::Refusal::from(error).into();
                return Response::DeletedTag(project, order, Err(refusal));
            },
        );
    }

    fn discard(
        &mut self,
        project: ProjectPath,
        order: discard::Order,
        commands: Vec<GitCommand>,
    ) {
        let result = discard::apply(&order);
        self.finish(&project, result.is_ok(), commands);
        self.reply(Response::Discarded(
            project,
            order.path,
            result,
        ));
    }

    /// Ends an operation that uses the network, and starts the next one of the project.
    fn end_network(
        &mut self,
        project: ProjectPath,
    ) {
        let next = self.network.end(&project);
        self.reply(Response::NetworkEnded(project));
        match next {
            None => {}
            Some(request) => self.execute(request),
        }
    }

    /// Does a request now.
    fn execute(
        &mut self,
        request: Request,
    ) {
        let commands = equivalents(&request);
        match request {
            Request::AddWorktree(project, start, folder) => {
                let result = checkout::add_worktree(&project, &start, &folder)
                    .map(|branch| return AddedWorktree { branch, folder });
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Added(project, result));
            }
            Request::Blame(project, order) => self.blame(Some(BlameJob { order, project })),
            Request::Commit(project, worktree, order) => self.commit(project, worktree, order),
            Request::DeleteBranch(project, branch, confirmed) => {
                let result = delete::branch(&project, &branch, confirmed);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Deleted(
                    project,
                    branch,
                    result,
                ));
            }
            Request::DeleteOnRemote(project, plan) => self.delete_on_remote(project, plan),
            Request::DeleteTag(project, order) => self.delete_tag(project, order, commands),
            Request::Diff(project, change_set, file, view) => {
                let diff = file_diff::read(&project, &change_set, &file, view);
                self.reply(Response::Diff(
                    project,
                    change_set,
                    file,
                    view,
                    diff,
                ));
            }
            Request::Discard(project, order) => self.discard(project, order, commands),
            Request::Fetch(project, trigger) => self.fetch(project, trigger),
            Request::FileHistory(project, start) => self.file_history(project, start),
            Request::Files(project, range) => self.read_files(project, range),
            Request::Follow(followed) => {
                self.check_at = followed.as_ref().map(|_| return Instant::now());
                self.followed = followed;
            }
            Request::ForcePush(project, plan) => self.force_push(project, plan),
            Request::Forget(project) => self.forget(&project),
            Request::LimitHistory(max_commits) => self.max_commits = max_commits,
            Request::LineCounts(project, sets) => self.line_counts(project, sets),
            Request::Load(project) => self.request_load(project),
            Request::Pick(project, commits, branch) => {
                let result = pick::apply(&project, &commits, &branch);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Picked(
                    project,
                    commits,
                    branch,
                    result,
                ));
            }
            Request::PlanDelete(project, branch) => {
                let plan = delete::plan(&project, &branch);
                self.reply(Response::DeletePlanned(
                    project,
                    branch,
                    plan,
                ));
            }
            Request::PlanDeleteOnRemote(project, target) => {
                self.plan_delete_on_remote(project, target);
            }
            Request::PlanForce(project, branch) => {
                let plan = push::plan(&project, &branch);
                self.reply(Response::ForcePlanned(
                    project,
                    branch,
                    plan,
                ));
            }
            Request::PlanPull(project, branch, onto) => {
                self.fetch_and_plan(project, branch, onto);
            }
            Request::PlanRebase(project, branch, onto) => {
                let plan = rebase::plan(&project, &branch, &onto);
                self.reply(Response::Planned(
                    project,
                    branch,
                    onto,
                    plan,
                ));
            }
            Request::Prune(project, folder) => {
                let result = worktree::prune(&project, &folder);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Pruned(
                    project,
                    folder,
                    result,
                ));
            }
            Request::Pull(project, branch) => self.fetch_for_pull(project, branch),
            Request::Push(project, branch) => self.push(project, branch),
            Request::Rebase(project, plan) => {
                let result = rebase::apply(&project, &plan);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Rebased(project, plan, result));
            }
            Request::RemoveWorktree(project, folder) => {
                let result = worktree::remove(&project, &folder);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Removed(
                    project,
                    folder,
                    result,
                ));
            }
            Request::Reset(project, order) => {
                let result = reset::soft(&project, &order);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Reset(project, order, result));
            }
            Request::Resolve(project, order) => self.resolve(project, order),
            Request::Rewrite(project, order) => self.rewrite(project, order, commands),
            Request::Scan(folder) => self.scan(folder),
            Request::Set(project, change) => {
                let result = settings::apply(&project, &change);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Set(project, change, result));
            }
            Request::Stage(project, order) => self.stage(project, &order, commands),
            Request::Stash(project, order) => self.stash(project, order, commands),
            Request::Switch(project, worktree, full) => {
                let result = checkout::switch(&project, &worktree, &full);
                self.finish(&project, result.is_ok(), commands);
                self.reply(Response::Switched(project, result));
            }
            Request::Syntax(project, change_set, file) => self.syntax(project, change_set, file),
            Request::Tag(project, order) => self.tag(project, order, commands),
            Request::Undo(project, order) => self.undo(project, order, commands),
        }
    }

    /// Fetches in a thread of its own: the network can take minutes, and the worker must not wait.
    fn fetch(
        &self,
        project: ProjectPath,
        trigger: Trigger,
    ) {
        let folder = project.clone();
        self.start_network(
            project.clone(),
            "gitkree-fetch",
            move || {
                let result = fetch::all(&folder);
                match trigger {
                    Trigger::Click => {}
                    // The footer keeps the last command of the user
                    Trigger::Timer => drop(git_command::take()),
                }
                return Msg::Fetched(folder, trigger, result);
            },
            move |error| {
                return Response::Fetched(project, trigger, Err(error.into()));
            },
        );
    }

    /// Reads the plan of a pull in the thread of its fetch: it writes only the remote branches.
    fn fetch_and_plan(
        &self,
        project: ProjectPath,
        branch: BranchName,
        onto: RefName,
    ) {
        let (folder, name, upstream) = (
            project.clone(),
            branch.clone(),
            onto.clone(),
        );
        self.start_network(
            project.clone(),
            "gitkree-pull",
            move || {
                let plan = pull::plan(&folder, &name, &upstream);
                return Msg::PullPlanned(folder, name, upstream, plan);
            },
            |error| {
                let refusal = pull::Refusal::Fetch(error.into());
                return Response::PullPlanned(project, branch, onto, Err(refusal));
            },
        );
    }

    /// Does the fetch of a pull in a thread of its own. The worker then moves the branch: it does all the
    /// writes, one after the other.
    fn fetch_for_pull(
        &self,
        project: ProjectPath,
        branch: BranchName,
    ) {
        let (folder, name) = (project.clone(), branch.clone());
        self.start_network(
            project.clone(),
            "gitkree-pull",
            move || {
                let result = pull::fetch(&folder, &name);
                return Msg::PullFetched(
                    folder,
                    name,
                    git_command::take(),
                    result,
                );
            },
            |error| {
                let refusal = pull::Refusal::Fetch(error.into());
                return Response::Pulled(project, branch, Err(refusal));
            },
        );
    }

    /// Reads the history of a file in a thread of its own: it can read all the commits.
    fn file_history(
        &mut self,
        project: ProjectPath,
        start: file_history::Start,
    ) {
        let (stop, max_commits) = (
            restart(&mut self.history_stop),
            self.max_commits,
        );
        let (folder, from) = (project.clone(), start.clone());
        self.start(
            project.clone(),
            "gitkree-history",
            move || {
                let result = file_history::read(&folder, &from, max_commits, &stop);
                return Msg::FileHistory(folder, from, result, stop);
            },
            |error| {
                let refusal = FilesError::Start(error);
                return Response::FileHistory(project, start, Err(refusal));
            },
        );
    }

    /// Ends an action of libgit2, whose equivalent is `commands`.
    fn finish(
        &mut self,
        project: &ProjectPath,
        is_done: bool,
        commands: Vec<GitCommand>,
    ) {
        // Also without a watcher: the UI shows the new state
        self.request_load(project.clone());
        if is_done {
            self.show_commands(project.clone(), commands);
        }
    }

    /// Pushes in a thread of its own, as [`State::push`].
    fn force_push(
        &self,
        project: ProjectPath,
        plan: ForcePlan,
    ) {
        let (folder, confirmed) = (project.clone(), plan.clone());
        self.start_network(
            project.clone(),
            "gitkree-push",
            move || {
                let result = push::force(&folder, &confirmed);
                return Msg::Forced(folder, confirmed, result);
            },
            |error| {
                return Response::Forced(project, plan, Err(error.into()));
            },
        );
    }

    fn forget(
        &mut self,
        project: &ProjectPath,
    ) {
        self.changes.remove(project);
        self.pending.remove(project);
        let folders: Vec<GitFolder> = self
            .watched
            .iter()
            .filter(|(_, owner)| return *owner == project)
            .map(|(folder, _)| return folder.clone())
            .collect();
        for folder in folders {
            self.watched.remove(&folder);
            match self.watcher.as_mut() {
                None => {}
                Some(watcher) => unwatch(watcher, &folder),
            }
        }
    }

    fn handle(
        &mut self,
        message: Msg,
    ) {
        match message {
            Msg::Blamed(project, order, result) => {
                self.is_blaming = false;
                self.blame(None);
                self.reply(Response::Blame(project, order, result));
            }
            // The loop stops before
            Msg::Closed => {}
            Msg::Committed(project, worktree, result) => {
                // Also after a refusal: a hook can change the files
                self.request_known_load(&project);
                self.reply(Response::Committed(
                    project,
                    worktree,
                    result,
                ));
            }
            Msg::DeletePlannedOnRemote(project, target, plan) => {
                self.request_known_load(&project);
                self.reply(Response::DeletePlannedOnRemote(
                    project,
                    target,
                    plan,
                ));
            }
            Msg::DeletedOnRemote(project, plan, result) => {
                self.request_known_load(&project);
                self.reply(Response::DeletedOnRemote(
                    project,
                    plan,
                    result,
                ));
            }
            Msg::DeletedTag(project, order, result) => {
                self.request_known_load(&project);
                self.reply(Response::DeletedTag(
                    project,
                    order,
                    result,
                ));
            }
            Msg::EventsLost => self.pending.extend(self.watched.values().cloned()),
            Msg::Fetched(project, trigger, result) => {
                self.request_known_load(&project);
                self.read_pull_requests(
                    &project,
                    After::Fetch,
                    has_fetched_origin(&result),
                );
                self.reply(Response::Fetched(
                    project,
                    trigger,
                    result,
                ));
            }
            // The commits of a stopped read are not complete
            Msg::FileHistory(project, start, result, stop) => {
                if !stop.load(Ordering::Relaxed) {
                    self.reply(Response::FileHistory(
                        project,
                        start,
                        result,
                    ));
                }
            }
            Msg::Forced(project, plan, result) => {
                self.request_known_load(&project);
                self.read_pull_requests(&project, After::Push, result.is_ok());
                self.reply(Response::Forced(project, plan, result));
            }
            Msg::FsChanged(path) => {
                // The .git folder of a submodule is in the one of its parent: both can match
                let changed = self
                    .watched
                    .iter()
                    .filter(|(folder, _)| return path.starts_with(folder.as_path()))
                    .map(|(_, project)| return project.clone());
                self.pending.extend(changed);
            }
            // The counts of a stopped read are not complete
            Msg::LineCounts(sets, result, stop) => {
                if !stop.load(Ordering::Relaxed) {
                    self.reply(Response::LineCounts(sets, result));
                }
            }
            Msg::NetworkEnded(project) => self.end_network(project),
            Msg::PullFetched(project, branch, mut commands, fetched) => {
                self.read_pull_requests(&project, After::Fetch, fetched.is_ok());
                let forward = git_command::forward(&project, &branch);
                let result = fetched.and_then(|()| return pull::forward(&project, &branch));
                if result.as_ref().is_ok_and(|pulled| return pulled.commits > 0) {
                    commands.extend(forward);
                }
                self.request_known_load(&project);
                self.reply(Response::Pulled(
                    project.clone(),
                    branch,
                    result,
                ));
                self.show_commands(project, commands);
            }
            Msg::PullPlanned(project, branch, onto, plan) => {
                self.read_pull_requests(&project, After::Fetch, plan.is_ok());
                self.request_known_load(&project);
                self.reply(Response::PullPlanned(
                    project,
                    branch,
                    onto,
                    plan,
                ));
            }
            Msg::PullRequests(project, after, result) => {
                self.reply(Response::PullRequests(
                    project,
                    after,
                    result,
                ));
            }
            Msg::Pushed(project, branch, result) => {
                self.request_known_load(&project);
                self.read_pull_requests(&project, After::Push, result.is_ok());
                self.reply(Response::Pushed(
                    project,
                    branch,
                    result,
                ));
            }
            Msg::Ran(project, commands) => self.show_commands(project, commands),
            Msg::Resolved(project, order, result) => {
                self.request_known_load(&project);
                self.reply(Response::Resolved(
                    project,
                    order,
                    result,
                ));
            }
            // The words of a stopped read are not complete
            Msg::Syntax(project, change_set, file, result, stop) => {
                if !stop.load(Ordering::Relaxed) {
                    self.reply(Response::Syntax(
                        project,
                        change_set,
                        file,
                        result,
                    ));
                }
            }
            Msg::Tagged(project, order, result) => {
                self.request_known_load(&project);
                self.reply(Response::Tagged(project, order, result));
            }
            Msg::Ui(request) => self.answer(request),
        }
    }

    /// Counts the lines of change sets in a thread of its own: it compares all their files.
    fn line_counts(
        &mut self,
        project: ProjectPath,
        sets: Vec<ChangeSet>,
    ) {
        let stop = restart(&mut self.counts_stop);
        let (folder, wanted) = (project.clone(), sets.clone());
        self.start(
            project,
            "gitkree-counts",
            move || {
                let result = line_counts::read(&folder, &wanted, &stop);
                return Msg::LineCounts(wanted, result, stop);
            },
            |error| return Response::LineCounts(sets, Err(FilesError::Start(error))),
        );
    }

    fn load(
        &mut self,
        project: ProjectPath,
    ) -> Response {
        // Before the load, so that no change is lost
        self.watch(&project);
        match git::load(&project, self.max_commits) {
            Err(error) => return Response::Failed(project, error),
            Ok(snap) => {
                let worktrees = snap
                    .worktrees
                    .iter()
                    .map(|worktree| {
                        return WorktreeChanges {
                            folder: worktree.path.clone(),
                            is_missing: worktree.prunable,
                            status: worktree.changes.clone(),
                        };
                    })
                    .collect();
                self.changes.insert(project.clone(), worktrees);
                return Response::Loaded(project, Box::new(snap));
            }
        }
    }

    /// Fetches, then makes the plan of a deletion on a remote, in a thread of its own.
    fn plan_delete_on_remote(
        &self,
        project: ProjectPath,
        target: delete_remote_branch::Target,
    ) {
        let (folder, asked) = (project.clone(), target.clone());
        self.start_network(
            project.clone(),
            "gitkree-plan",
            move || {
                let plan = delete_remote_branch::plan(&folder, &asked);
                return Msg::DeletePlannedOnRemote(folder, asked, plan);
            },
            |error| {
                let refusal = fetch::Refusal::from(error).into();
                return Response::DeletePlannedOnRemote(project, target, Err(refusal));
            },
        );
    }

    /// Pushes in a thread of its own: the network and the hooks can take minutes.
    fn push(
        &self,
        project: ProjectPath,
        branch: BranchName,
    ) {
        let (folder, name) = (project.clone(), branch.clone());
        self.start_network(
            project.clone(),
            "gitkree-push",
            move || {
                let result = push::branch(&folder, &name);
                return Msg::Pushed(folder, name, result);
            },
            |error| {
                return Response::Pushed(project, branch, Err(error.into()));
            },
        );
    }

    fn read_files(
        &self,
        project: ProjectPath,
        range: CommitRange,
    ) {
        let changed = changes::changed_files(&project, range);
        self.reply(Response::Files(project, range, changed));
    }

    /// Reads the pull requests in a thread of its own: the network can take minutes. An action that failed
    /// changes none of them.
    fn read_pull_requests(
        &self,
        project: &ProjectPath,
        after: After,
        is_done: bool,
    ) {
        if !is_done {
            return;
        }
        let (folder, refused) = (project.clone(), project.clone());
        self.start(
            project.clone(),
            "gitkree-pull-requests",
            move || {
                let result = pull_request::read(&folder);
                return Msg::PullRequests(folder, after, result);
            },
            |error| {
                return Response::PullRequests(refused, after, Err(error.into()));
            },
        );
    }

    /// Sends the answer to a request. When the UI is closed, the next load stops the thread.
    fn reply(
        &self,
        response: Response,
    ) {
        if self.tx.send(response).is_ok() {
            self.ctx.request_repaint();
        }
    }

    /// Loads a project after a thread. The user can remove the project during it: a load would watch it
    /// again.
    fn request_known_load(
        &mut self,
        project: &ProjectPath,
    ) {
        if self.changes.contains_key(project) {
            self.request_load(project.clone());
        }
    }

    /// Loads a project at the end of the debounce window.
    fn request_load(
        &mut self,
        project: ProjectPath,
    ) {
        self.pending.insert(project);
        if self.load_by.is_none() {
            self.load_by = Instant::now().checked_add(DEBOUNCE);
        }
    }

    /// Does the step in a thread of its own, as [`State::commit`].
    fn resolve(
        &self,
        project: ProjectPath,
        order: resolve::Order,
    ) {
        let (folder, asked) = (project.clone(), order.clone());
        self.start(
            project.clone(),
            "gitkree-resolve",
            move || {
                let result = resolve::run(&folder, &asked);
                return Msg::Resolved(folder, asked, result);
            },
            |error| {
                return Response::Resolved(project, order, Err(error.into()));
            },
        );
    }

    /// Changes the history of a branch.
    fn rewrite(
        &mut self,
        project: ProjectPath,
        order: rewrite::Order,
        commands: Vec<GitCommand>,
    ) {
        let result = rewrite::apply(&project, &order);
        self.finish(&project, result.is_ok(), commands);
        self.reply(Response::Rewritten(
            project,
            order,
            result,
        ));
    }

    fn scan(
        &self,
        folder: ScannedFolder,
    ) {
        let found = scan::repositories(&folder);
        self.reply(Response::Scanned(folder, found));
    }

    /// Tells the UI the last commands of a project.
    fn show_commands(
        &self,
        project: ProjectPath,
        commands: Vec<GitCommand>,
    ) {
        if !commands.is_empty() {
            self.reply(Response::Ran(project, commands));
        }
    }

    fn stage(
        &mut self,
        project: ProjectPath,
        order: &stage::Order,
        commands: Vec<GitCommand>,
    ) {
        let result = stage::apply(order);
        self.finish(&project, result.is_ok(), commands);
        self.reply(Response::Staged(project, result));
    }

    /// Runs a job in a thread of its own, which sends its end to the worker. When the thread does not start,
    /// the UI gets the response of `refused`. Tells if the thread starts.
    fn start<F, R>(
        &self,
        project: ProjectPath,
        name: &str,
        job: F,
        refused: R,
    ) -> bool
    where
        F: FnOnce() -> Msg + Send + 'static,
        R: FnOnce(RunError) -> Response,
    {
        let messages = self.messages.clone();
        let started = thread::Builder::new().name(name.to_owned()).spawn(move || {
            let message = job();
            // An error is possible only when the worker is stopped
            drop(messages.send(message));
            drop(messages.send(Msg::Ran(project, git_command::take())));
        });
        match started {
            Err(error) => {
                self.reply(refused(RunError::Start(error)));
                return false;
            }
            Ok(_) => return true,
        }
    }

    /// Runs an operation that uses the network, as [`State::start`]. Its end starts the next one of the project, also
    /// when the thread does not start.
    fn start_network<F, R>(
        &self,
        project: ProjectPath,
        name: &str,
        job: F,
        refused: R,
    ) where
        F: FnOnce() -> Msg + Send + 'static,
        R: FnOnce(RunError) -> Response,
    {
        let (messages, ended) = (self.messages.clone(), project.clone());
        let operation = move || {
            // An error is possible only when the worker is stopped
            drop(messages.send(job()));
            return Msg::NetworkEnded(ended);
        };
        if !self.start(
            project.clone(),
            name,
            operation,
            refused,
        ) {
            drop(self.messages.send(Msg::NetworkEnded(project)));
        }
    }

    fn stash(
        &mut self,
        project: ProjectPath,
        order: stash::Order,
        mut commands: Vec<GitCommand>,
    ) {
        let result = stash::run(&project, &order);
        commands.extend(git_command::take());
        self.finish(&project, result.is_ok(), commands);
        self.reply(Response::Stashed(
            project,
            order,
            result,
        ));
    }

    /// Reads the words of a file in a thread of its own: a long file takes some seconds.
    fn syntax(
        &mut self,
        project: ProjectPath,
        change_set: ChangeSet,
        file: ChangedFile,
    ) {
        let stop = restart(&mut self.syntax_stop);
        let (folder, set, wanted) = (
            project.clone(),
            change_set.clone(),
            file.clone(),
        );
        self.start(
            project.clone(),
            "gitkree-syntax",
            move || {
                let result = syntax::read(&folder, &set, &wanted, &stop);
                return Msg::Syntax(folder, set, wanted, result, stop);
            },
            |error| {
                let refusal = DiffError::Files(FilesError::Start(error));
                return Response::Syntax(project, change_set, file, Err(refusal));
            },
        );
    }

    /// Creates a tag. Its remote is first, in a thread of its own, as [`State::push`].
    fn tag(
        &mut self,
        project: ProjectPath,
        order: tag::Order,
        commands: Vec<GitCommand>,
    ) {
        if order.remote.is_none() {
            let result = tag::create(&project, &order);
            self.finish(&project, result.is_ok(), commands);
            self.reply(Response::Tagged(project, order, result));
            return;
        }
        let (folder, wanted) = (project.clone(), order.clone());
        self.start_network(
            project.clone(),
            "gitkree-push",
            move || {
                let result = tag::create(&folder, &wanted);
                return Msg::Tagged(folder, wanted, result);
            },
            |error| {
                let refusal = push::Refusal::from(error).into();
                return Response::Tagged(project, order, Err(refusal));
            },
        );
    }

    /// Puts a branch back where it was.
    fn undo(
        &mut self,
        project: ProjectPath,
        order: undo::Order,
        commands: Vec<GitCommand>,
    ) {
        let result = undo::apply(&project, &order);
        self.finish(&project, result.is_ok(), commands);
        self.reply(Response::Undone(project, order, result));
    }

    /// Watches at each load: notify then repairs the watch of a folder that was deleted and
    /// created again.
    fn watch(
        &mut self,
        project: &ProjectPath,
    ) {
        match (
            self.watcher.as_mut(),
            git::common_folder(project),
        ) {
            (None, _) | (_, Err(_)) => {}
            (Some(watcher), Ok(folder)) => {
                match watcher.watch(
                    folder.as_path(),
                    RecursiveMode::Recursive,
                ) {
                    Err(error) => {
                        console::error(&format!(
                            "cannot watch {folder}: {error}"
                        ));
                    }
                    Ok(()) => {}
                }
                self.watched.entry(folder).or_insert_with(|| return project.clone());
            }
        }
    }
}

/// What the last load found in a worktree.
struct WorktreeChanges {
    folder: WorktreePath,
    is_missing: bool,
    status: WorktreeStatus,
}

/// The `git` commands that do the same as a request. None for a read, and for a request that runs `git`.
fn equivalents(request: &Request) -> Vec<GitCommand> {
    match request {
        Request::AddWorktree(project, start, folder) => {
            return git_command::add_worktree(project, start, folder);
        }
        Request::Commit(..)
        | Request::DeleteOnRemote(..)
        | Request::Blame(..)
        | Request::Diff(..)
        | Request::Fetch(..)
        | Request::FileHistory(..)
        | Request::Files(..)
        | Request::Follow(_)
        | Request::ForcePush(..)
        | Request::Forget(_)
        | Request::LimitHistory(_)
        | Request::LineCounts(..)
        | Request::Load(_)
        | Request::PlanDelete(..)
        | Request::PlanDeleteOnRemote(..)
        | Request::PlanForce(..)
        | Request::PlanPull(..)
        | Request::PlanRebase(..)
        | Request::Pull(..)
        | Request::Push(..)
        | Request::Resolve(..)
        | Request::Scan(_)
        | Request::Syntax(..) => return Vec::new(),
        Request::DeleteBranch(project, branch, _) => {
            return git_command::delete_branch(project, branch);
        }
        Request::DeleteTag(project, order) => return git_command::delete_tag(project, order),
        Request::Discard(_, order) => return git_command::discard(order),
        Request::Pick(project, commits, branch) => {
            return git_command::pick(project, commits, branch);
        }
        Request::Prune(project, folder) | Request::RemoveWorktree(project, folder) => {
            return git_command::remove_worktree(project, folder);
        }
        Request::Rebase(project, plan) => return git_command::rebase(project, plan),
        Request::Reset(project, order) => return git_command::reset(project, order),
        Request::Rewrite(project, order) => return git_command::rewrite(project, order),
        Request::Set(project, change) => return git_command::set(project, change),
        Request::Stage(_, order) => return git_command::stage(order),
        Request::Stash(project, order) => return git_command::stash(project, order),
        Request::Switch(project, worktree, full) => {
            return git_command::switch(project, worktree, full);
        }
        Request::Tag(project, order) => return git_command::tag(project, order),
        Request::Undo(project, order) => return git_command::undo(project, order),
    }
}

/// True when the branches of `origin` are up to date. The error of a different remote does not count.
fn has_fetched_origin(result: &Result<fetch::Changed, fetch::Refusal>) -> bool {
    match result {
        Err(fetch::Refusal::Remotes(failures)) => {
            return failures.iter().all(|failure| return failure.name != ORIGIN);
        }
        Err(_) => return false,
        Ok(_) => return true,
    }
}

/// Waits for a message. With no time left, a message that is ready must not delay the load.
fn next_message(
    messages: &Receiver<Msg>,
    delay: Duration,
) -> Result<Msg, RecvTimeoutError> {
    if delay.is_zero() {
        return Err(RecvTimeoutError::Timeout);
    }
    return messages.recv_timeout(delay);
}

/// Waits for a message until `end`, or with no limit.
fn next_message_before(
    messages: &Receiver<Msg>,
    end: Option<Instant>,
) -> Result<Msg, RecvTimeoutError> {
    match end {
        None => return messages.recv().map_err(RecvTimeoutError::from),
        Some(time) => {
            return next_message(
                messages,
                time.saturating_duration_since(Instant::now()),
            );
        }
    }
}

/// Stops the last read, and gives the stop of the next one.
fn restart(last: &mut Arc<AtomicBool>) -> Arc<AtomicBool> {
    last.store(true, Ordering::Relaxed);
    *last = Arc::default();
    return Arc::clone(last);
}

/// Runs until the UI drops the worker.
fn run(
    messages: &Receiver<Msg>,
    mut state: State,
) {
    loop {
        if state.pending.is_empty() {
            state.load_by = None;
            match next_message_before(messages, state.check_at) {
                Err(RecvTimeoutError::Disconnected) | Ok(Msg::Closed) => return,
                Err(RecvTimeoutError::Timeout) => state.check(),
                Ok(message) => state.handle(message),
            }
            continue;
        }
        match next_message(messages, state.delay()) {
            Err(RecvTimeoutError::Disconnected) | Ok(Msg::Closed) => return,
            // The debounce window is over: process all pending events
            Err(RecvTimeoutError::Timeout) => {
                for project in mem::take(&mut state.pending) {
                    let response = state.load(project);
                    if state.tx.send(response).is_err() {
                        return;
                    }
                    state.ctx.request_repaint();
                }
            }
            Ok(message) => state.handle(message),
        }
    }
}

/// Gives no watcher when the system refuses it: the app then loads only when the user asks.
fn start_watcher(tx: Sender<Msg>) -> Option<RecommendedWatcher> {
    let on_event = move |result: notify::Result<notify::Event>| {
        let event = match result {
            Err(error) => {
                console::error(&format!(
                    "a change can be lost: {error}"
                ));
                return;
            }
            Ok(event) => event,
        };
        // The system lost some events: this event has no path
        if event.need_rescan() && tx.send(Msg::EventsLost).is_err() {
            return;
        }
        for path in event.paths {
            // A real change always comes with the .lock files
            if path.extension().is_some_and(|extension| return extension == "lock") {
                continue;
            }
            if tx.send(Msg::FsChanged(path)).is_err() {
                return;
            }
        }
    };
    // No access events: a load opens files in .git, and would cause the next load
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    match RecommendedWatcher::new(on_event, config) {
        Err(error) => {
            console::error(&format!(
                "no automatic refresh: {error}"
            ));
            return None;
        }
        Ok(watcher) => return Some(watcher),
    }
}

fn unwatch(
    watcher: &mut RecommendedWatcher,
    folder: &GitFolder,
) {
    match watcher.unwatch(folder.as_path()) {
        Err(error) => {
            console::error(&format!(
                "cannot stop watching {folder}: {error}"
            ));
        }
        Ok(()) => {}
    }
}

#[cfg(test)]
mod tests {
    use git2::Repository;
    use git2::Signature;
    use gitkree_core::changes::ChangeKind;
    use gitkree_core::paths::RepoFilePath;
    use std::collections::HashSet;
    use std::fs;
    use std::iter;
    use std::path::Path;
    use tempfile::TempDir;

    use gitkree_core::resolve::Operation;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::tag_name;

    /// Long enough for a reload: the debounce, then the load.
    const QUIET: Duration = Duration::from_secs(2);
    const TIMEOUT: Duration = Duration::from_secs(10);

    /// A repository with one commit, loaded and watched by a worker.
    struct Project {
        dir: TempDir,
        repo: Repository,
        worker: Worker,
    }

    impl Project {
        fn loaded() -> Self {
            let dir = TempDir::new().unwrap();
            let repo = Repository::init(dir.path()).unwrap();
            // The CI has no git identity, and a developer can sign the commits
            let mut config = repo.config().unwrap();
            for (key, value) in [
                ("commit.gpgsign", "false"),
                ("user.email", "test@example.invalid"),
                ("user.name", "Test"),
            ] {
                config.set_str(key, value).unwrap();
            }
            commit(&repo, &[]);
            let worker = Worker::spawn(egui::Context::default(), 100).unwrap();
            worker.send(Request::Load(ProjectPath::new(
                dir.path(),
            )));
            let project = Self { dir, repo, worker };
            project.wait_for(|snap| return snap.commits.len() == 1);
            return project;
        }

        fn path(&self) -> ProjectPath {
            return ProjectPath::new(self.dir.path());
        }

        fn wait_for<F>(
            &self,
            shows_change: F,
        ) where
            F: Fn(&RepoSnapshot) -> bool,
        {
            self.wait_for_path(self.dir.path(), shows_change);
        }

        /// Waits for the last commands of the project.
        fn wait_for_commands(&self) -> Vec<GitCommand> {
            let end = Instant::now().checked_add(TIMEOUT).unwrap();
            loop {
                let left = end.saturating_duration_since(Instant::now());
                match self.worker.rx.recv_timeout(left).unwrap() {
                    Response::Added(..)
                    | Response::Blame(..)
                    | Response::Checked(_)
                    | Response::Committed(..)
                    | Response::DeletePlanned(..)
                    | Response::DeletePlannedOnRemote(..)
                    | Response::Deleted(..)
                    | Response::DeletedOnRemote(..)
                    | Response::DeletedTag(..)
                    | Response::Diff(..)
                    | Response::Discarded(..)
                    | Response::Failed(..)
                    | Response::Fetched(..)
                    | Response::FileHistory(..)
                    | Response::Files(..)
                    | Response::ForcePlanned(..)
                    | Response::Forced(..)
                    | Response::LineCounts(..)
                    | Response::Loaded(..)
                    | Response::NetworkEnded(..)
                    | Response::Picked(..)
                    | Response::Planned(..)
                    | Response::Pruned(..)
                    | Response::PullPlanned(..)
                    | Response::PullRequests(..)
                    | Response::Pulled(..)
                    | Response::Pushed(..)
                    | Response::Rebased(..)
                    | Response::Removed(..)
                    | Response::Reset(..)
                    | Response::Resolved(..)
                    | Response::Rewritten(..)
                    | Response::Scanned(..)
                    | Response::Set(..)
                    | Response::Staged(..)
                    | Response::Stashed(..)
                    | Response::Switched(..)
                    | Response::Syntax(..)
                    | Response::Tagged(..)
                    | Response::Undone(..) => {}
                    Response::Ran(_, commands) => return commands,
                }
            }
        }

        /// Waits for a snapshot that shows the change: one change can give more than one load.
        fn wait_for_path<F>(
            &self,
            path: &Path,
            shows_change: F,
        ) where
            F: Fn(&RepoSnapshot) -> bool,
        {
            let end = Instant::now().checked_add(TIMEOUT).unwrap();
            loop {
                let left = end.saturating_duration_since(Instant::now());
                match self.worker.rx.recv_timeout(left) {
                    Err(error) => panic!("no snapshot shows the change: {error}"),
                    Ok(Response::Failed(_, message)) => panic!("the load failed: {message}"),
                    Ok(Response::Loaded(loaded, snap)) if loaded == ProjectPath::new(path) && shows_change(&snap) => {
                        return;
                    }
                    Ok(
                        Response::Added(..)
                        | Response::Blame(..)
                        | Response::Checked(_)
                        | Response::Committed(..)
                        | Response::DeletePlanned(..)
                        | Response::DeletePlannedOnRemote(..)
                        | Response::Deleted(..)
                        | Response::DeletedOnRemote(..)
                        | Response::DeletedTag(..)
                        | Response::Diff(..)
                        | Response::Discarded(..)
                        | Response::Fetched(..)
                        | Response::FileHistory(..)
                        | Response::Files(..)
                        | Response::ForcePlanned(..)
                        | Response::Forced(..)
                        | Response::LineCounts(..)
                        | Response::Loaded(..)
                        | Response::NetworkEnded(..)
                        | Response::Picked(..)
                        | Response::Planned(..)
                        | Response::Pruned(..)
                        | Response::PullPlanned(..)
                        | Response::PullRequests(..)
                        | Response::Pulled(..)
                        | Response::Pushed(..)
                        | Response::Ran(..)
                        | Response::Rebased(..)
                        | Response::Removed(..)
                        | Response::Reset(..)
                        | Response::Resolved(..)
                        | Response::Rewritten(..)
                        | Response::Scanned(..)
                        | Response::Set(..)
                        | Response::Staged(..)
                        | Response::Stashed(..)
                        | Response::Switched(..)
                        | Response::Syntax(..)
                        | Response::Tagged(..)
                        | Response::Undone(..),
                    ) => {}
                }
            }
        }

        fn wait_until_quiet(&self) {
            while self.worker.rx.recv_timeout(QUIET).is_ok() {}
        }
    }

    #[test]
    fn a_blame_that_waits_gives_its_place_to_the_last_one() {
        let project = Project::loaded();
        let commit = project.repo.head().unwrap().target().unwrap();
        let orders = ["a", "b", "c"].map(|name| {
            return blame::Order {
                source: blame::Source::Commit,
                start: file_history::Start {
                    commit,
                    path: RepoFilePath::new(name),
                },
            };
        });
        for order in orders.clone() {
            project.worker.send(Request::Blame(project.path(), order));
        }
        let last = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| {
            return matches!(response, Response::Blame(_, order, Ok(_)) if Some(order) == orders.last());
        });
        assert!(last.is_some());
    }

    #[test]
    fn a_change_of_a_worktree_loads_again_only_when_the_project_is_followed() {
        let project = Project::loaded();
        fs::write(
            project.path().as_path().join("new.txt"),
            "new",
        )
        .unwrap();
        assert!(
            project.worker.rx.recv_timeout(QUIET).is_err(),
            "not followed"
        );
        project.worker.send(Request::Follow(Some(project.path())));
        project.wait_for(|snap| return snap.worktrees[0].changes.count() == 1);
        // The next read is at the end of the interval
        fs::write(
            project.path().as_path().join("next.txt"),
            "next",
        )
        .unwrap();
        project.wait_for(|snap| return snap.worktrees[0].changes.count() == 2);
        project.worker.send(Request::Follow(None));
        project.wait_until_quiet();
        fs::write(
            project.path().as_path().join("last.txt"),
            "last",
        )
        .unwrap();
        let is_quiet = project.worker.rx.recv_timeout(CHECK_INTERVAL + QUIET);
        assert!(
            is_quiet.is_err(),
            "not followed any more"
        );
    }

    #[test]
    fn a_checkout_loads_again() {
        let project = Project::loaded();
        let head = project.repo.head().unwrap().peel_to_commit().unwrap();
        project.repo.branch("other", &head, false).unwrap();
        project.repo.set_head("refs/heads/other").unwrap();
        project.wait_for(|snap| return snap.worktrees[0].branch == Some(branch_name("other")));
    }

    #[test]
    fn a_commit_gives_its_result_then_loads_again() {
        let project = Project::loaded();
        let mut config = project.repo.config().unwrap();
        config.set_str("core.hooksPath", "no-hooks").unwrap();
        fs::write(
            project.dir.path().join("new.txt"),
            "new",
        )
        .unwrap();
        let mut index = project.repo.index().unwrap();
        index.add_path(Path::new("new.txt")).unwrap();
        index.write().unwrap();
        project.wait_until_quiet();
        project.worker.send(Request::Commit(
            project.path(),
            project.path().main_worktree(),
            commit::Order {
                amended: None,
                message: "feat: new".to_owned(),
            },
        ));
        let committed = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::Committed(..)));
        assert!(matches!(
            committed,
            Some(Response::Committed(_, _, Ok(_)))
        ));
        project.wait_for(|snap| {
            return snap.commits.len() == 2 && snap.worktrees[0].changes.is_empty();
        });
    }

    #[test]
    fn a_commit_in_a_nested_git_folder_loads_both_projects() {
        let project = Project::loaded();
        let path = project.repo.path().join("modules/sub");
        let sub = Repository::init(&path).unwrap();
        commit(&sub, &[]);
        project.worker.send(Request::Load(ProjectPath::new(
            path.clone(),
        )));
        project.wait_for_path(&path, |snap| {
            return snap.commits.len() == 1;
        });
        project.wait_until_quiet();

        let head = sub.head().unwrap().target().unwrap();
        commit(&sub, &[head]);
        let mut loaded = HashSet::new();
        while let Ok(response) = project.worker.rx.recv_timeout(QUIET) {
            match response {
                Response::Added(..)
                | Response::Blame(..)
                | Response::Checked(_)
                | Response::Committed(..)
                | Response::DeletePlanned(..)
                | Response::DeletePlannedOnRemote(..)
                | Response::Deleted(..)
                | Response::DeletedOnRemote(..)
                | Response::DeletedTag(..)
                | Response::Diff(..)
                | Response::Discarded(..)
                | Response::Failed(..)
                | Response::Fetched(..)
                | Response::FileHistory(..)
                | Response::Files(..)
                | Response::ForcePlanned(..)
                | Response::Forced(..)
                | Response::LineCounts(..)
                | Response::NetworkEnded(..)
                | Response::Picked(..)
                | Response::Planned(..)
                | Response::Pruned(..)
                | Response::PullPlanned(..)
                | Response::PullRequests(..)
                | Response::Pulled(..)
                | Response::Pushed(..)
                | Response::Ran(..)
                | Response::Rebased(..)
                | Response::Removed(..)
                | Response::Reset(..)
                | Response::Resolved(..)
                | Response::Rewritten(..)
                | Response::Scanned(..)
                | Response::Set(..)
                | Response::Staged(..)
                | Response::Stashed(..)
                | Response::Switched(..)
                | Response::Syntax(..)
                | Response::Tagged(..)
                | Response::Undone(..) => {}
                Response::Loaded(changed, _) => {
                    loaded.insert(changed);
                }
            }
        }
        assert_eq!(
            loaded,
            HashSet::from([project.path(), ProjectPath::new(path)])
        );
    }

    #[test]
    fn a_commit_loads_again() {
        let project = Project::loaded();
        let head = project.repo.head().unwrap().target().unwrap();
        commit(&project.repo, &[head]);
        project.wait_for(|snap| return snap.commits.len() == 2);
    }

    #[test]
    fn a_deletion_on_remote_gives_its_result_then_loads_again() {
        let project = Project::loaded();
        let server = TempDir::new().unwrap();
        let bare = Repository::init_bare(server.path()).unwrap();
        let root = project.repo.head().unwrap().target().unwrap();
        let mut origin = project
            .repo
            .remote(
                "origin",
                server.path().to_str().unwrap(),
            )
            .unwrap();
        origin
            .push(
                &[format!("{root}:refs/heads/fix")],
                None,
            )
            .unwrap();
        let remote = ref_name("refs/remotes/origin/fix");
        project.repo.reference(remote.as_str(), root, true, "test").unwrap();
        project.wait_for(|snap| {
            return snap.items.iter().any(|item| return item.full_name() == Some(&remote));
        });
        let target = delete_remote_branch::Target {
            branch: branch_name("fix"),
            remote: remote_name("origin"),
        };
        let plan = delete_remote_branch::plan(&project.path(), &target).unwrap();
        project.worker.send(Request::DeleteOnRemote(
            project.path(),
            plan,
        ));
        let deleted = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::DeletedOnRemote(..)));
        assert!(matches!(
            deleted,
            Some(Response::DeletedOnRemote(_, _, Ok(())))
        ));
        assert!(bare.find_reference("refs/heads/fix").is_err());
        project.wait_for(|snap| {
            return snap.items.iter().all(|item| return item.full_name() != Some(&remote));
        });
    }

    #[test]
    fn a_fetch_gives_its_result_then_loads_again() {
        let project = Project::loaded();
        // The project fetches its own branch
        let url = project.path();
        project
            .repo
            .remote(
                "origin",
                url.as_path().to_str().unwrap(),
            )
            .unwrap();
        project.wait_until_quiet();
        project.worker.send(Request::Fetch(
            project.path(),
            Trigger::Click,
        ));
        let fetched = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::Fetched(..)));
        assert!(matches!(fetched, Some(Response::Fetched(_, _, Ok(changed))) if changed.branches == 1));
        let read = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::PullRequests(..)));
        // The origin is a folder
        assert!(matches!(
            read,
            Some(Response::PullRequests(
                _,
                After::Fetch,
                Ok(None)
            ))
        ));
        project.wait_for(|snap| {
            return snap.items.iter().any(|item| return item.name.starts_with("origin/"));
        });
    }

    #[test]
    fn a_fetch_of_the_timer_does_not_show_its_commands() {
        let project = Project::loaded();
        let url = project.path();
        project
            .repo
            .remote(
                "origin",
                url.as_path().to_str().unwrap(),
            )
            .unwrap();
        for (trigger, is_shown) in [
            (Trigger::Timer, false),
            (Trigger::Click, true),
        ] {
            project.wait_until_quiet();
            project.worker.send(Request::Fetch(project.path(), trigger));
            // The pull requests come after the end of the fetch
            let responses: Vec<Response> =
                iter::from_fn(|| return project.worker.rx.recv_timeout(QUIET).ok()).collect();
            let is_ran = responses
                .iter()
                .any(|response| return matches!(response, Response::Ran(..)));
            assert_eq!(is_ran, is_shown, "{trigger:?}");
            let is_done = responses.iter().any(|response| {
                return matches!(response, Response::Fetched(_, found, Ok(_)) if *found == trigger);
            });
            assert!(is_done, "{trigger:?}");
        }
    }

    #[test]
    fn a_load_does_not_cause_a_new_load() {
        let project = Project::loaded();
        assert!(project.worker.rx.recv_timeout(QUIET).is_err());
    }

    #[test]
    fn a_missing_folder_of_a_worktree_loads_again() {
        let project = Project::loaded();
        let folder = project.dir.path().join("linked");
        project.repo.worktree("linked", &folder, None).unwrap();
        let shows = |is_missing: bool| {
            project.wait_for(|snap| {
                return snap
                    .worktrees
                    .get(1)
                    .is_some_and(|linked| return linked.prunable == is_missing);
            });
        };
        shows(false);
        project.wait_until_quiet();
        project.worker.send(Request::Follow(Some(project.path())));
        let moved = project.dir.path().join("moved");
        fs::rename(&folder, &moved).unwrap();
        shows(true);
        fs::rename(&moved, &folder).unwrap();
        shows(false);
    }

    #[test]
    fn a_new_count_of_the_lines_stops_the_one_before() {
        let project = Project::loaded();
        let commit = project.repo.head().unwrap().target().unwrap();
        let sets = [
            vec![ChangeSet::Commit(commit)],
            vec![ChangeSet::Unstaged(
                project.path().main_worktree(),
            )],
        ];
        for asked in sets.clone() {
            project.worker.send(Request::LineCounts(
                project.path(),
                asked,
            ));
        }
        let last = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| {
            return matches!(response, Response::LineCounts(found, Ok(_)) if Some(found) == sets.last());
        });
        assert!(last.is_some());
    }

    #[test]
    fn a_new_limit_of_the_history_is_for_the_next_load() {
        let project = Project::loaded();
        project.worker.send(Request::LimitHistory(0));
        project.worker.send(Request::Load(project.path()));
        project.wait_for(|snap| return snap.commits.is_empty() && snap.truncated);
    }

    #[test]
    fn a_new_read_of_a_history_stops_the_one_before() {
        let project = Project::loaded();
        let commit = project.repo.head().unwrap().target().unwrap();
        let starts = ["a", "b"].map(|name| {
            return file_history::Start {
                commit,
                path: RepoFilePath::new(name),
            };
        });
        for start in starts.clone() {
            project.worker.send(Request::FileHistory(
                project.path(),
                start,
            ));
        }
        let last = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| {
            return matches!(response, Response::FileHistory(_, start, Ok(_)) if Some(start) == starts.last());
        });
        assert!(last.is_some());
    }

    #[test]
    fn a_new_read_of_the_colors_stops_the_one_before() {
        let project = Project::loaded();
        let commit = project.repo.head().unwrap().target().unwrap();
        let files = ["a", "b"].map(|name| {
            return ChangedFile {
                kind: ChangeKind::Modified,
                old_path: None,
                path: RepoFilePath::new(name),
            };
        });
        for file in files.clone() {
            let change_set = ChangeSet::Commit(commit);
            project.worker.send(Request::Syntax(
                project.path(),
                change_set,
                file,
            ));
        }
        let last = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| {
            return matches!(response, Response::Syntax(_, _, file, _) if Some(file) == files.last());
        });
        assert!(last.is_some());
    }

    #[test]
    fn a_project_is_watched_before_its_load() {
        let project = Project::loaded();
        let root = project.repo.head().unwrap().target().unwrap();
        commit(&project.repo, &[root]);
        project.wait_until_quiet();
        project.worker.send(Request::Forget(project.path()));
        let root = root.to_string();
        let (folder, file) = root.split_at(2);
        let object = project.repo.path().join("objects").join(folder).join(file);
        let hidden = project.path().as_path().join("hidden");
        fs::rename(&object, &hidden).unwrap();

        // This load fails: only a watch that started before it can see the repair
        project.worker.send(Request::Load(project.path()));
        let response = project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        assert!(matches!(
            response,
            Response::Failed(_, LoadError::ReadHistory(_))
        ));
        fs::rename(&hidden, &object).unwrap();
        project.wait_for(|snap| return snap.commits.len() == 2);
    }

    #[test]
    fn a_pull_moves_the_branch_then_loads_again() {
        let project = Project::loaded();
        // The project fetches its own branches
        let url = project.path();
        project
            .repo
            .remote(
                "origin",
                url.as_path().to_str().unwrap(),
            )
            .unwrap();
        let root = project.repo.head().unwrap().peel_to_commit().unwrap();
        let main = project.repo.head().unwrap().shorthand().unwrap().to_owned();
        project.repo.branch("late", &root, false).unwrap();
        let mut config = project.repo.config().unwrap();
        config.set_str("branch.late.remote", "origin").unwrap();
        config
            .set_str(
                "branch.late.merge",
                &format!("refs/heads/{main}"),
            )
            .unwrap();
        commit(&project.repo, &[root.id()]);
        let next = project.repo.head().unwrap().target().unwrap();
        project.wait_until_quiet();
        project.worker.send(Request::Pull(
            project.path(),
            branch_name("late"),
        ));
        let pulled = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::Pulled(..)));
        assert!(
            matches!(pulled, Some(Response::Pulled(_, _, Ok(found))) if found.commits == 1 && found.old == root.id())
        );
        project.wait_for(|snap| {
            return snap
                .items
                .iter()
                .any(|item| return item.name == "late" && item.tip == next);
        });
    }

    #[test]
    fn a_pull_shows_its_fetch_and_the_equivalent_of_its_merge() {
        let project = Project::loaded();
        let server = TempDir::new().unwrap();
        let root = project.repo.head().unwrap().target().unwrap();
        let url = server.path().to_str().unwrap();
        Repository::init_bare(server.path()).unwrap();
        let mut origin = project.repo.remote("origin", url).unwrap();
        commit(&project.repo, &[root]);
        let next = project.repo.head().unwrap().target().unwrap();
        origin.push(&["HEAD:refs/heads/dev"], None).unwrap();
        let tip = project.repo.find_commit(root).unwrap();
        project.repo.branch("dev", &tip, false).unwrap();
        let mut config = project.repo.config().unwrap();
        config.set_str("branch.dev.remote", "origin").unwrap();
        config.set_str("branch.dev.merge", "refs/heads/dev").unwrap();
        project.worker.send(Request::Pull(
            project.path(),
            branch_name("dev"),
        ));
        let commands = project.wait_for_commands();
        let shown: Vec<_> = commands
            .iter()
            .map(|command| return (command.short(), command.is_run()))
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "git fetch --prune --prune-tags --force --no-recurse-submodules origin".to_owned(),
                    true
                ),
                (
                    "git fetch . origin/dev:dev".to_owned(),
                    false
                ),
            ]
        );
        let dev = project.repo.refname_to_id("refs/heads/dev").unwrap();
        assert_eq!(dev, next);
    }

    #[test]
    fn a_push_gives_its_result_then_loads_again() {
        let project = Project::loaded();
        let server = TempDir::new().unwrap();
        let bare = Repository::init_bare(server.path()).unwrap();
        project
            .repo
            .remote(
                "origin",
                server.path().to_str().unwrap(),
            )
            .unwrap();
        let root = project.repo.head().unwrap().target().unwrap();
        let main = project.repo.head().unwrap().shorthand().unwrap().to_owned();
        // The server gets the first commit
        let mut config = project.repo.config().unwrap();
        config
            .set_str(
                &format!("branch.{main}.remote"),
                "origin",
            )
            .unwrap();
        config
            .set_str(
                &format!("branch.{main}.merge"),
                &format!("refs/heads/{main}"),
            )
            .unwrap();
        let remote = ref_name(&format!("refs/remotes/origin/{main}"));
        project.repo.reference(remote.as_str(), root, true, "test").unwrap();
        commit(&project.repo, &[root]);
        let next = project.repo.head().unwrap().target().unwrap();
        project.wait_until_quiet();
        project.worker.send(Request::Push(
            project.path(),
            branch_name(&main),
        ));
        let pushed = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::Pushed(..)));
        assert!(matches!(
            pushed,
            Some(Response::Pushed(_, _, Ok(1)))
        ));
        assert_eq!(
            bare.refname_to_id(&format!("refs/heads/{main}")).unwrap(),
            next
        );
        project.wait_for(|snap| {
            return snap
                .items
                .iter()
                .any(|item| return item.full_name() == Some(&remote) && item.tip == next);
        });
    }

    #[test]
    fn a_rebase_gives_its_plan_then_loads_again() {
        let project = Project::loaded();
        let root = project.repo.head().unwrap().peel_to_commit().unwrap();
        project.repo.branch("late", &root, false).unwrap();
        commit(&project.repo, &[root.id()]);
        let main = ref_name(project.repo.head().unwrap().name().unwrap());
        project.wait_until_quiet();
        let request = Request::PlanRebase(
            project.path(),
            branch_name("late"),
            main.clone(),
        );
        project.worker.send(request);
        let plan = match project.worker.rx.recv_timeout(TIMEOUT).unwrap() {
            Response::Planned(_, branch, onto, Ok(plan)) => {
                assert_eq!((branch.as_str(), onto), ("late", main));
                plan
            }
            Response::Added(..)
            | Response::Blame(..)
            | Response::Checked(_)
            | Response::Committed(..)
            | Response::DeletePlanned(..)
            | Response::DeletePlannedOnRemote(..)
            | Response::Deleted(..)
            | Response::DeletedOnRemote(..)
            | Response::DeletedTag(..)
            | Response::Diff(..)
            | Response::Discarded(..)
            | Response::Failed(..)
            | Response::Fetched(..)
            | Response::FileHistory(..)
            | Response::Files(..)
            | Response::ForcePlanned(..)
            | Response::Forced(..)
            | Response::LineCounts(..)
            | Response::Loaded(..)
            | Response::NetworkEnded(..)
            | Response::Picked(..)
            | Response::Planned(..)
            | Response::Pruned(..)
            | Response::PullPlanned(..)
            | Response::PullRequests(..)
            | Response::Pulled(..)
            | Response::Pushed(..)
            | Response::Ran(..)
            | Response::Rebased(..)
            | Response::Removed(..)
            | Response::Reset(..)
            | Response::Resolved(..)
            | Response::Rewritten(..)
            | Response::Scanned(..)
            | Response::Set(..)
            | Response::Staged(..)
            | Response::Stashed(..)
            | Response::Switched(..)
            | Response::Syntax(..)
            | Response::Tagged(..)
            | Response::Undone(..) => panic!("no plan"),
        };
        project.worker.send(Request::Rebase(project.path(), plan));
        project.wait_for(|snap| {
            return snap
                .items
                .iter()
                .any(|item| return item.name == "late" && item.tip != root.id());
        });
    }

    #[test]
    fn a_recreated_repository_is_watched_again() {
        let project = Project::loaded();
        fs::remove_dir_all(project.repo.path()).unwrap();
        project.wait_until_quiet();
        let repo = Repository::init(project.path().as_path()).unwrap();
        commit(&repo, &[]);
        project.worker.send(Request::Load(project.path()));
        project.wait_for(|snap| return snap.commits.len() == 1);
        project.wait_until_quiet();

        let head = repo.head().unwrap().target().unwrap();
        commit(&repo, &[head]);
        project.wait_for(|snap| return snap.commits.len() == 2);
    }

    #[test]
    fn a_request_does_not_wait_for_the_end_of_the_events() {
        let project = Project::loaded();
        let events = project.worker.tx.clone();
        let file = project.repo.path().join("pack");
        thread::spawn(move || {
            for _ in 0_u8..100 {
                if events.send(Msg::FsChanged(file.clone())).is_err() {
                    return;
                }
                thread::sleep(DEBOUNCE / 6);
            }
        });
        project.worker.send(Request::Load(project.path()));
        project.worker.rx.recv_timeout(QUIET).unwrap();
    }

    #[test]
    fn a_rewrite_and_its_undo_load_again() {
        let project = Project::loaded();
        let root = project.repo.head().unwrap().target().unwrap();
        commit(&project.repo, &[root]);
        let old = project.repo.head().unwrap().target().unwrap();
        let branch = project.repo.head().unwrap().shorthand().unwrap().to_owned();
        project.wait_until_quiet();
        let order = rewrite::Order {
            branch: branch_name(&branch),
            edit: rewrite::Edit::Message {
                commit: old,
                text: "better".to_owned(),
            },
            tip: old,
        };
        project.worker.send(Request::Rewrite(project.path(), order));
        project.wait_for(|snap| return snap.commits[0].summary == "better");
        let new = project.repo.head().unwrap().target().unwrap();
        project.wait_until_quiet();
        let back = undo::Order {
            branch: branch_name(&branch),
            from: new,
            is_soft: false,
            to: old,
        };
        project.worker.send(Request::Undo(project.path(), back));
        project.wait_for(|snap| return snap.commits[0].oid == old);
    }

    #[test]
    fn a_setting_loads_again() {
        let project = Project::loaded();
        let head = project.repo.head().unwrap().peel_to_commit().unwrap();
        project.repo.branch("old", &head, false).unwrap();
        let change = Change::Rename {
            from: branch_name("old"),
            to: branch_name("new"),
        };
        project.worker.send(Request::Set(
            project.path(),
            change.clone(),
        ));
        project.wait_for(|snap| return snap.items.iter().any(|item| return item.name == "new"));
        project.wait_until_quiet();
        // The old name does not exist any more
        project.worker.send(Request::Set(project.path(), change));
        let response = project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        assert!(matches!(
            response,
            Response::Set(_, _, Err(WriteError::Git(_)))
        ));
    }

    #[test]
    fn a_staged_file_loads_again() {
        let project = Project::loaded();
        fs::write(
            project.dir.path().join("new.txt"),
            "new",
        )
        .unwrap();
        let mut index = project.repo.index().unwrap();
        index.add_path(Path::new("new.txt")).unwrap();
        index.write().unwrap();
        project.wait_for(|snap| return !snap.worktrees[0].changes.is_empty());
    }

    #[test]
    fn a_stash_shows_its_command_and_loads_again() {
        let project = Project::loaded();
        fs::write(
            project.dir.path().join("new.txt"),
            "new",
        )
        .unwrap();
        let mut index = project.repo.index().unwrap();
        index.add_path(Path::new("new.txt")).unwrap();
        index.write().unwrap();
        project.wait_until_quiet();
        let send = |order| project.worker.send(Request::Stash(project.path(), order));
        let main = project.path().main_worktree();
        send(stash::Order::Create(
            main,
            "form".to_owned(),
        ));
        let commands = project.wait_for_commands();
        assert_eq!(
            commands[0].short(),
            "git stash push --staged --message form"
        );
        assert!(commands[0].is_run());
        project.wait_for(|snap| {
            return snap.stashes.len() == 1 && snap.worktrees[0].changes.is_empty();
        });
        let snap = git::load(&project.path(), 10).unwrap();
        send(stash::Order::Drop(
            snap.stashes[0].clone(),
        ));
        let dropped = project.wait_for_commands();
        assert_eq!(
            dropped[0].short(),
            "git stash drop 'stash@{0}'"
        );
        project.wait_for(|loaded| return loaded.stashes.is_empty());
    }

    #[test]
    fn a_step_of_a_rebase_gives_its_result() {
        let project = Project::loaded();
        let order = resolve::Order::Continue(
            project.path().main_worktree(),
            Operation::Rebase,
        );
        project.worker.send(Request::Resolve(
            project.path(),
            order.clone(),
        ));
        let refused = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::Resolved(..)));
        assert!(matches!(
            refused,
            Some(Response::Resolved(_, asked, Err(resolve::Refusal::NotInProgress(_)))) if asked == order
        ));
    }

    #[test]
    fn a_switch_gives_its_result_and_loads_again() {
        let project = Project::loaded();
        let head = project.repo.head().unwrap().peel_to_commit().unwrap();
        project.repo.branch("other", &head, false).unwrap();
        project.wait_until_quiet();
        project.worker.send(Request::Switch(
            project.path(),
            project.path().main_worktree(),
            ref_name("refs/heads/other"),
        ));
        let commands = project.wait_for_commands();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].short(), "git switch other");
        let response = project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        assert!(matches!(response, Response::Switched(_, Ok(local)) if local == branch_name("other")));
        project.wait_for(|snap| return snap.worktrees[0].branch == Some(branch_name("other")));
    }

    #[test]
    fn a_tag_goes_on_its_remote_then_away() {
        let project = Project::loaded();
        let server = TempDir::new().unwrap();
        let bare = Repository::init_bare(server.path()).unwrap();
        let url = server.path().to_str().unwrap();
        project.repo.remote("origin", url).unwrap();
        let at = project.repo.head().unwrap().target().unwrap();
        project.wait_until_quiet();
        let order = tag::Order {
            at,
            name: tag_name("v1"),
            remote: Some(remote_name("origin")),
        };
        project.worker.send(Request::Tag(
            project.path(),
            order.clone(),
        ));
        let tagged = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::Tagged(..)));
        assert!(matches!(tagged, Some(Response::Tagged(_, found, Ok(()))) if found == order));
        assert_eq!(
            bare.refname_to_id("refs/tags/v1").unwrap(),
            at
        );
        let deletion = tag::Deletion {
            name: tag_name("v1"),
            remote: order.remote,
        };
        project.worker.send(Request::DeleteTag(
            project.path(),
            deletion,
        ));
        let deleted = iter::repeat_with(|| {
            return project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        })
        .find(|response| return matches!(response, Response::DeletedTag(..)));
        assert!(matches!(deleted, Some(Response::DeletedTag(_, _, Ok(old))) if old == at));
        assert!(bare.find_reference("refs/tags/v1").is_err());
    }

    #[test]
    fn a_worker_that_the_ui_drops_stops_its_thread() {
        let worker = Worker::spawn(egui::Context::default(), 100).unwrap();
        let messages = worker.tx.clone();
        drop(worker);
        let end = Instant::now().checked_add(TIMEOUT).unwrap();
        while messages.send(Msg::EventsLost).is_ok() {
            assert!(
                Instant::now() < end,
                "the thread still reads its messages"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn commit(
        repo: &Repository,
        parents: &[Oid],
    ) {
        let author = Signature::now("Test", "test@example.com").unwrap();
        let tree_id = repo.treebuilder(None).unwrap().write().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let commits: Vec<_> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<_> = commits.iter().collect();
        repo.commit(
            Some("HEAD"),
            &author,
            &author,
            "test",
            &tree,
            &links,
        )
        .unwrap();
    }

    #[test]
    fn diff_gives_the_diff_of_a_file_or_the_error() {
        let project = Project::loaded();
        let mut builder = project.repo.treebuilder(None).unwrap();
        let blob = project.repo.blob(b"text\n").unwrap();
        builder.insert("new", blob, 0o100_644_i32).unwrap();
        let tree = project.repo.find_tree(builder.write().unwrap()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let added = project
            .repo
            .commit(
                None,
                &author,
                &author,
                "test",
                &tree,
                &[],
            )
            .unwrap();
        let [found, missing] = ["new", "missing"].map(|path| {
            let file = ChangedFile {
                kind: ChangeKind::Added,
                old_path: None,
                path: RepoFilePath::new(path),
            };
            let change_set = ChangeSet::Commit(added);
            project.worker.send(Request::Diff(
                project.path(),
                change_set.clone(),
                file.clone(),
                View::default(),
            ));
            // The new objects can also cause a load
            loop {
                match project.worker.rx.recv_timeout(TIMEOUT).unwrap() {
                    Response::Added(..)
                    | Response::Blame(..)
                    | Response::Checked(_)
                    | Response::Committed(..)
                    | Response::DeletePlanned(..)
                    | Response::DeletePlannedOnRemote(..)
                    | Response::Deleted(..)
                    | Response::DeletedOnRemote(..)
                    | Response::DeletedTag(..)
                    | Response::Discarded(..)
                    | Response::Failed(..)
                    | Response::Fetched(..)
                    | Response::FileHistory(..)
                    | Response::Files(..)
                    | Response::ForcePlanned(..)
                    | Response::Forced(..)
                    | Response::LineCounts(..)
                    | Response::Loaded(..)
                    | Response::NetworkEnded(..)
                    | Response::Picked(..)
                    | Response::Planned(..)
                    | Response::Pruned(..)
                    | Response::PullPlanned(..)
                    | Response::PullRequests(..)
                    | Response::Pulled(..)
                    | Response::Pushed(..)
                    | Response::Ran(..)
                    | Response::Rebased(..)
                    | Response::Removed(..)
                    | Response::Reset(..)
                    | Response::Resolved(..)
                    | Response::Rewritten(..)
                    | Response::Scanned(..)
                    | Response::Set(..)
                    | Response::Staged(..)
                    | Response::Stashed(..)
                    | Response::Switched(..)
                    | Response::Syntax(..)
                    | Response::Tagged(..)
                    | Response::Undone(..) => {}
                    Response::Diff(_, read, asked, _, result) => {
                        assert_eq!((read, asked), (change_set, file));
                        return result;
                    }
                }
            }
        });
        assert!(matches!(found, Ok(FileDiff::Text(text)) if text.lines.len() == 2));
        assert!(matches!(
            missing,
            Err(DiffError::NoChange)
        ));
    }

    #[test]
    fn files_gives_the_files_of_a_commit_or_the_error() {
        let project = Project::loaded();
        let head = project.repo.head().unwrap().target().unwrap();
        let missing = Oid::from_bytes(&[1; 20]).unwrap();
        for oid in [head, missing] {
            project.worker.send(Request::Files(
                project.path(),
                CommitRange::one(oid),
            ));
        }
        let first = project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        assert!(
            matches!(first, Response::Files(_, range, Ok(files)) if range == CommitRange::one(head) && files.is_empty())
        );
        let second = project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        assert!(
            matches!(second, Response::Files(_, range, Err(FilesError::ReadCommit(_))) if range == CommitRange::one(missing))
        );
    }

    #[test]
    fn lost_events_load_the_watched_projects_again() {
        let project = Project::loaded();
        project.worker.tx.send(Msg::EventsLost).unwrap();
        project.wait_for(|snap| return snap.commits.len() == 1);
    }

    #[test]
    fn the_operations_of_the_network_wait_for_their_turn() {
        let project = Project::loaded();
        let server = TempDir::new().unwrap();
        Repository::init_bare(server.path()).unwrap();
        let url = server.path().to_str().unwrap();
        project.repo.remote("origin", url).unwrap();
        let at = project.repo.head().unwrap().target().unwrap();
        project.wait_until_quiet();
        let create = || {
            let order = tag::Order {
                at,
                name: tag_name("v1"),
                remote: Some(remote_name("origin")),
            };
            return Request::Tag(project.path(), order);
        };
        let delete = || {
            let order = tag::Deletion {
                name: tag_name("v1"),
                remote: Some(remote_name("origin")),
            };
            return Request::DeleteTag(project.path(), order);
        };
        let fetch = Request::Fetch(project.path(), Trigger::Click);
        // Each one needs the end of the one before: the second deletion has no tag, and does not stop the queue
        for request in [
            create(),
            delete(),
            delete(),
            create(),
            fetch,
        ] {
            project.worker.send(request);
        }
        let mut ends = Vec::new();
        while ends.len() < 10 {
            let response = project.worker.rx.recv_timeout(TIMEOUT).unwrap();
            #[expect(clippy::wildcard_enum_match_arm, reason = "the loads come between the operations")]
            match response {
                Response::DeletedTag(_, _, Err(tag::Refusal::Gone)) => ends.push("gone"),
                Response::DeletedTag(_, _, Ok(_)) => ends.push("deleted"),
                Response::Fetched(_, _, Ok(changed)) if changed.tags == 0 => ends.push("fetched"),
                Response::NetworkEnded(_) => ends.push("end"),
                Response::Tagged(_, _, Ok(())) => ends.push("created"),
                _ => {}
            }
        }
        let expected = [
            "created",
            "deleted",
            "gone",
            "created",
            "fetched",
        ];
        assert_eq!(
            ends,
            expected.map(|text| return [text, "end"]).concat()
        );
    }
}
