//! Finds the maps and sounds that belong to the program.

use std::path::{Path, PathBuf};

/// Packaged builds keep their assets near the program. Builds made with Cargo use the
/// source directory.
pub(crate) fn directory() -> PathBuf {
    std::env::current_exe()
        .and_then(|program| program.canonicalize())
        .ok()
        .and_then(|program| packaged(&program))
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"))
}

fn packaged(program: &Path) -> Option<PathBuf> {
    let directory = program.parent()?;
    // macOS applications keep the program in `Contents/MacOS`.
    [
        directory.join("assets"),
        directory.join("../Resources/assets"),
    ]
    .into_iter()
    .find(|assets| assets.is_dir())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn finds_packaged_assets_in_both_layouts() {
        let root = std::env::temp_dir().join(format!("viewer-assets-{}", std::process::id()));
        let flat = root.join("flat");
        let bundle = root.join("Viewer.app/Contents");
        fs::create_dir_all(flat.join("assets")).unwrap();
        fs::create_dir_all(bundle.join("MacOS")).unwrap();
        fs::create_dir_all(bundle.join("Resources/assets")).unwrap();

        let found_flat = packaged(&flat.join("viewer"));
        let found_bundle = packaged(&bundle.join("MacOS/viewer"));
        let missing = packaged(&root.join("viewer"));
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(found_flat, Some(flat.join("assets")));
        assert_eq!(found_bundle, Some(bundle.join("MacOS/../Resources/assets")));
        assert_eq!(missing, None);
    }
}
