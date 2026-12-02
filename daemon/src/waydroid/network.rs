//! Blocking QUIC for Android (integration doc §6.18). Play's own QUIC
//! client crawls inside Waydroid while TCP is fast (§7, "Play Store
//! downloads over QUIC"), and every QUIC client falls back to TCP when QUIC
//! is blocked. A drop-in for Waydroid's container service adds an nftables
//! table of ours that rejects UDP port 443 from Waydroid's bridge whenever
//! the service starts. It is written, applied and removed as root through
//! `pkexec`, so the user's password agent asks.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nix::sys::signal::{killpg, Signal};
use nix::unistd::Pid;
use tokio::process::Command;

use super::images::find_on_path;
use crate::backend::{Error, Network, Result};

/// Waydroid's bridge: its network script bails out for any other
/// (data/scripts/waydroid-net.sh:7-14).
pub const BRIDGE: &str = "waydroid0";
/// Waydroid's container service, which the drop-in extends.
pub const UNIT: &str = "waydroid-container.service";
/// Where the drop-in goes, beside any other (waydroid-nvidia's).
pub const DROP_IN_DIR: &str = "/etc/systemd/system/waydroid-container.service.d";
pub const DROP_IN_NAME: &str = "zx-player-quic.conf";
/// Our nftables table, in the `inet` family: IPv4 and IPv6.
pub const TABLE: &str = "zx_player";
/// How long the password dialog and the change may take together.
pub const LIMIT: Duration = Duration::from_secs(300);
/// The drop-in's first words, which mark it as ours.
const MARKER: &str = "# Written by zx-player";
/// Where systemd keeps unit files, for the container service.
const UNIT_DIRS: [&str; 3] = [
    "/etc/systemd/system",
    "/usr/lib/systemd/system",
    "/lib/systemd/system",
];

/// Adds the table now, then writes the drop-in and makes systemd read it, so
/// rules nft refuses leave nothing behind. The paths and texts come as
/// arguments, so the script itself never changes: $1 directory, $2 file
/// name, $3 contents, $4 systemctl, $5 nft, $6 rules.
const BLOCK: &str = r#"set -e
"$5" "$6"
mkdir -p "$1"
printf '%s' "$3" > "$1/$2.new"
mv -f "$1/$2.new" "$1/$2"
"$4" daemon-reload"#;

/// Removes the drop-in and the table, and the directory if it was the only
/// file there: $1 directory, $2 file name, $3 systemctl, $4 nft, $5 table.
const UNBLOCK: &str = r#"set -e
rm -f "$1/$2"
rmdir "$1" 2>/dev/null || true
"$3" daemon-reload
"$4" delete table inet "$5" 2>/dev/null || true"#;

/// What blocking QUIC runs, as found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub pkexec: PathBuf,
    pub sh: PathBuf,
    pub systemctl: PathBuf,
    pub nft: PathBuf,
}

/// nft's commands that add the table. `flush` empties it when it was
/// already there, so a second start never adds the rule twice.
pub fn rules() -> String {
    format!(
        "add table inet {TABLE}; flush table inet {TABLE}; \
         add chain inet {TABLE} forward {{ type filter hook forward priority -10; policy accept; }}; \
         add rule inet {TABLE} forward iifname {BRIDGE} udp dport 443 counter reject"
    )
}

/// The drop-in: the container service adds the table when it starts and
/// removes it when it stops; `-` keeps a failing nft from stopping Waydroid.
pub fn drop_in(nft: &Path) -> String {
    let nft = nft.display();
    format!(
        "{MARKER} (Settings, \"Download apps over TCP\").\n\
         # It rejects QUIC (UDP port 443) from Android, so Android's apps\n\
         # download over TCP. To undo it by hand, delete this file, then run\n\
         # `systemctl daemon-reload` and `nft delete table inet {TABLE}`.\n\
         [Service]\n\
         ExecStartPost=-{nft} \"{rules}\"\n\
         ExecStopPost=-{nft} delete table inet {TABLE}\n",
        rules = rules()
    )
}

