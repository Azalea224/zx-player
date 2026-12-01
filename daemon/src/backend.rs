//! Backend abstraction. The D-Bus layer only ever talks to `dyn Backend`, so a
//! Redroid backend can be added without changing the public API.

use std::collections::BTreeMap;
use std::path::Path;

use async_trait::async_trait;
use tokio::sync::watch;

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
    /// Returns the installed package's name.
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
}
