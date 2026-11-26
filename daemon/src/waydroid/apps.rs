//! App operations on a live session (docs/api.md, docs/waydroid-integration.md
//! §6.5, §6.8). Every operation first brings Android to `running && ready`:
//!
//! * **Never start a session.** Anything but `running`/`frozen` with a live
//!   session process is `NotRunning`. `waydroid app launch` would otherwise
//!   *become* the session and block forever (app_manager.py:62-72).
//! * **Unfreeze first**, and don't freeze again afterwards: Android suspends
//!   again on its own once no app window is open.
//! * **Wait for Ready**, like `ListApps`. Before boot completes the platform
//!   service is missing and the package list is partial.

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use tokio::time::Instant;
use tracing::info;

use super::cli::{self, CliOutput};
use crate::backend::{AppInfo, Error, Result, State, Status};

/// What the app operations need from the backend, so tests can fake it.
#[async_trait]
pub trait Host: Send + Sync {
    /// Re-probe, publish and return the status.
    async fn status(&self) -> Status;
    /// Wait until Android is ready or the state leaves `running`.
    async fn wait_ready(&self, limit: Duration) -> Result<Status>;
    /// `ContainerManager.Unfreeze`, without D-Bus-activating the container service.
    async fn unfreeze(&self) -> Result<()>;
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
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// How long to wait for Android to finish booting.
    pub ready: Duration,
    /// Timeout of `waydroid app list`.
    pub list: Duration,
    /// Timeout of `waydroid app launch`.
    pub launch: Duration,
}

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

/// Bring Android to `running && ready` without ever starting a session:
/// unfreeze first, then wait for Ready (at most `t.ready` in total).
pub async fn prepare(host: &dyn Host, t: &Timing) -> Result<Status> {
    let deadline = Instant::now() + t.ready;
    let mut unfreezes = 0;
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
            State::Running if st.ready => return Ok(st),
            State::Running => {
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
pub async fn launch(host: &dyn Host, package: &str, t: &Timing) -> Result<()> {
    check_package_name(package)?;
    let st = prepare(host, t).await?;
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

    env.push((NO_SESSION_WAYLAND.0.into(), NO_SESSION_WAYLAND.1.into()));
    info!("launching {package}");
    host.cli(&["app", "launch", package], &env, t.launch)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    pub const TIMING: Timing = Timing {
        ready: Duration::from_millis(50),
        list: Duration::from_secs(1),
        launch: Duration::from_secs(1),
    };

    #[derive(Debug, Clone, PartialEq)]
    pub enum Call {
        Unfreeze,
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
        pub apps: Mutex<Vec<AppInfo>>,
        pub calls: Mutex<Vec<Call>>,
        /// Keeps the session's XDG_DATA_HOME alive for the test.
        pub xdg: tempfile::TempDir,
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
                apps: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                xdg,
            }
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

        /// Hook for commands other than `app list` (install tests extend this).
        pub async fn run_cli(&self, args: &[&str]) -> Result<CliOutput> {
            match args {
                ["app", "list"] => Ok(self.app_list()),
                ["app", "launch", _] => Ok(CliOutput::default()),
                other => panic!("unexpected CLI call {other:?}"),
            }
        }
    }

    #[async_trait]
    impl Host for Fake {
        async fn status(&self) -> Status {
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

        async fn unfreeze(&self) -> Result<()> {
            self.calls.lock().unwrap().push(Call::Unfreeze);
            let mut st = self.st.lock().unwrap();
            if st.state == State::Frozen {
                st.state = State::Running;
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
            let err = launch(&fake, PKG, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::NotRunning(_)), "{state:?}: {err:?}");
            assert!(fake.calls().is_empty(), "{state:?}: {:?}", fake.calls());
        }
    }

    #[tokio::test]
    async fn launch_while_frozen_unfreezes_first() {
        let fake = Fake::new(State::Frozen, true);
        fake.write_desktop(PKG);
        launch(&fake, PKG, &TIMING).await.unwrap();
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
        launch(&fake, PKG, &TIMING).await.unwrap();
        let calls = fake.calls();
        assert_eq!(calls[0], Call::WaitReady);
        assert_eq!(calls[1].args().unwrap(), ["app", "launch", PKG]);

        let never = Fake::new(State::Running, false);
        never.write_desktop(PKG);
        let err = launch(&never, PKG, &TIMING).await.unwrap_err();
        assert!(matches!(err, Error::Timeout(_)), "{err:?}");
        assert!(never.cli_calls().is_empty());
    }

    #[tokio::test]
    async fn launch_needs_the_session_process() {
        for state in [State::Running, State::Frozen] {
            let fake = Fake::new(state, true);
            fake.write_desktop(PKG);
            fake.session_owned.store(false, Ordering::SeqCst);
            let err = launch(&fake, PKG, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::NotRunning(_)), "{err:?}");
            assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        }
    }

    #[tokio::test]
    async fn launch_runs_with_the_session_env_and_no_wayland() {
        let fake = Fake::new(State::Running, true);
        fake.write_desktop(PKG);
        launch(&fake, PKG, &TIMING).await.unwrap();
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
        let err = launch(&fake, PKG, &TIMING).await.unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)), "{err:?}");
        assert_eq!(fake.cli_calls(), [["app", "list"]]);

        // Installed without a launcher entry: found through the list.
        let fake = Fake::new(State::Running, true);
        fake.add_app(PKG, false);
        launch(&fake, PKG, &TIMING).await.unwrap();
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
            let err = launch(&fake, bad, &TIMING).await.unwrap_err();
            assert!(matches!(err, Error::InvalidArgument(_)), "{bad:?}: {err:?}");
            assert!(fake.calls().is_empty());
        }
        for good in ["android", "com.example.app", "org.Foo_bar.x2", "a.b_"] {
            assert!(valid_package_name(good), "{good}");
        }
        assert!(!valid_package_name(&"a".repeat(256)));
    }
}
