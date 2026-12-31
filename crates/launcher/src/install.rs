use std::fs::{self, File};
use std::io::{self, IsTerminal, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use eyre::{Result, WrapErr, bail, eyre};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::Agent;

#[derive(Deserialize)]
struct Release {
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

/// Returns the folder of the newest version, downloading it if it is not installed.
/// Without a connection, it falls back to the installed version.
pub(crate) fn update(
    latest_release: &str,
    package: &str,
    data: &Path,
    announce: &dyn Fn(&str),
) -> Result<PathBuf> {
    let versions = data.join("versions");
    let agent = Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .user_agent("viewer-launcher")
        .build()
        .new_agent();
    match install_latest(&agent, latest_release, package, &versions, announce) {
        Ok(version) => {
            remove_other_versions(&versions, &version);
            Ok(version)
        }
        Err(error) => {
            let version = installed_version(&versions).ok_or(error)?;
            println!("Could not check for a new version; starting the installed one.");
            Ok(version)
        }
    }
}

fn install_latest(
    agent: &Agent,
    latest_release: &str,
    package: &str,
    versions: &Path,
    announce: &dyn Fn(&str),
) -> Result<PathBuf> {
    let text = agent
        .get(latest_release)
        .call()
        .wrap_err("Failed to look for the latest version")?
        .body_mut()
        .read_to_string()?;
    let release: Release =
        serde_json::from_str(&text).wrap_err("GitHub sent an unexpected answer")?;
    let tag = release.tag_name;
    // The tag becomes a folder name.
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".-_".contains(c);
    if tag.is_empty() || tag.starts_with('.') || !tag.chars().all(allowed) {
        bail!("The latest version has an invalid name: {tag}");
    }
    let version = versions.join(&tag);
    if version.is_dir() {
        return Ok(version);
    }

    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == package)
        .ok_or_else(|| eyre!("Version {tag} has no package for this system"))?;
    let expected = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or_else(|| eyre!("Version {tag} has no checksum"))?;
    announce(&format!(
        "Downloading the game, version {tag} ({} MB)...",
        asset.size.div_ceil(1_000_000)
    ));

    // A version folder only appears once it is complete.
    let partial = versions.join(format!(".partial-{}", std::process::id()));
    fs::create_dir_all(&partial)
        .wrap_err_with(|| format!("Failed to create {}", partial.display()))?;
    let result = download(agent, asset, expected, &partial.join("package.zip"))
        .and_then(|archive| extract(archive, &partial.join("game")))
        .and_then(|()| {
            fs::rename(partial.join("game"), &version).wrap_err("Failed to install the game")
        });
    let _ = fs::remove_dir_all(&partial);
    result.map(|()| version)
}

fn download(agent: &Agent, asset: &Asset, expected: &str, path: &Path) -> Result<File> {
    let mut response = agent
        .get(&asset.browser_download_url)
        .call()
        .wrap_err("Failed to download the game")?;
    // One byte more than expected is enough to notice a wrong size.
    let mut body = response.body_mut().as_reader().take(asset.size + 1);
    let mut file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let (mut done, mut shown) = (0, None);
    let progress = io::stdout().is_terminal();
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
        let percent = (done * 100).checked_div(asset.size);
        if progress && percent != shown {
            print!("\r{:3} %", percent.unwrap_or(100));
            io::stdout().flush()?;
            shown = percent;
        }
    }
    if progress {
        println!();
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
        .wrap_err("Failed to unpack the game")
}

fn version_folders(versions: &Path) -> Vec<PathBuf> {
    fs::read_dir(versions)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

fn installed_version(versions: &Path) -> Option<PathBuf> {
    version_folders(versions)
        .into_iter()
        .max_by_key(|path| path.metadata().and_then(|data| data.modified()).ok())
}

/// Failures are harmless: the folder is tried again at the next start.
fn remove_other_versions(versions: &Path, current: &Path) {
    for folder in version_folders(versions) {
        if folder != current {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Cursor};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;

    const PACKAGE: &str = "game.zip";

    fn package(content: &str) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().unix_permissions(0o755);
        zip.start_file("viewer/viewer", options).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    fn sha256(data: &[u8]) -> String {
        let hash = Sha256::digest(data);
        hash.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Serves one release: `/latest` describes it and any other path is the package.
    fn serve(tag: &str, package: Vec<u8>, digest: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let release = serde_json::json!({
            "tag_name": tag,
            "assets": [{
                "name": PACKAGE,
                "size": package.len(),
                "digest": format!("sha256:{digest}"),
                "browser_download_url": format!("{address}/package"),
            }],
        })
        .to_string();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let body = if request.contains("/latest") {
                    release.as_bytes()
                } else {
                    &package
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                stream.write_all(body).unwrap();
            }
        });
        format!("{address}/latest")
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let index = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("launcher-test-{}-{index}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn update(&self, url: &str) -> Result<PathBuf> {
            update(url, PACKAGE, &self.0, &|_| {})
        }

        fn entries(&self) -> usize {
            fs::read_dir(self.0.join("versions")).map_or(0, Iterator::count)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn release(tag: &str, content: &str) -> String {
        let package = package(content);
        let digest = sha256(&package);
        serve(tag, package, &digest)
    }

    #[test]
    fn installs_updates_and_works_offline() {
        let folder = Folder::new();
        let first = folder.update(&release("v1", "one")).unwrap();
        let game = first.join("viewer/viewer");
        assert_eq!(fs::read_to_string(&game).unwrap(), "one");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_ne!(game.metadata().unwrap().permissions().mode() & 0o100, 0);
        }

        // The same version is not downloaded again.
        let same = folder.update(&release("v1", "changed")).unwrap();
        assert_eq!(
            fs::read_to_string(same.join("viewer/viewer")).unwrap(),
            "one"
        );

        let second = folder.update(&release("v2", "two")).unwrap();
        assert_eq!(
            fs::read_to_string(second.join("viewer/viewer")).unwrap(),
            "two"
        );
        assert_eq!(folder.entries(), 1);

        let offline = folder.update("http://127.0.0.1:1/latest").unwrap();
        assert_eq!(offline, second);
    }

    #[test]
    fn rejects_damaged_downloads_and_unsafe_names() {
        let folder = Folder::new();
        let damaged = serve("v1", package("one"), &sha256(b"other"));
        assert!(folder.update(&damaged).is_err());
        assert_eq!(folder.entries(), 0);
        for tag in ["../v1", "..", "a/b", ""] {
            assert!(folder.update(&release(tag, "one")).is_err(), "{tag}");
        }
        assert!(folder.update("http://127.0.0.1:1/latest").is_err());
    }
}
