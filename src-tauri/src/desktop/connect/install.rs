//! Fetch official, platform-specific packages only after the user approves.
//! No registry lookup, package manager, installer scripts or PATH changes.
use crate::{delivery::private_dir, model::Service};
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha512};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};
use tempfile::TempDir;

const PACKAGES: &str = include_str!("packages.json");
pub(super) const UNSUPPORTED: &str =
    "이 기기에서는 자동 설치가 지원되지 않습니다. 공식 도구를 연결하세요.";
const DOWNLOAD: &str =
    "공식 도구를 내려받지 못했습니다. 인터넷 연결과 남은 저장 공간을 확인하세요.";
const VERIFY: &str = "다운로드한 파일의 출처나 무결성을 확인할 수 없어 설치를 중단했습니다.";
const STORAGE: &str = "전용 폴더에 도구를 설치하지 못했습니다. 저장 공간과 권한을 확인하세요.";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize)]
pub(super) struct Package {
    pub version: String,
    url: String,
    pub bytes: u64,
    sha512: String,
}

static INDEX: LazyLock<BTreeMap<String, Package>> =
    LazyLock::new(|| serde_json::from_str(PACKAGES).expect("invalid embedded package index"));
fn target() -> Option<(&'static str, &'static str)> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some(("darwin-arm64", "aarch64-apple-darwin")),
        ("macos", "x86_64") => Some(("darwin-x64", "x86_64-apple-darwin")),
        ("windows", "x86_64") => Some(("win32-x64", "x86_64-pc-windows-msvc")),
        ("windows", "aarch64") => Some(("win32-arm64", "aarch64-pc-windows-msvc")),
        _ => None,
    }
}
pub(super) fn package(service: Service) -> Result<&'static Package> {
    let (platform, _) = target().ok_or(UNSUPPORTED)?;
    INDEX
        .get(&format!("{}-{platform}", service.id()))
        .ok_or(UNSUPPORTED)
}

fn entrypoint(service: Service, triple: &str) -> PathBuf {
    let suffix = if triple.contains("windows") {
        ".exe"
    } else {
        ""
    };
    match service {
        Service::Claude => PathBuf::from(format!("package/claude{suffix}")),
        Service::Codex => PathBuf::from(format!("package/vendor/{triple}/bin/codex{suffix}")),
    }
}

pub(super) struct Staged {
    dir: TempDir,
    pub executable: PathBuf,
}
impl Staged {
    // The caller persists the exact path before keeping the new directory.
    pub fn commit(self) {
        let _ = self.dir.keep();
    }
}

fn verify(pkg: &Package, len: u64, hash: Sha512) -> Result<()> {
    if len == pkg.bytes && format!("{:x}", hash.finalize()) == pkg.sha512 {
        Ok(())
    } else {
        Err(VERIFY)
    }
}

/// Keep every regular file (including license files and native helpers) as
/// published. Refuse links, devices, path traversal and collisions even after
/// checking the digest. Never extract on top of an existing installation.
fn unpack(input: impl Read, base: &Path, binary: &Path, prefix: &str) -> Result<Staged> {
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(base)
        .map_err(|_| STORAGE)?;
    let mut archive = tar::Archive::new(GzDecoder::new(input));
    let mut remaining = 640 * 1024 * 1024u64;
    for (i, item) in archive.entries().map_err(|_| VERIFY)?.enumerate() {
        let mut entry = item.map_err(|_| VERIFY)?;
        if i >= 128 || !entry.header().entry_type().is_file() {
            return Err(VERIFY);
        }
        remaining = remaining.checked_sub(entry.size()).ok_or(VERIFY)?;
        let name = entry.path_bytes();
        let name = std::str::from_utf8(&name).map_err(|_| VERIFY)?;
        if !name.starts_with("package/")
            || name.len() > 220
            || name.split('/').any(|s| {
                s.is_empty()
                    || s == "."
                    || s == ".."
                    || s.ends_with('.')
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            })
        {
            return Err(VERIFY);
        }
        let path = dir.path().join(name);
        private_dir(path.parent().ok_or(VERIFY)?).map_err(|_| STORAGE)?;
        let mut file = fs::File::create_new(&path).map_err(|_| STORAGE)?;
        let size = entry.size();
        if io::copy(&mut entry, &mut file).map_err(|_| STORAGE)? != size {
            return Err(VERIFY);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if entry.header().mode().map_err(|_| VERIFY)? & 0o111 != 0 {
                0o700
            } else {
                0o600
            };
            file.set_permissions(fs::Permissions::from_mode(mode))
                .map_err(|_| STORAGE)?;
        }
    }
    let executable = dir.path().join(binary);
    if !executable.is_file() {
        return Err(VERIFY);
    }
    Ok(Staged { dir, executable })
}

