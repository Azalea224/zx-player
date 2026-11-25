//! Is Android booted? (docs/waydroid-integration.md §6.9)
//!
//! One task owns `Status::ready`:
//! * **Inference, once per session, without touching Android.** When a session
//!   is first seen up (daemon startup, adoption, or our own start) and Ready is
//!   unknown, a `waydroid.*.desktop` file whose mtime is after the session start
//!   proves that boot and user unlock completed, because the session rewrites
//!   them on unlock (user_manager.py:143-150). This matters because Android
//!   auto-suspends whenever no app window is open, so a restarted daemon usually
//!   finds the container `frozen`, and polling a frozen container would thaw it.
//! * **Polling while `running && !ready`**, whatever caused that state:
//!   discovery, adoption, frozen→running, or Android reboot/upgrade. Driven by
//!   the status watch channel. One task, so polls never overlap.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use tokio::sync::{watch, Notify};
use tokio::time::sleep;
use tracing::{debug, info};

use super::cli;
use crate::backend::{Error, State, Status};

pub const SESSION_PID: &str = "session_pid";
pub const SESSION_START_USEC: &str = "session_start_usec";
pub const XDG_DATA_HOME: &str = "xdg_data_home";

/// Reads a runtime Android property. Implementations may thaw a frozen
/// container (prop.py:11-20), so callers only use it while `running`.
#[async_trait]
pub trait PropReader: Send + Sync + 'static {
    async fn get_prop(&self, st: &Status, key: &str) -> Result<String, Error>;
}

/// `waydroid prop get <key>` with the session's XDG_DATA_HOME, a timeout, and
/// the process group killed on timeout.
pub struct CliProps {
    pub waydroid: PathBuf,
    pub timeout: Duration,
}

#[async_trait]
impl PropReader for CliProps {
    async fn get_prop(&self, st: &Status, key: &str) -> Result<String, Error> {
        let env: Vec<(&str, &str)> = st
            .details
            .get(XDG_DATA_HOME)
            .map(|d| vec![("XDG_DATA_HOME", d.as_str())])
            .unwrap_or_default();
        let out = cli::run(&self.waydroid, &["prop", "get", key], &env, self.timeout).await?;
        Ok(cli::prop_value(&out))
    }
}

async fn boot_completed(props: &dyn PropReader, st: &Status) -> bool {
    match props.get_prop(st, "sys.boot_completed").await {
        Ok(v) => v == "1",
        Err(e) => {
            debug!("ready poll: {e}");
            false
        }
    }
}

/// Identity of the session a `Status` describes (pid + start time).
pub fn session_key(st: &Status) -> Option<String> {
    let pid = st.details.get(SESSION_PID)?;
    let start = st
        .details
        .get(SESSION_START_USEC)
        .map(String::as_str)
        .unwrap_or("?");
    Some(format!("{pid}@{start}"))
}

fn session_start(st: &Status) -> Option<SystemTime> {
    let usec: u64 = st.details.get(SESSION_START_USEC)?.parse().ok()?;
    Some(UNIX_EPOCH + Duration::from_micros(usec))
}

/// Evidence-only Ready inference: any `<xdg_data_home>/applications/waydroid.*.desktop`
/// modified after the session started. No evidence means `false`.
pub fn infer_ready(st: &Status) -> bool {
    let (Some(xdg), Some(start)) = (st.details.get(XDG_DATA_HOME), session_start(st)) else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir(Path::new(xdg).join("applications")) else {
        return false;
    };
    entries.flatten().any(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        name.starts_with("waydroid.")
            && name.ends_with(".desktop")
            && e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|mtime| mtime > start)
    })
}

/// Set ready if the status still describes the same, still-up session.
fn mark_ready(tx: &watch::Sender<Status>, key: &Option<String>, why: &str) {
    tx.send_if_modified(|s| {
        let flip = s.state.is_up() && !s.ready && session_key(s) == *key;
        if flip {
            info!("Android is ready ({why})");
            s.ready = true;
        }
        flip
    });
}

