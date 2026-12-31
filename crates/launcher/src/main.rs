//! Downloads the latest release of the game when needed, then starts it.

mod install;

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use eyre::{Result, WrapErr, eyre};

const LATEST_RELEASE: &str =
    "https://api.github.com/repos/allioux/vulkan-playground/releases/latest";

#[cfg(target_os = "windows")]
const PACKAGE: &str = "viewer-windows-x86_64.zip";
#[cfg(target_os = "macos")]
const PACKAGE: &str = "viewer-macos.zip";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const PACKAGE: &str = "viewer-linux-x86_64.zip";

fn main() {
    if let Err(error) = run() {
        report(&format!("{error:#}"));
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let game = install::update(LATEST_RELEASE, PACKAGE, &data_directory()?, &announce)?;
    start(&game.join("viewer"))
}

fn data_directory() -> Result<PathBuf> {
    let variable = |name| env::var_os(name).filter(|value| !value.is_empty());
    let home = || variable("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "windows") {
        variable("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else {
        variable("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".local/share")))
    };
    Ok(base
        .ok_or_else(|| eyre!("Cannot find the folder for application data"))?
        .join("vulkan-viewer"))
}

fn start(directory: &Path) -> Result<()> {
    let mut command = if cfg!(target_os = "windows") {
        Command::new(directory.join("viewer.exe"))
    } else if cfg!(target_os = "macos") {
        let mut open = Command::new("/usr/bin/open");
        open.arg(directory.join("Viewer.app"));
        open
    } else {
        Command::new(directory.join("viewer"))
    };
    command.current_dir(directory);
    // Replacing the launcher keeps the game's errors visible in the terminal.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec()).wrap_err("Failed to start the game")
    }
    #[cfg(not(unix))]
    {
        command.spawn().wrap_err("Failed to start the game")?;
        Ok(())
    }
}

/// Tells the player that a download starts. A macOS application has no terminal.
fn announce(message: &str) {
    println!("{message}");
    #[cfg(target_os = "macos")]
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv", "-e"])
        .arg("display notification (item 1 of argv) with title \"Viewer\"")
        .args(["-e", "end run", message])
        .status();
}

fn report(message: &str) {
    eprintln!("\nThe game could not be started.\n{message}");
    #[cfg(target_os = "macos")]
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("The game could not be started")
        .set_description(message)
        .show();
    // The window closes with the program, so give the player time to read.
    #[cfg(target_os = "windows")]
    {
        eprintln!("\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}
