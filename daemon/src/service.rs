//! Our D-Bus interface (docs/api.md), forwarding to a `dyn Backend`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use tracing::{info, warn};
use zbus::fdo::DBusProxy;
use zbus::message::Header;
use zbus::names::{BusName, OwnedUniqueName};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{interface, Connection};

use crate::api::OBJECT_PATH;
use crate::backend::{
    self, Adb, AppInfo, Backend, Density, ImageBuild, ImageChange, ImageOffer, Images, ImagesEvent,
    Network, State, Status, Store, Translation, Tuning, TuningChange, DISPLAY_DETAIL, GPU_DETAIL,
};
use crate::update::{self, Update};
use crate::waydroid::Curl;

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
    /// The `Background` property.
    background: watch::Receiver<String>,
    /// Ends the background mode once the caller of the last successful
    /// `SetBackground` with a level has left the bus (`end_with_caller`).
    background_owner: Mutex<Option<JoinHandle<()>>>,
}

impl Manager {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        let rx = backend.subscribe();
        let background = backend.subscribe_background();
        Self {
            backend,
            rx,
            owner: Mutex::new(None),
            background,
            background_owner: Mutex::new(None),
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

/// The background mode is for a window that isn't in use, so it can't
/// outlive the window: once the caller has left the bus, Android is awake
/// and audible again (integration doc §6.26).
async fn end_with_caller(backend: Arc<dyn Backend>, conn: Connection, caller: OwnedUniqueName) {
    if let Err(e) = caller_gone(&conn, &caller).await {
        warn!("can't follow {caller}, the caller of SetBackground: {e}");
        return;
    }
    info!("{caller} left the bus: ending its background mode");
    if let Err(e) = backend.set_background("").await {
        warn!("ending the background mode: {e}");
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

/// One of `ListStores`' entries (docs/api.md).
fn store_dict(s: Store) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("id".to_owned(), ov(s.id)),
        ("name".to_owned(), ov(s.name)),
        ("package".to_owned(), ov(s.package)),
        ("summary".to_owned(), ov(s.summary)),
        ("source".to_owned(), ov(s.source)),
        ("installed".to_owned(), ov(s.installed)),
        ("reason".to_owned(), ov(s.reason)),
        ("job".to_owned(), ov(s.job)),
    ])
}

/// `GetImages`' reply (docs/api.md).
fn images_dict(i: Images) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("initialized".to_owned(), ov(i.initialized)),
        ("system_type".to_owned(), ov(i.system_type)),
        ("rom_type".to_owned(), ov(i.rom_type)),
        ("system_channel".to_owned(), ov(i.system_channel)),
        ("vendor_channel".to_owned(), ov(i.vendor_channel)),
        (
            "default_system_channel".to_owned(),
            ov(i.default_system_channel),
        ),
        (
            "default_vendor_channel".to_owned(),
            ov(i.default_vendor_channel),
        ),
        ("vendor_type".to_owned(), ov(i.vendor_type)),
        ("system_datetime".to_owned(), ov(i.system_datetime)),
        ("vendor_datetime".to_owned(), ov(i.vendor_datetime)),
        ("preinstalled".to_owned(), ov(i.preinstalled)),
        ("official".to_owned(), ov(i.official)),
        ("nvidia_setup".to_owned(), ov(i.nvidia_setup)),
        ("nvidia_mode".to_owned(), ov(i.nvidia_mode)),
        ("nvidia_native_gl".to_owned(), ov(i.nvidia_native_gl)),
        ("job".to_owned(), ov(i.job)),
    ])
}

fn build_dict(b: ImageBuild) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("type".to_owned(), ov(b.kind)),
        ("version".to_owned(), ov(b.version)),
        ("android".to_owned(), ov(b.android)),
        ("datetime".to_owned(), ov(b.datetime)),
        ("size".to_owned(), ov(b.size)),
    ])
}

/// `CheckImages`' reply: `vendor` and `installed` are empty dicts when unknown.
fn offer_dict(o: ImageOffer) -> HashMap<String, OwnedValue> {
    let system: Vec<HashMap<String, OwnedValue>> = o.system.into_iter().map(build_dict).collect();
    let or_empty = |b: Option<ImageBuild>| b.map(build_dict).unwrap_or_default();
    HashMap::from([
        ("system".to_owned(), ov(system)),
        ("vendor".to_owned(), ov(or_empty(o.vendor))),
        ("installed".to_owned(), ov(or_empty(o.installed))),
        ("update".to_owned(), ov(o.update)),
    ])
}

