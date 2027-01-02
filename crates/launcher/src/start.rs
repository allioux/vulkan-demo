use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use eyre::{Result, WrapErr, ensure};

/// Makes a launcher exit immediately, which proves that it can run on this computer.
pub(crate) const CHECK: &str = "--check";
/// Precedes the version that an updated launcher was just installed from.
pub(crate) const UPDATED: &str = "--updated";

/// Adds the ending that programs have on this system.
pub(crate) fn file_name(name: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("{name}.app")
    } else {
        format!("{name}{}", std::env::consts::EXE_SUFFIX)
    }
}

pub(crate) fn game(folder: &Path, map: &str) -> Result<()> {
    open(&program(folder), &["--map", map]).wrap_err("Failed to start the game")
}

fn program(folder: &Path) -> PathBuf {
    folder.join("demo").join(file_name("demo"))
}

/// Without a connection, the installed game may be older than some maps.
pub(crate) fn has_map(folder: &Path, map: &str) -> bool {
    let assets = if cfg!(target_os = "macos") {
        program(folder).join("Contents/Resources/assets")
    } else {
        folder.join("demo/assets")
    };
    assets.join(map).with_extension("glb").is_file()
}

pub(crate) fn launcher(path: &Path, version: &str) -> Result<()> {
    open(path, &[UPDATED, version]).wrap_err("Failed to start the new launcher")
}

pub(crate) fn check_launcher(path: &Path) -> Result<()> {
    let program = if cfg!(target_os = "macos") {
        path.join("Contents/MacOS/launcher")
    } else {
        PathBuf::from(path)
    };
    let status = Command::new(program)
        .arg(CHECK)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .wrap_err("The new launcher does not run on this computer")?;
    ensure!(
        status.success(),
        "The new launcher does not run on this computer"
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn open(application: &Path, arguments: &[&str]) -> Result<()> {
    let status = Command::new("/usr/bin/open")
        .arg("-n")
        .arg(application)
        .arg("--args")
        .args(arguments)
        .status()?;
    ensure!(status.success(), "macOS could not open the application");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn open(program: &Path, arguments: &[&str]) -> Result<()> {
    let mut command = Command::new(program);
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    command.args(arguments).spawn()?;
    Ok(())
}
