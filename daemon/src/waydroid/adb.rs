//! A way into the running Android without root (integration doc §6.21):
//! adb, with a key of the daemon's own and an adb server of its own. It is
//! for what neither Waydroid's CLI nor its D-Bus interfaces offer: split
//! APKs, files, rotation, the density at run time. Android's adbd listens
//! on the container's address and takes a key that is listed in
//! `misc/adb/adb_keys` under Android's data, which the user owns where
//! their uid is Android's system uid (1000).
//!
//! The server runs in the foreground as the channel's child, on a port of
//! its own, and dies with the channel: the user's own adb server, if they
//! run one, is never used, started or stopped.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::time::{sleep, Instant};

use super::images::find_on_path;
use crate::backend::{Error, Result};

/// adbd's port in Waydroid's Android.
pub const PORT: u16 = 5555;
/// A plain adb call: a property, a setting, a small command.
pub const CALL_LIMIT: Duration = Duration::from_secs(20);
/// The server coming up, the connection, and Android checking the key.
const OPEN_LIMIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(200);

pub fn find_adb() -> Option<PathBuf> {
    find_on_path("adb")
}

/// The daemon's key: `zx-player/adbkey` under the user's data home, with
/// its public half beside it as `adbkey.pub`.
pub fn key_path(data_home: &Path) -> PathBuf {
    data_home.join("zx-player").join("adbkey")
}

/// Android's list of keys it takes without asking, under its data.
pub fn keys_file(android_data: &Path) -> PathBuf {
    android_data.join("misc").join("adb").join("adb_keys")
}

fn failed(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Failed(format!("{what}: {e}"))
}

/// One adb call's output, or why it failed: its last line.
async fn call(adb: &Path, envs: &[(&str, &str)], args: &[&str], limit: Duration) -> Result<String> {
    let child = Command::new(adb)
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| failed("running adb", e))?;
    let out = tokio::time::timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| Error::Timeout(format!("adb took longer than {} s", limit.as_secs())))?
        .map_err(|e| failed("running adb", e))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let why = stderr
            .lines()
            .chain(stdout.lines())
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("it failed")
            .trim()
            .to_owned();
        return Err(Error::Failed(format!("adb: {why}")));
    }
    Ok(stdout)
}

/// The daemon's public key, made with `adb keygen` the first time.
pub async fn ensure_key(adb: &Path, key: &Path) -> Result<String> {
    let public = key.with_extension("pub");
    if !key.is_file() || !public.is_file() {
        let dir = key.parent().expect("a file in a directory");
        std::fs::create_dir_all(dir).map_err(|e| failed("creating the key's folder", e))?;
        let _ = std::fs::remove_file(key);
        let _ = std::fs::remove_file(&public);
        call(adb, &[], &["keygen", &key.to_string_lossy()], CALL_LIMIT).await?;
    }
    let text = std::fs::read_to_string(&public).map_err(|e| failed("reading the adb key", e))?;
    let line = text.lines().next().unwrap_or("").trim().to_owned();
    if line.is_empty() {
        return Err(Error::Failed("adb made an empty key".into()));
    }
    Ok(line)
}

/// Lists `public` (a line of a `.pub` file) in Android's `keys`, unless it
/// is there. Returns whether it was added. A new file is readable by
/// everyone, as adbd reads it as Android's shell user; an existing one
/// keeps its mode and every other key.
pub fn authorize(keys: &Path, public: &str) -> Result<bool> {
    let token = public.split_whitespace().next().unwrap_or("");
    if token.is_empty() {
        return Err(Error::Failed("the adb key is empty".into()));
    }
    let listed = std::fs::read_to_string(keys).unwrap_or_default();
    if listed
        .lines()
        .any(|l| l.split_whitespace().next() == Some(token))
    {
        return Ok(false);
    }
    let not_ours = |e: std::io::Error| {
        Error::Unavailable(format!(
            "Android's adb keys can't be written ({e}): zx-player's adb needs \
             the user to own Android's data"
        ))
    };
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o644)
        .open(keys)
        .map_err(not_ours)?;
    let newline = if listed.is_empty() || listed.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    file.write_all(format!("{newline}{public}\n").as_bytes())
        .map_err(not_ours)?;
    Ok(true)
}

