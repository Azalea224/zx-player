//! Waydroid backend. Design: docs/waydroid-integration.md §6, docs/api.md.
//!
//! Transport split:
//! * lifecycle and state go through zbus proxies (Waydroid's D-Bus interfaces + user systemd);
//! * apps and props go through the `waydroid` CLI (binder isn't on D-Bus).

mod adb;
mod apk;
mod apps;
mod apps_changed;
mod background;
mod bundle;
mod cli;
mod entries;
mod gpu;
mod images;
/// Reading a URL with `curl`, also for the daemon's own update check.
pub use images::{Curl, Fetch};
mod network;
mod procs;
mod props;
mod proxies;
mod readiness;
mod stores;
mod translation;

use std::collections::{BTreeMap, HashMap};
use std::net::Ipv4Addr;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::{Stream, StreamExt};
use tokio::sync::{broadcast, watch, Mutex, Notify};
use tokio::time::{sleep, timeout, Instant, MissedTickBehavior};
use tracing::{debug, info, warn};
use zbus::fdo::DBusProxy;
use zbus::names::BusName;
use zbus::proxy::CacheProperties;
use zbus::zvariant::Value;
use zbus::Connection;

use crate::backend::{
    Adb, AppInfo, Backend, Density, Error, ImageChange, ImageOffer, Images, ImagesEvent, Network,
    Result, State, Status, Store, Translation, Tuning, TuningChange, DISPLAY_DETAIL,
};
use proxies::*;
use readiness::{
    proc_start_usec, session_key, CliProps, PropReader, SESSION_PID, SESSION_START_USEC,
};

pub const SESSION_UNIT: &str = "zx-waydroid-session.service";

/// Keys this backend puts in `Status::details` (see `GetStatus` in docs/api.md).
pub const DETAIL_KEYS: &[&str] = &[
    "session_unit",
    "session_owner",
    "session_user",
    SESSION_PID,
    SESSION_START_USEC,
    "wayland_display",
    "xdg_data_home",
    "waydroid_data",
    "lcd_density",
    "ip_address",
    gpu::GPU,
    gpu::GPU_EGL,
    gpu::GPU_VULKAN,
];

const WAYDROID_CFG: &str = "/var/lib/waydroid/waydroid.cfg";
/// waydroid-nvidia's render server for its venus mode: a user unit of its
/// package, and the socket the session looks for.
const VENUS_UNIT: &str = "wd-venus.service";
const VENUS_SOCKET: &str = "/run/waydroid-venus/venus.sock";
const VENUS_LIMIT: Duration = Duration::from_secs(5);
const WAYDROID_ROOTFS: &str = "/var/lib/waydroid/rootfs";
const DNSMASQ_LEASES: &str = "/var/lib/misc/dnsmasq.waydroid0.leases";

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const GET_SESSION_TIMEOUT: Duration = Duration::from_secs(5);
const START_TIMEOUT: Duration = Duration::from_secs(90);
const STOP_TIMEOUT: Duration = Duration::from_secs(30);
const READY_POLL_TIMEOUT: Duration = Duration::from_secs(3);
const GPU_RETRY_DELAY: Duration = Duration::from_secs(5);
const APP_LIST_TIMEOUT: Duration = Duration::from_secs(15);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);
/// `waydroid app install`: the copy plus Android's own install.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(180);
/// `adb install-multiple`: the APKs of an app in several files, streamed
/// into Android and installed there.
const BUNDLE_INSTALL_TIMEOUT: Duration = Duration::from_secs(600);
/// `adb push` of one expansion file, which may be a few GiB.
const PUSH_TIMEOUT: Duration = Duration::from_secs(1200);
/// How long InstallApk looks for evidence that Android installed the APK.
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(30);
const CONFIRM_POLL: Duration = Duration::from_secs(1);
/// RemoveApp, between opening App info and the uninstall dialog over it.
/// Settings may start App info once more for its two-pane layout (16 ms after
/// the first start on hardware, with Settings already running).
const SETTLE: Duration = Duration::from_millis(1500);
/// How long Android's uninstall dialog may take to come up.
const DIALOG_TIMEOUT: Duration = Duration::from_secs(10);
/// How long RemoveApp waits for the user's answer (docs/api.md).
const ANSWER_TIMEOUT: Duration = Duration::from_secs(300);
/// How long OK may take to remove the package once the dialog closed (0.55 s
/// on hardware).
const REMOVE_GRACE: Duration = Duration::from_secs(5);
const DIALOG_POLL: Duration = Duration::from_millis(500);
/// `waydroid prop get` from an app operation.
const PROP_GET_TIMEOUT: Duration = Duration::from_secs(5);
/// `ContainerManager.Freeze` and `Unfreeze`.
const FREEZE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long ListApps and app operations wait for Android to finish booting (docs/api.md).
const READY_WAIT: Duration = Duration::from_secs(60);
/// How long after its boot Android gets before LaunchApp starts an app. A
/// launch 60 ms after `sys.boot_completed` got no window in 3 of 7 boots
/// on 2026-12-03, one 3 s after it in none of 5 (integration doc §7).
const BOOT_SETTLE: Duration = Duration::from_millis(2500);
/// `Initializer.Init`, which waits up to 300 s for polkit with other
/// channels (initializer.py:228-243).
const INIT_CALL_TIMEOUT: Duration = Duration::from_secs(330);
/// waydroid-nvidia's setup: a download, and a test of its driver on the GPU.
const NVIDIA_SETUP_TIMEOUT: Duration = Duration::from_secs(60 * 60);

const APP_TIMING: apps::Timing = apps::Timing {
    ready: READY_WAIT,
    boot_settle: BOOT_SETTLE,
    list: APP_LIST_TIMEOUT,
    launch: LAUNCH_TIMEOUT,
    install: INSTALL_TIMEOUT,
    bundle: BUNDLE_INSTALL_TIMEOUT,
    push: PUSH_TIMEOUT,
    confirm: CONFIRM_TIMEOUT,
    confirm_poll: CONFIRM_POLL,
    settle: SETTLE,
    dialog: DIALOG_TIMEOUT,
    answer: ANSWER_TIMEOUT,
    grace: REMOVE_GRACE,
    dialog_poll: DIALOG_POLL,
    prop: PROP_GET_TIMEOUT,
};

/// `AppsChanged` debounce (integration doc §6.14).
const APPS_CHANGED_TIMING: apps_changed::Timing = apps_changed::Timing {
    quiet: Duration::from_millis(300),
    max: Duration::from_secs(2),
    retry: POLL_INTERVAL,
};

pub struct WaydroidBackend {
    inner: Arc<Inner>,
}

struct Inner {
    waydroid: Option<PathBuf>,
    system: Connection,
    session: Connection,
    tx: watch::Sender<Status>,
    /// Ask the monitor for an immediate re-probe.
    refresh: Notify,
    /// Ask the readiness task for an immediate poll (inotify burst, ListApps waiting).
    ready_kick: Arc<Notify>,
    /// Serializes start/stop.
    op_lock: Mutex<()>,
    /// The app operations' queue and launch counter.
    apps: apps::Shared,
    /// When Android finished booting, if this daemon saw it (LaunchApp).
    booted_at: std::sync::Mutex<Option<Instant>>,
    /// Bumped (debounced) when the app set changed: `AppsChanged`.
    apps_tx: watch::Sender<u64>,
    /// Ask the `AppsChanged` watcher for a signal.
    apps_request: Arc<Notify>,
    /// Sees Android's uninstall dialog in `/proc` (RemoveApp).
    dialog: procs::DialogProbe,
    stopping: AtomicBool,
    /// The images' change in progress (ChangeImages), one at a time.
    images_job: std::sync::Mutex<ImagesJob>,
    /// Its progress and end: `ImagesProgress`, `ImagesFinished`.
    images_tx: broadcast::Sender<ImagesEvent>,
    /// Blocking QUIC, or unblocking it, is underway (SetQuicBlocked).
    network_busy: AtomicBool,
    /// The ARM translation's change in progress (SetTranslation): its step
    /// and the download's bytes, one change at a time.
    translation_job: std::sync::Mutex<(String, u64, u64)>,
    /// Android's properties are changing (SetTuning).
    tuning_busy: AtomicBool,
    /// The store being installed (InstallStore) and its step, one at a
    /// time; empty when none is.
    store_job: std::sync::Mutex<(String, String)>,
    /// The background mode (SetBackground): muted, then frozen.
    background: background::Background,
    /// The `LaunchApp` calls underway, which keep Android from being
    /// frozen for the background.
    launching: AtomicUsize,
}

/// Counts one of something underway until dropped.
struct Underway<'a>(&'a AtomicUsize);

impl<'a> Underway<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for Underway<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Clears its flag when dropped.
struct Cleared<'a>(&'a AtomicBool);