/// `GetNetwork`'s reply (docs/api.md).
fn network_dict(n: Network) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("supported".to_owned(), ov(n.supported)),
        ("reason".to_owned(), ov(n.reason)),
        ("quic_blocked".to_owned(), ov(n.quic_blocked)),
        ("busy".to_owned(), ov(n.busy)),
    ])
}

/// `GetAdb`'s reply (docs/api.md).
fn adb_dict(a: Adb) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("supported".to_owned(), ov(a.supported)),
        ("reason".to_owned(), ov(a.reason)),
        ("address".to_owned(), ov(a.address)),
        ("authorized".to_owned(), ov(a.authorized)),
    ])
}

/// `GetDensity`'s reply (docs/api.md).
fn density_dict(d: Density) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("physical".to_owned(), ov(d.physical)),
        ("override".to_owned(), ov(d.forced)),
    ])
}

/// `GetTuning`'s reply (docs/api.md): the devices' ids and names are two
/// lists in the same order.
fn tuning_dict(t: Tuning) -> HashMap<String, OwnedValue> {
    let list = |pick: fn(&crate::backend::TuningDevice) -> String| -> OwnedValue {
        Value::from(t.devices.iter().map(pick).collect::<Vec<_>>())
            .try_into()
            .expect("strings")
    };
    HashMap::from([
        ("devices".to_owned(), list(|d| d.id.clone())),
        ("device_names".to_owned(), list(|d| d.name.clone())),
        ("supported".to_owned(), ov(t.supported)),
        ("reason".to_owned(), ov(t.reason)),
        ("density".to_owned(), ov(t.density)),
        ("device".to_owned(), ov(t.device)),
        ("reconnect".to_owned(), ov(t.reconnect)),
        ("reconnect_known".to_owned(), ov(t.reconnect_known)),
        ("busy".to_owned(), ov(t.busy)),
    ])
}

/// `SetTuning`'s options: `density` (u), `device` (s), `reconnect` (b).
fn tuning_of(options: HashMap<String, OwnedValue>) -> Result<TuningChange, ApiError> {
    let mut change = TuningChange::default();
    for (key, v) in &options {
        match key.as_str() {
            "density" => {
                change.density = Some(v.downcast_ref::<u32>().map_err(|_| {
                    ApiError::InvalidArgument("density must be an unsigned number (u)".into())
                })?)
            }
            "device" => {
                change.device = Some(
                    v.downcast_ref::<&str>()
                        .map(str::to_owned)
                        .map_err(|_| ApiError::InvalidArgument("device must be a string".into()))?,
                )
            }
            "reconnect" => {
                change.reconnect =
                    Some(v.downcast_ref::<bool>().map_err(|_| {
                        ApiError::InvalidArgument("reconnect must be a boolean".into())
                    })?)
            }
            other => return Err(ApiError::InvalidArgument(format!("unknown option {other}"))),
        }
    }
    Ok(change)
}

/// `GetTranslation`'s reply (docs/api.md): the layers' ids, names, sources
/// and sizes are four lists in the same order.
fn translation_dict(t: Translation) -> HashMap<String, OwnedValue> {
    let list = |pick: fn(&crate::backend::TranslationLayer) -> String| -> OwnedValue {
        Value::from(t.layers.iter().map(pick).collect::<Vec<_>>())
            .try_into()
            .expect("strings")
    };
    let sizes: OwnedValue = Value::from(t.layers.iter().map(|l| l.size).collect::<Vec<_>>())
        .try_into()
        .expect("numbers");
    HashMap::from([
        ("layers".to_owned(), list(|l| l.id.clone())),
        ("names".to_owned(), list(|l| l.name.clone())),
        ("sources".to_owned(), list(|l| l.source.clone())),
        ("sizes".to_owned(), sizes),
        ("supported".to_owned(), ov(t.supported)),
        ("reason".to_owned(), ov(t.reason)),
        ("installed".to_owned(), ov(t.installed)),
        ("recommended".to_owned(), ov(t.recommended)),
        ("android".to_owned(), ov(t.android)),
        ("job".to_owned(), ov(t.job)),
        ("done".to_owned(), ov(t.done)),
        ("total".to_owned(), ov(t.total)),
    ])
}

