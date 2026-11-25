//! zxctl: minimal manual-test client for zx-playerd.
//!
//!     zxctl status
//!     zxctl start
//!     zxctl stop
//!     zxctl apps [--json]

use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;

use serde::Serialize;
use zbus::zvariant::{Array, OwnedValue, Value};
use zbus::Connection;

use zxplayer::api::ManagerProxy;

const USAGE: &str = "usage: zxctl <status|start|stop|apps [--json]>";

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

async fn run(cmd: &str, json: bool) -> zbus::Result<()> {
    let conn = Connection::session().await?;
    let proxy = ManagerProxy::new(&conn).await?;
    match cmd {
        "status" => {
            let status: BTreeMap<_, _> = proxy.get_status().await?.into_iter().collect();
            let width = status.keys().map(String::len).max().unwrap_or(0);
            for (k, v) in &status {
                println!("{k:<width$}  {}", display(v));
            }
        }
        "start" => {
            proxy.start().await?;
            println!("running");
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let cmd = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str);
    let Some(cmd @ ("status" | "start" | "stop" | "apps")) = cmd else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(cmd, json).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(zbus::Error::MethodError(name, msg, _)) => {
            let short = name.rsplit('.').next().unwrap_or(name.as_str()).to_owned();
            eprintln!("zxctl: {short}: {}", msg.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("zxctl: {e}");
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
