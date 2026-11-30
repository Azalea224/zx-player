//! `ListCachedApps`: the launcher apps from the launcher entries that
//! Waydroid's session keeps, `<xdg_data_home>/applications/waydroid.<package>.desktop`
//! (integration doc §5, §6.11). Reading them never asks Android, so it never
//! wakes a frozen Android, and it works while Android is off: the entries
//! outlive the session.

use std::io;
use std::path::{Path, PathBuf};

use tracing::warn;

use super::apps::valid_package_name;
use crate::backend::{AppInfo, Status};

/// Android's category for launcher apps: the one an entry implies.
pub const LAUNCHER: &str = "android.intent.category.LAUNCHER";

/// Where a session keeps its launcher entries and app icons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub xdg_data_home: PathBuf,
    pub waydroid_data: PathBuf,
}

impl Paths {
    /// The session's paths, from its `GetSession` dict. With no session, the
    /// paths of the session the daemon would start, which gets the daemon's
    /// `XDG_DATA_HOME` (§6.3): Waydroid takes `xdg_data_home` from it, or
    /// `~/.local/share`, and `waydroid_data` is `<xdg_data_home>/waydroid/data`
    /// (config/__init__.py:63,71-72). `None` without a session and a home.
    pub fn of(st: &Status, xdg_data_home: Option<&str>, home: Option<&Path>) -> Option<Paths> {
        if let Some(xdg) = st.details.get("xdg_data_home") {
            let xdg = PathBuf::from(xdg);
            let data = st
                .details
                .get("waydroid_data")
                .map(PathBuf::from)
                .unwrap_or_else(|| xdg.join("waydroid/data"));
            return Some(Paths {
                xdg_data_home: xdg,
                waydroid_data: data,
            });
        }
        // An empty XDG_DATA_HOME doesn't reach the session (spawn_env).
        let xdg = match xdg_data_home.filter(|v| !v.is_empty()) {
            Some(v) => PathBuf::from(v),
            None => home?.join(".local/share"),
        };
        Some(Paths {
            waydroid_data: xdg.join("waydroid/data"),
            xdg_data_home: xdg,
        })
    }
}

/// The launcher apps in the entries under `paths`, in no particular order.
/// No directory, no apps. An entry that can't be read is left out.
pub fn read(paths: &Paths) -> io::Result<Vec<AppInfo>> {
    let dir = paths.xdg_data_home.join("applications");
    let listing = match std::fs::read_dir(&dir) {
        Ok(listing) => listing,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let icons = paths.waydroid_data.join("icons");
    let mut apps = Vec::new();
    for item in listing {
        let item = item?;
        let file_name = item.file_name();
        let Some(package) = file_name.to_str().and_then(package_of) else {
            continue;
        };
        let text = match std::fs::read_to_string(item.path()) {
            Ok(text) => text,
            // The session replaced or deleted it meanwhile.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => {
                warn!("skipping launcher entry {}: {e}", item.path().display());
                continue;
            }
        };
        let entry = DesktopEntry::parse(&text);
        if entry.hidden {
            continue;
        }
        let icon = icons.join(format!("{package}.png"));
        apps.push(AppInfo {
            package: package.to_owned(),
            name: entry.name.unwrap_or_else(|| package.to_owned()),
            categories: vec![LAUNCHER.to_owned()],
            launchable: true,
            icon: if icon.is_file() {
                icon.display().to_string()
            } else {
                String::new()
            },
        });
    }
    Ok(apps)
}

/// The package in an entry's file name, `waydroid.<package>.desktop`. Not
/// GLib's temporary `….desktop.XXXXXX`, which it renames over the entry.
fn package_of(file_name: &str) -> Option<&str> {
    let package = file_name
        .strip_prefix("waydroid.")?
        .strip_suffix(".desktop")?;
    valid_package_name(package).then_some(package)
}

/// The keys of an entry's `[Desktop Entry]` group that a listing needs.
#[derive(Debug, Default, PartialEq, Eq)]
struct DesktopEntry {
    name: Option<String>,
    /// The entry counts as deleted (Desktop Entry Specification). Waydroid
    /// doesn't write it. `NoDisplay`, which it does write, counts as shown.
    hidden: bool,
}

impl DesktopEntry {
    /// `key=value` lines in `[group]`s, `#` comments, localized keys as
    /// `Name[de]`, and the escapes `\s \n \t \r \\` in values (Desktop Entry
    /// Specification, as GLib's key files write it).
    fn parse(text: &str) -> DesktopEntry {
        let mut entry = DesktopEntry::default();
        let mut in_group = false;
        for line in text.lines() {
            let line = line.trim_start();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                in_group = line.trim_end() == "[Desktop Entry]";
                continue;
            }
            if !in_group {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim_start();
            match key.trim_end() {
                "Name" => entry.name = Some(unescape(value)),
                "Hidden" => entry.hidden = value.trim_end() == "true",
                _ => {}
            }
        }
        entry
    }
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// An entry as Waydroid's session writes it (user_manager.py:94-131).
    fn entry(name: &str, package: &str, no_display: bool) -> String {
        let mut text = format!(
            "[Desktop Entry]\nType=Application\nName={name}\n\
             Exec=waydroid app launch {package}\n\
             Icon=/data/icons/{package}.png\nCategories=X-WayDroid-App;\n\
             X-Purism-FormFactor=Workstation;Mobile;\nActions=app-settings;\n"
        );
        if no_display {
            text.push_str("NoDisplay=true\n");
        }
        text.push_str(
            "\n[Desktop Action app-settings]\nName=App Settings\n\
             Exec=waydroid app intent android.settings.APPLICATION_DETAILS_SETTINGS \
             package:x\n",
        );
        text
    }

