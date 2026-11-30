//! GPU rendering info for `GetStatus` (docs/api.md), so the frontend can warn
//! about CPU rendering.
//!
//! `ro.hardware.egl` / `ro.hardware.vulkan` are read from Android at runtime,
//! not from `/var/lib/waydroid/waydroid_base.prop`. Waydroid only writes them
//! there when it detects something (lxc.py:269-312), and Nvidia is explicitly
//! unsupported (gpu.py:6). Otherwise the image's defaults or `[properties]`
//! overrides apply, and only Android knows the result.
//!
//! Fetched **once per session**, the first time it is `running && ready`. Never
//! while frozen, because `prop get` would thaw the container. Never polled.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::sleep;
use tracing::{info, warn};

use super::readiness::{session_key, PropReader};
use crate::backend::{State, Status, GPU_DETAIL};

/// Also the `Gpu` property (docs/api.md).
pub const GPU: &str = GPU_DETAIL;
pub const GPU_EGL: &str = "gpu_egl";
pub const GPU_VULKAN: &str = "gpu_vulkan";
pub const GPU_KEYS: &[&str] = &[GPU, GPU_EGL, GPU_VULKAN];

const ATTEMPTS: u32 = 3;

/// Driver names that mean CPU rendering.
const SOFTWARE_DRIVERS: &[&str] = &["swiftshader", "pastel", "lavapipe", "llvmpipe"];

fn is_software(driver: &str) -> bool {
    let d = driver.to_ascii_lowercase();
    SOFTWARE_DRIVERS.iter().any(|s| d.contains(s))
}

/// Classify the rendering path from the two props:
/// * `hardware`: GLES and (if present) Vulkan use a GPU driver
/// * `software`: GLES renders on the CPU (with `egl=angle`, GLES runs on top
///   of Vulkan, so the Vulkan driver decides)
/// * `mixed`: GLES on the GPU but Vulkan on the CPU
/// * `unknown`: no GLES driver information
pub fn classify(egl: &str, vulkan: &str) -> &'static str {
    let gles = if egl.eq_ignore_ascii_case("angle") {
        vulkan
    } else {
        egl
    };
    if gles.is_empty() {
        return if is_software(vulkan) {
            "software"
        } else {
            "unknown"
        };
    }
    if is_software(gles) {
        "software"
    } else if !vulkan.is_empty() && is_software(vulkan) {
        "mixed"
    } else {
        "hardware"
    }
}

/// Publish GPU info into `details` if the status still describes `key`'s session.
fn publish(tx: &watch::Sender<Status>, key: &Option<String>, egl: &str, vulkan: &str) {
    let class = classify(egl, vulkan);
    tx.send_if_modified(|s| {
        if session_key(s) != *key {
            return false;
        }
        info!("GPU: egl={egl:?} vulkan={vulkan:?} -> {class}");
        s.details.insert(GPU_EGL.into(), egl.into());
        s.details.insert(GPU_VULKAN.into(), vulkan.into());
        s.details.insert(GPU.into(), class.into());
        true
    });
}

