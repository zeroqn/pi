use std::time::{Duration, Instant};

use pi_agent::{AgentEvent, Envelope, ToolDoneEvent};
use pi_providers::{TokenUsage, add_cost};
use pi_storage::sessions::StoredTokenUsage;

use super::{App, ERROR_BUBBLE_MAX_CHARS, MAIN_CHAT, MISSING_TOOL_COMPLETION};
use crate::components::Action;
use crate::components::questionnaire_prompt::{QUESTIONNAIRE_KIND, Questions};
use crate::app::tasks::TaskOutcome;
use crate::chat::{ChatEventResult, DONE_TEXT, ERROR_TEXT};
use crate::components::choice_prompt::Ask;
use crate::components::{DisplayMessage, DisplayRole, ExitRequest, RetryInfo, Status};
use crate::markdown::TRUNCATION_PREFIX;

fn cap_error_text(message: &str) -> String {
    match message.char_indices().nth(ERROR_BUBBLE_MAX_CHARS) {
        Some((end, _)) => format!("{}{TRUNCATION_PREFIX}", &message[..end]),
        None => message.to_owned(),
    }
}

impl App {
    fn bill(&mut self, chat_idx: usize, model: &str, usage: StoredTokenUsage) {
        self.state.token_usage += TokenUsage::from(usage);
        add_cost(&mut self.state.cost, usage.cost);
        add_cost(&mut self.chats[chat_idx].cost, usage.cost);
        add_cost(
            &mut self.state.subsidised_list_cost,
            usage.subsidised_list_cost,
        );
        add_cost(
            &mut self.chats[chat_idx].list_cost,
            usage.subsidised_list_cost,
        );
        self.state.session_mut().add_model_usage(model, usage);
    }

    /// Run-scoped delivery: an envelope stamped with a run the tab has already replaced is stale, and every
    /// other one lands in the main chat. pi's subagents are sessions of their own with their own tabs, so no
    /// event of this stream belongs to a nested chat.
    pub(super) fn handle_agent_event(&mut self, envelope: Envelope) {
        if envelope.run_id != self.run_id {
            return;
        }
        let envelope = envelope;
        let chat_idx = MAIN_CHAT;
        let event = envelope.event;
        self.chats[chat_idx].track_run(&event);

        if let AgentEvent::ToolDone(ref done) = event {
            self.record_tool_done(done);
        }

        if let AgentEvent::Retry {
            attempt,
            message,
            delay_ms,
        } = event
        {
            self.chats[chat_idx].stream_reset();
            if chat_idx == MAIN_CHAT {
                self.retry_info = Some(RetryInfo {
                    attempt,
                    message,
                    deadline: Instant::now() + Duration::from_millis(delay_ms),
                });
            }
            return;
        }

        // A plugin task streams while the main chat may be mid-retry.
        if chat_idx == MAIN_CHAT {
            self.retry_info = None;
        }

        self.account_usage(chat_idx, &event);

        let Some(event) = self.answer_request(chat_idx, event) else {
            return;
        };

        let result = self.chats[chat_idx].handle_event(event);
        if chat_idx == MAIN_CHAT {
            self.end_main_turn(result);
        }
    }

    fn record_tool_done(&mut self, done: &ToolDoneEvent) {
        self.state
            .session_mut()
            .insert_tool_output(done.id.clone(), done.output.clone());
        if let Some(&sub_idx) = self.chat_index.get(&done.id) {
            let (outcome, text) = if done.is_error {
                (TaskOutcome::Error, ERROR_TEXT)
            } else {
                (TaskOutcome::Done, DONE_TEXT)
            };
            self.chats[sub_idx].mark_finished(outcome, text);
        }
    }

    fn account_usage(&mut self, chat_idx: usize, event: &AgentEvent) {
        if let AgentEvent::TurnComplete(tc) = event {
            // pi's usage block carries counters and a price, never a second list-price figure: a subsidised
            // turn is one the host priced at zero, so there is no reference cost to record beside it.
            let mut usage = StoredTokenUsage::from(tc.usage);
            usage.cost = tc.cost.or(tc.usage.cost);
            self.bill(chat_idx, &tc.model, usage);
            let ctx_size = tc
                .context_size
                .unwrap_or_else(|| tc.usage.context_tokens().min(u32::MAX as u64) as u32);
            self.set_context_size(chat_idx, ctx_size);
            self.chats[chat_idx].set_pending_turn_usage(tc.usage.format(tc.cost));
        }

        // Compaction is the one thing that lowers the context size with no turn
        // behind it. The number is stored in the session meta and seeds the
        // next run's gauge, so left stale a session compacted just before exit
        // gets compacted again on resume.
        if let AgentEvent::CompactionDone {
            context_size_after, ..
        } = event
        {
            self.set_context_size(chat_idx, *context_size_after);
        }
    }

