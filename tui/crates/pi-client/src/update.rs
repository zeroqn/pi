use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use pi_storage::version;

use crate::driver::host::HostConfig;

static CURRENT_HOST: OnceLock<String> = OnceLock::new();
static LATEST: OnceLock<String> = OnceLock::new();

pub use version::{CURRENT, is_newer};

/// The running pi host's version once the probe answered, else the client's build version.
pub fn current_version() -> &'static str {
    CURRENT_HOST
        .get()
        .map(String::as_str)
        .unwrap_or(version::CURRENT)
}

pub fn latest_version() -> Option<&'static str> {
    LATEST.get().map(|s| s.as_str())
}

/// The command that asks the host for its version: the same argv line with its RPC mode suffix
/// replaced by `--version`.
fn version_argv(config: &HostConfig) -> Option<Vec<String>> {
    if config.replay.is_some() {
        return None;
    }
    let mode = config.argv.iter().position(|arg| arg == "--mode")?;
    if config.argv.get(mode + 1).map(String::as_str) != Some("rpc") {
        return None;
    }
    let mut argv = config.argv[..mode].to_vec();
    argv.push("--version".to_string());
    Some(argv)
}

async fn host_version(config: &HostConfig) -> Option<String> {
    let argv = version_argv(config)?;
    let mut command = tokio::process::Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(cwd) = &config.cwd {
        command.current_dir(cwd);
    }
    for (key, value) in &config.env {
        command.env(key, value);
    }
    let output = tokio::time::timeout(Duration::from_secs(5), command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let version = stdout.lines().next()?.trim();
    version::is_version(version).then(|| version.to_string())
}

fn skip_from_env() -> bool {
    ["PI_SKIP_VERSION_CHECK", "PI_OFFLINE"].iter().any(|name| {
        std::env::var(name).is_ok_and(|value| !matches!(value.as_str(), "" | "0"))
    })
}

pub fn spawn_check() {
    if version::UPDATE_DISABLED || skip_from_env() {
        return;
    }
    let config = HostConfig::from_env();
    tokio::spawn(async move {
        let Some(current) = host_version(&config).await else {
            return;
        };
        let _ = CURRENT_HOST.set(current.clone());
        match version::fetch_latest(&current).await {
            Ok(latest) if is_newer(&latest, &current) => {
                let _ = LATEST.set(latest);
            }
            Ok(_) => {}
            Err(error) => {
                tracing::debug!(%error, "update check failed");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_probe_keeps_the_host_prefix_and_drops_rpc_mode() {
        let config = HostConfig {
            argv: vec![
                "nix".to_string(),
                "develop".to_string(),
                "-c".to_string(),
                "pi".to_string(),
                "--mode".to_string(),
                "rpc".to_string(),
            ],
            ..HostConfig::default()
        };
        assert_eq!(
            version_argv(&config),
            Some(vec![
                "nix".to_string(),
                "develop".to_string(),
                "-c".to_string(),
                "pi".to_string(),
                "--version".to_string(),
            ])
        );
    }

    #[test]
    fn a_replay_or_a_host_without_rpc_mode_is_not_probed() {
        let replay = HostConfig {
            replay: Some("fixture.jsonl".into()),
            ..HostConfig::default()
        };
        assert_eq!(version_argv(&replay), None);
        let custom = HostConfig {
            argv: vec!["my-host".to_string()],
            ..HostConfig::default()
        };
        assert_eq!(version_argv(&custom), None);
    }
}
