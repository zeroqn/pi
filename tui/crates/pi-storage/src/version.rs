//! Which version this build is, and whether a newer pi release exists.
//!
//! The release check asks pi's own version endpoint and parses the same JSON shape pi uses. A build
//! that sets `PI_DISABLE_UPDATE` (anything but empty or `0`) never spawns the poll; a runtime
//! `PI_SKIP_VERSION_CHECK` or `PI_OFFLINE` does the same.

use std::sync::Once;
use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Whether this build has a way to reach the network.
pub const TRANSPORT: bool = true;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const LATEST_VERSION_URL: &str = "https://pi.dev/api/latest-version";

/// Set `PI_DISABLE_UPDATE` at build time to anything but empty or `0` to turn off the startup
/// version check, e.g. in distro packages.
pub const UPDATE_DISABLED: bool = !TRANSPORT || is_disable_flag(option_env!("PI_DISABLE_UPDATE"));

/// Kept so a transport cannot forget that an update poll must not outlive a frame by minutes.
pub const TIMEOUTS: (Duration, Duration) = (CONNECT_TIMEOUT, REQUEST_TIMEOUT);

#[derive(Debug)]
pub enum VersionError {
    /// This build cannot reach the network at all.
    Unchecked,
    /// The request did not complete or the response did not carry a version.
    Failed(String),
    /// The server answered with a non-success status.
    Status(u16),
}

impl std::fmt::Display for VersionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unchecked => f.write_str(
                "this build has no HTTP transport, so it cannot check for a newer release",
            ),
            Self::Failed(reason) => write!(f, "could not check for a newer release: {reason}"),
            Self::Status(status) => write!(f, "version check returned HTTP {status}"),
        }
    }
}

impl std::error::Error for VersionError {}

const fn is_disable_flag(value: Option<&str>) -> bool {
    match value {
        Some(v) => !matches!(v.as_bytes(), [] | [b'0']),
        None => false,
    }
}

pub fn is_version(value: &str) -> bool {
    parse_version(value).is_some()
}

fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.split('.');
    Some((
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    ))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(l), Some(c)) if l > c)
}

fn parse_latest(body: &[u8]) -> Result<String, VersionError> {
    let data: serde_json::Value = serde_json::from_slice(body)
        .map_err(|error| VersionError::Failed(error.to_string()))?;
    let version = data
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .ok_or_else(|| VersionError::Failed("response has no version".to_string()))?;
    Ok(version.to_string())
}

/// The latest published pi release for the running `current` version.
pub async fn fetch_latest(current: &str) -> Result<String, VersionError> {
    if !TRANSPORT {
        return Err(VersionError::Unchecked);
    }
    static PROVIDER: Once = Once::new();
    PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .user_agent(format!("pi/{current}"))
        .build()
        .map_err(|error| VersionError::Failed(error.to_string()))?;
    let response = client
        .get(LATEST_VERSION_URL)
        .header("accept", "application/json")
        .send()
        .await
        .map_err(|error| VersionError::Failed(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(VersionError::Status(status.as_u16()));
    }
    let body = response
        .bytes()
        .await
        .map_err(|error| VersionError::Failed(error.to_string()))?;
    parse_latest(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_version_compares_numerically_not_lexically() {
        for (latest, current) in [
            ("0.2.0", "0.1.0"),
            ("1.0.0", "0.9.9"),
            ("0.1.1", "0.1.0"),
            ("0.10.0", "0.9.0"),
        ] {
            assert!(is_newer(latest, current), "{latest} > {current}");
        }
        for (latest, current) in [
            ("0.1.0", "0.1.0"),
            ("0.0.9", "0.1.0"),
            ("abc", "0.1.0"),
            ("1.0.0-rc1", "0.9.0"),
        ] {
            assert!(!is_newer(latest, current), "{latest} !> {current}");
        }
    }

    #[test]
    fn the_disable_flag_reads_the_build_time_variable() {
        assert!(!is_disable_flag(None));
        assert!(!is_disable_flag(Some("")));
        assert!(!is_disable_flag(Some("0")));
        assert!(is_disable_flag(Some("1")));
        assert!(is_disable_flag(Some("true")));
    }

    #[test]
    fn the_latest_release_response_keeps_its_version() {
        let body = br#"{"ok":true,"version":"1.12.0","packageName":"@earendil-works/pi-coding-agent"}"#;
        assert_eq!(parse_latest(body).unwrap(), "1.12.0");
        assert!(matches!(
            parse_latest(br#"{"ok":true}"#),
            Err(VersionError::Failed(_))
        ));
        assert!(matches!(
            parse_latest(b"not json"),
            Err(VersionError::Failed(_))
        ));
    }

    #[test]
    fn this_build_has_a_transport() {
        assert!(TRANSPORT);
        assert!(!UPDATE_DISABLED || is_disable_flag(option_env!("PI_DISABLE_UPDATE")));
    }
}
