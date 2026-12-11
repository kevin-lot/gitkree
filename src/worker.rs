//! Thread de fond : charge les dépôts et surveille leurs dossiers .git.
//! L'UI envoie des `Request`, reçoit des `Response`, et ne bloque jamais.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::git::{self, RepoSnapshot};

/// Délai de regroupement des événements fichiers (un `git commit` en
/// génère des dizaines).
const DEBOUNCE: Duration = Duration::from_millis(300);

pub enum Request {
    /// Charger (ou recharger) le dépôt situé à ce chemin
    Load(PathBuf),
    /// Ne plus surveiller ce dépôt
    Forget(PathBuf),
}

pub enum Response {
    /// (chemin demandé, résultat)
    Loaded(PathBuf, Box<RepoSnapshot>),
    Failed(PathBuf, String),
}

enum Msg {
    Ui(Request),
    FsChanged(PathBuf),
}

pub struct Worker {
    tx: Sender<Msg>,
    pub rx: Receiver<Response>,
}

impl Worker {
    pub fn spawn(ctx: egui::Context, max_commits: usize) -> Self {
        let (tx, msg_rx) = mpsc::channel::<Msg>();
        let (resp_tx, rx) = mpsc::channel::<Response>();

        let fs_tx = tx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    // Les .lock accompagnent toujours une vraie modification
                    if p.extension().is_some_and(|e| e == "lock") {
                        continue;
                    }
                    let _ = fs_tx.send(Msg::FsChanged(p));
                }
            }
        })
        .ok();

        thread::Builder::new()
            .name("gitree-worker".into())
            .spawn(move || run(msg_rx, resp_tx, watcher, ctx, max_commits))
            .expect("impossible de lancer le thread worker");

        Self { tx, rx }
    }

    pub fn send(&self, req: Request) {
        let _ = self.tx.send(Msg::Ui(req));
    }
}

fn run(
    rx: Receiver<Msg>,
    tx: Sender<Response>,
    mut watcher: Option<RecommendedWatcher>,
    ctx: egui::Context,
    max_commits: usize,
) {
    // dossier .git surveillé -> chemin du projet tel que connu par l'UI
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
                Ok(m) => Some(m),
                Err(_) => return, // l'UI est fermée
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
                // Fenêtre de debounce écoulée : on traite tout ce qui attend
                for proj in pending.drain() {
                    let resp = match git::load(&proj, max_commits) {
                        Ok(snap) => {
                            if !watched.contains_key(&snap.git_dir) {
                                if let Some(w) = watcher.as_mut() {
                                    let _ = w.watch(&snap.git_dir, RecursiveMode::Recursive);
                                }
                                watched.insert(snap.git_dir.clone(), proj.clone());
                            }
                            Response::Loaded(proj, Box::new(snap))
                        }
                        Err(e) => Response::Failed(proj, e.message().to_owned()),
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
