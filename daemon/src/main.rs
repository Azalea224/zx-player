//! zx-playerd: session-bus service exposing io.github.Azalea224.ZxPlayer.

use std::sync::Arc;

use anyhow::Context;
use tokio::signal::unix::{signal, SignalKind};
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use zxplayer::api::{BUS_NAME, OBJECT_PATH};
use zxplayer::backend::Backend;
use zxplayer::service::{self, Manager};
use zxplayer::waydroid::WaydroidBackend;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let backend: Arc<dyn Backend> = Arc::new(
        WaydroidBackend::new()
            .await
            .context("initializing Waydroid backend")?,
    );
    let rx = backend.subscribe();

    let conn = zbus::connection::Builder::session()?
        // A second daemon fails here instead of taking the name over, which
        // would end the installed unit with it (zbus allows both by default).
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, Manager::new(backend.clone()))?
        .build()
        .await
        .with_context(|| format!("claiming {BUS_NAME} on the session bus"))?;
    info!(
        "serving {BUS_NAME} at {OBJECT_PATH} (backend: {}, state: {})",
        backend.id(),
        backend.subscribe().borrow().state.as_str()
    );

    let fwd = tokio::spawn(service::forward_changes(
        conn.clone(),
        rx,
        backend.subscribe_apps(),
        backend.subscribe_background(),
    ));
    let images = tokio::spawn(service::forward_images(
        conn.clone(),
        backend.subscribe_images(),
    ));

    let mut term = signal(SignalKind::terminate())?;
    let shutdown = async {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    };
    // A forwarder's end is a failure, which the unit restarts the daemon
    // after; the new one finds the running session again.
    let res = service::until_shutdown(shutdown, fwd, images).await;
    if let Err(e) = &res {
        error!("{e}");
    }
    // The Waydroid session lives in its own systemd unit and outlives us by design.
    info!("shutting down");
    res
}
