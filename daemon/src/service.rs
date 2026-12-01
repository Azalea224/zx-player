//! Our D-Bus interface (docs/api.md), forwarding to a `dyn Backend`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{info, warn};
use zbus::fdo::DBusProxy;
use zbus::message::Header;
use zbus::names::{BusName, OwnedUniqueName};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{interface, Connection};

use crate::api::OBJECT_PATH;
use crate::backend::{self, AppInfo, Backend, State, Status, DISPLAY_DETAIL, GPU_DETAIL};

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.Azalea224.ZxPlayer.Error")]
pub enum ApiError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotSupported(String),
    Unavailable(String),
    NotInitialized(String),
    NotRunning(String),
    Busy(String),
    Timeout(String),
    InvalidArgument(String),
    Cancelled(String),
    Failed(String),
}

impl From<backend::Error> for ApiError {
    fn from(e: backend::Error) -> Self {
        use backend::Error as E;
        let msg = e.to_string();
        match e {
            E::NotSupported => ApiError::NotSupported(msg),
            E::Unavailable(_) => ApiError::Unavailable(msg),
            E::NotInitialized(_) => ApiError::NotInitialized(msg),
            E::NotRunning(_) => ApiError::NotRunning(msg),
            E::Busy(_) => ApiError::Busy(msg),
            E::Timeout(_) => ApiError::Timeout(msg),
            E::InvalidArgument(_) => ApiError::InvalidArgument(msg),
            E::Cancelled(_) => ApiError::Cancelled(msg),
            E::Failed(_) => ApiError::Failed(msg),
        }
    }
}

pub struct Manager {
    backend: Arc<dyn Backend>,
    rx: watch::Receiver<Status>,
    /// Stops the session once the caller of the last successful `StartOn`
    /// has left the bus (`stop_with_caller`).
    owner: Mutex<Option<JoinHandle<()>>>,
}

impl Manager {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        let rx = backend.subscribe();
        Self {
            backend,
            rx,
            owner: Mutex::new(None),
        }
    }
}

/// A session `StartOn` started draws on its caller's display, so it can't
/// outlive the caller (integration doc §6.16): once the caller has left the
/// bus, stop the session if it is still on `socket`.
async fn stop_with_caller(
    backend: Arc<dyn Backend>,
    conn: Connection,
    caller: OwnedUniqueName,
    socket: String,
) {
    if let Err(e) = caller_gone(&conn, &caller).await {
        warn!("can't follow {caller}, the caller of StartOn: {e}");
        return;
    }
    let st = backend.subscribe().borrow().clone();
    if should_stop(&st, &socket) {
        info!("{caller} left the bus: stopping the session on {socket}");
        if let Err(e) = backend.stop().await {
            warn!("stopping the session on {socket}: {e}");
        }
    }
}

/// Resolves once `name` has no owner.
async fn caller_gone(conn: &Connection, name: &OwnedUniqueName) -> zbus::Result<()> {
    let dbus = DBusProxy::new(conn).await?;
    let mut changes = dbus
        .receive_name_owner_changed_with_args(&[(0, name.as_str())])
        .await?;
    // Subscribed first, so a departure in between isn't missed.
    if !dbus
        .name_has_owner(BusName::try_from(name.as_str())?)
        .await?
    {
        return Ok(());
    }
    while let Some(change) = changes.next().await {
        if change.args().is_ok_and(|args| args.new_owner().is_none()) {
            return Ok(());
        }
    }
    Ok(())
}

/// Whether the caller of `StartOn` for `display` leaving the bus stops the
/// session: one coming up or up on that display. A session still starting may
/// not report its display yet; it is taken to be the caller's.
fn should_stop(st: &Status, display: &str) -> bool {
    if !matches!(st.state, State::Starting | State::Running | State::Frozen) {
        return false;
    }
    match st.details.get(DISPLAY_DETAIL) {
        Some(d) => d == display,
        None => st.state == State::Starting,
    }
}

/// The `Display` property: the display the session draws on, empty without one.
fn display_of(st: &Status) -> String {
    st.details.get(DISPLAY_DETAIL).cloned().unwrap_or_default()
}

fn ov<'a>(v: impl Into<Value<'a>>) -> OwnedValue {
    v.into()
        .try_to_owned()
        .expect("plain values never contain fds")
}

/// Keys every `GetStatus` reply carries, whatever the backend or state.
pub const CORE_STATUS_KEYS: &[&str] = &["backend", "state", "ready", "last_error"];

