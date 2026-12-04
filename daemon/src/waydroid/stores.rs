//! App stores to add to Android (integration doc §6.23): for images
//! without Google apps, where there is no Play Store. Nothing here ships a
//! store. The user asks for one, and the daemon downloads its APK from the
//! project's own address, checks that the APK names the project's signing
//! certificate and nobody else's, and installs it the way `InstallApk`
//! does. Android then checks the APK's signature against that certificate,
//! as it does for every install.
//!
//! The pin is the certificate and not the file's checksum, so a store's
//! next release installs too.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::apk;
use super::images::find_on_path;
use super::translation::run;
use crate::backend::{Error, Result};

/// The download: an APK of some tens of MiB.
pub const DOWNLOAD_LIMIT: Duration = Duration::from_secs(600);
const TOOL_LIMIT: Duration = Duration::from_secs(60);

/// A store: where its APK is, and who signs it.
#[derive(Debug, PartialEq, Eq)]
pub struct Store {
    pub id: &'static str,
    pub name: &'static str,
    /// The APK's package, which is also how it shows among the apps.
    pub package: &'static str,
    /// What it is, in a line.
    pub summary: &'static str,
    /// Where its APK comes from, to show: a host, or a host and a path.
    pub source: &'static str,
    /// The APK's address by Android's architecture as `waydroid.cfg` has
    /// it (`x86_64`, `arm64`); `""` is for every other.
    pub urls: &'static [(&'static str, &'static str)],
    /// The SHA-256 of the signing certificate, in lower-case hex, as the
    /// project publishes it.
    pub certificate: &'static str,
    /// No release is near this size in bytes: a download stops there.
    pub most: u64,
}

/// The stores, each from its project's own address. Addresses and
/// certificates were read on 2026-12-04, and each address's APK had the
/// certificate its project publishes:
/// * F-Droid: f-droid.org/docs/Release_Channels_and_Signing_Keys ("APK
///   signing certificate fingerprint"); the address is the site's own
///   download button's.
/// * Aurora Store: the README of gitlab.com/AuroraOSS/AuroraStore
///   ("Certificate Fingerprints", and "Official website" under
///   "Downloads"); the address is the one auroraoss.com's Downloads page
///   lists as the latest release, the same bytes as GitLab's release.
/// * Obtainium: the README of github.com/ImranR98/Obtainium ("SHA-256 hash
///   of signing certificate"); the addresses are GitHub's for the newest
///   release's files.
pub const STORES: &[Store] = &[
    Store {
        id: "fdroid",
        name: "F-Droid",
        package: "org.fdroid.fdroid",
        summary: "Free and open source apps",
        source: "f-droid.org",
        urls: &[("", "https://f-droid.org/F-Droid.apk")],
        certificate: "43238d512c1e5eb2d6569f4a3afbf5523418b82e0a3ed1552770abb9a9c9ccab",
        most: 100 << 20,
    },
    Store {
        id: "aurora",
        name: "Aurora Store",
        package: "com.aurora.store",
        summary: "Google Play's apps, without a Google account",
        source: "auroraoss.com",
        urls: &[(
            "",
            "https://auroraoss.com/downloads/AuroraStore/Latest/latest.apk",
        )],
        certificate: "4c626157ad02bda3401a7263555f68a79663fc3e13a4d4369a12570941aa280f",
        most: 100 << 20,
    },
    Store {
        id: "obtainium",
        name: "Obtainium",
        package: "dev.imranr.obtainium",
        summary: "Apps straight from their projects' release pages",
        source: "github.com/ImranR98/Obtainium",
        urls: &[
            (
                "x86_64",
                "https://github.com/ImranR98/Obtainium/releases/latest/download/app-x86_64-release.apk",
            ),
            (
                "arm64",
                "https://github.com/ImranR98/Obtainium/releases/latest/download/app-arm64-v8a-release.apk",
            ),
            (
                "",
                "https://github.com/ImranR98/Obtainium/releases/latest/download/app-release.apk",
            ),
        ],
        certificate: "b353601f6a1d5fd6603ae2f50be80cf301367b86b6ab8b1f66243da96cd57362",
        most: 300 << 20,
    },
];

impl Store {
    /// The APK's address for Android's architecture `arch`.
    pub fn url(&self, arch: &str) -> &'static str {
        self.urls
            .iter()
            .find(|(a, _)| *a == arch)
            .or_else(|| self.urls.iter().find(|(a, _)| a.is_empty()))
            .map_or("", |(_, url)| url)
    }
}

