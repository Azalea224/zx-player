//! Running the `waydroid` CLI safely and parsing its output.
//!
//! Hazards (docs/waydroid-integration.md §3, §6.8):
//! * Most failures exit 0, so we scan the log lines for known errors. Waydroid
//!   logs to stderr and prints data to stdout.
//! * Binder lookups can retry for ~1000 s, so every call has a timeout and runs in
//!   its own process group, which is SIGKILLed on timeout.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nix::sys::signal::{killpg, Signal};
use nix::unistd::Pid;
use tokio::process::Command;

use crate::backend::{AppInfo, Error};

const LAUNCHER_CATEGORY: &str = "android.intent.category.LAUNCHER";

/// Known error strings Waydroid logs while still exiting 0, with the message to
/// report instead of the log line itself (if any).
const KNOWN_ERRORS: &[(&str, ErrorKind, Option<&str>)] = &[
    ("WayDroid session is stopped", ErrorKind::NotRunning, None),
    // `app launch|intent` found no session and tried to become one
    // (app_manager.py:70-72).
    (
        "Starting waydroid session",
        ErrorKind::NotRunning,
        Some("Waydroid session is not running"),
    ),
    (
        "Waydroid is not initialized",
        ErrorKind::NotInitialized,
        None,
    ),
    (
        "Failed to access IPlatform service",
        ErrorKind::Failed,
        None,
    ),
    ("Failed to uninstall package", ErrorKind::Failed, None),
    // A binder call into Android failed or raised (tools/interfaces/IPlatform.py).
    ("Failed with code", ErrorKind::Failed, None),
    ("Sending reply failed", ErrorKind::Failed, None),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    NotRunning,
    NotInitialized,
    Failed,
}

/// Output of a CLI call, split into Waydroid log lines and data lines.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CliOutput {
    pub logs: Vec<String>,
    pub data: Vec<String>,
}

/// Locate `waydroid` on `PATH`.
pub fn find_waydroid() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("waydroid"))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Run `waydroid <args>` with extra env vars and a hard timeout.
pub async fn run(
    waydroid: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
    timeout: Duration,
) -> Result<CliOutput, Error> {
    let mut cmd = Command::new(waydroid);
    cmd.args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);

    let child = cmd
        .spawn()
        .map_err(|e| Error::Failed(format!("spawning waydroid: {e}")))?;
    let pgid = child.id();

    let out = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(res) => res.map_err(|e| Error::Failed(format!("waiting for waydroid: {e}")))?,
        Err(_) => {
            if let Some(pgid) = pgid {
                // Child is the group leader (process_group(0)), so pgid == pid.
                let _ = killpg(Pid::from_raw(pgid as i32), Signal::SIGKILL);
            }
            return Err(Error::Timeout(format!(
                "`waydroid {}` timed out after {}s",
                args.join(" "),
                timeout.as_secs()
            )));
        }
    };

    let stderr = String::from_utf8_lossy(&out.stderr);
    let parsed = parse_output(&String::from_utf8_lossy(&out.stdout), &stderr);
    check_errors(&parsed)?;
    if !out.status.success() {
        return Err(Error::Failed(format!(
            "`waydroid {}` exited with {}: {}",
            args.join(" "),
            out.status,
            failure_detail(&parsed, &stderr)
        )));
    }
    Ok(parsed)
}

/// Why a CLI call exited non-zero. An uncaught exception is logged as
/// `ERROR: <exception>` and followed by a "See also" line (tools/__init__.py:151-169),
/// so prefer that line over the last one.
fn failure_detail<'a>(out: &'a CliOutput, stderr: &'a str) -> &'a str {
    out.logs
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("ERROR: "))
        .or_else(|| out.logs.last().map(String::as_str))
        .or_else(|| stderr.lines().last())
        .unwrap_or("")
}

/// A Waydroid log line looks like `[HH:MM:SS] message` (tools/helpers/logging.py:69).
fn strip_log_prefix(line: &str) -> Option<&str> {
    let b = line.as_bytes();
    let is_ts = b.len() >= 10
        && b[0] == b'['
        && b[3] == b':'
        && b[6] == b':'
        && b[9] == b']'
        && [1, 2, 4, 5, 7, 8].iter().all(|&i| b[i].is_ascii_digit());
    is_ts.then(|| line[10..].trim_start())
}