impl Drop for Cleared<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// A change of the images: its step, empty when none runs, and its cancel.
#[derive(Default)]
struct ImagesJob {
    step: String,
    cancelled: bool,
    cancel: Arc<Notify>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UnitState {
    Absent,
    Inactive,
    Activating,
    Active,
    Deactivating,
    Failed(String),
}

impl UnitState {
    fn as_str(&self) -> &'static str {
        match self {
            UnitState::Absent => "absent",
            UnitState::Inactive => "inactive",
            UnitState::Activating => "activating",
            UnitState::Active => "active",
            UnitState::Deactivating => "deactivating",
            UnitState::Failed(_) => "failed",
        }
    }

    fn is_running(&self) -> bool {
        matches!(self, UnitState::Activating | UnitState::Active)
    }
}

impl WaydroidBackend {
    pub async fn new() -> anyhow::Result<Self> {
        let waydroid = cli::find_waydroid();
        if waydroid.is_none() {
            warn!("`waydroid` not found on PATH; backend will report `unavailable`");
        }
        let inner = Arc::new(Inner {
            waydroid,
            system: Connection::system().await?,
            session: Connection::session().await?,
            tx: watch::channel(Status::default()).0,
            refresh: Notify::new(),
            ready_kick: Arc::new(Notify::new()),
            op_lock: Mutex::new(()),
            apps: apps::Shared::default(),
            booted_at: std::sync::Mutex::new(None),
            apps_tx: watch::channel(0).0,
            apps_request: Arc::new(Notify::new()),
            dialog: procs::DialogProbe::new("/proc"),
            stopping: AtomicBool::new(false),
            images_job: std::sync::Mutex::new(ImagesJob::default()),
            images_tx: broadcast::channel(64).0,
            network_busy: AtomicBool::new(false),
            translation_job: std::sync::Mutex::new((String::new(), 0, 0)),
            tuning_busy: AtomicBool::new(false),
            store_job: std::sync::Mutex::new((String::new(), String::new())),
            background: background::Background::new(background_file()),
            launching: AtomicUsize::new(0),
        });
        inner.refresh_now().await;
        tokio::spawn(monitor(inner.clone()));
        tokio::spawn(watch_boot(inner.clone()));
        tokio::spawn(watch_background(inner.clone()));
        if let Some(waydroid) = inner.waydroid.clone() {
            let props: Arc<dyn PropReader> = Arc::new(CliProps {
                waydroid,
                timeout: READY_POLL_TIMEOUT,
            });
            tokio::spawn(readiness::run(
                inner.tx.clone(),
                props.clone(),
                inner.ready_kick.clone(),
                POLL_INTERVAL,
            ));
            tokio::spawn(gpu::run(inner.tx.clone(), props, GPU_RETRY_DELAY));
        }
        tokio::spawn(apps_changed::run(
            inner.tx.subscribe(),
            inner.ready_kick.clone(),
            inner.apps_request.clone(),
            inner.apps_tx.clone(),
            APPS_CHANGED_TIMING,
        ));
        Ok(Self { inner })
    }
}

