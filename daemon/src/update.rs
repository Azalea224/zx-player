//! Whether a newer zx-player is out (docs/api.md, `CheckUpdate`): the newest
//! release on GitHub against this build's version, and how this zx-player
//! was installed, which decides how it is updated. Nothing is downloaded
//! or installed here.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::process::Command;

use crate::backend::{Error, Result};
use crate::waydroid::Fetch;

/// This build's version, the release's (packaging/version.sh).
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// GitHub's record of the newest release that is no draft or prerelease.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Azalea224/zx-player/releases/latest";

const PACMAN_TIMEOUT: Duration = Duration::from_secs(10);

/// How this zx-player was installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    /// A pacman package owns the daemon: updated with pacman or an AUR
    /// helper.
    Pacman,
    /// It runs from an AppImage.
    AppImage,
    /// Anything else, such as `install.fish` from the source tree.
    Source,
}

impl Install {
    pub fn as_str(self) -> &'static str {
        match self {
            Install::Pacman => "pacman",
            Install::AppImage => "appimage",
            Install::Source => "source",
        }
    }
}

/// What `CheckUpdate` answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub current: String,
    pub latest: String,
    /// `latest` is newer than `current`.
    pub newer: bool,
    /// The release's page.
    pub url: String,
    pub install: Install,
    /// The pacman package that owns the daemon, or empty.
    pub package: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
}

/// The version and page of the release in GitHub's answer. Tags are the
/// bare version, or it with a leading `v` (docs/packaging.md).
pub fn parse_release(body: &str) -> Option<(String, String)> {
    let release: Release = serde_json::from_str(body).ok()?;
    let version = release
        .tag_name
        .strip_prefix('v')
        .unwrap_or(&release.tag_name);
    if numbers(version).is_empty() || !release.html_url.starts_with("https://") {
        return None;
    }
    Some((version.to_owned(), release.html_url))
}

/// The leading dotted numbers of a version: `1.2.0` of `1.2.0-rc1`.
fn numbers(version: &str) -> Vec<u64> {
    version
        .split('.')
        .map_while(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect()
}

/// `latest` is a newer version than `current`, by their dotted numbers,
/// missing ones counting as zero.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (mut a, mut b) = (numbers(latest), numbers(current));
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a > b
}

/// How it was installed, from `APPIMAGE` as an AppImage's runtime sets it
/// and the pacman package that owns the daemon, if any.
pub fn install_of(appimage: Option<&str>, owner: Option<&str>) -> (Install, String) {
    match (appimage, owner) {
        (Some(path), _) if !path.is_empty() => (Install::AppImage, String::new()),
        (_, Some(package)) if !package.is_empty() => (Install::Pacman, package.to_owned()),
        _ => (Install::Source, String::new()),
    }
}

/// The pacman package that owns `file`, where there is a pacman and one
/// does.
async fn pacman_owner(file: &Path) -> Option<String> {
    let child = Command::new("pacman")
        .arg("-Qqo")
        .arg("--")
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let out = tokio::time::timeout(PACMAN_TIMEOUT, child.wait_with_output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!name.is_empty() && !name.contains(char::is_whitespace)).then_some(name)
}

/// Asks GitHub for the newest release and compares it with this build.
pub async fn check(fetch: &dyn Fetch) -> Result<Update> {
    let (latest, url) = match fetch.get(LATEST_RELEASE_URL).await? {
        (200, body) => parse_release(&body)
            .ok_or_else(|| Error::Failed("GitHub's answer names no release".into()))?,
        (404, _) => return Err(Error::Failed("zx-player has no release yet".into())),
        (403 | 429, _) => {
            return Err(Error::Failed(
                "GitHub is refusing requests from here for now: try again later".into(),
            ))
        }
        (code, _) => return Err(Error::Failed(format!("GitHub answered HTTP {code}"))),
    };
    let appimage = std::env::var("APPIMAGE").ok();
    let owner = match std::env::current_exe() {
        Ok(exe) if appimage.is_none() => pacman_owner(&exe).await,
        _ => None,
    };
    let (install, package) = install_of(appimage.as_deref(), owner.as_deref());
    Ok(Update {
        current: CURRENT.to_owned(),
        newer: is_newer(&latest, CURRENT),
        latest,
        url,
        install,
        package,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;

    struct Answers(u16, &'static str);

    #[async_trait]
    impl Fetch for Answers {
        async fn get(&self, url: &str) -> Result<(u16, String)> {
            assert_eq!(url, LATEST_RELEASE_URL);
            Ok((self.0, self.1.to_owned()))
        }
    }

    const RELEASE: &str = r#"{"tag_name": "v99.2.0", "name": "zx-player 99.2.0",
        "html_url": "https://github.com/Azalea224/zx-player/releases/tag/v99.2.0",
        "assets": []}"#;

    #[test]
    fn reads_a_release() {
        assert_eq!(
            parse_release(RELEASE),
            Some((
                "99.2.0".into(),
                "https://github.com/Azalea224/zx-player/releases/tag/v99.2.0".into()
            ))
        );
        let bare = r#"{"tag_name": "0.1.0", "html_url": "https://example.org/r"}"#;
        assert_eq!(parse_release(bare).unwrap().0, "0.1.0");
    }

    #[test]
    fn rejects_what_is_no_release() {
        assert_eq!(parse_release("not json"), None);
        assert_eq!(parse_release(r#"{"message": "Not Found"}"#), None);
        let no_version = r#"{"tag_name": "latest", "html_url": "https://example.org/r"}"#;
        assert_eq!(parse_release(no_version), None);
        let no_page = r#"{"tag_name": "1.0.0", "html_url": "javascript:alert(1)"}"#;
        assert_eq!(parse_release(no_page), None);
    }

    #[test]
    fn compares_versions_by_their_numbers() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("0.2.0-rc1", "0.2.0"));
    }

    #[test]
    fn tells_how_it_was_installed() {
        assert_eq!(
            install_of(None, Some("zx-player-git")),
            (Install::Pacman, "zx-player-git".into())
        );
        assert_eq!(
            install_of(Some("/home/u/zx-player.AppImage"), Some("zx-player")),
            (Install::AppImage, String::new())
        );
        assert_eq!(install_of(None, None), (Install::Source, String::new()));
        assert_eq!(
            install_of(Some(""), Some("")),
            (Install::Source, String::new())
        );
    }

    #[tokio::test]
    async fn a_newer_release_is_offered() {
        let update = check(&Answers(200, RELEASE)).await.unwrap();
        assert_eq!(update.current, CURRENT);
        assert_eq!(update.latest, "99.2.0");
        assert!(update.newer);
        assert!(update.url.ends_with("/v99.2.0"));
    }

    #[tokio::test]
    async fn says_why_there_is_no_answer() {
        let none = check(&Answers(404, "{}")).await.unwrap_err();
        assert_eq!(none.to_string(), "zx-player has no release yet");
        let limited = check(&Answers(403, "{}")).await.unwrap_err();
        assert!(limited.to_string().contains("try again later"));
        let odd = check(&Answers(500, "")).await.unwrap_err();
        assert_eq!(odd.to_string(), "GitHub answered HTTP 500");
        let empty = check(&Answers(200, "{}")).await.unwrap_err();
        assert_eq!(empty.to_string(), "GitHub's answer names no release");
    }
}