/// A port nothing listens on, for the channel's server.
fn free_port() -> Result<u16> {
    let socket = std::net::TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| failed("finding a port for adb", e))?;
    socket
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| failed("finding a port for adb", e))
}

/// An open connection to Android's adbd. Dropping it ends its server.
pub struct Channel {
    adb: PathBuf,
    port: String,
    serial: String,
    _server: Child,
}

impl Channel {
    /// Starts a server with `key`, connects to adbd at `address`, and
    /// waits for Android to accept the key. `Unavailable` when it doesn't:
    /// the key isn't listed (authorize() first) or adbd isn't running.
    pub async fn open(adb: &Path, key: &Path, address: &str) -> Result<Channel> {
        Channel::open_within(adb, key, address, OPEN_LIMIT).await
    }

    async fn open_within(
        adb: &Path,
        key: &Path,
        address: &str,
        limit: Duration,
    ) -> Result<Channel> {
        let port = free_port()?.to_string();
        let server = Command::new(adb)
            .args(["-P", &port, "server", "nodaemon"])
            .env("ADB_VENDOR_KEYS", key)
            // No looking for devices on the network.
            .env("ADB_MDNS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| failed("starting adb's server", e))?;
        let channel = Channel {
            adb: adb.to_owned(),
            port,
            serial: format!("{address}:{PORT}"),
            _server: server,
        };
        let until = Instant::now() + limit;
        // The server needs a moment before it listens. Not asked with an
        // adb command: a client that finds no server starts one of its own
        // on that port, which then aborts on ours and leaves a core dump
        // (seen 2026-12-03).
        let listening = format!("127.0.0.1:{}", channel.port);
        // (The tests' stand-in adb is a script, which can't listen.)
        while if cfg!(test) {
            channel.plain(&["devices"]).await.is_err()
        } else {
            tokio::net::TcpStream::connect(&listening).await.is_err()
        } {
            if Instant::now() >= until {
                return Err(Error::Failed("adb's server didn't come up".into()));
            }
            sleep(POLL).await;
        }
        let said = channel.plain(&["connect", &channel.serial]).await?;
        if !said.contains("connected to") {
            return Err(Error::Unavailable(format!(
                "adb couldn't reach Android: {}",
                said.trim()
            )));
        }
        loop {
            let state = channel
                .plain(&["-s", &channel.serial, "get-state"])
                .await
                .unwrap_or_default();
            if state.trim() == "device" {
                return Ok(channel);
            }
            if Instant::now() >= until {
                return Err(Error::Unavailable(
                    "Android didn't accept zx-player's adb key".into(),
                ));
            }
            sleep(POLL).await;
        }
    }

    async fn plain(&self, args: &[&str]) -> Result<String> {
        let mut all = vec!["-P", self.port.as_str()];
        all.extend_from_slice(args);
        call(&self.adb, &[], &all, CALL_LIMIT).await
    }

    /// `adb <args>` against Android, such as `["install-multiple", ...]`.
    pub async fn run(&self, args: &[&str], limit: Duration) -> Result<String> {
        let mut all = vec!["-P", self.port.as_str(), "-s", self.serial.as_str()];
        all.extend_from_slice(args);
        call(&self.adb, &[], &all, limit).await
    }

    /// One command in Android's shell, as its shell user. Each word is its
    /// own argument: adb joins them with spaces for Android's shell, so a
    /// word with a space or a shell character must come quoted.
    pub async fn shell(&self, command: &[&str], limit: Duration) -> Result<String> {
        let mut all = vec!["shell"];
        all.extend_from_slice(command);
        self.run(&all, limit).await
    }
}

/// An app in several files (apps.rs, integration doc §6.24).
#[async_trait::async_trait]
impl super::apps::Adb for Channel {
    async fn abis(&self) -> Result<Vec<String>> {
        let said = self
            .shell(&["getprop", "ro.product.cpu.abilist"], CALL_LIMIT)
            .await?;
        Ok(said
            .trim()
            .split(',')
            .map(str::trim)
            .filter(|abi| !abi.is_empty())
            .map(str::to_owned)
            .collect())
    }

