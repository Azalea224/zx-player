//! zxctl: minimal manual-test client for zx-playerd.
//!
//!     zxctl status
//!     zxctl start [--timeout <s>]   # waits for Ready (default 60 s)
//!     zxctl start --display <name>  # on a Wayland socket of the user's (StartOn),
//!                                   # held until ^C: the session is the caller's
//!     zxctl stop
//!     zxctl apps [--json] [--cached]  # --cached: from the launcher entries, never waking Android
//!     zxctl launch <package>
//!     zxctl install <apk>           # relative paths are made absolute here; also an
//!                                   # XAPK, APKS or APKM file (several APKs, over adb)
//!     zxctl remove <package>        # waits for the answer in Android's uninstall dialog
//!     zxctl watch                   # property changes and AppsChanged, until ^C
//!     zxctl images                  # Android's images (GetImages)
//!     zxctl images check            # what the update servers offer (CheckImages)
//!     zxctl images change [--type VANILLA|FOSS|GAPPS] [--system-channel <url>]
//!                         [--vendor-channel <url>] [--nvidia <mode>|official]
//!                         [--native-gl on|off] [--update]
//!                                   # stops Android, then follows the change
//!     zxctl images cancel
//!     zxctl network                 # Android's network options (GetNetwork)
//!     zxctl network block|unblock   # QUIC for Android, as root: asks for your password
//!     zxctl translation             # ARM translation for Android (GetTranslation)
//!     zxctl translation libndk|libhoudini|remove
//!     zxctl stores                  # app stores to add to Android (ListStores)
//!     zxctl stores <id>             # downloads one, checks its certificate, installs it
//!     zxctl adb [test]              # the daemon's adb channel (GetAdb, TestAdb)
//!     zxctl adb navbar-on|navbar-off  # Android's own navigation bar (SetNavigationBar)
//!     zxctl adb touches-on|touches-off  # every finger drawn on Android's screen (SetShowTouches)
//!     zxctl adb density             # Android's density as it says it is (GetDensity)
//!     zxctl adb density <dpi>       # set at once, 0 for Android's own again (SetDensity)
//!     zxctl background              # the background level now (the Background property)
//!     zxctl background muted|frozen # Android muted, or frozen (SetBackground), held
//!                                   # until ^C: the level is the caller's
//!     zxctl background off          # both undone
//!     zxctl tuning                  # Android's properties we set (GetTuning)
//!     zxctl tuning set [--density <dpi>] [--device <id>] [--reconnect on|off]
//!                                   # stops Android, downloads the layer, asks for your password
//!     zxctl update                  # whether a newer zx-player is out (CheckUpdate)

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
                     | remove <package> | watch | images [check | cancel] \
                     | images change [--type <type>] [--system-channel <url>] \
                     [--vendor-channel <url>] [--nvidia <mode>] [--native-gl on|off] [--update] \
                     | network [block | unblock] | update\n       \
                     zxctl translation [libndk | libhoudini | remove]\n\
       zxctl stores [<id>]\n\
       zxctl adb [test | navbar-on | navbar-off | touches-on | touches-off\n\
                  | density [<dpi, 0 for Android's own>]]\n\
       zxctl background [off | muted | frozen]\n\
       zxctl tuning [set [--density <dpi, 0 for the image's>] [--device <id, or none>]\n\
                         [--reconnect on|off]]";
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
    /// `images change`'s options.
    change: ImageOpts,
    /// `tuning set`'s options.
    tune: TuneOpts,
    /// `adb density`'s density to set, 0 for Android's own.
    density: Option<u32>,
}

/// `tuning set`'s options, as SetTuning takes them.
#[derive(Debug, Default, PartialEq)]
struct TuneOpts {
    density: Option<u32>,
    device: Option<String>,
    reconnect: Option<bool>,
}

impl TuneOpts {
    fn is_empty(&self) -> bool {
        *self == TuneOpts::default()
    }

    fn to_options(&self) -> HashMap<&str, Value<'_>> {
        let mut out = HashMap::new();
        if let Some(density) = self.density {
            out.insert("density", Value::from(density));
        }
        if let Some(device) = &self.device {
            out.insert("device", Value::from(device.as_str()));
        }
        if let Some(on) = self.reconnect {
            out.insert("reconnect", Value::from(on));
        }
        out
    }
}

