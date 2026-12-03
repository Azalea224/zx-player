//! Android's images (docs/api.md: `GetImages`, `CheckImages`,
//! `ChangeImages`; frontend.md, F9).
//!
//! Waydroid records its images in `waydroid.cfg` (integration doc §5): where
//! they come from, as the update servers' ("channels'") JSON files, and when
//! the installed builds were made. It changes them through its initializer on
//! the system bus (§2.1, `id.waydro.Initializer`), which needs no password for
//! the default channels. waydroid-nvidia, a third-party Waydroid build, adds
//! Nvidia drivers through `waydroid-nvidia-setup`, which runs as root: through
//! `pkexec`, so the user's password agent asks (§6.17).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use nix::sys::signal::{killpg, Signal};
use nix::unistd::Pid;
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::broadcast;

use crate::backend::{Error, ImageBuild, ImageChange, ImageOffer, Images, ImagesEvent, Result};

/// Waydroid's default channels (config/__init__.py:76-82), unless
/// `channels.cfg` names others.
pub const DEFAULT_SYSTEM_CHANNEL: &str = "https://ota.waydro.id/system";
pub const DEFAULT_VENDOR_CHANNEL: &str = "https://ota.waydro.id/vendor";
const DEFAULT_ROM_TYPE: &str = "lineage";
const DEFAULT_SYSTEM_TYPE: &str = "VANILLA";
/// The distribution's channels (config/__init__.py:77, load.py:35-50).
pub const CHANNELS_CFG: &str = "/usr/share/waydroid-extra/channels.cfg";
/// Images that come with the system's packages; Waydroid never downloads
/// over them (config/__init__.py:37-40, initializer.py:56-86).
const PREINSTALLED: &[&str] = &[
    "/etc/waydroid-extra/images",
    "/usr/share/waydroid-extra/images",
];
/// The system image's types: without Google apps, with only free software,
/// and with Google apps.
pub const SYSTEM_TYPES: &[&str] = &["VANILLA", "FOSS", "GAPPS"];
/// waydroid-nvidia's setup and its driver modes (its README, "Driver
/// modes"), and our name for going back to Waydroid's own vendor image.
pub const NVIDIA_SETUP: &str = "waydroid-nvidia-setup";
pub const NVIDIA_MODES: &[&str] = &["nvidia-prolapse", "glibc-shim", "venus"];
pub const OFFICIAL_VENDOR: &str = "official";

const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// `key = value` pairs of `[section]` in an INI file as Python's
/// configparser reads it: keys in lower case, split at the first `=` or `:`.
pub fn ini_section(text: &str, section: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name.trim() == section;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(at) = line.find(['=', ':']) {
            let (key, value) = (&line[..at], &line[at + 1..]);
            out.insert(key.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    out
}

/// What `waydroid.cfg` says about the images, and waydroid-nvidia's keys
/// in it (its waydroid/README.md, "Configuration").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub images_path: String,
    pub system_ota: String,
    pub vendor_ota: String,
    pub system_datetime: i64,
    pub vendor_datetime: i64,
    pub vendor_type: String,
    pub nvidia_mode: String,
    pub nvidia_native_gl: bool,
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let w = ini_section(text, "waydroid");
        let get = |key: &str| w.get(key).cloned().unwrap_or_default();
        Config {
            images_path: get("images_path"),
            system_ota: get("system_ota"),
            vendor_ota: get("vendor_ota"),
            system_datetime: get("system_datetime").parse().unwrap_or(0),
            vendor_datetime: get("vendor_datetime").parse().unwrap_or(0),
            vendor_type: get("vendor_type"),
            nvidia_mode: get("nvidia_driver_mode"),
            nvidia_native_gl: get("nvidia_native_gl") == "on",
        }
    }

    /// The images come with the system's packages (`system_ota = None`).
    pub fn preinstalled(&self) -> bool {
        PREINSTALLED.contains(&self.images_path.as_str()) || self.system_ota == "None"
    }
}

/// `waydroid.cfg`, or `None` when Waydroid isn't initialized.
pub fn read_config(path: &Path) -> Result<Option<Config>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(Config::parse(&text))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Failed(format!("reading {}: {e}", path.display()))),
    }
}

/// The channels a fresh `waydroid init` would use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    pub system_channel: String,
    pub vendor_channel: String,
    pub rom_type: String,
    pub system_type: String,
}

impl Defaults {
    /// From `channels.cfg`'s text, if there is one.
    pub fn parse(channels_cfg: Option<&str>) -> Defaults {
        let c = channels_cfg
            .map(|text| ini_section(text, "channels"))
            .unwrap_or_default();
        let get = |key: &str, default: &str| {
            c.get(key)
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| default.to_owned())
        };
        Defaults {
            system_channel: get("system_channel", DEFAULT_SYSTEM_CHANNEL),
            vendor_channel: get("vendor_channel", DEFAULT_VENDOR_CHANNEL),
            rom_type: get("rom_type", DEFAULT_ROM_TYPE),
            system_type: get("system_type", DEFAULT_SYSTEM_TYPE),
        }
    }

    pub fn read() -> Defaults {
        Defaults::parse(std::fs::read_to_string(CHANNELS_CFG).ok().as_deref())
    }
}