    async fn install(&self, apks: &[&Path], limit: Duration) -> Result<String> {
        // `-r`: over an installed version, as `waydroid app install` does.
        let mut args = vec!["install-multiple", "-r"];
        for apk in apks {
            args.push(utf8(apk)?);
        }
        self.run(&args, limit).await
    }

    async fn push(&self, file: &Path, to: &str, limit: Duration) -> Result<()> {
        self.run(&["push", utf8(file)?, to], limit).await.map(drop)
    }
}

fn utf8(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| Error::Failed(format!("{} is not valid UTF-8", path.display())))
}

/// Android's shell commands that take its navigation bar away or put it
/// back (integration doc §6.21), each a list of words. Away: gesture
/// navigation, whose bar LineageOS shrinks to nothing once its hint is
/// off, with the back gesture's edges at no width, so a drag from the
/// screen's edge stays the app's. Android keeps all of it across starts.
pub fn navbar_commands(shown: bool) -> Vec<Vec<&'static str>> {
    const OVERLAY: [&str; 4] = ["cmd", "overlay", "enable-exclusive", "--category"];
    let overlay = |name: &'static str| OVERLAY.iter().copied().chain([name]).collect();
    let edges = [
        "back_gesture_inset_scale_left",
        "back_gesture_inset_scale_right",
    ];
    let mut out: Vec<Vec<&str>> = Vec::new();
    if shown {
        out.push(overlay("com.android.internal.systemui.navbar.threebutton"));
        out.push(vec![
            "settings",
            "--lineage",
            "delete",
            "system",
            "navigation_bar_hint",
        ]);
        out.extend(edges.map(|key| vec!["settings", "delete", "secure", key]));
    } else {
        out.push(overlay("com.android.internal.systemui.navbar.gestural"));
        out.push(vec![
            "settings",
            "--lineage",
            "put",
            "system",
            "navigation_bar_hint",
            "0",
        ]);
        out.extend(edges.map(|key| vec!["settings", "put", "secure", key, "0"]));
    }
    out
}

/// Android's shell commands that draw every finger on the screen or stop
/// that: the developer options "Pointer location" (a trail and a
/// crosshair per finger, with a count along the top) and "Show taps" (a
/// dot under each). Android keeps both across starts.
pub fn touches_commands(shown: bool) -> Vec<Vec<&'static str>> {
    let value = if shown { "1" } else { "0" };
    ["pointer_location", "show_touches"]
        .map(|key| vec!["settings", "put", "system", key, value])
        .to_vec()
}

/// What Android says its screen's density is (`wm density`): the one it
/// booted with, and the one set over it at run time, 0 for none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Density {
    pub physical: u32,
    pub forced: u32,
}

impl Density {
    /// The one Android draws with.
    pub fn effective(&self) -> u32 {
        if self.forced != 0 {
            self.forced
        } else {
            self.physical
        }
    }
}

/// `wm density`'s answer: a line `Physical density: <dpi>` and, with one
/// set at run time, `Override density: <dpi>`. `None` for anything else.
pub fn parse_density(said: &str) -> Option<Density> {
    let number = |label: &str| {
        said.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.trim().eq_ignore_ascii_case(label) {
                value.trim().parse::<u32>().ok()
            } else {
                None
            }
        })
    };
    Some(Density {
        physical: number("Physical density")?,
        forced: number("Override density").unwrap_or(0),
    })
}

/// Android's density as it is now.
pub async fn density(channel: &Channel) -> Result<Density> {
    let said = channel.shell(&["wm", "density"], CALL_LIMIT).await?;
    parse_density(&said).ok_or_else(|| {
        Error::Failed(format!(
            "Android's answer about its density wasn't understood: {}",
            said.trim()
        ))
    })
}