/// The readiness task. `kick` requests an immediate poll (e.g. an inotify burst
/// in the applications dir).
pub async fn run(
    tx: watch::Sender<Status>,
    props: Arc<dyn PropReader>,
    kick: Arc<Notify>,
    poll_interval: Duration,
) {
    let mut rx = tx.subscribe();
    // Session we already ran inference for. Inference runs once per session:
    // after an Android reboot the session (and its old .desktop mtimes) is the
    // same, so only polling may set Ready again.
    let mut inferred_for: Option<String> = None;
    loop {
        let st = rx.borrow_and_update().clone();
        let key = session_key(&st);

        if st.state.is_up() && !st.ready && key.is_some() && inferred_for != key {
            inferred_for = key.clone();
            if infer_ready(&st) {
                mark_ready(&tx, &key, "inferred from .desktop files");
                continue;
            }
            debug!("no readiness evidence for session {key:?}");
        }

        if st.state == State::Running && !st.ready {
            if boot_completed(props.as_ref(), &st).await {
                mark_ready(&tx, &key, "sys.boot_completed=1");
                continue;
            }
            tokio::select! {
                _ = sleep(poll_interval) => {}
                _ = kick.notified() => {}
                r = rx.changed() => if r.is_err() { return },
            }
        } else {
            tokio::select! {
                r = rx.changed() => if r.is_err() { return },
                _ = kick.notified() => {}
            }
        }
    }
}

