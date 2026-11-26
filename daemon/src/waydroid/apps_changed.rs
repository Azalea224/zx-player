//! `AppsChanged` (docs/api.md, docs/waydroid-integration.md §6.14).
//!
//! The session keeps a `waydroid.<pkg>.desktop` entry for every launcher app in
//! `<xdg_data_home>/applications`. It writes the entry when a package is added
//! or updated, deletes it when the package is removed, and rewrites all of them
//! when Android unlocks the user at boot (user_manager.py:94-162). This task
//! watches that directory with inotify:
//!
//! * every entry change kicks the ready poller at once (§6.9);
//! * entry changes, and requests from app operations that changed a package
//!   without an entry, bump a counter once things are quiet. A burst such as
//!   the boot-time rewrite gives one signal.
//!
//! A watch that can't be set up (the session creates the directory only after
//! the container started, session_manager.py:98,107) is retried.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use inotify::{EventMask, EventStream, Inotify, WatchMask};
use tokio::sync::{watch, Notify};
use tokio::time::{sleep_until, Instant};
use tracing::debug;

use super::readiness::XDG_DATA_HOME;
use crate::backend::Status;

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Signal once no change has come in for this long...
    pub quiet: Duration,
    /// ...but at most this long after the first change of a burst.
    pub max: Duration,
    /// How long to wait before retrying a watch that failed.
    pub retry: Duration,
}