    fn paths(root: &Path) -> Paths {
        Paths {
            xdg_data_home: root.join("share"),
            waydroid_data: root.join("share/waydroid/data"),
        }
    }

    fn sorted(mut apps: Vec<AppInfo>) -> Vec<AppInfo> {
        apps.sort_by(|a, b| a.package.cmp(&b.package));
        apps
    }

    #[test]
    fn lists_the_launcher_apps_with_names_and_icons() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        let apps_dir = p.xdg_data_home.join("applications");
        let icons = p.waydroid_data.join("icons");
        fs::create_dir_all(&apps_dir).unwrap();
        fs::create_dir_all(&icons).unwrap();
        let write = |file: &str, text: &str| fs::write(apps_dir.join(file), text).unwrap();
        write(
            "waydroid.org.example.alpha.desktop",
            &entry("Alpha", "org.example.alpha", false),
        );
        // A stock app Waydroid hides from the desktop's menu: the window shows it.
        write(
            "waydroid.com.android.settings.desktop",
            &entry("Settings", "com.android.settings", true),
        );
        // GLib's temporary file, an invalid name, and another app's entry.
        write(
            "waydroid.org.example.beta.desktop.Q2V5ZQ",
            &entry("Beta", "org.example.beta", false),
        );
        write("waydroid.-x.desktop", &entry("X", "-x", false));
        write(
            "org.kde.dolphin.desktop",
            &entry("Dolphin", "dolphin", false),
        );
        fs::write(icons.join("org.example.alpha.png"), b"png").unwrap();

        let apps = sorted(read(&p).unwrap());
        assert_eq!(
            apps,
            [
                AppInfo {
                    package: "com.android.settings".into(),
                    name: "Settings".into(),
                    categories: vec![LAUNCHER.into()],
                    launchable: true,
                    icon: String::new(),
                },
                AppInfo {
                    package: "org.example.alpha".into(),
                    name: "Alpha".into(),
                    categories: vec![LAUNCHER.into()],
                    launchable: true,
                    icon: icons.join("org.example.alpha.png").display().to_string(),
                },
            ]
        );
    }

    #[test]
    fn no_directory_is_no_apps() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(&paths(dir.path())).unwrap(), []);
    }

    #[test]
    fn reads_the_name_of_the_desktop_entry_group_only() {
        let text = "# a comment\n[Desktop Entry]\nName[de]=Rechner\nName = Calc\\sPro\\\\2\n\
                    \n[Desktop Action app-settings]\nName=App Settings\n";
        assert_eq!(
            DesktopEntry::parse(text),
            DesktopEntry {
                name: Some("Calc Pro\\2".into()),
                hidden: false
            }
        );
    }

    #[test]
    fn hidden_entries_and_missing_names() {
        assert!(DesktopEntry::parse("[Desktop Entry]\nName=A\nHidden=true\n").hidden);
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        let apps_dir = p.xdg_data_home.join("applications");
        fs::create_dir_all(&apps_dir).unwrap();
        fs::write(
            apps_dir.join("waydroid.org.example.gone.desktop"),
            "[Desktop Entry]\nName=Gone\nHidden=true\n",
        )
        .unwrap();
        fs::write(
            apps_dir.join("waydroid.org.example.nameless.desktop"),
            "[Desktop Entry]\nType=Application\n",
        )
        .unwrap();
        let apps = read(&p).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "org.example.nameless");
    }

    #[test]
    fn paths_come_from_the_session_while_there_is_one() {
        let mut st = Status::default();
        st.details
            .insert("xdg_data_home".into(), "/srv/session/share".into());
        st.details
            .insert("waydroid_data".into(), "/srv/session/data".into());
        assert_eq!(
            Paths::of(&st, Some("/home/u/xdg"), Some(Path::new("/home/u"))),
            Some(Paths {
                xdg_data_home: "/srv/session/share".into(),
                waydroid_data: "/srv/session/data".into(),
            })
        );
    }

    #[test]
    fn without_a_session_paths_are_those_a_new_session_would_get() {
        let st = Status::default();
        let home = Some(Path::new("/home/u"));
        assert_eq!(
            Paths::of(&st, Some("/home/u/xdg"), home),
            Some(Paths {
                xdg_data_home: "/home/u/xdg".into(),
                waydroid_data: "/home/u/xdg/waydroid/data".into(),
            })
        );
        for unset in [None, Some("")] {
            assert_eq!(
                Paths::of(&st, unset, home),
                Some(Paths {
                    xdg_data_home: "/home/u/.local/share".into(),
                    waydroid_data: "/home/u/.local/share/waydroid/data".into(),
                })
            );
        }
        assert_eq!(Paths::of(&st, None, None), None);
    }
}
