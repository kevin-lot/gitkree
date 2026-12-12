//! Background thread: loads the repositories and watches their .git folders.
//! The UI sends `Request` values, receives `Response` values, and never blocks.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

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
                // The system lost some events: this event has no path
                if ev.need_rescan() {
                    let _ = fs_tx.send(Msg::EventsLost);
                }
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
    EventsLost,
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
    // The end of the wait for a request of the UI: continuous events must not delay it
    let mut load_by: Option<Instant> = None;

    loop {
        let wait = load_by.map_or(DEBOUNCE, |t| t.saturating_duration_since(Instant::now()));
        let msg = if pending.is_empty() {
            load_by = None;
            match rx.recv() {
                Err(_) => return, // the UI is closed
                Ok(m) => Some(m),
            }
        } else if wait.is_zero() {
            None
        } else {
            match rx.recv_timeout(wait) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };

        match msg {
            Some(Msg::Ui(Request::Load(p))) => {
                pending.insert(p);
                load_by.get_or_insert_with(|| Instant::now() + DEBOUNCE);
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
            Some(Msg::EventsLost) => pending.extend(watched.values().cloned()),
            Some(Msg::FsChanged(p)) => {
                // The .git folder of a submodule is in the one of its parent: both can match
                let changed = watched.iter().filter(|(git_dir, _)| p.starts_with(git_dir));
                pending.extend(changed.map(|(_, proj)| proj.clone()));
            }
            None => {
                // The debounce window is over: process all pending events
                for proj in pending.drain() {
                    // Before the load, so that no change is lost. At each load, because notify
                    // then repairs the watch of a folder that was deleted and created again.
                    if let (Some(w), Ok(git_dir)) = (watcher.as_mut(), git::git_dir(&proj)) {
                        let _ = w.watch(&git_dir, RecursiveMode::Recursive);
                        watched.entry(git_dir).or_insert_with(|| proj.clone());
                    }
                    let resp = match git::load(&proj, max_commits) {
                        Err(e) => Response::Failed(proj, e.message().to_owned()),
                        Ok(snap) => Response::Loaded(proj, Box::new(snap)),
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
    use std::path::Path;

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

        fn path(&self) -> PathBuf {
            self.dir.path().to_path_buf()
        }

        fn wait_for(&self, shows_change: impl Fn(&RepoSnapshot) -> bool) {
            self.wait_for_path(self.dir.path(), shows_change);
        }

        /// Waits for a snapshot that shows the change: one change can give more than one load
        fn wait_for_path(&self, path: &Path, shows_change: impl Fn(&RepoSnapshot) -> bool) {
            let end = Instant::now() + TIMEOUT;
            loop {
                let left = end.saturating_duration_since(Instant::now());
                match self.worker.rx.recv_timeout(left) {
                    Err(e) => panic!("no snapshot shows the change: {e}"),
                    Ok(Response::Failed(_, e)) => panic!("the load failed: {e}"),
                    Ok(Response::Loaded(p, snap)) if p == path && shows_change(&snap) => return,
                    Ok(Response::Loaded(..)) => {}
                }
            }
        }

        fn wait_until_quiet(&self) {
            while self.worker.rx.recv_timeout(QUIET).is_ok() {}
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
    fn a_commit_in_a_nested_git_folder_loads_both_projects() {
        let project = Project::loaded();
        let path = project.repo.path().join("modules/sub");
        let sub = Repository::init(&path).unwrap();
        commit(&sub, &[]);
        project.worker.send(Request::Load(path.clone()));
        project.wait_for_path(&path, |snap| snap.commits.len() == 1);
        project.wait_until_quiet();

        let head = sub.head().unwrap().target().unwrap();
        commit(&sub, &[head]);
        let mut loaded = HashSet::new();
        while let Ok(resp) = project.worker.rx.recv_timeout(QUIET) {
            if let Response::Loaded(path, _) = resp {
                loaded.insert(path);
            }
        }
        assert_eq!(loaded, HashSet::from([project.path(), path]));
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
    fn a_project_is_watched_before_its_load() {
        let project = Project::loaded();
        let root = project.repo.head().unwrap().target().unwrap();
        commit(&project.repo, &[root]);
        project.wait_until_quiet();
        project.worker.send(Request::Forget(project.path()));
        let root = root.to_string();
        let (folder, file) = root.split_at(2);
        let object = project.repo.path().join("objects").join(folder).join(file);
        let hidden = project.path().join("hidden");
        fs::rename(&object, &hidden).unwrap();

        // This load fails: only a watch that started before it can see the repair
        project.worker.send(Request::Load(project.path()));
        let resp = project.worker.rx.recv_timeout(TIMEOUT).unwrap();
        assert!(matches!(resp, Response::Failed(..)));
        fs::rename(&hidden, &object).unwrap();
        project.wait_for(|snap| snap.commits.len() == 2);
    }

    #[test]
    fn a_recreated_repository_is_watched_again() {
        let project = Project::loaded();
        fs::remove_dir_all(project.repo.path()).unwrap();
        project.wait_until_quiet();
        let repo = Repository::init(project.path()).unwrap();
        commit(&repo, &[]);
        project.worker.send(Request::Load(project.path()));
        project.wait_for(|snap| snap.commits.len() == 1);
        project.wait_until_quiet();

        let head = repo.head().unwrap().target().unwrap();
        commit(&repo, &[head]);
        project.wait_for(|snap| snap.commits.len() == 2);
    }

    #[test]
    fn a_request_does_not_wait_for_the_end_of_the_events() {
        let project = Project::loaded();
        let events = project.worker.tx.clone();
        let file = project.repo.path().join("pack");
        thread::spawn(move || {
            for _ in 0..100 {
                let _ = events.send(Msg::FsChanged(file.clone()));
                thread::sleep(DEBOUNCE / 6);
            }
        });
        project.worker.send(Request::Load(project.path()));
        assert!(project.worker.rx.recv_timeout(QUIET).is_ok());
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

    #[test]
    fn lost_events_load_the_watched_projects_again() {
        let project = Project::loaded();
        project.worker.tx.send(Msg::EventsLost).unwrap();
        project.wait_for(|snap| snap.commits.len() == 1);
    }
}
