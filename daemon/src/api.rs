//! Names and client proxy for our own D-Bus API (see docs/api.md).

use std::collections::HashMap;

use zbus::proxy;
use zbus::zvariant::{OwnedValue, Value};

pub const BUS_NAME: &str = "io.github.Azalea224.ZxPlayer";
pub const OBJECT_PATH: &str = "/io/github/Azalea224/ZxPlayer";
pub const INTERFACE: &str = "io.github.Azalea224.ZxPlayer.Manager1";
pub const ERROR_PREFIX: &str = "io.github.Azalea224.ZxPlayer.Error";

/// Client-side proxy (used by `zxctl` and tests).
///
/// The macro needs literals; keep them in sync with the constants above.
#[proxy(
    interface = "io.github.Azalea224.ZxPlayer.Manager1",
    default_service = "io.github.Azalea224.ZxPlayer",
    default_path = "/io/github/Azalea224/ZxPlayer",
    gen_blocking = false
)]
pub trait Manager {
    fn get_status(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    fn start(&self) -> zbus::Result<()>;
    /// The session draws on `display`, and stops when this connection closes.
    fn start_on(&self, display: &str) -> zbus::Result<()>;
    fn stop(&self) -> zbus::Result<()>;
    fn list_apps(&self) -> zbus::Result<Vec<HashMap<String, OwnedValue>>>;
    fn list_cached_apps(&self) -> zbus::Result<Vec<HashMap<String, OwnedValue>>>;
    fn launch_app(&self, package: &str) -> zbus::Result<()>;
    /// Returns the installed package's name.
    fn install_apk(&self, path: &str) -> zbus::Result<String>;
    fn remove_app(&self, package: &str) -> zbus::Result<()>;
    fn get_images(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    fn check_images(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    /// Returns once the change has started; the signals follow it.
    fn change_images(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
    fn cancel_images(&self) -> zbus::Result<()>;
    fn get_network(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    /// Returns once done, after the user's password dialog.
    fn set_quic_blocked(&self, blocked: bool) -> zbus::Result<()>;
    fn get_translation(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    /// Returns once done: a download, then the user's password dialog.
    fn set_translation(&self, layer: &str) -> zbus::Result<()>;
    fn list_stores(&self) -> zbus::Result<Vec<HashMap<String, OwnedValue>>>;
    /// Returns the installed package's name, once downloaded, checked and
    /// installed.
    fn install_store(&self, id: &str) -> zbus::Result<String>;
    fn get_adb(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    /// Android's version, asked over the daemon's adb channel.
    fn test_adb(&self) -> zbus::Result<String>;
    /// Android's own navigation bar, over the adb channel.
    fn set_navigation_bar(&self, shown: bool) -> zbus::Result<()>;
    fn set_show_touches(&self, shown: bool) -> zbus::Result<()>;
    /// Android's density as it says it is, over the adb channel.
    fn get_density(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    /// Android's density at once, over the adb channel; 0 for its own.
    fn set_density(&self, dpi: u32) -> zbus::Result<()>;
    fn get_tuning(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    /// Returns once done: Android stops, then the user's password dialog.
    fn set_tuning(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
    /// The background mode: `muted`, `frozen`, or empty to undo both. The
    /// level ends when this connection closes.
    fn set_background(&self, level: &str) -> zbus::Result<()>;
    /// Asks GitHub for the newest release.
    fn check_update(&self) -> zbus::Result<HashMap<String, OwnedValue>>;

    #[zbus(signal)]
    fn apps_changed(&self) -> zbus::Result<()>;
    #[zbus(signal)]
    fn images_progress(
        &self,
        step: String,
        message: String,
        done: u64,
        total: u64,
    ) -> zbus::Result<()>;
    #[zbus(signal)]
    fn images_finished(&self, result: String, message: String) -> zbus::Result<()>;

    #[zbus(property)]
    fn capabilities(&self) -> zbus::Result<Vec<String>>;
    #[zbus(property)]
    fn state(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn ready(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn last_error(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn backend(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn gpu(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn display(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn background(&self) -> zbus::Result<String>;
}
