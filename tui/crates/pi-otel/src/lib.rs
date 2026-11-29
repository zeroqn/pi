//! A no-op telemetry surface.
//!
//! pi has no OpenTelemetry: pi's RPC carries no span, metric or session-origin event, and nothing on the
//! wire says where a session came from. So this crate is deliberately empty of machinery and the calls
//! carry the client's own meaning only: they exist because the carried call sites ask a question the
//! client can answer locally (a session started, and how it came to exist), and a future exporter would
//! attach there rather than in the widgets.

pub mod emit {
    /// A session that began from nothing: startup, `/new`, or a fork's copy.
    ///
    /// pi's RPC has one session per child process and no "origin" field, so this is the client's word for
    /// a state it can see (there is no stored transcript to resume from), not a value the host sent.
    pub const START_FRESH: &str = "fresh";

    /// Record that a session began. Inert: see the module docs.
    pub fn session_started(_origin: &str, _session_id: Option<&str>) {}
}
