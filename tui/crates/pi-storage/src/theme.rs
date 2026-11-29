//! The theme the next start opens with.
//!
//! Written straight rather than atomically: losing a theme name costs a choice
//! the user can repeat in two keystrokes, and the file is one word, so the
//! window where a crash could truncate it is not worth a temp file.

use std::fs;

use tracing::warn;

use crate::StateDir;

const THEME_FILE: &str = "theme";

pub fn persist_theme_name(dir: &StateDir, name: &str) {
    if let Err(e) = fs::write(dir.path().join(THEME_FILE), name) {
        warn!(error = %e, "failed to persist theme name");
    }
}

pub fn read_theme_name(dir: &StateDir) -> Option<String> {
    let name = fs::read_to_string(dir.path().join(THEME_FILE)).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn theme_persistence_round_trip() {
        let path: PathBuf = std::env::temp_dir().join(format!(
            "pi-storage-theme-{}-{}",
            std::process::id(),
            crate::random_token()
        ));
        fs::create_dir_all(&path).unwrap();
        let dir = StateDir::from_path(path.clone());

        assert!(read_theme_name(&dir).is_none());
        persist_theme_name(&dir, "gruvbox");
        assert_eq!(read_theme_name(&dir).as_deref(), Some("gruvbox"));
        fs::write(path.join(THEME_FILE), "  \n").unwrap();
        assert!(read_theme_name(&dir).is_none());
    }
}