/// Changes waiting to be signalled.
#[derive(Debug, Default, Clone, Copy)]
struct Burst {
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Burst {
    fn add(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    /// When to signal: `quiet` after the last change, at most `max` after the first.
    fn due(&self, t: &Timing) -> Option<Instant> {
        Some((self.last? + t.quiet).min(self.first? + t.max))
    }
}

/// `waydroid.<pkg>.desktop`. GLib saves an entry by renaming a temporary
/// `<entry>.XXXXXX` file over it, so the rename carries the entry's name.
fn is_app_entry(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    name.starts_with("waydroid.") && name.ends_with(".desktop")
}

fn applications_dir(st: &Status) -> Option<PathBuf> {
    st.details
        .get(XDG_DATA_HOME)
        .map(|d| Path::new(d).join("applications"))
}

type Events = EventStream<[u8; 4096]>;

fn watch_dir(dir: &Path) -> std::io::Result<Events> {
    let ino = Inotify::init()?;
    ino.watches().add(
        dir,
        WatchMask::CREATE
            | WatchMask::CLOSE_WRITE
            | WatchMask::MOVED_TO
            | WatchMask::MOVED_FROM
            | WatchMask::DELETE,
    )?;
    ino.into_event_stream([0u8; 4096])
}

async fn sleep_until_some(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The watcher task. It follows the session's `xdg_data_home` in `status`.
/// `request` asks for a signal, and `changes` is the counter it bumps.
pub async fn run(
    mut status: watch::Receiver<Status>,
    ready_kick: Arc<Notify>,
    request: Arc<Notify>,
    changes: watch::Sender<u64>,
    t: Timing,
) {
    let mut dir: Option<PathBuf> = None;
    let mut events: Option<Events> = None;
    // When to (re)try watching `dir`. `None` while watching, or without a session.
    let mut retry_at: Option<Instant> = None;
    // Log a failing watch once, not on every retry.
    let mut failing = false;
    let mut burst = Burst::default();
    loop {
        let wanted = applications_dir(&status.borrow_and_update());
        if wanted != dir {
            events = None;
            retry_at = wanted.as_ref().map(|_| Instant::now());
            failing = false;
            dir = wanted;
        }
        if let (Some(d), Some(at)) = (&dir, retry_at) {
            if at <= Instant::now() {
                match watch_dir(d) {
                    Ok(s) => {
                        events = Some(s);
                        retry_at = None;
                        failing = false;
                    }
                    Err(e) => {
                        if !failing {
                            debug!("inotify on {}: {e}; retrying", d.display());
                            failing = true;
                        }
                        retry_at = Some(Instant::now() + t.retry);
                    }
                }
            }
        }

        tokio::select! {
            r = status.changed() => if r.is_err() { return },
            ev = super::next_or_pending(&mut events) => match ev {
                Some(Ok(ev)) if ev.mask.contains(EventMask::IGNORED) => {
                    // The directory itself went away: watch it again once it's back.
                    events = None;
                    retry_at = Some(Instant::now() + t.retry);
                }
                Some(Ok(ev)) => {
                    // An overflowed queue may have dropped entry changes.
                    let lost = ev.mask.contains(EventMask::Q_OVERFLOW);
                    if lost || ev.name.as_deref().is_some_and(is_app_entry) {
                        ready_kick.notify_one();
                        burst.add(Instant::now());
                    }
                }
                other => {
                    if let Some(Err(e)) = other {
                        debug!("inotify: {e}");
                    }
                    events = None;
                    retry_at = Some(Instant::now() + t.retry);
                }
            },
            _ = request.notified() => burst.add(Instant::now()),
            _ = sleep_until_some(burst.due(&t)) => {
                burst = Burst::default();
                changes.send_modify(|n| *n = n.wrapping_add(1));
                debug!("apps changed");
            }
            _ = sleep_until_some(retry_at) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    const T: Timing = Timing {
        quiet: Duration::from_millis(100),
        max: Duration::from_millis(400),
        retry: Duration::from_millis(30),
    };
    /// Longer than any signal can take to go out.
    const SETTLE: Duration = Duration::from_millis(600);

    struct Harness {
        status: watch::Sender<Status>,
        changes: watch::Receiver<u64>,
        request: Arc<Notify>,
        kicked: Arc<AtomicBool>,
    }

    fn session(xdg: &Path) -> Status {
        let mut st = Status::default();
        st.details
            .insert(XDG_DATA_HOME.into(), xdg.display().to_string());
        st
    }

    fn apps_dir(xdg: &Path) -> PathBuf {
        let dir = xdg.join("applications");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn spawn(st: Status) -> Harness {
        let (status, rx) = watch::channel(st);
        let (changes_tx, changes) = watch::channel(0);
        let ready_kick = Arc::new(Notify::new());
        let request = Arc::new(Notify::new());
        let kicked = Arc::new(AtomicBool::new(false));
        {
            let (kick, kicked) = (ready_kick.clone(), kicked.clone());
            tokio::spawn(async move {
                loop {
                    kick.notified().await;
                    kicked.store(true, Ordering::SeqCst);
                }
            });
        }
        tokio::spawn(run(rx, ready_kick, request.clone(), changes_tx, T));
        // Let it set up the watch before the test changes anything.
        tokio::time::sleep(Duration::from_millis(20)).await;
        Harness {
            status,
            changes,
            request,
            kicked,
        }
    }

    impl Harness {
        /// Wait until `n` signals went out, then make sure no more follow.
        async fn expect_signals(&mut self, n: u64) {
            let reached =
                tokio::time::timeout(Duration::from_secs(3), self.changes.wait_for(|c| *c >= n))
                    .await
                    .is_ok_and(|r| r.is_ok());
            assert!(
                reached,
                "expected {n} signals, got {}",
                *self.changes.borrow()
            );
            tokio::time::sleep(SETTLE).await;
            assert_eq!(*self.changes.borrow(), n);
        }
    }

    /// What GLib does: write a temporary file, then rename it over the entry.
    fn save_entry(dir: &Path, package: &str) {
        let entry = dir.join(format!("waydroid.{package}.desktop"));
        let tmp = dir.join(format!("waydroid.{package}.desktop.AB12CD"));
        std::fs::write(&tmp, "[Desktop Entry]\n").unwrap();
        std::fs::rename(&tmp, &entry).unwrap();
    }

    #[tokio::test]
    async fn the_boot_time_rewrite_gives_one_signal() {
        let xdg = tempfile::tempdir().unwrap();
        let dir = apps_dir(xdg.path());
        let mut h = spawn(session(xdg.path())).await;
        // Spread out, but each gap well inside the quiet period.
        for i in 0..6 {
            save_entry(&dir, &format!("org.example.app{i}"));
            tokio::time::sleep(T.quiet / 4).await;
        }
        std::fs::remove_file(dir.join("waydroid.org.example.app3.desktop")).unwrap();
        h.expect_signals(1).await;
        assert!(
            h.kicked.load(Ordering::SeqCst),
            "the ready poller was not kicked"
        );
    }

    #[tokio::test]
    async fn removed_entries_are_changes() {
        let xdg = tempfile::tempdir().unwrap();
        let dir = apps_dir(xdg.path());
        save_entry(&dir, "org.example.app");
        let mut h = spawn(session(xdg.path())).await;
        std::fs::remove_file(dir.join("waydroid.org.example.app.desktop")).unwrap();
        h.expect_signals(1).await;
    }

    #[tokio::test]
    async fn other_files_are_not_changes() {
        let xdg = tempfile::tempdir().unwrap();
        let dir = apps_dir(xdg.path());
        let mut h = spawn(session(xdg.path())).await;
        for name in [
            "Waydroid.desktop",
            "org.example.Other.desktop",
            "waydroid.org.example.app.desktop.AB12CD",
            "waydroid.org.example.app.png",
        ] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        h.expect_signals(0).await;
        assert!(!h.kicked.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn requests_are_signalled_and_merge_with_entry_changes() {
        let xdg = tempfile::tempdir().unwrap();
        let dir = apps_dir(xdg.path());
        let mut h = spawn(session(xdg.path())).await;
        h.request.notify_one();
        h.expect_signals(1).await;
        assert!(
            !h.kicked.load(Ordering::SeqCst),
            "a request is not an entry change"
        );

        save_entry(&dir, "org.example.app");
        h.request.notify_one();
        h.expect_signals(2).await;
    }

    #[tokio::test]
    async fn a_steady_stream_of_changes_is_signalled_within_max() {
        let xdg = tempfile::tempdir().unwrap();
        let dir = apps_dir(xdg.path());
        let h = spawn(session(xdg.path())).await;
        let start = Instant::now();
        // A change every 50 ms never leaves the 100 ms quiet period.
        while *h.changes.borrow() == 0 {
            assert!(start.elapsed() < T.max * 3, "no signal within max");
            save_entry(&dir, "org.example.app");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn waits_for_the_session_to_create_the_directory() {
        let xdg = tempfile::tempdir().unwrap();
        let mut h = spawn(session(xdg.path())).await;
        tokio::time::sleep(T.retry * 2).await;
        let dir = apps_dir(xdg.path());
        tokio::time::sleep(T.retry * 3).await;
        save_entry(&dir, "org.example.app");
        h.expect_signals(1).await;
    }

    #[tokio::test]
    async fn follows_the_session_directory() {
        let old = tempfile::tempdir().unwrap();
        let new = tempfile::tempdir().unwrap();
        let (old_dir, new_dir) = (apps_dir(old.path()), apps_dir(new.path()));
        let mut h = spawn(session(old.path())).await;

        h.status.send_replace(session(new.path()));
        tokio::time::sleep(Duration::from_millis(20)).await;
        save_entry(&old_dir, "org.example.app");
        h.expect_signals(0).await;
        save_entry(&new_dir, "org.example.app");
        h.expect_signals(1).await;

        // No session, nothing to watch.
        h.status.send_replace(Status::default());
        tokio::time::sleep(Duration::from_millis(20)).await;
        save_entry(&new_dir, "org.example.other");
        h.expect_signals(1).await;
    }

    #[test]
    fn burst_is_due_after_quiet_but_within_max() {
        let t0 = Instant::now();
        let mut b = Burst::default();
        assert_eq!(b.due(&T), None);
        b.add(t0);
        assert_eq!(b.due(&T), Some(t0 + T.quiet));
        b.add(t0 + Duration::from_millis(350));
        assert_eq!(b.due(&T), Some(t0 + T.max));
    }
}