pub fn split_output(stdout: &str) -> CliOutput {
    let mut out = CliOutput::default();
    for line in stdout.lines() {
        match strip_log_prefix(line) {
            Some(msg) => out.logs.push(msg.to_owned()),
            None => out.data.push(line.to_owned()),
        }
    }
    out
}

/// Waydroid's log handler is a `logging.StreamHandler` created without a
/// stream, which writes to stderr (tools/helpers/logging.py:11-29,67-71).
/// Data comes from `print`, on stdout. So log lines are taken from both
/// streams, data lines from stdout only.
fn parse_output(stdout: &str, stderr: &str) -> CliOutput {
    let mut out = split_output(stdout);
    out.logs.extend(
        stderr
            .lines()
            .filter_map(strip_log_prefix)
            .map(str::to_owned),
    );
    out
}

fn check_errors(out: &CliOutput) -> Result<(), Error> {
    // Printed without a log prefix before any action runs, exit 0
    // (tools/__init__.py:52-55), so it shows up as a data line.
    if let Some(line) = out
        .data
        .iter()
        .find(|l| l.starts_with("Waydroid is not initialized"))
    {
        return Err(Error::NotInitialized(line.clone()));
    }
    // The first known error decides the kind. A binder failure is followed by
    // the action's own line (`Failed with code: -3`, then `Failed to uninstall
    // package: …`), so report every matching line.
    let mut first = None;
    let mut lines = Vec::new();
    for log in &out.logs {
        if let Some((_, kind, message)) = KNOWN_ERRORS
            .iter()
            .find(|(needle, _, _)| log.contains(needle))
        {
            first.get_or_insert((*kind, *message));
            lines.push(log.as_str());
        }
    }
    let Some((kind, message)) = first else {
        return Ok(());
    };
    let msg = message.map_or_else(|| lines.join("; "), str::to_owned);
    Err(match kind {
        ErrorKind::NotRunning => Error::NotRunning(msg),
        ErrorKind::NotInitialized => Error::NotInitialized(msg),
        ErrorKind::Failed => Error::Failed(msg),
    })
}

/// Parse `waydroid app list` data lines (tools/actions/app_manager.py:105-109):
///
/// ```text
/// Name: <name>
/// packageName: <pkg>
/// categories:
/// \t<category>
/// ```
pub fn parse_app_list(data: &[String]) -> Vec<AppInfo> {
    let mut apps: Vec<AppInfo> = Vec::new();
    for line in data {
        if let Some(name) = line.strip_prefix("Name: ") {
            apps.push(AppInfo {
                name: name.to_owned(),
                ..Default::default()
            });
        } else if let Some(pkg) = line.strip_prefix("packageName: ") {
            if let Some(app) = apps.last_mut() {
                app.package = pkg.trim().to_owned();
            }
        } else if let Some(cat) = line.strip_prefix('\t') {
            if let Some(app) = apps.last_mut() {
                let cat = cat.trim();
                app.launchable |= cat == LAUNCHER_CATEGORY;
                app.categories.push(cat.to_owned());
            }
        }
        // "categories:" header and blank lines carry no data.
    }
    apps.retain(|a| !a.package.is_empty());
    apps
}

