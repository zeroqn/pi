//! Where the client keeps its files.
//!
//! The layout is the XDG one, and every path is derived from `HOME` and the
//! `XDG_*` variables *at call time* rather than cached in a `LazyLock`: a test
//! that points `HOME` somewhere else has to re-point all of it, and pi-client's
//! own tests do exactly that. Nothing here is expensive, so the cache maki kept
//! bought a stale answer in the one case that matters (a test) and nothing in
//! the others.
//!
//! macOS follows the same XDG layout instead of `~/Library/...`: the client's
//! only macOS-specific code is stderr muting, and one layout for every unix is
//! one fewer thing to get wrong.
//!
//! The one exception is [`config_dir`]: the client's own settings, themes and
//! commands live under pi's agent directory, in `rpi/`, so a machine that runs
//! both clients keeps one tree of user files (`~/.pi/agent`) instead of a second
//! XDG one. `$PI_CODING_AGENT_DIR` moves that tree, as it does for pi.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::StateDir;

const APP_NAME: &str = "pi";
const CLIENT_DIR: &str = "rpi";
const PROJECTS_DIR: &str = "projects";
pub(crate) const GIT_MARKER: &str = ".git";
const UNNAMED_PROJECT: &str = "root";
const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;
const XDG_STATE_HOME: &str = "XDG_STATE_HOME";

/// Every base directory one process resolves to. Separate from the accessors so
/// the relative-to-home fallbacks are decided in one place.
struct Dirs {
    state: PathBuf,
    logs: PathBuf,
}

/// Lexical path normalization that never hits the filesystem.
///
/// Returns an absolute path with `..` and `.` components resolved, but without
/// calling `canonicalize`. This means no `\\?\` prefix on Windows and no
/// symlink resolution. Use this for display, logging, and scope matching.
pub fn normalize_path(path: &Path) -> PathBuf {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_abs_path(&abs)
}

fn normalize_abs_path(abs: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in abs.components() {
        match component {
            Component::ParentDir => {
                // Only pop if the trailing component is a normal directory,
                // never a root or prefix.
                if let Some(Component::Normal(_)) = result.components().next_back() {
                    result.pop();
                }
            }
            Component::CurDir => {}
            other => result.push(other.as_os_str()),
        }
    }
    result
}

/// Canonicalize a path (resolving symlinks) but strip the `\\?\` prefix
/// Windows adds, falling back to [`normalize_path`] for a path that does not
/// exist yet. The result is the identity of a folder for display and for the
/// trust store: one spelling per folder, whatever symlink it was reached
/// through.
pub fn canonicalize_clean(path: &Path) -> PathBuf {
    match fs::canonicalize(path) {
        Ok(canon) => strip_windows_extended_prefix(&canon),
        Err(_) => normalize_path(path),
    }
}

/// Per-project state, laid out exactly like the memory plugin's
/// `projects/<id>/` so both land in one folder: the project is the nearest
/// ancestor of `cwd` holding a `.git`, else `cwd` itself, taken as spelled.
///
/// The nearest `.git` is what makes one history serve every directory of a
/// checkout: `cd src && up` must recall what was typed at the repo root.
pub fn project_dir(state: &StateDir, cwd: &Path) -> PathBuf {
    let root = cwd
        .ancestors()
        .find(|dir| dir.join(GIT_MARKER).exists())
        .unwrap_or(cwd);
    state.path().join(PROJECTS_DIR).join(project_id(root))
}

fn project_id(root: &Path) -> String {
    let name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(UNNAMED_PROJECT);
    let hash = fnv1a_64(root.as_os_str().as_encoded_bytes());
    format!("{name}-{hash:016x}")
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET_BASIS, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

/// Strip the `\\?\` prefix that Windows `canonicalize` adds, using the Rust
/// `Prefix` enum for correct WTF-8 handling (no `.to_str()` lossy conversion).
///
/// **Contract**: the result is for display, logging, and scope matching only.
/// Do not pass it to Win32 filesystem APIs if the path exceeds 260 characters
/// (the `\\?\` prefix is what bypasses that limit).
#[cfg(windows)]
fn strip_windows_extended_prefix(canon: &Path) -> PathBuf {
    use std::path::Prefix;

    let mut components = canon.components();
    let Some(Component::Prefix(pfx)) = components.next() else {
        return canon.to_path_buf();
    };
    let rest = components.as_path();
    match pfx.kind() {
        Prefix::VerbatimDisk(drive) => PathBuf::from(format!("{}:", drive as char)).join(rest),
        Prefix::VerbatimUNC(server, share) => {
            let mut base = PathBuf::from(r"\\");
            base.push(server);
            base.push(share);
            base.join(rest)
        }
        _ => canon.to_path_buf(),
    }
}

#[cfg(not(windows))]
fn strip_windows_extended_prefix(canon: &Path) -> PathBuf {
    canon.to_path_buf()
}

/// An XDG variable, honoured only when absolute: the spec says a relative value
/// is invalid and must be ignored, and joining one onto nothing would leave the
/// state dir relative to whatever directory the client happened to start in.
fn xdg(var: &str) -> Option<PathBuf> {
    let value = std::env::var_os(var)?;
    let path = PathBuf::from(value);
    path.is_absolute().then_some(path)
}

fn dirs() -> Option<Dirs> {
    #[cfg(not(windows))]
    {
        let home = home()?;
        let state_base = xdg(XDG_STATE_HOME).unwrap_or_else(|| home.join(".local").join("state"));
        // Logs sit beside the state directory's base rather than inside it,
        // which keeps them out of a per-app tree a backup is meant to carry.
        let logs = state_base
            .parent()
            .map(|parent| parent.join("logs").join(APP_NAME))
            .unwrap_or_else(|| state_base.join(APP_NAME));
        Some(Dirs {
            state: state_base.join(APP_NAME),
            logs,
        })
    }
    #[cfg(windows)]
    {
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let data = roaming?;
        let local = local.unwrap_or_else(|| data.clone());
        Some(Dirs {
            state: local.join(APP_NAME),
            logs: local.join(APP_NAME).join("logs"),
        })
    }
}

fn err() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "cannot determine base directories",
    )
}

fn ensure(path: &Path) -> Result<PathBuf, std::io::Error> {
    fs::create_dir_all(path)?;
    Ok(path.to_path_buf())
}

/// rpi's own directory: `<agent-dir>/rpi`, holding `config.toml`, `themes/` and `commands/`. Beside
/// pi's `settings.json` and `sessions/` rather than in a config tree of its own, so one directory is
/// the whole of a machine's user-side setup. The agent directory is [`pi_sessions::agent_dir`]'s: the
/// picker already resolves it, and `$PI_CODING_AGENT_DIR` has to mean the same thing in both.
pub fn config_dir() -> Result<PathBuf, std::io::Error> {
    let dir = crate::pi_sessions::agent_dir()
        .ok_or_else(err)?
        .join(CLIENT_DIR);
    ensure(&dir)
}

pub fn state_dir() -> Result<PathBuf, std::io::Error> {
    let dirs = dirs().ok_or_else(err)?;
    ensure(&dirs.state)
}

pub fn logs_dir() -> Result<PathBuf, std::io::Error> {
    let dirs = dirs().ok_or_else(err)?;
    ensure(&dirs.logs)
}

pub fn home() -> Option<PathBuf> {
    #[cfg(windows)]
    let var = "USERPROFILE";
    #[cfg(not(windows))]
    let var = "HOME";
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}
