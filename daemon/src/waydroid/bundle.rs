//! Apps that come as several files in one archive: XAPK, APKS and APKM
//! (docs/waydroid-integration.md §6.24). Each is a zip archive with a base
//! APK and its split APKs at the top level; an XAPK may also carry the
//! app's expansion files under `Android/obb/<package>/`. Waydroid's own
//! install takes one APK, so these go in over the daemon's adb channel
//! (`apps.rs`).
//!
//! This module only reads the archive, and never as paths: a member's name
//! decides what it is, and what is unpacked gets a name of our own in a
//! directory of our own, so nothing in an archive can write outside it. An
//! archive with a name that tries is refused whole all the same. What an
//! APK is, its package and which split, comes from its own manifest, not
//! from its name or the XAPK's `manifest.json`, which isn't read at all.

use std::path::{Path, PathBuf};

use super::apk::{self, Member};
use super::apps::valid_package_name;

/// More members than any such archive has; an APK alone may have more,
/// and isn't one of these.
const MAX_MEMBERS: usize = 16384;
const MAX_APKS: usize = 256;
const MAX_OBBS: usize = 16;
/// Everything unpacked, together: the largest games' data is a few GiB.
const MAX_TOTAL: u64 = 16 << 30;

/// An expansion file in the archive, `Android/obb/<package>/<name>`.
#[derive(Debug, Clone)]
struct ObbMember {
    package: String,
    name: String,
    member: Member,
}

/// What an archive holds, from its directory alone.
#[derive(Debug, Clone)]
pub struct Bundle {
    apks: Vec<Member>,
    obbs: Vec<ObbMember>,
}

/// A name that could leave the directory it is unpacked in.
fn escapes(name: &str) -> bool {
    name.starts_with('/')
        || name.contains('\\')
        || name.contains('\0')
        || name.split('/').any(|part| part == "..")
}

/// A file name that is safe as it is: no path, nothing hidden, nothing a
/// shell or a pattern reads.
fn plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn has_suffix(name: &str, suffix: &str) -> bool {
    name.len() > suffix.len()
        && name.is_char_boundary(name.len() - suffix.len())
        && name[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

/// Reads the archive at `path`. `Ok(None)` for what isn't one of these: a
/// file that is no zip archive, an APK (it has a manifest of its own), or
/// an archive without an APK at its top level. An error, in words for the
/// user, for one that can't be taken.
pub fn read(path: &Path) -> Result<Option<Bundle>, String> {
    let Ok(members) = apk::members(path, MAX_MEMBERS) else {
        // Not a zip archive, or unreadable: the APK's reader says which.
        return Ok(None);
    };
    sort(members)
}

/// `read`, from the archive's members.
fn sort(members: Vec<Member>) -> Result<Option<Bundle>, String> {
    if members.iter().any(|m| m.name == b"AndroidManifest.xml") {
        return Ok(None);
    }
    let mut bundle = Bundle {
        apks: Vec::new(),
        obbs: Vec::new(),
    };
    let mut apk_set = false;
    for member in members {
        let name = String::from_utf8_lossy(&member.name).into_owned();
        if escapes(&name) {
            return Err(format!(
                "it holds a file that points outside the archive ({name:?})"
            ));
        }
        apk_set |= name == "toc.pb" || name.starts_with("splits/");
        if name.ends_with('/') {
            continue;
        }
        let parts: Vec<&str> = name.split('/').collect();
        match parts[..] {
            [file] if has_suffix(file, ".apk") => bundle.apks.push(member),
            ["Android", "obb", package, file]
                if valid_package_name(package) && plain_file_name(file) =>
            {
                bundle.obbs.push(ObbMember {
                    package: package.to_owned(),
                    name: file.to_owned(),
                    member,
                });
            }
            _ => {}
        }
    }
    if bundle.apks.is_empty() {
        if apk_set {
            return Err(
                "it is an APK set as bundletool makes them, with the splits of \
                        every device: only archives with one app's APKs at their top \
                        level are installed (XAPK, APKS, APKM)"
                    .into(),
            );
        }
        return Ok(None);
    }
    if bundle.apks.len() > MAX_APKS {
        return Err(format!("it holds more than {MAX_APKS} APKs"));
    }
    if bundle.obbs.len() > MAX_OBBS {
        return Err(format!("it holds more than {MAX_OBBS} data files"));
    }
    let total = bundle
        .apks
        .iter()
        .chain(bundle.obbs.iter().map(|o| &o.member))
        .try_fold(0u64, |sum, m| sum.checked_add(m.size))
        .filter(|&sum| sum <= MAX_TOTAL);
    if total.is_none() {
        return Err(format!("it unpacks to more than {} GiB", MAX_TOTAL >> 30));
    }
    Ok(Some(bundle))
}

/// A split APK, unpacked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    pub path: PathBuf,
    /// Its manifest's `split`, such as `config.arm64_v8a`.
    pub name: String,
}

/// An archive's app, unpacked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unpacked {
    pub package: String,
    pub base: PathBuf,
    pub splits: Vec<Split>,
    /// The package's expansion files: each file, and its name in
    /// `Android/obb/<package>/`.
    pub obbs: Vec<(PathBuf, String)>,
}