#[async_trait]
impl Backend for WaydroidBackend {
    fn id(&self) -> &'static str {
        "waydroid"
    }

    fn subscribe(&self) -> watch::Receiver<Status> {
        self.inner.tx.subscribe()
    }

    fn subscribe_apps(&self) -> watch::Receiver<u64> {
        self.inner.apps_tx.subscribe()
    }

    fn detail_keys(&self) -> &'static [&'static str] {
        DETAIL_KEYS
    }

    fn capabilities(&self) -> Vec<String> {
        let mut caps: Vec<String> = vec![
            "launch".into(),
            "install".into(),
            "remove".into(),
            "cached-list".into(),
            "display".into(),
            "images".into(),
            "network".into(),
            "translation".into(),
            "tuning".into(),
            "stores".into(),
            "background".into(),
        ];
        // Only with adb installed (android-tools, optional).
        if adb::find_adb().is_some() {
            caps.push("adb".into());
        }
        caps
    }

    async fn status(&self) -> Result<Status> {
        Ok(self.inner.refresh_now().await)
    }

    async fn start(&self) -> Result<()> {
        self.inner.start_session(None).await
    }

    async fn start_on(&self, display: &str) -> Result<()> {
        check_display(&runtime_dir()?, display, nix::unistd::getuid().as_raw())?;
        self.inner.start_session(Some(display)).await
    }

    async fn stop(&self) -> Result<()> {
        self.inner.stop_android().await
    }

    async fn images(&self) -> Result<Images> {
        let cfg = images::read_config(Path::new(WAYDROID_CFG))?;
        let setup = images::find_on_path(images::NVIDIA_SETUP).is_some();
        let job = self.inner.images_job.lock().unwrap().step.clone();
        Ok(images::images_of(
            cfg.as_ref(),
            &images::Defaults::read(),
            setup,
            &job,
        ))
    }

    async fn check_images(&self) -> Result<ImageOffer> {
        let cfg = images::read_config(Path::new(WAYDROID_CFG))?.ok_or_else(not_initialized)?;
        images::check(&images::Curl, &cfg).await
    }

    async fn change_images(&self, change: ImageChange) -> Result<()> {
        self.inner.waydroid()?;
        let cfg = images::read_config(Path::new(WAYDROID_CFG))?;
        let setup = images::find_on_path(images::NVIDIA_SETUP);
        let plan = images::plan(
            cfg.as_ref(),
            &images::Defaults::read(),
            &change,
            setup.is_some(),
        )?;
        {
            let mut job = self.inner.images_job.lock().unwrap();
            if !job.step.is_empty() {
                return Err(Error::Busy("Android's images are already changing".into()));
            }
            *job = ImagesJob {
                step: "stopping".into(),
                ..ImagesJob::default()
            };
        }
        info!(?plan, "changing Android's images");
        let inner = self.inner.clone();
        tokio::spawn(async move {
            let end = inner.run_images(&plan, setup.as_deref()).await;
            let (result, message) = match end {
                Ok(()) => ("changed", String::new()),
                Err(Error::Cancelled(why)) => ("cancelled", why),
                Err(e) => ("failed", e.to_string()),
            };
            info!(result, message, "changing Android's images ended");
            inner.images_job.lock().unwrap().step.clear();
            let _ = inner.images_tx.send(ImagesEvent::Finished {
                result: result.into(),
                message,
            });
            inner.refresh_now().await;
        });
        Ok(())
    }

    async fn cancel_images(&self) -> Result<()> {
        let mut job = self.inner.images_job.lock().unwrap();
        match job.step.as_str() {
            "" => Err(Error::NotRunning("Android's images aren't changing".into())),
            "driver" => Err(Error::Busy(
                "the graphics driver's setup runs as root and can't be stopped".into(),
            )),
            _ => {
                job.cancelled = true;
                job.cancel.notify_one();
                Ok(())
            }
        }
    }

    fn subscribe_images(&self) -> broadcast::Receiver<ImagesEvent> {
        self.inner.images_tx.subscribe()
    }

    async fn network(&self) -> Result<Network> {
        Ok(network::state(
            &network::tools(),
            Path::new(network::DROP_IN_DIR),
            self.inner.network_busy.load(Ordering::SeqCst),
        ))
    }

    /// One change at a time; the drop-in is all there is to undo, so a
    /// failure leaves the block as it was (integration doc §6.18).
    async fn set_quic_blocked(&self, blocked: bool) -> Result<()> {
        let tools = network::tools()
            .map_err(|why| Error::Unavailable(format!("QUIC can't be blocked here: {why}")))?;
        if self.inner.network_busy.swap(true, Ordering::SeqCst) {
            return Err(Error::Busy("QUIC's block is already changing".into()));
        }
        // Not busy any more however this ends, even if the call is dropped.
        let _busy = Cleared(&self.inner.network_busy);
        info!(blocked, "changing QUIC's block for Android");
        let end = network::set_blocked(
            &tools,
            Path::new(network::DROP_IN_DIR),
            blocked,
            network::LIMIT,
        )
        .await;
        match &end {
            Ok(()) => info!(blocked, "QUIC's block changed"),
            Err(e) => info!(blocked, "QUIC's block not changed: {e}"),
        }
        end
    }

    async fn translation(&self) -> Result<Translation> {
        let tools = translation::tools();
        let cfg = std::fs::read_to_string(WAYDROID_CFG).ok();
        let android = match (&tools, &cfg) {
            (Ok(tools), Some(cfg)) => translation::android_version(&tools.debugfs, cfg).await,
            _ => String::new(),
        };
        let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let job = self.inner.translation_job.lock().unwrap().clone();
        Ok(translation::state(
            &tools,
            cfg.as_deref(),
            &android,
            &cpuinfo,
            (&job.0, job.1, job.2),
        ))
    }

    /// One change at a time. The download and the unpacking run as the
    /// user; only the copy into Waydroid's overlay, its config and its
    /// `upgrade -o` run as root (integration doc §6.19). The task goes on
    /// if the caller hangs up, so a change never stops half way.
    async fn set_translation(&self, layer: &str) -> Result<()> {
        let layer =
            match layer {
                "" => None,
                id => Some(translation::layer(id).ok_or_else(|| {
                    Error::InvalidArgument(format!("not a translation layer: {id}"))
                })?),
            };
        let state = self.translation().await?;
        if !state.supported {
            return Err(Error::Unavailable(format!(
                "ARM translation can't be changed here: {}",
                state.reason
            )));
        }
        if layer.is_none() && state.installed.is_empty() {
            return Ok(());
        }
        {
            let mut job = self.inner.translation_job.lock().unwrap();
            if !job.0.is_empty() {
                return Err(Error::Busy("ARM translation is already changing".into()));
            }
            // Both rewrite waydroid.cfg.
            if self.inner.tuning_busy.load(Ordering::SeqCst) {
                return Err(Error::Busy("Android's properties are changing".into()));
            }
            *job = ("stopping".into(), 0, 0);
        }
        info!(layer = layer.map(|l| l.id), "changing ARM translation");
        let inner = self.inner.clone();
        let task = tokio::spawn(async move {
            let end = inner.run_translation(layer).await;
            *inner.translation_job.lock().unwrap() = (String::new(), 0, 0);
            match &end {
                Ok(()) => info!("ARM translation changed"),
                Err(e) => info!("ARM translation not changed: {e}"),
            }
            inner.refresh_now().await;
            end
        });
        task.await
            .map_err(|e| Error::Failed(format!("the change stopped: {e}")))?
    }

    async fn adb(&self) -> Result<Adb> {
        let st = self.inner.refresh_now().await;
        let address = st.details.get("ip_address").cloned().unwrap_or_default();
        let listed = || -> Option<bool> {
            let public = std::fs::read_to_string(adb_key()?.with_extension("pub")).ok()?;
            let token = public.split_whitespace().next()?.to_owned();
            let keys = adb::keys_file(Path::new(st.details.get("waydroid_data")?));
            let keys = std::fs::read_to_string(keys).ok()?;
            Some(
                keys.lines()
                    .any(|l| l.split_whitespace().next() == Some(token.as_str())),
            )
        };
        let found = adb::find_adb().is_some();
        Ok(Adb {
            supported: found,
            reason: if found {
                String::new()
            } else {
                "it needs adb (Android's platform tools)".into()
            },
            address: if address.is_empty() {
                address
            } else {
                format!("{address}:{}", adb::PORT)
            },
            authorized: listed().unwrap_or(false),
        })
    }

    /// Opens the daemon's adb channel and asks Android for its version:
    /// the whole way in, for `zxctl adb test`. Android must be awake;
    /// nothing here starts or thaws it.
    async fn test_adb(&self) -> Result<String> {
        let channel = self.inner.adb_channel().await?;
        let release = channel
            .shell(&["getprop", "ro.build.version.release"], adb::CALL_LIMIT)
            .await?;
        Ok(release.trim().to_owned())
    }

    async fn set_navigation_bar(&self, shown: bool) -> Result<()> {
        let channel = self.inner.adb_channel().await?;
        for command in adb::navbar_commands(shown) {
            channel.shell(&command, adb::CALL_LIMIT).await?;
        }
        info!(shown, "Android's navigation bar set");
        Ok(())
    }

    async fn set_show_touches(&self, shown: bool) -> Result<()> {
        let channel = self.inner.adb_channel().await?;
        for command in adb::touches_commands(shown) {
            channel.shell(&command, adb::CALL_LIMIT).await?;
        }
        info!(shown, "Android's drawing of touches set");
        Ok(())
    }

    async fn density(&self) -> Result<Density> {
        let channel = self.inner.adb_channel().await?;
        let now = adb::density(&channel).await?;
        Ok(Density {
            physical: now.physical,
            forced: now.forced,
        })
    }

    async fn set_density(&self, dpi: u32) -> Result<()> {
        if dpi != 0 && !props::DENSITIES.contains(&dpi) {
            return Err(Error::InvalidArgument(format!(
                "density must be 0 or {} to {}",
                props::DENSITIES.start(),
                props::DENSITIES.end()
            )));
        }
        let channel = self.inner.adb_channel().await?;
        if adb::set_density(&channel, dpi).await? {
            info!(dpi, "Android's density set at run time");
        }
        Ok(())
    }

    async fn tuning(&self) -> Result<Tuning> {
        let cfg = std::fs::read_to_string(WAYDROID_CFG).ok();
        Ok(props::state(
            &props::tools(),
            cfg.as_deref(),
            images::find_on_path(images::NVIDIA_SETUP).is_some(),
            self.inner.tuning_busy.load(Ordering::SeqCst),
        ))
    }

    /// One change at a time, and not beside ARM translation's, which
    /// rewrites the same file. Android stops first: it reads properties
    /// as it boots, and `waydroid upgrade -o` would restart a running
    /// session by itself (integration doc §6.20). The task goes on if the
    /// caller hangs up.
    async fn set_tuning(&self, change: TuningChange) -> Result<()> {
        let tools = props::tools().map_err(|why| {
            Error::Unavailable(format!("Android's properties can't be changed here: {why}"))
        })?;
        let cfg = std::fs::read_to_string(WAYDROID_CFG).map_err(|_| not_initialized())?;
        let Some(new) = props::plan(&cfg, &change)? else {
            return Ok(());
        };
        if !self.inner.translation_job.lock().unwrap().0.is_empty() {
            return Err(Error::Busy("ARM translation is changing".into()));
        }
        if self.inner.tuning_busy.swap(true, Ordering::SeqCst) {
            return Err(Error::Busy(
                "Android's properties are already changing".into(),
            ));
        }
        info!(?change, "changing Android's properties");
        let inner = self.inner.clone();
        let task = tokio::spawn(async move {
            // Not busy any more however this ends.
            let _busy = Cleared(&inner.tuning_busy);
            let waydroid = inner.waydroid()?.to_owned();
            inner.stop_android().await?;
            let end = props::write(
                &tools,
                Path::new(WAYDROID_CFG),
                &new,
                &waydroid,
                props::ROOT_LIMIT,
            )
            .await;
            match &end {
                Ok(()) => info!("Android's properties changed"),
                Err(e) => info!("Android's properties not changed: {e}"),
            }
            inner.refresh_now().await;
            end
        });
        task.await
            .map_err(|e| Error::Failed(format!("the change stopped: {e}")))?
    }

    async fn list_apps(&self) -> Result<Vec<AppInfo>> {
        let inner = &self.inner;
        let mut st = inner.refresh_now().await;
        // Before boot completes, getAppsInfo returns a partial list (verified: 1 app
        // vs 15 once ready), so wait for Ready instead of calling the CLI.
        if st.state == State::Running && !st.ready {
            st = inner.wait_ready(READY_WAIT).await?;
        }
        if !st.state.is_up() {
            return Err(apps::not_running(&st));
        }
        let env = cli_env(&st);
        let out = cli::run(
            inner.waydroid()?,
            &["app", "list"],
            &env_refs(&env),
            APP_LIST_TIMEOUT,
        )
        .await?;
        let mut apps = cli::parse_app_list(&out.data);
        if let Some(data) = st.details.get("waydroid_data") {
            let icons = Path::new(data).join("icons");
            for app in &mut apps {
                if app.package.contains('/') {
                    continue;
                }
                let icon = icons.join(format!("{}.png", app.package));
                if icon.is_file() {
                    app.icon = icon.display().to_string();
                }
            }
        }
        Ok(apps)
    }

    /// From the launcher entries, never from Android (integration doc §6.11).
    async fn list_cached_apps(&self) -> Result<Vec<AppInfo>> {
        let st = self.inner.tx.borrow().clone();
        let xdg = std::env::var("XDG_DATA_HOME").ok();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let paths = entries::Paths::of(&st, xdg.as_deref(), home.as_deref()).ok_or_else(|| {
            Error::Failed("neither a session nor HOME names the launcher entries' directory".into())
        })?;
        let dir = paths.xdg_data_home.join("applications");
        tokio::task::spawn_blocking(move || entries::read(&paths))
            .await
            .map_err(|e| Error::Failed(format!("reading the launcher entries: {e}")))?
            .map_err(|e| {
                Error::Failed(format!(
                    "reading the launcher entries in {}: {e}",
                    dir.display()
                ))
            })
    }

    /// An app opens in an Android that is awake and audible: the
    /// background mode ends first (integration doc §6.26).
    async fn launch_app(&self, package: &str) -> Result<()> {
        let inner = self.inner.as_ref();
        let _underway = Underway::new(&inner.launching);
        if let Err(e) = inner.background.set(inner, background::Level::Off).await {
            warn!("ending the background mode to launch {package}: {e}");
        }
        apps::launch(inner, &inner.apps, package, &APP_TIMING).await
    }

    /// A change wakes a frozen Android for itself; one frozen for the
    /// background is frozen again afterwards, app windows or not.
    async fn install_apk(&self, path: &Path) -> Result<String> {
        let inner = self.inner.as_ref();
        let end = apps::install(inner, &inner.apps, path, &APP_TIMING).await;
        inner.background.resume(inner).await;
        end
    }

    async fn remove_app(&self, package: &str) -> Result<()> {
        let inner = self.inner.as_ref();
        let end = apps::remove(inner, &inner.apps, package, &APP_TIMING).await;
        inner.background.resume(inner).await;
        end
    }

    async fn set_background(&self, level: &str) -> Result<()> {
        let level = background::Level::parse(level)?;
        let inner = self.inner.as_ref();
        inner.background.set(inner, level).await
    }

    fn subscribe_background(&self) -> watch::Receiver<String> {
        self.inner.background.subscribe()
    }

    async fn stores(&self) -> Result<Vec<Store>> {
        let reason = stores::tools().err().unwrap_or_default();
        // A store shows as installed by its launcher entry, as on Home.
        let apps = self.list_cached_apps().await.unwrap_or_default();
        let job = self.inner.store_job.lock().unwrap().clone();
        Ok(stores::STORES
            .iter()
            .map(|s| Store {
                id: s.id.to_owned(),
                name: s.name.to_owned(),
                package: s.package.to_owned(),
                summary: s.summary.to_owned(),
                source: s.source.to_owned(),
                installed: apps.iter().any(|a| a.package == s.package),
                reason: reason.clone(),
                job: if job.0 == s.id {
                    job.1.clone()
                } else {
                    String::new()
                },
            })
            .collect())
    }

    /// One store at a time. Android must be up before anything is
    /// downloaded, since the install needs it. The task goes on if the
    /// caller hangs up.
    async fn install_store(&self, id: &str) -> Result<String> {
        let store = stores::store(id)
            .ok_or_else(|| Error::InvalidArgument(format!("not a store: {id}")))?;
        let tools = stores::tools().map_err(|why| {
            Error::Unavailable(format!("{} can't be installed here: {why}", store.name))
        })?;
        let st = self.inner.refresh_now().await;
        if !st.state.is_up() {
            return Err(apps::not_running(&st));
        }
        {
            let mut job = self.inner.store_job.lock().unwrap();
            if !job.0.is_empty() {
                return Err(Error::Busy("a store is already being installed".into()));
            }
            *job = (store.id.to_owned(), "downloading".to_owned());
        }
        info!(store = store.id, "installing a store");
        let inner = self.inner.clone();
        let task = tokio::spawn(async move {
            let end = inner.run_store(store, &tools).await;
            *inner.store_job.lock().unwrap() = (String::new(), String::new());
            inner.background.resume(inner.as_ref()).await;
            match &end {
                Ok(package) => info!(package, "store installed"),
                Err(e) => info!(store = store.id, "store not installed: {e}"),
            }
            end
        });
        task.await
            .map_err(|e| Error::Failed(format!("the install stopped: {e}")))?
    }
}

