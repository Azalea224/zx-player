//! Backend abstraction. The D-Bus layer only ever talks to `dyn Backend`, so a
//! Redroid backend can be added without changing the public API.

use std::collections::BTreeMap;
use std::path::Path;

use async_trait::async_trait;
use tokio::sync::{broadcast, watch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Unavailable,
    Uninitialized,
    Stopped,
    Starting,
    Running,
    Frozen,
    Stopping,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Unavailable => "unavailable",
            State::Uninitialized => "uninitialized",
            State::Stopped => "stopped",
            State::Starting => "starting",
            State::Running => "running",
            State::Frozen => "frozen",
            State::Stopping => "stopping",
        }
    }

    /// States in which Android is up (possibly frozen).
    pub fn is_up(self) -> bool {
        matches!(self, State::Running | State::Frozen)
    }
}

/// The `Status::details` key for how Android renders: `hardware`, `software`,
/// `mixed` or `unknown`, missing until known. The D-Bus layer also serves it
/// as the `Gpu` property.
pub const GPU_DETAIL: &str = "gpu";

/// The `Status::details` key for the display Android draws on (Waydroid: the
/// session's Wayland socket, as the session was given it), missing while there
/// is no session. The D-Bus layer also serves it as the `Display` property.
pub const DISPLAY_DETAIL: &str = "wayland_display";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    pub ready: bool,
    pub last_error: String,
    /// Backend-specific extras surfaced by `GetStatus` (all strings).
    pub details: BTreeMap<String, String>,
}

impl Default for Status {
    fn default() -> Self {
        Status {
            state: State::Stopped,
            ready: false,
            last_error: String::new(),
            details: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppInfo {
    pub package: String,
    pub name: String,
    pub categories: Vec<String>,
    /// Has `android.intent.category.LAUNCHER`.
    pub launchable: bool,
    /// Absolute icon path, empty if unknown.
    pub icon: String,
}

/// Android's images as `GetImages` reports them (capability `images`,
/// docs/api.md).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Images {
    /// The backend has images at all.
    pub initialized: bool,
    /// The system image's type: `VANILLA`, `GAPPS` or `FOSS`; empty when
    /// unknown, as with `preinstalled` images.
    pub system_type: String,
    /// The ROM, such as `lineage`.
    pub rom_type: String,
    /// The update servers ("channels") of the system and vendor images.
    pub system_channel: String,
    pub vendor_channel: String,
    /// The backend's own update servers, which a fresh setup would use.
    pub default_system_channel: String,
    pub default_vendor_channel: String,
    /// `MAINLINE`, or a device's own vendor image.
    pub vendor_type: String,
    /// When the installed images were built, in seconds since the epoch; 0
    /// when unknown.
    pub system_datetime: i64,
    pub vendor_datetime: i64,
    /// The images come with the system's packages, so they can't be changed.
    pub preinstalled: bool,
    /// The update servers are the backend's own, which need no password.
    pub official: bool,
    /// waydroid-nvidia's setup is installed.
    pub nvidia_setup: bool,
    /// Its driver mode, empty with Waydroid's own vendor image.
    pub nvidia_mode: String,
    /// Its mode's own OpenGL ES driver instead of ANGLE.
    pub nvidia_native_gl: bool,
    /// The step of the change in progress, empty when there is none.
    pub job: String,
}

/// A build an update server offers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageBuild {
    /// The system type (`VANILLA`, `GAPPS`, `FOSS`) or the vendor type.
    pub kind: String,
    /// The ROM's version, such as `20.0` for LineageOS 20.
    pub version: String,
    /// Android's version for it, such as `13`; empty when unknown.
    pub android: String,
    /// When it was built, in seconds since the epoch.
    pub datetime: i64,
    /// The download's size in bytes.
    pub size: u64,
}

/// What the update servers offer (`CheckImages`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageOffer {
    /// The newest build of each system type the system channel has.
    pub system: Vec<ImageBuild>,
    /// The newest build of the installed vendor type.
    pub vendor: Option<ImageBuild>,
    /// The installed system build, if the channel still lists it.
    pub installed: Option<ImageBuild>,
    /// A newer build of the installed system or vendor image exists.
    pub update: bool,
}