/// Start time of a process from `/proc/<pid>/stat` (field 22, clock ticks
/// since boot) plus `btime` from `/proc/stat`, as µs since the epoch.
pub fn proc_start_usec(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // comm (field 2) may contain spaces and parens; fields resume after the last ')'.
    let rest = stat.get(stat.rfind(')')? + 1..)?;
    let ticks: u64 = rest.split_whitespace().nth(19)?.parse().ok()?;
    let btime: u64 = std::fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    let hz = nix::unistd::sysconf(nix::unistd::SysconfVar::CLK_TCK)
        .ok()
        .flatten()
        .filter(|&hz| hz > 0)? as u64;
    Some(btime * 1_000_000 + ticks * 1_000_000 / hz)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const TICK: Duration = Duration::from_millis(10);

    /// Fake backend side: counts CLI calls, answers with a switchable value.
    #[derive(Clone, Default)]
    struct FakeProbe {
        calls: Arc<AtomicUsize>,
        booted: Arc<AtomicBool>,
    }

    #[async_trait]
    impl PropReader for FakeProbe {
        async fn get_prop(&self, _st: &Status, key: &str) -> Result<String, Error> {
            assert_eq!(key, "sys.boot_completed");
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(if self.booted.load(Ordering::SeqCst) {
                "1"
            } else {
                "0"
            }
            .into())
        }
    }

    fn now_usec() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_micros() as u64
    }

    /// A session as the probe would publish it, discovered in `state`.
    fn discovered(state: State, xdg: &Path, start_usec: u64) -> Status {
        let mut st = Status {
            state,
            ..Default::default()
        };
        st.details.insert(SESSION_PID.into(), "4242".into());
        st.details
            .insert(SESSION_START_USEC.into(), start_usec.to_string());
        st.details
            .insert(XDG_DATA_HOME.into(), xdg.display().to_string());
        st
    }

    fn write_desktop(xdg: &Path) {
        let apps = xdg.join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            apps.join("waydroid.org.example.app.desktop"),
            "[Desktop Entry]\n",
        )
        .unwrap();
    }

    fn spawn(st: Status, probe: FakeProbe) -> (watch::Sender<Status>, Arc<Notify>) {
        let (tx, _) = watch::channel(st);
        let kick = Arc::new(Notify::new());
        tokio::spawn(run(tx.clone(), Arc::new(probe), kick.clone(), TICK));
        (tx, kick)
    }

    async fn wait_ready(tx: &watch::Sender<Status>) {
        let mut rx = tx.subscribe();
        tokio::time::timeout(Duration::from_secs(2), rx.wait_for(|s| s.ready))
            .await
            .expect("ready within 2s")
            .unwrap();
    }

    #[tokio::test]
    async fn frozen_with_fresh_desktop_files_is_ready_without_cli() {
        let dir = tempfile::tempdir().unwrap();
        write_desktop(dir.path());
        let started = now_usec() - 60_000_000; // session started a minute ago
        let probe = FakeProbe::default();
        let (tx, _) = spawn(
            discovered(State::Frozen, dir.path(), started),
            probe.clone(),
        );

        wait_ready(&tx).await;
        assert_eq!(
            probe.calls.load(Ordering::SeqCst),
            0,
            "must not call the CLI"
        );
        assert_eq!(tx.borrow().state, State::Frozen);
    }

    #[tokio::test]
    async fn running_without_evidence_starts_poller() {
        let dir = tempfile::tempdir().unwrap();
        let probe = FakeProbe::default();
        let (tx, _) = spawn(
            discovered(State::Running, dir.path(), now_usec()),
            probe.clone(),
        );

        sleep(TICK * 5).await;
        assert!(
            probe.calls.load(Ordering::SeqCst) >= 2,
            "poller should be polling"
        );
        assert!(!tx.borrow().ready);

        probe.booted.store(true, Ordering::SeqCst);
        wait_ready(&tx).await;
    }

    #[tokio::test]
    async fn frozen_without_evidence_stays_unready_and_never_polls() {
        let dir = tempfile::tempdir().unwrap();
        write_desktop(dir.path()); // files from an earlier session...
        let started = now_usec() + 60_000_000; // ...older than this session's start
        let probe = FakeProbe {
            booted: Arc::new(AtomicBool::new(true)),
            ..Default::default()
        };
        let (tx, kick) = spawn(
            discovered(State::Frozen, dir.path(), started),
            probe.clone(),
        );

        kick.notify_one(); // an inotify burst must not cause a poll while frozen
        sleep(TICK * 10).await;
        assert!(!tx.borrow().ready);
        assert_eq!(
            probe.calls.load(Ordering::SeqCst),
            0,
            "must not thaw a frozen container"
        );

        // frozen → running (e.g. the user opened an app): the poller takes over.
        tx.send_modify(|s| s.state = State::Running);
        wait_ready(&tx).await;
        assert!(probe.calls.load(Ordering::SeqCst) >= 1);
    }

    #[tokio::test]
    async fn android_reboot_repolls_instead_of_reinferring() {
        let dir = tempfile::tempdir().unwrap();
        write_desktop(dir.path());
        let probe = FakeProbe::default();
        let (tx, _) = spawn(
            discovered(State::Running, dir.path(), now_usec() - 60_000_000),
            probe.clone(),
        );
        wait_ready(&tx).await; // inferred

        // ext edge: Android reboot. Same session, so the old .desktop mtimes still
        // postdate its start; Ready must come from polling, not inference.
        tx.send_modify(|s| {
            s.state = State::Starting;
            s.ready = false;
        });
        tx.send_modify(|s| s.state = State::Running);
        sleep(TICK * 5).await;
        assert!(!tx.borrow().ready, "must not re-infer for the same session");
        assert!(probe.calls.load(Ordering::SeqCst) >= 1);

        probe.booted.store(true, Ordering::SeqCst);
        wait_ready(&tx).await;
    }

    #[test]
    fn no_session_start_means_no_evidence() {
        let dir = tempfile::tempdir().unwrap();
        write_desktop(dir.path());
        let mut st = discovered(State::Frozen, dir.path(), 0);
        st.details.remove(SESSION_START_USEC);
        assert!(!infer_ready(&st));
    }

    #[test]
    fn own_process_start_time_is_plausible() {
        let start = proc_start_usec(std::process::id()).expect("readable /proc/self/stat");
        let now = now_usec();
        assert!(start <= now + 1_000_000, "start {start} is after now {now}");
        assert!(
            now - start < 3_600_000_000,
            "test process started over an hour ago?"
        );
    }
}
