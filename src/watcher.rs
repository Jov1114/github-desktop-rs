use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

pub struct RepoWatcher {
    _watcher: Option<RecommendedWatcher>,
    _debounce_thread: Option<thread::JoinHandle<()>>,
    watch_path: Option<PathBuf>,
    notify_rx: Receiver<PathBuf>,
}

impl RepoWatcher {
    pub fn idle() -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            _watcher: None,
            _debounce_thread: None,
            watch_path: None,
            notify_rx: rx,
        }
    }

    pub fn watch(repo_path: PathBuf, repaint_ctx: egui::Context) -> Self {
        let (raw_tx, raw_rx) = mpsc::channel::<PathBuf>();
        let (debounced_tx, debounced_rx) = mpsc::channel::<PathBuf>();
        let root_for_filter = repo_path.clone();

        let watcher_res = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                let relevant = event
                    .paths
                    .iter()
                    .any(|p| is_relevant_repo_change(&root_for_filter, p));
                if relevant {
                    let _ = raw_tx.send(root_for_filter.clone());
                }
            }
        });

        let watcher = match watcher_res {
            Ok(mut w) => {
                if w.watch(&repo_path, RecursiveMode::Recursive).is_ok() {
                    Some(w)
                } else {
                    None
                }
            }
            Err(_) => None,
        };

        let debounce_handle = if watcher.is_some() {
            Some(
                thread::Builder::new()
                    .name("repo-watcher-debounce".into())
                    .spawn(move || debounce_loop(raw_rx, debounced_tx, repaint_ctx))
                    .expect("failed to spawn repo-watcher-debounce"),
            )
        } else {
            None
        };

        Self {
            _watcher: watcher,
            _debounce_thread: debounce_handle,
            watch_path: Some(repo_path),
            notify_rx: debounced_rx,
        }
    }

    pub fn watched_path(&self) -> Option<&Path> {
        self.watch_path.as_deref()
    }

    pub fn poll_changed(&self) -> Option<PathBuf> {
        let mut latest = None;
        while let Ok(p) = self.notify_rx.try_recv() {
            latest = Some(p);
        }
        latest
    }
}

fn debounce_loop(raw_rx: Receiver<PathBuf>, out_tx: Sender<PathBuf>, repaint_ctx: egui::Context) {
    let mut pending: Option<(PathBuf, Instant)> = None;
    loop {
        let wait = match pending {
            Some((_, at)) => {
                let elapsed = at.elapsed();
                if elapsed >= Duration::from_millis(450) {
                    if let Some((path, _)) = pending.take() {
                        if out_tx.send(path).is_err() {
                            break;
                        }
                        repaint_ctx.request_repaint();
                    }
                    continue;
                }
                Duration::from_millis(450) - elapsed
            }
            None => Duration::from_secs(60),
        };

        match raw_rx.recv_timeout(wait) {
            Ok(path) => {
                pending = Some((path, Instant::now()));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some((path, _)) = pending.take() {
                    if out_tx.send(path).is_err() {
                        break;
                    }
                    repaint_ctx.request_repaint();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn is_relevant_repo_change(root: &Path, changed: &Path) -> bool {
    let Ok(rel) = changed.strip_prefix(root) else {
        return false;
    };
    let s = rel.to_string_lossy();
    if s.starts_with("target/") || s.starts_with("node_modules/") || s.starts_with(".next/") {
        return false;
    }
    if let Some(git_rel) = s.strip_prefix(".git/") {
        return git_rel == "HEAD"
            || git_rel == "index"
            || git_rel == "MERGE_HEAD"
            || git_rel == "REBASE_HEAD"
            || git_rel.starts_with("refs/");
    }
    true
}
