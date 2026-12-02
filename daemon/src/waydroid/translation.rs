//! ARM translation for Android on x86 (integration doc §6.19): a native
//! bridge that runs ARM apps' code, so ARM-only apps install and start.
//! Neither bridge is free software, so nothing here ships one. The user
//! asks for it, and the daemon downloads the archive from the repository
//! waydroid_script also uses, checks it against a pinned checksum, unpacks
//! it as the user, and only then copies it into Waydroid's overlay and
//! sets the properties as root through `pkexec`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use super::images::{find_on_path, ini_section};
use super::network::run_root;
use crate::backend::{Error, Result, Translation, TranslationLayer};

/// Where Waydroid looks for files to lay over the system image
/// (`mount_overlays`); the bridges belong under its `system`.
pub const OVERLAY: &str = "/var/lib/waydroid/overlay";
/// The only Android version the pinned archives are for.
pub const ANDROID: &str = "13";
/// The password dialog, the copy and `waydroid upgrade -o` together.
pub const ROOT_LIMIT: Duration = Duration::from_secs(600);
/// The download: GitHub's archives come slowly at times.
pub const DOWNLOAD_LIMIT: Duration = Duration::from_secs(1800);
const TOOL_LIMIT: Duration = Duration::from_secs(120);

/// A native bridge: where its archive is, and what installing it means.
#[derive(Debug, PartialEq, Eq)]
pub struct Layer {
    pub id: &'static str,
    pub name: &'static str,
    /// `owner/repository` on GitHub, and the commit whose archive it is.
    pub repo: &'static str,
    pub commit: &'static str,
    /// The archive's SHA-256 and size in bytes.
    pub sha256: &'static str,
    pub size: u64,
    /// The bridge's library, `ro.dalvik.vm.native.bridge`'s value.
    pub bridge: &'static str,
    /// Properties besides the ones every bridge sets (`COMMON_PROPS`).
    pub props: &'static [(&'static str, &'static str)],
    /// What the archive's `prebuilts` puts under `system`, to remove it
    /// again; a trailing `*` matches the rest of a name.
    pub files: &'static [&'static str],
    /// An init file that replaces the archive's: its path under `system`
    /// and its text.
    pub init: Option<(&'static str, &'static str)>,
}

/// What makes Android, and so the app stores, count the ARM ABIs as its
/// own, and sends ARM code to the bridge.
pub const COMMON_PROPS: &[(&str, &str)] = &[
    (
        "ro.product.cpu.abilist",
        "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi",
    ),
    ("ro.product.cpu.abilist32", "x86,armeabi-v7a,armeabi"),
    ("ro.product.cpu.abilist64", "x86_64,arm64-v8a"),
    ("ro.enable.native.bridge.exec", "1"),
    ("ro.dalvik.vm.isa.arm", "x86"),
    ("ro.dalvik.vm.isa.arm64", "x86_64"),
];
const BRIDGE_PROP: &str = "ro.dalvik.vm.native.bridge";

/// Houdini's init file. The archive's own reads the binfmt_misc entries
/// from /vendor and waits for a property nothing sets, and here they are
/// under /system, so this registers ARM programs with the kernel instead,
/// the way libndk_translation's init file does.
const HOUDINI_RC: &str = "\
on early-init
    mount binfmt_misc binfmt_misc /proc/sys/fs/binfmt_misc

on property:ro.enable.native.bridge.exec=1
    copy /system/etc/binfmt_misc/arm_exe /proc/sys/fs/binfmt_misc/register
    copy /system/etc/binfmt_misc/arm_dyn /proc/sys/fs/binfmt_misc/register
    copy /system/etc/binfmt_misc/arm64_exe /proc/sys/fs/binfmt_misc/register
    copy /system/etc/binfmt_misc/arm64_dyn /proc/sys/fs/binfmt_misc/register
";