/// Unpacks `bundle`, read from the archive at `path`, into the empty
/// directory `dir`, and reads what each APK is from its manifest: one base
/// APK and any number of splits, all of one package. Expansion files of
/// another package stay in the archive.
pub fn unpack(path: &Path, bundle: &Bundle, dir: &Path) -> Result<Unpacked, String> {
    let mut base: Option<(String, PathBuf)> = None;
    let mut splits: Vec<(String, Split)> = Vec::new();
    for (i, member) in bundle.apks.iter().enumerate() {
        let inner = String::from_utf8_lossy(&member.name).into_owned();
        let to = dir.join(format!("{i}.apk"));
        apk::extract(path, member, &to).map_err(|e| format!("unpacking {inner}: {e}"))?;
        let (package, split) = apk::identity(&to).map_err(|e| format!("{inner} is {e}"))?;
        if !valid_package_name(&package) {
            return Err(format!(
                "{inner} declares an invalid package name {package:?}"
            ));
        }
        match split {
            None => {
                if let Some((other, _)) = &base {
                    return Err(if *other == package {
                        format!("it holds two base APKs of {package}")
                    } else {
                        format!("it holds more than one app: {other} and {package}")
                    });
                }
                base = Some((package, to));
            }
            Some(name) => {
                if splits.iter().any(|(_, s)| s.name == name) {
                    return Err(format!("it holds the split {name} twice"));
                }
                splits.push((package, Split { path: to, name }));
            }
        }
    }
    let (package, base) = base.ok_or("it holds no base APK, only splits")?;
    if let Some((other, _)) = splits.iter().find(|(p, _)| *p != package) {
        return Err(format!("it holds more than one app: {package} and {other}"));
    }
    let mut obbs: Vec<(PathBuf, String)> = Vec::new();
    for obb in bundle.obbs.iter().filter(|o| o.package == package) {
        if obbs.iter().any(|(_, name)| *name == obb.name) {
            return Err(format!("it holds the data file {} twice", obb.name));
        }
        let to = dir.join(format!("{}.obb", obbs.len()));
        apk::extract(path, &obb.member, &to).map_err(|e| format!("unpacking {}: {e}", obb.name))?;
        obbs.push((to, obb.name.clone()));
    }
    Ok(Unpacked {
        package,
        base,
        splits: splits.into_iter().map(|(_, split)| split).collect(),
        obbs,
    })
}

/// How bundletool spells each ABI in a split's name (`config.arm64_v8a`,
/// `feature.config.x86_64`), and Android's own name for it.
const ABIS: [(&str, &str); 8] = [
    ("armeabi", "armeabi"),
    ("armeabi_v7a", "armeabi-v7a"),
    ("arm64_v8a", "arm64-v8a"),
    ("x86", "x86"),
    ("x86_64", "x86_64"),
    ("mips", "mips"),
    ("mips64", "mips64"),
    ("riscv64", "riscv64"),
];

/// The ABI a split holds the native code for, if its name says it is such
/// a split.
fn split_abi(name: &str) -> Option<&'static str> {
    let config = name
        .strip_prefix("config.")
        .or_else(|| name.rsplit_once(".config.").map(|(_, config)| config))?;
    ABIS.iter()
        .find(|(spelled, _)| *spelled == config)
        .map(|(_, abi)| *abi)
}