#[async_trait]
impl apps::Host for Inner {
    async fn status(&self) -> Status {
        self.refresh_now().await
    }

    async fn wait_ready(&self, limit: Duration) -> Result<Status> {
        Inner::wait_ready(self, limit).await
    }

    fn since_boot(&self) -> Option<Duration> {
        self.booted_at.lock().unwrap().map(|at| at.elapsed())
    }

    async fn unfreeze(&self) -> Result<()> {
        self.set_frozen(false).await
    }

    async fn freeze(&self) -> Result<()> {
        let res = self.set_frozen(true).await;
        // Publish `frozen` now rather than at the next poll.
        self.refresh_now().await;
        res
    }

    async fn session_owned(&self) -> bool {
        name_has_owner(&self.session, SESSION_BUS_NAME).await
    }

    async fn cli(
        &self,
        args: &[&str],
        env: &[(String, String)],
        timeout: Duration,
    ) -> Result<cli::CliOutput> {
        cli::run(self.waydroid()?, args, &env_refs(env), timeout).await
    }

    fn apps_changed(&self) {
        self.apps_request.notify_one();
    }

    fn uninstall_dialog(&self) -> procs::Dialog {
        self.dialog.dialog()
    }

    async fn adb_uninstall(&self, package: &str) -> Option<String> {
        adb::find_adb()?;
        let channel = match self.adb_channel().await {
            Ok(channel) => channel,
            Err(e) => {
                info!("no adb for removing {package}, Android's dialog instead: {e}");
                return None;
            }
        };
        match channel
            .shell(&["pm", "uninstall", package], adb::CALL_LIMIT)
            .await
        {
            Ok(said) => Some(said),
            // adb exits 1 where pm refuses, with pm's words.
            Err(Error::Failed(said)) if said.contains("Failure") => Some(said),
            Err(e) => {
                info!("adb couldn't remove {package}, Android's dialog instead: {e}");
                None
            }
        }
    }

    fn bundle_scratch(&self) -> Result<PathBuf> {
        if adb::find_adb().is_none() {
            return Err(Error::Unavailable(
                "an app that comes as several APKs (XAPK, APKS, APKM) is installed                  over adb: it needs adb (Android's platform tools)"
                    .into(),
            ));
        }
        Ok(cache_dir()?.join("bundles"))
    }

    async fn adb(&self) -> Result<Box<dyn apps::Adb + '_>> {
        Ok(Box::new(self.adb_channel().await?))
    }
}

#[async_trait]
impl background::Host for Inner {
    async fn status(&self) -> Status {
        self.refresh_now().await
    }

    async fn freeze(&self) -> Result<()> {
        apps::Host::freeze(self).await
    }

    async fn unfreeze(&self) -> Result<()> {
        let end = self.set_frozen(false).await;
        // Publish `running` now rather than at the next poll.
        self.refresh_now().await;
        end
    }

    fn busy(&self) -> Option<String> {
        if self.apps.busy() {
            Some("an app is being installed or removed".into())
        } else if !self.store_job.lock().unwrap().0.is_empty() {
            Some("a store is being installed".into())
        } else if self.launching.load(Ordering::SeqCst) > 0 {
            Some("an app is being opened".into())
        } else {
            None
        }
    }

    async fn media(&self) -> Result<Box<dyn background::Media + '_>> {
        Ok(Box::new(self.adb_channel().await?))
    }
}

