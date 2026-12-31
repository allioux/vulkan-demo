//! Decides what to download and what to start.

use std::fs;
use std::path::{Path, PathBuf};

use eyre::{Result, WrapErr, eyre};

use crate::install::{Release, agent, installed, remove_others};
use crate::start::{check_launcher, file_name};

/// Launchers that were replaced. A running program cannot delete itself on Windows.
const OLD_LAUNCHER: &str = ".old-launcher-";

pub(crate) struct Settings {
    /// Address that describes the latest release.
    pub(crate) url: String,
    pub(crate) game_package: &'static str,
    pub(crate) launcher_package: &'static str,
    /// The downloaded file, which is replaced by newer launchers. The game goes next to it.
    pub(crate) launcher: PathBuf,
    /// Release that contains this launcher. Local builds have none and never update.
    pub(crate) own_version: Option<String>,
    /// Release that this launcher was just updated from.
    pub(crate) updated: Option<String>,
}

#[derive(Debug)]
pub(crate) enum Next {
    /// The game can start.
    Play(Game),
    /// The launcher was replaced by this version, which must take over.
    Restart(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Game {
    pub(crate) version: String,
    pub(crate) folder: PathBuf,
    /// Why this may not be the latest version.
    pub(crate) warning: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Download {
    Launcher,
    Game,
}

impl Settings {
    /// Holds everything the launcher installs.
    fn files(&self) -> PathBuf {
        self.launcher.with_file_name("demo-files")
    }

    /// Installs the latest launcher and game. Without a connection, the installed game is
    /// still playable.
    pub(crate) fn prepare(&self, progress: &dyn Fn(Download, u64, u64)) -> Result<Next> {
        let files = self.files();
        remove_old_launchers(&files);
        let error = match self.install_latest(&files, progress) {
            Ok(next) => return Ok(next),
            Err(error) => error,
        };
        let (version, folder) = installed(&files).ok_or_else(|| eyre!("{error:#}"))?;
        Ok(Next::Play(Game {
            version,
            folder,
            warning: Some(format!("{error:#}")),
        }))
    }

    fn install_latest(&self, files: &Path, progress: &dyn Fn(Download, u64, u64)) -> Result<Next> {
        let agent = agent();
        let release = Release::latest(&agent, &self.url)?;
        let version = release.version();

        let outdated = self
            .own_version
            .as_deref()
            .is_some_and(|own| own != version);
        // Updating to the same version twice would never end.
        if outdated && self.updated.as_deref() != Some(version) {
            let result = release
                .download(&agent, self.launcher_package, files, &|done, total| {
                    progress(Download::Launcher, done, total);
                })
                .and_then(|download| {
                    self.replace_launcher(&download.path().join(file_name("launcher")), files)
                });
            match result {
                Ok(()) => return Ok(Next::Restart(version.to_owned())),
                // An old launcher can still install the game.
                Err(error) => eprintln!("Failed to update the launcher: {error:#}"),
            }
        }

        let folder = release.install(&agent, self.game_package, files, &|done, total| {
            progress(Download::Game, done, total);
        })?;
        remove_others(files, &folder);
        Ok(Next::Play(Game {
            version: version.to_owned(),
            folder,
            warning: None,
        }))
    }

    /// Puts a new launcher in place of the downloaded file, whatever its name is.
    fn replace_launcher(&self, new: &Path, files: &Path) -> Result<()> {
        check_launcher(new)?;
        // Systems let a running program be renamed, but not always overwritten.
        let old = files.join(format!("{OLD_LAUNCHER}{}", std::process::id()));
        fs::rename(&self.launcher, &old).wrap_err("Failed to replace the launcher")?;
        fs::rename(new, &self.launcher).or_else(|error| {
            fs::rename(&old, &self.launcher)?;
            Err(error).wrap_err("Failed to replace the launcher")
        })
    }
}

/// Failures are harmless: the previous launcher may still be closing.
fn remove_old_launchers(files: &Path) {
    for entry in fs::read_dir(files).into_iter().flatten().flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(OLD_LAUNCHER)
        {
            let path = entry.path();
            let _ = if path.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            };
        }
    }
}

#[cfg(test)]
mod tests;