/// The bridges, with the archives waydroid_script names for Android 13
/// (stuff/ndk.py:10-13, stuff/houdini.py:11-14). Checksums and file lists
/// are from the archives themselves, read 2026-12-03.
pub const LAYERS: &[Layer] = &[
    Layer {
        id: "libndk",
        name: "libndk_translation",
        repo: "supremegamers/vendor_google_proprietary_ndk_translation-prebuilt",
        commit: "68734c52556d3d7a6db34c603dd9276915c29f2f",
        sha256: "a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0",
        size: 17_827_087,
        bridge: "libndk_translation.so",
        props: &[
            ("ro.vendor.enable.native.bridge.exec", "1"),
            ("ro.vendor.enable.native.bridge.exec64", "1"),
            ("ro.ndk_translation.version", "0.2.3"),
        ],
        files: &[
            "bin/arm",
            "bin/arm64",
            "bin/ndk_translation_program_runner_binfmt_misc",
            "bin/ndk_translation_program_runner_binfmt_misc_arm64",
            "etc/binfmt_misc",
            "etc/cpuinfo.arm.txt",
            "etc/cpuinfo.arm64.txt",
            "etc/ld.config.arm.txt",
            "etc/ld.config.arm64.txt",
            "etc/init/ndk_translation.rc",
            "lib/arm",
            "lib64/arm64",
            "lib/libndk_translation*",
            "lib64/libndk_translation*",
        ],
        init: None,
    },
    Layer {
        id: "libhoudini",
        name: "libhoudini",
        repo: "supremegamers/vendor_intel_proprietary_houdini",
        commit: "2f8f088671182e17e67321e098e8411a3972a628",
        sha256: "2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5",
        size: 75_152_963,
        bridge: "libhoudini.so",
        props: &[],
        files: &[
            "bin/houdini",
            "bin/houdini64",
            "etc/binfmt_misc",
            "etc/init/houdini.rc",
            "lib/arm",
            "lib64/arm64",
            "lib/libhoudini.so",
            "lib64/libhoudini.so",
        ],
        init: Some(("etc/init/houdini.rc", HOUDINI_RC)),
    },
];

impl Layer {
    pub fn url(&self) -> String {
        format!(
            "https://github.com/{}/archive/{}.zip",
            self.repo, self.commit
        )
    }

    /// The archive's own top directory: the repository's name and commit.
    pub fn top_dir(&self) -> String {
        let name = self.repo.rsplit('/').next().unwrap_or(self.repo);
        format!("{name}-{}", self.commit)
    }

    /// Every property installing it sets.
    pub fn all_props(&self) -> Vec<(&'static str, &'static str)> {
        let mut props = COMMON_PROPS.to_vec();
        props.push((BRIDGE_PROP, self.bridge));
        props.extend_from_slice(self.props);
        props
    }
}

pub fn layer(id: &str) -> Option<&'static Layer> {
    LAYERS.iter().find(|l| l.id == id)
}

/// The id of the bridge `waydroid.cfg`'s properties name, or empty.
pub fn installed_in(cfg: &str) -> &'static str {
    let props = ini_section(cfg, "properties");
    let bridge = props.get(BRIDGE_PROP).map(String::as_str).unwrap_or("");
    LAYERS
        .iter()
        .find(|l| l.bridge == bridge)
        .map_or("", |l| l.id)
}

/// The bridge to offer first: Houdini is Intel's, and libndk_translation
/// is the one that runs well on AMD.
pub fn recommended(cpuinfo: &str) -> &'static str {
    let intel = cpuinfo
        .lines()
        .find(|l| l.starts_with("vendor_id"))
        .is_some_and(|l| l.contains("GenuineIntel"));
    if intel {
        "libhoudini"
    } else {
        "libndk"
    }
}