/// `images change`'s options, as ChangeImages takes them.
#[derive(Debug, Default, PartialEq)]
struct ImageOpts {
    system_type: Option<String>,
    system_channel: Option<String>,
    vendor_channel: Option<String>,
    nvidia_mode: Option<String>,
    native_gl: Option<bool>,
    update: bool,
}

impl ImageOpts {
    fn is_empty(&self) -> bool {
        *self == ImageOpts::default()
    }

    fn to_options(&self) -> HashMap<&str, Value<'_>> {
        let mut out = HashMap::new();
        let texts = [
            ("system_type", &self.system_type),
            ("system_channel", &self.system_channel),
            ("vendor_channel", &self.vendor_channel),
            ("nvidia_mode", &self.nvidia_mode),
        ];
        for (key, v) in texts {
            if let Some(v) = v {
                out.insert(key, Value::from(v.as_str()));
            }
        }
        if let Some(on) = self.native_gl {
            out.insert("nvidia_native_gl", Value::from(on));
        }
        if self.update {
            out.insert("update", Value::from(true));
        }
        out
    }
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut words = Vec::new();
    let mut json = false;
    let mut cached = false;
    let mut timeout = DEFAULT_START_TIMEOUT;
    let mut display = None;
    let mut change = ImageOpts::default();
    let mut tune = TuneOpts::default();
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs {what}"))
        };
        match a.as_str() {
            "--type" => change.system_type = Some(value("VANILLA, FOSS or GAPPS")?),
            "--system-channel" => change.system_channel = Some(value("a URL")?),
            "--vendor-channel" => change.vendor_channel = Some(value("a URL")?),
            "--nvidia" => change.nvidia_mode = Some(value("a driver mode, or official")?),
            "--native-gl" => {
                change.native_gl = Some(match value("on or off")?.as_str() {
                    "on" => true,
                    "off" => false,
                    other => return Err(format!("--native-gl: on or off, not {other}")),
                })
            }
            "--update" => change.update = true,
            "--density" => {
                let v = value("a density in dpi, or 0")?;
                tune.density = Some(
                    v.parse()
                        .map_err(|_| format!("--density: a number, not {v}"))?,
                )
            }
            "--device" => {
                let v = value("a device profile's id, or none")?;
                tune.device = Some(if v == "none" { String::new() } else { v })
            }
            "--reconnect" => {
                tune.reconnect = Some(match value("on or off")?.as_str() {
                    "on" => true,
                    "off" => false,
                    other => return Err(format!("--reconnect: on or off, not {other}")),
                })
            }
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
    // Only `adb density` takes a word more: the density to set.
    let mut density = None;
    if let Some(extra) = words.next() {
        if cmd != "adb" || operand.as_deref() != Some("density") || words.next().is_some() {
            return Err(format!("unexpected argument {extra}"));
        }
        density = Some(
            extra
                .parse()
                .map_err(|_| format!("adb density: a number of dpi or 0, not {extra}"))?,
        );
    }
    if display.is_some() && cmd != "start" {
        return Err("--display goes with start only".into());
    }
    let changing = cmd == "images" && operand.as_deref() == Some("change");
    if !change.is_empty() && !changing {
        return Err(
            "--type, --system-channel, --vendor-channel, --nvidia, --native-gl and \
                    --update go with images change only"
                .into(),
        );
    }
    if changing && change.is_empty() {
        return Err(
            "images change needs something to change: --type, --system-channel, \
                    --vendor-channel, --nvidia, --native-gl or --update"
                .into(),
        );
    }
    let tuning = cmd == "tuning" && operand.as_deref() == Some("set");
    if !tuning && !tune.is_empty() {
        return Err("--density, --device and --reconnect go with tuning set only".into());
    }
    if tuning && tune.is_empty() {
        return Err("tuning set needs something to set: --density, --device or --reconnect".into());
    }
    match (cmd.as_str(), &operand) {
        ("adb", None) => Ok(Args {
            cmd,
            operand,
            json,
            cached,
            timeout,
            display,
            change,
            tune,
            density,
        }),
        ("adb", Some(sub))
            if [
                "test",
                "navbar-on",
                "navbar-off",
                "touches-on",
                "touches-off",
                "density",
            ]
            .contains(&sub.as_str()) =>
        {
            Ok(Args {
                cmd,
                operand,
                json,
                cached,
                timeout,
                display,
                change,
                tune,
                density,
            })
        }
        ("adb", Some(sub)) => Err(format!("unknown adb command {sub}")),
        ("tuning", None) => Ok(Args {
            cmd,
            operand,
            json,
            cached,
            timeout,
            display,
            change,
            tune,
            density,
        }),
        ("tuning", Some(sub)) if sub == "set" => Ok(Args {
            cmd,
            operand,
            json,
            cached,
            timeout,
            display,
            change,
            tune,
            density,
        }),
        ("tuning", Some(sub)) => Err(format!("unknown tuning command {sub}")),
        (
            "status" | "start" | "stop" | "apps" | "watch" | "images" | "network" | "update"
            | "translation" | "stores",
            None,
        )
        | ("stores", Some(_))
        | ("launch" | "install" | "remove", Some(_)) => Ok(Args {
            cmd,
            operand,
            json,
            cached,
            timeout,
            display,
            change,
            tune,
            density,
        }),
        ("images", Some(sub)) if ["check", "change", "cancel"].contains(&sub.as_str()) => {
            Ok(Args {
                cmd,
                operand,
                json,
                cached,
                timeout,
                display,
                change,
                tune,
                density,
            })
        }
        ("images", Some(sub)) => Err(format!("unknown images command {sub}")),
        ("network", Some(sub)) if ["block", "unblock"].contains(&sub.as_str()) => Ok(Args {
            cmd,
            operand,
            json,
            cached,
            timeout,
            display,
            change,
            tune,
            density,
        }),
        ("network", Some(sub)) => Err(format!("unknown network command {sub}")),
        ("translation", Some(sub))
            if ["libndk", "libhoudini", "remove"].contains(&sub.as_str()) =>
        {
            Ok(Args {
                cmd,
                operand,
                json,
                cached,
                timeout,
                display,
                change,
                tune,
                density,
            })
        }
        ("translation", Some(sub)) => Err(format!("unknown translation layer {sub}")),
        ("background", None) => Ok(Args {
            cmd,
            operand,
            json,
            cached,
            timeout,
            display,
            change,
            tune,
            density,
        }),
        ("background", Some(sub)) if ["off", "muted", "frozen"].contains(&sub.as_str()) => {
            Ok(Args {
                cmd,
                operand,
                json,
                cached,
                timeout,
                display,
                change,
                tune,
                density,
            })
        }
        ("background", Some(sub)) => Err(format!("unknown background level {sub}")),
        ("launch" | "remove", None) => Err(format!("{cmd} needs a package name")),
        ("install", None) => {
            Err("install needs the path of an APK, or of an XAPK, APKS or APKM file".into())
        }
        ("status" | "start" | "stop" | "apps" | "watch" | "update", Some(extra)) => {
            Err(format!("unexpected argument {extra}"))
        }
        (other, _) => Err(format!("unknown command {other}")),
    }
}