/// Follows Android's state for the background mode: what is owed is
/// undone when Android is next awake, and the level ends with Android.
/// Once at the start too, for what an earlier daemon left.
async fn watch_background(inner: Arc<Inner>) {
    let mut rx = inner.tx.subscribe();
    let mut before = None;
    loop {
        let st = rx.borrow_and_update().clone();
        let now = (st.state, st.ready);
        if before != Some(now) {
            before = Some(now);
            inner.background.settle(inner.as_ref(), &st).await;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

/// Where the background mode writes down what it owes Android, under the
/// daemon's data home, beside its adb key.
fn background_file() -> Option<PathBuf> {
    adb_key().map(|key| key.with_file_name("background"))
}

/// The user's cache directory for the daemon's downloads.
fn cache_dir() -> Result<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .ok_or_else(|| Error::Failed("no cache directory: HOME isn't set".into()))?;
    Ok(base.join("zx-player"))
}

/// The daemon's own adb key (adb.rs), under its data home.
fn adb_key() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(adb::key_path(&base))
}

fn not_initialized() -> Error {
    Error::NotInitialized("Waydroid is not initialized (run `sudo waydroid init`)".into())
}

fn zerr(context: &str, e: zbus::Error) -> Error {
    Error::Failed(format!("{context}: {e}"))
}

fn method_error_name(e: &zbus::Error) -> Option<(&str, Option<&str>)> {
    match e {
        zbus::Error::MethodError(name, msg, _) => Some((name.as_str(), msg.as_deref())),
        _ => None,
    }
}

/// Polkit said no to other channels: dbus-python's name for Waydroid's
/// `PermissionError` (initializer.py:204-207,242-243).
fn is_permission_error(e: &zbus::Error) -> bool {
    matches!(method_error_name(e), Some((name, _)) if name.ends_with(".PermissionError"))
}

/// `GetSession` raised Waydroid's "not initialized" RuntimeError
/// (container_manager.py:60, mapped by dbus-python to `org.freedesktop.DBus.Python.RuntimeError`).
fn is_not_initialized(e: &zbus::Error) -> bool {
    matches!(
        method_error_name(e),
        Some((PY_RUNTIME_ERROR, Some(msg))) if msg.contains("Waydroid is not initialized")
    )
}

/// Note when Android finishes booting: it becomes ready, and not from
/// frozen, which is a thaw.
async fn watch_boot(inner: Arc<Inner>) {
    let mut rx = inner.tx.subscribe();
    let mut before = rx.borrow_and_update().clone();
    while rx.changed().await.is_ok() {
        let now = rx.borrow_and_update().clone();
        let mut at = inner.booted_at.lock().unwrap();
        if !now.state.is_up() {
            *at = None;
        } else if now.ready && !before.ready && before.state != State::Frozen {
            *at = Some(Instant::now());
        }
        drop(at);
        before = now;
    }
}

impl Inner {
    fn waydroid(&self) -> Result<&Path> {
        self.waydroid
            .as_deref()
            .ok_or_else(|| Error::Unavailable("`waydroid` not found on PATH".into()))
    }

    fn set_error(&self, msg: String) {
        self.tx.send_if_modified(|s| {
            if s.last_error != msg {
                s.last_error = msg;
                true
            } else {
                false
            }
        });
    }

    /// Probe, publish, and return the merged status.
    async fn refresh_now(&self) -> Status {
        let new = self.probe().await;
        self.tx.send_if_modified(|cur| {
            let next = merge_status(cur, new);
            if *cur != next {
                debug!(
                    state = next.state.as_str(),
                    ready = next.ready,
                    "status changed"
                );
                *cur = next;
                true
            } else {
                false
            }
        });
        self.tx.borrow().clone()
    }

    async fn probe(&self) -> Status {
        let prev = self.tx.borrow().clone();
        let mut st = Status::default();
        if self.waydroid.is_none() {
            st.state = State::Unavailable;
            st.last_error = "`waydroid` not found on PATH".into();
            return st;
        }

        let unit = self.unit_state().await;
        let session_owned = name_has_owner(&self.session, SESSION_BUS_NAME).await;
        let container_owned = name_has_owner(&self.system, CONTAINER_BUS_NAME).await;
        st.details
            .insert("session_unit".into(), unit.as_str().into());

        if !container_owned {
            // Never call into id.waydro.Container here: it would D-Bus-activate the root service.
            st.state = if !is_activatable(&self.system, CONTAINER_BUS_NAME).await {
                st.last_error = "Waydroid container service is not installed \
                                 (id.waydro.Container is not activatable)"
                    .into();
                State::Unavailable
            } else if !is_initialized_on_disk() {
                State::Uninitialized
            } else if unit.is_running() || session_owned {
                State::Starting
            } else {
                State::Stopped
            };
        } else {
            match timeout(GET_SESSION_TIMEOUT, self.get_session()).await {
                // The container service is single-threaded and blocks during start/stop:
                // keep whatever we knew.
                Err(_) => {
                    debug!("GetSession timed out; keeping previous state");
                    st.state = prev.state;
                    st.details = prev.details.clone();
                }
                Ok(Err(e)) if is_not_initialized(&e) => st.state = State::Uninitialized,
                Ok(Err(e)) => {
                    warn!("GetSession failed: {e}");
                    st.state = prev.state;
                    st.details = prev.details.clone();
                }
                Ok(Ok(sess)) if sess.is_empty() => {
                    st.state = if unit.is_running() || session_owned {
                        State::Starting
                    } else {
                        State::Stopped
                    };
                }
                Ok(Ok(sess)) => {
                    st.state = match sess.get("state").map(String::as_str) {
                        Some("RUNNING") => State::Running,
                        Some("FROZEN") => State::Frozen,
                        // STARTING, STOPPED (between lxc restarts), FREEZING, ...
                        _ => State::Starting,
                    };
                    fill_session_details(&mut st.details, &sess, &unit);
                    if let Some(start) = self.session_start_usec(&sess, &unit).await {
                        st.details
                            .insert(SESSION_START_USEC.into(), start.to_string());
                    }
                }
            }
            st.details
                .insert("session_unit".into(), unit.as_str().into());
        }

        if let UnitState::Failed(result) = &unit {
            if st.state == State::Stopped {
                st.last_error = format!(
                    "session unit failed ({result}); see `journalctl --user -u {SESSION_UNIT}`"
                );
            }
        }
        if self.stopping.load(Ordering::SeqCst)
            && matches!(st.state, State::Starting | State::Running | State::Frozen)
        {
            st.state = State::Stopping;
        }
        st
    }

    /// When the session process started: our unit's `ActiveEnterTimestamp`, or for
    /// an adopted session the start time of its pid. Used for Ready inference.
    async fn session_start_usec(
        &self,
        sess: &HashMap<String, String>,
        unit: &UnitState,
    ) -> Option<u64> {
        let pid = sess.get("pid").and_then(|p| p.parse::<u32>().ok());
        if unit.is_running() {
            if let Ok(ts) = self.unit_active_enter_usec().await {
                if ts > 0 {
                    return Some(ts);
                }
            }
        }
        pid.and_then(proc_start_usec)
    }

    async fn unit_active_enter_usec(&self) -> zbus::Result<u64> {
        let path = self.systemd().await?.get_unit(SESSION_UNIT).await?;
        SystemdUnitProxy::builder(&self.session)
            .path(path)?
            .cache_properties(CacheProperties::No)
            .build()
            .await?
            .active_enter_timestamp()
            .await
    }

    async fn get_session(&self) -> zbus::Result<HashMap<String, String>> {
        ContainerManagerProxy::builder(&self.system)
            .cache_properties(CacheProperties::No)
            .build()
            .await?
            .get_session()
            .await
    }

    async fn systemd(&self) -> zbus::Result<SystemdManagerProxy<'static>> {
        SystemdManagerProxy::builder(&self.session)
            .cache_properties(CacheProperties::No)
            .build()
            .await
    }

    async fn unit_state(&self) -> UnitState {
        match self.try_unit_state().await {
            Ok(s) => s,
            Err(e) => {
                if !matches!(method_error_name(&e), Some((SYSTEMD_NO_SUCH_UNIT, _))) {
                    debug!("querying {SESSION_UNIT}: {e}");
                }
                UnitState::Absent
            }
        }
    }

    async fn try_unit_state(&self) -> zbus::Result<UnitState> {
        let path = self.systemd().await?.get_unit(SESSION_UNIT).await?;
        let unit = SystemdUnitProxy::builder(&self.session)
            .path(path.clone())?
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        Ok(match unit.active_state().await?.as_str() {
            "active" | "reloading" => UnitState::Active,
            "activating" => UnitState::Activating,
            "deactivating" => UnitState::Deactivating,
            "failed" => {
                let svc = SystemdServiceProxy::builder(&self.session)
                    .path(path)?
                    .cache_properties(CacheProperties::No)
                    .build()
                    .await?;
                UnitState::Failed(svc.result().await.unwrap_or_else(|_| "unknown".into()))
            }
            _ => UnitState::Inactive,
        })
    }

    /// `Stop`: the session, whoever started it.
    async fn stop_android(&self) -> Result<()> {
        let _guard = self.op_lock.lock().await;
        let st = self.refresh_now().await;
        if matches!(
            st.state,
            State::Stopped | State::Unavailable | State::Uninitialized
        ) {
            return Ok(());
        }
        self.stopping.store(true, Ordering::SeqCst);
        self.refresh.notify_one();
        let res = self.stop_session().await;
        self.stopping.store(false, Ordering::SeqCst);
        self.refresh_now().await;
        if let Err(e) = &res {
            self.set_error(e.to_string());
        }
        res
    }

    /// The change's step, for `GetImages` and as `ImagesProgress`.
    fn images_step(&self, step: &str, message: &str, done: u64, total: u64) {
        self.images_job.lock().unwrap().step = step.to_owned();
        let _ = self.images_tx.send(ImagesEvent::Progress {
            step: step.to_owned(),
            message: message.to_owned(),
            done,
            total,
        });
    }

    fn images_cancelled(&self) -> Result<()> {
        if self.images_job.lock().unwrap().cancelled {
            return Err(Error::Cancelled("Cancelled".into()));
        }
        Ok(())
    }

    /// `ChangeImages`: Android stops, then Waydroid's initializer and
    /// waydroid-nvidia's setup run as `plan` says (integration doc §6.17).
    /// The daemon's way into a running Android (adb.rs): its key listed
    /// in Android's, and a channel open. `NotRunning` unless Android is
    /// awake and ready: adbd doesn't answer while frozen.
    async fn adb_channel(&self) -> Result<adb::Channel> {
        let tool = adb::find_adb()
            .ok_or_else(|| Error::Unavailable("it needs adb (Android's platform tools)".into()))?;
        let st = self.refresh_now().await;
        if st.state != State::Running || !st.ready {
            return Err(Error::NotRunning(
                "Android isn't up: adb needs it running and awake".into(),
            ));
        }
        let detail = |key: &str| {
            st.details
                .get(key)
                .cloned()
                .ok_or_else(|| Error::Failed(format!("the session has no {key}")))
        };
        let address = detail("ip_address")?;
        let data = detail("waydroid_data")?;
        let key =
            adb_key().ok_or_else(|| Error::Failed("no data directory: HOME isn't set".into()))?;
        let public = adb::ensure_key(&tool, &key).await?;
        if adb::authorize(&adb::keys_file(Path::new(&data)), &public)? {
            info!("listed zx-player's adb key in Android's");
        }
        adb::Channel::open(&tool, &key, &address).await
    }

    /// Downloads, checks and installs `store`; the download is gone
    /// afterwards however it ends.
    async fn run_store(
        &self,
        store: &'static stores::Store,
        tools: &stores::Tools,
    ) -> Result<String> {
        let step = |step: &str| self.store_job.lock().unwrap().1 = step.to_owned();
        let arch = std::fs::read_to_string(WAYDROID_CFG)
            .map(|cfg| images::ini_section(&cfg, "waydroid").remove("arch"))
            .ok()
            .flatten()
            .unwrap_or_default();
        let cache = cache_dir()?.join("stores");
        let file = stores::download(tools, store, store.url(&arch), &cache).await?;
        step("checking");
        let end = match stores::check(tools, store, &file, &cache).await {
            Ok(()) => {
                step("installing");
                apps::install(self, &self.apps, &file, &APP_TIMING).await
            }
            Err(e) => Err(e),
        };
        let _ = std::fs::remove_file(&file);
        end
    }

    fn translation_step(&self, step: &str, done: u64, total: u64) {
        *self.translation_job.lock().unwrap() = (step.to_owned(), done, total);
    }

    async fn run_translation(&self, layer: Option<&'static translation::Layer>) -> Result<()> {
        let waydroid = self.waydroid()?.to_owned();
        let tools = translation::tools().map_err(Error::Unavailable)?;
        self.stop_android().await?;
        let cache = cache_dir()?.join("translation");
        let unpacked = cache.join("unpacked");
        if let Some(layer) = layer {
            self.translation_step("downloading", 0, layer.size);
            let progress = |done: u64| self.translation_step("downloading", done, layer.size);
            let archive =
                translation::download(&tools, layer, &layer.url(), &cache, &progress).await?;
            self.translation_step("unpacking", 0, 0);
            translation::unpack(&tools, layer, &archive, &unpacked).await?;
        }
        self.translation_step("installing", 0, 0);
        let cfg = std::fs::read_to_string(WAYDROID_CFG).map_err(|_| not_initialized())?;
        let args = translation::apply_args(
            Path::new(translation::OVERLAY),
            Path::new(WAYDROID_CFG),
            &cfg,
            &waydroid,
            layer.map(|l| (l, unpacked.as_path())),
        );
        let end = translation::apply(&tools, &args, translation::ROOT_LIMIT).await;
        // The archive stays in the cache for the next time; this doesn't.
        let _ = std::fs::remove_dir_all(&unpacked);
        end
    }

    async fn run_images(&self, plan: &images::Plan, setup: Option<&Path>) -> Result<()> {
        self.images_step("stopping", "Stopping Android", 0, 0);
        self.stop_android().await?;
        self.images_cancelled()?;
        if let Some(params) = &plan.init {
            self.run_init(params).await?;
        }
        if let Some(args) = &plan.nvidia {
            let setup = setup.ok_or_else(|| {
                Error::Failed("waydroid-nvidia's setup is no longer installed".into())
            })?;
            self.images_cancelled()?;
            self.images_step("driver", "Setting up the graphics driver", 0, 0);
            images::run_as_root(setup, args, "driver", &self.images_tx, NVIDIA_SETUP_TIMEOUT)
                .await?;
        }
        Ok(())
    }

    /// Waydroid's initializer, followed through its signals until it
    /// finishes, fails, or is cancelled (integration doc §2.1).
    async fn run_init(&self, params: &images::InitParams) -> Result<()> {
        let err = |e: zbus::Error| zerr("Waydroid's initializer", e);
        let init = InitializerProxy::builder(&self.system)
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(err)?;
        // Subscribed first, so no signal is missed.
        let mut progress = init.receive_progress_changed().await.map_err(err)?;
        let mut finished = init.receive_finished().await.map_err(err)?;
        let mut interrupted = init.receive_interrupted().await.map_err(err)?;
        let dbus = DBusProxy::new(&self.system).await.map_err(err)?;
        let mut owner = dbus
            .receive_name_owner_changed_with_args(&[(0, CONTAINER_BUS_NAME)])
            .await
            .map_err(err)?;
        self.images_cancelled()?;
        self.images_step("preparing", "Asking the update servers", 0, 0);
        match timeout(INIT_CALL_TIMEOUT, init.init(params.as_map())).await {
            Err(_) => {
                return Err(Error::Timeout(
                    "Waydroid's initializer didn't answer".into(),
                ))
            }
            Ok(Err(e)) if is_permission_error(&e) => {
                return Err(Error::Cancelled(
                    "Not allowed to use those update servers".into(),
                ))
            }
            Ok(Err(e)) => return Err(err(e)),
            Ok(Ok(())) => {}
        }
        let cancel = self.images_job.lock().unwrap().cancel.clone();
        let mut tracker = images::Tracker::default();
        loop {
            tokio::select! {
                Some(signal) = progress.next() => {
                    let Ok(args) = signal.args() else { continue };
                    if let Some(ImagesEvent::Progress { step, message, done, total }) =
                        tracker.feed(args.message())
                    {
                        self.images_step(&step, &message, done, total);
                    }
                }
                Some(_) = finished.next() => return Ok(()),
                Some(_) = interrupted.next() => {
                    self.images_cancelled()?;
                    return Err(Error::Failed(tracker.failure()));
                }
                Some(change) = owner.next() => {
                    if change.args().is_ok_and(|a| a.new_owner().is_none()) {
                        return Err(Error::Failed(
                            "Waydroid's container service stopped".into(),
                        ));
                    }
                }
                _ = cancel.notified() => {
                    if let Err(e) = init.cancel().await {
                        warn!("cancelling Waydroid's initializer: {e}");
                    }
                }
            }
        }
    }

    /// `Start` and `StartOn`: adopt a session that is up or coming up, or start
    /// ours, on `display` if given (docs/api.md).
    async fn start_session(&self, display: Option<&str>) -> Result<()> {
        let _guard = self.op_lock.lock().await;
        if !self.images_job.lock().unwrap().step.is_empty() {
            return Err(Error::Busy(
                "Android's images are changing; start it once that's done".into(),
            ));
        }
        let st = self.refresh_now().await;
        match st.state {
            State::Running | State::Frozen => return on_display(&st, display),
            State::Unavailable => return Err(Error::Unavailable(st.last_error)),
            State::Uninitialized => return Err(not_initialized()),
            State::Stopping => return Err(Error::Busy("session is stopping".into())),
            // A session is already coming up (ours or external): just wait for it.
            State::Starting => {}
            State::Stopped => self.spawn_session(display).await?,
        }
        self.wait_until_up().await?;
        let st = self.tx.borrow().clone();
        on_display(&st, display)
    }

    async fn spawn_session(&self, display: Option<&str>) -> Result<()> {
        self.set_error(String::new());
        let waydroid = self.waydroid()?.display().to_string();
        let env = match spawn_env(display) {
            Ok(env) => env,
            Err(e) => {
                self.set_error(e.to_string());
                return Err(e);
            }
        };
        let systemd = self
            .systemd()
            .await
            .map_err(|e| zerr("connecting to user systemd", e))?;
        // A failed previous run keeps the name taken (default CollectMode) until reset.
        if let Err(e) = systemd.reset_failed_unit(SESSION_UNIT).await {
            debug!("ResetFailedUnit: {e}");
        }

        // waydroid-nvidia's venus mode draws through a render server of the
        // user's, which the session refuses to start without (its own log
        // says to start this unit). Started, not enabled: only while asked.
        let venus = std::fs::read_to_string(WAYDROID_CFG)
            .is_ok_and(|cfg| images::Config::parse(&cfg).nvidia_mode == "venus");
        if venus && !Path::new(VENUS_SOCKET).exists() {
            info!("starting {VENUS_UNIT} for waydroid-nvidia's venus mode");
            match systemd.start_unit(VENUS_UNIT, "replace").await {
                Ok(_) => {
                    let until = Instant::now() + VENUS_LIMIT;
                    while !Path::new(VENUS_SOCKET).exists() && Instant::now() < until {
                        sleep(Duration::from_millis(100)).await;
                    }
                }
                Err(e) => warn!("{VENUS_UNIT} didn't start: {e}"),
            }
        }

        // ExecStart is a(sasb): (path, argv, ignore_failure).
        let exec_start = vec![(
            waydroid.clone(),
            vec![waydroid, "session".to_owned(), "start".to_owned()],
            false,
        )];
        let properties: Vec<(&str, Value<'_>)> = vec![
            ("Description", Value::from("zx-player: Waydroid session")),
            ("ExecStart", Value::from(exec_start)),
            ("Environment", Value::from(env)),
        ];
        info!("starting {SESSION_UNIT}");
        systemd
            .start_transient_unit(SESSION_UNIT, "fail", &properties, &[])
            .await
            .map_err(|e| {
                let err = zerr("StartTransientUnit", e);
                self.set_error(err.to_string());
                err
            })?;
        self.refresh.notify_one();
        Ok(())
    }

    async fn wait_until_up(&self) -> Result<()> {
        let deadline = Instant::now() + START_TIMEOUT;
        let mut rx = self.tx.subscribe();
        loop {
            let st = rx.borrow_and_update().clone();
            match st.state {
                State::Running | State::Frozen => return Ok(()),
                State::Uninitialized => return Err(not_initialized()),
                State::Unavailable => return Err(Error::Unavailable(st.last_error)),
                State::Stopped => match self.unit_state().await {
                    UnitState::Activating | UnitState::Active => {}
                    UnitState::Failed(_) => return Err(Error::Failed(st.last_error)),
                    _ => {
                        let msg = format!(
                            "Waydroid session exited before the container came up; \
                             see `journalctl --user -u {SESSION_UNIT}`"
                        );
                        self.set_error(msg.clone());
                        return Err(Error::Failed(msg));
                    }
                },
                State::Starting | State::Stopping => {}
            }
            self.refresh.notify_one();
            if tokio::time::timeout_at(deadline, rx.changed())
                .await
                .is_err()
            {
                let msg = format!(
                    "the Waydroid session did not come up within {}s; Android may still be booting",
                    START_TIMEOUT.as_secs()
                );
                self.set_error(msg.clone());
                return Err(Error::Timeout(msg));
            }
        }
    }

    /// Wait until Android is ready or the state leaves `running` (the caller
    /// re-checks the returned status). Errors with `Timeout` after `limit`.
    async fn wait_ready(&self, limit: Duration) -> Result<Status> {
        let deadline = Instant::now() + limit;
        let mut rx = self.tx.subscribe();
        loop {
            let st = rx.borrow_and_update().clone();
            if st.ready || st.state != State::Running {
                return Ok(st);
            }
            self.ready_kick.notify_one();
            if tokio::time::timeout_at(deadline, rx.changed())
                .await
                .is_err()
            {
                return Err(Error::Timeout(format!(
                    "Android was not ready after {}s; it may still be booting, so try again in a moment",
                    limit.as_secs()
                )));
            }
        }
    }

    async fn stop_session(&self) -> Result<()> {
        let unit = self.unit_state().await;
        if name_has_owner(&self.session, SESSION_BUS_NAME).await {
            // Works for adopted sessions too (session_manager.py:22-25).
            let stop = async {
                SessionManagerProxy::builder(&self.session)
                    .cache_properties(CacheProperties::No)
                    .build()
                    .await?
                    .stop()
                    .await
            };
            match timeout(STOP_TIMEOUT, stop).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => warn!("SessionManager.Stop: {e}"),
                Err(_) => warn!("SessionManager.Stop timed out"),
            }
        } else if unit.is_running() {
            self.stop_unit().await?;
        } else if name_has_owner(&self.system, CONTAINER_BUS_NAME).await {
            // Session record without a session process: ask the container to clean up.
            let stop = async {
                ContainerManagerProxy::builder(&self.system)
                    .cache_properties(CacheProperties::No)
                    .build()
                    .await?
                    .stop(true)
                    .await
            };
            if let Ok(Err(e)) = timeout(STOP_TIMEOUT, stop).await {
                warn!("ContainerManager.Stop: {e}");
            }
        }

        if self.wait_raw_stopped(STOP_TIMEOUT).await {
            return Ok(());
        }
        // Last resort for our own unit: SIGTERM runs the session's stop handler
        // (session_manager.py:86-88,95), which also stops the container.
        if self.unit_state().await.is_running() {
            warn!(
                "session still up after {}s; stopping {SESSION_UNIT}",
                STOP_TIMEOUT.as_secs()
            );
            self.stop_unit().await?;
            if self.wait_raw_stopped(Duration::from_secs(15)).await {
                return Ok(());
            }
        }
        Err(Error::Timeout(
            "Waydroid session did not stop in time".into(),
        ))
    }

    /// `ContainerManager.Freeze` or `Unfreeze`, which return once the container
    /// is no longer RUNNING or FROZEN (container_manager.py:282-296). Only
    /// called while the name is owned, so it never D-Bus-activates the root
    /// service (§6.4).
    async fn set_frozen(&self, frozen: bool) -> Result<()> {
        let method = if frozen { "Freeze" } else { "Unfreeze" };
        if !name_has_owner(&self.system, CONTAINER_BUS_NAME).await {
            return Err(Error::NotRunning(
                "Waydroid container service is not running".into(),
            ));
        }
        let call = async {
            let proxy = ContainerManagerProxy::builder(&self.system)
                .cache_properties(CacheProperties::No)
                .build()
                .await?;
            if frozen {
                proxy.freeze().await
            } else {
                proxy.unfreeze().await
            }
        };
        match timeout(FREEZE_TIMEOUT, call).await {
            Ok(Ok(())) => {
                info!("{} the container", if frozen { "froze" } else { "unfroze" });
                Ok(())
            }
            Ok(Err(e)) if is_not_initialized(&e) => Err(not_initialized()),
            Ok(Err(e)) => Err(zerr(&format!("ContainerManager.{method}"), e)),
            Err(_) => Err(Error::Timeout(format!(
                "ContainerManager.{method} did not return within {}s",
                FREEZE_TIMEOUT.as_secs()
            ))),
        }
    }

    async fn stop_unit(&self) -> Result<()> {
        self.systemd()
            .await
            .map_err(|e| zerr("connecting to user systemd", e))?
            .stop_unit(SESSION_UNIT, "replace")
            .await
            .map_err(|e| zerr("StopUnit", e))?;
        Ok(())
    }

    /// Wait until the probe (ignoring our own `stopping` overlay) reports a
    /// non-running state and our unit is gone.
    async fn wait_raw_stopped(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            let st = self.probe().await;
            let down = matches!(
                st.state,
                State::Stopped | State::Uninitialized | State::Unavailable
            );
            if down && !self.unit_state().await.is_running() {
                return true;
            }
            sleep(Duration::from_millis(500)).await;
        }
        false
    }
}

