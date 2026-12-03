//! Download signed releases from the fixed repository without account credentials.

mod install;
#[cfg(test)]
mod tests;

use crate::domain::update::{Offer, Release};
use ed25519_dalek::{Signature, VerifyingKey};
use reqwest::{Client, redirect};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Duration};
use tokio::io::AsyncWriteExt;

#[cfg(target_os = "macos")]
pub(super) use install::rename_macos_bundle;
pub(crate) use install::{Prepared, install_and_exit, restarted_after_update, startup};
const REPOSITORY: &str = "https://github.com/qiwe-code/qiwe-code";
const RELEASES: &str = "https://api.github.com/repos/qiwe-code/qiwe-code/releases";
const MAX_PACKAGE: u64 = 512 * 1024 * 1024;
const PUBLIC_KEY: &[u8; 32] = include_bytes!("../../../assets/update-public-key.bin");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Network,
    Invalid,
    Install,
    Unsupported,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
}
#[derive(Deserialize)]
struct Manifest {
    application: Option<String>,
    version: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Copy)]
enum ArchiveFormat {
    Current,
    Legacy,
}

impl ArchiveFormat {
    fn asset_name(self, version: &str, platform: &str) -> String {
        let prefix = match self {
            Self::Current => "qiwe-code",
            Self::Legacy => "iwe",
        };
        format!("{prefix}-{version}-{platform}-update.tar.gz")
    }

    fn for_asset(asset: &str) -> Self {
        if asset.starts_with("qiwe-code-") {
            Self::Current
        } else {
            Self::Legacy
        }
    }
}

pub(crate) fn platform() -> Result<&'static str, Error> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("macos-arm64"),
        ("macos", "x86_64") => Ok("macos-x64"),
        ("windows", "x86_64") => Ok("windows-x64"),
        ("windows", "x86") => Ok("windows-x86"),
        ("linux", "x86_64") => Ok("linux-x64"),
        ("linux", "x86") => Ok("linux-x86"),
        _ => Err(Error::Unsupported),
    }
}

fn client() -> Result<Client, Error> {
    Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .user_agent(concat!("QIWE-Code/", env!("CARGO_PKG_VERSION")))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 5 && allowed_url(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| Error::Network)
}

fn allowed_url(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none_or(|port| port == 443)
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}

fn asset_url(tag: &str, name: &str) -> String {
    format!("{REPOSITORY}/releases/download/{tag}/{name}")
}

async fn small(client: &Client, url: &str, limit: usize) -> Result<Vec<u8>, Error> {
    small_if_present(client, url, limit)
        .await?
        .ok_or(Error::Network)
}

async fn small_if_present(
    client: &Client,
    url: &str,
    limit: usize,
) -> Result<Option<Vec<u8>>, Error> {
    let mut response = client.get(url).send().await.map_err(|_| Error::Network)?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(Error::Network);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Network)? {
        if bytes.len() + chunk.len() > limit {
            return Err(Error::Invalid);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Some(bytes))
}

async fn fetch_release(client: &Client, tag: &str, platform: &str) -> Result<Release, Error> {
    if let Some(bytes) =
        small_if_present(client, &asset_url(tag, "qiwe-updates.json"), 64 * 1024).await?
    {
        let signature = small(client, &asset_url(tag, "qiwe-updates.sig"), 64).await?;
        let release = verified_release(&bytes, &signature, tag, platform, PUBLIC_KEY)?;
        return match ArchiveFormat::for_asset(&release.asset) {
            ArchiveFormat::Current => Ok(release),
            ArchiveFormat::Legacy => Err(Error::Invalid),
        };
    }
    let bytes = small(client, &asset_url(tag, "updates.json"), 64 * 1024).await?;
    let signature = small(client, &asset_url(tag, "updates.sig"), 64).await?;
    verified_release(&bytes, &signature, tag, platform, PUBLIC_KEY)
}

pub(crate) async fn check() -> Result<Option<Offer>, Error> {
    tokio::time::timeout(Duration::from_secs(45), async {
        let client = client()?;
        let mut releases = Vec::new();
        for page in 1..=3 {
            let url = format!("{RELEASES}?per_page=100&page={page}");
            let mut batch: Vec<Latest> =
                serde_json::from_slice(&small(&client, &url, 4 * 1024 * 1024).await?)
                    .map_err(|_| Error::Invalid)?;
            if batch.len() > 100 {
                return Err(Error::Invalid);
            }
            let complete = batch.len() < 100;
            releases.append(&mut batch);
            if complete {
                break;
            }
        }
        let platform = platform()?;
        let Some(latest) = select_latest(&releases, platform, env!("CARGO_PKG_VERSION"))? else {
            return Ok(None);
        };
        let release = fetch_release(&client, &latest.tag_name, platform).await?;
        let notes = release_notes(latest.body.as_deref().unwrap_or_default());
        Ok(Some(Offer { release, notes }))
    })
    .await
    .map_err(|_| Error::Network)?
}

fn release_notes(body: &str) -> Vec<String> {
    body.lines()
        .filter_map(|line| line.trim().strip_prefix("- "))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(100)
        .map(|line| line.chars().take(1000).collect())
        .collect()
}

fn newer(tag: &str, current: &str) -> Result<bool, Error> {
    let (_, value) = tag_parts(tag)?;
    let version = Version::parse(value).map_err(|_| Error::Invalid)?;
    let current = Version::parse(current).map_err(|_| Error::Invalid)?;
    // Reject unsafe URL components and every prerelease channel.
    if !tag
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte))
        || !version.pre.is_empty()
    {
        return Err(Error::Invalid);
    }
    Ok(version > current)
}

