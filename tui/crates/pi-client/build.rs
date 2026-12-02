//! Stamps the build with the commit that `rpi --version` prints after the version.
//!
//! A shipped binary has no `.git` beside it, so the hash is resolved once, here, and compiled in as
//! `RPI_COMMIT`. Two sources, in order: the `RPI_COMMIT` environment variable, which `nix/package.nix`
//! sets from the flake's own revision because a nix build has no `.git` to ask, then
//! `git rev-parse --short HEAD` in the tree above this crate. A build with neither — a source tarball —
//! leaves the variable unset, and `--version` prints the version alone rather than a guess.
//!
//! The commit changes without any source file changing, so the stamp would go stale in an incremental
//! build: the git state itself is watched. `HEAD` moves on a checkout and the reflog on a commit, amend or
//! rebase. A path that does not exist is not watched — cargo reruns the script on every build for a
//! missing one.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=RPI_COMMIT");
    if let Some(git_dir) = git_dir() {
        for name in ["HEAD", "logs/HEAD"] {
            let path = git_dir.join(name);
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    if let Some(commit) = stamp() {
        println!("cargo:rustc-env=RPI_COMMIT={commit}");
    }
}

/// The stamp: the environment's answer first, then git's.
fn stamp() -> Option<String> {
    if let Some(value) = std::env::var_os("RPI_COMMIT") {
        let value = value.to_string_lossy();
        let value = value.trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    let output = git(["rev-parse", "--short", "HEAD"])?;
    let commit = output.trim();
    (!commit.is_empty()).then(|| commit.to_string())
}

/// The repository's git directory, which a worktree's `.git` file only names.
fn git_dir() -> Option<PathBuf> {
    git(["rev-parse", "--absolute-git-dir"]).map(|dir| PathBuf::from(dir.trim()))
}

fn git<const N: usize>(args: [&str; N]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}