/// What `ChangeImages` changes; `None` keeps what is installed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageChange {
    pub system_type: Option<String>,
    pub system_channel: Option<String>,
    pub vendor_channel: Option<String>,
    /// A waydroid-nvidia driver mode, or `official` for the backend's own
    /// vendor image.
    pub nvidia_mode: Option<String>,
    pub nvidia_native_gl: Option<bool>,
    /// Also get newer builds of the images kept.
    pub update: bool,
}

/// `ChangeImages`' progress and end (the `ImagesProgress` and
/// `ImagesFinished` signals).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImagesEvent {
    /// `step` is `stopping`, `preparing`, `downloading`, `checking`,
    /// `installing`, `configuring` or `driver`; `done` and `total` count the
    /// bytes of a download, 0 otherwise.
    Progress {
        step: String,
        message: String,
        done: u64,
        total: u64,
    },
    /// `result` is `changed`, `cancelled` or `failed`, with why in `message`.
    Finished { result: String, message: String },
}

/// Android's network options (`GetNetwork`, docs/api.md).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    /// QUIC can be blocked on this machine.
    pub supported: bool,
    /// Why not, in a few words, when not.
    pub reason: String,
    /// QUIC is blocked for Android, so its apps download over TCP.
    pub quic_blocked: bool,
    /// A change is underway: the password dialog, then the change.
    pub busy: bool,
}

/// The daemon's adb channel into Android (`GetAdb`, docs/api.md).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Adb {
    /// adb is installed.
    pub supported: bool,
    /// Why not, in a few words, when not.
    pub reason: String,
    /// adbd's `address:port` while a session is up, else empty.
    pub address: String,
    /// The daemon's key is among the ones Android takes without asking.
    pub authorized: bool,
}

/// Android's density as it says it is (`GetDensity`, docs/api.md).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Density {
    /// The one Android booted with, in dpi.
    pub physical: u32,
    /// The one set over it at run time, 0 for none.
    pub forced: u32,
}

/// A phone Android can say it is (`GetTuning`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TuningDevice {
    /// What `SetTuning` takes, such as `pixel-7-pro`.
    pub id: String,
    pub name: String,
}

/// Android's properties that zx-player sets (`GetTuning`, docs/api.md).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tuning {
    /// They can be changed on this machine.
    pub supported: bool,
    /// Why not, in a few words, when not.
    pub reason: String,
    /// The screen's density in dpi, 0 for the image's own.
    pub density: u32,
    /// The device profile's id, empty for the image's own, `custom` for
    /// values set by hand.
    pub device: String,
    pub devices: Vec<TuningDevice>,
    /// The hwcomposer re-plugs its display when the window's size changes.
    pub reconnect: bool,
    /// This Waydroid's hwcomposer reads that property at all.
    pub reconnect_known: bool,
    /// A change is underway: the password dialog, then the change.
    pub busy: bool,
}

/// What `SetTuning` changes: only what is `Some`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TuningChange {
    pub density: Option<u32>,
    pub device: Option<String>,
    pub reconnect: Option<bool>,
}

/// A native bridge that runs ARM apps on x86 (`GetTranslation`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranslationLayer {
    /// What `SetTranslation` takes, such as `libndk`.
    pub id: String,
    pub name: String,
    /// Where its archive is downloaded from, such as `github.com/owner/repo`.
    pub source: String,
    /// The download's size in bytes.
    pub size: u64,
}

/// ARM translation for Android (`GetTranslation`, docs/api.md).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translation {
    /// A layer can be installed on this machine.
    pub supported: bool,
    /// Why not, in a few words, when not.
    pub reason: String,
    /// The installed layer's id, empty when there is none.
    pub installed: String,
    /// The layer that suits this machine's processor.
    pub recommended: String,
    /// Android's version, read from its system image; empty when unknown.
    pub android: String,
    pub layers: Vec<TranslationLayer>,
    /// The step of the change in progress (`stopping`, `downloading`,
    /// `checking`, `unpacking`, `installing`), empty when there is none.
    pub job: String,
    /// The download's bytes so far and in all, 0 otherwise.
    pub done: u64,
    pub total: u64,
}

