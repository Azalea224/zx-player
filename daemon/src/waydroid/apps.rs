//! App operations on a live session: `LaunchApp`, `InstallApk` and `RemoveApp`
//! (docs/api.md, docs/waydroid-integration.md §6.5, §6.8, §6.13, §6.15). Every
//! operation first brings Android to `running && ready`:
//!
//! * **Never start a session.** Anything but `running`/`frozen` with a live
//!   session process is `NotRunning`. `waydroid app launch` would otherwise
//!   *become* the session and block forever (app_manager.py:62-72).
//! * **Unfreeze first.** An unfreeze from outside leaves Android awake for
//!   good unless a window opens, so `InstallApk` and `RemoveApp` freeze again
//!   when they woke it and no app window is open (§6.5). `LaunchApp` opens one.
//! * **Wait for Ready**, like `ListApps`. Before boot completes the platform
//!   service is missing and the package list is partial.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use tokio::sync::Mutex;
use tokio::time::{sleep, Instant};
use tracing::{debug, info, warn};

use super::apk;
use super::bundle;
use super::cli::{self, CliOutput};
use super::procs::Dialog;
use crate::backend::{AppInfo, Error, Result, State, Status};

/// What the app operations need from the backend, so tests can fake it.
#[async_trait]
pub trait Host: Send + Sync {
    /// Re-probe, publish and return the status.
    async fn status(&self) -> Status;
    /// Wait until Android is ready or the state leaves `running`.
    async fn wait_ready(&self, limit: Duration) -> Result<Status>;
    /// How long ago Android finished booting, if this daemon saw it.
    fn since_boot(&self) -> Option<Duration>;
    /// `ContainerManager.Unfreeze`, without D-Bus-activating the container service.
    async fn unfreeze(&self) -> Result<()>;
    /// `ContainerManager.Freeze`, likewise.
    async fn freeze(&self) -> Result<()>;
    /// Whether `id.waydro.Session` has an owner right now.
    async fn session_owned(&self) -> bool;
    /// `waydroid <args>` with extra environment variables, in its own process
    /// group, killed after `timeout`.
    async fn cli(
        &self,
        args: &[&str],
        env: &[(String, String)],
        timeout: Duration,
    ) -> Result<CliOutput>;
    /// Ask for an `AppsChanged` signal. Only needed for packages without a
    /// launcher entry: the entry watcher sees the others.
    fn apps_changed(&self);
    /// Whether Android's uninstall dialog is up, as its process looks in
    /// `/proc` (integration doc §6.15). Never asks Android.
    fn uninstall_dialog(&self) -> Dialog;
    /// `pm uninstall <package>` through the daemon's adb channel
    /// (integration doc §6.20), and what Android's package manager said.
    /// `None` where that channel can't be used: no adb on this machine, or
    /// Android doesn't take its key.
    async fn adb_uninstall(&self, package: &str) -> Option<String>;
    /// A directory of the daemon's own to unpack an app's archive in
    /// (integration doc §6.24), which need not exist. `Unavailable` where
    /// such an app can't be installed at all: it goes in over adb, so
    /// without adb on this machine.
    fn bundle_scratch(&self) -> Result<PathBuf>;
    /// The daemon's adb channel into a running, awake Android (§6.21),
    /// opened for one change. `Unavailable` where it can't be.
    async fn adb(&self) -> Result<Box<dyn Adb + '_>>;
}

/// What an install in several files needs of Android, over adb.
#[async_trait]
pub trait Adb: Send + Sync {
    /// The ABIs Android runs, best first (`ro.product.cpu.abilist`).
    async fn abis(&self) -> Result<Vec<String>>;
    /// `adb install-multiple`: the APKs as one app, in one session of
    /// Android's package manager. Its words: `Success` when it took them.
    async fn install(&self, apks: &[&Path], limit: Duration) -> Result<String>;
    /// `adb push`: a file into Android, at the path `to`.
    async fn push(&self, file: &Path, to: &str, limit: Duration) -> Result<()>;
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// How long to wait for Android to finish booting.
    pub ready: Duration,
    /// How long after its boot Android gets before an app is launched: a
    /// launch in the first moments is lost (integration doc §7).
    pub boot_settle: Duration,
    /// Timeout of `waydroid app list`.
    pub list: Duration,
    /// Timeout of `waydroid app launch` and `waydroid app intent`.
    pub launch: Duration,
    /// Timeout of `waydroid app install` (copy + Android's install).
    pub install: Duration,
    /// Timeout of `adb install-multiple`: an app in several files.
    pub bundle: Duration,
    /// Timeout of `adb push` for one expansion file.
    pub push: Duration,
    /// How long to look for evidence of an install afterwards.
    pub confirm: Duration,
    /// How often to look for evidence of an install, or of a removal once
    /// the uninstall dialog closed.
    pub confirm_poll: Duration,
    /// Between opening App info and the uninstall dialog over it.
    pub settle: Duration,
    /// How long the uninstall dialog may take to come up.
    pub dialog: Duration,
    /// How long to wait for the user's answer in it, from the request on.
    pub answer: Duration,
    /// How long OK may take to remove the package once the dialog closed.
    pub grace: Duration,
    /// How often to look at the dialog while it is up.
    pub dialog_poll: Duration,
    /// Timeout of `waydroid prop get`.
    pub prop: Duration,
}

/// What the app operations share between calls.
#[derive(Default)]
pub struct Shared {
    /// Installs and removals take turns: Waydroid stages every APK at the same
    /// path (app_manager.py:23-33), and each confirmation must see only its
    /// own change. In arrival order: tokio's Mutex is fair.
    queue: Mutex<()>,
    /// Goes up when a `LaunchApp` starts and again when it ends, so a change
    /// can tell whether one overlapped it.
    launches: AtomicU64,
}

impl Shared {
    fn launches(&self) -> u64 {
        self.launches.load(Ordering::SeqCst)
    }

    /// An install or a removal has its turn, with others waiting or not.
    pub fn busy(&self) -> bool {
        self.queue.try_lock().is_err()
    }
}

/// Counts the end of a `LaunchApp`, however it ends.
struct Launching<'a>(&'a AtomicU64);

impl Drop for Launching<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The number of app windows, which Waydroid's hwcomposer updates on every
/// change (android_hardware_waydroid, `hwcomposer/wayland-hwc.h`). Android
/// itself only suspends while it is `0` (android_vendor_waydroid,
/// `0006-Power-Add-proper-suspender.patch`).
const OPEN_WINDOWS: &str = "waydroid.open_windows";

/// `app launch` falls back to *becoming* the session when `id.waydro.Session`
/// has no owner (app_manager.py:62-72). That fallback checks the Wayland socket
/// before it starts anything and exits 1 when it is missing
/// (session_manager.py:57-67). A path below `/dev/null` can never exist, so a
/// CLI call that loses a race with a stopping session exits instead of turning
/// into one. Launching itself never reads the variable.
pub const NO_SESSION_WAYLAND: (&str, &str) = ("WAYLAND_DISPLAY", "/dev/null/zx-player-no-session");

/// How often one operation may unfreeze before giving up (Android re-suspends
/// quickly when nothing keeps it awake).
const MAX_UNFREEZES: u32 = 3;

pub fn not_running(st: &Status) -> Error {
    Error::NotRunning(format!("Waydroid session is {}", st.state.as_str()))
}

