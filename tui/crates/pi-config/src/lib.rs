//! Client configuration: the decisions a pi TUI makes for itself.
//!
//! The split this crate is built on is "who keeps this state". pi's RPC owns the session, the model, the
//! thinking level, the tools and the permissions it enforces; a client that spawns `pi --mode rpc` owns
//! pixels, byte limits and the answers pi cannot ask for in RPC mode. Only the second group is here.
//!
//! - [`ui`] (re-exported flat) is the renderer's settings: theme, thinking-collapse depth, per-tool
//!   output length, notification method, clock format — plus [`UiConfig::load`], the TOML reader.
//! - [`permissions`] is the vocabulary of an approval prompt: [`ToolKey`] (pi's own tool names,
//!   `mcp__server__tool` included), [`Effect`], [`PermissionRule`], [`PermissionsConfig`].
//! - [`models`] is [`ModelPolicy`]: the specs this client will offer in its picker.
//! - [`project`] is folder trust: which protected resources pose the question, the question's words, the
//!   three answers and the state the UI reads.
//!
//! **What a TOML file under `[ui]` means to `load`:** nothing but the `[ui]` table. There is no client
//! config path decided yet — no ticket has chosen one — so [`UiConfig::load`] is written and callable
//! but called from nowhere; [`UiConfig::default`] is what every construction site uses today.
//!
//! **What is deliberately not here**, each for a reason:
//!
//! - A provider registry. maki's `[providers]` table described providers it built in-process: protocol,
//!   `api_key_env`, base URL, model list, tier defaults. pi owns all of it — `get_available_models`
//!   answers what is configured and `set_model` applies a choice — so a client-side registry would be a
//!   second, always-stale copy of the host's config, and display names come from the host with the models.
//! - Anything about user-set prompts or maki's Lua plugin surface: pi has neither.
//! - The trust store itself (`~/.pi/agent/trust.json`) and permission persistence: file formats over the
//!   state directory, which belongs with the storage crate.
//! - A `#[config]` derive. maki generated its field metadata, docs and clap flags from attributes; this
//!   crate carries the defaults and one hand-written loader instead, because the client has no CLI flags
//!   to generate and a macro would be more code than the whole crate.

pub mod models;
pub mod permissions;
pub mod project;
pub mod ui;

pub use models::{ConfigError, ModelPolicy};
pub use permissions::{
    DefaultEffect, Effect, PermissionRule, PermissionsConfig, ToolKey, ToolKeyParseError,
};
pub use project::ProjectConfig;
pub use ui::{
    BackgroundChoice, ClockFormat, NotificationMethod, ShellPreference, ThemePair, ThinkingLines,
    ToolOutputLines, UiConfig,
};