/// `waydroid prop get` prints the bare value (or nothing).
pub fn prop_value(out: &CliOutput) -> String {
    out.data
        .iter()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_logs_from_data() {
        let out =
            split_output("[12:00:01] Failed to get service waydroidplatform, trying again...\n1\n");
        assert_eq!(
            out.logs,
            vec!["Failed to get service waydroidplatform, trying again..."]
        );
        assert_eq!(out.data, vec!["1"]);
        assert_eq!(prop_value(&out), "1");
    }

    /// `run` with a shell script standing in for `waydroid`, so both streams are real.
    async fn run_sh(script: &str) -> Result<CliOutput, Error> {
        run(
            Path::new("/bin/sh"),
            &["-c", script],
            &[],
            Duration::from_secs(10),
        )
        .await
    }

    #[tokio::test]
    async fn reads_log_lines_from_stderr_and_data_from_stdout() {
        // `waydroid app remove` when Android rejects it: two log lines, exit 0.
        let err = run_sh(
            "echo '[10:00:00] Failed with code: -3' >&2; \
             echo '[10:00:00] Failed to uninstall package: org.example.app' >&2",
        )
        .await
        .unwrap_err();
        match err {
            Error::Failed(msg) => assert_eq!(
                msg,
                "Failed with code: -3; Failed to uninstall package: org.example.app"
            ),
            other => panic!("expected Failed, got {other:?}"),
        }

        let err = run_sh("echo '[10:00:00] WayDroid session is stopped' >&2")
            .await
            .unwrap_err();
        assert!(matches!(err, Error::NotRunning(_)), "{err:?}");

        let out = run_sh(
            "echo 'Name: Settings'; echo 'packageName: com.android.settings'; \
             echo '[10:00:00] Failed to get service waydroidplatform, trying again...' >&2",
        )
        .await
        .unwrap();
        assert_eq!(
            out.data,
            ["Name: Settings", "packageName: com.android.settings"]
        );
        assert_eq!(out.logs.len(), 1);
    }

    #[tokio::test]
    async fn exit_1_reports_the_error_line_from_stderr() {
        let err = run_sh(
            "echo '[10:00:00] ERROR: [Errno 13] Permission denied' >&2; \
             echo '[10:00:00] See also: <https://github.com/waydroid>' >&2; \
             echo \"Use '--details-to-stdout' to get more details:\"; exit 1",
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, Error::Failed(m) if m.ends_with(": [Errno 13] Permission denied")),
            "{err:?}"
        );
    }

    #[test]
    fn detects_stopped_session_despite_exit_0() {
        let out = split_output("[09:15:42] WayDroid session is stopped\n");
        assert!(matches!(check_errors(&out), Err(Error::NotRunning(_))));
    }

    #[test]
    fn failure_detail_prefers_the_error_line() {
        let out = split_output(
            "[10:00:00] ERROR: [Errno 13] Permission denied: '/x/base.apk'\n\
             [10:00:00] See also: <https://github.com/waydroid>\n\
             Use '--details-to-stdout' to get more details:\n",
        );
        assert_eq!(
            failure_detail(&out, ""),
            "[Errno 13] Permission denied: '/x/base.apk'"
        );
        let plain = split_output("[10:00:00] something else\n");
        assert_eq!(failure_detail(&plain, "err"), "something else");
        assert_eq!(failure_detail(&CliOutput::default(), "a\nb"), "b");
    }

    #[test]
    fn launch_without_session_is_not_running() {
        // What `app launch` prints when it finds no session and its own session
        // start then stops at the (deliberately missing) Wayland socket.
        let out = split_output(
            "[10:00:00] Starting waydroid session\n\
             [10:00:00] Wayland socket '/dev/null/x' doesn't exist; are you running a Wayland compositor?\n",
        );
        match check_errors(&out) {
            Err(Error::NotRunning(msg)) => assert_eq!(msg, "Waydroid session is not running"),
            other => panic!("expected NotRunning, got {other:?}"),
        }
    }

    #[test]
    fn binder_failures_are_errors() {
        for line in [
            "[10:00:00] Failed with code: -1",
            "[10:00:00] Sending reply failed",
        ] {
            let out = split_output(line);
            assert!(
                matches!(check_errors(&out), Err(Error::Failed(_))),
                "{line}"
            );
        }
        // Retries while Android boots are not errors.
        let out =
            split_output("[10:00:00] Failed to get service waydroidplatform, trying again...");
        assert!(check_errors(&out).is_ok());
    }

    #[test]
    fn detects_unprefixed_not_initialized() {
        let out = split_output("Waydroid is not initialized, run \"waydroid init\"\n");
        assert!(out.logs.is_empty());
        assert!(matches!(check_errors(&out), Err(Error::NotInitialized(_))));
    }

    #[test]
    fn parses_app_list() {
        let text = "Name: Settings\npackageName: com.android.settings\ncategories:\n\tandroid.intent.category.LAUNCHER\n\
                    Name: Service Thing\npackageName: org.example.svc\ncategories:\n\
                    Name: Files: Pro\npackageName: org.example.files\ncategories:\n\tandroid.intent.category.DEFAULT\n\tandroid.intent.category.LAUNCHER\n";
        let apps = parse_app_list(&split_output(text).data);
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0].package, "com.android.settings");
        assert!(apps[0].launchable);
        assert_eq!(apps[1].name, "Service Thing");
        assert!(!apps[1].launchable);
        assert!(apps[1].categories.is_empty());
        assert_eq!(apps[2].name, "Files: Pro");
        assert_eq!(apps[2].categories.len(), 2);
        assert!(apps[2].launchable);
    }

    #[test]
    fn non_timestamp_brackets_are_data() {
        let out = split_output("[not a log] value\n");
        assert!(out.logs.is_empty());
        assert_eq!(out.data.len(), 1);
    }
}
