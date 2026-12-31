use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use eyre::{Result, WrapErr, bail, eyre};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::Agent;

/// Reports how many bytes of the total have been downloaded.
pub(crate) type Progress<'a> = &'a dyn Fn(u64, u64);

#[derive(Deserialize)]
pub(crate) struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// `sha256:` followed by the checksum.
    digest: Option<String>,
    browser_download_url: String,
}

pub(crate) fn agent() -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .user_agent("demo-launcher")
        .build()
        .new_agent()
}

impl Release {
    pub(crate) fn latest(agent: &Agent, url: &str) -> Result<Self> {
        let text = agent
            .get(url)
            .call()
            .wrap_err("Failed to look for the latest version")?
            .body_mut()
            .read_to_string()?;
        let release: Self =
            serde_json::from_str(&text).wrap_err("GitHub sent an unexpected answer")?;
        if !is_version(&release.tag_name) {
            bail!(
                "The latest version has an invalid name: {}",
                release.tag_name
            );
        }
        Ok(release)
    }

    pub(crate) fn version(&self) -> &str {
        &self.tag_name
    }

    /// Downloads and unpacks a package into a temporary folder of `files`.
    pub(crate) fn download(
        &self,
        agent: &Agent,
        package: &str,
        files: &Path,
        progress: Progress<'_>,
    ) -> Result<Unpacked> {
        let tag = &self.tag_name;
        let asset = self
            .assets
            .iter()
            .find(|asset| asset.name == package)
            .ok_or_else(|| eyre!("Version {tag} has no package for this system"))?;
        let partial = Unpacked(files.join(format!("{PARTIAL}{}", std::process::id())));
        fs::create_dir_all(&partial.0).wrap_err_with(|| {
            format!(
                "Cannot save files in {}. Move the launcher to another folder.",
                files.display()
            )
        })?;
        unpack(agent, asset, &partial, progress)?;
        Ok(partial)
    }

    /// Installs a package in its own folder of `files`, unless it is already there.
    pub(crate) fn install(
        &self,
        agent: &Agent,
        package: &str,
        files: &Path,
        progress: Progress<'_>,
    ) -> Result<PathBuf> {
        let tag = &self.tag_name;
        let folder = files.join(tag);
        // A version folder only appears once it is complete.
        if !folder.is_dir() {
            let download = self.download(agent, package, files, progress)?;
            fs::rename(download.path(), &folder).wrap_err("Failed to install the download")?;
        }
        fs::write(files.join(CURRENT), tag).wrap_err("Failed to save the version")?;
        Ok(folder)
    }
}

const PARTIAL: &str = ".partial-";

/// An unpacked download, which is removed when dropped.
pub(crate) struct Unpacked(PathBuf);

impl Unpacked {
    pub(crate) fn path(&self) -> PathBuf {
        self.0.join("content")
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Names the file that holds the version to use.
const CURRENT: &str = "current";

/// Versions become folder names.
fn is_version(tag: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".-_".contains(c);
    !tag.is_empty() && !tag.starts_with('.') && tag != CURRENT && tag.chars().all(allowed)
}

/// Returns the version that was installed last.
pub(crate) fn installed(files: &Path) -> Option<(String, PathBuf)> {
    let tag = fs::read_to_string(files.join(CURRENT)).ok()?;
    let folder = files.join(&tag);
    (is_version(&tag) && folder.is_dir()).then_some((tag, folder))
}

/// Removes old versions and interrupted downloads. Failures are harmless: the next start
/// tries again.
pub(crate) fn remove_others(files: &Path, current: &Path) {
    let abandoned = |path: &Path| {
        let modified = path.metadata().and_then(|data| data.modified());
        modified.is_ok_and(|time| {
            SystemTime::now()
                .duration_since(time)
                .is_ok_and(|age| age > Duration::from_secs(24 * 60 * 60))
        })
    };
    for entry in fs::read_dir(files).into_iter().flatten().flatten() {
        let path = entry.path();
        // Another launcher may still be downloading.
        let partial = entry.file_name().to_string_lossy().starts_with(PARTIAL);
        if path.is_dir() && path != current && (!partial || abandoned(&path)) {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn unpack(agent: &Agent, asset: &Asset, partial: &Unpacked, progress: Progress<'_>) -> Result<()> {
    let package = partial.0.join("package");
    let archive = download(agent, asset, &package, progress)?;
    if asset.name.ends_with(".exe") {
        // Windows players download the launcher as a bare program.
        drop(archive);
        fs::create_dir(partial.path())?;
        fs::rename(package, partial.path().join("launcher.exe"))?;
        Ok(())
    } else {
        extract(archive, &partial.path())
    }
}

fn download(agent: &Agent, asset: &Asset, path: &Path, progress: Progress<'_>) -> Result<File> {
    let expected = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or_else(|| eyre!("The download has no checksum"))?;
    let mut response = agent
        .get(&asset.browser_download_url)
        .call()
        .wrap_err("Failed to start the download")?;
    // One byte more than expected is enough to notice a wrong size.
    let mut body = response.body_mut().as_reader().take(asset.size + 1);
    let mut file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut done = 0;
    progress(done, asset.size);
    loop {
        let count = body
            .read(&mut buffer)
            .wrap_err("The download was interrupted")?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])
            .wrap_err("Failed to save the download")?;
        hash.update(&buffer[..count]);
        done += count as u64;
        progress(done, asset.size);
    }
    let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !actual.eq_ignore_ascii_case(expected) {
        bail!("The download is damaged. Please try again.");
    }
    file.rewind()?;
    Ok(file)
}

fn extract(archive: File, directory: &Path) -> Result<()> {
    zip::ZipArchive::new(archive)
        .and_then(|mut archive| archive.extract(directory))
        .wrap_err("Failed to unpack the download")
}