fn update_dict(u: Update) -> HashMap<String, OwnedValue> {
    HashMap::from([
        ("current".to_owned(), ov(u.current)),
        ("latest".to_owned(), ov(u.latest)),
        ("newer".to_owned(), ov(u.newer)),
        ("url".to_owned(), ov(u.url)),
        ("install".to_owned(), ov(u.install.as_str())),
        ("package".to_owned(), ov(u.package)),
    ])
}

/// `ChangeImages`' options (docs/api.md): every key is optional, and an
/// unknown key or a value of the wrong type is an `InvalidArgument`.
fn change_of(options: HashMap<String, OwnedValue>) -> Result<ImageChange, ApiError> {
    let text = |key: &str, v: &OwnedValue| {
        v.downcast_ref::<&str>()
            .map(str::to_owned)
            .map_err(|_| ApiError::InvalidArgument(format!("{key} must be a string")))
    };
    let flag = |key: &str, v: &OwnedValue| {
        v.downcast_ref::<bool>()
            .map_err(|_| ApiError::InvalidArgument(format!("{key} must be a boolean")))
    };
    let mut change = ImageChange::default();
    for (key, v) in &options {
        match key.as_str() {
            "system_type" => change.system_type = Some(text(key, v)?),
            "system_channel" => change.system_channel = Some(text(key, v)?),
            "vendor_channel" => change.vendor_channel = Some(text(key, v)?),
            "nvidia_mode" => change.nvidia_mode = Some(text(key, v)?),
            "nvidia_native_gl" => change.nvidia_native_gl = Some(flag(key, v)?),
            "update" => change.update = flag(key, v)?,
            other => return Err(ApiError::InvalidArgument(format!("unknown option {other}"))),
        }
    }
    Ok(change)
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

    /// The level belongs to the caller: it ends when the caller leaves
    /// the bus. The watch starts before the change, for a caller that
    /// leaves meanwhile, and replaces the previous caller's only on
    /// success. An empty level needs no watch, and ends the last one.
    async fn set_background(
        &self,
        level: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> Result<(), ApiError> {
        let watcher = header.sender().filter(|_| !level.is_empty()).map(|caller| {
            tokio::spawn(end_with_caller(
                self.backend.clone(),
                conn.clone(),
                OwnedUniqueName::from(caller.to_owned()),
            ))
        });
        match self.backend.set_background(level).await {
            Ok(()) => {
                let old = match watcher {
                    Some(watcher) => self.background_owner.lock().unwrap().replace(watcher),
                    None if level.is_empty() => self.background_owner.lock().unwrap().take(),
                    None => None,
                };
                if let Some(old) = old {
                    old.abort();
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

    async fn get_images(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(images_dict(self.backend.images().await?))
    }

    async fn check_images(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(offer_dict(self.backend.check_images().await?))
    }

    /// Returns once the change has started; `ImagesProgress` and
    /// `ImagesFinished` follow it.
    async fn change_images(&self, options: HashMap<String, OwnedValue>) -> Result<(), ApiError> {
        let change = change_of(options)?;
        Ok(self.backend.change_images(change).await?)
    }

    async fn cancel_images(&self) -> Result<(), ApiError> {
        Ok(self.backend.cancel_images().await?)
    }

    async fn get_network(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(network_dict(self.backend.network().await?))
    }

    /// Returns once done, after the user's password dialog.
    async fn set_quic_blocked(&self, blocked: bool) -> Result<(), ApiError> {
        Ok(self.backend.set_quic_blocked(blocked).await?)
    }

    async fn get_translation(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(translation_dict(self.backend.translation().await?))
    }

    /// Returns once done: after Android stopped, the download and the
    /// user's password dialog. An empty `layer` removes the installed one.
    async fn set_translation(&self, layer: &str) -> Result<(), ApiError> {
        Ok(self.backend.set_translation(layer).await?)
    }

    async fn list_stores(&self) -> Result<Vec<HashMap<String, OwnedValue>>, ApiError> {
        let stores = self.backend.stores().await?;
        Ok(stores.into_iter().map(store_dict).collect())
    }

    /// Returns once done: the download, the check of its signing
    /// certificate, and the install.
    #[zbus(out_args("package"))]
    async fn install_store(&self, id: &str) -> Result<String, ApiError> {
        Ok(self.backend.install_store(id).await?)
    }

    async fn get_adb(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(adb_dict(self.backend.adb().await?))
    }

    /// Android's version, asked over the daemon's adb channel.
    async fn test_adb(&self) -> Result<String, ApiError> {
        Ok(self.backend.test_adb().await?)
    }

    /// Android's own navigation bar, shown or taken away at once.
    async fn set_navigation_bar(&self, shown: bool) -> Result<(), ApiError> {
        Ok(self.backend.set_navigation_bar(shown).await?)
    }

    /// Every finger drawn on Android's screen, or not.
    async fn set_show_touches(&self, shown: bool) -> Result<(), ApiError> {
        Ok(self.backend.set_show_touches(shown).await?)
    }

    /// Android's density as it says it is now, over the adb channel.
    async fn get_density(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(density_dict(self.backend.density().await?))
    }

    /// Android's density, set at once over the adb channel; 0 for the one
    /// it booted with.
    async fn set_density(&self, dpi: u32) -> Result<(), ApiError> {
        Ok(self.backend.set_density(dpi).await?)
    }

    async fn get_tuning(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(tuning_dict(self.backend.tuning().await?))
    }

    /// Returns once done: after Android stopped and the user's password
    /// dialog. Only the options given change.
    async fn set_tuning(&self, options: HashMap<String, OwnedValue>) -> Result<(), ApiError> {
        let change = tuning_of(options)?;
        Ok(self.backend.set_tuning(change).await?)
    }

    /// Whether a newer zx-player is out: the daemon's own, whatever the
    /// backend.
    async fn check_update(&self) -> Result<HashMap<String, OwnedValue>, ApiError> {
        Ok(update_dict(update::check(&Curl).await?))
    }

    #[zbus(signal)]
    async fn apps_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn images_progress(
        emitter: &SignalEmitter<'_>,
        step: &str,
        message: &str,
        done: u64,
        total: u64,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn images_finished(
        emitter: &SignalEmitter<'_>,
        result: &str,
        message: &str,
    ) -> zbus::Result<()>;

    #[zbus(property(emits_changed_signal = "const"))]
    fn backend(&self) -> String {
        self.backend.id().to_owned()
    }

    /// This build's version, so a window can tell a daemon that kept
    /// running through an update of its package.
    #[zbus(property(emits_changed_signal = "const"))]
    fn version(&self) -> String {
        update::CURRENT.to_owned()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn capabilities(&self) -> Vec<String> {
        let mut capabilities = self.backend.capabilities();
        capabilities.push("update".into());
        capabilities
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

    /// How far Android is put to rest for the background: empty,
    /// `muted` or `frozen` (`SetBackground`).
    #[zbus(property)]
    fn background(&self) -> String {
        self.background.borrow().clone()
    }
}

/// Turn backend status changes into `PropertiesChanged`, as the background
/// level's (`Backend::subscribe_background`), and app-set changes
/// (`Backend::subscribe_apps`) into `AppsChanged`.
pub async fn forward_changes(
    conn: Connection,
    mut rx: watch::Receiver<Status>,
    mut apps: watch::Receiver<u64>,
    mut background: watch::Receiver<String>,
) -> zbus::Result<()> {
    let iface_ref = conn
        .object_server()
        .interface::<_, Manager>(OBJECT_PATH)
        .await?;
    let mut prev = rx.borrow_and_update().clone();
    apps.mark_unchanged();
    // A backend without app-change notifications drops its sender at once.
    let mut apps_open = true;
    background.mark_unchanged();
    let mut background_open = true;
    loop {
        tokio::select! {
            r = background.changed(), if background_open => {
                if r.is_err() {
                    background_open = false;
                    continue;
                }
                background.mark_unchanged();
                let iface = iface_ref.get().await;
                iface.background_changed(iface_ref.signal_emitter()).await?;
            }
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

/// Turn `Backend::subscribe_images` events into `ImagesProgress` and
/// `ImagesFinished`. A lagging receiver skips progress, which the next
/// event replaces anyway.
pub async fn forward_images(
    conn: Connection,
    mut events: broadcast::Receiver<ImagesEvent>,
) -> zbus::Result<()> {
    let iface_ref = conn
        .object_server()
        .interface::<_, Manager>(OBJECT_PATH)
        .await?;
    loop {
        let emitter = iface_ref.signal_emitter();
        match events.recv().await {
            Ok(ImagesEvent::Progress {
                step,
                message,
                done,
                total,
            }) => Manager::images_progress(emitter, &step, &message, done, total).await?,
            Ok(ImagesEvent::Finished { result, message }) => {
                Manager::images_finished(emitter, &result, &message).await?
            }
            Err(broadcast::error::RecvError::Lagged(n)) => warn!("{n} images events skipped"),
            Err(broadcast::error::RecvError::Closed) => return Ok(()),
        }
    }
}

/// The daemon's life after its start: until `shutdown` (a signal) ends it
/// well, or a signal forwarder ends, which is an error for `main` to
/// leave with. Without the forwarders no client hears of a change, and a
/// daemon that left with 0 then would not be restarted by its unit
/// (`Restart=on-failure`).
///
/// `changes` (`forward_changes`) never ends by itself: the backend keeps
/// the status sender for the daemon's life. `images` (`forward_images`)
/// may, without an error, for a backend that never sends: only its error
/// or panic counts.
pub async fn until_shutdown(
    shutdown: impl std::future::Future<Output = ()>,
    mut changes: JoinHandle<zbus::Result<()>>,
    mut images: JoinHandle<zbus::Result<()>>,
) -> anyhow::Result<()> {
    tokio::pin!(shutdown);
    let mut images_open = true;
    loop {
        tokio::select! {
            _ = &mut shutdown => return Ok(()),
            res = &mut changes => anyhow::bail!("property forwarder exited: {res:?}"),
            res = &mut images, if images_open => match res {
                Ok(Ok(())) => images_open = false,
                res => anyhow::bail!("images signal forwarder exited: {res:?}"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::State;

    #[test]
    fn reads_change_images_options() {
        let options = HashMap::from([
            ("system_type".to_owned(), ov("GAPPS")),
            ("nvidia_native_gl".to_owned(), ov(true)),
            ("update".to_owned(), ov(true)),
        ]);
        let change = change_of(options).unwrap();
        assert_eq!(change.system_type.as_deref(), Some("GAPPS"));
        assert_eq!(change.nvidia_native_gl, Some(true));
        assert!(change.update && change.system_channel.is_none());
        let unknown = HashMap::from([("colour".to_owned(), ov("blue"))]);
        assert!(matches!(
            change_of(unknown),
            Err(ApiError::InvalidArgument(_))
        ));
        let wrong = HashMap::from([("update".to_owned(), ov("yes"))]);
        assert!(matches!(
            change_of(wrong),
            Err(ApiError::InvalidArgument(_))
        ));
    }

    #[test]
    fn images_replies_have_every_key() {
        let i = images_dict(Images::default());
        for key in [
            "initialized",
            "system_type",
            "rom_type",
            "system_channel",
            "vendor_channel",
            "default_system_channel",
            "default_vendor_channel",
            "vendor_type",
            "system_datetime",
            "vendor_datetime",
            "preinstalled",
            "official",
            "nvidia_setup",
            "nvidia_mode",
            "nvidia_native_gl",
            "job",
        ] {
            assert!(i.contains_key(key), "GetImages lacks {key}");
        }
        let offer = offer_dict(ImageOffer {
            system: vec![ImageBuild {
                kind: "GAPPS".into(),
                ..ImageBuild::default()
            }],
            ..ImageOffer::default()
        });
        assert_eq!(offer.len(), 4);
        let vendor = offer["vendor"]
            .downcast_ref::<&zbus::zvariant::Dict>()
            .unwrap();
        assert_eq!(vendor.iter().count(), 0);
    }

    #[test]
    fn store_entries_have_every_key() {
        let s = store_dict(Store {
            id: "fdroid".into(),
            installed: true,
            ..Default::default()
        });
        for key in [
            "id",
            "name",
            "package",
            "summary",
            "source",
            "installed",
            "reason",
            "job",
        ] {
            assert!(s.contains_key(key), "ListStores lacks {key}");
        }
        assert_eq!(s["id"], ov("fdroid"));
        assert_eq!(s["installed"], ov(true));
    }

    #[test]
    fn translation_replies_have_every_key() {
        let t = translation_dict(Translation {
            layers: vec![crate::backend::TranslationLayer {
                id: "libndk".into(),
                size: 7,
                ..Default::default()
            }],
            ..Default::default()
        });
        for key in [
            "supported",
            "reason",
            "installed",
            "recommended",
            "android",
            "layers",
            "names",
            "sources",
            "sizes",
            "job",
            "done",
            "total",
        ] {
            assert!(t.contains_key(key), "GetTranslation lacks {key}");
        }
        assert_eq!(t["layers"].value_signature(), "as");
        assert_eq!(t["sizes"].value_signature(), "at");
    }

    #[test]
    fn adb_replies_have_every_key() {
        let a = adb_dict(Adb::default());
        for key in ["supported", "reason", "address", "authorized"] {
            assert!(a.contains_key(key), "GetAdb lacks {key}");
        }
    }

    #[test]
    fn density_replies_have_every_key() {
        let d = density_dict(Density {
            physical: 240,
            forced: 320,
        });
        assert_eq!(d["physical"].downcast_ref::<u32>().unwrap(), 240);
        assert_eq!(d["override"].downcast_ref::<u32>().unwrap(), 320);
    }

    #[test]
    fn tuning_replies_have_every_key() {
        let t = tuning_dict(Tuning {
            devices: vec![crate::backend::TuningDevice {
                id: "pixel-7-pro".into(),
                name: "Google Pixel 7 Pro".into(),
            }],
            ..Default::default()
        });
        for key in [
            "supported",
            "reason",
            "density",
            "device",
            "devices",
            "device_names",
            "reconnect",
            "reconnect_known",
            "busy",
        ] {
            assert!(t.contains_key(key), "GetTuning lacks {key}");
        }
        assert_eq!(t["devices"].value_signature(), "as");
        assert_eq!(t["density"].value_signature(), "u");
    }

    #[test]
    fn tuning_options_are_checked() {
        let options = |pairs: Vec<(&str, OwnedValue)>| -> HashMap<String, OwnedValue> {
            pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
        };
        let change = tuning_of(options(vec![
            ("density", ov(240u32)),
            ("device", ov("")),
            ("reconnect", ov(true)),
        ]))
        .unwrap();
        assert_eq!(change.density, Some(240));
        assert_eq!(change.device.as_deref(), Some(""));
        assert_eq!(change.reconnect, Some(true));
        assert_eq!(tuning_of(HashMap::new()).unwrap(), TuningChange::default());
        assert!(tuning_of(options(vec![("density", ov("240"))])).is_err());
        assert!(tuning_of(options(vec![("dpi", ov(240u32))])).is_err());
    }

    #[test]
    fn network_replies_have_every_key() {
        let n = network_dict(Network::default());
        for key in ["supported", "reason", "quic_blocked", "busy"] {
            assert!(n.contains_key(key), "GetNetwork lacks {key}");
        }
        assert_eq!(n.len(), 4);
    }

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

    fn ends_with(res: zbus::Result<()>) -> JoinHandle<zbus::Result<()>> {
        tokio::spawn(async move { res })
    }
    fn never_ends() -> JoinHandle<zbus::Result<()>> {
        tokio::spawn(std::future::pending())
    }
    fn failure() -> zbus::Result<()> {
        Err(zbus::Error::Failure("gone".into()))
    }

    #[tokio::test]
    async fn a_signal_ends_the_daemon_well() {
        assert!(until_shutdown(async {}, never_ends(), never_ends())
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn the_property_forwarders_end_is_a_failure() {
        let pending = std::future::pending::<()>;
        for res in [failure(), Ok(())] {
            let e = until_shutdown(pending(), ends_with(res), never_ends())
                .await
                .unwrap_err();
            assert!(e.to_string().contains("property forwarder"), "{e}");
        }
        let panics = tokio::spawn(async { panic!("forwarder") });
        assert!(until_shutdown(pending(), panics, never_ends())
            .await
            .is_err());
    }

    #[tokio::test]
    async fn the_images_forwarder_may_end_but_not_fail() {
        let pending = std::future::pending::<()>;
        let e = until_shutdown(pending(), never_ends(), ends_with(failure()))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("images"), "{e}");
        let panics = tokio::spawn(async { panic!("forwarder") });
        assert!(until_shutdown(pending(), never_ends(), panics)
            .await
            .is_err());

        // A backend without images: its forwarder ends at once, and the
        // daemon lives on until the signal.
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let images = ends_with(Ok(()));
        let run = tokio::spawn(until_shutdown(
            async {
                stopped.await.ok();
            },
            never_ends(),
            images,
        ));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!run.is_finished());
        stop.send(()).unwrap();
        assert!(run.await.unwrap().is_ok());
    }
}
