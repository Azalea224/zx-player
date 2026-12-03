//! Android's properties that zx-player sets for the user (integration doc
//! §6.20): the screen's density, the phone Android says it is, the
//! hwcomposer's reconnect on a resize, and Android's navigation bar. They live in `[properties]` of
//! Waydroid's root-owned `waydroid.cfg`, which Waydroid copies into
//! Android's base properties on `waydroid upgrade -o`, so one change is
//! one password dialog. Android reads them as it boots.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::images::{find_on_path, ini_section};
use super::network::run_root;
use crate::backend::{Error, Result, Tuning, TuningChange, TuningDevice};

/// The password dialog and `waydroid upgrade -o` together.
pub const ROOT_LIMIT: Duration = Duration::from_secs(600);

pub const DENSITY_PROP: &str = "ro.sf.lcd_density";
/// waydroid-nvidia's hwcomposer re-plugs its display on a new size only
/// with this set (integration doc §7, 2026-12-03); upstream's always does.
pub const RECONNECT_PROP: &str = "ro.vendor.composer.safe_primary_reconnect";
/// "1" tells Android the device has hardware keys, so it draws no
/// navigation bar (its window policy reads it at boot).
pub const NAVBAR_PROP: &str = "qemu.hw.mainkeys";
const DEVICE_PROPS: [&str; 3] = [
    "ro.product.brand",
    "ro.product.manufacturer",
    "ro.product.model",
];
/// What Android accepts as a density, about a watch to a 4K phone.
pub const DENSITIES: std::ops::RangeInclusive<u32> = 72..=640;

/// A phone for Android to say it is: games offer their higher graphics
/// and frame rate options by the model's name.
#[derive(Debug, PartialEq, Eq)]
pub struct Device {
    pub id: &'static str,
    pub name: &'static str,
    pub brand: &'static str,
    pub manufacturer: &'static str,
    pub model: &'static str,
}

/// Recent flagships with their own `ro.product.*` values. Only the brand,
/// the manufacturer and the model are set: the device's code name and
/// fingerprint stay the image's, which Google's device registration goes
/// by.
pub const DEVICES: &[Device] = &[
    Device {
        id: "pixel-7-pro",
        name: "Google Pixel 7 Pro",
        brand: "google",
        manufacturer: "Google",
        model: "Pixel 7 Pro",
    },
    Device {
        id: "galaxy-s23-ultra",
        name: "Samsung Galaxy S23 Ultra",
        brand: "samsung",
        manufacturer: "samsung",
        model: "SM-S918B",
    },
    Device {
        id: "oneplus-11",
        name: "OnePlus 11",
        brand: "OnePlus",
        manufacturer: "OnePlus",
        model: "CPH2449",
    },
    Device {
        id: "rog-phone-7",
        name: "ASUS ROG Phone 7",
        brand: "asus",
        manufacturer: "asus",
        model: "ASUS_AI2205_C",
    },
];

pub fn device(id: &str) -> Option<&'static Device> {
    DEVICES.iter().find(|d| d.id == id)
}