/// Merge a fresh probe into the published status. The probe doesn't know the
/// values that other tasks own, so these carry over:
/// * `ready` (readiness task), and the GPU keys (GPU task): only while the *same*
///   session stays up (frozen keeps them);
/// * `last_error`: until the probe reports a new one.
fn merge_status(cur: &Status, mut next: Status) -> Status {
    let same_session = session_key(&next) == session_key(cur);
    next.ready = next.state.is_up() && same_session && cur.ready;
    if next.state.is_up() && same_session {
        for k in gpu::GPU_KEYS {
            if let Some(v) = cur.details.get(*k) {
                next.details
                    .entry((*k).to_owned())
                    .or_insert_with(|| v.clone());
            }
        }
    }
    if next.last_error.is_empty() {
        next.last_error = cur.last_error.clone();
    }
    next
}

fn fill_session_details(
    details: &mut BTreeMap<String, String>,
    sess: &HashMap<String, String>,
    unit: &UnitState,
) {
    for key in [
        "xdg_data_home",
        "waydroid_data",
        "wayland_display",
        "lcd_density",
    ] {
        if let Some(v) = sess.get(key) {
            details.insert(key.into(), v.clone());
        }
    }
    if let Some(pid) = sess.get("pid") {
        details.insert(SESSION_PID.into(), pid.clone());
    }
    if let (Some(name), Some(uid)) = (sess.get("user_name"), sess.get("user_id")) {
        details.insert("session_user".into(), format!("{name}({uid})"));
    }
    details.insert(
        "session_owner".into(),
        if unit.is_running() {
            "zx-player"
        } else {
            "external"
        }
        .into(),
    );
    if let Some(ip) = container_ip() {
        details.insert("ip_address".into(), ip.to_string());
    }
}