/// The drop-in in `dir` is there, and ours.
pub fn blocked_in(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(DROP_IN_NAME)).is_ok_and(|s| s.starts_with(MARKER))
}

/// The tools, or why QUIC can't be blocked here, in a few words.
/// `find` looks a program up, `systemd` is systemd's runtime directory (there
/// when it is the init system), and `units` where unit files live.
fn tools_with(
    find: impl Fn(&str) -> Option<PathBuf>,
    systemd: &Path,
    units: &[&Path],
) -> std::result::Result<Tools, String> {
    if !systemd.is_dir() {
        return Err("it needs systemd".into());
    }
    if !units.iter().any(|dir| dir.join(UNIT).is_file()) {
        return Err(format!(
            "Waydroid's container service ({UNIT}) isn't installed"
        ));
    }
    let need = |name: &str, what: &str| find(name).ok_or_else(|| format!("it needs {what}"));
    Ok(Tools {
        nft: need("nft", "nftables (nft)")?,
        pkexec: need("pkexec", "polkit's pkexec")?,
        systemctl: need("systemctl", "systemctl")?,
        sh: need("sh", "a shell (sh)")?,
    })
}

/// A program on `PATH`, or in the system directories a user's `PATH` may
/// lack (nft lives in /usr/sbin on Debian).
fn find_tool(name: &str) -> Option<PathBuf> {
    find_on_path(name).or_else(|| {
        ["/usr/sbin", "/sbin", "/usr/bin", "/bin"]
            .iter()
            .map(|dir| Path::new(dir).join(name))
            .find(|p| p.is_file())
    })
}

pub fn tools() -> std::result::Result<Tools, String> {
    let units: Vec<&Path> = UNIT_DIRS.iter().map(Path::new).collect();
    tools_with(find_tool, Path::new("/run/systemd/system"), &units)
}

/// `GetNetwork`'s answer: the drop-in in `dir`, and whether a change runs.
pub fn state(tools: &std::result::Result<Tools, String>, dir: &Path, busy: bool) -> Network {
    Network {
        supported: tools.is_ok(),
        reason: tools.as_ref().err().cloned().unwrap_or_default(),
        quic_blocked: blocked_in(dir),
        busy,
    }
}

/// `sh -c`'s arguments that block QUIC, or stop blocking it, with the
/// drop-in in `dir`.
pub fn script_args(tools: &Tools, dir: &Path, block: bool) -> Vec<String> {
    let path = |p: &Path| p.display().to_string();
    let mut args = vec![
        "-c".to_owned(),
        if block { BLOCK } else { UNBLOCK }.to_owned(),
        // $0, what ps and the password dialog's details show.
        "zx-player-quic".to_owned(),
        path(dir),
        DROP_IN_NAME.to_owned(),
    ];
    if block {
        args.extend([
            drop_in(&tools.nft),
            path(&tools.systemctl),
            path(&tools.nft),
            rules(),
        ]);
    } else {
        args.extend([path(&tools.systemctl), path(&tools.nft), TABLE.to_owned()]);
    }
    args
}

/// Blocks QUIC for Android, or stops blocking it, as root, with the drop-in
/// in `dir`. Returns once done; `Cancelled` when the password dialog was
/// dismissed. Nothing to do asks for no password.
pub async fn set_blocked(tools: &Tools, dir: &Path, block: bool, limit: Duration) -> Result<()> {
    if blocked_in(dir) == block {
        return Ok(());
    }
    run_root(
        &tools.pkexec,
        &tools.sh,
        &script_args(tools, dir, block),
        limit,
    )
    .await
}