/// An app store that can be added to Android (`ListStores`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Store {
    /// What `InstallStore` takes, such as `fdroid`.
    pub id: String,
    pub name: String,
    /// Its app's package, as it shows among the apps.
    pub package: String,
    /// What it is, in a line.
    pub summary: String,
    /// Where its APK is downloaded from, such as `f-droid.org`.
    pub source: String,
    /// Its app is among the launcher apps.
    pub installed: bool,
    /// Why it can't be installed on this machine, in a few words; empty
    /// when it can.
    pub reason: String,
    /// The step of its install in progress (`downloading`, `checking`,
    /// `installing`), empty when there is none.
    pub job: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not supported by this backend")]
    NotSupported,
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    NotInitialized(String),
    #[error("{0}")]
    NotRunning(String),
    #[error("{0}")]
    Busy(String),
    #[error("{0}")]
    Timeout(String),
    #[error("{0}")]
    InvalidArgument(String),
    /// The user declined in a dialog the backend showed (e.g. Android's
    /// uninstall confirmation).
    #[error("{0}")]
    Cancelled(String),
    #[error("{0}")]
    Failed(String),
}

pub type Result<T> = std::result::Result<T, Error>;

#[async_trait]
pub trait Backend: Send + Sync {
    fn id(&self) -> &'static str;

    /// Optional features (`freeze`, `install`, `props`, `launch`,
    /// `cached-list`, ...).
    fn capabilities(&self) -> Vec<String> {
        Vec::new()
    }