/// Android's package-name rule: dot-separated segments of letters, digits and
/// `_`, each starting with a letter. Also keeps the CLI from reading the name
/// as an option.
pub fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.split('.').all(|seg| {
            let mut chars = seg.chars();
            chars.next().is_some_and(|c| c.is_ascii_alphabetic())
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn check_package_name(name: &str) -> Result<()> {
    if valid_package_name(name) {
        Ok(())
    } else {
        Err(Error::InvalidArgument(format!(
            "not a valid Android package name: {name:?}"
        )))
    }
}

/// What `prepare` found.
pub struct Prepared {
    pub st: Status,
    /// It unfroze the container: Android had been asleep.
    pub woke: bool,
    /// It waited for Android to finish booting.
    pub booted: bool,
}

/// Bring Android to `running && ready` without ever starting a session:
/// unfreeze first, then wait for Ready (at most `t.ready` in total).
pub async fn prepare(host: &dyn Host, t: &Timing) -> Result<Prepared> {
    let deadline = Instant::now() + t.ready;
    let mut unfreezes = 0;
    let mut booted = false;
    loop {
        let st = host.status().await;
        if st.state.is_up() && !host.session_owned().await {
            // The container outlived its session process. A CLI call now could
            // start a session of its own.
            return Err(Error::NotRunning(
                "the Waydroid session process is not running".into(),
            ));
        }
        match st.state {
            State::Running if st.ready => {
                return Ok(Prepared {
                    st,
                    woke: unfreezes > 0,
                    booted: booted && unfreezes == 0,
                })
            }
            State::Running => {
                booted = true;
                host.wait_ready(deadline.saturating_duration_since(Instant::now()))
                    .await?;
            }
            State::Frozen if unfreezes < MAX_UNFREEZES => {
                unfreezes += 1;
                host.unfreeze().await?;
            }
            State::Frozen => {
                return Err(Error::Failed(
                    "the container keeps freezing again right after Unfreeze".into(),
                ))
            }
            _ => return Err(not_running(&st)),
        }
    }
}

/// `<xdg_data_home>/applications/waydroid.<pkg>.desktop`, which the session
/// keeps for every launcher app (user_manager.py:94-131).
fn desktop_file(st: &Status, package: &str) -> Option<PathBuf> {
    let xdg = st.details.get("xdg_data_home")?;
    Some(
        Path::new(xdg)
            .join("applications")
            .join(format!("waydroid.{package}.desktop")),
    )
}

async fn list(host: &dyn Host, env: &[(String, String)], t: &Timing) -> Result<Vec<AppInfo>> {
    let out = host.cli(&["app", "list"], env, t.list).await?;
    Ok(cli::parse_app_list(&out.data))
}

/// `LaunchApp`.
pub async fn launch(host: &dyn Host, shared: &Shared, package: &str, t: &Timing) -> Result<()> {
    check_package_name(package)?;
    shared.launches.fetch_add(1, Ordering::SeqCst);
    let _end = Launching(&shared.launches);
    let prep = prepare(host, t).await?;
    let st = prep.st;
    let mut env = super::cli_env(&st);

    // Waydroid ignores unknown packages without an error, so check first.
    // Launcher apps have a .desktop file, which needs no CLI call.
    if !desktop_file(&st, package).is_some_and(|p| p.is_file())
        && !list(host, &env, t)
            .await?
            .iter()
            .any(|a| a.package == package)
    {
        return Err(Error::InvalidArgument(format!(
            "{package} is not installed"
        )));
    }

    // Android just booted: an app started now may get no window.
    let since_boot = if prep.booted {
        Some(Duration::ZERO)
    } else {
        host.since_boot()
    };
    if let Some(left) = since_boot.and_then(|d| t.boot_settle.checked_sub(d)) {
        if !left.is_zero() {
            debug!("Android booted a moment ago, launching {package} in {left:?}");
            sleep(left).await;
        }
    }

    env.push((NO_SESSION_WAYLAND.0.into(), NO_SESSION_WAYLAND.1.into()));
    info!("launching {package}");
    host.cli(&["app", "launch", package], &env, t.launch)
        .await?;
    Ok(())
}

/// `InstallApk`. Returns the package name declared in the APK. An archive
/// of one app's APKs goes to `install_bundle`.
pub async fn install(host: &dyn Host, shared: &Shared, path: &Path, t: &Timing) -> Result<String> {
    let bad =
        |why: &str| Error::InvalidArgument(format!("cannot install {}: {why}", path.display()));
    let arg = path
        .to_str()
        .ok_or_else(|| bad("the path is not valid UTF-8"))?;
    if !path.is_absolute() {
        return Err(bad("the path must be absolute"));
    }
    if let Some(found) = read_bundle(path).await.map_err(|why| bad(&why))? {
        return install_bundle(host, shared, path, found, t).await;
    }
    let package = read_package(path).await.map_err(|why| bad(&why))?;

    let _turn = shared.queue.lock().await;
    let launches = shared.launches();
    let prep = prepare(host, t).await?;
    let env = super::cli_env(&prep.st);
    let res = install_on(host, &prep.st, &env, &package, path, arg, t).await;
    if prep.woke {
        sleep_again(host, shared, launches, &env, t).await;
    }
    res?;
    info!("installed {package}");
    Ok(package)
}

/// The rest of `InstallApk`, on a prepared Android.
async fn install_on(
    host: &dyn Host,
    st: &Status,
    env: &[(String, String)],
    package: &str,
    path: &Path,
    arg: &str,
    t: &Timing,
) -> Result<()> {
    let before = list(host, env, t)
        .await?
        .into_iter()
        .find(|a| a.package == package);
    let entry = desktop_file(st, package);
    let entry_before = entry.as_deref().and_then(file_version);
    info!("installing {package} from {}", path.display());
    host.cli(&["app", "install", arg], env, t.install)
        .await
        .map_err(|e| match e {
            Error::Timeout(msg) => Error::Timeout(format!(
                "{msg}; Android may still finish installing {package}"
            )),
            e => e,
        })?;
    let entry = entry.map(|path| (path, entry_before));
    confirm_install(host, env, package, before.as_ref(), entry, t).await
}

/// What the archive at `path` holds, if it is an app in several files,
/// read off the async runtime.
async fn read_bundle(path: &Path) -> std::result::Result<Option<bundle::Bundle>, String> {
    let owned = path.to_owned();
    tokio::task::spawn_blocking(move || bundle::read(&owned))
        .await
        .map_err(|e| e.to_string())?
}

/// The directory an archive is unpacked in, gone again with this.
struct Scratch(PathBuf);

impl Scratch {
    /// A fresh, private `unpacked` under `root`. One at a time, under the
    /// change queue, so what a daemon that died left there goes first.
    fn new(root: &Path) -> Result<Scratch> {
        use std::os::unix::fs::DirBuilderExt;
        let fail = |e: std::io::Error| Error::Failed(format!("making room to unpack: {e}"));
        let dir = root.join("unpacked");
        if dir.symlink_metadata().is_ok() {
            std::fs::remove_dir_all(&dir).map_err(fail)?;
        }
        std::fs::create_dir_all(root).map_err(fail)?;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(fail)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            warn!("could not remove {}: {e}", self.0.display());
        }
    }
}

/// Where Android keeps an app's expansion files, for its shell user.
const OBB_ROOT: &str = "/sdcard/Android/obb";

/// `InstallApk` for an app in several files: XAPK, APKS, APKM
/// (integration doc §6.24). Unpacked into the daemon's cache, installed as
/// one app over adb, its expansion files copied after it, and the unpacked
/// files removed however it ends.
async fn install_bundle(
    host: &dyn Host,
    shared: &Shared,
    path: &Path,
    found: bundle::Bundle,
    t: &Timing,
) -> Result<String> {
    let root = host.bundle_scratch()?;
    let _turn = shared.queue.lock().await;
    // Before anything is unpacked: that may take a while.
    let st = host.status().await;
    if !st.state.is_up() {
        return Err(not_running(&st));
    }
    let scratch = Scratch::new(&root)?;
    let (archive, dir) = (path.to_owned(), scratch.0.clone());
    let app = tokio::task::spawn_blocking(move || bundle::unpack(&archive, &found, &dir))
        .await
        .map_err(|e| Error::Failed(format!("unpacking stopped: {e}")))?
        .map_err(|why| {
            Error::InvalidArgument(format!("cannot install {}: {why}", path.display()))
        })?;

    let launches = shared.launches();
    let prep = prepare(host, t).await?;
    let env = super::cli_env(&prep.st);
    let res = install_bundle_on(host, &app, t).await;
    if prep.woke {
        sleep_again(host, shared, launches, &env, t).await;
    }
    res?;
    info!("installed {}", app.package);
    Ok(app.package)
}

/// The rest of it, on a prepared Android.
async fn install_bundle_on(host: &dyn Host, app: &bundle::Unpacked, t: &Timing) -> Result<()> {
    let package = &app.package;
    let adb = host.adb().await?;
    let abis = adb.abis().await.unwrap_or_else(|e| {
        debug!("Android's ABIs are unknown, so every split goes in: {e}");
        Vec::new()
    });
    let (apks, left_out) = bundle::choose(app, &abis);
    info!(
        "installing {package} from {} APKs over adb, without {left_out:?}",
        apks.len()
    );
    let refused = |why: &str| Error::Failed(format!("Android didn't install {package}: {why}"));
    let said = adb.install(&apks, t.bundle).await.map_err(|e| match e {
        Error::Timeout(msg) => Error::Timeout(format!(
            "{msg}; Android may still finish installing {package}"
        )),
        Error::Failed(why) => refused(&why),
        e => e,
    })?;
    if !said.contains("Success") {
        return Err(refused(said.trim()));
    }
    // A launcher app's entry tells too; this is for the others.
    host.apps_changed();
    for (file, name) in &app.obbs {
        let to = format!("{OBB_ROOT}/{package}/{name}");
        info!("copying {name} to {to}");
        adb.push(file, &to, t.push).await.map_err(|e| {
            let why = format!(
                "{package} is installed, but its data file {name} couldn't be copied into                  Android"
            );
            match e {
                Error::Timeout(msg) => Error::Timeout(format!("{why}: {msg}")),
                e => Error::Failed(format!("{why}: {e}")),
            }
        })?;
    }
    Ok(())
}

/// Put Android back to sleep after a change that woke it (§6.5). Android
/// suspends when its screen-off timeout runs out and no window is open, but
/// an unfreeze from outside arms no new timeout, so it would stay awake.
/// Waydroid's own `install` and `remove` freeze again too
/// (app_manager.py:35-36,57-58). Not if an app was opened meanwhile: when a
/// `LaunchApp` overlapped the change, or a window is open (or their number is
/// unknown).
async fn sleep_again(
    host: &dyn Host,
    shared: &Shared,
    launches: u64,
    env: &[(String, String)],
    t: &Timing,
) {
    let launched = || shared.launches() != launches;
    if launched() {
        debug!("an app was launched meanwhile: leaving Android awake");
        return;
    }
    if host.status().await.state != State::Running {
        // Suspended on its own, or gone.
        return;
    }
    match window_count(host, env, t).await {
        Some(0) => {}
        Some(n) => {
            debug!("{n} app windows open: leaving Android awake");
            return;
        }
        None => {
            debug!("the number of app windows is unknown: leaving Android awake");
            return;
        }
    }
    if launched() {
        return;
    }
    if let Err(e) = host.freeze().await {
        warn!("could not freeze the container again: {e}");
    }
}

/// The number of app windows (`OPEN_WINDOWS`), or `None` if it can't be read
/// or isn't a number. Only while `running`: `prop get` thaws a frozen
/// container (prop.py:6-22).
async fn window_count(host: &dyn Host, env: &[(String, String)], t: &Timing) -> Option<u32> {
    let out = match host.cli(&["prop", "get", OPEN_WINDOWS], env, t.prop).await {
        Ok(out) => out,
        Err(e) => {
            debug!("reading {OPEN_WINDOWS}: {e}");
            return None;
        }
    };
    let value = out.data.first().map(|l| l.trim()).unwrap_or_default();
    let count = value.parse().ok();
    if count.is_none() {
        debug!("{OPEN_WINDOWS} is {value:?}");
    }
    count
}

/// The package name from the APK's manifest, read off the async runtime.
async fn read_package(path: &Path) -> std::result::Result<String, String> {
    let owned = path.to_owned();
    let package = tokio::task::spawn_blocking(move || apk::package_name(&owned))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    if !valid_package_name(&package) {
        return Err(format!(
            "its manifest declares an invalid package name {package:?}"
        ));
    }
    Ok(package)
}

/// Which version of a file this is: its inode and mtime. GLib replaces an
/// entry by renaming a new file over it (a new inode), and a write in place
/// changes the mtime. Comparing the mtime with the clock instead would miss a
/// rewrite within one tick: file times come from the kernel's coarse clock,
/// which can lag `SystemTime::now()`.
fn file_version(path: &Path) -> Option<(u64, SystemTime)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.ino(), meta.modified().ok()?))
}

/// Waydroid drops `installApp`'s result (app_manager.py:28-30), so look for
/// evidence that Android installed the package (integration doc §6.13):
/// * a launcher app's `.desktop` file changed since just before the install
///   (`entry`: its path and the version it had then). The session rewrites
///   it on PACKAGE_ADDED/UPDATED (user_manager.py:154-162);
/// * a package that wasn't installed before is in `app list`. That is only
///   asked while `running`: never thaw Android just to read state.
///
/// A reinstall of a package without a launcher entry leaves no evidence.
///
/// Changes that touch no launcher entry ask for `AppsChanged` themselves.
async fn confirm_install(
    host: &dyn Host,
    env: &[(String, String)],
    package: &str,
    before: Option<&AppInfo>,
    entry: Option<(PathBuf, Option<(u64, SystemTime)>)>,
    t: &Timing,
) -> Result<()> {
    if before.is_some_and(|a| !a.launchable) {
        warn!("{package} was already installed and has no launcher entry: cannot confirm the reinstall");
        // Its name or categories may have changed.
        host.apps_changed();
        return Ok(());
    }
    let deadline = Instant::now() + t.confirm;
    loop {
        if let Some((path, old)) = &entry {
            if file_version(path).is_some_and(|v| Some(v) != *old) {
                return Ok(());
            }
        }
        let now = host.status().await;
        if !now.state.is_up() {
            return Err(not_running(&now));
        }
        if before.is_none() && now.state == State::Running {
            match list(host, env, t).await {
                Ok(apps) => {
                    if let Some(app) = apps.iter().find(|a| a.package == package) {
                        // A launcher app's entry is on its way, and the watcher will see it.
                        if !app.launchable {
                            host.apps_changed();
                        }
                        return Ok(());
                    }
                }
                Err(e @ Error::NotRunning(_)) => return Err(e),
                Err(e) => debug!("confirming the install of {package}: {e}"),
            }
        }
        if Instant::now() >= deadline {
            let secs = t.confirm.as_secs();
            return Err(Error::Failed(if before.is_some() {
                format!(
                    "no sign that Android updated {package} within {secs}s (its launcher entry \
                     was not rewritten). Android refuses updates signed with a different key, \
                     and downgrades"
                )
            } else if now.state == State::Frozen {
                format!(
                    "could not confirm the install of {package}: Android suspended before it \
                     showed up in the app list. It may be installed all the same"
                )
            } else {
                format!(
                    "Android did not install {package}: it is not in the app list {secs}s after \
                     `waydroid app install` finished. Android rejects APKs that are unsigned or \
                     don't support this device (ABI, SDK version), and Google Play Protect may \
                     block apps from unverified developers; see `sudo waydroid logcat`"
                )
            }));
        }
        sleep(t.confirm_poll).await;
    }
}

/// Android's App info page for a package (`package:<pkg>`).
const APP_INFO: &str = "android.settings.APPLICATION_DETAILS_SETTINGS";

/// Android's own uninstall dialog for a package (`package:<pkg>`).
const DELETE: &str = "android.intent.action.DELETE";

/// While the dialog can't be seen at all, ask `app list` only every this many
/// looks: each one is a CLI call.
const BLIND_LIST_EVERY: u32 = 10;

