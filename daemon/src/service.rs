//! Our D-Bus interface (docs/api.md), forwarding to a `dyn Backend`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use tokio::sync::watch;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{interface, Connection};

use crate::api::OBJECT_PATH;
use crate::backend::{self, AppInfo, Backend, Status};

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
            E::Failed(_) => ApiError::Failed(msg),
        }
    }
}

pub struct Manager {
    backend: Arc<dyn Backend>,
    rx: watch::Receiver<Status>,
}

impl Manager {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        let rx = backend.subscribe();
        Self { backend, rx }
    }
}

fn ov<'a>(v: impl Into<Value<'a>>) -> OwnedValue {
    v.into()
        .try_to_owned()
        .expect("plain values never contain fds")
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
        let mut out: HashMap<String, OwnedValue> =
            st.details.into_iter().map(|(k, v)| (k, ov(v))).collect();
        out.insert("state".into(), ov(st.state.as_str()));
        out.insert("ready".into(), ov(st.ready));
        out.insert("last_error".into(), ov(st.last_error));
        out.insert("backend".into(), ov(self.backend.id()));
        Ok(out)
    }

    async fn start(&self) -> Result<(), ApiError> {
        Ok(self.backend.start().await?)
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

    async fn launch_app(&self, package: String) -> Result<(), ApiError> {
        Ok(self.backend.launch_app(&package).await?)
    }

    async fn install_apk(&self, path: String) -> Result<(), ApiError> {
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
}

/// Turn backend status changes into `PropertiesChanged`.
pub async fn forward_changes(
    conn: Connection,
    mut rx: watch::Receiver<Status>,
) -> zbus::Result<()> {
    let iface_ref = conn
        .object_server()
        .interface::<_, Manager>(OBJECT_PATH)
        .await?;
    let mut prev = rx.borrow_and_update().clone();
    while rx.changed().await.is_ok() {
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
        prev = cur;
    }
    Ok(())
}
