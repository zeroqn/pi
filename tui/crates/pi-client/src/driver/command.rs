//! The request channel: what the client sends the host, and the one place a request becomes a line.
//!
//! maki's `UiAction`/`UiReply` surface was deleted with the plugin-shaped app layer (ticket 12), so this is
//! **designed from pi's own command list** rather than inherited. It is deliberately smaller than pi's 34
//! commands: a variant exists only when a carried widget sends it, and the ones with no caller are listed
//! in the driver's report instead of being carried as dead vocabulary.
//!
//! Two rules shape it:
//!
//! - **One channel, one writer.** The pump task is the only writer of the host's stdin, so commands cannot
//!   interleave with a half-written line, and ordering is the channel's.
//! - **A request that needs an answer carries a oneshot.** `Option<oneshot::Sender<Answer>>` is `None` for
//!   fire-and-forget (`prompt`, `abort`), and `Some` for a getter. The answer is the raw `data` object (or
//!   the host's `error` string): the wire's own shape, parsed by [`super::state`], so this module never
//!   grows a DTO per command.
//!
//! `extension_ui_response` is here too even though pi answers it with nothing: it is the only other thing
//! the client writes on stdin, and leaving it in a second place would be two writers of one pipe.

use std::path::PathBuf;

use pi_providers::ImageSource;
use serde_json::{Value, json};
use tokio::sync::oneshot;

/// What the host's answer to a command is: its `data` object, or the `error` string it sent instead.
pub(crate) type Answer = Result<Value, String>;

/// The extension command a tree navigation is sent to (this repository's `builtins/tree-nav`). It is a
/// command rather than an RPC operation, so the two packages spell one name and no wire is extended.
pub(crate) const TREE_COMMAND: &str = "rpi-tree";

/// How a prompt meets a run already in progress.
///
/// pi refuses a bare `prompt` while it is streaming, so the client always states its intent: a message
/// typed into an idle tab starts a run, one typed into a streaming tab is queued on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// `prompt` with no `streamingBehavior`: the host starts a run now.
    Start,
    /// `steer`: delivered after the current turn's tool calls, before the next model call.
    ///
    /// There is no `follow_up` here: it waits for the run to stop, and the client's own queue already
    /// delivers a message typed while busy — as a steer, which is the earlier and more useful half. When a
    /// widget wants "after this run" it adds the variant with its caller.
    Steer,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    Prompt {
        text: String,
        images: Vec<ImageSource>,
        delivery: Delivery,
    },
    /// Stop the run in flight. The host answers when the session is idle again.
    Abort,
    /// Drop the host's queued steering and follow-up messages, returning their text.
    ClearQueue,
    /// `set_model` by `provider/id`.
    SetModel { provider: String, model_id: String },
    /// `set_thinking_level`: the level the next model call runs with, in pi's own vocabulary.
    ///
    /// The tab moves its own copy of the level in step, because the bar and the session file read it; the
    /// host clamps to what the model honours and answers `success` with no data.
    SetThinkingLevel { level: String },
    /// `/compact`: the host rewrites its own history.
    Compact { instructions: Option<String> },
    /// The current session state: model, thinking level, streaming flags, file, name.
    GetState,
    GetAvailableModels,
    /// The whole conversation, projected by the host. Read once at connect.
    GetMessages,
    /// Extension commands, prompt templates and skills: what the palette's `/` rows show.
    Commands,
    /// `switch_session`: the host tears its session down and opens that file instead.
    ///
    /// It replaces the whole session object, so the answer is a *signal to refetch*, not data: the
    /// pump sends `get_state` and `get_messages` after it, and everything cached from the old session
    /// (id, file, model, entries, stats) is stale. `cancelled: true` means a `session_before_switch`
    /// extension handler vetoed it and nothing changed.
    SwitchSession { path: PathBuf },
    /// `new_session`: an empty session on the same cwd and model, which pi assigns a file at once and
    /// only creates once the session holds a message.
    NewSession,
    /// `set_session_name`: pi appends a `session_info` entry, it does not rename a field.
    SetSessionName { name: String },
    /// `get_fork_messages`: the user messages a `fork` can address, each with pi's entry id.
    ///
    /// This is the mapping a picker row needs. The rows are this client's own messages, which carry no
    /// entry ids, so the entry is chosen by counting prompts back from the newest — the one index a
    /// compaction cannot shift, because it drops the head of both lists.
    GetForkMessages,
    /// `fork`: branch pi's session before a user-message entry into a session file of its own.
    ///
    /// It replaces the whole session object with a new one, so the answer is a *signal to refetch* plus
    /// the text the fork branches from (pi's editor puts that back, and so does this client's composer).
    /// `cancelled: true` means a `session_before_fork` extension handler vetoed it and nothing changed.
    Fork { entry_id: String },
    /// `get_tree`: pi's entry tree with a `leafId`, the ids `Fork` and `NavigateTree` address.
    ///
    /// The tree picker opens on this answer: it is the only payload carrying ids, nesting, labels and
    /// label timestamps, so it is what a row can be drawn from and what the leaf can be moved to.
    GetTree,
    /// The in-session tree navigation (`/tree`'s leaf move), sent as a `prompt` for this repository's
    /// `tree-nav` extension.
    ///
    /// `navigate_tree` is absent from pi's RPC command list, but `--mode rpc` binds it to the extension
    /// surface (`rpc-mode.ts:348`), and a command handler runs to completion **before** the prompt's
    /// response is written (`agent-session.ts:2196`). So the answer's `disposition` is the signal that
    /// the leaf has moved: `handled` means pi ran it, anything else means the text became a model
    /// message instead, which the driver refuses.
    NavigateTree {
        entry_id: String,
        summarize: bool,
        instructions: Option<String>,
    },
    /// Tokens, cost and context usage for the session.
    SessionStats,
    /// The answer to an `extension_ui_request`, which is the only command with no response of its own.
    ExtensionUi { id: String, answer: UiAnswer },
}

