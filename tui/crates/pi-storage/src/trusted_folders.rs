//! The identity of a folder a trust answer is about.
//!
//! Folder trust asks "may this directory's shared config run code in this
//! session?", and the answer is stored against *a folder*, so it needs one name
//! per folder: a path that survives a symlink, a trailing slash, a `..` or a
//! relative spelling. [`CanonicalFolder`] is that name, and the only way to get
//! one is [`CanonicalFolder::resolve`], which has to see the directory to prove
//! it.
//!
//! The store that keeps the answers — the document, the lock, the migration that
//! decides which project roots predate the question — is not here. It reads the
//! gated files a folder ships and the project-root rule, both of which belong to
//! `pi-config`, so it lives above this crate; storage only supplies the name.

use std::fs;
use std::path::{Path, PathBuf};

use crate::paths::canonicalize_clean;

/// A folder, spelled one way: symlinks resolved, no `..`, no trailing slash.
/// Equality is the answer to "did the user already answer about this folder",
/// so two spellings of one directory must never compare unequal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanonicalFolder {
    path: PathBuf,
    /// The same folder as the string the trust document stores, checked here so
    /// a path that cannot be written into a JSON line is refused before it is
    /// asked about.
    entry: String,
}

impl CanonicalFolder {
    pub fn resolve(path: &Path) -> Result<Self, TrustedFoldersError> {
        let metadata = fs::metadata(path).map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                TrustedFoldersError::Missing {
                    path: path.to_path_buf(),
                }
            } else {
                TrustedFoldersError::Io {
                    path: path.to_path_buf(),
                    source,
                }
            }
        })?;
        if !metadata.is_dir() {
            return Err(TrustedFoldersError::NotDirectory {
                path: path.to_path_buf(),
            });
        }

        let canonical = fs::canonicalize(path).map_err(|source| TrustedFoldersError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let canonical = canonicalize_clean(&canonical);
        let entry = path_entry(&canonical)?;
        Ok(Self {
            path: canonical,
            entry,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The folder as the trust document stores it.
    pub fn as_str(&self) -> &str {
        &self.entry
    }
}

#[derive(Debug)]
pub enum TrustedFoldersError {
    Missing {
        path: PathBuf,
    },
    NotDirectory {
        path: PathBuf,
    },
    NonUtf8 {
        path: PathBuf,
    },
    ControlCharacter {
        path: PathBuf,
    },
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl std::fmt::Display for TrustedFoldersError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing { path } => write!(f, "trusted folder does not exist: {path:?}"),
            Self::NotDirectory { path } => {
                write!(f, "trusted folder is not a directory: {path:?}")
            }
            Self::NonUtf8 { path } => {
                write!(f, "trusted folder path is not valid UTF-8: {path:?}")
            }
            Self::ControlCharacter { path } => {
                write!(
                    f,
                    "trusted folder path contains a control character: {path:?}"
                )
            }
            Self::Io { path, source } => {
                write!(
                    f,
                    "cannot access trusted folder state at {path:?}: {source}"
                )
            }
        }
    }
}

impl std::error::Error for TrustedFoldersError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// A path the trust document can hold: text, with nothing in it that would make
/// a terminal do something when a listing prints it back.
fn path_entry(path: &Path) -> Result<String, TrustedFoldersError> {
    let Some(text) = path.to_str() else {
        return Err(TrustedFoldersError::NonUtf8 {
            path: path.to_path_buf(),
        });
    };
    if text.chars().any(char::is_control) {
        return Err(TrustedFoldersError::ControlCharacter {
            path: path.to_path_buf(),
        });
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pi-storage-trust-{}-{}",
            std::process::id(),
            crate::random_token()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_folder_resolves_to_its_canonical_spelling() {
        let dir = temp_dir();
        fs::create_dir(dir.join("sub")).unwrap();
        let spelled = dir.join("sub").join("..");
        let folder = CanonicalFolder::resolve(&spelled).unwrap();
        assert_eq!(folder.path(), fs::canonicalize(&dir).unwrap());
        assert_eq!(
            folder,
            CanonicalFolder::resolve(&dir).unwrap(),
            "two spellings of one folder are one answer"
        );
    }

    #[test]
    fn a_missing_or_file_path_is_refused() {
        let dir = temp_dir();
        let missing = dir.join("nope");
        assert!(matches!(
            CanonicalFolder::resolve(&missing),
            Err(TrustedFoldersError::Missing { .. })
        ));
        let file = dir.join("file");
        fs::write(&file, "x").unwrap();
        assert!(matches!(
            CanonicalFolder::resolve(&file),
            Err(TrustedFoldersError::NotDirectory { .. })
        ));
    }
}
