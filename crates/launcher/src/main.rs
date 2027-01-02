//! Keeps the game and itself up to date, and starts the game.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
mod location;
mod maps;
mod start;
mod update;
mod window;

use std::env;
use std::sync::Arc;

use eyre::{Result, WrapErr};
use update::{Next, Settings};

/// The repository's number stays the same when the repository or its owner is renamed, and
/// nobody else can take it over.
const LATEST_RELEASE: &str = "https://api.github.com/repositories/846109241/releases/latest";

#[cfg(target_os = "windows")]
const PACKAGES: [&str; 2] = ["demo-windows.zip", "launcher-windows.exe"];
#[cfg(target_os = "macos")]
const PACKAGES: [&str; 2] = ["demo-macos.zip", "launcher-macos.zip"];
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const PACKAGES: [&str; 2] = ["demo-linux.zip", "launcher-linux.zip"];

fn main() -> Result<()> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == start::CHECK) {
        return Ok(());
    }
    let updated = arguments
        .iter()
        .position(|argument| argument == start::UPDATED)
        .and_then(|index| arguments.get(index + 1).cloned());
    let [game_package, launcher_package] = PACKAGES;
    let settings = Arc::new(Settings {
        url: release_url(),
        game_package,
        launcher_package,
        launcher: location::launcher().wrap_err("Failed to find the launcher")?,
        // The release workflow sets this variable.
        own_version: option_env!("RELEASE_TAG")
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned),
        updated,
    });

    if let Err(error) = window::show(Arc::clone(&settings)) {
        // The game may still work where the window does not.
        eprintln!("Continuing without a window: {error}");
        match settings.prepare(&|_, _, _| {})? {
            Next::Play(game) => start::game(&game.folder, maps::MAPS[0].name)?,
            Next::Restart(version) => start::launcher(&settings.launcher, &version)?,
        }
    }
    Ok(())
}

/// Local builds can test updates against another server.
fn release_url() -> String {
    let test_url = cfg!(debug_assertions).then(|| env::var("LAUNCHER_TEST_URL").ok());
    test_url
        .flatten()
        .unwrap_or_else(|| LATEST_RELEASE.to_owned())
}