/// Where a system image comes from:
/// `<channel>/<rom_type>/waydroid_<arch>/<system_type>.json`
/// (initializer.py:102-103).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemOta {
    pub channel: String,
    pub rom_type: String,
    pub arch: String,
    pub system_type: String,
}

pub fn parse_system_ota(url: &str) -> Option<SystemOta> {
    let mut parts = url.rsplitn(4, '/');
    let system_type = parts.next()?.strip_suffix(".json")?;
    let arch = parts.next()?.strip_prefix("waydroid_")?;
    let rom_type = parts.next()?;
    let channel = parts.next()?;
    let all = [channel, rom_type, arch, system_type];
    all.iter().all(|p| !p.is_empty()).then(|| SystemOta {
        channel: channel.to_owned(),
        rom_type: rom_type.to_owned(),
        arch: arch.to_owned(),
        system_type: system_type.to_owned(),
    })
}

/// A vendor image's channel and type, from
/// `<channel>/waydroid_<arch>/<vendor_type>.json` (initializer.py:112-113).
pub fn parse_vendor_ota(url: &str) -> Option<(String, String)> {
    let mut parts = url.rsplitn(3, '/');
    let vendor_type = parts.next()?.strip_suffix(".json")?;
    parts.next()?.strip_prefix("waydroid_")?;
    let channel = parts.next()?;
    (!channel.is_empty() && !vendor_type.is_empty())
        .then(|| (channel.to_owned(), vendor_type.to_owned()))
}

pub fn system_ota_url(channel: &str, rom_type: &str, arch: &str, system_type: &str) -> String {
    format!("{channel}/{rom_type}/waydroid_{arch}/{system_type}.json")
}

/// A channel given by a client: an http(s) URL, without a trailing slash.
pub fn channel(raw: &str) -> Result<String> {
    let url = raw.trim().trim_end_matches('/');
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or("");
    if host.is_empty() || url.chars().any(char::is_whitespace) {
        return Err(Error::InvalidArgument(format!(
            "not an update server's address (http or https): {raw}"
        )));
    }
    Ok(url.to_owned())
}

/// Android's version for a LineageOS version: 20.0 is Android 13.
pub fn android_of(lineage: &str) -> &'static str {
    match lineage.split('.').next().unwrap_or("") {
        "17" => "10",
        "18" => "11",
        "19" => "12",
        "20" => "13",
        "21" => "14",
        "22" => "15",
        "23" => "16",
        _ => "",
    }
}

#[derive(Deserialize)]
struct OtaReply {
    response: Vec<OtaBuild>,
}

#[derive(Deserialize)]
struct OtaBuild {
    datetime: i64,
    #[serde(default)]
    version: String,
    #[serde(default)]
    size: u64,
}

/// The builds a channel's JSON file lists (images.py:32-36), as `kind`.
pub fn parse_builds(json: &str, kind: &str) -> std::result::Result<Vec<ImageBuild>, String> {
    let reply: OtaReply = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(reply
        .response
        .into_iter()
        .map(|b| ImageBuild {
            kind: kind.to_owned(),
            android: android_of(&b.version).to_owned(),
            version: b.version,
            datetime: b.datetime,
            size: b.size,
        })
        .collect())
}

fn newest(builds: &[ImageBuild]) -> Option<&ImageBuild> {
    builds.iter().max_by_key(|b| b.datetime)
}

/// Reads an update server's file.
#[async_trait]
pub trait Fetch: Send + Sync {
    /// The HTTP status and body of `url`.
    async fn get(&self, url: &str) -> Result<(u16, String)>;
}

/// `curl`, so the daemon needs no TLS library of its own.
pub struct Curl;

#[async_trait]
impl Fetch for Curl {
    async fn get(&self, url: &str) -> Result<(u16, String)> {
        let child = Command::new("curl")
            .args([
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https,http",
                "--max-time",
                "20",
                "--max-filesize",
                "8000000",
                "--write-out",
                "\n%{http_code}",
                "--",
                url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| spawn_failed("curl", "curl", &e))?;
        let out = tokio::time::timeout(FETCH_TIMEOUT, child.wait_with_output())
            .await
            .map_err(|_| Error::Timeout(format!("{url} didn't answer")))?
            .map_err(|e| Error::Failed(format!("running curl: {e}")))?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr);
            return Err(Error::Failed(format!(
                "couldn't read {url}: {}",
                why.trim().trim_start_matches("curl: ")
            )));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let (body, code) = text.rsplit_once('\n').unwrap_or(("", &text));
        let code = code
            .trim()
            .parse()
            .map_err(|_| Error::Failed(format!("couldn't read {url}")))?;
        Ok((code, body.to_owned()))
    }
}

