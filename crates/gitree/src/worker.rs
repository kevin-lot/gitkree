//! Background thread: loads the repositories and watches their .git folders.
//! The UI sends `Request` values, receives `Response` values, and never blocks.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui;
use notify::{Config, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};

use gitree_core::git::{self, RepoSnapshot};

/// Time to group file events (one `git commit` makes tens of
/// them).
const DEBOUNCE: Duration = Duration::from_millis(300);

pub enum Request {
    /// Stop watching this repository
    Forget(PathBuf),
    /// Load (or load again) the repository at this path
    Load(PathBuf),
}

pub enum Response {
    Failed(PathBuf, String),
    /// (requested path, result)
    Loaded(PathBuf, Box<RepoSnapshot>),
}

pub struct Worker {
    pub rx: Receiver<Response>,
    tx: Sender<Msg>,
}

impl Worker {
    pub fn send(&self, req: Request) {
        let _ = self.tx.send(Msg::Ui(req));
    }

    pub fn spawn(ctx: egui::Context, max_commits: usize) -> io::Result<Self> {
        let (tx, msg_rx) = mpsc::channel::<Msg>();
        let (resp_tx, rx) = mpsc::channel::<Response>();

        let fs_tx = tx.clone();
        let on_event = move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    // A real change always comes with the .lock files
                    if p.extension().is_some_and(|e| e == "lock") {
                        continue;
                    }
                    let _ = fs_tx.send(Msg::FsChanged(p));
                }
            }
        };
        // No access events: a load opens files in .git, and would cause the next load
        let config = Config::default().with_event_kinds(EventKindMask::CORE);
        let watcher = RecommendedWatcher::new(on_event, config).ok();

        thread::Builder::new()
            .name("gitree-worker".into())
            .spawn(move || run(msg_rx, resp_tx, watcher, ctx, max_commits))?;

        Ok(Self { rx, tx })
    }
}

enum Msg {
    FsChanged(PathBuf),
    Ui(Request),
}

fn run(
    rx: Receiver<Msg>,
    tx: Sender<Response>,
    mut watcher: Option<RecommendedWatcher>,
    ctx: egui::Context,
    max_commits: usize,
) {
    // watched .git folder -> project path as the UI knows it
    let mut watched: HashMap<PathBuf, PathBuf> = HashMap::new();
    let mut pending: HashSet<PathBuf> = HashSet::new();

    let project_for = |watched: &HashMap<PathBuf, PathBuf>, p: &Path| {
        watched
            .iter()
            .find(|(git_dir, _)| p.starts_with(git_dir))
            .map(|(_, proj)| proj.clone())
    };

    loop {
        let msg = if pending.is_empty() {
            match rx.recv() {
                Err(_) => return, // the UI is closed
                Ok(m) => Some(m),
            }
        } else {
            match rx.recv_timeout(DEBOUNCE) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };

        match msg {
            Some(Msg::Ui(Request::Load(p))) => {
                pending.insert(p);
            }
            Some(Msg::Ui(Request::Forget(p))) => {
                pending.remove(&p);
                let dirs: Vec<PathBuf> = watched
                    .iter()
                    .filter(|(_, proj)| **proj == p)
                    .map(|(d, _)| d.clone())
                    .collect();
                for d in dirs {
                    watched.remove(&d);
                    if let Some(w) = watcher.as_mut() {
                        let _ = w.unwatch(&d);
                    }
                }
            }
            Some(Msg::FsChanged(p)) => {
                if let Some(proj) = project_for(&watched, &p) {
                    pending.insert(proj);
                }
            }
            None => {
                // The debounce window is over: process all pending events
                for proj in pending.drain() {
                    let resp = match git::load(&proj, max_commits) {
                        Err(e) => Response::Failed(proj, e.message().to_owned()),
                        Ok(snap) => {
                            if !watched.contains_key(&snap.git_dir) {
                                if let Some(w) = watcher.as_mut() {
                                    let _ = w.watch(&snap.git_dir, RecursiveMode::Recursive);
                                }
                                watched.insert(snap.git_dir.clone(), proj.clone());
                            }
                            Response::Loaded(proj, Box::new(snap))
                        }
                    };
                    if tx.send(resp).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use git2::{Oid, Repository, Signature};
    use tempfile::TempDir;

    use super::*;

    /// Long enough for a reload: the debounce, then the load
    const QUIET: Duration = Duration::from_secs(2);
    const TIMEOUT: Duration = Duration::from_secs(10);

    /// A repository with one commit, loaded and watched by a worker
    struct Project {
        dir: TempDir,
        repo: Repository,
        worker: Worker,
    }

    impl Project {
        fn loaded() -> Self {
            let dir = TempDir::new().unwrap();
            let repo = Repository::init(dir.path()).unwrap();
            commit(&repo, &[]);
            let worker = Worker::spawn(egui::Context::default(), 100).unwrap();
            worker.send(Request::Load(dir.path().to_path_buf()));
            let project = Self { dir, repo, worker };
            project.wait_for(|snap| snap.commits.len() == 1);
            project
        }

        /// Waits for a snapshot that shows the change: one change can give more than one load
        fn wait_for(&self, shows_change: impl Fn(&RepoSnapshot) -> bool) {
            let end = Instant::now() + TIMEOUT;
            loop {
                let left = end.saturating_duration_since(Instant::now());
                match self.worker.rx.recv_timeout(left) {
                    Err(e) => panic!("no snapshot shows the change: {e}"),
                    Ok(Response::Failed(_, e)) => panic!("the load failed: {e}"),
                    Ok(Response::Loaded(_, snap)) if shows_change(&snap) => return,
                    Ok(Response::Loaded(..)) => {}
                }
            }
        }
    }

    #[test]
    fn a_checkout_loads_again() {
        let project = Project::loaded();
        let head = project.repo.head().unwrap().peel_to_commit().unwrap();
        project.repo.branch("other", &head, false).unwrap();
        project.repo.set_head("refs/heads/other").unwrap();
        project.wait_for(|snap| snap.worktrees[0].branch.as_deref() == Some("other"));
    }

    #[test]
    fn a_commit_loads_again() {
        let project = Project::loaded();
        let head = project.repo.head().unwrap().target().unwrap();
        commit(&project.repo, &[head]);
        project.wait_for(|snap| snap.commits.len() == 2);
    }

    #[test]
    fn a_load_does_not_cause_a_new_load() {
        let project = Project::loaded();
        assert!(project.worker.rx.recv_timeout(QUIET).is_err());
    }

    #[test]
    fn a_staged_file_loads_again() {
        let project = Project::loaded();
        fs::write(project.dir.path().join("new.txt"), "new").unwrap();
        let mut index = project.repo.index().unwrap();
        index.add_path(Path::new("new.txt")).unwrap();
        index.write().unwrap();
        project.wait_for(|snap| snap.worktrees[0].dirty);
    }

    fn commit(repo: &Repository, parents: &[Oid]) {
        let author = Signature::now("Test", "test@example.com").unwrap();
        let tree = repo.treebuilder(None).unwrap().write().unwrap();
        let tree = repo.find_tree(tree).unwrap();
        let parents: Vec<_> = parents
            .iter()
            .map(|p| repo.find_commit(*p).unwrap())
            .collect();
        let parents: Vec<_> = parents.iter().collect();
        repo.commit(Some("HEAD"), &author, &author, "test", &tree, &parents)
            .unwrap();
    }
}