/// `RemoveApp`. Waydroid's `removeApp` fails on Android 12+ images (§3), so
/// Android's own uninstall dialog asks the user, inside the open app window
/// or, with none open, over the app's App info page: alone it would sit over
/// the launcher, and Waydroid never shows that (integration doc §6.15).
/// Returns once the user has answered.
pub async fn remove(host: &dyn Host, shared: &Shared, package: &str, t: &Timing) -> Result<()> {
    check_package_name(package)?;
    // One dialog at a time, and installs wait for the answer too.
    let _turn = shared.queue.lock().await;
    let launches = shared.launches();
    let prep = prepare(host, t).await?;
    let env = super::cli_env(&prep.st);
    let res = remove_on(host, &prep.st, &env, package, t).await;
    if prep.woke {
        sleep_again(host, shared, launches, &env, t).await;
    }
    res?;
    info!("removed {package}");
    Ok(())
}

/// The rest of `RemoveApp`, on a prepared Android.
async fn remove_on(
    host: &dyn Host,
    st: &Status,
    env: &[(String, String)],
    package: &str,
    t: &Timing,
) -> Result<()> {
    if !list(host, env, t)
        .await?
        .iter()
        .any(|a| a.package == package)
    {
        return Err(Error::InvalidArgument(format!(
            "{package} is not installed"
        )));
    }
    let removal = Removal {
        host,
        env,
        package,
        entry: desktop_file(st, package).filter(|p| p.is_file()),
        t,
    };
    // Android's package manager itself, where the daemon's adb reaches it:
    // no dialog, and its answer says what happened. The client has asked
    // the user (api.md, `RemoveApp`).
    if let Some(said) = host.adb_uninstall(package).await {
        if !said.contains("Success") {
            return Err(Error::Failed(format!(
                "Android didn't remove {package}: {}",
                said.trim()
            )));
        }
        info!("removed {package} through adb");
        // An entry is about to go, and the watcher will see that.
        if removal.entry.is_none() {
            host.apps_changed();
        }
        return Ok(());
    }
    // `app intent` would become the session like `app launch` (§6.8).
    let mut ui_env = env.to_vec();
    ui_env.push((NO_SESSION_WAYLAND.0.into(), NO_SESSION_WAYLAND.1.into()));
    let uri = format!("package:{package}");
    // The dialog is translucent: Waydroid draws it into the window of the app
    // beneath it, and gives it none over the launcher (§6.15). With an app
    // window open, it appears in that one. Otherwise App info gives it a
    // window, but not over an open app: once App info closed, its window
    // would stay behind, showing its last frame.
    if window_count(host, env, t).await.is_some_and(|n| n > 0) {
        info!("asking the user to remove {package}, in the open app window");
    } else {
        info!("asking the user to remove {package}, over its App info page");
        host.cli(&["app", "intent", APP_INFO, &uri], &ui_env, t.launch)
            .await?;
        // Settings may start App info once more for its two-pane layout. Over
        // the dialog, that would close it (it is `noHistory`).
        sleep(t.settle).await;
    }
    host.cli(&["app", "intent", DELETE, &uri], &ui_env, t.launch)
        .await?;
    removal.answer().await
}

/// What a look for a removal found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Removed,
    Present,
    /// No launcher entry, and the list wasn't asked.
    Unknown,
}

/// A removal waiting for the user's answer in Android's uninstall dialog.
struct Removal<'a> {
    host: &'a dyn Host,
    env: &'a [(String, String)],
    package: &'a str,
    /// The app's launcher entry, if it has one.
    entry: Option<PathBuf>,
    t: &'a Timing,
}