/// `pkexec program args`: pkexec exits 126 when the dialog was dismissed
/// and 127 when it may not run it; otherwise the program's own status, and
/// its last line of output says why it failed.
pub(super) async fn run_root(
    pkexec: &Path,
    program: &Path,
    args: &[String],
    limit: Duration,
) -> Result<()> {
    let child = Command::new(pkexec)
        .arg(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| Error::Failed(format!("running {}: {e}", pkexec.display())))?;
    let pgid = child.id();
    let out = match tokio::time::timeout(limit, child.wait_with_output()).await {
        Ok(out) => out.map_err(|e| Error::Failed(format!("waiting for pkexec: {e}")))?,
        Err(_) => {
            if let Some(pgid) = pgid {
                let _ = killpg(Pid::from_raw(pgid as i32), Signal::SIGKILL);
            }
            return Err(Error::Timeout(format!(
                "no answer within {} min",
                limit.as_secs() / 60
            )));
        }
    };
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let last = text
        .lines()
        .map(str::trim)
        .rev()
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .to_owned();
    match out.status.code() {
        Some(0) => Ok(()),
        Some(126) => Err(Error::Cancelled("The password dialog was dismissed".into())),
        Some(127) if last.is_empty() => Err(Error::Failed("Not allowed to run it as root".into())),
        _ if last.is_empty() => Err(Error::Failed(format!("it failed ({})", out.status))),
        _ => Err(Error::Failed(last)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// An executable script in `dir`.
    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Stand-ins that log their arguments, and a pkexec that runs its
    /// program as the user, or exits with `pkexec_status` first.
    fn fake_tools(dir: &Path, pkexec_status: Option<i32>) -> Tools {
        let log = dir.join("log");
        let logger = format!("echo \"$(basename \"$0\") $*\" >> {}", log.display());
        let pkexec = match pkexec_status {
            Some(code) => format!("exit {code}"),
            None => "exec \"$@\"".to_owned(),
        };
        Tools {
            pkexec: script(dir, "pkexec", &pkexec),
            sh: PathBuf::from("/bin/sh"),
            systemctl: script(dir, "systemctl", &logger),
            nft: script(dir, "nft", &logger),
        }
    }

    fn log(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("log")).unwrap_or_default()
    }

    #[test]
    fn the_rule_rejects_quic_from_the_bridge_only() {
        let r = rules();
        assert!(r.contains("add table inet zx_player; flush table inet zx_player;"));
        assert!(r.contains("type filter hook forward priority -10;"));
        assert!(r.ends_with("iifname waydroid0 udp dport 443 counter reject"));
        // One nft argument: nothing systemd or the shell would split.
        assert!(!r.contains('"') && !r.contains('%') && !r.contains('\\'));
    }

    #[test]
    fn the_drop_in_adds_the_table_with_the_service() {
        let d = drop_in(Path::new("/usr/bin/nft"));
        assert!(d.starts_with(MARKER));
        assert!(d.contains("\n[Service]\n"));
        assert!(d.contains(&format!("\nExecStartPost=-/usr/bin/nft \"{}\"\n", rules())));
        assert!(d.ends_with("\nExecStopPost=-/usr/bin/nft delete table inet zx_player\n"));
    }

    #[test]
    fn only_our_drop_in_counts() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!blocked_in(dir.path()));
        std::fs::write(dir.path().join(DROP_IN_NAME), "[Service]\n").unwrap();
        assert!(!blocked_in(dir.path()), "someone else's file");
        std::fs::write(
            dir.path().join(DROP_IN_NAME),
            drop_in(Path::new("/usr/bin/nft")),
        )
        .unwrap();
        assert!(blocked_in(dir.path()));
    }

    #[test]
    fn says_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let units = dir.path().join("units");
        std::fs::create_dir(&units).unwrap();
        let all = |name: &str| Some(PathBuf::from("/usr/bin").join(name));
        let none = |_: &str| None;
        let no_nft = |name: &str| {
            if name == "nft" {
                None
            } else {
                Some(PathBuf::from("/usr/bin").join(name))
            }
        };

        let missing = dir.path().join("no-systemd");
        assert_eq!(
            tools_with(all, &missing, &[units.as_path()]).unwrap_err(),
            "it needs systemd"
        );
        assert!(tools_with(all, dir.path(), &[units.as_path()])
            .unwrap_err()
            .contains("waydroid-container.service"));
        std::fs::write(units.join(UNIT), "[Service]\n").unwrap();
        assert_eq!(
            tools_with(no_nft, dir.path(), &[units.as_path()]).unwrap_err(),
            "it needs nftables (nft)"
        );
        assert!(tools_with(none, dir.path(), &[units.as_path()]).is_err());
        let tools = tools_with(all, dir.path(), &[units.as_path()]).unwrap();
        assert_eq!(tools.nft, Path::new("/usr/bin/nft"));

        let st = state(&Err("it needs systemd".into()), dir.path(), false);
        assert!(!st.supported && st.reason == "it needs systemd" && !st.quic_blocked);
        let st = state(&Ok(tools), dir.path(), true);
        assert!(st.supported && st.reason.is_empty() && st.busy);
    }

    #[tokio::test]
    async fn blocks_and_unblocks_through_pkexec() {
        let dir = tempfile::tempdir().unwrap();
        let tools = fake_tools(dir.path(), None);
        let drop_ins = dir.path().join("waydroid-container.service.d");

        set_blocked(&tools, &drop_ins, true, LIMIT).await.unwrap();
        assert!(blocked_in(&drop_ins));
        let written = std::fs::read_to_string(drop_ins.join(DROP_IN_NAME)).unwrap();
        assert_eq!(written, drop_in(&tools.nft));
        assert!(!drop_ins.join("zx-player-quic.conf.new").exists());
        assert_eq!(
            log(dir.path()),
            format!("nft {}\nsystemctl daemon-reload\n", rules())
        );

        // Already blocked: nothing runs, no password asked.
        set_blocked(&tools, &drop_ins, true, LIMIT).await.unwrap();
        assert_eq!(log(dir.path()).lines().count(), 2);

        // Someone else's drop-in beside ours stays, and so does the directory.
        std::fs::write(drop_ins.join("other.conf"), "[Service]\n").unwrap();
        set_blocked(&tools, &drop_ins, false, LIMIT).await.unwrap();
        assert!(!blocked_in(&drop_ins));
        assert!(drop_ins.join("other.conf").exists());
        assert!(
            log(dir.path()).ends_with("systemctl daemon-reload\nnft delete table inet zx_player\n")
        );

        // Alone, the directory goes with it.
        set_blocked(&tools, &drop_ins, true, LIMIT).await.unwrap();
        std::fs::remove_file(drop_ins.join("other.conf")).unwrap();
        set_blocked(&tools, &drop_ins, false, LIMIT).await.unwrap();
        assert!(!drop_ins.exists());
    }

    #[tokio::test]
    async fn a_dismissed_dialog_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let tools = fake_tools(dir.path(), Some(126));
        let drop_ins = dir.path().join("d");
        let err = set_blocked(&tools, &drop_ins, true, LIMIT)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Cancelled(_)), "{err:?}");
        assert!(!drop_ins.exists() && log(dir.path()).is_empty());
    }

    #[tokio::test]
    async fn a_failure_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let mut tools = fake_tools(dir.path(), None);
        tools.nft = script(
            dir.path(),
            "nft",
            "echo 'Error: Could not process rule: No such file or directory' >&2; exit 1",
        );
        let drop_ins = dir.path().join("d");
        let err = set_blocked(&tools, &drop_ins, true, LIMIT)
            .await
            .unwrap_err();
        match err {
            Error::Failed(why) => {
                assert!(why.starts_with("Error: Could not process rule"), "{why}")
            }
            other => panic!("{other:?}"),
        }
        // Rules nft refused leave no drop-in behind.
        assert!(!drop_ins.exists());
    }

    #[tokio::test]
    async fn a_dialog_left_open_times_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut tools = fake_tools(dir.path(), None);
        tools.pkexec = script(dir.path(), "pkexec", "sleep 30");
        let err = set_blocked(
            &tools,
            &dir.path().join("d"),
            true,
            Duration::from_millis(200),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, Error::Timeout(_)), "{err:?}");
    }
}