/// What a client wrote in answer to a host dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UiAnswer {
    /// `select`, `input`, `editor`: the value the user picked or typed.
    Value(String),
    /// `confirm`.
    Confirmed(bool),
    /// Escape, or a dialog this client cannot draw: the extension's `await` resolves and its fallback runs.
    Cancelled,
}

impl UiAnswer {
    /// What a text dialog answers with: the text `Enter` submitted, or the cancellation `Esc` sent. One
    /// constructor so the two shapes are decided here, next to [`Self::encode`], rather than in the app.
    pub(crate) fn text(value: Option<String>) -> Self {
        match value {
            Some(text) => Self::Value(text),
            None => Self::Cancelled,
        }
    }

    /// The JSON a dialog answer is: pi reads exactly one of `value`, `confirmed` or `cancelled`.
    pub(crate) fn encode(&self, id: &str) -> Value {
        match self {
            Self::Value(value) => json!({ "type": "extension_ui_response", "id": id, "value": value }),
            Self::Confirmed(confirmed) => {
                json!({ "type": "extension_ui_response", "id": id, "confirmed": confirmed })
            }
            Self::Cancelled => json!({ "type": "extension_ui_response", "id": id, "cancelled": true }),
        }
    }
}

impl Command {
    /// The `command` a response to this request carries. Also the fallback match key for a host that
    /// answers without echoing the request's id (a replayed fixture does).
    pub(crate) fn name(&self) -> &'static str {
        match self {
            // Delivered as `prompt` with a `streamingBehavior`, so the host answers under that name whichever
            // of the three it is: a `steer`/`follow_up` command would be a second way to send one message.
            Self::Prompt { .. } => "prompt",
            Self::Abort => "abort",
            Self::ClearQueue => "clear_queue",
            Self::SetModel { .. } => "set_model",
            Self::SetThinkingLevel { .. } => "set_thinking_level",
            Self::Compact { .. } => "compact",
            Self::GetState => "get_state",
            Self::GetAvailableModels => "get_available_models",
            Self::GetMessages => "get_messages",
            Self::Commands => "get_commands",
            Self::SwitchSession { .. } => "switch_session",
            Self::NewSession => "new_session",
            Self::SetSessionName { .. } => "set_session_name",
            Self::GetForkMessages => "get_fork_messages",
            Self::Fork { .. } => "fork",
            Self::GetTree => "get_tree",
            // The wire's own name: a tree navigation travels as a prompt, and pi answers it as one.
            Self::NavigateTree { .. } => "prompt",
            Self::SessionStats => "get_session_stats",
            Self::ExtensionUi { .. } => "extension_ui_response",
        }
    }

    /// Whether the host answers this command with a `response` line. A UI answer does not.
    pub(crate) fn expects_answer(&self) -> bool {
        !matches!(self, Self::ExtensionUi { .. })
    }

    /// The command as one JSON line. `id` is the request's own, which the host echoes.
    pub(crate) fn encode(&self, id: &str) -> Value {
        let mut value = match self {
            Self::Prompt { text, images, delivery } => {
                let mut value = json!({ "id": id, "type": "prompt", "message": text });
                if !images.is_empty() {
                    value["images"] = json!(
                        images
                            .iter()
                            .map(|image| json!({
                                "type": "image",
                                "data": image.data.as_ref(),
                                "mimeType": image.media_type.mime(),
                            }))
                            .collect::<Vec<_>>()
                    );
                }
                if *delivery == Delivery::Steer {
                    value["streamingBehavior"] = json!("steer");
                }
                value
            }
            Self::Abort => json!({ "id": id, "type": "abort" }),
            Self::ClearQueue => json!({ "id": id, "type": "clear_queue" }),
            Self::SetModel { provider, model_id } => {
                json!({ "id": id, "type": "set_model", "provider": provider, "modelId": model_id })
            }
            Self::SetThinkingLevel { level } => {
                json!({ "id": id, "type": "set_thinking_level", "level": level })
            }
            Self::Compact { instructions } => match instructions {
                Some(instructions) => {
                    json!({ "id": id, "type": "compact", "customInstructions": instructions })
                }
                None => json!({ "id": id, "type": "compact" }),
            },
            Self::GetState => json!({ "id": id, "type": "get_state" }),
            Self::GetAvailableModels => json!({ "id": id, "type": "get_available_models" }),
            Self::GetMessages => json!({ "id": id, "type": "get_messages" }),
            Self::Commands => json!({ "id": id, "type": "get_commands" }),
            Self::SwitchSession { path } => json!({
                "id": id,
                "type": "switch_session",
                "sessionPath": path.to_string_lossy(),
            }),
            Self::NewSession => json!({ "id": id, "type": "new_session" }),
            Self::SetSessionName { name } => {
                json!({ "id": id, "type": "set_session_name", "name": name })
            }
            Self::GetForkMessages => json!({ "id": id, "type": "get_fork_messages" }),
            Self::Fork { entry_id } => json!({ "id": id, "type": "fork", "entryId": entry_id }),
            Self::GetTree => json!({ "id": id, "type": "get_tree" }),
            Self::NavigateTree {
                entry_id,
                summarize,
                instructions,
            } => json!({
                "id": id,
                "type": "prompt",
                "message": format!(
                    "/{TREE_COMMAND} {}",
                    json!({
                        "to": entry_id,
                        "summarize": summarize,
                        "instructions": instructions,
                    })
                ),
            }),
            Self::SessionStats => json!({ "id": id, "type": "get_session_stats" }),
            // The dialog id is the request's own, and the host's answer to it is the extension's promise
            // resolving rather than a `response` line.
            Self::ExtensionUi { id: dialog, answer } => answer.encode(dialog),
        };
        if self.expects_answer() {
            // `id` is what correlates a response; every command above already carries it, but a future
            // variant that forgets would otherwise answer nothing.
            value["id"] = json!(id);
        }
        value
    }
}