/// What the channels in `cfg` offer: the newest build of each system type,
/// of the installed vendor type, and whether one is newer than installed.
pub async fn check(fetch: &dyn Fetch, cfg: &Config) -> Result<ImageOffer> {
    if cfg.preinstalled() {
        return Err(preinstalled());
    }
    let ota = parse_system_ota(&cfg.system_ota).ok_or_else(|| {
        Error::Failed(format!("unknown system image source {:?}", cfg.system_ota))
    })?;
    let mut offer = ImageOffer::default();
    for kind in SYSTEM_TYPES {
        let url = system_ota_url(&ota.channel, &ota.rom_type, &ota.arch, kind);
        let builds = match fetch.get(&url).await? {
            (200, body) => parse_builds(&body, kind)
                .map_err(|e| Error::Failed(format!("{url} isn't an update server's list: {e}")))?,
            // The channel doesn't have that type.
            (404, _) => continue,
            (code, _) => return Err(Error::Failed(format!("{url} answered HTTP {code}"))),
        };
        if *kind == ota.system_type {
            offer.installed = builds
                .iter()
                .find(|b| b.datetime == cfg.system_datetime)
                .cloned();
            offer.update |= newest(&builds).is_some_and(|b| b.datetime > cfg.system_datetime);
        }
        offer.system.extend(newest(&builds).cloned());
    }
    if let Some((_, vendor_type)) = parse_vendor_ota(&cfg.vendor_ota) {
        let url = &cfg.vendor_ota;
        if let (200, body) = fetch.get(url).await? {
            let builds = parse_builds(&body, &vendor_type)
                .map_err(|e| Error::Failed(format!("{url} isn't an update server's list: {e}")))?;
            offer.vendor = newest(&builds).cloned();
            offer.update |= offer
                .vendor
                .as_ref()
                .is_some_and(|b| b.datetime > cfg.vendor_datetime);
        }
    }
    Ok(offer)
}

fn preinstalled() -> Error {
    Error::Unavailable(
        "Android's images come with the system's packages, so they can't be changed here".into(),
    )
}

/// `GetImages`: `cfg` (`None` when Waydroid isn't initialized), with
/// whether waydroid-nvidia is installed and the step of a change underway.
pub fn images_of(
    cfg: Option<&Config>,
    defaults: &Defaults,
    nvidia_setup: bool,
    job: &str,
) -> Images {
    let mut out = Images {
        nvidia_setup,
        job: job.to_owned(),
        default_system_channel: defaults.system_channel.clone(),
        default_vendor_channel: defaults.vendor_channel.clone(),
        ..Images::default()
    };
    let Some(cfg) = cfg else {
        out.official = true;
        return out;
    };
    out.initialized = true;
    out.preinstalled = cfg.preinstalled();
    if let Some(ota) = parse_system_ota(&cfg.system_ota) {
        out.system_type = ota.system_type;
        out.rom_type = ota.rom_type;
        out.system_channel = ota.channel;
    }
    if let Some((channel, _)) = parse_vendor_ota(&cfg.vendor_ota) {
        out.vendor_channel = channel;
    }
    out.vendor_type = cfg.vendor_type.clone();
    out.system_datetime = cfg.system_datetime;
    out.vendor_datetime = cfg.vendor_datetime;
    out.nvidia_mode = cfg.nvidia_mode.clone();
    out.nvidia_native_gl = cfg.nvidia_native_gl;
    // waydroid-nvidia's own vendor channel comes with its driver mode.
    out.official = out.system_channel == defaults.system_channel
        && (out.vendor_channel == defaults.vendor_channel || !cfg.nvidia_mode.is_empty());
    out
}

/// What Waydroid's initializer gets (`Init`'s `a{ss}`, initializer.py:195-208,
/// 275-287).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitParams {
    pub system_channel: String,
    pub vendor_channel: String,
    pub system_type: String,
}

impl InitParams {
    pub fn as_map(&self) -> HashMap<&str, &str> {
        HashMap::from([
            ("system_channel", self.system_channel.as_str()),
            ("vendor_channel", self.vendor_channel.as_str()),
            ("system_type", self.system_type.as_str()),
        ])
    }
}

/// The steps of a change: Waydroid's initializer, then waydroid-nvidia's
/// setup with these arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub init: Option<InitParams>,
    pub nvidia: Option<Vec<String>>,
}

