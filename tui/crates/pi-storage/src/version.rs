//! Which version this build is, and whether a newer one exists.
//!
//! The comparison is real and is what the status bar shows. The *fetch* is not:
//! this crate carries no HTTP client, and the workspace resolves no TLS stack at
//! all, so there is no transport to ask GitHub with. Rather than grow a
//! dependency for one background poll, the release check is compiled out —
//! [`UPDATE_DISABLED`] is true — and [`fetch_latest`] refuses out loud. Wire a
//! transport here and flip [`TRANSPORT`] to `true` when the client gets one.
//!
//! Set `PI_DISABLE_UPDATE` at build time to anything but empty or `0` to keep a
//! distribution package from ever checking, exactly as `MAKI_DISABLE_UPDATE`
//! did.

use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Whether this build has a way to reach the network. `false` today, see the
/// module docs: the client has no TLS client to spend on an update poll.
pub const TRANSPORT: bool = false;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Set `PI_DISABLE_UPDATE` at build time to anything but empty or `0` to turn
/// off the startup version check, e.g. in distro packages.
pub const UPDATE_DISABLED: bool = !TRANSPORT || is_disable_flag(option_env!("PI_DISABLE_UPDATE"));

/// Kept so a transport, once wired, cannot forget that an update poll must not
/// outlive a frame by minutes.
pub const TIMEOUTS: (Duration, Duration) = (CONNECT_TIMEOUT, REQUEST_TIMEOUT);

#[derive(Debug)]
pub enum VersionError {
    /// This build cannot reach the network at all.
    Unchecked,
}

impl std::fmt::Display for VersionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unchecked => f.write_str(
                "this build has no HTTP transport, so it cannot check for a newer release",
            ),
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

pub fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Option<(u32, u32, u32)> {
        let mut it = s.split('.');
        Some((
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
        ))
    };
    matches!((parse(latest), parse(current)), (Some(l), Some(c)) if l > c)
}

/// The latest published release, or the reason there is no answer. Refuses
/// today: see the module docs.
pub async fn fetch_latest() -> Result<String, VersionError> {
    Err(VersionError::Unchecked)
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
    fn the_check_refuses_rather_than_inventing_a_version() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        assert!(matches!(
            runtime.block_on(fetch_latest()),
            Err(VersionError::Unchecked)
        ));
        const {
            assert!(
                UPDATE_DISABLED,
                "nothing may spawn a poll with no transport"
            )
        };
    }
}