    /// Every `Status::details` key this backend can report. `GetStatus` always
    /// returns all of them (empty string when unknown), so clients see a stable schema.
    fn detail_keys(&self) -> &'static [&'static str] {
        &[]
    }

    /// Live status; the D-Bus layer turns changes into `PropertiesChanged`.
    fn subscribe(&self) -> watch::Receiver<Status>;

    /// A counter that goes up (debounced) whenever the installed app set may
    /// have changed. The D-Bus layer emits `AppsChanged` for every change it
    /// sees. The default never changes.
    fn subscribe_apps(&self) -> watch::Receiver<u64> {
        watch::channel(0).1
    }

    /// Fresh status (re-probes the backend).
    async fn status(&self) -> Result<Status>;
    async fn start(&self) -> Result<()>;
    async fn stop(&self) -> Result<()>;
    async fn list_apps(&self) -> Result<Vec<AppInfo>>;

    /// `start`, with Android drawing on the Wayland socket `display`, a name in
    /// the user's runtime directory, instead of the daemon's own display
    /// (capability `display`). A session already on it is adopted; one on
    /// another display is `Busy`.
    async fn start_on(&self, _display: &str) -> Result<()> {
        Err(Error::NotSupported)
    }

    /// The launcher apps as last recorded, without asking Android, so in
    /// every state, also while Android is off (capability `cached-list`).
    async fn list_cached_apps(&self) -> Result<Vec<AppInfo>> {
        Err(Error::NotSupported)
    }
    async fn freeze(&self) -> Result<()> {
        Err(Error::NotSupported)
    }
    async fn unfreeze(&self) -> Result<()> {
        Err(Error::NotSupported)
    }
    async fn launch_app(&self, _package: &str) -> Result<()> {
        Err(Error::NotSupported)
    }
    /// An APK, or an archive of one app's APKs (XAPK, APKS, APKM). Returns
    /// the installed package's name.
    async fn install_apk(&self, _path: &Path) -> Result<String> {
        Err(Error::NotSupported)
    }
    async fn remove_app(&self, _package: &str) -> Result<()> {
        Err(Error::NotSupported)
    }
    async fn get_prop(&self, _key: &str) -> Result<String> {
        Err(Error::NotSupported)
    }
    async fn set_prop(&self, _key: &str, _value: &str) -> Result<()> {
        Err(Error::NotSupported)
    }

    /// Android's images (capability `images`).
    async fn images(&self) -> Result<Images> {
        Err(Error::NotSupported)
    }
    /// What the update servers offer, read from the network.
    async fn check_images(&self) -> Result<ImageOffer> {
        Err(Error::NotSupported)
    }
    /// Starts changing the images, stopping Android first, and returns once
    /// the change has started; `subscribe_images` reports the rest.
    async fn change_images(&self, _change: ImageChange) -> Result<()> {
        Err(Error::NotSupported)
    }
    async fn cancel_images(&self) -> Result<()> {
        Err(Error::NotSupported)
    }
    /// `change_images`' progress and end. The default never sends.
    fn subscribe_images(&self) -> broadcast::Receiver<ImagesEvent> {
        broadcast::channel(1).1
    }

    /// Android's network options (capability `network`).
    async fn network(&self) -> Result<Network> {
        Err(Error::NotSupported)
    }
    /// Blocks QUIC for Android, so its apps download over TCP, or stops
    /// blocking it. It needs root, so the user is asked for their password;
    /// returns once done.
    async fn set_quic_blocked(&self, _blocked: bool) -> Result<()> {
        Err(Error::NotSupported)
    }

    /// ARM translation for Android (capability `translation`).
    async fn translation(&self) -> Result<Translation> {
        Err(Error::NotSupported)
    }
    /// Installs the ARM translation layer `layer`, in place of any other,
    /// or removes the installed one when it is empty. Android is stopped
    /// first. It downloads the layer and needs root, so the user is asked
    /// for their password; returns once done.
    async fn set_translation(&self, _layer: &str) -> Result<()> {
        Err(Error::NotSupported)
    }

    /// The app stores that can be added to Android (capability `stores`).
    async fn stores(&self) -> Result<Vec<Store>> {
        Err(Error::NotSupported)
    }
    /// Downloads the store `id`'s APK from its project, checks that it is
    /// signed with the project's certificate, and installs it as
    /// `install_apk` does. Android must be running. Returns the installed
    /// package's name.
    async fn install_store(&self, _id: &str) -> Result<String> {
        Err(Error::NotSupported)
    }

    /// The daemon's adb channel into Android (capability `adb`).
    async fn adb(&self) -> Result<Adb> {
        Err(Error::NotSupported)
    }
    /// Opens the channel, listing the daemon's key in Android's first,
    /// and returns Android's version as it answers. Android must be
    /// running and awake.
    async fn test_adb(&self) -> Result<String> {
        Err(Error::NotSupported)
    }

    /// Shows or takes away Android's own navigation bar, over the adb
    /// channel, at once. Android must be running and awake.
    async fn set_navigation_bar(&self, _shown: bool) -> Result<()> {
        Err(Error::NotSupported)
    }

    /// Draws every finger on Android's screen, or stops that, over the adb
    /// channel, at once: to see what the controls' touches do. Android
    /// must be running and awake.
    async fn set_show_touches(&self, _shown: bool) -> Result<()> {
        Err(Error::NotSupported)
    }

    /// Android's density as it says it is now, asked over the adb
    /// channel. Android must be running and awake.
    async fn density(&self) -> Result<Density> {
        Err(Error::NotSupported)
    }

    /// Sets the density Android draws with, over the adb channel, at
    /// once: `dpi`, or with 0 the one it booted with again. Android keeps
    /// it across starts, and it wins over `set_tuning`'s density. Android
    /// must be running and awake.
    async fn set_density(&self, _dpi: u32) -> Result<()> {
        Err(Error::NotSupported)
    }

    /// The background mode (capability `background`): `muted` silences
    /// Android, `frozen` puts it to sleep, and an empty level undoes both,
    /// awake first and then audible. Nothing is frozen while something
    /// needs Android awake (`Busy`).
    async fn set_background(&self, _level: &str) -> Result<()> {
        Err(Error::NotSupported)
    }
    /// The level now: empty, `muted` or `frozen`. The D-Bus layer turns
    /// changes into `PropertiesChanged`. The default never changes.
    fn subscribe_background(&self) -> watch::Receiver<String> {
        watch::channel(String::new()).1
    }

    /// Android's properties that zx-player sets (capability `tuning`).
    async fn tuning(&self) -> Result<Tuning> {
        Err(Error::NotSupported)
    }
    /// Changes them. Android is stopped first, and reads them at its next
    /// start. It needs root, so the user is asked for their password;
    /// returns once done. A change that changes nothing does neither.
    async fn set_tuning(&self, _change: TuningChange) -> Result<()> {
        Err(Error::NotSupported)
    }
}