impl Removal<'_> {
    /// Look for evidence of the removal (integration doc §6.13): a launcher
    /// app's entry is gone (the session deletes it on PACKAGE_REMOVED,
    /// user_manager.py:158-159), or, with `ask`, the package left `app list`.
    /// That is only asked while `running`: never thaw Android to read state.
    async fn look(&self, ask: bool) -> Result<Found> {
        let entry_kept = self.entry.as_deref().map(Path::exists);
        if entry_kept == Some(false) {
            return Ok(Found::Removed);
        }
        let now = self.host.status().await;
        if !now.state.is_up() {
            return Err(not_running(&now));
        }
        if ask && now.state == State::Running {
            match list(self.host, self.env, self.t).await {
                Ok(apps) if apps.iter().any(|a| a.package == self.package) => {
                    return Ok(Found::Present)
                }
                Ok(_) => {
                    // An entry, if any, is about to go, and the watcher will see that.
                    if self.entry.is_none() {
                        self.host.apps_changed();
                    }
                    return Ok(Found::Removed);
                }
                Err(e @ Error::NotRunning(_)) => return Err(e),
                Err(e) => debug!("looking for the removal of {}: {e}", self.package),
            }
        }
        Ok(if entry_kept.is_some() {
            Found::Present
        } else {
            Found::Unknown
        })
    }

    /// Wait for the user's answer, seeing the dialog through its process
    /// (`Host::uninstall_dialog`, §6.15):
    /// 1. it comes up (within `t.dialog`);
    /// 2. the user answers (within `t.answer` of the request; after a
    ///    `Timeout` the dialog stays up, and a later OK still removes the app);
    /// 3. OK removes the package within a moment (`t.grace`), Cancel never.
    ///
    /// If no installer process can be seen at all, only the removal ends the
    /// wait, so a Cancel ends in `Timeout`.
    async fn answer(&self) -> Result<()> {
        let t = self.t;
        let package = self.package;
        let start = Instant::now();

        let mut seen = false;
        let mut blind = false;
        loop {
            if self.look(false).await? == Found::Removed {
                return Ok(());
            }
            match self.host.uninstall_dialog() {
                Dialog::Up => break,
                Dialog::Down => seen = true,
                Dialog::Unseen => {}
            }
            if start.elapsed() >= t.dialog {
                if seen {
                    if self.look(true).await? == Found::Removed {
                        return Ok(());
                    }
                    return Err(Error::Failed(format!(
                        "Android did not show its uninstall dialog for {package}"
                    )));
                }
                warn!(
                    "no package installer process in /proc: waiting for the removal of \
                     {package} without seeing the dialog"
                );
                blind = true;
                break;
            }
            sleep(t.dialog_poll).await;
        }

        let mut looks = 0u32;
        loop {
            let up = self.host.uninstall_dialog() == Dialog::Up;
            // It may still show up.
            blind &= !up;
            if !blind && !up {
                break;
            }
            if self.look(blind && looks % BLIND_LIST_EVERY == 0).await? == Found::Removed {
                return Ok(());
            }
            if start.elapsed() >= t.answer {
                let secs = t.answer.as_secs();
                return Err(Error::Timeout(if blind {
                    format!(
                        "{package} is still installed after {secs}s. Android's uninstall dialog \
                         can't be seen from here (no package installer process in /proc), so \
                         this may also mean that it was cancelled"
                    )
                } else {
                    format!(
                        "no answer in Android's uninstall dialog for {package} within {secs}s; \
                         it is still open"
                    )
                }));
            }
            looks += 1;
            sleep(t.dialog_poll).await;
        }

        let closed = Instant::now();
        loop {
            let found = self.look(true).await?;
            if found == Found::Removed {
                return Ok(());
            }
            if closed.elapsed() >= t.grace {
                return Err(if found == Found::Present {
                    Error::Cancelled(format!(
                        "the uninstall dialog was closed and {package} is still installed"
                    ))
                } else {
                    Error::Failed(format!(
                        "could not confirm the removal of {package}: Android suspended before it \
                         left the app list. It may be gone all the same"
                    ))
                });
            }
            sleep(t.confirm_poll).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Mutex;

    pub const TIMING: Timing = Timing {
        ready: Duration::from_millis(50),
        boot_settle: Duration::from_millis(60),
        list: Duration::from_secs(1),
        launch: Duration::from_secs(1),
        install: Duration::from_secs(1),
        bundle: Duration::from_secs(1),
        push: Duration::from_secs(1),
        confirm: Duration::from_millis(50),
        confirm_poll: Duration::from_millis(5),
        settle: Duration::ZERO,
        dialog: Duration::from_millis(50),
        answer: Duration::from_millis(200),
        grace: Duration::from_millis(30),
        dialog_poll: Duration::from_millis(2),
        prop: Duration::from_secs(1),
    };

    /// What Android does with `waydroid app install`.
    #[derive(Debug, Clone, Copy)]
    pub enum Android {
        Installs {
            launcher: bool,
        },
        /// Installs a launcher app, but the session hasn't written its entry yet.
        ListsBeforeEntry,
        /// Rejects the APK silently, as Waydroid reports nothing.
        Rejects,
        /// The CLI itself reports an error.
        CliFails,
        /// The CLI call times out.
        CliTimesOut,
    }

    /// What happens to an app in several files, over adb.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum OverAdb {
        Installs,
        /// Android's package manager refuses the APKs.
        Refuses,
        /// `adb install-multiple` times out.
        TimesOut,
        /// The APKs go in, the expansion files don't.
        PushFails,
        /// The channel can't be opened: Android doesn't take the key.
        NoChannel,
    }

    /// What the user does in Android's uninstall dialog.
    #[derive(Debug, Clone, Copy)]
    pub enum User {
        /// Presses OK this long after the dialog was asked for. Android
        /// removes the package `Fake::removal_lag` later.
        Confirms(Duration),
        /// Presses Cancel this long after.
        Cancels(Duration),
        /// Never answers.
        Ignores,
    }

    /// How the uninstall dialog's process looks in `/proc`.
    #[derive(Debug, Clone, Copy)]
    pub enum DialogView {
        /// In the foreground while the dialog is up.
        Shows,
        /// Running, but never in the foreground.
        NeverShows,
        /// Not visible at all (`hidepid`).
        Hidden,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub enum Call {
        Unfreeze,
        Freeze,
        WaitReady,
        Cli(Vec<String>, Vec<(String, String)>),
    }

    impl Call {
        pub fn args(&self) -> Option<Vec<&str>> {
            match self {
                Call::Cli(args, _) => Some(args.iter().map(String::as_str).collect()),
                _ => None,
            }
        }
    }

    /// A scripted backend: a status, an app list, and a log of every call.
    pub struct Fake {
        pub st: Mutex<Status>,
        pub session_owned: AtomicBool,
        /// `wait_ready` makes Android ready (otherwise it times out).
        pub boots: AtomicBool,
        /// How long ago Android booted, as the daemon saw it.
        pub since_boot: Mutex<Option<Duration>>,
        pub apps: Mutex<Vec<AppInfo>>,
        pub calls: Mutex<Vec<Call>>,
        /// Keeps the session's XDG_DATA_HOME alive for the test.
        pub xdg: tempfile::TempDir,
        pub android: Mutex<Android>,
        pub user: Mutex<User>,
        pub dialog_view: Mutex<DialogView>,
        /// How long Android takes to remove a package after OK.
        pub removal_lag: Duration,
        /// What `pm uninstall` over adb does: nothing reaches it (`None`),
        /// it removes the package, or it refuses.
        pub adb: Mutex<Option<bool>>,
        /// The package of an uninstall dialog that is up, and when it was asked for.
        pub asked: Mutex<Option<(String, Instant)>>,
        /// When the user last answered the dialog.
        pub answered_at: Mutex<Option<Instant>>,
        /// A package Android takes out of the list (and its entry) at that time.
        pub pending_removal: Mutex<Option<(String, Instant)>>,
        /// When `app list` was called.
        pub lists_at: Mutex<Vec<Instant>>,
        /// How long `app install` takes.
        pub change_delay: Duration,
        /// How long `app launch` takes.
        pub launch_delay: Duration,
        /// Start and end of each `app install` call, and of each uninstall
        /// dialog (asked for, answered).
        pub change_spans: Mutex<Vec<(Instant, Instant)>>,
        /// Android auto-suspends right after an install or an answer.
        pub freeze_after_change: AtomicBool,
        /// The session's rewrite of an entry gets an mtime this far in the
        /// past, like a coarse kernel clock lagging the wall clock.
        pub entry_clock_lag: Duration,
        /// `apps_changed` calls.
        pub signal_requests: AtomicUsize,
        /// What `prop get waydroid.open_windows` prints (`None`: the call fails).
        pub open_windows: Mutex<Option<String>>,
        /// The package whose App info page is open.
        pub app_info: Mutex<Option<String>>,
        /// `ContainerManager.Freeze` fails.
        pub freeze_fails: AtomicBool,
        /// Whether this machine has adb, for apps in several files.
        pub has_adb: AtomicBool,
        pub over_adb: Mutex<OverAdb>,
        /// Android's ABIs as adb reads them (`None`: it can't).
        pub abis: Mutex<Option<Vec<String>>>,
        /// Every `adb install-multiple`: what each file was, its package
        /// and split, read while it ran.
        pub bundle_installs: Mutex<Vec<Vec<ApkIdentity>>>,
        /// Every `adb push`: where to, and what.
        pub pushes: Mutex<Vec<(String, Vec<u8>)>>,
    }

    /// An APK's package, and its split unless it is a base.
    pub type ApkIdentity = (String, Option<String>);

    /// The fake's adb channel.
    struct FakeAdb<'a>(&'a Fake);

    #[async_trait]
    impl Adb for FakeAdb<'_> {
        async fn abis(&self) -> Result<Vec<String>> {
            (self.0.abis.lock().unwrap().clone())
                .ok_or_else(|| Error::Failed("adb: getprop said nothing".into()))
        }

        async fn install(&self, apks: &[&Path], _limit: Duration) -> Result<String> {
            let fake = self.0;
            let start = Instant::now();
            let files: Vec<_> = apks
                .iter()
                .map(|apk| apk::identity(apk).expect("an unpacked APK"))
                .collect();
            let package = files[0].0.clone();
            fake.bundle_installs.lock().unwrap().push(files);
            sleep(fake.change_delay).await;
            let over_adb = *fake.over_adb.lock().unwrap();
            match over_adb {
                OverAdb::Refuses => {
                    return Err(Error::Failed(
                        "adb: Failure [INSTALL_FAILED_NO_MATCHING_ABIS]".into(),
                    ))
                }
                OverAdb::TimesOut => {
                    return Err(Error::Timeout("adb took longer than 600 s".into()))
                }
                _ => {}
            }
            if !fake.is_installed(&package) {
                fake.add_app(&package, true);
            }
            fake.write_desktop(&package);
            fake.changed(start);
            Ok("Success\n".into())
        }

        async fn push(&self, file: &Path, to: &str, _limit: Duration) -> Result<()> {
            if *self.0.over_adb.lock().unwrap() == OverAdb::PushFails {
                return Err(Error::Failed("adb: remote Permission denied".into()));
            }
            let content = std::fs::read(file).expect("an unpacked file");
            self.0.pushes.lock().unwrap().push((to.to_owned(), content));
            Ok(())
        }
    }

    fn set_mtime(path: &Path, mtime: SystemTime) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
    }

    impl Fake {
        pub fn new(state: State, ready: bool) -> Self {
            let xdg = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(xdg.path().join("applications")).unwrap();
            let mut st = Status {
                state,
                ready,
                ..Default::default()
            };
            st.details
                .insert("xdg_data_home".into(), xdg.path().display().to_string());
            Fake {
                st: Mutex::new(st),
                session_owned: AtomicBool::new(true),
                boots: AtomicBool::new(false),
                since_boot: Mutex::new(None),
                apps: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                xdg,
                android: Mutex::new(Android::Installs { launcher: true }),
                user: Mutex::new(User::Confirms(Duration::from_millis(5))),
                dialog_view: Mutex::new(DialogView::Shows),
                removal_lag: Duration::ZERO,
                adb: Mutex::new(None),
                asked: Mutex::new(None),
                answered_at: Mutex::new(None),
                pending_removal: Mutex::new(None),
                lists_at: Mutex::new(Vec::new()),
                change_delay: Duration::ZERO,
                launch_delay: Duration::ZERO,
                change_spans: Mutex::new(Vec::new()),
                freeze_after_change: AtomicBool::new(false),
                entry_clock_lag: Duration::ZERO,
                signal_requests: AtomicUsize::new(0),
                open_windows: Mutex::new(Some("0".into())),
                app_info: Mutex::new(None),
                freeze_fails: AtomicBool::new(false),
                has_adb: AtomicBool::new(true),
                over_adb: Mutex::new(OverAdb::Installs),
                abis: Mutex::new(Some(vec!["x86_64".into(), "x86".into()])),
                bundle_installs: Mutex::new(Vec::new()),
                pushes: Mutex::new(Vec::new()),
            }
        }

        /// Where an app's archive is unpacked while it is installed.
        pub fn unpacked(&self) -> PathBuf {
            self.xdg.path().join("bundles").join("unpacked")
        }

        /// The number of app windows, if `open_windows` holds one.
        pub fn windows(&self) -> Option<u32> {
            self.open_windows.lock().unwrap().as_deref()?.parse().ok()
        }

        pub fn set_windows(&self, n: u32) {
            *self.open_windows.lock().unwrap() = Some(n.to_string());
        }

        pub fn state(&self) -> State {
            self.st.lock().unwrap().state
        }

        pub fn froze(&self) -> bool {
            self.calls().contains(&Call::Freeze)
        }

        pub fn signal_requests(&self) -> usize {
            self.signal_requests.load(Ordering::SeqCst)
        }

        fn is_installed(&self, package: &str) -> bool {
            self.apps
                .lock()
                .unwrap()
                .iter()
                .any(|a| a.package == package)
        }

        /// Android's side of a removal: the package and its launcher entry go,
        /// and its App info page closes itself. App info's window closes only
        /// if it was the only one: then the launcher comes up beneath, and
        /// Waydroid closes every window. Otherwise it stays behind (§6.15).
        fn drop_app(&self, package: &str) {
            self.apps.lock().unwrap().retain(|a| a.package != package);
            let _ = std::fs::remove_file(self.desktop_path(package));
            let mut app_info = self.app_info.lock().unwrap();
            if app_info.as_deref() == Some(package) {
                *app_info = None;
                if self.windows() == Some(1) {
                    self.set_windows(0);
                }
            }
        }

        /// The scripted user answers the dialog once their time came, and
        /// Android acts on it.
        fn tick(&self) {
            let mut asked = self.asked.lock().unwrap();
            if let Some((package, at)) = asked.clone() {
                let user = *self.user.lock().unwrap();
                if let User::Confirms(after) | User::Cancels(after) = user {
                    if Instant::now() >= at + after {
                        *asked = None;
                        *self.answered_at.lock().unwrap() = Some(Instant::now());
                        if let User::Confirms(_) = user {
                            *self.pending_removal.lock().unwrap() =
                                Some((package, Instant::now() + self.removal_lag));
                        }
                        self.changed(at);
                    }
                }
            }
            drop(asked);
            self.finish_pending_removal();
        }

        /// Android is done with a removal once its time came.
        fn finish_pending_removal(&self) {
            let mut pending = self.pending_removal.lock().unwrap();
            if let Some((package, at)) = pending.take() {
                if Instant::now() >= at {
                    self.drop_app(&package);
                } else {
                    *pending = Some((package, at));
                }
            }
        }

        /// The end of an `app install`, or the answer to a dialog.
        fn changed(&self, start: Instant) {
            if self.freeze_after_change.load(Ordering::SeqCst) {
                self.st.lock().unwrap().state = State::Frozen;
            }
            self.change_spans
                .lock()
                .unwrap()
                .push((start, Instant::now()));
        }

        pub fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }

        pub fn cli_calls(&self) -> Vec<Vec<String>> {
            self.calls()
                .into_iter()
                .filter_map(|c| match c {
                    Call::Cli(args, _) => Some(args),
                    _ => None,
                })
                .collect()
        }

        pub fn add_app(&self, package: &str, launcher: bool) {
            self.apps.lock().unwrap().push(AppInfo {
                package: package.into(),
                name: package.into(),
                launchable: launcher,
                ..Default::default()
            });
        }

        pub fn desktop_path(&self, package: &str) -> PathBuf {
            self.xdg
                .path()
                .join("applications")
                .join(format!("waydroid.{package}.desktop"))
        }

        /// What the session does for a launcher app.
        pub fn write_desktop(&self, package: &str) {
            std::fs::write(self.desktop_path(package), "[Desktop Entry]\n").unwrap();
        }

        fn app_list(&self) -> CliOutput {
            self.tick();
            self.lists_at.lock().unwrap().push(Instant::now());
            let mut data = Vec::new();
            for a in self.apps.lock().unwrap().iter() {
                data.push(format!("Name: {}", a.name));
                data.push(format!("packageName: {}", a.package));
                data.push("categories:".into());
                if a.launchable {
                    data.push("\tandroid.intent.category.LAUNCHER".into());
                }
            }
            CliOutput {
                logs: Vec::new(),
                data,
            }
        }

        pub async fn run_cli(&self, args: &[&str]) -> Result<CliOutput> {
            match args {
                ["app", "list"] => Ok(self.app_list()),
                ["app", "launch", _] => {
                    sleep(self.launch_delay).await;
                    Ok(CliOutput::default())
                }
                ["app", "install", path] => self.install(path).await,
                ["app", "intent", APP_INFO, uri] => {
                    // In a window of its own (§6.15).
                    let package = uri.strip_prefix("package:").expect("a package URI");
                    *self.app_info.lock().unwrap() = Some(package.to_owned());
                    if let Some(n) = self.windows() {
                        self.set_windows(n + 1);
                    }
                    Ok(CliOutput::default())
                }
                ["app", "intent", DELETE, uri] => {
                    let package = uri.strip_prefix("package:").expect("a package URI");
                    *self.asked.lock().unwrap() = Some((package.to_owned(), Instant::now()));
                    Ok(CliOutput::default())
                }
                ["prop", "get", OPEN_WINDOWS] => match self.open_windows.lock().unwrap().clone() {
                    Some(value) => Ok(CliOutput {
                        logs: Vec::new(),
                        data: vec![value],
                    }),
                    None => Err(Error::Timeout("prop get timed out".into())),
                },
                other => panic!("unexpected CLI call {other:?}"),
            }
        }

        /// Android's side of `app install`: it reads the staged APK (so the path
        /// must arrive intact) and maybe installs it, like the session updating
        /// the launcher entry.
        async fn install(&self, path: &str) -> Result<CliOutput> {
            let start = Instant::now();
            let package = apk::package_name(Path::new(path)).expect("a readable APK");
            sleep(self.change_delay).await;
            let android = *self.android.lock().unwrap();
            match android {
                Android::Installs { launcher } => {
                    if !self.is_installed(&package) {
                        self.add_app(&package, launcher);
                    }
                    if launcher {
                        self.write_desktop(&package);
                        if !self.entry_clock_lag.is_zero() {
                            set_mtime(
                                &self.desktop_path(&package),
                                SystemTime::now() - self.entry_clock_lag,
                            );
                        }
                    }
                }
                Android::ListsBeforeEntry => {
                    if !self.is_installed(&package) {
                        self.add_app(&package, true);
                    }
                }
                Android::Rejects => {}
                Android::CliFails => return Err(Error::Failed("Failed with code: -1".into())),
                Android::CliTimesOut => {
                    return Err(Error::Timeout(
                        "`waydroid app install` timed out after 180s".into(),
                    ))
                }
            }
            self.changed(start);
            Ok(CliOutput::default())
        }
    }

    #[async_trait]
    impl Host for Fake {
        async fn status(&self) -> Status {
            self.tick();
            self.st.lock().unwrap().clone()
        }

        async fn wait_ready(&self, limit: Duration) -> Result<Status> {
            self.calls.lock().unwrap().push(Call::WaitReady);
            if self.boots.load(Ordering::SeqCst) {
                let mut st = self.st.lock().unwrap();
                st.ready = true;
                return Ok(st.clone());
            }
            tokio::time::sleep(limit).await;
            Err(Error::Timeout("not ready".into()))
        }

        fn since_boot(&self) -> Option<Duration> {
            *self.since_boot.lock().unwrap()
        }

        async fn unfreeze(&self) -> Result<()> {
            self.calls.lock().unwrap().push(Call::Unfreeze);
            let mut st = self.st.lock().unwrap();
            if st.state == State::Frozen {
                st.state = State::Running;
            }
            Ok(())
        }

        async fn freeze(&self) -> Result<()> {
            self.calls.lock().unwrap().push(Call::Freeze);
            if self.freeze_fails.load(Ordering::SeqCst) {
                return Err(Error::Failed("ContainerManager.Freeze: no".into()));
            }
            let mut st = self.st.lock().unwrap();
            if st.state == State::Running {
                st.state = State::Frozen;
            }
            Ok(())
        }

        async fn session_owned(&self) -> bool {
            self.session_owned.load(Ordering::SeqCst)
        }

        async fn cli(
            &self,
            args: &[&str],
            env: &[(String, String)],
            _timeout: Duration,
        ) -> Result<CliOutput> {
            self.calls.lock().unwrap().push(Call::Cli(
                args.iter().map(|s| s.to_string()).collect(),
                env.to_vec(),
            ));
            self.run_cli(args).await
        }

        fn apps_changed(&self) {
            self.signal_requests.fetch_add(1, Ordering::SeqCst);
        }

        fn uninstall_dialog(&self) -> Dialog {
            self.tick();
            match *self.dialog_view.lock().unwrap() {
                DialogView::Hidden => Dialog::Unseen,
                DialogView::NeverShows => Dialog::Down,
                DialogView::Shows if self.asked.lock().unwrap().is_some() => Dialog::Up,
                DialogView::Shows if self.answered_at.lock().unwrap().is_some() => Dialog::Down,
                DialogView::Shows => Dialog::Unseen,
            }
        }

        async fn adb_uninstall(&self, package: &str) -> Option<String> {
            let removes = (*self.adb.lock().unwrap())?;
            Some(if removes {
                self.drop_app(package);
                "Success\n".to_owned()
            } else {
                "Failure [DELETE_FAILED_INTERNAL_ERROR]\n".to_owned()
            })
        }

        fn bundle_scratch(&self) -> Result<PathBuf> {
            if !self.has_adb.load(Ordering::SeqCst) {
                return Err(Error::Unavailable("it needs adb".into()));
            }
            Ok(self.xdg.path().join("bundles"))
        }

        async fn adb(&self) -> Result<Box<dyn Adb + '_>> {
            if *self.over_adb.lock().unwrap() == OverAdb::NoChannel {
                return Err(Error::Unavailable(
                    "Android didn't accept zx-player's adb key".into(),
                ));
            }
            // As the real channel: only into an Android that is awake.
            assert_eq!(self.state(), State::Running);
            Ok(Box::new(FakeAdb(self)))
        }
    }

    const PKG: &str = "org.example.app";

    #[tokio::test]
    async fn launch_while_down_fails_without_touching_waydroid() {
        for state in [
            State::Stopped,
            State::Starting,
            State::Stopping,
            State::Unavailable,
            State::Uninitialized,
        ] {
            let fake = Fake::new(state, false);
            fake.add_app(PKG, true);
            let err = launch(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::NotRunning(_)), "{state:?}: {err:?}");
            assert!(fake.calls().is_empty(), "{state:?}: {:?}", fake.calls());
        }
    }

    #[tokio::test]
    async fn launch_while_frozen_unfreezes_first() {
        let fake = Fake::new(State::Frozen, true);
        fake.write_desktop(PKG);
        launch(&fake, &shared(), PKG, &TIMING).await.unwrap();
        let calls = fake.calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert_eq!(calls[0], Call::Unfreeze);
        assert_eq!(calls[1].args().unwrap(), ["app", "launch", PKG]);
    }

    #[tokio::test]
    async fn launch_waits_for_ready() {
        let fake = Fake::new(State::Running, false);
        fake.write_desktop(PKG);
        fake.boots.store(true, Ordering::SeqCst);
        launch(&fake, &shared(), PKG, &TIMING).await.unwrap();
        let calls = fake.calls();
        assert_eq!(calls[0], Call::WaitReady);
        assert_eq!(calls[1].args().unwrap(), ["app", "launch", PKG]);

        let never = Fake::new(State::Running, false);
        never.write_desktop(PKG);
        let err = launch(&never, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(matches!(err, Error::Timeout(_)), "{err:?}");
        assert!(never.cli_calls().is_empty());
    }

    #[tokio::test]
    async fn launch_gives_android_a_moment_after_its_boot() {
        // Long up, or not seen booting: at once.
        for since in [None, Some(Duration::from_secs(5))] {
            let fake = Fake::new(State::Running, true);
            fake.write_desktop(PKG);
            *fake.since_boot.lock().unwrap() = since;
            let start = Instant::now();
            launch(&fake, &shared(), PKG, &TIMING).await.unwrap();
            assert!(start.elapsed() < TIMING.boot_settle, "{since:?}");
        }

        // Booted just now, or while the launch waited for it.
        let fresh = Fake::new(State::Running, true);
        fresh.write_desktop(PKG);
        *fresh.since_boot.lock().unwrap() = Some(Duration::from_millis(10));
        let start = Instant::now();
        launch(&fresh, &shared(), PKG, &TIMING).await.unwrap();
        assert!(start.elapsed() >= TIMING.boot_settle - Duration::from_millis(10));
        assert_eq!(fresh.cli_calls().len(), 1);

        let booting = Fake::new(State::Running, false);
        booting.write_desktop(PKG);
        booting.boots.store(true, Ordering::SeqCst);
        let start = Instant::now();
        launch(&booting, &shared(), PKG, &TIMING).await.unwrap();
        assert!(start.elapsed() >= TIMING.boot_settle);
    }

    #[tokio::test]
    async fn launch_needs_the_session_process() {
        for state in [State::Running, State::Frozen] {
            let fake = Fake::new(state, true);
            fake.write_desktop(PKG);
            fake.session_owned.store(false, Ordering::SeqCst);
            let err = launch(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::NotRunning(_)), "{err:?}");
            assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        }
    }

    #[tokio::test]
    async fn launch_runs_with_the_session_env_and_no_wayland() {
        let fake = Fake::new(State::Running, true);
        fake.write_desktop(PKG);
        launch(&fake, &shared(), PKG, &TIMING).await.unwrap();
        let Call::Cli(_, env) = &fake.calls()[0] else {
            panic!("expected a CLI call");
        };
        let xdg = fake.xdg.path().display().to_string();
        assert!(env.contains(&("XDG_DATA_HOME".into(), xdg)), "{env:?}");
        assert!(
            env.contains(&(NO_SESSION_WAYLAND.0.into(), NO_SESSION_WAYLAND.1.into())),
            "{env:?}"
        );
        assert!(!Path::new(NO_SESSION_WAYLAND.1).exists());
    }

    #[tokio::test]
    async fn launch_checks_that_the_package_is_installed() {
        // No .desktop file and not in the list: nothing is launched.
        let fake = Fake::new(State::Running, true);
        let err = launch(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)), "{err:?}");
        assert_eq!(fake.cli_calls(), [["app", "list"]]);

        // Installed without a launcher entry: found through the list.
        let fake = Fake::new(State::Running, true);
        fake.add_app(PKG, false);
        launch(&fake, &shared(), PKG, &TIMING).await.unwrap();
        assert_eq!(
            fake.cli_calls(),
            [vec!["app", "list"], vec!["app", "launch", PKG]]
        );
    }

    #[tokio::test]
    async fn rejects_bad_package_names_before_anything_else() {
        for bad in [
            "", "-h", "--help", "a b", "../x", "1abc", "a..b", "a.", ".a", "a/b", "ä.b",
        ] {
            let fake = Fake::new(State::Running, true);
            let err = launch(&fake, &shared(), bad, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::InvalidArgument(_)), "{bad:?}: {err:?}");
            assert!(fake.calls().is_empty());
        }
        for good in ["android", "com.example.app", "org.Foo_bar.x2", "a.b_"] {
            assert!(valid_package_name(good), "{good}");
        }
        assert!(!valid_package_name(&"a".repeat(256)));
    }

    // InstallApk.

    fn shared() -> Shared {
        Shared::default()
    }

    /// An APK for `package` at `dir/name`.
    fn write_apk(dir: &Path, name: &str, package: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, apk::testutil::apk(package)).unwrap();
        path
    }

    fn install_calls(fake: &Fake) -> Vec<Vec<String>> {
        fake.cli_calls()
            .into_iter()
            .filter(|a| a[1] == "install")
            .collect()
    }

    #[tokio::test]
    async fn install_passes_the_path_intact_with_the_session_env() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "my apps/My App (1).apk", PKG);
        let fake = Fake::new(State::Running, true);
        assert_eq!(install(&fake, &shared(), &apk, &TIMING).await.unwrap(), PKG);

        let call = fake
            .calls()
            .into_iter()
            .find(|c| c.args().is_some_and(|a| a[1] == "install"))
            .unwrap();
        let Call::Cli(args, env) = call else {
            unreachable!()
        };
        assert_eq!(args, ["app", "install", apk.to_str().unwrap()]);
        let xdg = fake.xdg.path().display().to_string();
        assert!(env.contains(&("XDG_DATA_HOME".into(), xdg)), "{env:?}");
        // A launcher app: its entry signals the change, so no request.
        assert_eq!(fake.signal_requests(), 0);
    }

    #[tokio::test]
    async fn concurrent_installs_take_turns() {
        let dir = tempfile::tempdir().unwrap();
        let first = write_apk(dir.path(), "a.apk", "org.example.a");
        let second = write_apk(dir.path(), "b.apk", "org.example.b");
        let mut fake = Fake::new(State::Running, true);
        fake.change_delay = Duration::from_millis(40);
        let shared = shared();

        let (a, b) = tokio::join!(
            install(&fake, &shared, &first, &TIMING),
            install(&fake, &shared, &second, &TIMING)
        );
        assert_eq!(a.unwrap(), "org.example.a");
        assert_eq!(b.unwrap(), "org.example.b");
        let mut spans = fake.change_spans.lock().unwrap().clone();
        spans.sort();
        assert_eq!(spans.len(), 2);
        assert!(
            spans[1].0 >= spans[0].1,
            "the second install started before the first one finished: {spans:?}"
        );
    }

    #[tokio::test]
    async fn install_while_down_fails_without_touching_waydroid() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        for state in [State::Stopped, State::Starting, State::Stopping] {
            let fake = Fake::new(state, false);
            let err = install(&fake, &shared(), &apk, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::NotRunning(_)), "{state:?}: {err:?}");
            assert!(fake.calls().is_empty(), "{state:?}: {:?}", fake.calls());
        }
    }

    #[tokio::test]
    async fn install_rejects_unusable_paths_up_front() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("notes.apk");
        std::fs::write(&text, "not an apk").unwrap();
        let locked = write_apk(dir.path(), "locked.apk", PKG);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root (or CAP_DAC_OVERRIDE) can read it anyway; skip that case then.
        let lock_works = std::fs::read(&locked).is_err();

        let mut cases = vec![
            PathBuf::from("relative/a.apk"),
            dir.path().join("missing.apk"),
            dir.path().to_path_buf(),
            text,
        ];
        if lock_works {
            cases.push(locked);
        }
        for path in cases {
            let fake = Fake::new(State::Running, true);
            let err = install(&fake, &shared(), &path, &TIMING).await.unwrap_err();
            assert!(
                matches!(err, Error::InvalidArgument(_)),
                "{}: {err:?}",
                path.display()
            );
            assert!(fake.calls().is_empty(), "{}", path.display());
        }
    }

    #[tokio::test]
    async fn install_while_frozen_unfreezes_first() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Frozen, true);
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        let calls = fake.calls();
        assert_eq!(calls[0], Call::Unfreeze);
        assert_eq!(calls[1].args().unwrap(), ["app", "list"]);
        assert_eq!(calls[2].args().unwrap()[..2], ["app", "install"]);
    }

    #[tokio::test]
    async fn new_package_without_launcher_is_confirmed_by_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "svc.apk", PKG);
        let fake = Fake::new(State::Running, true);
        *fake.android.lock().unwrap() = Android::Installs { launcher: false };
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        let calls = fake.cli_calls();
        assert_eq!(calls.len(), 3, "{calls:?}");
        assert_eq!(calls[2], ["app", "list"]);
        // No entry changed, so the install asks for AppsChanged itself.
        assert_eq!(fake.signal_requests(), 1);
    }

    #[tokio::test]
    async fn new_launcher_app_listed_before_its_entry_needs_no_request() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Running, true);
        *fake.android.lock().unwrap() = Android::ListsBeforeEntry;
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        assert_eq!(fake.cli_calls().len(), 3, "confirmed by the list");
        // The entry the session writes next signals the change.
        assert_eq!(fake.signal_requests(), 0);
    }

    #[tokio::test]
    async fn rejected_new_package_fails_after_the_confirm_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Running, true);
        *fake.android.lock().unwrap() = Android::Rejects;
        let err = install(&fake, &shared(), &apk, &TIMING).await.unwrap_err();
        match err {
            Error::Failed(msg) => assert!(msg.contains("did not install"), "{msg}"),
            other => panic!("expected Failed, got {other:?}"),
        }
        assert_eq!(fake.signal_requests(), 0);
    }

    #[tokio::test]
    async fn cli_errors_are_reported_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Running, true);
        *fake.android.lock().unwrap() = Android::CliFails;
        let err = install(&fake, &shared(), &apk, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains("Failed with code")),
            "{err:?}"
        );
        assert_eq!(
            fake.cli_calls().len(),
            2,
            "no confirmation after a CLI error"
        );
    }

    #[tokio::test]
    async fn an_install_that_times_out_may_still_finish() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Running, true);
        *fake.android.lock().unwrap() = Android::CliTimesOut;
        let err = install(&fake, &shared(), &apk, &TIMING).await.unwrap_err();
        // Any client may show it: no advice for one of them (zxctl).
        assert!(
            matches!(&err, Error::Timeout(m)
                if m.ends_with(&format!("Android may still finish installing {PKG}"))),
            "{err:?}"
        );
    }

    /// An installed launcher app whose .desktop file predates this install.
    fn installed_launcher_app(fake: &Fake) {
        fake.add_app(PKG, true);
        fake.write_desktop(PKG);
        set_mtime(
            &fake.desktop_path(PKG),
            SystemTime::now() - Duration::from_secs(3600),
        );
    }

    #[tokio::test]
    async fn a_rewrite_stamped_before_the_install_started_still_counts() {
        // File times come from the kernel's coarse clock, so an entry
        // rewritten right after the install started can carry an earlier mtime.
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a-v2.apk", PKG);
        let mut fake = Fake::new(State::Running, true);
        fake.entry_clock_lag = Duration::from_secs(1);
        installed_launcher_app(&fake);
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
    }

    #[tokio::test]
    async fn update_of_a_launcher_app_is_confirmed_by_its_rewritten_entry() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a-v2.apk", PKG);
        let fake = Fake::new(State::Running, true);
        installed_launcher_app(&fake);
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        // Listed once to learn it was installed, never polled afterwards.
        assert_eq!(fake.cli_calls().len(), 2);

        let fake = Fake::new(State::Running, true);
        installed_launcher_app(&fake);
        *fake.android.lock().unwrap() = Android::Rejects;
        let err = install(&fake, &shared(), &apk, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains("updated")),
            "{err:?}"
        );
    }

    #[tokio::test]
    async fn reinstall_without_launcher_entry_cannot_be_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "svc.apk", PKG);
        let fake = Fake::new(State::Running, true);
        fake.add_app(PKG, false);
        *fake.android.lock().unwrap() = Android::Rejects;
        // No evidence either way: accepted, with a warning in the log.
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        // Its listing may have changed.
        assert_eq!(fake.signal_requests(), 1);
    }

    #[tokio::test]
    async fn confirmation_never_thaws_android() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "svc.apk", PKG);
        let fake = Fake::new(State::Running, true);
        *fake.android.lock().unwrap() = Android::Installs { launcher: false };
        fake.freeze_after_change.store(true, Ordering::SeqCst);
        let err = install(&fake, &shared(), &apk, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains("suspended")),
            "{err:?}"
        );
        let calls = fake.cli_calls();
        assert_eq!(
            calls.last().unwrap()[1],
            "install",
            "listed while frozen: {calls:?}"
        );
        assert_eq!(install_calls(&fake).len(), 1);
    }

    // RemoveApp.

    // InstallApk for an app in several files.

    use crate::waydroid::bundle::testutil::{write_bundle, Part};

    const GAME: &str = "org.example.game";

    /// A game as stores hand it out: a base, native code for three
    /// processors, a screen, a language.
    fn game(dir: &Path, name: &str, more: &[(&str, &[u8])]) -> PathBuf {
        let mut parts = vec![
            Part::Split(GAME, "config.arm64_v8a"),
            Part::Base(GAME),
            Part::Split(GAME, "config.x86_64"),
            Part::Split(GAME, "config.armeabi_v7a"),
            Part::Split(GAME, "config.xxhdpi"),
            Part::Split(GAME, "config.en"),
        ];
        parts.extend(more.iter().map(|(name, content)| Part::File(name, content)));
        write_bundle(dir, name, &parts)
    }

    /// The splits of the one `adb install-multiple` that ran, after its base.
    fn installed_splits(fake: &Fake) -> Vec<String> {
        let installs = fake.bundle_installs.lock().unwrap();
        assert_eq!(installs.len(), 1, "{installs:?}");
        let files = &installs[0];
        assert_eq!(files[0], (GAME.to_owned(), None), "the base comes first");
        files[1..]
            .iter()
            .map(|(package, split)| {
                assert_eq!(package, GAME);
                split.clone().expect("a split")
            })
            .collect()
    }

    #[tokio::test]
    async fn a_base_and_its_splits_go_in_as_one_app_over_adb() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::new(State::Running, true);
        for name in ["Game.xapk", "Game.apks", "Game.apkm", "Game (1).ZIP"] {
            fake.bundle_installs.lock().unwrap().clear();
            let file = game(dir.path(), name, &[]);
            assert_eq!(
                install(&fake, &shared(), &file, &TIMING).await.unwrap(),
                GAME
            );
            // This device's native code, and every screen and language.
            assert_eq!(
                installed_splits(&fake),
                ["config.x86_64", "config.xxhdpi", "config.en"]
            );
        }
        assert!(fake.is_installed(GAME));
        // Not through Waydroid, which takes one APK.
        assert!(install_calls(&fake).is_empty());
        assert!(fake.pushes.lock().unwrap().is_empty());
        // Nothing unpacked stays.
        assert!(!fake.unpacked().exists());
        assert_eq!(fake.signal_requests(), 4);
    }

    #[tokio::test]
    async fn an_arm_app_keeps_the_abi_android_translates() {
        let dir = tempfile::tempdir().unwrap();
        let file = write_bundle(
            dir.path(),
            "arm.apks",
            &[
                Part::Base(GAME),
                Part::Split(GAME, "config.armeabi_v7a"),
                Part::Split(GAME, "config.arm64_v8a"),
            ],
        );
        let fake = Fake::new(State::Running, true);
        *fake.abis.lock().unwrap() = Some(
            ["x86_64", "x86", "arm64-v8a", "armeabi-v7a"]
                .map(String::from)
                .to_vec(),
        );
        install(&fake, &shared(), &file, &TIMING).await.unwrap();
        assert_eq!(installed_splits(&fake), ["config.arm64_v8a"]);
    }

    #[tokio::test]
    async fn every_split_goes_in_where_androids_abis_are_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(dir.path(), "Game.xapk", &[]);
        let fake = Fake::new(State::Running, true);
        *fake.abis.lock().unwrap() = None;
        install(&fake, &shared(), &file, &TIMING).await.unwrap();
        assert_eq!(installed_splits(&fake).len(), 5);
    }

    #[tokio::test]
    async fn expansion_files_follow_the_app_into_androids_obb_folder() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(
            dir.path(),
            "Game.xapk",
            &[
                ("manifest.json", b"{}"),
                (
                    "Android/obb/org.example.game/main.12.org.example.game.obb",
                    b"main data",
                ),
                (
                    "Android/obb/org.example.game/patch.12.org.example.game.obb",
                    b"patch",
                ),
                (
                    "Android/obb/org.example.other/main.1.org.example.other.obb",
                    b"not ours",
                ),
            ],
        );
        let fake = Fake::new(State::Running, true);
        assert_eq!(
            install(&fake, &shared(), &file, &TIMING).await.unwrap(),
            GAME
        );
        assert_eq!(installed_splits(&fake).len(), 3);
        assert_eq!(
            *fake.pushes.lock().unwrap(),
            [
                (
                    "/sdcard/Android/obb/org.example.game/main.12.org.example.game.obb".to_owned(),
                    b"main data".to_vec()
                ),
                (
                    "/sdcard/Android/obb/org.example.game/patch.12.org.example.game.obb".to_owned(),
                    b"patch".to_vec()
                ),
            ]
        );
        assert!(!fake.unpacked().exists());
    }

    #[tokio::test]
    async fn an_archive_with_a_member_pointing_outside_is_refused_unopened() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::new(State::Running, true);
        for name in [
            "../../evil.apk",
            "Android/obb/../../../data/evil.obb",
            "/tmp/evil",
        ] {
            let file = game(dir.path(), "Game.xapk", &[(name, b"x")]);
            let err = install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
            assert!(
                matches!(&err, Error::InvalidArgument(m) if m.contains("outside the archive")),
                "{err:?}"
            );
        }
        // Nothing was unpacked, asked or installed.
        assert!(!fake.xdg.path().join("bundles").exists());
        assert!(fake.calls().is_empty());
        assert!(fake.bundle_installs.lock().unwrap().is_empty());
        assert!(!dir.path().join("evil.apk").exists());
    }

    #[tokio::test]
    async fn without_adb_an_app_in_several_files_is_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(dir.path(), "Game.xapk", &[]);
        let fake = Fake::new(State::Running, true);
        fake.has_adb.store(false, Ordering::SeqCst);
        let err = install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Unavailable(m) if m.contains("adb")),
            "{err:?}"
        );
        assert!(!fake.xdg.path().join("bundles").exists());
        assert!(fake.calls().is_empty());
        // A plain APK still installs there.
        let apk = write_apk(dir.path(), "a.apk", PKG);
        assert_eq!(install(&fake, &shared(), &apk, &TIMING).await.unwrap(), PKG);
    }

    #[tokio::test]
    async fn a_refused_app_fails_in_androids_words_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(
            dir.path(),
            "Game.xapk",
            &[(
                "Android/obb/org.example.game/main.1.org.example.game.obb",
                b"data",
            )],
        );
        let fake = Fake::new(State::Running, true);
        *fake.over_adb.lock().unwrap() = OverAdb::Refuses;
        let err = install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains(GAME)
                && m.contains("INSTALL_FAILED_NO_MATCHING_ABIS")),
            "{err:?}"
        );
        assert!(!fake.is_installed(GAME));
        // No data for an app that isn't there, and nothing unpacked stays.
        assert!(fake.pushes.lock().unwrap().is_empty());
        assert!(!fake.unpacked().exists());
        assert_eq!(fake.signal_requests(), 0);
        // The archive itself is the user's, and stays.
        assert!(file.is_file());
    }

    #[tokio::test]
    async fn every_other_end_leaves_nothing_behind_either() {
        let dir = tempfile::tempdir().unwrap();
        let obb = "Android/obb/org.example.game/main.1.org.example.game.obb";
        let file = game(dir.path(), "Game.xapk", &[(obb, b"data")]);

        let fake = Fake::new(State::Running, true);
        *fake.over_adb.lock().unwrap() = OverAdb::TimesOut;
        let err = install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Timeout(m) if m.contains("may still finish")),
            "{err:?}"
        );
        assert!(!fake.unpacked().exists());

        let fake = Fake::new(State::Running, true);
        *fake.over_adb.lock().unwrap() = OverAdb::NoChannel;
        let err = install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
        assert!(matches!(&err, Error::Unavailable(_)), "{err:?}");
        assert!(fake.bundle_installs.lock().unwrap().is_empty());
        assert!(!fake.unpacked().exists());

        // The app without its data: said as it is.
        let fake = Fake::new(State::Running, true);
        *fake.over_adb.lock().unwrap() = OverAdb::PushFails;
        let err = install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains("is installed, but")
                && m.contains("main.1.org.example.game.obb")
                && m.contains("Permission denied")),
            "{err:?}"
        );
        assert!(fake.is_installed(GAME));
        assert_eq!(fake.signal_requests(), 1);
        assert!(!fake.unpacked().exists());

        // An archive that turns out not to be one app, once unpacked.
        let two = write_bundle(
            dir.path(),
            "two.xapk",
            &[Part::Base(GAME), Part::Base("org.example.other")],
        );
        let fake = Fake::new(State::Running, true);
        let err = install(&fake, &shared(), &two, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::InvalidArgument(m) if m.contains("more than one app")),
            "{err:?}"
        );
        assert!(fake.bundle_installs.lock().unwrap().is_empty());
        assert!(!fake.unpacked().exists());
    }

    #[tokio::test]
    async fn nothing_is_unpacked_while_android_is_down() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(dir.path(), "Game.xapk", &[]);
        let fake = Fake::new(State::Stopped, false);
        let err = install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
        assert!(matches!(err, Error::NotRunning(_)), "{err:?}");
        assert!(!fake.xdg.path().join("bundles").exists());
        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn what_a_dead_daemon_left_unpacked_goes_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(dir.path(), "Game.xapk", &[]);
        let fake = Fake::new(State::Running, true);
        std::fs::create_dir_all(fake.unpacked()).unwrap();
        std::fs::write(fake.unpacked().join("0.apk"), b"stale").unwrap();
        install(&fake, &shared(), &file, &TIMING).await.unwrap();
        assert_eq!(installed_splits(&fake).len(), 3);
        assert!(!fake.unpacked().exists());
    }

    #[tokio::test]
    async fn an_app_in_several_files_wakes_android_and_lets_it_sleep_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(dir.path(), "Game.xapk", &[]);
        let fake = Fake::new(State::Frozen, true);
        install(&fake, &shared(), &file, &TIMING).await.unwrap();
        assert_eq!(fake.calls()[0], Call::Unfreeze);
        assert!(fake.froze());
        assert_eq!(fake.state(), State::Frozen);

        // Also when Android refuses it.
        let fake = Fake::new(State::Frozen, true);
        *fake.over_adb.lock().unwrap() = OverAdb::Refuses;
        install(&fake, &shared(), &file, &TIMING).await.unwrap_err();
        assert!(fake.froze());
    }

    #[tokio::test]
    async fn an_app_in_several_files_takes_its_turn_with_other_changes() {
        let dir = tempfile::tempdir().unwrap();
        let file = game(dir.path(), "Game.xapk", &[]);
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let mut fake = Fake::new(State::Running, true);
        fake.change_delay = Duration::from_millis(30);
        let shared = shared();
        let (a, b) = tokio::join!(
            install(&fake, &shared, &apk, &TIMING),
            install(&fake, &shared, &file, &TIMING)
        );
        assert_eq!((a.unwrap().as_str(), b.unwrap().as_str()), (PKG, GAME));
        let spans = fake.change_spans.lock().unwrap();
        assert_eq!(spans.len(), 2);
        assert!(spans[0].1 <= spans[1].0, "{spans:?}");
    }

    fn lists(fake: &Fake) -> usize {
        fake.lists_at.lock().unwrap().len()
    }

    /// An installed app, with a launcher entry or without.
    fn installed(fake: &Fake, launcher: bool) {
        fake.add_app(PKG, launcher);
        if launcher {
            fake.write_desktop(PKG);
        }
    }

    #[tokio::test]
    async fn remove_while_down_fails_without_touching_waydroid() {
        for state in [
            State::Stopped,
            State::Starting,
            State::Stopping,
            State::Unavailable,
            State::Uninitialized,
        ] {
            let fake = Fake::new(state, false);
            fake.add_app(PKG, true);
            let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::NotRunning(_)), "{state:?}: {err:?}");
            assert!(fake.calls().is_empty(), "{state:?}: {:?}", fake.calls());
        }
        let fake = Fake::new(State::Running, true);
        fake.session_owned.store(false, Ordering::SeqCst);
        let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(matches!(err, Error::NotRunning(_)), "{err:?}");
        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn with_no_window_open_the_dialog_shows_over_app_info() {
        let fake = Fake::new(State::Frozen, true);
        installed(&fake, true);
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
        let calls = fake.calls();
        assert_eq!(calls[0], Call::Unfreeze);
        assert_eq!(calls[1].args().unwrap(), ["app", "list"]);
        assert_eq!(calls[2].args().unwrap(), ["prop", "get", OPEN_WINDOWS]);
        let uri = format!("package:{PKG}");
        assert_eq!(calls[3].args().unwrap(), ["app", "intent", APP_INFO, &uri]);
        assert_eq!(calls[4].args().unwrap(), ["app", "intent", DELETE, &uri]);
        // Like `app launch`, with the session's paths and unable to become a session.
        let xdg = fake.xdg.path().display().to_string();
        for call in &calls[3..5] {
            let Call::Cli(_, env) = call else {
                unreachable!()
            };
            assert!(
                env.contains(&("XDG_DATA_HOME".into(), xdg.clone())),
                "{env:?}"
            );
            assert!(
                env.contains(&(NO_SESSION_WAYLAND.0.into(), NO_SESSION_WAYLAND.1.into())),
                "{env:?}"
            );
        }
        assert!(!fake.cli_calls().iter().any(|a| a[1] == "remove"));
        // App info closed itself, and the launcher beneath took its window.
        assert_eq!(fake.windows(), Some(0));
    }

    fn intents(fake: &Fake) -> Vec<Vec<String>> {
        fake.cli_calls()
            .into_iter()
            .filter(|a| a[1] == "intent")
            .collect()
    }

    #[tokio::test]
    async fn with_an_app_window_open_the_dialog_shows_in_it() {
        // Over App info, it would leave App info's window behind (§6.15).
        let t = Timing {
            settle: Duration::from_secs(10),
            ..TIMING
        };
        let uri = format!("package:{PKG}");
        for user in [
            User::Confirms(Duration::from_millis(5)),
            User::Cancels(Duration::from_millis(5)),
        ] {
            let fake = Fake::new(State::Running, true);
            installed(&fake, true);
            fake.set_windows(1);
            *fake.user.lock().unwrap() = user;
            let started = Instant::now();
            let res = remove(&fake, &shared(), PKG, &t).await;
            match user {
                User::Confirms(_) => res.unwrap(),
                _ => assert!(matches!(res, Err(Error::Cancelled(_))), "{res:?}"),
            }
            assert_eq!(
                intents(&fake),
                [["app", "intent", DELETE, &uri]],
                "{user:?}"
            );
            assert!(
                started.elapsed() < t.settle,
                "{user:?}: waited for App info"
            );
            // Just the app's own window, as before.
            assert_eq!(fake.windows(), Some(1), "{user:?}");
        }
    }

    #[tokio::test]
    async fn an_unknown_window_count_opens_app_info() {
        // App info might leave its window behind. The dialog alone over the
        // launcher would get none at all.
        let uri = format!("package:{PKG}");
        for windows in [None, Some(""), Some("-1"), Some("many")] {
            let fake = Fake::new(State::Running, true);
            installed(&fake, true);
            *fake.open_windows.lock().unwrap() = windows.map(String::from);
            remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
            assert_eq!(
                intents(&fake),
                [
                    ["app", "intent", APP_INFO, &uri],
                    ["app", "intent", DELETE, &uri]
                ],
                "{windows:?}"
            );
        }
    }

    #[tokio::test]
    async fn remove_checks_the_name_and_that_the_package_is_installed() {
        let fake = Fake::new(State::Running, true);
        let err = remove(&fake, &shared(), "-h", &TIMING).await.unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)), "{err:?}");
        assert!(fake.calls().is_empty());

        // A stale entry doesn't make it installed: the list decides.
        fake.write_desktop(PKG);
        let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::InvalidArgument(m) if m.contains("not installed")),
            "{err:?}"
        );
        assert_eq!(fake.cli_calls(), [["app", "list"]]);
    }

    #[tokio::test]
    async fn adb_removes_without_a_dialog() {
        let fake = Fake::new(State::Running, true);
        installed(&fake, true);
        *fake.adb.lock().unwrap() = Some(true);
        *fake.user.lock().unwrap() = User::Ignores;
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
        assert!(!fake.is_installed(PKG));
        // Nothing was opened in Android.
        assert_eq!(fake.cli_calls(), [["app", "list"]]);
        assert_eq!(fake.signal_requests(), 0);
    }

    #[tokio::test]
    async fn adb_removing_an_app_without_entry_asks_for_the_signal() {
        let fake = Fake::new(State::Running, true);
        installed(&fake, false);
        *fake.adb.lock().unwrap() = Some(true);
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
        assert!(!fake.is_installed(PKG));
        assert_eq!(fake.signal_requests(), 1);
    }

    #[tokio::test]
    async fn a_refusal_through_adb_fails_with_androids_words() {
        let fake = Fake::new(State::Running, true);
        installed(&fake, true);
        *fake.adb.lock().unwrap() = Some(false);
        let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains("DELETE_FAILED_INTERNAL_ERROR")),
            "{err:?}"
        );
        assert!(fake.is_installed(PKG));
        assert_eq!(fake.cli_calls(), [["app", "list"]]);
    }

    #[tokio::test]
    async fn ok_removes_a_launcher_app_as_its_deleted_entry_shows() {
        let fake = Fake::new(State::Running, true);
        installed(&fake, true);
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
        assert!(!fake.is_installed(PKG));
        // Listed once to learn it is installed: the entry told the rest.
        assert_eq!(lists(&fake), 1, "{:?}", fake.cli_calls());
        // The deleted entry signals the change.
        assert_eq!(fake.signal_requests(), 0);
    }

    #[tokio::test]
    async fn ok_removes_an_app_without_entry_as_the_list_shows() {
        let mut fake = Fake::new(State::Running, true);
        installed(&fake, false);
        fake.removal_lag = Duration::from_millis(10);
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
        // Asked until it was gone, and only once the dialog had closed.
        let answered = fake.answered_at.lock().unwrap().unwrap();
        let lists_at = fake.lists_at.lock().unwrap().clone();
        assert!(lists_at.len() > 2, "{lists_at:?}");
        assert!(lists_at[1..].iter().all(|t| *t >= answered));
        // No entry changed, so the removal asks for AppsChanged itself.
        assert_eq!(fake.signal_requests(), 1);
    }

    #[tokio::test]
    async fn cancel_ends_in_cancelled_once_the_grace_ran_out() {
        for launcher in [true, false] {
            let fake = Fake::new(State::Running, true);
            installed(&fake, launcher);
            *fake.user.lock().unwrap() = User::Cancels(Duration::from_millis(20));
            let started = Instant::now();
            let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
            assert!(
                matches!(&err, Error::Cancelled(m) if m.contains("still installed")),
                "{launcher}: {err:?}"
            );
            assert!(started.elapsed() >= Duration::from_millis(20) + TIMING.grace);
            assert!(fake.is_installed(PKG));
            assert_eq!(fake.signal_requests(), 0);
        }
    }

    #[tokio::test]
    async fn no_answer_ends_in_a_timeout_and_leaves_the_dialog_up() {
        let fake = Fake::new(State::Running, true);
        installed(&fake, false);
        *fake.user.lock().unwrap() = User::Ignores;
        let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Timeout(m) if m.contains("still open")),
            "{err:?}"
        );
        assert_eq!(fake.uninstall_dialog(), Dialog::Up);
        // Never listed while the dialog was up.
        assert_eq!(lists(&fake), 1);
    }

    #[tokio::test]
    async fn a_dialog_that_never_comes_up_fails() {
        let fake = Fake::new(State::Running, true);
        installed(&fake, true);
        *fake.dialog_view.lock().unwrap() = DialogView::NeverShows;
        *fake.user.lock().unwrap() = User::Ignores;
        let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains("did not show")),
            "{err:?}"
        );
    }

    #[tokio::test]
    async fn an_answer_faster_than_a_look_still_counts() {
        // The dialog was up and gone between two looks: OK still removes it.
        let fake = Fake::new(State::Running, true);
        installed(&fake, true);
        *fake.dialog_view.lock().unwrap() = DialogView::NeverShows;
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
    }

    #[tokio::test]
    async fn without_a_visible_installer_only_the_removal_ends_the_wait() {
        // The answer comes after `TIMING.dialog`, once the wait went blind.
        for launcher in [true, false] {
            let fake = Fake::new(State::Running, true);
            installed(&fake, launcher);
            *fake.dialog_view.lock().unwrap() = DialogView::Hidden;
            *fake.user.lock().unwrap() = User::Confirms(Duration::from_millis(80));
            remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
            assert!(!fake.is_installed(PKG), "{launcher}");
        }

        // A Cancel can't be told from no answer.
        let fake = Fake::new(State::Running, true);
        installed(&fake, false);
        *fake.dialog_view.lock().unwrap() = DialogView::Hidden;
        *fake.user.lock().unwrap() = User::Cancels(Duration::from_millis(10));
        let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Timeout(m) if m.contains("can't be seen")),
            "{err:?}"
        );
        // The list was asked now and then (the first blind look always asks),
        // not on every look.
        let n = lists(&fake);
        assert!((2..=20).contains(&n), "{n} lists");
    }

    #[tokio::test]
    async fn the_wait_ends_when_the_session_goes() {
        let fake = Fake::new(State::Running, true);
        installed(&fake, true);
        *fake.user.lock().unwrap() = User::Ignores;
        let shared = shared();
        let (res, ()) = tokio::join!(remove(&fake, &shared, PKG, &TIMING), async {
            sleep(Duration::from_millis(20)).await;
            fake.st.lock().unwrap().state = State::Stopping;
        });
        assert!(matches!(res, Err(Error::NotRunning(_))), "{res:?}");
    }

    #[tokio::test]
    async fn removal_never_thaws_android() {
        // Android suspends right after OK, before the package left the list.
        let mut fake = Fake::new(State::Running, true);
        installed(&fake, false);
        fake.removal_lag = Duration::from_millis(10);
        fake.freeze_after_change.store(true, Ordering::SeqCst);
        let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.contains("suspended")),
            "{err:?}"
        );
        assert_eq!(lists(&fake), 1, "listed while frozen");
        assert!(!fake.calls().contains(&Call::Unfreeze));

        // A launcher app's deleted entry needs no list, frozen or not.
        let fake = Fake::new(State::Running, true);
        installed(&fake, true);
        fake.freeze_after_change.store(true, Ordering::SeqCst);
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
    }

    #[tokio::test]
    async fn installs_wait_for_the_answer() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", "org.example.a");
        let fake = Fake::new(State::Running, true);
        installed(&fake, false);
        *fake.user.lock().unwrap() = User::Confirms(Duration::from_millis(40));
        let shared = shared();
        let (removed, installed) = tokio::join!(remove(&fake, &shared, PKG, &TIMING), async {
            sleep(Duration::from_millis(5)).await;
            install(&fake, &shared, &apk, &TIMING).await
        });
        removed.unwrap();
        installed.unwrap();
        let mut spans = fake.change_spans.lock().unwrap().clone();
        spans.sort();
        assert_eq!(spans.len(), 2);
        assert!(
            spans[1].0 >= spans[0].1,
            "the install started before the dialog was answered: {spans:?}"
        );
    }

    // Freezing again (§6.5).

    fn prop_gets(fake: &Fake) -> usize {
        fake.cli_calls().iter().filter(|a| a[0] == "prop").count()
    }

    #[tokio::test]
    async fn a_change_that_woke_android_freezes_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Frozen, true);
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        let calls = fake.calls();
        assert_eq!(calls[0], Call::Unfreeze);
        assert_eq!(
            calls[calls.len() - 2].args().unwrap(),
            ["prop", "get", OPEN_WINDOWS]
        );
        assert_eq!(calls.last(), Some(&Call::Freeze));
        assert_eq!(fake.state(), State::Frozen);

        let fake = Fake::new(State::Frozen, true);
        fake.add_app(PKG, true);
        fake.write_desktop(PKG);
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
        assert_eq!(fake.calls().last(), Some(&Call::Freeze));
        assert_eq!(fake.state(), State::Frozen);
    }

    #[tokio::test]
    async fn a_change_on_an_awake_android_leaves_it_awake() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Running, true);
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap();
        assert!(!fake.froze());
        // Only RemoveApp's look before the dialog.
        assert_eq!(prop_gets(&fake), 1);
        assert_eq!(fake.state(), State::Running);
    }

    #[tokio::test]
    async fn a_failed_change_that_woke_android_freezes_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        for android in [Android::CliFails, Android::Rejects] {
            let fake = Fake::new(State::Frozen, true);
            *fake.android.lock().unwrap() = android;
            install(&fake, &shared(), &apk, &TIMING).await.unwrap_err();
            assert_eq!(fake.state(), State::Frozen, "{android:?}");
        }
        // Not installed: Android was woken only to list the apps.
        let fake = Fake::new(State::Frozen, true);
        remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
        assert_eq!(fake.state(), State::Frozen);
    }

    #[tokio::test]
    async fn app_info_left_open_keeps_android_awake() {
        // After a Cancel, or when no dialog came up over it.
        for (user, view) in [
            (User::Cancels(Duration::from_millis(5)), DialogView::Shows),
            (User::Ignores, DialogView::NeverShows),
        ] {
            let fake = Fake::new(State::Frozen, true);
            installed(&fake, true);
            *fake.user.lock().unwrap() = user;
            *fake.dialog_view.lock().unwrap() = view;
            let err = remove(&fake, &shared(), PKG, &TIMING).await.unwrap_err();
            assert!(
                matches!(err, Error::Cancelled(_) | Error::Failed(_)),
                "{err:?}"
            );
            assert_eq!(fake.windows(), Some(1), "{user:?}");
            // One look before the dialog, one after.
            assert_eq!(prop_gets(&fake), 2, "{user:?}");
            assert!(!fake.froze(), "{user:?}");
            assert_eq!(fake.state(), State::Running, "{user:?}");
        }
    }

    #[tokio::test]
    async fn an_open_window_or_an_unknown_count_keeps_android_awake() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        for windows in [Some("1"), Some("-1"), Some(""), None] {
            let fake = Fake::new(State::Frozen, true);
            *fake.open_windows.lock().unwrap() = windows.map(String::from);
            install(&fake, &shared(), &apk, &TIMING).await.unwrap();
            assert!(!fake.froze(), "{windows:?}");
            assert_eq!(prop_gets(&fake), 1);
            assert_eq!(fake.state(), State::Running);
        }
    }

    #[tokio::test]
    async fn a_launch_during_the_change_keeps_android_awake() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let other = "org.example.other";
        let mut fake = Fake::new(State::Frozen, true);
        fake.change_delay = Duration::from_millis(50);
        fake.write_desktop(other);
        let shared = shared();
        let (installed, launched) = tokio::join!(install(&fake, &shared, &apk, &TIMING), async {
            sleep(Duration::from_millis(10)).await;
            launch(&fake, &shared, other, &TIMING).await
        });
        installed.unwrap();
        launched.unwrap();
        assert!(!fake.froze(), "{:?}", fake.calls());
        assert_eq!(prop_gets(&fake), 0);

        // A launch that ended before the change began doesn't count.
        let fake = Fake::new(State::Running, true);
        fake.write_desktop(other);
        let shared = Shared::default();
        launch(&fake, &shared, other, &TIMING).await.unwrap();
        fake.st.lock().unwrap().state = State::Frozen;
        install(&fake, &shared, &apk, &TIMING).await.unwrap();
        assert!(fake.froze());
    }

    #[tokio::test]
    async fn a_launch_still_running_after_the_change_keeps_android_awake() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let other = "org.example.other";
        let mut fake = Fake::new(State::Frozen, true);
        fake.change_delay = Duration::from_millis(50);
        fake.launch_delay = Duration::from_millis(200);
        fake.write_desktop(other);
        let shared = shared();
        let (installed, launched) = tokio::join!(install(&fake, &shared, &apk, &TIMING), async {
            sleep(Duration::from_millis(10)).await;
            launch(&fake, &shared, other, &TIMING).await
        });
        installed.unwrap();
        launched.unwrap();
        assert!(!fake.froze(), "{:?}", fake.calls());
    }

    #[tokio::test]
    async fn a_launch_that_ends_during_the_change_keeps_android_awake() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let other = "org.example.other";
        let mut fake = Fake::new(State::Running, true);
        fake.launch_delay = Duration::from_millis(40);
        fake.change_delay = Duration::from_millis(80);
        fake.write_desktop(other);
        let shared = shared();
        let (launched, installed) = tokio::join!(launch(&fake, &shared, other, &TIMING), async {
            // The launch is in its CLI call when Android suspends, and the
            // install wakes it. The window may not be open yet when the
            // install ends.
            sleep(Duration::from_millis(10)).await;
            fake.st.lock().unwrap().state = State::Frozen;
            install(&fake, &shared, &apk, &TIMING).await
        });
        launched.unwrap();
        installed.unwrap();
        assert!(fake.calls().contains(&Call::Unfreeze));
        assert!(!fake.froze(), "{:?}", fake.calls());
    }

    #[tokio::test]
    async fn android_that_suspended_by_itself_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Frozen, true);
        fake.freeze_after_change.store(true, Ordering::SeqCst);
        install(&fake, &shared(), &apk, &TIMING).await.unwrap();
        assert!(!fake.froze());
        assert_eq!(prop_gets(&fake), 0);
    }

    #[tokio::test]
    async fn a_failed_freeze_does_not_fail_the_change() {
        let dir = tempfile::tempdir().unwrap();
        let apk = write_apk(dir.path(), "a.apk", PKG);
        let fake = Fake::new(State::Frozen, true);
        fake.freeze_fails.store(true, Ordering::SeqCst);
        assert_eq!(install(&fake, &shared(), &apk, &TIMING).await.unwrap(), PKG);
        assert!(fake.froze());
        assert_eq!(fake.state(), State::Running);
    }
}
