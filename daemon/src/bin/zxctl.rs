//! zxctl: minimal manual-test client for zx-playerd.
//!
//!     zxctl status
//!     zxctl start [--timeout <s>]   # waits for Ready (default 60 s)
//!     zxctl stop
//!     zxctl apps [--json]

use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::time::{timeout_at, Instant};

use serde::Serialize;
use zbus::zvariant::{Array, OwnedValue, Value};
use zbus::Connection;

use zxplayer::api::ManagerProxy;

const USAGE: &str = "usage: zxctl status | start [--timeout <s>] | stop | apps [--json]";
const DEFAULT_START_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
struct Args {
    cmd: String,
    json: bool,
    timeout: Duration,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut cmd = None;
    let mut json = false;
    let mut timeout = DEFAULT_START_TIMEOUT;
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--timeout" => {
                let v = it.next().ok_or("--timeout needs a value in seconds")?;
                let secs: u64 = v
                    .parse()
                    .map_err(|_| format!("--timeout: not a number of seconds: {v}"))?;
                timeout = Duration::from_secs(secs);
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            word if cmd.is_none() => cmd = Some(word.to_owned()),
            extra => return Err(format!("unexpected argument {extra}")),
        }
    }
    let cmd = cmd.ok_or("missing command")?;
    match cmd.as_str() {
        "status" | "start" | "stop" | "apps" => Ok(Args { cmd, json, timeout }),
        other => Err(format!("unknown command {other}")),
    }
}

enum Failure {
    Bus(zbus::Error),
    Timeout(String),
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

/// Start the session and wait until Android is Ready, all within `limit`.
async fn start(proxy: &ManagerProxy<'_>, limit: Duration) -> Result<(), Failure> {
    let deadline = Instant::now() + limit;
    // Subscribe before Start so a Ready flip can't be missed.
    let mut ready_changes = proxy.receive_ready_changed().await;

    match timeout_at(deadline, proxy.start()).await {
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
            start(&proxy, args.timeout).await?;
            println!("running, ready");
        }
        "stop" => {
            proxy.stop().await?;
            println!("stopped");
        }
        "apps" => {
            let apps: Vec<App> = proxy
                .list_apps()
                .await?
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