/// What `change` takes, from the installed `cfg` (`None`: not initialized),
/// the default channels, and whether waydroid-nvidia's setup is installed.
pub fn plan(
    cfg: Option<&Config>,
    defaults: &Defaults,
    change: &ImageChange,
    nvidia_setup: bool,
) -> Result<Plan> {
    if cfg.is_some_and(Config::preinstalled) {
        return Err(preinstalled());
    }
    let system = cfg.and_then(|c| parse_system_ota(&c.system_ota));
    let vendor = cfg
        .and_then(|c| parse_vendor_ota(&c.vendor_ota))
        .map(|(ch, _)| ch);
    let nvidia_now = cfg.map(|c| c.nvidia_mode.as_str()).unwrap_or("");

    let system_type = match &change.system_type {
        Some(t) if SYSTEM_TYPES.contains(&t.as_str()) => t.clone(),
        Some(t) => {
            return Err(Error::InvalidArgument(format!(
                "unknown system type {t:?}: VANILLA, FOSS or GAPPS"
            )))
        }
        None => system
            .as_ref()
            .map(|o| o.system_type.clone())
            .unwrap_or_else(|| defaults.system_type.clone()),
    };
    let system_channel = match &change.system_channel {
        Some(c) => channel(c)?,
        None => system
            .as_ref()
            .map(|o| o.channel.clone())
            .unwrap_or_else(|| defaults.system_channel.clone()),
    };
    let vendor_channel = match &change.vendor_channel {
        Some(c) => channel(c)?,
        // waydroid-nvidia points the vendor channel at its own; `waydroid
        // init` takes Waydroid's again, and its setup puts its own back
        // (its README, "Install").
        None if !nvidia_now.is_empty() => defaults.vendor_channel.clone(),
        None => vendor
            .clone()
            .unwrap_or_else(|| defaults.vendor_channel.clone()),
    };
    let moves = match &system {
        None => true,
        Some(o) => {
            o.system_type != system_type
                || o.channel != system_channel
                || (change.vendor_channel.is_some() && vendor.as_ref() != Some(&vendor_channel))
        }
    };
    let init = (moves || change.update).then_some(InitParams {
        system_channel,
        vendor_channel,
        system_type,
    });

    let gl = |on: bool| {
        [
            "--native-gl".to_owned(),
            if on { "on" } else { "off" }.to_owned(),
        ]
    };
    let nvidia = match (&change.nvidia_mode, change.nvidia_native_gl) {
        (Some(_), _) | (None, Some(_)) if !nvidia_setup => {
            return Err(Error::InvalidArgument(
                "waydroid-nvidia isn't installed".into(),
            ))
        }
        (Some(m), gl_on) if m == OFFICIAL_VENDOR => {
            if gl_on.is_some() {
                return Err(Error::InvalidArgument(
                    "Waydroid's own vendor image has no native OpenGL ES driver to choose".into(),
                ));
            }
            (!nvidia_now.is_empty()).then(|| vec!["--restore-official-vendor".to_owned()])
        }
        (Some(m), gl_on) if NVIDIA_MODES.contains(&m.as_str()) => {
            let same = m == nvidia_now
                && match gl_on {
                    None => true,
                    Some(on) => on == cfg.is_some_and(|c| c.nvidia_native_gl),
                };
            if same && init.is_none() {
                None
            } else {
                let mut args = vec!["--mode".to_owned(), m.clone()];
                args.extend(gl_on.map(gl).into_iter().flatten());
                Some(args)
            }
        }
        (Some(m), _) => {
            return Err(Error::InvalidArgument(format!(
                "unknown driver mode {m:?}: {}, or {OFFICIAL_VENDOR}",
                NVIDIA_MODES.join(", ")
            )))
        }
        (None, Some(on)) => {
            if nvidia_now.is_empty() {
                return Err(Error::InvalidArgument(
                    "no waydroid-nvidia driver mode is in use".into(),
                ));
            }
            Some(gl(on).to_vec())
        }
        // After `Init`, the setup puts its vendor image back.
        (None, None) => (init.is_some() && !nvidia_now.is_empty()).then(Vec::new),
    };
    if init.is_none() && nvidia.is_none() {
        return Err(Error::InvalidArgument("nothing to change".into()));
    }
    Ok(Plan { init, nvidia })
}

fn progress(step: &str, message: &str, done: u64, total: u64) -> ImagesEvent {
    ImagesEvent::Progress {
        step: step.to_owned(),
        message: message.to_owned(),
        done,
        total,
    }
}

/// Turns the initializer's `ProgressChanged` messages, Waydroid's log lines
/// and its download progress (initializer.py:245-273, http.py:89-90), into
/// progress, and keeps the last error line for a failure.
#[derive(Debug, Default)]
pub struct Tracker {
    downloading: String,
    error: String,
}

impl Tracker {
    pub fn feed(&mut self, message: &str) -> Option<ImagesEvent> {
        let mut last = None;
        for line in message.split(['\n', '\r']) {
            let line = line.trim();
            if !line.is_empty() {
                last = Some(self.line(line));
            }
        }
        last
    }