pub fn store(id: &str) -> Option<&'static Store> {
    STORES.iter().find(|s| s.id == id)
}

/// What installing a store runs, as found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub curl: PathBuf,
    pub sha256sum: PathBuf,
}

pub fn tools_with(find: impl Fn(&str) -> Option<PathBuf>) -> std::result::Result<Tools, String> {
    let need = |name: &str| find(name).ok_or_else(|| format!("it needs {name}"));
    Ok(Tools {
        curl: need("curl")?,
        sha256sum: need("sha256sum")?,
    })
}

pub fn tools() -> std::result::Result<Tools, String> {
    tools_with(find_on_path)
}

/// The store's APK from `url`, downloaded into `dir` over HTTPS only,
/// redirects included.
pub async fn download(tools: &Tools, store: &Store, url: &str, dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)
        .map_err(|e| Error::Failed(format!("creating {}: {e}", dir.display())))?;
    let file = dir.join(format!("{}.apk", store.id));
    let _ = std::fs::remove_file(&file);
    let limit = DOWNLOAD_LIMIT.as_secs().to_string();
    let most = store.most.to_string();
    let name = file.to_string_lossy().into_owned();
    let args = [
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-time",
        &limit,
        "--max-filesize",
        &most,
        "--output",
        &name,
        "--",
        url,
    ];
    if let Err(e) = run(&tools.curl, &args, DOWNLOAD_LIMIT + TOOL_LIMIT).await {
        let _ = std::fs::remove_file(&file);
        return Err(match e {
            Error::Timeout(why) => Error::Timeout(format!("the download timed out: {why}")),
            e => Error::Failed(format!("the download from {url} failed: {e}")),
        });
    }
    Ok(file)
}