/// `waydroid.cfg` with every bridge's properties taken out of
/// `[properties]` and `set`'s put in; every other line stays as it is.
/// configparser writes `key = value`, and reads keys in any case.
pub fn edit_properties(cfg: &str, set: &[(&str, &str)]) -> String {
    let ours = |key: &str| {
        let key = key.trim().to_ascii_lowercase();
        key == BRIDGE_PROP
            || COMMON_PROPS.iter().any(|(k, _)| *k == key)
            || LAYERS
                .iter()
                .any(|l| l.props.iter().any(|(k, _)| *k == key))
    };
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
            if ours(key) {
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

/// What installing a bridge runs, as found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub pkexec: PathBuf,
    pub sh: PathBuf,
    pub curl: PathBuf,
    pub bsdtar: PathBuf,
    pub sha256sum: PathBuf,
    pub debugfs: PathBuf,
}

pub fn tools_with(find: impl Fn(&str) -> Option<PathBuf>) -> std::result::Result<Tools, String> {
    let need = |name: &str, what: &str| find(name).ok_or_else(|| format!("it needs {what}"));
    Ok(Tools {
        pkexec: need("pkexec", "polkit's pkexec")?,
        sh: need("sh", "a shell (sh)")?,
        curl: need("curl", "curl")?,
        bsdtar: need("bsdtar", "libarchive's bsdtar")?,
        sha256sum: need("sha256sum", "sha256sum")?,
        debugfs: need("debugfs", "e2fsprogs' debugfs")?,
    })
}

pub fn tools() -> std::result::Result<Tools, String> {
    tools_with(|name| {
        find_on_path(name).or_else(|| {
            ["/usr/sbin", "/sbin", "/usr/bin", "/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(name))
                .find(|p| p.is_file())
        })
    })
}

/// Why no bridge can be installed with this `waydroid.cfg` and Android
/// version, in a few words; `None` when one can.
pub fn unsupported(cfg: Option<&str>, android: &str) -> Option<String> {
    let Some(cfg) = cfg else {
        return Some("Waydroid isn't initialized".into());
    };
    let w = ini_section(cfg, "waydroid");
    let get = |key: &str| w.get(key).map(String::as_str).unwrap_or("");
    if get("arch") != "x86_64" {
        return Some("Android here isn't x86_64, so it has nothing to translate".into());
    }
    if !get("mount_overlays").eq_ignore_ascii_case("true") {
        return Some("Waydroid's overlays are off (mount_overlays)".into());
    }
    match android {
        ANDROID => None,
        "" => Some("Android's version couldn't be read from its system image".into()),
        other => Some(format!(
            "it needs an Android {ANDROID} image, and this one is Android {other}"
        )),
    }
}

/// `GetTranslation`'s answer.
pub fn state(
    tools: &std::result::Result<Tools, String>,
    cfg: Option<&str>,
    android: &str,
    cpuinfo: &str,
    job: (&str, u64, u64),
) -> Translation {
    let reason = match tools {
        Err(why) => why.clone(),
        Ok(_) => unsupported(cfg, android).unwrap_or_default(),
    };
    Translation {
        supported: reason.is_empty(),
        reason,
        installed: installed_in(cfg.unwrap_or("")).to_owned(),
        recommended: recommended(cpuinfo).to_owned(),
        android: android.to_owned(),
        layers: LAYERS
            .iter()
            .map(|l| TranslationLayer {
                id: l.id.to_owned(),
                name: l.name.to_owned(),
                source: format!("github.com/{}", l.repo),
                size: l.size,
            })
            .collect(),
        job: job.0.to_owned(),
        done: job.1,
        total: job.2,
    }
}

/// A tool's output, or why it failed: its last line of output.
async fn run(program: &Path, args: &[&str], limit: Duration) -> Result<String> {
    let name = program
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| Error::Failed(format!("running {name}: {e}")))?;
    let out = tokio::time::timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| Error::Timeout(format!("{name} took longer than {} s", limit.as_secs())))?
        .map_err(|e| Error::Failed(format!("running {name}: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let why = err.lines().rev().find(|l| !l.trim().is_empty());
        return Err(Error::Failed(match why {
            Some(why) => format!("{name}: {}", why.trim()),
            None => format!("{name} failed ({})", out.status),
        }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Android's version, from `build.prop` in the system image under
/// `images_path`: debugfs reads the ext4 image without mounting it, and
/// the image is readable by everyone. Empty when it can't be read.
pub async fn android_version(debugfs: &Path, cfg: &str) -> String {
    let w = ini_section(cfg, "waydroid");
    let Some(images) = w.get("images_path") else {
        return String::new();
    };
    let image = Path::new(images).join("system.img");
    let image = image.to_string_lossy();
    let args = ["-R", "cat /system/build.prop", &image];
    match run(debugfs, &args, Duration::from_secs(10)).await {
        Ok(text) => release_of(&text),
        Err(_) => String::new(),
    }
}

/// `ro.build.version.release`'s value in a `build.prop`.
pub fn release_of(build_prop: &str) -> String {
    build_prop
        .lines()
        .find_map(|l| l.trim().strip_prefix("ro.build.version.release="))
        .unwrap_or("")
        .trim()
        .to_owned()
}

async fn sha256(tools: &Tools, file: &Path) -> Result<String> {
    let out = run(&tools.sha256sum, &[&file.to_string_lossy()], TOOL_LIMIT).await?;
    Ok(out.split_whitespace().next().unwrap_or("").to_owned())
}

/// The layer's archive in `cache`, downloaded unless the one there already
/// has the pinned checksum. `progress` hears the bytes so far.
pub async fn download(
    tools: &Tools,
    layer: &Layer,
    url: &str,
    cache: &Path,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<PathBuf> {
    std::fs::create_dir_all(cache)
        .map_err(|e| Error::Failed(format!("creating {}: {e}", cache.display())))?;
    let file = cache.join(format!("{}-{}.zip", layer.id, layer.commit));
    if file.is_file() && sha256(tools, &file).await? == layer.sha256 {
        return Ok(file);
    }
    let part = cache.join(format!("{}.part", layer.id));
    let _ = std::fs::remove_file(&part);
    let limit = DOWNLOAD_LIMIT.as_secs().to_string();
    // Twice the size, so a wrong archive stops early instead of filling the disk.
    let most = (layer.size * 2).to_string();
    let part_name = part.to_string_lossy().into_owned();
    let args = [
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--max-time",
        &limit,
        "--max-filesize",
        &most,
        "--output",
        &part_name,
        "--",
        url,
    ];
    let fetch = run(&tools.curl, &args, DOWNLOAD_LIMIT + TOOL_LIMIT);
    tokio::pin!(fetch);
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    let end = loop {
        tokio::select! {
            end = &mut fetch => break end,
            _ = tick.tick() => progress(part.metadata().map_or(0, |m| m.len())),
        }
    };
    if let Err(e) = end {
        let _ = std::fs::remove_file(&part);
        return Err(Error::Failed(format!("the download failed: {e}")));
    }
    let sum = sha256(tools, &part).await?;
    if sum != layer.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(Error::Failed(format!(
            "the download from {url} isn't the archive expected (SHA-256 {sum}), so nothing was installed"
        )));
    }
    std::fs::rename(&part, &file)
        .map_err(|e| Error::Failed(format!("keeping the download: {e}")))?;
    Ok(file)
}

/// The archive's `prebuilts`, unpacked into a fresh `dir`, with the
/// layer's own init file in place of the archive's.
pub async fn unpack(tools: &Tools, layer: &Layer, archive: &Path, dir: &Path) -> Result<()> {
    let fail = |what: &str, e: std::io::Error| Error::Failed(format!("{what}: {e}"));
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| fail("clearing the unpacked files", e))?;
    }
    std::fs::create_dir_all(dir).map_err(|e| fail("creating the unpack directory", e))?;
    let member = format!("{}/prebuilts", layer.top_dir());
    let args = [
        "-x",
        "-f",
        &archive.to_string_lossy(),
        "-C",
        &dir.to_string_lossy(),
        "--strip-components",
        "2",
        "--no-same-owner",
        &member,
    ];
    run(&tools.bsdtar, &args, TOOL_LIMIT).await?;
    for lib in ["lib", "lib64"] {
        if !dir.join(lib).join(layer.bridge).is_file() {
            return Err(Error::Failed(format!(
                "the archive has no {lib}/{}",
                layer.bridge
            )));
        }
    }
    if let Some((path, text)) = layer.init {
        let init = dir.join(path);
        let parent = init.parent().expect("under dir");
        std::fs::create_dir_all(parent).map_err(|e| fail("creating etc/init", e))?;
        std::fs::write(&init, text).map_err(|e| fail("writing the init file", e))?;
    }
    Ok(())
}

/// Removes every bridge's files from the overlay's `system`, copies the
/// unpacked one in with root's ownership (group shell and mode 755 under
/// `bin`, as Android's own), writes `waydroid.cfg`, and has Waydroid write
/// its properties file again. Waydroid exits 0 on most errors, so its
/// output is searched for one.
/// $1 the overlay's `system`, $2 `waydroid.cfg`, $3 its new text, $4
/// waydroid, $5 the unpacked directory or empty, $6 what to remove and $7
/// what was installed, one path a line.
const APPLY: &str = r#"set -e
sys="$1"
IFS='
'
for f in $6; do rm -rf -- "$sys"/$f; done
if [ -n "$5" ]; then
    mkdir -p "$sys"
    cp -R -P "$5"/. "$sys"/
    for f in $7; do
        for p in "$sys"/$f; do
            [ -e "$p" ] || continue
            chown -R 0:0 "$p"
            chmod -R u=rwX,go=rX "$p"
            case "$f" in bin/*) chgrp -R 2000 "$p"; chmod -R 755 "$p" ;; esac
        done
    done
fi
printf '%s' "$3" > "$2.zx-new"
chmod 644 "$2.zx-new"
mv -f "$2.zx-new" "$2"
out=$("$4" upgrade -o 2>&1) || { printf '%s\n' "$out"; exit 1; }
case "$out" in
*ERROR*|*Traceback*) printf '%s\n' "$out"; exit 1 ;;
esac"#;

/// `sh -c`'s arguments for `APPLY`: `layer` installed from `unpacked`, or
/// every bridge removed with `None`.
pub fn apply_args(
    overlay: &Path,
    cfg_path: &Path,
    cfg: &str,
    waydroid: &Path,
    install: Option<(&Layer, &Path)>,
) -> Vec<String> {
    let path = |p: &Path| p.display().to_string();
    let mut remove: Vec<&str> = LAYERS
        .iter()
        .flat_map(|l| l.files.iter().copied())
        .collect();
    remove.sort_unstable();
    remove.dedup();
    let set = install.map(|(l, _)| l.all_props()).unwrap_or_default();
    vec![
        "-c".to_owned(),
        APPLY.to_owned(),
        // $0, what ps and the password dialog's details show.
        "zx-player-translation".to_owned(),
        path(&overlay.join("system")),
        path(cfg_path),
        edit_properties(cfg, &set),
        path(waydroid),
        install.map(|(_, dir)| path(dir)).unwrap_or_default(),
        remove.join("\n"),
        install.map(|(l, _)| l.files.join("\n")).unwrap_or_default(),
    ]
}

/// Runs `APPLY` as root. `Cancelled` when the password dialog was
/// dismissed, and then nothing has changed.
pub async fn apply(tools: &Tools, args: &[String], limit: Duration) -> Result<()> {
    run_root(&tools.pkexec, &tools.sh, args, limit).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const CFG: &str = "[waydroid]\n\
        arch = x86_64\n\
        mount_overlays = True\n\
        images_path = /var/lib/waydroid/images\n\
        \n\
        [properties]\n\
        debug.hwui.renderer = skiavk\n\
        persist.waydroid.use_subsurface = true\n\
        \n";

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// The real tools, with a pkexec that runs its program as the user and
    /// a curl that copies `archive` to its `--output`.
    fn fake_tools(dir: &Path, archive: &Path) -> Tools {
        let real = |name: &str| find_on_path(name).unwrap_or_else(|| panic!("{name} on PATH"));
        let curl = format!(
            "while [ $# -gt 0 ]; do [ \"$1\" = --output ] && out=$2; shift; done\n\
             cp '{}' \"$out\"",
            archive.display()
        );
        Tools {
            pkexec: script(dir, "pkexec", "exec \"$@\""),
            sh: real("sh"),
            curl: script(dir, "curl", &curl),
            bsdtar: real("bsdtar"),
            sha256sum: real("sha256sum"),
            debugfs: PathBuf::from("/nonexistent/debugfs"),
        }
    }

    /// An archive laid out like a bridge's, and a layer for it.
    fn fake_layer(dir: &Path, tools: &Tools) -> (PathBuf, &'static Layer) {
        let top = dir.join("src/bridge-abc");
        for (path, text) in [
            ("prebuilts/bin/arm/linker", "linker"),
            ("prebuilts/bin/runner", "runner"),
            ("prebuilts/etc/init/bridge.rc", "on init"),
            ("prebuilts/lib/libbridge.so", "32"),
            ("prebuilts/lib/libbridge_proxy.so", "32p"),
            ("prebuilts/lib64/libbridge.so", "64"),
            ("README.md", "not installed"),
        ] {
            let file = top.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let archive = dir.join("bridge.zip");
        let status = std::process::Command::new(&tools.bsdtar)
            .args(["-a", "-c", "-f"])
            .arg(&archive)
            .args(["-C", &dir.join("src").to_string_lossy(), "bridge-abc"])
            .status()
            .unwrap();
        assert!(status.success());
        let sum = std::process::Command::new(&tools.sha256sum)
            .arg(&archive)
            .output()
            .unwrap();
        let sum = String::from_utf8_lossy(&sum.stdout)
            .split_whitespace()
            .next()
            .unwrap()
            .to_owned();
        let layer = Box::leak(Box::new(Layer {
            id: "bridge",
            name: "Bridge",
            repo: "someone/bridge",
            commit: "abc",
            sha256: Box::leak(sum.into_boxed_str()),
            size: archive.metadata().unwrap().len(),
            bridge: "libbridge.so",
            props: &[],
            files: &[
                "bin/arm",
                "bin/runner",
                "etc/init/bridge.rc",
                "lib/libbridge*",
                "lib64/libbridge*",
            ],
            init: Some(("etc/init/bridge.rc", "on early-init")),
        }));
        (archive, layer)
    }

    #[test]
    fn the_layers_are_whole() {
        for l in LAYERS {
            assert_eq!(l.sha256.len(), 64, "{}", l.id);
            assert!(l.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", l.id);
            assert!(l.size > 1_000_000, "{}", l.id);
            assert_eq!(l.commit.len(), 40);
            assert!(l.url().starts_with("https://github.com/supremegamers/"));
            assert!(l.files.iter().any(|f| f.starts_with("lib64/")));
            assert!(l
                .files
                .iter()
                .all(|f| !f.starts_with('/') && !f.contains("..")));
        }
        assert_eq!(
            layer("libndk").unwrap().top_dir(),
            "vendor_google_proprietary_ndk_translation-prebuilt-68734c52556d3d7a6db34c603dd9276915c29f2f"
        );
        assert!(layer("qemu").is_none());
    }

    #[test]
    fn recommends_by_cpu_vendor() {
        assert_eq!(recommended("vendor_id\t: AuthenticAMD\n"), "libndk");
        assert_eq!(recommended("vendor_id\t: GenuineIntel\n"), "libhoudini");
        assert_eq!(recommended(""), "libndk");
    }

    #[test]
    fn sets_and_removes_the_properties() {
        assert_eq!(installed_in(CFG), "");
        let ndk = layer("libndk").unwrap();
        let with = edit_properties(CFG, &ndk.all_props());
        assert_eq!(installed_in(&with), "libndk");
        let props = ini_section(&with, "properties");
        assert_eq!(props["debug.hwui.renderer"], "skiavk");
        assert_eq!(
            props["ro.product.cpu.abilist"],
            "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi"
        );
        assert_eq!(props["ro.ndk_translation.version"], "0.2.3");
        assert_eq!(ini_section(&with, "waydroid")["arch"], "x86_64");
        // In the section, before the blank line that ends it.
        assert!(with.contains("use_subsurface = true\nro.product.cpu.abilist = "));
        assert!(with.ends_with("0.2.3\n\n"));

        // The other bridge replaces it, without libndk's own properties.
        let houdini = edit_properties(&with, &layer("libhoudini").unwrap().all_props());
        assert_eq!(installed_in(&houdini), "libhoudini");
        assert!(!houdini.contains("ndk_translation"));
        assert_eq!(houdini.matches("ro.product.cpu.abilist =").count(), 1);

        assert_eq!(edit_properties(&with, &[]), CFG);
        assert_eq!(edit_properties(CFG, &[]), CFG);
    }

    #[test]
    fn edits_a_config_without_the_section_or_with_it_in_the_middle() {
        let bare = "[waydroid]\narch = x86_64\n";
        assert_eq!(edit_properties(bare, &[]), bare);
        assert_eq!(
            edit_properties(bare, &[("a.b", "1")]),
            "[waydroid]\narch = x86_64\n\n[properties]\na.b = 1\n"
        );
        let middle = "[properties]\nRo.Dalvik.Vm.Native.Bridge = x.so\nkeep = 1\n\n[waydroid]\narch = x86_64\n";
        assert_eq!(
            edit_properties(middle, &[("a.b", "1")]),
            "[properties]\nkeep = 1\na.b = 1\n\n[waydroid]\narch = x86_64\n"
        );
    }

    #[test]
    fn says_why_it_is_unsupported() {
        assert_eq!(unsupported(Some(CFG), "13"), None);
        assert!(unsupported(None, "13").unwrap().contains("initialized"));
        assert!(unsupported(Some(CFG), "11").unwrap().contains("Android 11"));
        assert!(unsupported(Some(CFG), "").unwrap().contains("version"));
        let arm = CFG.replace("x86_64", "arm64");
        assert!(unsupported(Some(&arm), "13").unwrap().contains("x86_64"));
        let flat = CFG.replace("mount_overlays = True", "mount_overlays = False");
        assert!(unsupported(Some(&flat), "13").unwrap().contains("overlays"));

        let none = Err("it needs curl".to_owned());
        let s = state(&none, Some(CFG), "13", "", ("", 0, 0));
        assert!(!s.supported);
        assert_eq!(s.reason, "it needs curl");
        assert_eq!(s.layers.len(), LAYERS.len());
        assert_eq!(s.layers[0].source, format!("github.com/{}", LAYERS[0].repo));
    }

    #[test]
    fn reads_the_release_from_build_prop() {
        let text = "# begin\nro.build.version.sdk=33\nro.build.version.release=13\n\
                    ro.build.version.release_or_codename=13\n";
        assert_eq!(release_of(text), "13");
        assert_eq!(release_of("debugfs: no such file"), "");
    }

    #[tokio::test]
    async fn downloads_checks_unpacks_and_applies() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let mut tools = fake_tools(dir, Path::new("/nonexistent"));
        let (archive, layer) = fake_layer(dir, &tools);
        tools = fake_tools(dir, &archive);
        let cache = dir.join("cache");

        let got = download(
            &tools,
            layer,
            "https://example.invalid/a.zip",
            &cache,
            &|_| {},
        )
        .await
        .unwrap();
        assert_eq!(got, cache.join("bridge-abc.zip"));
        // The one in the cache is used again: this curl would fail.
        tools.curl = script(dir, "curl", "exit 7");
        download(
            &tools,
            layer,
            "https://example.invalid/a.zip",
            &cache,
            &|_| {},
        )
        .await
        .unwrap();

        let unpacked = cache.join("unpacked");
        unpack(&tools, layer, &got, &unpacked).await.unwrap();
        assert!(unpacked.join("lib64/libbridge.so").is_file());
        assert!(!unpacked.join("README.md").exists());
        assert_eq!(
            std::fs::read_to_string(unpacked.join("etc/init/bridge.rc")).unwrap(),
            "on early-init"
        );

        // Applied: the files are in the overlay, the config has the bridge,
        // and Waydroid was asked to write its properties again. chown to
        // root can't run as the user, so the stand-ins take its place.
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for tool in ["chown", "chgrp"] {
            script(&bin, tool, "exit 0");
        }
        let log = dir.join("waydroid.log");
        let waydroid = script(
            dir,
            "waydroid",
            &format!("echo \"$@\" >> '{}'", log.display()),
        );
        let overlay = dir.join("overlay");
        let cfg_path = dir.join("waydroid.cfg");
        std::fs::write(&cfg_path, CFG).unwrap();
        // An older bridge's file, which goes.
        std::fs::create_dir_all(overlay.join("system/lib")).unwrap();
        std::fs::write(overlay.join("system/lib/libhoudini.so"), "old").unwrap();
        std::fs::write(overlay.join("system/lib/keep.so"), "kept").unwrap();

        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        tools.pkexec = script(dir, "pkexec", &format!("PATH='{path}' exec \"$@\""));
        let mut args = apply_args(
            &overlay,
            &cfg_path,
            CFG,
            &waydroid,
            Some((layer, &unpacked)),
        );
        // The test's layer isn't in LAYERS, so its files join the removal.
        args[8] = format!("{}\n{}", args[8], layer.files.join("\n"));
        apply(&tools, &args, Duration::from_secs(20)).await.unwrap();
        let sys = overlay.join("system");
        assert!(!sys.join("lib/libhoudini.so").exists());
        assert!(sys.join("lib/keep.so").is_file());
        assert!(sys.join("lib/libbridge_proxy.so").is_file());
        let mode = |p: &str| sys.join(p).metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode("bin/arm/linker"), 0o755);
        assert_eq!(mode("bin/runner"), 0o755);
        assert_eq!(mode("lib64/libbridge.so"), 0o644);
        let cfg = std::fs::read_to_string(&cfg_path).unwrap();
        assert_eq!(ini_section(&cfg, "properties")[BRIDGE_PROP], "libbridge.so");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "upgrade -o\n");

        // Removed: its files and properties are gone, other files stay.
        let mut args = apply_args(&overlay, &cfg_path, &cfg, &waydroid, None);
        args[8] = format!("{}\n{}", args[8], layer.files.join("\n"));
        apply(&tools, &args, Duration::from_secs(20)).await.unwrap();
        assert!(!sys.join("lib/libbridge.so").exists());
        assert!(!sys.join("lib/libbridge_proxy.so").exists());
        assert!(!sys.join("bin/arm").exists());
        assert!(sys.join("lib/keep.so").is_file());
        assert_eq!(std::fs::read_to_string(&cfg_path).unwrap(), CFG);
    }

    #[tokio::test]
    async fn refuses_a_download_with_another_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let tools = fake_tools(dir, Path::new("/nonexistent"));
        let (_archive, layer) = fake_layer(dir, &tools);
        let other = dir.join("other.zip");
        std::fs::write(&other, "not the archive").unwrap();
        let tools = fake_tools(dir, &other);
        let cache = dir.join("cache");
        let err = download(
            &tools,
            layer,
            "https://example.invalid/a.zip",
            &cache,
            &|_| {},
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("isn't the archive expected"),
            "{err}"
        );
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn a_failing_upgrade_fails_the_change() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let tools = fake_tools(dir, Path::new("/nonexistent"));
        let waydroid = script(dir, "waydroid", "echo 'ERROR: no binder'; exit 0");
        let cfg_path = dir.join("waydroid.cfg");
        std::fs::write(&cfg_path, CFG).unwrap();
        let args = apply_args(&dir.join("overlay"), &cfg_path, CFG, &waydroid, None);
        let err = apply(&tools, &args, Duration::from_secs(20))
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "ERROR: no binder");

        let mut tools = tools;
        tools.pkexec = script(dir, "pkexec", "exit 126");
        let err = apply(&tools, &args, Duration::from_secs(20))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Cancelled(_)));
    }
}
