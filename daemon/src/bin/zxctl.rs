//! zxctl: minimal manual-test client for zx-playerd.
//!
//!     zxctl status
//!     zxctl start [--timeout <s>]   # waits for Ready (default 60 s)
//!     zxctl start --display <name>  # on a Wayland socket of the user's (StartOn),
//!                                   # held until ^C: the session is the caller's
//!     zxctl stop
//!     zxctl apps [--json] [--cached]  # --cached: from the launcher entries, never waking Android
//!     zxctl launch <package>
//!     zxctl install <apk>           # relative paths are made absolute here
//!     zxctl remove <package>        # waits for the answer in Android's uninstall dialog
//!     zxctl watch                   # property changes and AppsChanged, until ^C

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::time::{timeout_at, Instant};

use serde::Serialize;
use zbus::zvariant::{Array, OwnedValue, Value};
use zbus::Connection;

use zxplayer::api::ManagerProxy;

const USAGE: &str = "usage: zxctl status | start [--timeout <s>] [--display <name>] | stop \
                     | apps [--json] [--cached] | launch <package> | install <apk> \
                     | remove <package> | watch";
const DEFAULT_START_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
struct Args {
    cmd: String,
    /// The package or APK path of `launch` / `install` / `remove`.
    operand: Option<String>,
    json: bool,
    /// `apps` from ListCachedApps.
    cached: bool,
    timeout: Duration,
    /// `start` on this Wayland socket (StartOn).
    display: Option<String>,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut words = Vec::new();
    let mut json = false;
    let mut cached = false;
    let mut timeout = DEFAULT_START_TIMEOUT;
    let mut display = None;
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--cached" => cached = true,
            "--timeout" => {
                let v = it.next().ok_or("--timeout needs a value in seconds")?;
                let secs: u64 = v
                    .parse()
                    .map_err(|_| format!("--timeout: not a number of seconds: {v}"))?;
                timeout = Duration::from_secs(secs);
            }
            "--display" => {
                let v = it.next().ok_or("--display needs a Wayland socket name")?;
                display = Some(v.clone());
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            word => words.push(word.to_owned()),
        }
    }
    let mut words = words.into_iter();
    let cmd = words.next().ok_or("missing command")?;
    let operand = words.next();
    if let Some(extra) = words.next() {
        return Err(format!("unexpected argument {extra}"));
    }
    if display.is_some() && cmd != "start" {
        return Err("--display goes with start only".into());
    }
    match (cmd.as_str(), &operand) {
        ("status" | "start" | "stop" | "apps" | "watch", None)
        | ("launch" | "install" | "remove", Some(_)) => Ok(Args {
            cmd,
            operand,
            json,
            cached,
            timeout,
            display,
        }),
        ("launch" | "remove", None) => Err(format!("{cmd} needs a package name")),
        ("install", None) => Err("install needs the path of an APK".into()),
        ("status" | "start" | "stop" | "apps" | "watch", Some(extra)) => {
            Err(format!("unexpected argument {extra}"))
        }
        (other, _) => Err(format!("unknown command {other}")),
    }
}

/// The daemon runs in another directory, so send it an absolute path.
fn absolute_apk_path(raw: &str) -> Result<String, String> {
    let path = std::path::absolute(Path::new(raw)).map_err(|e| format!("{raw}: {e}"))?;
    path.into_os_string()
        .into_string()
        .map_err(|p| format!("{}: the path is not valid UTF-8", p.to_string_lossy()))
}

enum Failure {
    Bus(zbus::Error),
    Timeout(String),
    Local(String),
}

impl From<zbus::Error> for Failure {
    fn from(e: zbus::Error) -> Self {
        Failure::Bus(e)
    }
}

async fn timed_out(proxy: &ManagerProxy<'_>, what: &str, limit: Duration) -> Failure {
    let state = proxy.state().await.unwrap_or_else(|_| "unknown".into());
    Failure::Timeout(format!(
        "{what} within {}s; Android may still be booting (state: {state}). \
         Check `zxctl status`, or retry with a larger --timeout.",
        limit.as_secs()
    ))
}

/// Start the session, on `display` if given, and wait until Android is Ready,
/// all within `limit`.
async fn start(
    proxy: &ManagerProxy<'_>,
    limit: Duration,
    display: Option<&str>,
) -> Result<(), Failure> {
    let deadline = Instant::now() + limit;
    // Subscribe before Start so a Ready flip can't be missed.
    let mut ready_changes = proxy.receive_ready_changed().await;

    let call = async {
        match display {
            Some(d) => proxy.start_on(d).await,
            None => proxy.start().await,
        }
    };
    match timeout_at(deadline, call).await {
        Ok(res) => res?,
        Err(_) => return Err(timed_out(proxy, "session did not come up", limit).await),
    }
    if proxy.ready().await? {
        return Ok(());
    }
    loop {
        match timeout_at(deadline, ready_changes.next()).await {
            Ok(Some(change)) => {
                if change.get().await? {
                    return Ok(());
                }
            }
            Ok(None) => {
                return Err(Failure::Bus(zbus::Error::Failure(
                    "daemon went away".into(),
                )))
            }
            Err(_) => return Err(timed_out(proxy, "Android was not ready", limit).await),
        }
    }
}