/// First IPv4 in the dnsmasq lease file (helpers/net.py:40-46).
fn container_ip() -> Option<Ipv4Addr> {
    std::fs::read_to_string(DNSMASQ_LEASES)
        .ok()?
        .split_whitespace()
        .find_map(|tok| tok.parse().ok())
}

/// initializer.py:19-20.
fn is_initialized_on_disk() -> bool {
    Path::new(WAYDROID_CFG).is_file() && Path::new(WAYDROID_ROOTFS).is_dir()
}

async fn name_has_owner(conn: &Connection, name: &'static str) -> bool {
    let Ok(dbus) = DBusProxy::new(conn).await else {
        return false;
    };
    let Ok(name) = BusName::try_from(name) else {
        return false;
    };
    dbus.name_has_owner(name).await.unwrap_or(false)
}

async fn is_activatable(conn: &Connection, name: &str) -> bool {
    let Ok(dbus) = DBusProxy::new(conn).await else {
        return false;
    };
    dbus.list_activatable_names()
        .await
        .map(|names| names.iter().any(|n| n.as_str() == name))
        .unwrap_or(false)
}

fn runtime_dir() -> Result<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            Error::Failed("XDG_RUNTIME_DIR is not set in the daemon's environment".into())
        })
}

/// `StartOn`'s display: a plain socket name in the user's runtime directory,
/// a socket there and the user's, which Waydroid requires before it mounts it
/// into the container (lxc.py:188-193). Not a symlink: Waydroid would mount
/// whatever it points to.
fn check_display(runtime: &Path, display: &str, uid: u32) -> Result<()> {
    let bad = |why: String| {
        Err(Error::InvalidArgument(format!(
            "display {display:?}: {why}"
        )))
    };
    if display.is_empty()
        || display == "."
        || display == ".."
        || display.contains('/')
        || display.chars().any(char::is_control)
    {
        return bad("not a socket name in the runtime directory".into());
    }
    let path = runtime.join(display);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) => return bad(format!("{}: {e}", path.display())),
    };
    if !meta.file_type().is_socket() {
        return bad(format!("{} is not a socket", path.display()));
    }
    if meta.uid() != uid {
        return bad(format!("{} is not the user's", path.display()));
    }
    Ok(())
}

