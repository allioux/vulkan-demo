use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use eyre::{Result, bail, eyre};

pub(crate) const USAGE: &str = "\
Usage: demo [--map] [MAP]

MAP is a bundled map name, such as `dream_garden`, or a path to a .glb/.gltf file.

Options:
  -m, --map <MAP>  Map to load [default: dream_garden]
  -h, --help       Print this help";

const DEFAULT_MAP: &str = "dream_garden";
const MAP_EXTENSIONS: [&str; 2] = ["glb", "gltf"];

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Help,
    View(PathBuf),
}

/// Parses the arguments that follow the program name.
pub(crate) fn parse(
    arguments: impl IntoIterator<Item = OsString>,
    assets: &Path,
) -> Result<Command> {
    let mut arguments = arguments.into_iter();
    let mut map = None;
    while let Some(argument) = arguments.next() {
        let value = match argument.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("-m" | "--map") => arguments
                .next()
                .ok_or_else(|| eyre!("--map requires a value\n\n{USAGE}"))?,
            Some(text) if text.starts_with("--map=") => text["--map=".len()..].into(),
            Some(text) if text.starts_with('-') => bail!("Unknown option {text}\n\n{USAGE}"),
            _ => argument,
        };
        if map.replace(value).is_some() {
            bail!("Only one map can be loaded\n\n{USAGE}");
        }
    }
    let map = map.unwrap_or_else(|| DEFAULT_MAP.into());
    resolve(Path::new(&map), assets).map(Command::View)
}

/// A bare name refers to a bundled map; anything else is a path.
fn resolve(map: &Path, assets: &Path) -> Result<PathBuf> {
    if map.is_file() || map.extension().is_some() || map.components().count() != 1 {
        return Ok(map.to_owned());
    }
    MAP_EXTENSIONS
        .iter()
        .map(|extension| assets.join(map).with_extension(extension))
        .find(|path| path.is_file())
        .ok_or_else(|| {
            eyre!(
                "Unknown map `{}`; bundled maps: {}",
                map.display(),
                bundled_maps(assets).join(", ")
            )
        })
}

fn bundled_maps(assets: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(assets)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|found| MAP_EXTENSIONS.iter().any(|known| found == *known))
        })
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")
    }

    fn run(arguments: &[&str]) -> Result<Command> {
        parse(arguments.iter().map(OsString::from), &assets())
    }

    #[test]
    fn defaults_to_dream_garden() {
        let expected = Command::View(assets().join("dream_garden.glb"));
        assert_eq!(run(&[]).unwrap(), expected);
    }

    #[test]
    fn resolves_bundled_names_in_every_form() {
        let expected = Command::View(assets().join("reactor_painted_lightmapped.glb"));
        for arguments in [
            &["--map", "reactor_painted_lightmapped"][..],
            &["-m", "reactor_painted_lightmapped"],
            &["--map=reactor_painted_lightmapped"],
            &["reactor_painted_lightmapped"],
        ] {
            assert_eq!(run(arguments).unwrap(), expected);
        }
    }

    #[test]
    fn passes_paths_through() {
        for path in ["maps/custom.glb", "custom.glb", "/tmp/custom"] {
            assert_eq!(run(&["--map", path]).unwrap(), Command::View(path.into()));
        }
    }

    #[test]
    fn rejects_invalid_arguments() {
        for arguments in [&["--map"][..], &["--level", "a"], &["a.glb", "b.glb"]] {
            assert!(run(arguments).is_err());
        }
        let error = run(&["--map", "missing"]).unwrap_err().to_string();
        assert!(error.contains("reactor"), "{error}");
    }

    #[test]
    fn recognizes_help() {
        assert_eq!(run(&["--help"]).unwrap(), Command::Help);
    }
}