/// Print property changes and `AppsChanged` as they arrive, until interrupted.
/// Each line starts with the seconds since `watch` started.
async fn watch(proxy: &ManagerProxy<'_>) -> Result<(), Failure> {
    let start = Instant::now();
    let mut apps = proxy.receive_apps_changed().await?;
    // Each property stream yields the current value first.
    let mut state = proxy.receive_state_changed().await;
    let mut ready = proxy.receive_ready_changed().await;
    let mut error = proxy.receive_last_error_changed().await;
    let mut gpu = proxy.receive_gpu_changed().await;
    let mut display = proxy.receive_display_changed().await;
    loop {
        let event = tokio::select! {
            Some(_) = apps.next() => "AppsChanged".to_owned(),
            Some(c) = state.next() => format!("state={}", c.get().await?),
            Some(c) = ready.next() => format!("ready={}", c.get().await?),
            Some(c) = error.next() => format!("last_error={:?}", c.get().await?),
            Some(c) = gpu.next() => format!("gpu={:?}", c.get().await?),
            Some(c) = display.next() => format!("display={:?}", c.get().await?),
            else => {
                return Err(Failure::Bus(zbus::Error::Failure(
                    "daemon went away".into(),
                )))
            }
        };
        println!("{:8.3}  {event}", start.elapsed().as_secs_f64());
    }
}

#[derive(Serialize)]
struct App {
    package: String,
    name: String,
    categories: Vec<String>,
    launchable: bool,
    icon: String,
}

fn get_str(m: &HashMap<String, OwnedValue>, k: &str) -> String {
    m.get(k)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .unwrap_or_default()
        .to_owned()
}

