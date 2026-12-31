//! These tests use shell scripts as programs.
#![cfg(all(unix, not(target_os = "macos")))]

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use sha2::{Digest, Sha256};
use zip::write::{SimpleFileOptions, ZipWriter};

use super::*;

const OFFLINE: &str = "http://127.0.0.1:1/latest";

fn package(file: &str, content: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().unix_permissions(0o755);
    zip.start_file(file, options).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn sha256(data: &[u8]) -> String {
    let hash = Sha256::digest(data);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A launcher that runs, and says which version it is.
fn launcher(tag: &str) -> String {
    format!("#!/bin/sh\nexit 0 # {tag}\n")
}

fn serve(tag: &str, damaged: bool) -> String {
    serve_with(tag, damaged, &launcher(tag))
}

/// Serves one release: `/latest` describes it, and other paths are its packages.
fn serve_with(tag: &str, damaged: bool, launcher: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let packages = [
        ("game.zip", package("demo/demo", tag)),
        ("launcher.zip", package("launcher", launcher)),
    ];
    let assets: Vec<_> = packages
        .iter()
        .map(|(name, data)| {
            let digest = sha256(if damaged { b"other" } else { data });
            serde_json::json!({
                "name": name,
                "size": data.len(),
                "digest": format!("sha256:{digest}"),
                "browser_download_url": format!("{address}/{name}"),
            })
        })
        .collect();
    let release = serde_json::json!({ "tag_name": tag, "assets": assets }).to_string();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let body = packages
                .iter()
                .find(|(name, _)| request.contains(name))
                .map_or(release.as_bytes(), |(_, data)| data);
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

/// A folder in which a player has saved the launcher under a name of their choice.
struct Player(PathBuf);

impl Player {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let index = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("launcher-test-{}-{index}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("my demo"), "downloaded").unwrap();
        Self(folder)
    }

    fn settings(&self, url: &str, own_version: Option<&str>) -> Settings {
        Settings {
            url: url.to_owned(),
            game_package: "game.zip",
            launcher_package: "launcher.zip",
            launcher: self.0.join("my demo"),
            own_version: own_version.map(str::to_owned),
            updated: None,
        }
    }

    fn launcher(&self) -> String {
        fs::read_to_string(self.0.join("my demo")).unwrap()
    }

    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).into_iter().flatten();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn files(&self) -> Vec<String> {
        Self::names(&self.0.join("demo-files"))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn play(settings: &Settings) -> Game {
    match settings.prepare(&|_, _, _| {}).unwrap() {
        Next::Play(game) => game,
        next => panic!("{next:?}"),
    }
}

fn restart(settings: &Settings) -> String {
    match settings.prepare(&|_, _, _| {}).unwrap() {
        Next::Restart(version) => version,
        next => panic!("{next:?}"),
    }
}

#[test]
fn installs_and_updates_the_game_and_works_offline() {
    let player = Player::new();
    let steps = RefCell::new(Vec::new());
    let settings = player.settings(&serve("v1", false), None);
    settings
        .prepare(&|download, done, total| steps.borrow_mut().push((download, done, total)))
        .unwrap();
    let steps = steps.into_inner();
    assert_eq!(steps[0].1, 0);
    let last = steps.last().unwrap();
    assert!(last.0 == Download::Game && last.1 == last.2);

    let game = play(&settings);
    let program = game.folder.join("demo/demo");
    assert_eq!(fs::read_to_string(&program).unwrap(), "v1");
    {
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(program.metadata().unwrap().permissions().mode() & 0o100, 0);
    }

    let game = play(&player.settings(&serve("v2", false), None));
    assert_eq!((game.version.as_str(), &game.warning), ("v2", &None));
    // Everything stays next to the launcher, and nothing old remains.
    assert_eq!(player.files(), ["current", "v2"]);
    assert_eq!(Player::names(&player.0), ["demo-files", "my demo"]);

    let offline = play(&player.settings(OFFLINE, None));
    assert_eq!(offline.folder, game.folder);
    assert!(offline.warning.is_some());
}

#[test]
fn rejects_damaged_downloads_and_unsafe_names() {
    let player = Player::new();
    let failure = |url: &str| player.settings(url, None).prepare(&|_, _, _| {}).is_err();
    assert!(failure(&serve("v1", true)));
    assert!(player.files().is_empty());
    for tag in ["../v1", "..", "a/b", "current", ""] {
        assert!(failure(&serve(tag, false)), "{tag}");
    }
    assert!(failure(OFFLINE));
}

#[test]
fn a_new_launcher_replaces_the_downloaded_file() {
    let player = Player::new();
    let url = serve("v2", false);
    assert_eq!(restart(&player.settings(&url, Some("v1"))), "v2");
    assert_eq!(player.launcher(), launcher("v2"));

    let game = play(&player.settings(&url, Some("v2")));
    assert_eq!(game.version, "v2");
    assert_eq!(player.files(), ["current", "v2"]);
    assert_eq!(Player::names(&player.0), ["demo-files", "my demo"]);
}

#[test]
fn an_unusable_launcher_is_not_installed() {
    for broken in ["#!/bin/sh\nexit 1\n", "#!/missing\n", ""] {
        let player = Player::new();
        let settings = player.settings(&serve_with("v2", false, broken), Some("v1"));
        // The game is still updated.
        assert_eq!(play(&settings).version, "v2");
        assert_eq!(player.launcher(), "downloaded");
        assert_eq!(player.files(), ["current", "v2"]);
    }
}

#[test]
fn a_mislabelled_launcher_does_not_restart_forever() {
    let player = Player::new();
    let mut settings = player.settings(&serve("v2", false), Some("v1"));
    settings.updated = Some(restart(&settings));
    play(&settings);
}