/// `GetStatus` reply: core keys plus every backend detail key, always present
/// (empty string when unknown), plus any extra details the backend reported.
fn status_dict(backend_id: &str, detail_keys: &[&str], st: Status) -> HashMap<String, OwnedValue> {
    let mut out: HashMap<String, OwnedValue> = detail_keys
        .iter()
        .map(|k| (k.to_string(), ov("")))
        .collect();
    out.extend(st.details.into_iter().map(|(k, v)| (k, ov(v))));
    out.insert("backend".into(), ov(backend_id));
    out.insert("state".into(), ov(st.state.as_str()));
    out.insert("ready".into(), ov(st.ready));
    out.insert("last_error".into(), ov(st.last_error));
    out
}

/// The `Gpu` property: `GetStatus`'s `gpu`, empty until known.
fn gpu_of(st: &Status) -> String {
    st.details.get(GPU_DETAIL).cloned().unwrap_or_default()
}

fn app_dict(app: AppInfo) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("package".to_owned(), ov(app.package)),
        ("name".to_owned(), ov(app.name)),
        ("categories".to_owned(), ov(app.categories)),
        ("launchable".to_owned(), ov(app.launchable)),
        ("icon".to_owned(), ov(app.icon)),
    ])
}

#[interface(name = "io.github.Azalea224.ZxPlayer.Manager1")]
impl Manager {
    async fn get_status(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        let st = self.backend.status().await?;
        Ok(status_dict(
            self.backend.id(),
            self.backend.detail_keys(),
            st,
        ))
    }

    async fn start(&self) -> Result<(), ApiError> {
        Ok(self.backend.start().await?)
    }

    /// The session belongs to the caller: it stops when the caller leaves the
    /// bus. The watch starts before the session, for a caller that leaves
    /// while it starts, and replaces the previous owner's only on success, so
    /// a `Busy` caller doesn't take over another's session.
    async fn start_on(
        &self,
        display: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), ApiError> {
        let watcher = header.sender().map(|caller| {
            tokio::spawn(stop_with_caller(
                self.backend.clone(),
                conn.clone(),
                OwnedUniqueName::from(caller.to_owned()),
                display.clone(),
            ))
        });
        match self.backend.start_on(&display).await {
            Ok(()) => {
                if let Some(watcher) = watcher {
                    let old = self.owner.lock().unwrap().replace(watcher);
                    if let Some(old) = old {
                        old.abort();
                    }
                }
                Ok(())
            }
            Err(e) => {
                if let Some(watcher) = watcher {
                    watcher.abort();
                }
                Err(e.into())
            }
        }
    }

    async fn stop(&self) -> Result<(), ApiError> {
        Ok(self.backend.stop().await?)
    }

    async fn freeze(&self) -> Result<(), ApiError> {
        Ok(self.backend.freeze().await?)
    }

    async fn unfreeze(&self) -> Result<(), ApiError> {
        Ok(self.backend.unfreeze().await?)
    }

    async fn list_apps(&self) -> Result<Vec<HashMap<String, OwnedValue>>, ApiError> {
        let apps = self.backend.list_apps().await?;
        Ok(apps.into_iter().map(app_dict).collect())
    }

    async fn list_cached_apps(&self) -> Result<Vec<HashMap<String, OwnedValue>>, ApiError> {
        let apps = self.backend.list_cached_apps().await?;
        Ok(apps.into_iter().map(app_dict).collect())
    }

    async fn launch_app(&self, package: String) -> Result<(), ApiError> {
        Ok(self.backend.launch_app(&package).await?)
    }

    #[zbus(out_args("package"))]
    async fn install_apk(&self, path: String) -> Result<String, ApiError> {
        Ok(self.backend.install_apk(Path::new(&path)).await?)
    }

    async fn remove_app(&self, package: String) -> Result<(), ApiError> {
        Ok(self.backend.remove_app(&package).await?)
    }

    async fn get_prop(&self, key: String) -> Result<String, ApiError> {
        Ok(self.backend.get_prop(&key).await?)
    }

    async fn set_prop(&self, key: String, value: String) -> Result<(), ApiError> {
        Ok(self.backend.set_prop(&key, &value).await?)
    }

    #[zbus(signal)]
    async fn apps_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(property(emits_changed_signal = "const"))]
    fn backend(&self) -> String {
        self.backend.id().to_owned()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn capabilities(&self) -> Vec<String> {
        self.backend.capabilities()
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.rx.borrow().state.as_str().to_owned()
    }

    #[zbus(property)]
    fn ready(&self) -> bool {
        self.rx.borrow().ready
    }

    #[zbus(property)]
    fn last_error(&self) -> String {
        self.rx.borrow().last_error.clone()
    }

    #[zbus(property)]
    fn gpu(&self) -> String {
        gpu_of(&self.rx.borrow())
    }

    #[zbus(property)]
    fn display(&self) -> String {
        display_of(&self.rx.borrow())
    }
}