fn tag_parts(tag: &str) -> Result<(Option<&str>, &str), Error> {
    if !tag
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte))
    {
        return Err(Error::Invalid);
    }
    for family in ["macos", "windows", "linux"] {
        if let Some(value) = tag
            .strip_prefix(family)
            .and_then(|value| value.strip_prefix('-'))
        {
            return Ok((Some(family), value.strip_prefix('v').unwrap_or(value)));
        }
    }
    Ok((None, tag.strip_prefix('v').unwrap_or(tag)))
}

fn select_latest<'a>(
    releases: &'a [Latest],
    platform: &str,
    current: &str,
) -> Result<Option<&'a Latest>, Error> {
    let family = platform.split_once('-').ok_or(Error::Unsupported)?.0;
    let mut best: Option<(&Latest, Version, bool)> = None;
    for release in releases {
        if release.draft || release.prerelease {
            continue;
        }
        let Ok((channel, value)) = tag_parts(&release.tag_name) else {
            continue;
        };
        if channel.is_some_and(|channel| channel != family)
            || !newer(&release.tag_name, current).unwrap_or(false)
        {
            continue;
        }
        let version = Version::parse(value).map_err(|_| Error::Invalid)?;
        let specific = channel.is_some();
        if best
            .as_ref()
            .is_none_or(|(_, previous, platform_specific)| {
                version > *previous || (version == *previous && specific && !*platform_specific)
            })
        {
            best = Some((release, version, specific));
        }
    }
    Ok(best.map(|(release, _, _)| release))
}

fn verified_release(
    bytes: &[u8],
    signature: &[u8],
    tag: &str,
    platform: &str,
    public: &[u8; 32],
) -> Result<Release, Error> {
    VerifyingKey::from_bytes(public)
        .map_err(|_| Error::Invalid)?
        .verify_strict(
            bytes,
            &Signature::from_slice(signature).map_err(|_| Error::Invalid)?,
        )
        .map_err(|_| Error::Invalid)?;
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    let (channel, version) = tag_parts(tag)?;
    let family = platform.split_once('-').ok_or(Error::Invalid)?.0;
    let expected: &[&str] = match channel {
        None => &[
            "macos-arm64",
            "macos-x64",
            "windows-x64",
            "windows-x86",
            "linux-x64",
            "linux-x86",
        ],
        Some("macos") if family == "macos" => &["macos-arm64", "macos-x64"],
        Some("windows") if family == "windows" => &["windows-x64", "windows-x86"],
        Some("linux") if family == "linux" => &["linux-x64", "linux-x86"],
        _ => return Err(Error::Invalid),
    };
    let names: std::collections::BTreeSet<_> = manifest
        .assets
        .iter()
        .map(|asset| asset.name.as_str())
        .collect();
    let format = names
        .first()
        .map(|name| ArchiveFormat::for_asset(name))
        .ok_or(Error::Invalid)?;
    if manifest
        .application
        .as_deref()
        .is_some_and(|id| id != "qiwe-code")
        || manifest.version != version
        || manifest.assets.len() != expected.len()
        || names.len() != expected.len()
        || expected
            .iter()
            .any(|platform| !names.contains(format.asset_name(version, platform).as_str()))
    {
        return Err(Error::Invalid);
    }
    let name = format.asset_name(version, platform);
    let mut assets = manifest
        .assets
        .into_iter()
        .filter(|asset| asset.name == name);
    let asset = assets.next().ok_or(Error::Invalid)?;
    if assets.next().is_some()
        || asset.size == 0
        || asset.size > MAX_PACKAGE
        || asset.sha256.len() != 64
        || !asset.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(Error::Invalid);
    }
    Ok(Release {
        version: version.to_owned(),
        tag: tag.to_owned(),
        asset: name,
        size: asset.size,
        sha256: asset.sha256.to_ascii_lowercase(),
        manifest: bytes.to_vec(),
        signature: signature.to_vec(),
    })
}

pub(crate) async fn download(release: Release) -> Result<Arc<Prepared>, Error> {
    let target = install::current_target()?;
    // Development binaries must never replace a checkout's executable.
    if cfg!(debug_assertions) {
        return Err(Error::Unsupported);
    }
    let verified = verified_release(
        &release.manifest,
        &release.signature,
        &release.tag,
        platform()?,
        PUBLIC_KEY,
    )?;
    let target_copy = target.clone();
    let stage = tokio::task::spawn_blocking(move || install::stage_directory(&target_copy))
        .await
        .map_err(|_| Error::Install)??;
    let archive = stage.path().join("package.tar.gz");
    let mut output = tokio::fs::File::create(&archive)
        .await
        .map_err(|_| Error::Install)?;
    let mut response = client()?
        .get(asset_url(&verified.tag, &verified.asset))
        .send()
        .await
        .map_err(|_| Error::Network)?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|length| length != verified.size)
    {
        return Err(Error::Invalid);
    }
    let mut total = 0_u64;
    let mut digest = Sha256::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Network)? {
        total += chunk.len() as u64;
        if total > verified.size {
            return Err(Error::Invalid);
        }
        digest.update(&chunk);
        output.write_all(&chunk).await.map_err(|_| Error::Install)?;
    }
    output.sync_all().await.map_err(|_| Error::Install)?;
    drop(output);
    if total != verified.size || format!("{:x}", digest.finalize()) != verified.sha256 {
        return Err(Error::Invalid);
    }
    tokio::task::spawn_blocking(move || install::prepare(stage, target, verified))
        .await
        .map_err(|_| Error::Install)?
        .map(Arc::new)
}

fn read_bounded(path: impl AsRef<std::path::Path>, limit: u64) -> Result<Vec<u8>, Error> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| Error::Install)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Install)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Invalid);
    }
    Ok(bytes)
}