pub async fn run(tx: watch::Sender<Status>, props: Arc<dyn PropReader>, retry_delay: Duration) {
    let mut rx = tx.subscribe();
    // Session we already fetched for (or gave up on).
    let mut done_for: Option<String> = None;
    let mut attempts = 0;
    loop {
        let st = rx.borrow_and_update().clone();
        let key = session_key(&st);
        if key != done_for && key.is_some() && st.state == State::Running && st.ready {
            let egl = props.get_prop(&st, "ro.hardware.egl").await;
            let vulkan = props.get_prop(&st, "ro.hardware.vulkan").await;
            match (egl, vulkan) {
                (Ok(egl), Ok(vulkan)) => {
                    publish(&tx, &key, &egl, &vulkan);
                    done_for = key;
                    attempts = 0;
                }
                (Err(e), _) | (_, Err(e)) => {
                    attempts += 1;
                    if attempts >= ATTEMPTS {
                        warn!("giving up on GPU info for this session: {e}");
                        done_for = key;
                        attempts = 0;
                    } else {
                        tokio::select! {
                            _ = sleep(retry_delay) => {}
                            r = rx.changed() => if r.is_err() { return },
                        }
                    }
                    continue;
                }
            }
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Error;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[test]
    fn classifies_known_setups() {
        // (egl, vulkan, expected)
        let cases = [
            ("angle", "pastel", "software"), // the Nvidia machine
            ("swiftshader", "", "software"), // Waydroid's own no-DRI fallback
            ("angle", "lavapipe", "software"),
            ("mesa", "radeon", "hardware"),
            ("mesa", "intel", "hardware"),
            ("mesa", "", "hardware"),
            ("angle", "radeon", "hardware"),
            ("mesa", "pastel", "mixed"),
            ("", "", "unknown"),
            ("angle", "", "unknown"),
            ("", "swiftshader", "software"),
        ];
        for (egl, vk, want) in cases {
            assert_eq!(classify(egl, vk), want, "egl={egl:?} vulkan={vk:?}");
        }
    }

    #[derive(Default)]
    struct FakeProps {
        calls: Mutex<Vec<String>>,
        fail: bool,
    }

    #[async_trait]
    impl PropReader for FakeProps {
        async fn get_prop(&self, _st: &Status, key: &str) -> Result<String, Error> {
            self.calls.lock().unwrap().push(key.to_owned());
            if self.fail {
                return Err(Error::Timeout("fake".into()));
            }
            let values = HashMap::from([
                ("ro.hardware.egl", "angle"),
                ("ro.hardware.vulkan", "pastel"),
            ]);
            Ok(values.get(key).copied().unwrap_or("").to_owned())
        }
    }

    fn session(state: State, ready: bool, pid: &str) -> Status {
        let mut st = Status {
            state,
            ready,
            ..Default::default()
        };
        st.details.insert("session_pid".into(), pid.into());
        st.details.insert("session_start_usec".into(), "1".into());
        st
    }

    const TICK: Duration = Duration::from_millis(10);

    fn spawn(st: Status, props: Arc<FakeProps>) -> watch::Sender<Status> {
        let (tx, _) = watch::channel(st);
        tokio::spawn(run(tx.clone(), props, TICK));
        tx
    }

    #[tokio::test]
    async fn fetches_once_when_running_and_ready() {
        let props = Arc::new(FakeProps::default());
        let tx = spawn(session(State::Running, true, "1"), props.clone());
        let mut rx = tx.subscribe();
        tokio::time::timeout(
            Duration::from_secs(2),
            rx.wait_for(|s| s.details.contains_key(GPU)),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(tx.borrow().details[GPU], "software");
        assert_eq!(tx.borrow().details[GPU_EGL], "angle");

        // Further status changes in the same session (freeze, thaw) never refetch.
        tx.send_modify(|s| s.state = State::Frozen);
        tx.send_modify(|s| s.state = State::Running);
        sleep(TICK * 5).await;
        assert_eq!(props.calls.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn never_fetches_while_frozen_or_before_ready() {
        let props = Arc::new(FakeProps::default());
        let tx = spawn(session(State::Frozen, true, "1"), props.clone());
        sleep(TICK * 5).await;
        tx.send_modify(|s| {
            s.state = State::Running;
            s.ready = false;
        });
        sleep(TICK * 5).await;
        assert!(props.calls.lock().unwrap().is_empty());

        tx.send_modify(|s| s.ready = true);
        let mut rx = tx.subscribe();
        tokio::time::timeout(
            Duration::from_secs(2),
            rx.wait_for(|s| s.details.contains_key(GPU)),
        )
        .await
        .unwrap()
        .unwrap();
    }

    #[tokio::test]
    async fn refetches_for_a_new_session() {
        let props = Arc::new(FakeProps::default());
        let tx = spawn(session(State::Running, true, "1"), props.clone());
        sleep(TICK * 5).await;
        tx.send_replace(session(State::Running, true, "2"));
        let mut rx = tx.subscribe();
        tokio::time::timeout(
            Duration::from_secs(2),
            rx.wait_for(|s| s.details.contains_key(GPU)),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(props.calls.lock().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn gives_up_after_a_few_failures() {
        let props = Arc::new(FakeProps {
            fail: true,
            ..Default::default()
        });
        let tx = spawn(session(State::Running, true, "1"), props.clone());
        sleep(TICK * 20).await;
        // ATTEMPTS attempts, two props each, then silence.
        assert_eq!(props.calls.lock().unwrap().len(), 2 * ATTEMPTS as usize);
        assert!(!tx.borrow().details.contains_key(GPU));
    }
}