/// One command on its way out, with the answer a caller is waiting for.
#[derive(Debug)]
pub(crate) struct Outgoing {
    pub(crate) command: Command,
    pub(crate) reply: Option<oneshot::Sender<Answer>>,
}

impl Outgoing {
    /// Fire and forget: the client's own action, and the stream reports what happened.
    pub(crate) fn tell(command: Command) -> Self {
        Self { command, reply: None }
    }

    /// A request whose answer the caller needs. The pump answers `Err` if the host dies first, so a
    /// caller never waits out a dead child.
    pub(crate) fn ask(command: Command) -> (Self, oneshot::Receiver<Answer>) {
        let (reply, answer) = oneshot::channel();
        (Self { command, reply: Some(reply) }, answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_states_its_delivery_only_when_the_host_is_busy() {
        let start = Command::Prompt {
            text: "hi".into(),
            images: vec![],
            delivery: Delivery::Start,
        }
        .encode("r1");
        assert_eq!(start, json!({ "id": "r1", "type": "prompt", "message": "hi" }));
        assert_eq!(start.get("streamingBehavior"), None);

        let steer = Command::Prompt {
            text: "hi".into(),
            images: vec![],
            delivery: Delivery::Steer,
        }
        .encode("r2");
        assert_eq!(steer["streamingBehavior"], json!("steer"));
        assert_eq!(steer["type"], json!("prompt"));
    }

    #[test]
    fn a_prompt_carries_images_in_pis_own_shape() {
        let image = ImageSource::new(pi_providers::ImageMediaType::Png, "AAAA".into());
        let value = Command::Prompt {
            text: "look".into(),
            images: vec![image],
            delivery: Delivery::Start,
        }
        .encode("r1");
        assert_eq!(value["images"][0]["type"], json!("image"));
        assert_eq!(value["images"][0]["data"], json!("AAAA"));
        assert_eq!(value["images"][0]["mimeType"], json!("image/png"));
    }

    #[test]
    fn delivery_is_a_streaming_behavior_on_the_prompt_command() {
        // pi also has standalone `steer`/`follow_up` commands, whose response names them; the encoder sends
        // one `prompt` with a behavior instead, so the answer comes back under one command name.
        let steer = Command::Prompt {
            text: "x".into(),
            images: vec![],
            delivery: Delivery::Steer,
        };
        assert_eq!(steer.name(), "prompt");
        assert_eq!(steer.encode("r")["streamingBehavior"], json!("steer"));
    }

    #[test]
    fn a_dialog_answer_is_one_of_three_shapes() {
        assert_eq!(
            UiAnswer::Value("alpha".into()).encode("d1"),
            json!({ "type": "extension_ui_response", "id": "d1", "value": "alpha" })
        );
        assert_eq!(
            UiAnswer::Confirmed(true).encode("d1"),
            json!({ "type": "extension_ui_response", "id": "d1", "confirmed": true })
        );
        assert_eq!(
            UiAnswer::Cancelled.encode("d1"),
            json!({ "type": "extension_ui_response", "id": "d1", "cancelled": true })
        );
    }

    #[test]
    fn a_text_dialog_answers_with_its_value_or_a_cancellation() {
        let answered = Command::ExtensionUi {
            id: "uuid-3".into(),
            answer: UiAnswer::text(Some("hello from the client".into())),
        };
        assert_eq!(
            answered.encode("ignored"),
            json!({ "type": "extension_ui_response", "id": "uuid-3", "value": "hello from the client" })
        );
        let cancelled = Command::ExtensionUi {
            id: "uuid-3".into(),
            answer: UiAnswer::text(None),
        };
        assert_eq!(
            cancelled.encode("ignored"),
            json!({ "type": "extension_ui_response", "id": "uuid-3", "cancelled": true })
        );
    }

    #[test]
    fn a_dialog_answer_is_not_a_command() {
        let command = Command::ExtensionUi {
            id: "d1".into(),
            answer: UiAnswer::Cancelled,
        };
        assert!(!command.expects_answer());
        // The payload's id is the dialog's, and no request id is stamped over it.
        assert_eq!(command.encode("request-9")["id"], json!("d1"));
    }

    #[test]
    fn the_session_set_is_one_shape_per_command() {
        let path = std::path::PathBuf::from("/tmp/sessions/2026-11-29_01a2.jsonl");
        let switch = Command::SwitchSession { path: path.clone() };
        assert_eq!(switch.name(), "switch_session");
        assert_eq!(
            switch.encode("r1"),
            json!({
                "id": "r1",
                "type": "switch_session",
                "sessionPath": "/tmp/sessions/2026-11-29_01a2.jsonl",
            })
        );
        assert_eq!(
            Command::NewSession.encode("r2"),
            json!({ "id": "r2", "type": "new_session" })
        );
        assert_eq!(
            Command::SetSessionName { name: "renamed".into() }.encode("r3"),
            json!({ "id": "r3", "type": "set_session_name", "name": "renamed" })
        );
        assert_eq!(
            Command::GetForkMessages.encode("r4"),
            json!({ "id": "r4", "type": "get_fork_messages" })
        );
        assert_eq!(
            Command::Fork { entry_id: "abc12345".into() }.encode("r5"),
            json!({ "id": "r5", "type": "fork", "entryId": "abc12345" })
        );
        assert_eq!(Command::GetTree.encode("r6"), json!({ "id": "r6", "type": "get_tree" }));
        // The tree navigation is a prompt for the `tree-nav` extension, so its answer is a prompt response
        // and `disposition` is the completion signal.
        let navigation = Command::NavigateTree {
            entry_id: "abc12345".into(),
            summarize: true,
            instructions: Some("keep the plan".into()),
        };
        assert_eq!(navigation.name(), "prompt");
        assert_eq!(
            navigation.encode("r7"),
            json!({
                "id": "r7",
                "type": "prompt",
                "message": "/rpi-tree {\"instructions\":\"keep the plan\",\"summarize\":true,\"to\":\"abc12345\"}",
            })
        );
        // Every one of them is answered with a `response` line, which is how a switch learns a
        // `session_before_switch` handler vetoed it.
        for command in [
            switch,
            Command::NewSession,
            Command::SetSessionName { name: "n".into() },
            Command::GetTree,
            Command::Fork { entry_id: "e".into() },
        ] {
            assert!(command.expects_answer(), "{} expects a response", command.name());
        }
    }

    /// pi's own shape for the level the next call runs with: `off` or one of the six efforts, in the
    /// wire's own spelling.
    #[test]
    fn a_thinking_level_is_the_wires_own_field() {
        let command = Command::SetThinkingLevel { level: "xhigh".into() };
        assert_eq!(command.name(), "set_thinking_level");
        assert_eq!(
            command.encode("r9"),
            json!({ "id": "r9", "type": "set_thinking_level", "level": "xhigh" })
        );
        assert!(command.expects_answer(), "pi answers it with a response line");
    }

    #[test]
    fn compact_carries_instructions_only_when_given() {
        let bare = Command::Compact { instructions: None }.encode("r");
        assert_eq!(bare, json!({ "id": "r", "type": "compact" }));
        let guided = Command::Compact { instructions: Some("focus on tests".into()) }.encode("r");
        assert_eq!(guided["customInstructions"], json!("focus on tests"));
    }
}
