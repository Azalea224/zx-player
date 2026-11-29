//! Android's uninstall dialog as the host sees it in `/proc`, without asking
//! Android (integration doc §6.15). Waydroid's container shares the host's
//! process table, so Android's app processes show up there with their names.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::apps::valid_package_name;

/// The `oom_score_adj` Android gives its foreground app
/// (`ProcessList.FOREGROUND_APP_ADJ`): the one whose activity is on top.
const FOREGROUND_ADJ: i32 = 0;

/// Process names of the package installer, which shows the dialog, end like
/// this: `com.android.packageinstaller`, or
/// `com.google.android.packageinstaller` on GApps images.
const INSTALLER_SUFFIX: &str = ".packageinstaller";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    /// The package installer is Android's foreground app: its dialog is up.
    Up,
    /// The package installer runs, but not in the foreground.
    Down,
    /// No package installer process is visible: not started yet, gone, or
    /// hidden from us (`/proc` mounted with `hidepid`).
    Unseen,
}

/// Looks for the package installer's process and its `oom_score_adj`.
pub struct DialogProbe {
    proc_root: PathBuf,
    /// The installer's pid from the last look, tried first, so that waiting
    /// for an answer reads two small files per look instead of all of `/proc`.
    last: Mutex<Option<u32>>,
}

impl DialogProbe {
    pub fn new(proc_root: impl Into<PathBuf>) -> Self {
        Self {
            proc_root: proc_root.into(),
            last: Mutex::new(None),
        }
    }

    pub fn dialog(&self) -> Dialog {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pid) = *last {
            if installer_adj(&self.proc_root.join(pid.to_string())) == Some(FOREGROUND_ADJ) {
                return Dialog::Up;
            }
        }
        *last = None;
        let Ok(dir) = fs::read_dir(&self.proc_root) else {
            return Dialog::Unseen;
        };
        let mut seen = Dialog::Unseen;
        for entry in dir.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            match installer_adj(&entry.path()) {
                Some(FOREGROUND_ADJ) => {
                    *last = Some(pid);
                    return Dialog::Up;
                }
                Some(_) => {
                    *last = Some(pid);
                    seen = Dialog::Down;
                }
                None => {}
            }
        }
        seen
    }
}

/// The `oom_score_adj` of the process at `dir` (`/proc/<pid>`), if it is a
/// package installer.
fn installer_adj(dir: &Path) -> Option<i32> {
    let cmdline = fs::read(dir.join("cmdline")).ok()?;
    let name = std::str::from_utf8(cmdline.split(|&b| b == 0).next()?).ok()?;
    if !is_installer(name) {
        return None;
    }
    fs::read_to_string(dir.join("oom_score_adj"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Android names an app's process after its package (`android:process` may
/// differ, as on GApps images), so a host process can't pass for it by accident.
fn is_installer(name: &str) -> bool {
    name.len() > INSTALLER_SUFFIX.len()
        && name.ends_with(INSTALLER_SUFFIX)
        && valid_package_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake `/proc` with one directory per process.
    struct FakeProc(tempfile::TempDir);

    impl FakeProc {
        fn new() -> Self {
            let proc = FakeProc(tempfile::tempdir().unwrap());
            // Entries that aren't processes, and a kernel thread.
            std::fs::create_dir(proc.0.path().join("self")).unwrap();
            std::fs::write(proc.0.path().join("uptime"), "1.0 1.0\n").unwrap();
            proc.process(2, b"", "0");
            proc
        }

        /// A process whose argv is `cmdline` (NUL-separated, as the kernel shows it).
        fn process(&self, pid: u32, cmdline: &[u8], adj: &str) {
            let dir = self.0.path().join(pid.to_string());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("cmdline"), cmdline).unwrap();
            std::fs::write(dir.join("oom_score_adj"), format!("{adj}\n")).unwrap();
        }

        fn exit(&self, pid: u32) {
            std::fs::remove_dir_all(self.0.path().join(pid.to_string())).unwrap();
        }

        fn probe(&self) -> DialogProbe {
            DialogProbe::new(self.0.path())
        }
    }

    /// Android pads an app process's argv[0] with NULs (seen on hardware).
    fn app(name: &str) -> Vec<u8> {
        let mut v = name.as_bytes().to_vec();
        v.resize(v.len() + 64, 0);
        v
    }

    #[test]
    fn the_foreground_installer_means_the_dialog_is_up() {
        let proc = FakeProc::new();
        let probe = proc.probe();
        assert_eq!(probe.dialog(), Dialog::Unseen);

        proc.process(4100, &app("com.google.android.packageinstaller"), "905");
        assert_eq!(probe.dialog(), Dialog::Down);
        proc.process(4100, &app("com.google.android.packageinstaller"), "0");
        assert_eq!(probe.dialog(), Dialog::Up);
        proc.process(4100, &app("com.google.android.packageinstaller"), "905");
        assert_eq!(probe.dialog(), Dialog::Down);
        proc.exit(4100);
        assert_eq!(probe.dialog(), Dialog::Unseen);

        // Without GApps, the process has the package's own name.
        proc.process(4200, &app("com.android.packageinstaller"), "0");
        assert_eq!(probe.dialog(), Dialog::Up);
    }

    #[test]
    fn any_installer_process_in_the_foreground_counts() {
        let proc = FakeProc::new();
        proc.process(10, &app("com.android.packageinstaller"), "905");
        proc.process(11, &app("com.google.android.packageinstaller"), "0");
        assert_eq!(proc.probe().dialog(), Dialog::Up);
    }

    #[test]
    fn a_new_installer_process_is_found_after_the_old_one_exited() {
        let proc = FakeProc::new();
        let probe = proc.probe();
        proc.process(10, &app("com.android.packageinstaller"), "0");
        assert_eq!(probe.dialog(), Dialog::Up);
        proc.exit(10);
        proc.process(20, &app("com.android.packageinstaller"), "0");
        assert_eq!(probe.dialog(), Dialog::Up);
        // A recycled pid that is something else now.
        proc.exit(20);
        proc.process(20, &app("com.android.settings"), "0");
        assert_eq!(probe.dialog(), Dialog::Unseen);
    }

    #[test]
    fn other_processes_never_count() {
        let proc = FakeProc::new();
        for (pid, cmdline) in [
            (30, app("com.android.settings")),
            (31, app("com.android.packageinstaller:remote")),
            (32, b"/usr/bin/packageinstaller\0--x\0".to_vec()),
            (33, b"bash\0-c\0com.android.packageinstaller\0".to_vec()),
            (34, app(".packageinstaller")),
            (35, vec![0xff, 0xfe, 0]),
        ] {
            proc.process(pid, &cmdline, "0");
        }
        assert_eq!(proc.probe().dialog(), Dialog::Unseen);
    }

    #[test]
    fn an_unreadable_adj_or_proc_is_not_a_dialog() {
        let proc = FakeProc::new();
        proc.process(40, &app("com.android.packageinstaller"), "");
        assert_eq!(proc.probe().dialog(), Dialog::Unseen);
        assert_eq!(
            DialogProbe::new(proc.0.path().join("missing")).dialog(),
            Dialog::Unseen
        );
    }
}
