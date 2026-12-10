use std::env;
use std::path::PathBuf;

use pi_providers::ThinkingConfig;
use pi_storage::input_history::InputHistory;
use pi_storage::paths;

use super::{
    App, EXIT_COMMAND, FAST_HINT_MSG, MCP_CONFIG_HINT_MSG, PROVIDER_LOGIN_HINT_MSG, QueuedMessage,
    THINKING_UNSUPPORTED_MSG, UNKNOWN_COMMAND_PREFIX, YOLO_HINT_MSG,
};
use crate::components::command::ParsedCommand;
use crate::components::command::BuiltinAction;
use crate::components::Action;

impl App {
    pub(super) fn execute_command(&mut self, cmd: ParsedCommand) -> Vec<Action> {
        match cmd.name.as_str() {
            "/compact" => {
                let instructions = (!cmd.args.is_empty()).then(|| cmd.args.clone());
                // Compaction rewrites the host's history, so the request is an RPC command (`compact`) and
                // the action names it; the status stays idle because no turn runs until the host answers.
                vec![Action::Compact(instructions)]
            }
            "/help" => self.run_builtin(BuiltinAction::Help),
            "/usage" => {
                self.toggle_prompt(self.usage_modal.is_open(), |app| app.usage_modal.toggle());
                vec![]
            }
            "/new" => self.start_new_session(),
            "/resume" => {
                self.open_session_picker(true);
                vec![]
            }
            "/fork" => self.open_fork_picker(),
            "/tree" => self.open_tree_picker(),
            "/queue" => {
                self.queue.set_focus();
                vec![]
            }
            "/model" => self.run_builtin(BuiltinAction::ModelPicker),
            "/theme" => {
                self.theme_picker.open();
                vec![]
            }
            // pi's own `/thinking`: a bare name opens its level selector, an argument sets the level.
            "/thinking" => self.cmd_thinking(&cmd.args),
            "/mcp" => {
                self.flash(MCP_CONFIG_HINT_MSG.into());
                vec![]
            }
            "/login" => {
                self.flash(PROVIDER_LOGIN_HINT_MSG.into());
                vec![]
            }
            "/cd" => self.cmd_cd(&cmd.args),
            // Both toggles were maki's own agent asking for a different request or a different tool set.
            // pi's wire carries neither, so the commands keep their names as an answer rather than
            // vanishing from the palette.
            "/yolo" => {
                self.flash(YOLO_HINT_MSG.into());
                vec![]
            }
            "/fast" => {
                self.flash(FAST_HINT_MSG.into());
                vec![]
            }
            EXIT_COMMAND => self.quit(),
            "/reload" => self.reload(),
            name if name.starts_with("/project:") || name.starts_with("/user:") => {
                self.execute_custom_command(name, &cmd.args)
            }
            _ => vec![],
        }
    }

    /// `/thinking [level]`, decided against this model's own ladder: a level it does not honour is
    /// reported with the ones it does, which is what pi's own command does before it sets anything.
    fn cmd_thinking(&mut self, args: &str) -> Vec<Action> {
        if args.is_empty() {
            self.open_thinking_picker();
            return vec![];
        }
        match ThinkingConfig::parse_level(args) {
            Some(level) if self.state.model.thinking_levels().contains(&level) => {
                vec![Action::SetThinkingLevel(level)]
            }
            // A word pi has no level for, and a level this model does not have, want the same answer:
            // what can be picked instead.
            _ => {
                let levels: Vec<String> = self
                    .state
                    .model
                    .thinking_levels()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                self.flash(format!(
                    "Unknown thinking level \"{args}\". Available levels: {}.",
                    levels.join(", ")
                ));
                vec![]
            }
        }
    }

    /// The level window, drawn from the model's ladder with the level the session runs on marked. Its rows
    /// are the same list `Shift+Tab` cycles and `/thinking <level>` accepts.
    fn open_thinking_picker(&mut self) {
        self.thinking_picker
            .open(&self.state.model.thinking_levels(), self.state.thinking);
    }

    /// pi's `app.thinking.cycle` (`shift+tab`): the next rung of this model's ladder, wrapping. A model
    /// that cannot reason has one rung and nothing to cycle, which is pi's "current model does not support
    /// thinking".
    pub(super) fn cycle_thinking(&mut self) -> Vec<Action> {
        let levels = self.state.model.thinking_levels();
        match levels.len() {
            0 => vec![],
            1 => {
                self.flash(THINKING_UNSUPPORTED_MSG.into());
                vec![]
            }
            len => {
                let current = levels
                    .iter()
                    .position(|level| *level == self.state.thinking)
                    // A level the ladder does not hold (a stored `auto`) cycles from the top, which is pi's
                    // own answer for a `currentIndex` of -1.
                    .unwrap_or(len - 1);
                vec![Action::SetThinkingLevel(levels[(current + 1) % len])]
            }
        }
    }

    fn execute_custom_command(&mut self, name: &str, args: &str) -> Vec<Action> {
        let Some(cmd) = self.command_palette.find_custom_command(name) else {
            self.flash(format!("{UNKNOWN_COMMAND_PREFIX} {name}"));
            return vec![];
        };
        self.submit_or_queue(QueuedMessage {
            text: cmd.render(args),
            ..QueuedMessage::default()
        })
    }

    fn cmd_cd(&mut self, args: &str) -> Vec<Action> {
        let path = if args.is_empty() {
            paths::home().unwrap_or_default()
        } else {
            match args.strip_prefix('~') {
                Some(rest) => {
                    let home = paths::home().unwrap_or_default();
                    if rest.is_empty() {
                        home
                    } else {
                        home.join(rest.trim_start_matches('/'))
                    }
                }
                None => PathBuf::from(args),
            }
        };
        self.save_input_history();
        match env::set_current_dir(&path) {
            Ok(()) => {
                if let Ok(canonical) = env::current_dir() {
                    let max_entries = self.input_box.history().max_entries();
                    self.input_box.set_history(InputHistory::load(
                        &self.storage,
                        &canonical,
                        max_entries,
                    ));
                    self.state
                        .session_mut()
                        .set_cwd(canonical.to_string_lossy().into_owned());
                }
                self.status_bar.refresh_cwd();
                self.flash(format!("cd {}", path.display()))
            }
            Err(e) => self.flash(format!("cd: {e}")),
        }
        vec![]
    }
}