fn get_bool(m: &HashMap<String, OwnedValue>, k: &str) -> bool {
    m.get(k)
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

fn get_strs(m: &HashMap<String, OwnedValue>, k: &str) -> Vec<String> {
    m.get(k)
        .and_then(|v| v.downcast_ref::<&Array>().ok())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.downcast_ref::<&str>().ok().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn display(v: &Value<'_>) -> String {
    match v {
        Value::Str(s) => s.to_string(),
        other => other.to_string(),
    }
}

/// Aligned table: PACKAGE, NAME, LAUNCHER. Every row starts at column 0.
fn format_apps(apps: &[App]) -> String {
    let pw = apps
        .iter()
        .map(|a| a.package.len())
        .max()
        .unwrap_or(0)
        .max(7);
    let nw = apps
        .iter()
        .map(|a| a.name.chars().count())
        .max()
        .unwrap_or(0)
        .max(4);
    let mut out = format!("{:<pw$}  {:<nw$}  LAUNCHER\n", "PACKAGE", "NAME");
    for a in apps {
        let launcher = if a.launchable { "yes" } else { "no" };
        out += &format!("{:<pw$}  {:<nw$}  {launcher}\n", a.package, a.name);
    }
    out
}

async fn run(args: &Args) -> Result<(), Failure> {
    let conn = Connection::session().await?;
    let proxy = ManagerProxy::new(&conn).await?;
    let json = args.json;
    match args.cmd.as_str() {
        "status" => {
            let status: BTreeMap<_, _> = proxy.get_status().await?.into_iter().collect();
            let width = status.keys().map(String::len).max().unwrap_or(0);
            for (k, v) in &status {
                println!("{k:<width$}  {}", display(v));
            }
        }
        "start" => {
            start(&proxy, args.timeout, args.display.as_deref()).await?;
            println!("running, ready");
            if let Some(d) = &args.display {
                // StartOn's session is ours: it stops when this connection closes.
                eprintln!("zxctl: Android draws on {d} while zxctl runs; ^C stops it");
                tokio::signal::ctrl_c()
                    .await
                    .map_err(|e| Failure::Local(e.to_string()))?;
                eprintln!("zxctl: leaving, so the daemon stops Android");
            }
        }
        "stop" => {
            proxy.stop().await?;
            println!("stopped");
        }
        "apps" => {
            let dicts = if args.cached {
                proxy.list_cached_apps().await?
            } else {
                proxy.list_apps().await?
            };
            let apps: Vec<App> = dicts
                .iter()
                .map(|m| App {
                    package: get_str(m, "package"),
                    name: get_str(m, "name"),
                    categories: get_strs(m, "categories"),
                    launchable: get_bool(m, "launchable"),
                    icon: get_str(m, "icon"),
                })
                .collect();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&apps).expect("serializable")
                );
            } else {
                print!("{}", format_apps(&apps));
            }
        }
        "launch" => {
            let package = args.operand.as_deref().expect("checked by parse_args");
            proxy.launch_app(package).await?;
            println!("launched {package}");
        }
        "install" => {
            let raw = args.operand.as_deref().expect("checked by parse_args");
            let path = absolute_apk_path(raw).map_err(Failure::Local)?;
            let package = proxy.install_apk(&path).await?;
            println!("installed {package} from {path}");
        }
        "remove" => {
            let package = args.operand.as_deref().expect("checked by parse_args");
            eprintln!("zxctl: answer Android's uninstall dialog for {package} (up to 5 min)");
            proxy.remove_app(package).await?;
            println!("removed {package}");
        }
        "watch" => watch(&proxy).await?,
        _ => unreachable!(),
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("zxctl: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Bus(zbus::Error::MethodError(name, msg, _))) => {
            let short = name.rsplit('.').next().unwrap_or(name.as_str()).to_owned();
            eprintln!("zxctl: {short}: {}", msg.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(Failure::Bus(e)) => {
            eprintln!("zxctl: {e}");
            ExitCode::FAILURE
        }
        Err(Failure::Timeout(msg)) => {
            eprintln!("zxctl: Timeout: {msg}");
            ExitCode::FAILURE
        }
        Err(Failure::Local(msg)) => {
            eprintln!("zxctl: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(package: &str, name: &str, launchable: bool) -> App {
        App {
            package: package.into(),
            name: name.into(),
            categories: vec![],
            launchable,
            icon: String::new(),
        }
    }

    fn args(a: &[&str]) -> Result<Args, String> {
        parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn parses_start_timeout() {
        assert_eq!(args(&["start"]).unwrap().timeout, DEFAULT_START_TIMEOUT);
        let a = args(&["start", "--timeout", "120"]).unwrap();
        assert_eq!(
            (a.cmd.as_str(), a.timeout),
            ("start", Duration::from_secs(120))
        );
        assert!(args(&["start", "--timeout"]).is_err());
        assert!(args(&["start", "--timeout", "soon"]).is_err());
        assert!(args(&["start", "--bogus"]).is_err());
        assert!(args(&["frobnicate"]).is_err());
        assert!(args(&["apps", "--json"]).unwrap().json);
        let a = args(&["apps", "--cached"]).unwrap();
        assert!(a.cached && !a.json);
        assert!(!args(&["apps"]).unwrap().cached);
    }

    #[test]
    fn parses_start_display() {
        assert_eq!(args(&["start"]).unwrap().display, None);
        let a = args(&["start", "--display", "zx-player-1", "--timeout", "30"]).unwrap();
        assert_eq!(
            (a.display.as_deref(), a.timeout),
            (Some("zx-player-1"), Duration::from_secs(30))
        );
        assert!(args(&["start", "--display"]).is_err());
        assert!(args(&["stop", "--display", "zx-player-1"]).is_err());
    }

    #[test]
    fn parses_launch_and_install_operands() {
        let a = args(&["launch", "org.example.app"]).unwrap();
        assert_eq!(
            (a.cmd.as_str(), a.operand.as_deref()),
            ("launch", Some("org.example.app"))
        );
        let a = args(&["install", "My App (1).apk"]).unwrap();
        assert_eq!(a.operand.as_deref(), Some("My App (1).apk"));
        assert!(args(&["launch"]).is_err());
        assert!(args(&["install"]).is_err());
        assert!(args(&["install", "a.apk", "b.apk"]).is_err());
        assert!(args(&["status", "extra"]).is_err());
        assert_eq!(args(&["status"]).unwrap().operand, None);

        let a = args(&["remove", "org.example.app"]).unwrap();
        assert_eq!(a.operand.as_deref(), Some("org.example.app"));
        assert!(args(&["remove"]).is_err());
        assert_eq!(args(&["watch"]).unwrap().operand, None);
        assert!(args(&["watch", "extra"]).is_err());
    }

    #[test]
    fn install_paths_become_absolute() {
        let cwd = std::env::current_dir().unwrap();
        let rel = absolute_apk_path("my apps/My App.apk").unwrap();
        assert_eq!(Path::new(&rel), cwd.join("my apps/My App.apk"));
        assert_eq!(absolute_apk_path("/tmp/x y.apk").unwrap(), "/tmp/x y.apk");
        assert!(absolute_apk_path("").is_err());
    }

    #[test]
    fn apps_table_is_aligned_without_leading_markers() {
        let out = format_apps(&[
            app("org.example.service", "Service", false),
            app("com.android.settings", "Settings", true),
        ]);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("PACKAGE "));
        assert!(lines[1].starts_with("org.example.service "));
        assert!(lines[2].starts_with("com.android.settings "));
        // NAME and LAUNCHER columns start at the same offset on every row.
        let name_col = lines[0].find("NAME").unwrap();
        let launcher_col = lines[0].find("LAUNCHER").unwrap();
        assert_eq!(lines[1].find("Service").unwrap(), name_col);
        assert_eq!(lines[2].find("Settings").unwrap(), name_col);
        assert!(lines[1][launcher_col..].starts_with("no"));
        assert!(lines[2][launcher_col..].starts_with("yes"));
    }
}