pub(super) async fn fetch(
    base: PathBuf,
    service: Service,
    mut progress: impl FnMut(u64),
) -> Result<Staged> {
    let pkg = package(service)?;
    let (_, triple) = target().ok_or(UNSUPPORTED)?;
    let binary = entrypoint(service, triple);
    let prefix = format!("{}-{}-", service.id(), pkg.version);
    private_dir(&base).map_err(|_| STORAGE)?;
    let mut file = tempfile::tempfile_in(&base).map_err(|_| STORAGE)?;
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // Use the provider already compiled into Tauri's updater. A first
        // install can run before that plugin has initialized reqwest.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(360))
        .build()
        .map_err(|_| DOWNLOAD)?;
    let mut response = client.get(&pkg.url).send().await.map_err(|_| DOWNLOAD)?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(DOWNLOAD);
    }
    if response
        .content_length()
        .is_some_and(|len| len != pkg.bytes)
    {
        return Err(VERIFY);
    }
    let mut hash = Sha512::new();
    let mut bytes = 0;
    let mut last = 0;
    while let Some(part) = response.chunk().await.map_err(|_| DOWNLOAD)? {
        bytes += part.len() as u64;
        if bytes > pkg.bytes {
            return Err(VERIFY);
        }
        hash.update(&part);
        file.write_all(&part).map_err(|_| STORAGE)?;
        if bytes - last >= 2 * 1024 * 1024 || bytes == pkg.bytes {
            progress(bytes);
            last = bytes;
        }
    }
    verify(pkg, bytes, hash)?;
    file.rewind().map_err(|_| STORAGE)?;
    tokio::task::spawn_blocking(move || unpack(file, &base, &binary, &prefix))
        .await
        .map_err(|_| STORAGE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    fn fixture(names: &[&str], link: bool) -> Vec<u8> {
        let mut t = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for name in names {
            let mut h = tar::Header::new_gnu();
            h.set_size(4);
            h.set_mode(0o755);
            if link {
                h.set_entry_type(tar::EntryType::Symlink);
            }
            h.set_cksum();
            t.append_data(&mut h, name, &b"test"[..]).unwrap();
        }
        t.into_inner().unwrap().finish().unwrap()
    }
    #[test]
    fn pinned_sources_cover_only_official_packages_and_reject_damage() {
        assert_eq!(INDEX.len(), 8);
        for (id, p) in INDEX.iter() {
            let (svc, platform) = id.split_once('-').unwrap();
            let expected = if svc == "claude" {
                format!(
                    "@anthropic-ai/claude-code-{platform}/-/claude-code-{platform}-{}.tgz",
                    p.version
                )
            } else {
                assert_eq!(svc, "codex");
                format!("@openai/codex/-/codex-{}-{platform}.tgz", p.version)
            };
            assert_eq!(p.url, format!("https://registry.npmjs.org/{expected}"));
            assert!(p.bytes > 0 && p.bytes < 250_000_000);
            assert_eq!(p.sha512.len(), 128);
            assert!(p.sha512.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(verify(p, p.bytes, Sha512::new()).is_err());
        }
    }

    #[test]
    fn extraction_is_private_and_refuses_unsafe_entries_and_duplicates() {
        let base = tempfile::tempdir().unwrap();
        let existing = base.path().join("claude");
        fs::write(&existing, b"keep").unwrap();
        let exe = Path::new("package/claude");
        for file in [
            fixture(&["package/claude"], true),
            fixture(&["package/claude", "package/claude"], false),
            fixture(&["package/claude", "outside"], false),
            fixture(&["package/claude:fork"], false),
            fixture(&["package/other"], false),
        ] {
            assert!(unpack(file.as_slice(), base.path(), exe, "test-").is_err());
        }
        let files = fixture(&["package/claude", "package/LICENSE.md"], false);
        let stage = unpack(files.as_slice(), base.path(), exe, "test-").unwrap();
        assert_eq!(fs::read(&stage.executable).unwrap(), b"test");
        assert_eq!(fs::read(&existing).unwrap(), b"keep");
        drop(stage);
        assert_eq!(fs::read_dir(base.path()).unwrap().count(), 1);
    }

    #[test]
    #[ignore = "requires the eight pinned official tgz files in WATCHER_PACKAGE_FIXTURES"]
    fn inspect_all_pinned_archives() {
        let source = PathBuf::from(std::env::var_os("WATCHER_PACKAGE_FIXTURES").unwrap());
        for (id, p) in INDEX.iter() {
            let mut file = fs::File::open(source.join(format!("{id}.tgz"))).unwrap();
            let mut hash = Sha512::new();
            let len = io::copy(&mut file, &mut hash).unwrap();
            verify(p, len, hash).unwrap();
            file.rewind().unwrap();
            let base = tempfile::tempdir().unwrap();
            let platform = if id.contains("win32") {
                "pc-windows-msvc"
            } else {
                "apple-darwin"
            };
            let arch = if id.ends_with("x64") {
                "x86_64"
            } else {
                "aarch64"
            };
            let triple = format!("{arch}-{platform}");
            let service = if id.starts_with("claude") {
                Service::Claude
            } else {
                Service::Codex
            };
            let stage = unpack(
                file,
                base.path(),
                &entrypoint(service, &triple),
                "official-",
            )
            .unwrap();
            assert!(stage.executable.metadata().unwrap().len() > 1_000_000);
            println!("Verified {id} {}", p.version);
        }
    }

    #[tokio::test]
    #[ignore = "downloads two official packages to a temporary directory, never signs in"]
    async fn download_and_check_host_versions() {
        for service in Service::ALL {
            let base = tempfile::tempdir().unwrap();
            let stage = fetch(base.path().join("tools"), service, |_| {})
                .await
                .unwrap();
            let exe = stage.executable.clone();
            stage.commit();
            let output = std::process::Command::new(exe)
                .current_dir(base.path())
                .env_clear()
                .env("HOME", base.path())
                .env("CODEX_HOME", base.path())
                .env("CLAUDE_CONFIG_DIR", base.path())
                .env("PATH", "/usr/bin:/bin")
                .arg("--version")
                .output()
                .unwrap();
            assert!(output.status.success());
            let version = package(service).unwrap().version.clone();
            assert!(String::from_utf8_lossy(&output.stdout).contains(&version));
            println!("{} {}", service.name(), version);
        }
    }
}