    fn line(&mut self, line: &str) -> ImagesEvent {
        if let Some(rest) = line.strip_prefix("[Downloading]") {
            let (done, total) = parse_download(rest).unwrap_or((0, 0));
            return progress("downloading", &self.downloading, done, total);
        }
        if let Some(url) = line.strip_prefix("Downloading ") {
            self.downloading = if url.contains("-vendor") {
                "Downloading the vendor image"
            } else if url.contains("-system") {
                "Downloading the system image"
            } else {
                "Downloading"
            }
            .to_owned();
            return progress("downloading", &self.downloading, 0, 0);
        }
        if line.starts_with("Validating ") {
            return progress("checking", "Checking the download", 0, 0);
        }
        if line.starts_with("Extracting to ") {
            return progress("installing", "Unpacking the image", 0, 0);
        }
        if is_error(line) {
            self.error = line.trim_start_matches("ERROR: ").to_owned();
        }
        progress("configuring", line, 0, 0)
    }

    /// Why the initializer stopped short.
    pub fn failure(&self) -> String {
        if self.error.is_empty() {
            "Waydroid couldn't change the images".to_owned()
        } else {
            self.error.clone()
        }
    }
}

/// `ERROR: …`, or a traceback's last line, such as `ValueError: …`.
fn is_error(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or("");
    line.starts_with("ERROR") || first.ends_with("Error:") || first.ends_with("Exception:")
}

/// `[Downloading] <done> MB/<total> MB …`, megabytes of 10⁶ bytes
/// (http.py:32-33,90), as bytes.
fn parse_download(rest: &str) -> Option<(u64, u64)> {
    let mut words = rest.split_whitespace();
    let done: f64 = words.next()?.parse().ok()?;
    let total: f64 = words.next()?.strip_prefix("MB/")?.parse().ok()?;
    Some(((done * 1e6).round() as u64, (total * 1e6).round() as u64))
}

/// Why `tool`, called by its bare name, didn't start: a missing one is
/// said the way the tool checks say it ("it needs curl"), not as the
/// system's "No such file or directory".
pub fn spawn_failed(tool: &str, what: &str, e: &std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::NotFound {
        Error::Unavailable(format!("it needs {what}"))
    } else {
        Error::Failed(format!("running {tool}: {e}"))
    }
}