/// `GetDensity`'s reply, as `adb density` prints it.
fn format_density(reply: &HashMap<String, OwnedValue>) -> String {
    let number = |key: &str| {
        reply
            .get(key)
            .and_then(|v| v.downcast_ref::<u32>().ok())
            .unwrap_or(0)
    };
    let (physical, forced) = (number("physical"), number("override"));
    if forced == 0 {
        format!("Android draws at {physical} dpi, the density it booted with\n")
    } else {
        format!(
            "Android draws at {forced} dpi, set at run time over the {physical} dpi it booted with\n"
        )
    }
}

/// The daemon runs in another directory, so send it an absolute path.
/// The `Background` property, in a sentence.
fn format_background(level: &str) -> &'static str {
    match level {
        "muted" => "Android is muted for the background",
        "frozen" => "Android is frozen for the background",
        _ => "Android isn't in the background mode",
    }
}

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
    let mut background = proxy.receive_background_changed().await;
    loop {
        let event = tokio::select! {
            Some(_) = apps.next() => "AppsChanged".to_owned(),
            Some(c) = state.next() => format!("state={}", c.get().await?),
            Some(c) = ready.next() => format!("ready={}", c.get().await?),
            Some(c) = error.next() => format!("last_error={:?}", c.get().await?),
            Some(c) = gpu.next() => format!("gpu={:?}", c.get().await?),
            Some(c) = display.next() => format!("display={:?}", c.get().await?),
            Some(c) = background.next() => format!("background={:?}", c.get().await?),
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

fn get_i64(m: &HashMap<String, OwnedValue>, k: &str) -> i64 {
    m.get(k)
        .and_then(|v| v.downcast_ref::<i64>().ok())
        .unwrap_or(0)
}

fn get_u64(m: &HashMap<String, OwnedValue>, k: &str) -> u64 {
    m.get(k)
        .and_then(|v| v.downcast_ref::<u64>().ok())
        .unwrap_or(0)
}

/// A build's date, `YYYY-MM-DD` in UTC, from seconds since the epoch.
fn date_of(secs: i64) -> String {
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// One build of CheckImages' reply as a line.
fn format_build(m: &HashMap<String, OwnedValue>) -> String {
    let android = get_str(m, "android");
    format!(
        "{:<8}  LineageOS {:<5}  Android {:<3}  built {}  {:.0} MB",
        get_str(m, "type"),
        get_str(m, "version"),
        if android.is_empty() {
            "?".to_owned()
        } else {
            android
        },
        date_of(get_i64(m, "datetime")),
        get_u64(m, "size") as f64 / 1e6
    )
}

/// Follow ChangeImages until ImagesFinished; the signals' streams are
/// opened before the call.
async fn change_images(proxy: &ManagerProxy<'_>, opts: &ImageOpts) -> Result<(), Failure> {
    let mut progress = proxy.receive_images_progress().await?;
    let mut finished = proxy.receive_images_finished().await?;
    proxy.change_images(opts.to_options()).await?;
    loop {
        tokio::select! {
            Some(p) = progress.next() => {
                let a = p.args()?;
                let amount = if *a.total() > 0 {
                    format!("  {:.0}/{:.0} MB", *a.done() as f64 / 1e6, *a.total() as f64 / 1e6)
                } else {
                    String::new()
                };
                println!("{:<11} {}{amount}", a.step(), a.message());
            }
            Some(f) = finished.next() => {
                let a = f.args()?;
                return match a.result().as_str() {
                    "changed" => {
                        println!("changed; start Android again when you like");
                        Ok(())
                    }
                    result => Err(Failure::Local(format!("{result}: {}", a.message()))),
                };
            }
            else => {
                return Err(Failure::Bus(zbus::Error::Failure("daemon went away".into())))
            }
        }
    }
}

fn display(v: &Value<'_>) -> String {
    match v {
        Value::Str(s) => s.to_string(),
        other => other.to_string(),
    }
}

/// One line a store: its id, its state, its name and where it is from.
fn format_stores(stores: &[HashMap<String, OwnedValue>]) -> String {
    let text = |s: &HashMap<String, OwnedValue>, key: &str| {
        s.get(key)
            .and_then(|v| v.downcast_ref::<&str>().ok())
            .unwrap_or("")
            .to_owned()
    };
    let rows: Vec<[String; 4]> = stores
        .iter()
        .map(|s| {
            let installed = s
                .get("installed")
                .and_then(|v| v.downcast_ref::<bool>().ok())
                .unwrap_or(false);
            let (job, reason) = (text(s, "job"), text(s, "reason"));
            let state = if !job.is_empty() {
                job
            } else if installed {
                "installed".to_owned()
            } else if !reason.is_empty() {
                format!("unavailable ({reason})")
            } else {
                "not installed".to_owned()
            };
            [text(s, "id"), state, text(s, "name"), text(s, "source")]
        })
        .collect();
    let width = |i: usize| rows.iter().map(|r| r[i].len()).max().unwrap_or(0);
    let (iw, sw, nw) = (width(0), width(1), width(2));
    rows.iter()
        .map(|[id, state, name, source]| {
            format!("{id:<iw$}  {state:<sw$}  {name:<nw$}  {source}\n")
        })
        .collect()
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
        "images" => match args.operand.as_deref() {
            None => {
                let images: BTreeMap<_, _> = proxy.get_images().await?.into_iter().collect();
                let width = images.keys().map(String::len).max().unwrap_or(0);
                for (k, v) in &images {
                    println!("{k:<width$}  {}", display(v));
                }
            }
            Some("check") => {
                let offer = proxy.check_images().await?;
                let dict = |key: &str| {
                    offer
                        .get(key)
                        .and_then(|v| {
                            HashMap::<String, OwnedValue>::try_from(v.try_clone().ok()?).ok()
                        })
                        .filter(|m| !m.is_empty())
                };
                println!("system images:");
                if let Some(list) = offer
                    .get("system")
                    .and_then(|v| v.downcast_ref::<&Array>().ok())
                {
                    for build in list.iter() {
                        if let Ok(m) = HashMap::<String, OwnedValue>::try_from(
                            build.try_to_owned().expect("no fds"),
                        ) {
                            println!("  {}", format_build(&m));
                        }
                    }
                }
                match dict("vendor") {
                    Some(m) => println!("vendor image:\n  {}", format_build(&m)),
                    None => println!("vendor image: none offered"),
                }
                match dict("installed") {
                    Some(m) => println!("installed:\n  {}", format_build(&m)),
                    None => println!("installed: not listed by the update server"),
                }
                println!(
                    "update: {}",
                    if get_bool(&offer, "update") {
                        "yes"
                    } else {
                        "no"
                    }
                );
            }
            Some("change") => change_images(&proxy, &args.change).await?,
            Some("cancel") => {
                proxy.cancel_images().await?;
                println!("cancelling");
            }
            _ => unreachable!(),
        },
        "network" => match args.operand.as_deref() {
            None => {
                let network: BTreeMap<_, _> = proxy.get_network().await?.into_iter().collect();
                let width = network.keys().map(String::len).max().unwrap_or(0);
                for (k, v) in &network {
                    println!("{k:<width$}  {}", display(v));
                }
            }
            Some(sub) => {
                let block = sub == "block";
                eprintln!("zxctl: answer the password dialog (up to 5 min)");
                proxy.set_quic_blocked(block).await?;
                println!(
                    "{}",
                    if block {
                        "QUIC is blocked for Android: its apps download over TCP"
                    } else {
                        "QUIC isn't blocked for Android any more"
                    }
                );
            }
        },
        "translation" => match args.operand.as_deref() {
            None => {
                let state: BTreeMap<_, _> = proxy.get_translation().await?.into_iter().collect();
                let width = state.keys().map(String::len).max().unwrap_or(0);
                for (k, v) in &state {
                    println!("{k:<width$}  {}", display(v));
                }
            }
            Some(sub) => {
                let layer = if sub == "remove" { "" } else { sub };
                eprintln!(
                    "zxctl: Android stops, then answer the password dialog \
                     (a download comes first when installing)"
                );
                proxy.set_translation(layer).await?;
                println!(
                    "{}",
                    if layer.is_empty() {
                        "ARM translation is removed".to_owned()
                    } else {
                        format!("{layer} is installed: ARM apps run from Android's next start")
                    }
                );
            }
        },
        "stores" => match args.operand.as_deref() {
            None => print!("{}", format_stores(&proxy.list_stores().await?)),
            Some(id) => {
                eprintln!("zxctl: downloading {id}, checking its certificate, installing it");
                let package = proxy.install_store(id).await?;
                println!("installed {package}");
            }
        },
        "adb" => match args.operand.as_deref() {
            None => {
                let state: BTreeMap<_, _> = proxy.get_adb().await?.into_iter().collect();
                let width = state.keys().map(String::len).max().unwrap_or(0);
                for (k, v) in &state {
                    println!("{k:<width$}  {}", display(v));
                }
            }
            Some("test") => println!("Android {} answers over adb", proxy.test_adb().await?),
            Some("density") => {
                if let Some(dpi) = args.density {
                    proxy.set_density(dpi).await?;
                }
                print!("{}", format_density(&proxy.get_density().await?));
            }
            Some(sub @ ("touches-on" | "touches-off")) => {
                let shown = sub == "touches-on";
                proxy.set_show_touches(shown).await?;
                println!(
                    "Android {}",
                    if shown {
                        "draws every finger on its screen"
                    } else {
                        "no longer draws fingers"
                    }
                );
            }
            Some(sub) => {
                let shown = sub == "navbar-on";
                proxy.set_navigation_bar(shown).await?;
                println!(
                    "Android's navigation bar is {}",
                    if shown { "shown" } else { "taken away" }
                );
            }
        },
        "background" => match args.operand.as_deref() {
            None => println!("{}", format_background(&proxy.background().await?)),
            Some("off") => {
                proxy.set_background("").await?;
                println!("{}", format_background(""));
            }
            Some(level) => {
                proxy.set_background(level).await?;
                println!("{}", format_background(level));
                // The level is ours: it ends when this connection closes.
                eprintln!("zxctl: Android stays {level} while zxctl runs; ^C undoes it");
                tokio::signal::ctrl_c()
                    .await
                    .map_err(|e| Failure::Local(e.to_string()))?;
                proxy.set_background("").await?;
                println!("{}", format_background(""));
            }
        },
        "tuning" => match args.operand.as_deref() {
            None => {
                let state: BTreeMap<_, _> = proxy.get_tuning().await?.into_iter().collect();
                let width = state.keys().map(String::len).max().unwrap_or(0);
                for (k, v) in &state {
                    println!("{k:<width$}  {}", display(v));
                }
            }
            Some(_) => {
                eprintln!("zxctl: Android stops, then answer the password dialog");
                proxy.set_tuning(args.tune.to_options()).await?;
                println!("set: Android reads it at its next start");
            }
        },
        "update" => {
            let update: BTreeMap<_, _> = proxy.check_update().await?.into_iter().collect();
            let width = update.keys().map(String::len).max().unwrap_or(0);
            for (k, v) in &update {
                println!("{k:<width$}  {}", display(v));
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
    fn parses_images_commands() {
        assert_eq!(args(&["images"]).unwrap().operand, None);
        assert_eq!(
            args(&["images", "check"]).unwrap().operand.as_deref(),
            Some("check")
        );
        assert!(args(&["images", "frob"]).is_err());
        let a = args(&["images", "change", "--type", "GAPPS", "--native-gl", "off"]).unwrap();
        assert_eq!(a.change.system_type.as_deref(), Some("GAPPS"));
        assert_eq!(a.change.native_gl, Some(false));
        let options = a.change.to_options();
        assert_eq!(options.len(), 2);
        assert_eq!(options["system_type"], Value::from("GAPPS"));
        assert!(args(&["images", "change"]).is_err());
        assert!(args(&["images", "change", "--native-gl", "maybe"]).is_err());
        assert!(args(&["images", "change", "--type"]).is_err());
        assert!(args(&["status", "--update"]).is_err());
        assert!(args(&["images", "check", "--update"]).is_err());
        assert!(
            args(&["images", "change", "--update"])
                .unwrap()
                .change
                .update
        );
    }

    #[test]
    fn parses_update() {
        assert_eq!(args(&["update"]).unwrap().cmd, "update");
        assert!(args(&["update", "now"]).is_err());
    }

    #[test]
    fn parses_adb_commands() {
        assert_eq!(args(&["adb"]).unwrap().operand, None);
        assert_eq!(
            args(&["adb", "test"]).unwrap().operand.as_deref(),
            Some("test")
        );
        assert!(args(&["adb", "shell"]).is_err());
    }

    #[test]
    fn parses_adb_density() {
        let read = args(&["adb", "density"]).unwrap();
        assert_eq!(
            (read.operand.as_deref(), read.density),
            (Some("density"), None)
        );
        assert_eq!(args(&["adb", "density", "320"]).unwrap().density, Some(320));
        assert_eq!(args(&["adb", "density", "0"]).unwrap().density, Some(0));
        assert!(args(&["adb", "density", "high"]).is_err());
        assert!(args(&["adb", "density", "320", "240"]).is_err());
        // No other command takes a word more.
        assert!(args(&["adb", "test", "320"]).is_err());
        assert!(args(&["tuning", "set", "320"]).is_err());
    }

    #[test]
    fn prints_the_density_android_has() {
        let reply = |physical: u32, forced: u32| -> HashMap<String, OwnedValue> {
            HashMap::from([
                ("physical".to_owned(), OwnedValue::from(physical)),
                ("override".to_owned(), OwnedValue::from(forced)),
            ])
        };
        assert_eq!(
            format_density(&reply(240, 0)),
            "Android draws at 240 dpi, the density it booted with\n"
        );
        assert_eq!(
            format_density(&reply(240, 320)),
            "Android draws at 320 dpi, set at run time over the 240 dpi it booted with\n"
        );
    }

    #[test]
    fn parses_background_commands() {
        assert_eq!(args(&["background"]).unwrap().operand, None);
        for level in ["off", "muted", "frozen"] {
            assert_eq!(
                args(&["background", level]).unwrap().operand.as_deref(),
                Some(level)
            );
        }
        assert!(args(&["background", "asleep"]).is_err());
        assert!(args(&["background", "muted", "frozen"]).is_err());
        assert!(format_background("frozen").contains("frozen"));
        assert!(format_background("").contains("isn't"));
    }

    #[test]
    fn parses_tuning_commands() {
        assert_eq!(args(&["tuning"]).unwrap().operand, None);
        let set = args(&[
            "tuning",
            "set",
            "--density",
            "240",
            "--device",
            "none",
            "--reconnect",
            "on",
        ])
        .unwrap();
        assert_eq!(set.tune.density, Some(240));
        assert_eq!(set.tune.device.as_deref(), Some(""));
        assert_eq!(set.tune.reconnect, Some(true));
        assert!(args(&["tuning", "set"]).is_err());
        assert!(args(&["tuning", "--density", "240"]).is_err());
        assert!(args(&["tuning", "get"]).is_err());
        assert!(args(&["tuning", "set", "--density", "high"]).is_err());
        assert!(args(&["status", "--reconnect", "on"]).is_err());
    }

    #[test]
    fn parses_and_prints_stores() {
        assert_eq!(args(&["stores"]).unwrap().operand, None);
        assert_eq!(
            args(&["stores", "fdroid"]).unwrap().operand.as_deref(),
            Some("fdroid")
        );
        assert!(args(&["stores", "fdroid", "now"]).is_err());

        let store = |id: &str, installed: bool, reason: &str, job: &str| {
            HashMap::from(
                [
                    ("id", Value::from(id)),
                    ("name", Value::from(id.to_uppercase())),
                    ("source", Value::from("example.org")),
                    ("installed", Value::from(installed)),
                    ("reason", Value::from(reason)),
                    ("job", Value::from(job)),
                ]
                .map(|(k, v)| (k.to_owned(), OwnedValue::try_from(v).unwrap())),
            )
        };
        assert_eq!(
            format_stores(&[
                store("a", true, "", ""),
                store("bb", false, "", ""),
                store("c", false, "it needs curl", ""),
                store("d", false, "", "checking"),
            ]),
            "a   installed                    A   example.org\n\
             bb  not installed                BB  example.org\n\
             c   unavailable (it needs curl)  C   example.org\n\
             d   checking                     D   example.org\n"
        );
    }

    #[test]
    fn parses_translation_commands() {
        assert_eq!(args(&["translation"]).unwrap().operand, None);
        for sub in ["libndk", "libhoudini", "remove"] {
            assert_eq!(
                args(&["translation", sub]).unwrap().operand.as_deref(),
                Some(sub)
            );
        }
        assert!(args(&["translation", "qemu"]).is_err());
        assert!(args(&["translation", "libndk", "now"]).is_err());
    }

    #[test]
    fn parses_network_commands() {
        assert_eq!(args(&["network"]).unwrap().operand, None);
        for sub in ["block", "unblock"] {
            assert_eq!(
                args(&["network", sub]).unwrap().operand.as_deref(),
                Some(sub)
            );
        }
        assert!(args(&["network", "quic"]).is_err());
        assert!(args(&["network", "block", "now"]).is_err());
        assert!(args(&["network", "block", "--update"]).is_err());
    }

    #[test]
    fn dates_builds() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(1790512621), "2026-09-27");
        assert_eq!(date_of(951_782_400), "2000-02-29");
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