/// `StartOn` adopts a session only on its own display; `Start` any.
fn on_display(st: &Status, display: Option<&str>) -> Result<()> {
    match (display, st.details.get(DISPLAY_DETAIL)) {
        (Some(want), Some(have)) if have != want => Err(Error::Busy(format!(
            "Android is already running on another display ({have}); stop it first"
        ))),
        _ => Ok(()),
    }
}

/// Environment for the transient session unit. Waydroid reads these at import
/// (config/__init__.py:63-66) and the user manager's own env may lack them.
/// `display` (`StartOn`) replaces the daemon's own `WAYLAND_DISPLAY`.
fn spawn_env(display: Option<&str>) -> Result<Vec<String>> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let runtime = var("XDG_RUNTIME_DIR").ok_or_else(|| {
        Error::Failed("XDG_RUNTIME_DIR is not set in the daemon's environment".into())
    })?;
    let display = match display {
        Some(d) => d.to_owned(),
        None => var("WAYLAND_DISPLAY").ok_or_else(|| {
            Error::Failed(
                "WAYLAND_DISPLAY is not set in the daemon's environment; is it running inside \
                 the graphical session? (`systemctl --user import-environment WAYLAND_DISPLAY`)"
                    .into(),
            )
        })?,
    };
    let socket = if display.starts_with('/') {
        PathBuf::from(&display)
    } else {
        Path::new(&runtime).join(&display)
    };
    if !socket.exists() {
        return Err(Error::Failed(format!(
            "Wayland socket {} does not exist",
            socket.display()
        )));
    }
    let mut env = vec![
        format!("XDG_RUNTIME_DIR={runtime}"),
        format!("WAYLAND_DISPLAY={display}"),
    ];
    for k in [
        "XDG_DATA_HOME",
        "PULSE_RUNTIME_PATH",
        "DBUS_SESSION_BUS_ADDRESS",
    ] {
        if let Some(v) = var(k) {
            env.push(format!("{k}={v}"));
        }
    }
    Ok(env)
}

/// CLI calls use the *session's* XDG_DATA_HOME so Waydroid's own path math
/// (app_manager.py:23) matches the bind-mounted /data.
fn cli_env(st: &Status) -> Vec<(String, String)> {
    st.details
        .get("xdg_data_home")
        .map(|d| vec![("XDG_DATA_HOME".to_owned(), d.clone())])
        .unwrap_or_default()
}

fn env_refs(env: &[(String, String)]) -> Vec<(&str, &str)> {
    env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

async fn next_or_pending<S: Stream + Unpin>(s: &mut Option<S>) -> Option<S::Item> {
    match s {
        Some(s) => s.next().await,
        None => std::future::pending().await,
    }
}

/// Re-probe on a timer, on Waydroid bus-name changes, and on request.
async fn monitor(inner: Arc<Inner>) {
    async fn owner_stream(
        conn: &Connection,
        name: &'static str,
    ) -> Option<zbus::fdo::NameOwnerChangedStream> {
        let dbus = DBusProxy::new(conn).await.ok()?;
        match dbus
            .receive_name_owner_changed_with_args(&[(0, name)])
            .await
        {
            Ok(s) => Some(s),
            Err(e) => {
                warn!("cannot watch {name}: {e}; falling back to polling");
                None
            }
        }
    }
    let mut container = owner_stream(&inner.system, CONTAINER_BUS_NAME).await;
    let mut session = owner_stream(&inner.session, SESSION_BUS_NAME).await;
    let mut tick = tokio::time::interval(POLL_INTERVAL);
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            Some(_) = next_or_pending(&mut container) => {}
            Some(_) = next_or_pending(&mut session) => {}
            _ = inner.refresh.notified() => {}
        }
        inner.refresh_now().await;
    }
}

/// What several modules' tests share.
#[cfg(test)]
pub(crate) mod testutil {
    use std::path::{Path, PathBuf};
    use std::process::Stdio;

    /// An executable script in `dir`. A shell writes it: a file this
    /// process had open for writing could still be open in another test's
    /// child between its fork and exec, and running it then fails with
    /// "Text file busy".
    pub fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::io::Write;
        let path = dir.join(name);
        let mut sh = std::process::Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "script"])
            .arg(&path)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = sh.stdin.take().unwrap();
        stdin
            .write_all(format!("#!/bin/sh\n{body}\n").as_bytes())
            .unwrap();
        drop(stdin);
        assert!(sh.wait().unwrap().success());
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(state: State, pid: &str) -> Status {
        let mut s = Status {
            state,
            ..Default::default()
        };
        s.details.insert(SESSION_PID.into(), pid.into());
        s.details.insert(SESSION_START_USEC.into(), "1".into());
        s
    }

    fn with_owned_values(mut s: Status) -> Status {
        s.ready = true;
        s.details.insert(gpu::GPU.into(), "software".into());
        s
    }

    #[test]
    fn merge_keeps_ready_and_gpu_within_a_session_across_freeze() {
        let cur = with_owned_values(st(State::Running, "1"));
        let merged = merge_status(&cur, st(State::Frozen, "1"));
        assert!(merged.ready);
        assert_eq!(merged.details[gpu::GPU], "software");
    }

    #[test]
    fn merge_drops_ready_and_gpu_for_a_new_session_or_when_down() {
        let cur = with_owned_values(st(State::Running, "1"));
        let new_session = merge_status(&cur, st(State::Running, "2"));
        assert!(!new_session.ready);
        assert!(!new_session.details.contains_key(gpu::GPU));

        let rebooting = merge_status(&cur, st(State::Starting, "1"));
        assert!(!rebooting.ready);
        assert!(!rebooting.details.contains_key(gpu::GPU));
    }

    #[test]
    fn start_on_takes_only_a_socket_of_the_users_in_the_runtime_dir() {
        let dir = tempfile::tempdir().unwrap();
        let uid = nix::unistd::getuid().as_raw();
        let socket = dir.path().join("zx-player-1");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert!(check_display(dir.path(), "zx-player-1", uid).is_ok());

        std::fs::write(dir.path().join("plain"), "").unwrap();
        std::os::unix::fs::symlink(&socket, dir.path().join("link")).unwrap();
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "/abs",
            "missing",
            "plain",
            "link",
            "new\nline",
        ] {
            assert!(
                matches!(
                    check_display(dir.path(), bad, uid),
                    Err(Error::InvalidArgument(_))
                ),
                "{bad:?} accepted"
            );
        }
        assert!(
            matches!(
                check_display(dir.path(), "zx-player-1", uid + 1),
                Err(Error::InvalidArgument(_))
            ),
            "someone else's socket accepted"
        );
    }

    #[test]
    fn start_on_adopts_only_a_session_on_its_display() {
        let mut up = st(State::Running, "1");
        up.details
            .insert(DISPLAY_DETAIL.into(), "zx-player-1".into());
        assert!(on_display(&up, Some("zx-player-1")).is_ok());
        assert!(matches!(
            on_display(&up, Some("wayland-1")),
            Err(Error::Busy(_))
        ));
        assert!(on_display(&up, None).is_ok(), "Start adopts any session");
    }

    #[test]
    fn merge_keeps_last_error_until_replaced() {
        let cur = Status {
            last_error: "boom".into(),
            ..Default::default()
        };
        assert_eq!(merge_status(&cur, Status::default()).last_error, "boom");
        let newer = Status {
            last_error: "bang".into(),
            ..Default::default()
        };
        assert_eq!(merge_status(&cur, newer).last_error, "bang");
    }
}