/// Sets the density Android draws with, at once (integration doc §6.25):
/// `wm density <dpi>`, or `wm density reset` for 0, which leaves the one
/// Android booted with. Android keeps it across starts, and it wins over
/// the property `ro.sf.lcd_density`. Nothing is sent when Android already
/// has it; returns whether something was. Afterwards Android is asked
/// again: a density it says it hasn't taken is `Failed`.
pub async fn set_density(channel: &Channel, dpi: u32) -> Result<bool> {
    let fits = |d: &Density| d.forced == dpi;
    // An answer that isn't understood doesn't stop the change.
    if density(channel).await.is_ok_and(|d| fits(&d)) {
        return Ok(false);
    }
    let value = dpi.to_string();
    let wanted = if dpi == 0 { "reset" } else { value.as_str() };
    channel
        .shell(&["wm", "density", wanted], CALL_LIMIT)
        .await?;
    match density(channel).await {
        Ok(now) if !fits(&now) => Err(Error::Failed(format!(
            "Android didn't take the density: it says {} dpi{}",
            now.effective(),
            if now.forced == 0 { ", its own" } else { "" }
        ))),
        _ => Ok(true),
    }
}

/// Android's media stream, `AudioManager.STREAM_MUSIC`: what games, music
/// and video play on.
const MEDIA_STREAM: &str = "3";

/// `media volume --get`'s answer, a line that ends in `volume is <index>
/// in range [<min>..<max>]`. `None` for anything else.
pub fn parse_volume(said: &str) -> Option<u32> {
    said.lines().find_map(|line| {
        let (_, rest) = line.split_once("volume is ")?;
        let digits: &str = rest.split(|c: char| !c.is_ascii_digit()).next()?;
        digits.parse().ok()
    })
}

/// Android's media volume, for the background mode (background.rs,
/// integration doc §6.26): Android's own `media volume` command, which
/// its shell user may call.
#[async_trait::async_trait]
impl super::background::Media for Channel {
    async fn volume(&self) -> Result<u32> {
        let said = self
            .shell(
                &["media", "volume", "--stream", MEDIA_STREAM, "--get"],
                CALL_LIMIT,
            )
            .await?;
        parse_volume(&said).ok_or_else(|| {
            Error::Failed(format!(
                "Android's answer about its volume wasn't understood: {}",
                said.trim()
            ))
        })
    }