/// Checks that `file` is the store's package and that every signer its
/// v2 and v3 signatures name has the store's certificate. `scratch` is a
/// directory to write in.
pub async fn check(tools: &Tools, store: &Store, file: &Path, scratch: &Path) -> Result<()> {
    let nothing = "so nothing was installed";
    let from = store.source;
    let package = apk::package_name(file)
        .map_err(|e| Error::Failed(format!("the download from {from} is {e}, {nothing}")))?;
    if package != store.package {
        return Err(Error::Failed(format!(
            "the download from {from} is the app {package}, not {} ({}), {nothing}",
            store.name, store.package
        )));
    }
    let mut certs = apk::signing_certificates(file).map_err(|e| {
        Error::Failed(format!(
            "the download from {from} has no signature to check: {e}, {nothing}"
        ))
    })?;
    certs.sort();
    certs.dedup();
    let der = scratch.join(format!("{}.cer", store.id));
    for cert in certs {
        std::fs::write(&der, &cert)
            .map_err(|e| Error::Failed(format!("writing {}: {e}", der.display())))?;
        let out = run(&tools.sha256sum, &[&der.to_string_lossy()], TOOL_LIMIT).await;
        let _ = std::fs::remove_file(&der);
        let sum = out?.split_whitespace().next().unwrap_or("").to_owned();
        if sum != store.certificate {
            return Err(Error::Failed(format!(
                "the download from {from} isn't signed with {}'s own certificate \
                 (it names SHA-256 {sum}), {nothing}",
                store.name
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::waydroid::apk::testutil::{apk, signed_apk};
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn real(name: &str) -> PathBuf {
        find_on_path(name).unwrap_or_else(|| panic!("{name} on PATH"))
    }

    /// A curl that writes its arguments to `curl.args` and copies `served`
    /// to its `--output`, and the real sha256sum.
    fn fake_tools(dir: &Path, served: &Path) -> Tools {
        let curl = format!(
            "printf '%s\\n' \"$@\" > '{}'\n\
             while [ $# -gt 0 ]; do [ \"$1\" = --output ] && out=$2; shift; done\n\
             cp '{}' \"$out\"",
            dir.join("curl.args").display(),
            served.display()
        );
        Tools {
            curl: script(dir, "curl", &curl),
            sha256sum: real("sha256sum"),
        }
    }

    fn sha256(bytes: &[u8]) -> String {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data");
        std::fs::write(&file, bytes).unwrap();
        let out = std::process::Command::new(real("sha256sum"))
            .arg(&file)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .next()
            .unwrap()
            .to_owned()
    }

    /// A store signed with the certificate `cert`.
    fn fake_store(cert: &[u8]) -> &'static Store {
        Box::leak(Box::new(Store {
            id: "shop",
            name: "Shop",
            package: "org.example.shop",
            summary: "A store",
            source: "example.org",
            urls: &[
                ("x86_64", "https://example.org/shop-x86_64.apk"),
                ("", "https://example.org/shop.apk"),
            ],
            certificate: Box::leak(sha256(cert).into_boxed_str()),
            most: 1 << 20,
        }))
    }

    #[test]
    fn the_stores_are_whole() {
        for s in STORES {
            assert_eq!(s.certificate.len(), 64, "{}", s.id);
            assert!(
                s.certificate
                    .chars()
                    .all(|c| matches!(c, '0'..='9' | 'a'..='f')),
                "{}",
                s.id
            );
            assert!(crate::waydroid::apps::valid_package_name(s.package));
            assert!(s.urls.iter().any(|(arch, _)| arch.is_empty()), "{}", s.id);
            for (_, url) in s.urls {
                assert!(url.starts_with("https://"), "{url}");
                assert!(url.ends_with(".apk"), "{url}");
                let host = s.source.split('/').next().unwrap();
                assert!(url.starts_with(&format!("https://{host}/")), "{url}");
            }
            assert!(!s.summary.is_empty() && !s.name.is_empty());
        }
        let mut ids: Vec<_> = STORES.iter().map(|s| s.id).collect();
        ids.dedup();
        assert_eq!(ids, ["fdroid", "aurora", "obtainium"]);
        assert!(store("fdroid").is_some());
        assert!(store("play").is_none());
    }

    #[test]
    fn the_address_follows_androids_architecture() {
        let s = fake_store(b"cert");
        assert_eq!(s.url("x86_64"), "https://example.org/shop-x86_64.apk");
        assert_eq!(s.url("arm64"), "https://example.org/shop.apk");
        assert_eq!(s.url(""), "https://example.org/shop.apk");
        let obtainium = store("obtainium").unwrap();
        assert!(obtainium.url("x86_64").ends_with("app-x86_64-release.apk"));
        assert!(obtainium
            .url("arm64")
            .ends_with("app-arm64-v8a-release.apk"));
        assert!(obtainium.url("x86").ends_with("/app-release.apk"));
    }

    #[test]
    fn a_missing_tool_is_named() {
        let all = tools_with(|name| Some(PathBuf::from("/bin").join(name))).unwrap();
        assert_eq!(all.curl, Path::new("/bin/curl"));
        let no_curl = tools_with(|name| (name != "curl").then(|| PathBuf::from(name)));
        assert_eq!(no_curl.unwrap_err(), "it needs curl");
        let no_sum = tools_with(|name| (name != "sha256sum").then(|| PathBuf::from(name)));
        assert_eq!(no_sum.unwrap_err(), "it needs sha256sum");
    }

    /// Asks the projects' own servers: `cargo test -- --ignored the_real`.
    /// It fails when a project moved its APK or changed its certificate.
    #[tokio::test]
    #[ignore = "downloads every store's APK"]
    async fn the_real_downloads_have_the_pinned_certificates() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools().unwrap();
        for store in STORES {
            for (arch, url) in store.urls {
                let file = download(&tools, store, url, dir.path())
                    .await
                    .unwrap_or_else(|e| panic!("{} {arch}: {e}", store.id));
                check(&tools, store, &file, dir.path())
                    .await
                    .unwrap_or_else(|e| panic!("{} {arch}: {e}", store.id));
            }
        }
    }

    /// The check against what the projects really serve: each store's own
    /// APK is refused under another store's certificate, and as another
    /// store. `cargo test -- --ignored the_real`.
    #[tokio::test]
    #[ignore = "downloads every store's APK"]
    async fn the_real_downloads_are_refused_as_anything_else() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools().unwrap();
        for (i, store) in STORES.iter().enumerate() {
            let other = &STORES[(i + 1) % STORES.len()];
            let (_, url) = store.urls[0];
            let file = download(&tools, store, url, dir.path())
                .await
                .unwrap_or_else(|e| panic!("{}: {e}", store.id));
            // Its own package, pinned to someone else's certificate.
            let repinned = Store {
                id: store.id,
                name: store.name,
                package: store.package,
                summary: store.summary,
                source: store.source,
                urls: store.urls,
                certificate: other.certificate,
                most: store.most,
            };
            let err = check(&tools, &repinned, &file, dir.path())
                .await
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("own certificate") && err.contains(store.certificate),
                "{}: {err}",
                store.id
            );
            // And it is not the next store.
            let err = check(&tools, other, &file, dir.path())
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains(store.package), "{}: {err}", store.id);
            assert!(err.ends_with("so nothing was installed"), "{err}");
        }
    }

    #[tokio::test]
    async fn a_download_with_the_stores_certificate_passes() {
        let dir = tempfile::tempdir().unwrap();
        let served = dir.path().join("served.apk");
        std::fs::write(&served, signed_apk("org.example.shop", b"the shop's")).unwrap();
        let tools = fake_tools(dir.path(), &served);
        let store = fake_store(b"the shop's");
        let cache = dir.path().join("cache");

        let file = download(&tools, store, store.url("x86_64"), &cache)
            .await
            .unwrap();
        assert_eq!(file, cache.join("shop.apk"));
        check(&tools, store, &file, &cache).await.unwrap();
        // Nothing but the APK is left behind.
        let left: Vec<_> = std::fs::read_dir(&cache)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["shop.apk"]);

        // HTTPS only, also after a redirect, with a time and a size limit.
        let args = std::fs::read_to_string(dir.path().join("curl.args")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        let after = |flag: &str| args[args.iter().position(|a| *a == flag).unwrap() + 1];
        assert_eq!(after("--proto"), "=https");
        assert_eq!(after("--proto-redir"), "=https");
        assert_eq!(after("--max-time"), "600");
        assert_eq!(after("--max-filesize"), (1 << 20).to_string());
        assert!(args.contains(&"--fail"));
        assert_eq!(
            args[args.len() - 2..],
            ["--", "https://example.org/shop-x86_64.apk"]
        );
    }

    async fn refused(apk: Vec<u8>, why: &str) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("shop.apk");
        std::fs::write(&file, apk).unwrap();
        let tools = fake_tools(dir.path(), &file);
        let err = check(&tools, fake_store(b"the shop's"), &file, dir.path())
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Failed(_)), "{err:?}");
        let err = err.to_string();
        assert!(err.contains(why), "{err:?} should contain {why:?}");
        assert!(err.contains("the download from example.org"), "{err}");
        assert!(err.ends_with("so nothing was installed"), "{err}");
    }

    #[tokio::test]
    async fn another_signer_is_refused() {
        let other = signed_apk("org.example.shop", b"someone else's");
        let sum = sha256(b"someone else's");
        refused(
            other,
            &format!("isn't signed with Shop's own certificate (it names SHA-256 {sum})"),
        )
        .await;
    }

    #[tokio::test]
    async fn a_second_signer_beside_the_stores_is_refused() {
        use crate::waydroid::apk::testutil::{scheme, with_signing_block};
        // v2 names the store, v3 someone else: Android would read v3.
        let v2 = scheme(&[&[b"the shop's"]], false);
        let v3 = scheme(&[&[b"someone else's"]], true);
        let mixed = with_signing_block(
            &apk("org.example.shop"),
            &[(0x7109_871a, &v2), (0xf053_68c0, &v3)],
        );
        refused(mixed, "isn't signed with Shop's own certificate").await;
    }

    #[tokio::test]
    async fn an_unsigned_download_is_refused() {
        refused(apk("org.example.shop"), "has no signature to check").await;
    }

    #[tokio::test]
    async fn another_package_is_refused_even_with_the_certificate() {
        let other = signed_apk("org.example.other", b"the shop's");
        refused(other, "is the app org.example.other, not Shop").await;
    }

    #[tokio::test]
    async fn a_page_instead_of_an_apk_is_refused() {
        refused(b"<html>Not found</html>".to_vec(), "not a valid APK").await;
    }

    #[tokio::test]
    async fn a_failed_download_says_why_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let tools = Tools {
            curl: script(
                dir.path(),
                "curl",
                "while [ $# -gt 0 ]; do [ \"$1\" = --output ] && out=$2; shift; done\n\
                 echo partial > \"$out\"\n\
                 echo 'curl: (22) The requested URL returned error: 404' >&2\nexit 22",
            ),
            sha256sum: real("sha256sum"),
        };
        let store = fake_store(b"the shop's");
        let cache = dir.path().join("cache");
        let err = download(&tools, store, store.url(""), &cache)
            .await
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "the download from https://example.org/shop.apk failed: \
             curl: curl: (22) The requested URL returned error: 404"
        );
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);
    }
}