/// `waydroid.cfg` with the keys `ours` names taken out of `[properties]`
/// and `set`'s put in; every other line stays as it is. configparser
/// writes `key = value`, and reads keys in any case, so `ours` gets them
/// in lower case.
pub fn edit_properties(cfg: &str, ours: impl Fn(&str) -> bool, set: &[(&str, &str)]) -> String {
    let added: Vec<String> = set.iter().map(|(k, v)| format!("{k} = {v}")).collect();
    let mut out: Vec<String> = Vec::new();
    let (mut inside, mut found) = (false, false);
    // Before the blank lines that end the section, as configparser has it.
    let close = |out: &mut Vec<String>| {
        let at = out
            .iter()
            .rposition(|l| !l.trim().is_empty())
            .map_or(0, |i| i + 1);
        out.splice(at..at, added.iter().cloned());
    };
    for line in cfg.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if inside {
                close(&mut out);
            }
            inside = name.trim() == "properties";
            found |= inside;
        } else if inside {
            let key = trimmed.split(['=', ':']).next().unwrap_or("");
            if ours(&key.trim().to_ascii_lowercase()) {
                continue;
            }
        }
        out.push(line.to_owned());
    }
    if inside {
        close(&mut out);
    } else if !found && !added.is_empty() {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push("[properties]".to_owned());
        out.extend(added);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// What `waydroid.cfg`'s properties say now: the density (0 when the
/// image's own applies), the device's id (empty for the image's own, and
/// `custom` for values that aren't one of `DEVICES`), and the reconnect.
pub fn read(cfg: &str) -> (u32, String, bool) {
    let props = ini_section(cfg, "properties");
    let get = |key: &str| props.get(key).map(String::as_str).unwrap_or("");
    let density = get(DENSITY_PROP).parse().unwrap_or(0);
    let model = get("ro.product.model");
    let device = match DEVICES.iter().find(|d| {
        d.model == model
            && d.brand == get("ro.product.brand")
            && d.manufacturer == get("ro.product.manufacturer")
    }) {
        Some(d) => d.id.to_owned(),
        None if DEVICE_PROPS.iter().all(|k| get(k).is_empty()) => String::new(),
        None => "custom".to_owned(),
    };
    let reconnect = matches!(get(RECONNECT_PROP), "true" | "1");
    (density, device, reconnect)
}

/// Whether Android draws its navigation bar, as `waydroid.cfg` has it.
pub fn navbar(cfg: &str) -> bool {
    ini_section(cfg, "properties")
        .get(NAVBAR_PROP)
        .map(String::as_str)
        != Some("1")
}

/// `cfg` after `change`, or `None` when it changes nothing.
pub fn plan(cfg: &str, change: &TuningChange) -> Result<Option<String>> {
    let (density, current_device, reconnect) = read(cfg);
    let mut remove: Vec<&str> = Vec::new();
    let mut set: Vec<(&str, String)> = Vec::new();
    if let Some(wanted) = change.density.filter(|d| *d != density) {
        if wanted != 0 && !DENSITIES.contains(&wanted) {
            return Err(Error::InvalidArgument(format!(
                "density must be 0 or {} to {}",
                DENSITIES.start(),
                DENSITIES.end()
            )));
        }
        remove.push(DENSITY_PROP);
        if wanted != 0 {
            set.push((DENSITY_PROP, wanted.to_string()));
        }
    }
    if let Some(id) = change.device.as_deref().filter(|d| *d != current_device) {
        remove.extend(DEVICE_PROPS);
        if !id.is_empty() {
            let d = device(id)
                .ok_or_else(|| Error::InvalidArgument(format!("not a device profile: {id}")))?;
            set.push((DEVICE_PROPS[0], d.brand.to_owned()));
            set.push((DEVICE_PROPS[1], d.manufacturer.to_owned()));
            set.push((DEVICE_PROPS[2], d.model.to_owned()));
        }
    }
    if let Some(wanted) = change.reconnect.filter(|r| *r != reconnect) {
        remove.push(RECONNECT_PROP);
        if wanted {
            set.push((RECONNECT_PROP, "true".to_owned()));
        }
    }
    if let Some(wanted) = change.navbar.filter(|n| *n != navbar(cfg)) {
        remove.push(NAVBAR_PROP);
        if !wanted {
            set.push((NAVBAR_PROP, "1".to_owned()));
        }
    }
    if remove.is_empty() {
        return Ok(None);
    }
    let set: Vec<(&str, &str)> = set.iter().map(|(k, v)| (*k, v.as_str())).collect();
    Ok(Some(edit_properties(
        cfg,
        |key| remove.contains(&key),
        &set,
    )))
}

/// What a change runs, as found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub pkexec: PathBuf,
    pub sh: PathBuf,
}

pub fn tools_with(find: impl Fn(&str) -> Option<PathBuf>) -> std::result::Result<Tools, String> {
    let need = |name: &str, what: &str| find(name).ok_or_else(|| format!("it needs {what}"));
    Ok(Tools {
        pkexec: need("pkexec", "polkit's pkexec")?,
        sh: need("sh", "a shell (sh)")?,
    })
}

pub fn tools() -> std::result::Result<Tools, String> {
    tools_with(find_on_path)
}

/// `GetTuning`'s answer. `reconnect_known`: this Waydroid's hwcomposer
/// reads the reconnect property (waydroid-nvidia's does).
pub fn state(
    tools: &std::result::Result<Tools, String>,
    cfg: Option<&str>,
    reconnect_known: bool,
    busy: bool,
) -> Tuning {
    let reason = match (tools, cfg) {
        (Err(why), _) => why.clone(),
        (Ok(_), None) => "Waydroid isn't initialized".to_owned(),
        (Ok(_), Some(_)) => String::new(),
    };
    let (density, device, reconnect) = read(cfg.unwrap_or(""));
    Tuning {
        supported: reason.is_empty(),
        reason,
        density,
        device,
        devices: DEVICES
            .iter()
            .map(|d| TuningDevice {
                id: d.id.to_owned(),
                name: d.name.to_owned(),
            })
            .collect(),
        reconnect,
        reconnect_known,
        navbar: navbar(cfg.unwrap_or("")),
        busy,
    }
}