    async fn set_volume(&self, index: u32) -> Result<()> {
        let index = index.to_string();
        self.shell(
            &[
                "media",
                "volume",
                "--stream",
                MEDIA_STREAM,
                "--set",
                index.as_str(),
            ],
            CALL_LIMIT,
        )
        .await
        .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn showing_touches_sets_both_of_androids_options() {
        let on = touches_commands(true);
        assert_eq!(
            on[0],
            ["settings", "put", "system", "pointer_location", "1"]
        );
        assert_eq!(on[1], ["settings", "put", "system", "show_touches", "1"]);
        assert!(touches_commands(false).iter().all(|c| c[4] == "0"));
    }

    #[test]
    fn the_navigation_bars_commands_undo_each_other() {
        let (hide, show) = (navbar_commands(false), navbar_commands(true));
        assert_eq!(hide.len(), show.len());
        assert!(hide[0].ends_with(&["com.android.internal.systemui.navbar.gestural"]));
        assert!(show[0].ends_with(&["com.android.internal.systemui.navbar.threebutton"]));
        // Every setting that hiding puts, showing deletes.
        for (h, s) in hide.iter().zip(&show).skip(1) {
            assert!(h.contains(&"put") && s.contains(&"delete"), "{h:?} {s:?}");
            assert_eq!(h[h.len() - 2], s[s.len() - 1]);
        }
    }
    use std::os::unix::fs::PermissionsExt;

    /// An executable script. A shell writes it: a file this process had
    /// open for writing could still be open in another test's child
    /// between its fork and exec, and running it then fails with "Text
    /// file busy".
    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::io::Write;
        let path = dir.join(name);
        let mut sh = std::process::Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "script"])
            .arg(&path)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = sh.stdin.take().unwrap();
        stdin
            .write_all(format!("#!/bin/sh\n{body}\n").as_bytes())
            .unwrap();
        drop(stdin);
        assert!(sh.wait().unwrap().success());
        path
    }

    /// An adb that logs its arguments and the key it was given, makes a
    /// key on `keygen`, sleeps as a server, and answers `get-state` with
    /// `state`. Its Android boots at 240 dpi and keeps a density set at
    /// run time in the file `forced`, except 999, which it ignores; with
    /// `mute` for a state it is a device whose `wm density` and `media
    /// volume` say nothing that can be read. Its media volume is 11 of 15
    /// until one is set, which it keeps in the file `volume`.
    fn fake_adb(dir: &Path, state: &str) -> PathBuf {
        let log = dir.join("log");
        script(
            dir,
            "adb",
            &format!(
                "echo \"$@\" >> '{log}'\n\
                 case \"$*\" in\n\
                 keygen*) echo private > \"$2\"; echo 'AAAAkey zx@host' > \"$2.pub\" ;;\n\
                 *'server nodaemon') echo \"key=$ADB_VENDOR_KEYS\" >> '{log}'; exec sleep 30 ;;\n\
                 *connect*) echo \"connected to $4\" ;;\n\
                 *get-state) echo {get_state} ;;\n\
                 *'shell getprop ro.x') echo value ;;\n\
                 *'shell getprop ro.product.cpu.abilist') echo 'x86_64,x86,arm64-v8a' ;;\n\
                 *install-multiple*refused*) echo 'adb: failed to finalize session' >&2;\
                   echo 'Failure [INSTALL_FAILED_NO_MATCHING_ABIS]' >&2; exit 1 ;;\n\
                 *install-multiple*) echo Success ;;\n\
                 *' push '*) echo '1 file pushed' ;;\n\
                 *'shell false') echo 'no such thing' >&2; exit 1 ;;\n\
                 *'shell media volume --stream 3 --get') {volume_answer} ;;\n\
                 *'shell media volume --stream 3 --set '*) for last; do :; done;\
                   echo \"$last\" > '{volume}' ;;\n\
                 *'shell wm density reset') rm -f '{forced}' ;;\n\
                 *'shell wm density 999') : ;;\n\
                 *'shell wm density '*) for last; do :; done; echo \"$last\" > '{forced}' ;;\n\
                 *'shell wm density') {density_answer}\n\
                   [ ! -f '{forced}' ] || echo \"Override density: $(cat '{forced}')\" ;;\n\
                 esac",
                log = log.display(),
                get_state = if state == "mute" { "device" } else { state },
                forced = dir.join("forced").display(),
                volume = dir.join("volume").display(),
                volume_answer = if state == "mute" {
                    "echo '[v] nothing to say'".to_owned()
                } else {
                    format!(
                        "echo '[v] will control stream=3 (STREAM_MUSIC)'; \
                         echo \"[v] volume is $(cat '{}' 2>/dev/null || echo 11) in range [0..15]\"",
                        dir.join("volume").display()
                    )
                },
                density_answer = if state == "mute" {
                    "echo 'wm: nothing to say'"
                } else {
                    "echo 'Physical density: 240'"
                },
            ),
        )
    }

    #[tokio::test]
    async fn the_key_is_made_once() {
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "device");
        let key = key_path(&dir.path().join("data"));
        assert_eq!(ensure_key(&adb, &key).await.unwrap(), "AAAAkey zx@host");
        assert_eq!(ensure_key(&adb, &key).await.unwrap(), "AAAAkey zx@host");
        let log = std::fs::read_to_string(dir.path().join("log")).unwrap();
        assert_eq!(log.matches("keygen").count(), 1, "{log}");
    }

    #[test]
    fn a_key_is_listed_once_beside_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let keys = dir.path().join("adb_keys");
        // No newline at the end of the user's own key.
        std::fs::write(&keys, "BBBBtheirs user@pc").unwrap();
        assert!(authorize(&keys, "AAAAkey zx@host").unwrap());
        assert!(!authorize(&keys, "AAAAkey zx@host").unwrap());
        // The same key under another name is the same key.
        assert!(!authorize(&keys, "AAAAkey other@name").unwrap());
        assert_eq!(
            std::fs::read_to_string(&keys).unwrap(),
            "BBBBtheirs user@pc\nAAAAkey zx@host\n"
        );
    }

    #[test]
    fn a_new_list_is_readable_by_adbd() {
        let dir = tempfile::tempdir().unwrap();
        let keys = dir.path().join("adb_keys");
        assert!(authorize(&keys, "AAAAkey zx@host").unwrap());
        let mode = std::fs::metadata(&keys).unwrap().permissions().mode();
        assert_eq!(mode & 0o044, 0o044);
    }

    #[test]
    fn a_list_that_cant_be_written_makes_adb_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        // The folder Android's data would have isn't there.
        let keys = keys_file(&dir.path().join("nowhere"));
        assert!(matches!(
            authorize(&keys, "AAAAkey zx@host"),
            Err(Error::Unavailable(_))
        ));
        assert!(authorize(&keys, "  ").is_err());
    }

    #[tokio::test]
    async fn a_channel_runs_commands_through_its_own_server() {
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "device");
        let key = dir.path().join("adbkey");
        let channel = Channel::open(&adb, &key, "192.0.2.7").await.unwrap();
        let value = channel
            .shell(&["getprop", "ro.x"], CALL_LIMIT)
            .await
            .unwrap();
        assert_eq!(value.trim(), "value");
        match channel.shell(&["false"], CALL_LIMIT).await {
            Err(Error::Failed(why)) => assert_eq!(why, "adb: no such thing"),
            other => panic!("{other:?}"),
        }
        let log = std::fs::read_to_string(dir.path().join("log")).unwrap();
        assert!(log.contains(&format!("key={}", key.display())), "{log}");
        assert!(log.contains("connect 192.0.2.7:5555"), "{log}");
        assert!(
            log.contains("-s 192.0.2.7:5555 shell getprop ro.x"),
            "{log}"
        );
        // Every call names the channel's port, never adb's default server.
        let port = &channel.port;
        for line in log.lines().filter(|l| !l.starts_with("key=")) {
            assert!(line.starts_with(&format!("-P {port} ")), "{line}");
        }
    }

    #[tokio::test]
    async fn an_app_in_several_files_goes_through_the_channel() {
        use crate::waydroid::apps::Adb;
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "device");
        let key = dir.path().join("adbkey");
        let channel = Channel::open(&adb, &key, "192.0.2.7").await.unwrap();
        assert_eq!(
            channel.abis().await.unwrap(),
            ["x86_64", "x86", "arm64-v8a"]
        );
        let (base, split) = (Path::new("/s/0.apk"), Path::new("/s/1.apk"));
        let said = channel.install(&[base, split], CALL_LIMIT).await.unwrap();
        assert!(said.contains("Success"), "{said}");
        // Android's own words, where it refuses.
        match channel
            .install(&[Path::new("/s/refused.apk")], CALL_LIMIT)
            .await
        {
            Err(Error::Failed(why)) => {
                assert_eq!(why, "adb: Failure [INSTALL_FAILED_NO_MATCHING_ABIS]")
            }
            other => panic!("{other:?}"),
        }
        channel
            .push(
                Path::new("/s/0.obb"),
                "/sdcard/Android/obb/org.x/main.1.org.x.obb",
                CALL_LIMIT,
            )
            .await
            .unwrap();
        let log = std::fs::read_to_string(dir.path().join("log")).unwrap();
        let port = &channel.port;
        let to = format!("-P {port} -s 192.0.2.7:5555 ");
        assert!(
            log.contains(&format!("{to}install-multiple -r /s/0.apk /s/1.apk\n")),
            "{log}"
        );
        assert!(
            log.contains(&format!(
                "{to}push /s/0.obb /sdcard/Android/obb/org.x/main.1.org.x.obb\n"
            )),
            "{log}"
        );
    }

    #[test]
    fn androids_answer_about_its_density_is_read() {
        assert_eq!(
            parse_density("Physical density: 240\n"),
            Some(Density {
                physical: 240,
                forced: 0
            })
        );
        let both = parse_density("Physical density: 240\r\nOverride density: 320\r\n").unwrap();
        assert_eq!(
            (both.physical, both.forced, both.effective()),
            (240, 320, 320)
        );
        assert_eq!(
            parse_density("Physical density: 240").unwrap().effective(),
            240
        );
        assert_eq!(parse_density(""), None);
        assert_eq!(parse_density("Override density: 320"), None);
        assert_eq!(parse_density("Physical density: high"), None);
    }

    /// The `wm density` calls in the stand-in adb's log, without the
    /// channel's port and serial.
    fn density_calls(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("log"))
            .unwrap()
            .lines()
            .filter_map(|l| {
                l.split_once("shell wm density")
                    .map(|(_, rest)| rest.trim().to_owned())
            })
            .collect()
    }

    #[tokio::test]
    async fn the_density_is_set_at_once_and_only_when_it_differs() {
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "device");
        let channel = Channel::open(&adb, &dir.path().join("adbkey"), "192.0.2.7")
            .await
            .unwrap();
        assert_eq!(density(&channel).await.unwrap().effective(), 240);
        assert!(set_density(&channel, 320).await.unwrap());
        let now = density(&channel).await.unwrap();
        assert_eq!((now.physical, now.forced), (240, 320));
        // This test's question, then: asked, set, asked again; and this
        // test's second question.
        assert_eq!(density_calls(dir.path()), ["", "", "320", "", ""]);
        // The same again sends nothing but the question.
        assert!(!set_density(&channel, 320).await.unwrap());
        assert_eq!(density_calls(dir.path()).len(), 6);
        // The density Android booted with, set at run time, is still one
        // set at run time: the property may change under it.
        assert!(set_density(&channel, 240).await.unwrap());
        assert_eq!(density(&channel).await.unwrap().forced, 240);
        // 0 takes it away, once.
        assert!(set_density(&channel, 0).await.unwrap());
        assert_eq!(density(&channel).await.unwrap().forced, 0);
        assert!(!set_density(&channel, 0).await.unwrap());
        assert_eq!(
            density_calls(dir.path())
                .iter()
                .filter(|c| *c == "reset")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn a_density_android_doesnt_take_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "device");
        let channel = Channel::open(&adb, &dir.path().join("adbkey"), "192.0.2.7")
            .await
            .unwrap();
        match set_density(&channel, 999).await {
            Err(Error::Failed(why)) => assert!(why.contains("240 dpi, its own"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn an_answer_that_cant_be_read_doesnt_stop_the_change() {
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "mute");
        let channel = Channel::open(&adb, &dir.path().join("adbkey"), "192.0.2.7")
            .await
            .unwrap();
        assert!(matches!(density(&channel).await, Err(Error::Failed(_))));
        assert!(set_density(&channel, 320).await.unwrap());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("forced"))
                .unwrap()
                .trim(),
            "320"
        );
    }

    #[test]
    fn androids_answer_about_its_volume_is_read() {
        assert_eq!(
            parse_volume(
                "[v] will control stream=3 (STREAM_MUSIC)\n[v] will get volume\n\
                 [v] Connecting to AudioService\n[v] volume is 11 in range [0..15]\n"
            ),
            Some(11)
        );
        assert_eq!(parse_volume("volume is 0 in range [0..25]\r\n"), Some(0));
        assert_eq!(parse_volume("[v] will get volume\n"), None);
        assert_eq!(parse_volume("volume is high"), None);
        assert_eq!(parse_volume(""), None);
    }

    #[tokio::test]
    async fn the_media_volume_is_read_and_set_through_the_channel() {
        use crate::waydroid::background::Media;
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "device");
        let channel = Channel::open(&adb, &dir.path().join("adbkey"), "192.0.2.7")
            .await
            .unwrap();
        assert_eq!(channel.volume().await.unwrap(), 11);
        channel.set_volume(0).await.unwrap();
        assert_eq!(channel.volume().await.unwrap(), 0);
        channel.set_volume(11).await.unwrap();
        assert_eq!(channel.volume().await.unwrap(), 11);
        let log = std::fs::read_to_string(dir.path().join("log")).unwrap();
        assert!(
            log.contains("shell media volume --stream 3 --set 0"),
            "{log}"
        );
    }

    #[tokio::test]
    async fn a_volume_that_cant_be_read_is_reported() {
        use crate::waydroid::background::Media;
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "mute");
        let channel = Channel::open(&adb, &dir.path().join("adbkey"), "192.0.2.7")
            .await
            .unwrap();
        match channel.volume().await {
            Err(Error::Failed(why)) => assert!(why.contains("nothing to say"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_key_android_doesnt_take_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let adb = fake_adb(dir.path(), "unauthorized");
        let key = dir.path().join("adbkey");
        let end = Channel::open_within(&adb, &key, "192.0.2.7", Duration::from_secs(1)).await;
        match end {
            Err(Error::Unavailable(why)) => assert!(why.contains("key"), "{why}"),
            Err(other) => panic!("{other:?}"),
            Ok(_) => panic!("opened"),
        }
    }
}