    /// The events that ask the App rather than the chat for something: a
    /// queued message going out, a permission prompt. Hands any other event
    /// back for the chat.
    fn answer_request(&mut self, chat_idx: usize, event: AgentEvent) -> Option<AgentEvent> {
        match event {
            AgentEvent::QueueItemConsumed { text, images } => {
                if chat_idx == MAIN_CHAT {
                    self.on_queue_item_consumed(text, images);
                } else {
                    self.chats[chat_idx].show_user_message(text, images);
                }
            }
            // `select` and `confirm` are pi's own dialogs, not a permission ask: the host blocked an
            // extension's `await` on a list of options or a yes/no, and the answer is that option or that
            // yes. They queue together, one on the keyboard at a time.
            // The generic channel: a surface a dialog primitive cannot express. This client knows one kind,
            // the questionnaire, and draws pi's own window for it; anything else is cancelled, which tells the
            // extension to fall back to its own dialogs rather than leave its `await` hanging.
            AgentEvent::CustomRequest { id, kind, params } => match Questions::from_params(&params) {
                Some(questions) if kind == QUESTIONNAIRE_KIND => {
                    self.questionnaire_prompt.push(id, questions);
                }
                // A kind this client does not draw: the cancel goes back at once, so the extension falls
                // back to its own dialogs instead of waiting on a window that never opens.
                _ => self.deferred.push(Action::AnswerQuestionnaire { id, value: None }),
            },
            AgentEvent::SelectOptions { id, title, options } => {
                self.open_prompt(|app| {
                    app.choice_prompt.push(Ask::Select { id, title, options });
                });
            }
            AgentEvent::Confirmation { id, title, message } => {
                self.open_prompt(|app| {
                    app.choice_prompt.push(Ask::Confirm { id, title, message });
                });
            }
            // The host blocked an extension's `await` on this, so it opens a dialog and the answer
            // leaves as `Action::AnswerText`.
            AgentEvent::TextPrompt {
                id,
                title,
                placeholder,
                prefill,
                multiline,
            } => {
                self.open_prompt(|app| {
                    app.text_prompt.push(id, title, placeholder, prefill, multiline);
                });
            }
            AgentEvent::ExtensionStatus { key, text } => {
                self.status_bar.set_status(&key, text.as_deref());
            }
            AgentEvent::ExtensionWidget { key, lines, below } => {
                self.widgets.set(&key, lines, below);
            }
            // OSC 2 and the program status' title are the same fact, so both read this one field: the
            // event loop writes the sequence from it.
            AgentEvent::ExtensionTitle { title } => {
                self.extension_title = Some(title);
            }
            // `set_editor_text`, which is what RPC mode's `pasteToEditor()` delegates to: the user's draft
            // is replaced by the extension's text, at the same place `/resume`'s restore lands.
            AgentEvent::EditorText { text } => {
                let text = crate::text_buffer::normalize_line_endings(&text);
                self.input_box.rewrite_input(&text);
            }
            event => return Some(event),
        }
        None
    }

    fn end_main_turn(&mut self, result: ChatEventResult) {
        match result {
            ChatEventResult::Done => {
                self.status_bar.clear_flash();
                self.terminalize_turn(MISSING_TOOL_COMPLETION);
                self.chat_index.clear();
                self.status = Status::Idle;
                if self.exits_on_done() {
                    self.exit_request = ExitRequest::Success;
                }
            }
            ChatEventResult::Error(message) => {
                self.status = Status::error(message.clone());
                self.status_bar.clear_flash();
                self.main_chat().push(DisplayMessage::new(
                    DisplayRole::Error,
                    cap_error_text(&message),
                ));
                self.terminalize_turn(&message);
                self.recoverable_queue = self.queue.text_messages();
                self.queue.clear();
                self.chat_index.clear();
                if self.exits_on_done() {
                    self.exit_request = ExitRequest::Error;
                }
            }
            ChatEventResult::Continue => {}
        }
    }

    /// Chat 0 is the session itself, and its size is the one stored in the
    /// session meta.
    fn set_context_size(&mut self, chat_idx: usize, size: u32) {
        self.chats[chat_idx].context_size = size;
        if chat_idx == MAIN_CHAT {
            self.state.context_size = size;
        }
    }
}
