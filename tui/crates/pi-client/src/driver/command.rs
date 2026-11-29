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

use pi_providers::ImageSource;
use serde_json::{Value, json};
use tokio::sync::oneshot;

/// What the host's answer to a command is: its `data` object, or the `error` string it sent instead.
pub(crate) type Answer = Result<Value, String>;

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
    /// `/compact`: the host rewrites its own history.
    Compact { instructions: Option<String> },
    /// The current session state: model, thinking level, streaming flags, file, name.
    GetState,
    GetAvailableModels,
    /// The whole conversation, projected by the host. Read once at connect.
    GetMessages,
    /// Extension commands, prompt templates and skills: what the palette's `/` rows show.
    Commands,
    /// Tokens, cost and context usage for the session.
    SessionStats,
    /// The answer to an `extension_ui_request`, which is the only command with no response of its own.
    ExtensionUi { id: String, answer: UiAnswer },
    /// The carried dialog's answer, before the driver shapes it for the wire: the permission prompt answers
    /// yes or no, and the pump knows whether the host asked with `confirm` or `select`.
    AnswerDialog { id: String, allow: bool },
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
            Self::Compact { .. } => "compact",
            Self::GetState => "get_state",
            Self::GetAvailableModels => "get_available_models",
            Self::GetMessages => "get_messages",
            Self::Commands => "get_commands",
            Self::SessionStats => "get_session_stats",
            Self::ExtensionUi { .. } | Self::AnswerDialog { .. } => "extension_ui_response",
        }
    }

    /// Whether the host answers this command with a `response` line. A UI answer does not.
    pub(crate) fn expects_answer(&self) -> bool {
        !matches!(self, Self::ExtensionUi { .. } | Self::AnswerDialog { .. })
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
            Self::SessionStats => json!({ "id": id, "type": "get_session_stats" }),
            // The dialog id is the request's own, and the host's answer to it is the extension's promise
            // resolving rather than a `response` line.
            Self::ExtensionUi { id: dialog, answer } => answer.encode(dialog),
            // Never encoded here: the pump turns this into an `ExtensionUi` once it has looked up which
            // method the host asked with. `encode` returning the cancellation is the safe fallback for a
            // caller that skipped that step.
            Self::AnswerDialog { id: dialog, .. } => UiAnswer::Cancelled.encode(dialog),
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
    fn compact_carries_instructions_only_when_given() {
        let bare = Command::Compact { instructions: None }.encode("r");
        assert_eq!(bare, json!({ "id": "r", "type": "compact" }));
        let guided = Command::Compact { instructions: Some("focus on tests".into()) }.encode("r");
        assert_eq!(guided["customInstructions"], json!("focus on tests"));
    }
}