/// `name` on `PATH`, if it is there and executable.
pub fn find_on_path(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// `program args` as root through `pkexec`, whose password dialog the
/// user's agent shows; every output line goes out as `step` progress.
/// pkexec exits 126 when the dialog was dismissed and 127 when not allowed.
pub async fn run_as_root(
    program: &Path,
    args: &[String],
    step: &str,
    events: &broadcast::Sender<ImagesEvent>,
    limit: Duration,
) -> Result<()> {
    let mut child = Command::new("pkexec")
        .arg(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| spawn_failed("pkexec", "polkit's pkexec", &e))?;
    let pgid = child.id();
    let mut out = BufReader::new(child.stdout.take().expect("piped")).lines();
    let mut err = BufReader::new(child.stderr.take().expect("piped")).lines();
    let mut last = String::new();
    let run = async {
        let (mut out_open, mut err_open) = (true, true);
        while out_open || err_open {
            let line = tokio::select! {
                l = out.next_line(), if out_open => l.ok().flatten().or_else(|| { out_open = false; None }),
                l = err.next_line(), if err_open => l.ok().flatten().or_else(|| { err_open = false; None }),
            };
            if let Some(line) = line.filter(|l| !l.trim().is_empty()) {
                last = line.trim().to_owned();
                let _ = events.send(progress(step, &last, 0, 0));
            }
        }
        child.wait().await
    };
    let status = match tokio::time::timeout(limit, run).await {
        Ok(status) => status.map_err(|e| Error::Failed(format!("waiting for pkexec: {e}")))?,
        Err(_) => {
            if let Some(pgid) = pgid {
                let _ = killpg(Pid::from_raw(pgid as i32), Signal::SIGKILL);
            }
            return Err(Error::Timeout(format!(
                "{} took longer than {} min",
                program.display(),
                limit.as_secs() / 60
            )));
        }
    };
    match status.code() {
        Some(0) => Ok(()),
        Some(126) => Err(Error::Cancelled("The password dialog was dismissed".into())),
        Some(127) => Err(Error::Failed(if last.is_empty() {
            "Not allowed to run it as root".into()
        } else {
            last
        })),
        _ => Err(Error::Failed(if last.is_empty() {
            format!("{} failed ({status})", program.display())
        } else {
            last
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_tool_is_named_and_another_failure_is_passed_on() {
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert!(matches!(
            spawn_failed("curl", "curl", &missing),
            Error::Unavailable(why) if why == "it needs curl"
        ));
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(matches!(
            spawn_failed("pkexec", "polkit's pkexec", &denied),
            Error::Failed(why) if why.starts_with("running pkexec: ")
        ));
    }

    const CFG: &str = "[waydroid]\n\
        arch = x86_64\n\
        vendor_type = MAINLINE\n\
        system_datetime = 1790512621\n\
        vendor_datetime = 1792667170\n\
        images_path = /var/lib/waydroid/images\n\
        system_ota = https://ota.waydro.id/system/lineage/waydroid_x86_64/GAPPS.json\n\
        vendor_ota = https://ota.waydro.id/vendor/waydroid_x86_64/MAINLINE.json\n\
        \n\
        [properties]\n\
        ro.hardware.gralloc = default\n";

    fn cfg() -> Config {
        Config::parse(CFG)
    }

    fn defaults() -> Defaults {
        Defaults::parse(None)
    }

    #[test]
    fn reads_waydroids_config() {
        let c = cfg();
        assert_eq!(c.system_datetime, 1790512621);
        assert_eq!(c.vendor_datetime, 1792667170);
        assert_eq!(c.vendor_type, "MAINLINE");
        assert!(!c.preinstalled());
        assert_eq!(c.nvidia_mode, "");
        // Only [waydroid]'s keys, in lower case, split at the first = or :.
        let w = ini_section("[waydroid]\nKey: a=b\n[other]\nkey = c\n", "waydroid");
        assert_eq!(w.get("key").map(String::as_str), Some("a=b"));
        let n = Config::parse(&format!(
            "{CFG}\n[waydroid]\nnvidia_driver_mode = venus\nnvidia_native_gl = on\n"
        ));
        assert_eq!(
            (n.nvidia_mode.as_str(), n.nvidia_native_gl),
            ("venus", true)
        );
        let pre = Config::parse("[waydroid]\nimages_path = /usr/share/waydroid-extra/images\n");
        assert!(pre.preinstalled());
    }

    #[test]
    fn splits_the_channels_urls() {
        let o = parse_system_ota(&cfg().system_ota).unwrap();
        assert_eq!(o.channel, DEFAULT_SYSTEM_CHANNEL);
        assert_eq!(
            (o.rom_type.as_str(), o.arch.as_str(), o.system_type.as_str()),
            ("lineage", "x86_64", "GAPPS")
        );
        assert_eq!(
            system_ota_url(&o.channel, &o.rom_type, &o.arch, "VANILLA"),
            "https://ota.waydro.id/system/lineage/waydroid_x86_64/VANILLA.json"
        );
        assert_eq!(
            parse_vendor_ota(&cfg().vendor_ota),
            Some((DEFAULT_VENDOR_CHANNEL.to_owned(), "MAINLINE".to_owned()))
        );
        assert_eq!(parse_system_ota("None"), None);
        assert_eq!(parse_system_ota("https://x/lineage/arm64/GAPPS.json"), None);
    }

    #[test]
    fn takes_the_distributions_channels() {
        let d = Defaults::parse(Some(
            "[channels]\nsystem_channel = https://example.org/system\nrom_type = bliss\n",
        ));
        assert_eq!(d.system_channel, "https://example.org/system");
        assert_eq!(d.vendor_channel, DEFAULT_VENDOR_CHANNEL);
        assert_eq!(
            (d.rom_type.as_str(), d.system_type.as_str()),
            ("bliss", "VANILLA")
        );
    }

    #[test]
    fn checks_channel_addresses() {
        assert_eq!(
            channel(" https://example.org/system/ ").unwrap(),
            "https://example.org/system"
        );
        assert!(channel("http://example.org").is_ok());
        assert!(channel("ftp://example.org").is_err());
        assert!(channel("https://").is_err());
        assert!(channel("https://exa mple.org").is_err());
    }

    #[test]
    fn names_androids_version() {
        assert_eq!(android_of("20.0"), "13");
        assert_eq!(android_of("18.1"), "11");
        assert_eq!(android_of("9"), "");
    }

    #[test]
    fn reads_a_channels_builds() {
        let json = r#"{"response": [
            {"datetime": 1790512621, "filename": "a.zip", "id": "x", "romtype": "GAPPS",
             "size": 1191198089, "url": "https://x/a.zip", "version": "20.0"},
            {"datetime": 1775208984, "size": 1, "version": "20.0"}]}"#;
        let builds = parse_builds(json, "GAPPS").unwrap();
        assert_eq!(builds.len(), 2);
        assert_eq!(
            builds[0],
            ImageBuild {
                kind: "GAPPS".into(),
                version: "20.0".into(),
                android: "13".into(),
                datetime: 1790512621,
                size: 1191198089,
            }
        );
        assert_eq!(newest(&builds).unwrap().datetime, 1790512621);
        assert!(parse_builds("<html>", "GAPPS").is_err());
    }

    /// Serves files by URL; anything else is a 404.
    struct Files(HashMap<String, String>);

    #[async_trait]
    impl Fetch for Files {
        async fn get(&self, url: &str) -> Result<(u16, String)> {
            Ok(match self.0.get(url) {
                Some(body) => (200, body.clone()),
                None => (404, String::new()),
            })
        }
    }

    fn list(builds: &[(i64, &str)]) -> String {
        let items: Vec<String> = builds
            .iter()
            .map(|(t, v)| format!(r#"{{"datetime": {t}, "version": "{v}", "size": 100}}"#))
            .collect();
        format!(r#"{{"response": [{}]}}"#, items.join(","))
    }

    #[tokio::test]
    async fn checks_what_the_channels_offer() {
        let base = "https://ota.waydro.id/system/lineage/waydroid_x86_64";
        let files = Files(HashMap::from([
            (
                format!("{base}/VANILLA.json"),
                list(&[(1790539062, "20.0")]),
            ),
            (format!("{base}/FOSS.json"), list(&[])),
            (
                format!("{base}/GAPPS.json"),
                list(&[(1790512621, "20.0"), (1775208984, "20.0")]),
            ),
            (cfg().vendor_ota, list(&[(1792667170, "20.0")])),
        ]));
        let offer = check(&files, &cfg()).await.unwrap();
        let kinds: Vec<&str> = offer.system.iter().map(|b| b.kind.as_str()).collect();
        // FOSS lists nothing, so it isn't offered.
        assert_eq!(kinds, ["VANILLA", "GAPPS"]);
        assert_eq!(offer.installed.as_ref().unwrap().datetime, 1790512621);
        assert_eq!(offer.vendor.as_ref().unwrap().kind, "MAINLINE");
        assert!(!offer.update);

        let mut newer = files.0.clone();
        newer.insert(
            format!("{base}/GAPPS.json"),
            list(&[(1800000000, "20.0"), (1790512621, "20.0")]),
        );
        assert!(check(&Files(newer), &cfg()).await.unwrap().update);

        let pre = Config::parse("[waydroid]\nimages_path = /usr/share/waydroid-extra/images\n");
        assert!(matches!(
            check(&files, &pre).await,
            Err(Error::Unavailable(_))
        ));
    }

    #[test]
    fn reports_the_installed_images() {
        let i = images_of(Some(&cfg()), &defaults(), false, "");
        assert!(i.initialized && i.official && !i.preinstalled);
        assert_eq!(
            (i.system_type.as_str(), i.rom_type.as_str()),
            ("GAPPS", "lineage")
        );
        assert_eq!(i.vendor_channel, DEFAULT_VENDOR_CHANNEL);
        assert_eq!(i.system_datetime, 1790512621);

        let other = Config {
            system_ota: "https://example.org/s/lineage/waydroid_x86_64/VANILLA.json".into(),
            ..cfg()
        };
        assert!(!images_of(Some(&other), &defaults(), false, "").official);
        // waydroid-nvidia's vendor channel comes with its mode.
        let nvidia = Config {
            vendor_ota: "https://example.org/nv/waydroid_x86_64/MAINLINE.json".into(),
            nvidia_mode: "nvidia-prolapse".into(),
            ..cfg()
        };
        assert!(images_of(Some(&nvidia), &defaults(), true, "").official);

        let none = images_of(None, &defaults(), true, "downloading");
        assert!(!none.initialized && none.nvidia_setup);
        assert_eq!(none.default_system_channel, DEFAULT_SYSTEM_CHANNEL);
        assert_eq!(none.job, "downloading");
    }

    fn change() -> ImageChange {
        ImageChange::default()
    }

    #[test]
    fn plans_a_system_type_change() {
        let p = plan(
            Some(&cfg()),
            &defaults(),
            &ImageChange {
                system_type: Some("VANILLA".into()),
                ..change()
            },
            false,
        )
        .unwrap();
        assert_eq!(
            p.init,
            Some(InitParams {
                system_channel: DEFAULT_SYSTEM_CHANNEL.into(),
                vendor_channel: DEFAULT_VENDOR_CHANNEL.into(),
                system_type: "VANILLA".into(),
            })
        );
        assert_eq!(p.nvidia, None);
        assert_eq!(p.init.unwrap().as_map()["system_type"], "VANILLA");
    }

    #[test]
    fn plans_updates_and_other_channels() {
        let d = defaults();
        // The same type: only with `update`.
        let same = ImageChange {
            system_type: Some("GAPPS".into()),
            ..change()
        };
        assert!(matches!(
            plan(Some(&cfg()), &d, &same, false),
            Err(Error::InvalidArgument(_))
        ));
        let update = ImageChange {
            update: true,
            ..change()
        };
        assert_eq!(
            plan(Some(&cfg()), &d, &update, false)
                .unwrap()
                .init
                .unwrap()
                .system_type,
            "GAPPS"
        );

        let other = ImageChange {
            system_channel: Some("https://example.org/system/".into()),
            ..change()
        };
        let p = plan(Some(&cfg()), &d, &other, false).unwrap().init.unwrap();
        assert_eq!(p.system_channel, "https://example.org/system");
        assert_eq!(p.vendor_channel, DEFAULT_VENDOR_CHANNEL);

        let bad = ImageChange {
            system_type: Some("FULL".into()),
            ..change()
        };
        assert!(matches!(
            plan(Some(&cfg()), &d, &bad, false),
            Err(Error::InvalidArgument(_))
        ));
        // Uninitialized: the defaults, or what is asked.
        let fresh = plan(None, &d, &change(), false).unwrap().init.unwrap();
        assert_eq!(fresh.system_type, "VANILLA");
        let pre = Config::parse("[waydroid]\nimages_path = /usr/share/waydroid-extra/images\n");
        assert!(matches!(
            plan(Some(&pre), &d, &update, false),
            Err(Error::Unavailable(_))
        ));
    }

    #[test]
    fn plans_waydroid_nvidias_modes() {
        let d = defaults();
        let to = |mode: &str| ImageChange {
            nvidia_mode: Some(mode.into()),
            ..change()
        };
        assert!(matches!(
            plan(Some(&cfg()), &d, &to("venus"), false),
            Err(Error::InvalidArgument(_))
        ));
        let p = plan(Some(&cfg()), &d, &to("venus"), true).unwrap();
        assert_eq!(
            (p.init, p.nvidia),
            (None, Some(vec!["--mode".into(), "venus".into()]))
        );
        // Already Waydroid's own: nothing to do.
        assert!(matches!(
            plan(Some(&cfg()), &d, &to(OFFICIAL_VENDOR), true),
            Err(Error::InvalidArgument(_))
        ));
        assert!(matches!(
            plan(Some(&cfg()), &d, &to("cuda"), true),
            Err(Error::InvalidArgument(_))
        ));

        let on = Config {
            vendor_ota: "https://example.org/nv/waydroid_x86_64/MAINLINE.json".into(),
            nvidia_mode: "nvidia-prolapse".into(),
            ..cfg()
        };
        let back = plan(Some(&on), &d, &to(OFFICIAL_VENDOR), true).unwrap();
        assert_eq!(back.nvidia, Some(vec!["--restore-official-vendor".into()]));
        let gl = ImageChange {
            nvidia_native_gl: Some(true),
            ..change()
        };
        assert_eq!(
            plan(Some(&on), &d, &gl, true).unwrap().nvidia,
            Some(vec!["--native-gl".into(), "on".into()])
        );
        // A system change takes Waydroid's vendor channel, then the setup
        // puts waydroid-nvidia's image back.
        let gapps = ImageChange {
            system_type: Some("VANILLA".into()),
            ..change()
        };
        let p = plan(Some(&on), &d, &gapps, true).unwrap();
        assert_eq!(p.init.unwrap().vendor_channel, DEFAULT_VENDOR_CHANNEL);
        assert_eq!(p.nvidia, Some(vec![]));
    }

    #[test]
    fn follows_the_initializers_messages() {
        let mut t = Tracker::default();
        let event = |step: &str, message: &str, done: u64, total: u64| {
            Some(progress(step, message, done, total))
        };
        assert_eq!(
            t.feed("Downloading https://sourceforge.net/x/lineage-20.0-20260927-GAPPS-waydroid_x86_64-system.zip\n"),
            event("downloading", "Downloading the system image", 0, 0)
        );
        assert_eq!(
            t.feed("\r[Downloading]  412.5 MB/1191.2 MB      5.12 MB/s(approx.)"),
            event(
                "downloading",
                "Downloading the system image",
                412_500_000,
                1_191_200_000
            )
        );
        assert_eq!(t.feed(" "), None);
        assert_eq!(
            t.feed("Validating system image\n"),
            event("checking", "Checking the download", 0, 0)
        );
        assert_eq!(
            t.feed("Extracting to /var/lib/waydroid/images\n"),
            event("installing", "Unpacking the image", 0, 0)
        );
        assert_eq!(
            t.feed("Stopping container\n"),
            event("configuring", "Stopping container", 0, 0)
        );
        assert_eq!(t.failure(), "Waydroid couldn't change the images");
        t.feed(
            "Exception during init\nTraceback (most recent call last):\n  File \"x\", line 1\n\
             ValueError: Downloaded system image hash doesn't match, expected: abc\n",
        );
        assert_eq!(
            t.failure(),
            "ValueError: Downloaded system image hash doesn't match, expected: abc"
        );
    }
}