/// Writes `waydroid.cfg` through a rename and has Waydroid write its
/// properties file again. Waydroid exits 0 on most errors, so its output
/// is searched for one. $1 `waydroid.cfg`, $2 its new text, $3 waydroid.
const WRITE: &str = r#"set -e
printf '%s' "$2" > "$1.zx-new"
chmod 644 "$1.zx-new"
mv -f "$1.zx-new" "$1"
out=$("$3" upgrade -o 2>&1) || { printf '%s\n' "$out"; exit 1; }
case "$out" in
*ERROR*|*Traceback*) printf '%s\n' "$out"; exit 1 ;;
esac"#;

/// Writes `cfg` as `cfg_path` as root. `Cancelled` when the password
/// dialog was dismissed, and then nothing has changed.
pub async fn write(
    tools: &Tools,
    cfg_path: &Path,
    cfg: &str,
    waydroid: &Path,
    limit: Duration,
) -> Result<()> {
    let args = [
        "-c".to_owned(),
        WRITE.to_owned(),
        // $0, what ps and the password dialog's details show.
        "zx-player-tuning".to_owned(),
        cfg_path.display().to_string(),
        cfg.to_owned(),
        waydroid.display().to_string(),
    ];
    run_root(&tools.pkexec, &tools.sh, &args, limit).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

    const CFG: &str = "[waydroid]\n\
        arch = x86_64\n\
        \n\
        [properties]\n\
        debug.hwui.renderer = skiavk\n\
        ro.dalvik.vm.native.bridge = libndk_translation.so\n\
        \n";

    fn change(density: Option<u32>, device: Option<&str>, reconnect: Option<bool>) -> TuningChange {
        TuningChange {
            density,
            device: device.map(str::to_owned),
            reconnect,
            navbar: None,
        }
    }

    #[test]
    fn reads_nothing_from_a_config_without_our_properties() {
        assert_eq!(read(CFG), (0, String::new(), false));
        assert_eq!(read(""), (0, String::new(), false));
    }

    #[test]
    fn a_change_sets_only_what_it_names_and_keeps_the_rest() {
        let cfg = plan(CFG, &change(Some(240), Some("pixel-7-pro"), Some(true)))
            .unwrap()
            .unwrap();
        assert_eq!(read(&cfg), (240, "pixel-7-pro".to_owned(), true));
        assert!(cfg.contains("debug.hwui.renderer = skiavk\n"));
        assert!(cfg.contains("ro.dalvik.vm.native.bridge = libndk_translation.so\n"));
        assert!(cfg.contains("ro.product.model = Pixel 7 Pro\n"));
        assert!(cfg.starts_with("[waydroid]\narch = x86_64\n"));

        // One more change leaves the others' values alone.
        let cfg = plan(&cfg, &change(Some(320), None, None)).unwrap().unwrap();
        assert_eq!(read(&cfg), (320, "pixel-7-pro".to_owned(), true));
        assert_eq!(cfg.matches(DENSITY_PROP).count(), 1);
    }

    #[test]
    fn defaults_take_the_properties_out_again() {
        let set = plan(CFG, &change(Some(240), Some("oneplus-11"), Some(true)))
            .unwrap()
            .unwrap();
        let back = plan(&set, &change(Some(0), Some(""), Some(false)))
            .unwrap()
            .unwrap();
        assert_eq!(back, CFG);
    }

    #[test]
    fn the_navigation_bar_goes_and_comes_back() {
        assert!(navbar(CFG));
        let hide = TuningChange {
            navbar: Some(false),
            ..Default::default()
        };
        let hidden = plan(CFG, &hide).unwrap().unwrap();
        assert!(hidden.contains("qemu.hw.mainkeys = 1\n"), "{hidden}");
        assert!(!navbar(&hidden));
        assert_eq!(plan(&hidden, &hide).unwrap(), None);
        let show = TuningChange {
            navbar: Some(true),
            ..Default::default()
        };
        assert_eq!(plan(&hidden, &show).unwrap().unwrap(), CFG);
        assert_eq!(plan(CFG, &show).unwrap(), None);
    }

    #[test]
    fn the_same_values_again_are_no_change() {
        assert_eq!(
            plan(CFG, &change(Some(0), Some(""), Some(false))).unwrap(),
            None
        );
        assert_eq!(plan(CFG, &TuningChange::default()).unwrap(), None);
        let set = plan(CFG, &change(Some(240), None, None)).unwrap().unwrap();
        assert_eq!(plan(&set, &change(Some(240), None, None)).unwrap(), None);
    }

    #[test]
    fn bad_values_are_refused() {
        for density in [1, 71, 641, 5000] {
            assert!(matches!(
                plan(CFG, &change(Some(density), None, None)),
                Err(Error::InvalidArgument(_))
            ));
        }
        assert!(matches!(
            plan(CFG, &change(None, Some("nokia-3310"), None)),
            Err(Error::InvalidArgument(_))
        ));
        // `custom` is only ever read, never set.
        assert!(plan(CFG, &change(None, Some("custom"), None)).is_err());
    }

    #[test]
    fn a_hand_set_model_reads_as_custom_and_can_be_replaced() {
        let cfg = CFG.replace(
            "debug.hwui.renderer = skiavk\n",
            "debug.hwui.renderer = skiavk\nro.product.model = Fairphone 5\n",
        );
        assert_eq!(read(&cfg).1, "custom");
        let cfg = plan(&cfg, &change(None, Some("rog-phone-7"), None))
            .unwrap()
            .unwrap();
        assert_eq!(read(&cfg).1, "rog-phone-7");
        assert!(!cfg.contains("Fairphone"));
    }

    #[test]
    fn a_config_without_the_section_gets_one() {
        let cfg = plan(
            "[waydroid]\narch = x86_64\n",
            &change(Some(160), None, None),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            cfg,
            "[waydroid]\narch = x86_64\n\n[properties]\nro.sf.lcd_density = 160\n"
        );
    }

    #[test]
    fn device_ids_are_unique_and_models_differ() {
        for (i, a) in DEVICES.iter().enumerate() {
            for b in &DEVICES[i + 1..] {
                assert_ne!(a.id, b.id);
                assert_ne!(a.model, b.model);
            }
            assert_ne!(a.id, "custom");
            assert!(!a.id.is_empty());
        }
    }

    #[test]
    fn state_says_why_it_cant_change_anything() {
        let no_tools = Err("it needs polkit's pkexec".to_owned());
        let t = state(&no_tools, Some(CFG), false, false);
        assert!(!t.supported);
        assert_eq!(t.reason, "it needs polkit's pkexec");
        let ok = Ok(Tools {
            pkexec: "/usr/bin/pkexec".into(),
            sh: "/bin/sh".into(),
        });
        let t = state(&ok, None, false, false);
        assert!(!t.supported && t.reason.contains("initialized"));
        let t = state(&ok, Some(CFG), true, true);
        assert!(t.supported && t.reconnect_known && t.busy);
        assert_eq!(t.devices.len(), DEVICES.len());
    }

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

    /// A pkexec that runs its program as the user.
    fn fake_tools(dir: &Path) -> Tools {
        Tools {
            pkexec: script(dir, "pkexec", "exec \"$@\""),
            sh: find_on_path("sh").expect("sh on PATH"),
        }
    }

    #[tokio::test]
    async fn the_root_step_writes_the_config_and_runs_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let tools = fake_tools(dir.path());
        let cfg_path = dir.path().join("waydroid.cfg");
        std::fs::write(&cfg_path, CFG).unwrap();
        let log = dir.path().join("log");
        let waydroid = script(
            dir.path(),
            "waydroid",
            &format!("echo \"$@\" >> '{}'", log.display()),
        );
        let new = plan(CFG, &change(Some(240), None, None)).unwrap().unwrap();
        write(&tools, &cfg_path, &new, &waydroid, Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(&cfg_path).unwrap(), new);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "upgrade -o\n");
        assert!(!dir.path().join("waydroid.cfg.zx-new").exists());
    }

    #[tokio::test]
    async fn an_error_in_waydroids_output_fails_the_change() {
        let dir = tempfile::tempdir().unwrap();
        let tools = fake_tools(dir.path());
        let cfg_path = dir.path().join("waydroid.cfg");
        std::fs::write(&cfg_path, CFG).unwrap();
        let waydroid = script(dir.path(), "waydroid", "echo 'ERROR: no overlay'");
        let end = write(&tools, &cfg_path, CFG, &waydroid, Duration::from_secs(10)).await;
        match end {
            Err(Error::Failed(why)) => assert!(why.contains("no overlay"), "{why}"),
            other => panic!("{other:?}"),
        }
    }
}