/// Turn backend status changes into `PropertiesChanged`, and app-set changes
/// (`Backend::subscribe_apps`) into `AppsChanged`.
pub async fn forward_changes(
    conn: Connection,
    mut rx: watch::Receiver<Status>,
    mut apps: watch::Receiver<u64>,
) -> zbus::Result<()> {
    let iface_ref = conn
        .object_server()
        .interface::<_, Manager>(OBJECT_PATH)
        .await?;
    let mut prev = rx.borrow_and_update().clone();
    apps.mark_unchanged();
    // A backend without app-change notifications drops its sender at once.
    let mut apps_open = true;
    loop {
        tokio::select! {
            r = rx.changed() => {
                if r.is_err() {
                    return Ok(());
                }
                let cur = rx.borrow_and_update().clone();
                let iface = iface_ref.get().await;
                let emitter = iface_ref.signal_emitter();
                if cur.state != prev.state {
                    iface.state_changed(emitter).await?;
                }
                if cur.ready != prev.ready {
                    iface.ready_changed(emitter).await?;
                }
                if cur.last_error != prev.last_error {
                    iface.last_error_changed(emitter).await?;
                }
                if gpu_of(&cur) != gpu_of(&prev) {
                    iface.gpu_changed(emitter).await?;
                }
                if display_of(&cur) != display_of(&prev) {
                    iface.display_changed(emitter).await?;
                }
                prev = cur;
            }
            r = apps.changed(), if apps_open => {
                if r.is_err() {
                    apps_open = false;
                    continue;
                }
                apps.mark_unchanged();
                Manager::apps_changed(iface_ref.signal_emitter()).await?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::State;

    #[test]
    fn status_dict_has_every_key_in_every_state() {
        let detail_keys = ["session_pid", "xdg_data_home"];
        for state in [State::Unavailable, State::Stopped, State::Frozen] {
            let st = Status {
                state,
                ..Default::default()
            };
            let d = status_dict("fake", &detail_keys, st);
            for k in CORE_STATUS_KEYS.iter().chain(detail_keys.iter()) {
                assert!(d.contains_key(*k), "missing {k} in {state:?}");
            }
            assert!(!d["ready"].downcast_ref::<bool>().unwrap());
            assert_eq!(d["xdg_data_home"].downcast_ref::<&str>().unwrap(), "");
        }
    }

    #[test]
    fn status_dict_keeps_reported_values() {
        let mut st = Status {
            state: State::Running,
            ready: true,
            ..Default::default()
        };
        st.details.insert("session_pid".into(), "42".into());
        let d = status_dict("fake", &["session_pid"], st);
        assert_eq!(d["session_pid"].downcast_ref::<&str>().unwrap(), "42");
        assert_eq!(d["state"].downcast_ref::<&str>().unwrap(), "running");
        assert!(d["ready"].downcast_ref::<bool>().unwrap());
    }

    fn on(state: State, display: Option<&str>) -> Status {
        let mut st = Status {
            state,
            ..Default::default()
        };
        if let Some(d) = display {
            st.details.insert(DISPLAY_DETAIL.into(), d.into());
        }
        st
    }

    #[test]
    fn a_leaving_caller_stops_only_a_session_on_its_display() {
        for state in [State::Starting, State::Running, State::Frozen] {
            assert!(should_stop(&on(state, Some("zx-player-1")), "zx-player-1"));
            assert!(!should_stop(&on(state, Some("wayland-1")), "zx-player-1"));
        }
        // Still starting, before the session reports its display.
        assert!(should_stop(&on(State::Starting, None), "zx-player-1"));
        for state in [State::Stopped, State::Stopping, State::Unavailable] {
            assert!(!should_stop(&on(state, None), "zx-player-1"));
        }
    }

    #[test]
    fn display_property_is_the_status_detail() {
        assert_eq!(display_of(&on(State::Stopped, None)), "");
        assert_eq!(
            display_of(&on(State::Running, Some("zx-player-1"))),
            "zx-player-1"
        );
    }

    #[test]
    fn gpu_property_is_the_status_detail() {
        let mut st = Status::default();
        assert_eq!(gpu_of(&st), "", "empty until known");
        st.details.insert("gpu".into(), "software".into());
        assert_eq!(gpu_of(&st), "software");
        let d = status_dict("fake", &["gpu"], st.clone());
        assert_eq!(d["gpu"].downcast_ref::<&str>().unwrap(), gpu_of(&st));
    }
}