/// The APKs to install on a device whose ABIs are `abis`, best first
/// (Android's `ro.product.cpu.abilist`): the base, and every split but the
/// native code for other processors. Of the ABIs the splits come for, the
/// device's best is kept and the rest left out, as a store would send
/// them. Where none is the device's, or its ABIs aren't known, every split
/// stays and Android decides. Splits for screens and languages always
/// stay: Android picks among them when the app runs, and the screen's
/// density here can change.
///
/// Returns the files, the base first, and the names of the splits left
/// out.
pub fn choose<'a>(app: &'a Unpacked, abis: &[String]) -> (Vec<&'a Path>, Vec<&'a str>) {
    let best = abis.iter().find_map(|abi| {
        app.splits
            .iter()
            .filter_map(|s| split_abi(&s.name))
            .find(|have| have == abi)
    });
    let mut files = vec![app.base.as_path()];
    let mut left_out = Vec::new();
    for split in &app.splits {
        match (best, split_abi(&split.name)) {
            (Some(best), Some(abi)) if abi != best => left_out.push(split.name.as_str()),
            _ => files.push(split.path.as_path()),
        }
    }
    (files, left_out)
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;
    use crate::waydroid::apk::testutil::{apk, split_apk, zip};

    /// What goes into a test archive.
    pub enum Part<'a> {
        Base(&'a str),
        /// A split of a package: (package, split).
        Split(&'a str, &'a str),
        /// Any member: (name, content).
        File(&'a str, &'a [u8]),
    }

    /// An archive of `parts` at `dir/name`. APKs are stored, as the real
    /// archives have them, and named after what they are.
    pub fn write_bundle(dir: &Path, name: &str, parts: &[Part]) -> PathBuf {
        let files: Vec<(String, Vec<u8>, bool)> = parts
            .iter()
            .map(|part| match part {
                Part::Base(package) => (format!("{package}.apk"), apk(package), false),
                Part::Split(package, split) => {
                    (format!("{split}.apk"), split_apk(package, split), false)
                }
                Part::File(name, content) => ((*name).to_owned(), content.to_vec(), true),
            })
            .collect();
        let entries: Vec<(&str, &[u8], bool)> = files
            .iter()
            .map(|(name, data, deflate)| (name.as_str(), data.as_slice(), *deflate))
            .collect();
        let path = dir.join(name);
        std::fs::write(&path, zip(&entries, b"")).unwrap();
        path
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::{write_bundle, Part};
    use super::*;
    use crate::waydroid::apk::testutil::apk;

    const PKG: &str = "org.example.game";

    fn names(paths: &[&Path]) -> Vec<String> {
        paths
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn abis(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    fn refused(parts: &[Part]) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = write_bundle(dir.path(), "app.xapk", parts);
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        match read(&path) {
            Err(why) => why,
            Ok(None) => panic!("not taken for a bundle"),
            Ok(Some(bundle)) => unpack(&path, &bundle, &out).unwrap_err(),
        }
    }

    #[test]
    fn a_base_its_splits_and_its_data_are_unpacked() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_bundle(
            dir.path(),
            "game.xapk",
            &[
                Part::Split(PKG, "config.xxhdpi"),
                Part::Base(PKG),
                Part::Split(PKG, "config.arm64_v8a"),
                Part::File("manifest.json", b"{\"package_name\":\"org.example.other\"}"),
                Part::File("icon.png", b"png"),
                Part::File(
                    "Android/obb/org.example.game/main.7.org.example.game.obb",
                    b"data",
                ),
                Part::File(
                    "Android/obb/org.example.other/main.1.org.example.other.obb",
                    b"x",
                ),
            ],
        );
        let bundle = read(&path).unwrap().unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        let app = unpack(&path, &bundle, &out).unwrap();
        // The package is the base APK's own, whatever manifest.json says.
        assert_eq!(app.package, PKG);
        assert_eq!(apk::identity(&app.base).unwrap(), (PKG.into(), None));
        let splits: Vec<_> = app.splits.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(splits, ["config.xxhdpi", "config.arm64_v8a"]);
        // Only this package's data, under its own name.
        assert_eq!(app.obbs.len(), 1);
        assert_eq!(app.obbs[0].1, "main.7.org.example.game.obb");
        assert_eq!(std::fs::read(&app.obbs[0].0).unwrap(), b"data");
        // Nothing else was unpacked, and nothing under a name from the archive.
        let mut made: Vec<_> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        made.sort();
        assert_eq!(made, ["0.apk", "0.obb", "1.apk", "2.apk"]);
    }

    #[test]
    fn an_apk_and_other_files_are_not_bundles() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain.apk");
        std::fs::write(&plain, apk(PKG)).unwrap();
        assert!(read(&plain).unwrap().is_none());
        let text = dir.path().join("notes.xapk");
        std::fs::write(&text, b"not a zip archive").unwrap();
        assert!(read(&text).unwrap().is_none());
        assert!(read(&dir.path().join("missing.xapk")).unwrap().is_none());
        // An archive of something else, and APKs only in a folder.
        let other = write_bundle(
            dir.path(),
            "photos.zip",
            &[Part::File("a.jpg", b"jpg"), Part::File("apps/x.apk", b"x")],
        );
        assert!(read(&other).unwrap().is_none());
    }

    #[test]
    fn a_member_pointing_outside_the_archive_refuses_it_whole() {
        for name in [
            "../evil.apk",
            "Android/obb/../../../home/evil.obb",
            "/etc/evil.apk",
            "a\\..\\evil.apk",
            "Android/obb/org.example.game/..",
        ] {
            let why = refused(&[Part::Base(PKG), Part::File(name, b"x")]);
            assert!(why.contains("outside the archive"), "{name}: {why}");
        }
    }

    #[test]
    fn names_that_arent_plain_are_never_data_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_bundle(
            dir.path(),
            "game.xapk",
            &[
                Part::Base(PKG),
                Part::File("Android/obb/org.example.game/.hidden.obb", b"x"),
                Part::File("Android/obb/org.example.game/a b;c.obb", b"x"),
                Part::File("Android/obb/org.example.game/deep/main.obb", b"x"),
                Part::File("Android/obb/not a package/main.obb", b"x"),
                Part::File("Android/data/org.example.game/file", b"x"),
            ],
        );
        let bundle = read(&path).unwrap().unwrap();
        assert!(bundle.obbs.is_empty());
    }

    #[test]
    fn what_isnt_one_app_is_refused() {
        let why = refused(&[Part::Split(PKG, "config.en")]);
        assert!(why.contains("no base APK"), "{why}");
        let why = refused(&[Part::Base(PKG), Part::Base("org.example.other")]);
        assert!(why.contains("more than one app"), "{why}");
        let why = refused(&[
            Part::Base(PKG),
            Part::Split("org.example.other", "config.en"),
        ]);
        assert!(why.contains("more than one app"), "{why}");
        let why = refused(&[Part::Base(PKG), Part::File("copy.apk", &apk(PKG))]);
        assert!(why.contains("two base APKs"), "{why}");
        let why = refused(&[
            Part::Base(PKG),
            Part::Split(PKG, "config.en"),
            Part::File(
                "again.apk",
                &crate::waydroid::apk::testutil::split_apk(PKG, "config.en"),
            ),
        ]);
        assert!(why.contains("config.en twice"), "{why}");
        let why = refused(&[Part::Base(PKG), Part::File("broken.apk", b"not an apk")]);
        assert!(why.contains("broken.apk is not a valid APK"), "{why}");
        let why = refused(&[
            Part::File("toc.pb", b"x"),
            Part::File("splits/base-master.apk", b"x"),
        ]);
        assert!(why.contains("bundletool"), "{why}");
    }

    #[test]
    fn too_much_is_refused_before_anything_is_unpacked() {
        let dir = tempfile::tempdir().unwrap();
        let many: Vec<String> = (0..=MAX_OBBS)
            .map(|i| format!("Android/obb/{PKG}/patch.{i}.obb"))
            .collect();
        let mut parts = vec![Part::Base(PKG)];
        parts.extend(many.iter().map(|name| Part::File(name, b"x")));
        let path = write_bundle(dir.path(), "game.xapk", &parts);
        assert!(read(&path).unwrap_err().contains("data files"));

        // A member that claims more than the limit: the directory's word
        // is enough, since extract() holds every member to it.
        let path = write_bundle(dir.path(), "big.xapk", &[Part::Base(PKG)]);
        let mut members = apk::members(&path, MAX_MEMBERS).unwrap();
        assert!(sort(members.clone()).unwrap().is_some());
        members[0].size = MAX_TOTAL + 1;
        assert!(sort(members.clone()).unwrap_err().contains("GiB"));
        members[0].size = u64::MAX;
        members.push(members[0].clone());
        assert!(sort(members).unwrap_err().contains("GiB"));
    }

    fn app(splits: &[&str]) -> Unpacked {
        Unpacked {
            package: PKG.into(),
            base: PathBuf::from("/s/base.apk"),
            splits: splits
                .iter()
                .map(|name| Split {
                    path: PathBuf::from(format!("/s/{name}.apk")),
                    name: (*name).to_owned(),
                })
                .collect(),
            obbs: Vec::new(),
        }
    }

    #[test]
    fn a_splits_abi_is_read_from_its_name() {
        assert_eq!(split_abi("config.arm64_v8a"), Some("arm64-v8a"));
        assert_eq!(split_abi("config.armeabi_v7a"), Some("armeabi-v7a"));
        assert_eq!(split_abi("config.x86_64"), Some("x86_64"));
        assert_eq!(split_abi("assets.config.x86"), Some("x86"));
        // Screens, languages and feature modules are no ABI.
        for other in [
            "config.xxhdpi",
            "config.en",
            "config.mipsy",
            "x86",
            "feature_x86",
        ] {
            assert_eq!(split_abi(other), None, "{other}");
        }
    }

    #[test]
    fn the_devices_best_abi_is_kept_and_the_others_left_out() {
        let app = app(&[
            "config.arm64_v8a",
            "config.x86_64",
            "config.armeabi_v7a",
            "config.xxhdpi",
            "config.mdpi",
            "config.de",
            "extras",
            "extras.config.arm64_v8a",
            "extras.config.x86_64",
        ]);
        // An x86 machine with ARM translation: its own code first.
        let device = abis(&["x86_64", "x86", "arm64-v8a", "armeabi-v7a", "armeabi"]);
        let (files, left_out) = choose(&app, &device);
        assert_eq!(
            names(&files),
            [
                "base.apk",
                "config.x86_64.apk",
                "config.xxhdpi.apk",
                "config.mdpi.apk",
                "config.de.apk",
                "extras.apk",
                "extras.config.x86_64.apk"
            ]
        );
        assert_eq!(
            left_out,
            [
                "config.arm64_v8a",
                "config.armeabi_v7a",
                "extras.config.arm64_v8a"
            ]
        );
    }

    #[test]
    fn an_arm_only_app_keeps_the_translated_abi() {
        let app = app(&["config.armeabi_v7a", "config.arm64_v8a", "config.en"]);
        let device = abis(&["x86_64", "x86", "arm64-v8a", "armeabi-v7a", "armeabi"]);
        let (files, left_out) = choose(&app, &device);
        assert_eq!(
            names(&files),
            ["base.apk", "config.arm64_v8a.apk", "config.en.apk"]
        );
        assert_eq!(left_out, ["config.armeabi_v7a"]);
    }

    #[test]
    fn android_decides_where_nothing_fits_or_nothing_is_known() {
        let app = app(&["config.arm64_v8a", "config.armeabi_v7a", "config.en"]);
        // No ARM translation: every split goes in, and Android refuses.
        let (files, left_out) = choose(&app, &abis(&["x86_64", "x86"]));
        assert_eq!(files.len(), 4);
        assert!(left_out.is_empty());
        let (files, left_out) = choose(&app, &[]);
        assert_eq!(files.len(), 4);
        assert!(left_out.is_empty());
        // No native code at all.
        let plain = super::tests::app(&["config.en"]);
        assert_eq!(choose(&plain, &abis(&["x86_64"])).0.len(), 2);
    }
}
