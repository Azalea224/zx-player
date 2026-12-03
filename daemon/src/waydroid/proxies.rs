//! Hand-written zbus proxies for the external interfaces we use.
//! Signatures from docs/waydroid-integration.md §2 and the systemd D-Bus API.
//!
//! Waydroid methods are `no_autostart`: we must never D-Bus-activate the root
//! container service as a side effect (integration doc §6.4). Always build these
//! proxies with `CacheProperties::No` for the same reason.

use std::collections::HashMap;

use zbus::proxy;
use zbus::zvariant::{OwnedObjectPath, Value};

pub const CONTAINER_BUS_NAME: &str = "id.waydro.Container";
pub const SESSION_BUS_NAME: &str = "id.waydro.Session";
pub const PY_RUNTIME_ERROR: &str = "org.freedesktop.DBus.Python.RuntimeError";
pub const SYSTEMD_NO_SUCH_UNIT: &str = "org.freedesktop.systemd1.NoSuchUnit";

/// System bus, `id.waydro.Container` `/ContainerManager`.
#[proxy(
    interface = "id.waydro.ContainerManager",
    default_service = "id.waydro.Container",
    default_path = "/ContainerManager",
    gen_blocking = false
)]
pub trait ContainerManager {
    /// `{}` when there is no session; else the session dict + `state`.
    #[zbus(no_autostart)]
    fn get_session(&self) -> zbus::Result<HashMap<String, String>>;

    #[zbus(no_autostart)]
    fn stop(&self, quit_session: bool) -> zbus::Result<()>;

    #[zbus(no_autostart)]
    fn freeze(&self) -> zbus::Result<()>;

    #[zbus(no_autostart)]
    fn unfreeze(&self) -> zbus::Result<()>;
}

/// System bus, `id.waydro.Container` `/Initializer`: Waydroid's own image
/// setup (integration doc §2.1, §6.17). `Init` may start the container
/// service: it only runs when the user asked to change the images.
#[proxy(
    interface = "id.waydro.Initializer",
    default_service = "id.waydro.Container",
    default_path = "/Initializer",
    gen_blocking = false
)]
pub trait Initializer {
    /// `system_channel`, `vendor_channel` and `system_type`. Asks polkit
    /// first when the channels aren't the default ones.
    fn init(&self, params: HashMap<&str, &str>) -> zbus::Result<()>;

    #[zbus(no_autostart)]
    fn cancel(&self) -> zbus::Result<()>;

    /// A log line, or download progress.
    #[zbus(signal)]
    fn progress_changed(&self, message: String) -> zbus::Result<()>;

    #[zbus(signal)]
    fn finished(&self) -> zbus::Result<()>;

    #[zbus(signal)]
    fn interrupted(&self) -> zbus::Result<()>;
}

/// Session bus, `id.waydro.Session` `/SessionManager`.
#[proxy(
    interface = "id.waydro.SessionManager",
    default_service = "id.waydro.Session",
    default_path = "/SessionManager",
    gen_blocking = false
)]
pub trait SessionManager {
    #[zbus(no_autostart)]
    fn stop(&self) -> zbus::Result<()>;
}

/// The *user* systemd manager (session bus).
#[proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1",
    gen_blocking = false
)]
pub trait SystemdManager {
    fn start_transient_unit(
        &self,
        name: &str,
        mode: &str,
        properties: &[(&str, Value<'_>)],
        aux: &[(&str, &[(&str, Value<'_>)])],
    ) -> zbus::Result<OwnedObjectPath>;

    fn get_unit(&self, name: &str) -> zbus::Result<OwnedObjectPath>;

    fn start_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;

    fn stop_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;

    fn reset_failed_unit(&self, name: &str) -> zbus::Result<()>;
}

#[proxy(
    interface = "org.freedesktop.systemd1.Unit",
    default_service = "org.freedesktop.systemd1",
    gen_blocking = false
)]
pub trait SystemdUnit {
    #[zbus(property)]
    fn active_state(&self) -> zbus::Result<String>;

    /// µs since the epoch (CLOCK_REALTIME) of the last activation.
    #[zbus(property)]
    fn active_enter_timestamp(&self) -> zbus::Result<u64>;
}

#[proxy(
    interface = "org.freedesktop.systemd1.Service",
    default_service = "org.freedesktop.systemd1",
    gen_blocking = false
)]
pub trait SystemdService {
    /// `success`, `exit-code`, `signal`, `timeout`, ...
    #[zbus(property)]
    fn result(&self) -> zbus::Result<String>;
}
