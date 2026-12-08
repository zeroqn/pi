use std::mem;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent};
use pi_agent::command::{COMPACT_DESCRIPTION, CustomCommand, PromptCommand};
use nucleo::pattern::{CaseMatching, Normalization};
use nucleo::{Config, Matcher, Nucleo, Utf32String};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::components::input::{COMMAND_PREFIX, sent_text};
use crate::text_buffer::TextBuffer;
use crate::theme;

const TICK_TIMEOUT_MS: u64 = 10;

/// The actions a key or `/command` can run. Carried from
/// `maki-lua/src/api/util/command.rs:744` at maki `cdef2f59` (MIT,
/// (c) Tony Solomonik), where Lua saw them through `maki.ui.action` as the
/// snake_case variant names; `background` is not here, because moving a call
/// off its turn asked the plugin host for a task hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum BuiltinAction {
    FilePicker,
    Search,
    Help,
    EditInput,
    PopQueue,
    PrevChat,
    NextChat,
    ModelPicker,
    InputRaw,
    Undo,
    Redo,
    HistoryPrev,
    HistoryNext,
    Newline,
    SessionPicker,
}

pub struct BuiltinCommand {
    pub name: &'static str,
    pub description: &'static str,
    pub max_args: usize,
    /// A typed `!` filters the palette down to commands that read one, so no
    /// handler can be reached by a bang it ignores.
    pub bang: bool,
}

pub const BUILTIN_COMMANDS: &[BuiltinCommand] = &[
    BuiltinCommand {
        name: "/compact",
        description: COMPACT_DESCRIPTION,
        max_args: usize::MAX,
        bang: false,
    },
    BuiltinCommand {
        name: "/new",
        description: "Start a new session (! stops background tasks)",
        max_args: 0,
        bang: true,
    },
    BuiltinCommand {
        name: "/fork",
        description: "Fork at an earlier prompt and switch to the branch",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/tree",
        description: "Move to an earlier point of the conversation (Esc Esc)",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/resume",
        description: "Open a saved session (Ctrl-P)",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/help",
        description: "Show keybindings",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/usage",
        description: "Show token usage breakdown",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/queue",
        description: "Remove items from queue",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/model",
        description: "Switch model",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/theme",
        description: "Switch color theme",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/thinking",
        description: "Set the thinking level (Shift+Tab cycles)",
        max_args: 1,
        bang: false,
    },
    BuiltinCommand {
        name: "/mcp",
        description: "Configure MCP servers",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/login",
        description: "Authenticate with an LLM provider",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/cd",
        description: "Change working directory",
        max_args: 1,
        bang: false,
    },
    BuiltinCommand {
        name: "/yolo",
        description: "Toggle YOLO mode (skip all permission prompts)",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/fast",
        description: "Toggle fast mode (Anthropic Opus or Codex subscription models)",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/exit",
        description: "Exit the application",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/reload",
        description: "Reload plugins and config (! stops background tasks)",
        max_args: 0,
        bang: true,
    },
    BuiltinCommand {
        name: "/trust",
        description: "Trust this folder: load its project config and save project answers",
        max_args: 0,
        bang: false,
    },
    BuiltinCommand {
        name: "/packupdate",
        description: "Update packages (++lockfile, ! skips review)",
        max_args: 2,
        bang: true,
    },
    BuiltinCommand {
        name: "/packdel",
        description: "Remove undeclared packages (++all, or a name)",
        max_args: 1,
        bang: true,
    },
];

pub struct ParsedCommand {
    pub name: String,
    /// Already trimmed, so empty means no args and handlers never re-check
    /// whitespace.
    pub args: String,
}

/// The box after a completion: the row's name where the command word was, and where the caret belongs —
/// just after the name, so whatever the user typed behind it stays behind it.
pub struct Completion {
    pub text: String,
    /// A byte offset into [`Self::text`].
    pub caret: usize,
}

pub enum CommandAction {
    Consumed,
    Execute(ParsedCommand),
    Complete(Completion),
    Passthrough,
}

#[derive(Clone)]
enum CommandType {
    Builtin(&'static BuiltinCommand),
    Custom(usize),
}

struct CommandItem {
    name: String,
    command_type: CommandType,
}

struct Match {
    command_type: CommandType,
    indices: Vec<u32>,
}

/// Every public method takes the input and catches up with it first. Lots of
/// paths change the text without a keypress (a chat switch, `$EDITOR`, history
/// recall). If each had to tell the palette, one would forget sooner or later,
/// and `Enter` would run a command the box no longer shows.
pub struct CommandPalette {
    /// The text and the caret the list was last built for, the two things the name under it is read from.
    synced_at: Option<(u64, usize)>,
    /// The version the list was shut for by `Esc` or a completion. It stays shut while the text is that
    /// version, however the caret moves: only text the user changes brings the list back.
    dismissed: Option<u64>,
    selected: usize,
    scroll_offset: usize,
    filtered: Vec<Match>,
    custom: Arc<[CustomCommand]>,
    nucleo: Nucleo<CommandItem>,
    matcher: Matcher,
    current_bang: bool,
}

impl CommandPalette {
    pub fn new(custom_commands: Arc<[CustomCommand]>) -> Self {
        let nucleo = Self::build_nucleo(&custom_commands);
        Self {
            synced_at: None,
            dismissed: None,
            selected: 0,
            scroll_offset: 0,
            filtered: Vec::new(),
            custom: custom_commands,
            nucleo,
            matcher: Matcher::new(Config::DEFAULT),
            current_bang: false,
        }
    }

    /// The host's commands, arriving after the palette was built: `/` in a client whose host answered
    /// `get_commands` late lists them with the built-ins, and a tab spawned afterwards inherits them.
    pub fn set_commands(&mut self, custom: Arc<[CustomCommand]>) {
        self.nucleo = Self::build_nucleo(&custom);
        self.custom = custom;
        // The filter is rebuilt from the text on the next key: a list built before this call knows
        // neither the new names nor their arguments.
        self.synced_at = None;
        self.selected = 0;
        self.scroll_offset = 0;
        self.filtered.clear();
    }

    /// Every command the palette knows, in display order. The one place that
    /// enumerates both sources: matching and name lookup both read it.
    fn items(custom_commands: &[CustomCommand]) -> impl Iterator<Item = CommandItem> + '_ {
        let builtins = BUILTIN_COMMANDS.iter().map(|cmd| CommandItem {
            name: cmd.name.to_string(),
            command_type: CommandType::Builtin(cmd),
        });
        let prompt_commands =
            PromptCommand::catalog(custom_commands).map(|(i, command)| CommandItem {
                name: command.slash_name(),
                command_type: match command {
                    PromptCommand::Custom(_) => CommandType::Custom(i),
                },
            });
        builtins.chain(prompt_commands)
    }

    fn build_nucleo(custom_commands: &[CustomCommand]) -> Nucleo<CommandItem> {
        let nucleo = Nucleo::new(Config::DEFAULT, Arc::new(|| {}), None, 1);
        let injector = nucleo.injector();

        for item in Self::items(custom_commands) {
            injector.push(item, |item, cols| {
                cols[0] = Utf32String::from(item.name.as_str());
            });
        }

        nucleo
    }

    pub fn handle_key(&mut self, key: KeyEvent, input: &TextBuffer) -> CommandAction {
        if !self.is_active(input) {
            return CommandAction::Passthrough;
        }
        match key.code {
            KeyCode::Up => {
                self.move_up();
                CommandAction::Consumed
            }
            KeyCode::Down => {
                self.move_down();
                CommandAction::Consumed
            }
            KeyCode::Esc => {
                self.settle(input);
                CommandAction::Consumed
            }
            KeyCode::Enter => {
                // A command that reads arguments stops at its name first, so the user can type them: the
                // same completion `Tab` applies, which leaves `/name ` in the box with the caret after it.
                // Running it here instead is how an extension command sent an empty prompt — the body it
                // would have rendered from never crossed the wire.
                if let Some(done) = self.completion_owed(input) {
                    return CommandAction::Complete(done);
                }
                match self.confirm() {
                    Some(cmd) => {
                        self.close();
                        CommandAction::Execute(cmd)
                    }
                    None => CommandAction::Consumed,
                }
            }
            KeyCode::Tab => match self.completion(input) {
                Some(done) => CommandAction::Complete(done),
                None => CommandAction::Consumed,
            },
            _ => CommandAction::Passthrough,
        }
    }

    /// The completion Enter owes the box instead of running the row under the cursor: a command the
    /// client has to hand arguments to, chosen while the box holds nothing but its name.
    ///
    /// A built-in keeps its Enter: what no arguments mean is its handler's business, and `/model` opens a
    /// picker while `/compact` with no guidance is a whole command. What is left is a `prompt` template or
    /// a host command, whose arguments the host is waiting for: Enter fills the name in and leaves the
    /// send to the composer's next Enter, which the palette does not answer.
    fn completion_owed(&self, input: &TextBuffer) -> Option<Completion> {
        let item = self.filtered.get(self.selected)?;
        if !matches!(item.command_type, CommandType::Custom(_)) || !self.item_has_args(item) {
            return None;
        }
        self.completion(input)
    }

    /// The box with the command word under the caret swapped for the row under the cursor, and the caret
    /// after the name.
    ///
    /// Only the word on the caret's line moves, and indentation in front of it stays. A name that reads
    /// arguments takes the space that starts them, so the caret lands where the arguments begin. Text
    /// behind the caret stays behind it, on the line and after it, the way pi's editor moves the rest of
    /// the line behind a completed name.
    fn completion(&self, input: &TextBuffer) -> Option<Completion> {
        let item = self.filtered.get(self.selected)?;
        let value = input.value();
        let at = input.cursor_byte();
        let (line_start, before) = line_before_caret(input);
        let word_start = line_start + before.len() - before.trim_start().len();

        let mut name = self.item_name(item);
        if self.current_bang {
            name.push('!');
        }
        let space = if self.item_has_args(item) { " " } else { "" };
        let text = format!("{}{name}{space}{}", &value[..word_start], &value[at..]);
        let caret = word_start + name.len() + space.len();
        Some(Completion { text, caret })
    }

    /// The app applied a completion: the menu is done, as pi's editor cancels it on `Tab` and `Enter`, so
    /// the palette stays shut until the text changes, the way `Esc` leaves it. Reading the version here is
    /// what keeps it shut — `follow` would otherwise reopen it on the text the completion itself produced,
    /// and the next Enter would run a row instead of sending what the box shows.
    pub fn settle(&mut self, input: &TextBuffer) {
        self.close();
        self.dismissed = Some(input.version());
    }

    /// The command line the host accepts for a name this palette completed into the box.
    ///
    /// Host commands are listed under a scope the client adds for its own display (`/user:skill:foo`), and
    /// pi knows no such prefix: it expands `/skill:foo`, its own prompt templates and an extension's
    /// command itself. So a submitted scoped name becomes the line the row would have sent — what
    /// [`CustomCommand::render`] builds, arguments and all.
    pub fn host_command_line(&self, raw: &str) -> Option<String> {
        let text = sent_text(raw);
        let (name, args) = match text.split_once(char::is_whitespace) {
            Some((name, args)) => (name, args.trim()),
            None => (text, ""),
        };
        Some(self.find_custom_command(name)?.render(args))
    }

    pub fn is_active(&mut self, input: &TextBuffer) -> bool {
        self.follow(input);
        self.is_open()
    }

    fn is_open(&self) -> bool {
        !self.filtered.is_empty()
    }

    /// The box keeps one buffer for life and its version only climbs, so a version we have seen means
    /// text we already matched. The caret moves without a version, though, and the name menu reads what
    /// is in front of it, so a caret we have seen is worth as much as the text — except where `Esc` (or a
    /// completion) asked for the list to stay shut: that hold is on the text alone.
    fn follow(&mut self, input: &TextBuffer) {
        if self.dismissed == Some(input.version()) {
            self.close();
            return;
        }
        let at = Some((input.version(), input.cursor_byte()));
        if self.synced_at != at {
            self.synced_at = at;
            self.sync(line_before_caret(input).1);
        }
    }

    /// The text the name menu reads: the caret's line up to the caret.
    ///
    /// pi's own provider reads `currentLine.slice(0, cursorCol)` rather than the buffer, so a draft with
    /// the caret at its head opens the menu on `/` the way an empty box does, and text behind the caret
    /// is never part of the word being typed.
    fn sync(&mut self, input: &str) {
        // Read untrimmed at its end: the space a completion writes behind the name is what ends the
        // list, and [`sent_text`] would erase it.
        let Some(stripped) = input.trim_start().strip_prefix(COMMAND_PREFIX) else {
            self.close();
            return;
        };
        // The list is the command *name* menu, and a space after the word starts its arguments: a word the
        // caret already has a space behind is finished, so `/skill:name now` and the `/skill:name ` a
        // completion wrote leave the menu shut. pi's own provider answers the same way — behind a space it
        // offers argument completions only, and none of these commands has any. A submitted line carries
        // the arguments, and [`Self::command_line`] is what reads them.
        if stripped.contains(char::is_whitespace) {
            self.close();
            return;
        }

        let (cmd_word, bang) = stripped
            .strip_suffix('!')
            .map_or((stripped, false), |word| (word, true));
        self.current_bang = bang;

        self.nucleo.pattern.reparse(
            0,
            cmd_word,
            CaseMatching::Ignore,
            Normalization::Smart,
            false,
        );

        self.tick();

        let typed = format!("/{cmd_word}");
        match self
            .filtered
            .iter()
            .position(|item| self.item_name(item).eq_ignore_ascii_case(&typed))
        {
            // A full name beats any fuzzy neighbor, so `/model` cannot run
            // `/models`.
            Some(index) => {
                let exact = self.filtered.remove(index);
                self.filtered.insert(0, exact);
                self.selected = 0;
            }
            // The command exists but the bang ruled it out. Its fuzzy neighbors
            // are still here and Enter would run one, so `/exit!` would launch
            // `/packupdate`.
            None if self.find_item(&typed).is_some() => self.filtered.clear(),
            None => {}
        }
    }

    fn tick(&mut self) {
        loop {
            let status = self.nucleo.tick(TICK_TIMEOUT_MS);
            if status.changed {
                self.refresh_matches();
            }
            if !status.running {
                break;
            }
        }
    }

    fn refresh_matches(&mut self) {
        let snapshot = self.nucleo.snapshot();
        let pattern = snapshot.pattern();
        let has_pattern = !pattern.column_pattern(0).atoms.is_empty();

        self.filtered.clear();
        let count = snapshot.matched_item_count();
        for item in snapshot.matched_items(0..count) {
            let cmd_item = &item.data;
            let col = &item.matcher_columns[0];

            if self.current_bang
                && !matches!(cmd_item.command_type, CommandType::Builtin(command) if command.bang)
            {
                continue;
            }

            let indices = if has_pattern {
                let mut indices_buf = vec![];
                pattern.column_pattern(0).indices(
                    col.slice(..),
                    &mut self.matcher,
                    &mut indices_buf,
                );
                indices_buf
            } else {
                Vec::new()
            };

            self.filtered.push(Match {
                command_type: cmd_item.command_type.clone(),
                indices,
            });
        }

        self.selected = self.selected.min(self.filtered.len().saturating_sub(1));
    }

    pub fn close(&mut self) {
        self.filtered.clear();
        self.scroll_offset = 0;
        self.current_bang = false;
    }

    fn ensure_visible(&mut self, visible: usize) {
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible {
            self.scroll_offset = self.selected + 1 - visible;
        }
        // A filter that shrinks the list can leave the offset deep in empty
        // space, where the selection alone would pin a one-row window.
        self.scroll_offset = self
            .scroll_offset
            .min(self.filtered.len().saturating_sub(visible));
    }

    fn move_up(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.filtered.len() - 1
        } else {
            self.selected - 1
        };
    }

    fn move_down(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = if self.selected == self.filtered.len() - 1 {
            0
        } else {
            self.selected + 1
        };
    }

    fn item_name(&self, m: &Match) -> String {
        match m.command_type {
            CommandType::Builtin(cmd) => cmd.name.to_string(),
            CommandType::Custom(i) => PromptCommand::Custom(&self.custom[i]).slash_name(),
        }
    }

    fn item_has_args(&self, m: &Match) -> bool {
        match m.command_type {
            CommandType::Builtin(cmd) => cmd.max_args > 0,
            CommandType::Custom(i) => PromptCommand::Custom(&self.custom[i]).takes_args(),
        }
    }

    fn item_description(&self, m: &Match) -> &str {
        match m.command_type {
            CommandType::Builtin(cmd) => cmd.description,
            CommandType::Custom(i) => PromptCommand::Custom(&self.custom[i]).description(),
        }
    }

    /// The row under the cursor as the line Enter runs. The box holds nothing but the name — the list
    /// shuts at the first space — so this line carries no arguments: [`Self::command_line`] reads those,
    /// from a line the composer submits.
    pub fn confirm(&self) -> Option<ParsedCommand> {
        let item = self.filtered.get(self.selected)?;
        Some(ParsedCommand {
            name: self.item_name(item),
            args: String::new(),
        })
    }

    /// A submitted line, read as a command the client runs itself: its first word names a built-in, and
    /// the words after it are no more than that built-in takes.
    ///
    /// The list shuts at the first space, so the arguments a built-in was given never reach the palette.
    /// They arrive here, on the line Enter sends. A line naming no built-in is not this route's — a
    /// `prompt` template, a host command and a message all go on to the host — and neither is one with
    /// more arguments than its command takes, or with a bang that command does not read: those stay lines
    /// the host reports on.
    pub fn command_line(&self, raw: &str) -> Option<ParsedCommand> {
        let text = sent_text(raw).strip_prefix(COMMAND_PREFIX)?;
        let (word, args) = match text.split_once(char::is_whitespace) {
            Some((word, rest)) => (word, rest.trim()),
            None => (text, ""),
        };
        let (name, bang) = word
            .strip_suffix('!')
            .map_or((word, false), |word| (word, true));
        let typed = format!("{COMMAND_PREFIX}{name}");
        let command = BUILTIN_COMMANDS
            .iter()
            .find(|command| command.name.eq_ignore_ascii_case(&typed))?;
        if bang && !command.bang {
            return None;
        }
        if args.split_whitespace().count() > command.max_args {
            return None;
        }
        Some(ParsedCommand {
            name: command.name.to_string(),
            args: args.to_string(),
        })
    }

    /// Exact name lookup, case-insensitive like typing, but never fuzzy: an
    /// alias names one command on purpose, and a typo should report itself
    /// instead of running the closest neighbor.
    fn find_item(&self, name: &str) -> Option<CommandItem> {
        Self::items(&self.custom).find(|item| item.name.eq_ignore_ascii_case(name))
    }

    /// Whether `{name}` is a command the client can send, by the name the wire uses rather than the
    /// scoped one the palette lists (`/user:name`): a caller that sends the command itself has no scope
    /// to offer. Case-blind, like the palette's own matching.
    pub fn has_command(&self, name: &str) -> bool {
        let wire = name.strip_prefix(COMMAND_PREFIX).unwrap_or(name);
        self.custom
            .iter()
            .any(|cmd| cmd.name.eq_ignore_ascii_case(wire))
    }

    pub fn find_custom_command(&self, display_name: &str) -> Option<&CustomCommand> {
        let name = display_name.strip_prefix(COMMAND_PREFIX)?;
        self.custom
            .iter()
            .find(|&cmd| PromptCommand::Custom(cmd).is_named(name))
    }

    pub fn view(
        &mut self,
        frame: &mut Frame,
        input_area: Rect,
        input: &TextBuffer,
    ) -> Option<Rect> {
        self.follow(input);
        self.render(frame, input_area)
    }

    fn render(&mut self, frame: &mut Frame, input_area: Rect) -> Option<Rect> {
        if !self.is_open() {
            return None;
        }

        let popup_height = (self.filtered.len() as u16).min(input_area.y);
        if popup_height == 0 {
            return None;
        }
        self.ensure_visible(popup_height as usize);
        let start = self.scroll_offset;
        let filtered = &self.filtered;
        let end = (start + popup_height as usize).min(filtered.len());

        const GAP: usize = 2;
        let max_name = filtered
            .iter()
            .map(|item| self.item_name(item).len())
            .max()
            .unwrap_or(0);
        let max_desc = filtered
            .iter()
            .map(|item| self.item_description(item).len())
            .max()
            .unwrap_or(0);
        const PAD: usize = 1;
        let popup_width = (PAD + max_name + GAP + max_desc + PAD) as u16;

        let popup = Rect {
            x: input_area.x,
            y: input_area.y.saturating_sub(popup_height),
            width: popup_width.min(input_area.width),
            height: popup_height,
        };

        let t = theme::current();
        let lines: Vec<Line> = filtered[start..end]
            .iter()
            .enumerate()
            .map(|(row, m)| {
                let i = start + row;
                let name = self.item_name(m);
                let desc = self.item_description(m);
                let selected = i == self.selected;
                let name_pad = max_name - name.len() + GAP;

                if selected {
                    let s = t.item_selected;
                    let highlighted_name =
                        highlighted_spans(&name, &m.indices, s, t.item_match_selected);
                    let mut spans = vec![Span::styled(" ".repeat(PAD), s)];
                    spans.extend(highlighted_name);
                    spans.push(Span::styled(" ".repeat(name_pad), s));
                    spans.push(Span::styled(desc, s));
                    spans.push(Span::styled(" ".repeat(PAD), s));
                    Line::from(spans)
                } else {
                    let highlighted_name =
                        highlighted_spans(&name, &m.indices, t.item, t.item_match);
                    let mut spans = vec![Span::raw(" ".repeat(PAD))];
                    spans.extend(highlighted_name);
                    spans.push(Span::raw(" ".repeat(name_pad)));
                    spans.push(Span::styled(desc, t.item_desc));
                    spans.push(Span::raw(" ".repeat(PAD)));
                    Line::from(spans)
                }
            })
            .collect();

        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(lines).style(Style::new().bg(theme::background())),
            popup,
        );

        Some(popup)
    }
}

/// The caret's line: where it starts in the value, and its text up to the caret. That text is what a
/// command name is typed into.
fn line_before_caret(input: &TextBuffer) -> (usize, &str) {
    let at = input.cursor_byte();
    let start = input.line_range(input.line_of(at)).start;
    (start, &input.value()[start..at])
}

fn highlighted_spans<'a>(
    text: &str,
    indices: &[u32],
    base: Style,
    highlight: Style,
) -> Vec<Span<'a>> {
    if indices.is_empty() {
        return vec![Span::styled(text.to_string(), base)];
    }

    let mut spans = Vec::new();
    let mut in_match = false;
    let mut run = String::new();

    for (i, ch) in text.chars().enumerate() {
        let is_match = indices.binary_search(&(i as u32)).is_ok();
        if is_match != in_match && !run.is_empty() {
            spans.push(Span::styled(
                mem::take(&mut run),
                if in_match { highlight } else { base },
            ));
        }
        in_match = is_match;
        run.push(ch);
    }

    if !run.is_empty() {
        spans.push(Span::styled(run, if in_match { highlight } else { base }));
    }

    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::key;
    use pi_agent::command::COMPACT_NAME;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::{Color, Modifier};
    use test_case::test_case;

    fn synced(input: &str) -> CommandPalette {
        let mut p = CommandPalette::new(Arc::from([]));
        p.sync(input);
        p
    }

    fn synced_with_custom(input: &str, custom: Arc<[CustomCommand]>) -> CommandPalette {
        let mut p = CommandPalette::new(custom);
        p.sync(input);
        p
    }

    /// The box `{text}` was typed into: the caret after the last character, where typing leaves it.
    fn typed(text: &str) -> TextBuffer {
        let mut buffer = TextBuffer::new(text.into());
        buffer.move_end();
        buffer
    }

    fn sample_custom() -> Arc<[CustomCommand]> {
        Arc::from([
            CustomCommand {
                name: "review".into(),
                description: "Code review".into(),
                content: "Review $ARGUMENTS".into(),
                scope: pi_agent::command::CommandScope::Project,
                accepts_args: true,
                argument_hint: None,
            },
            CustomCommand {
                name: "fix".into(),
                description: "Quick fix".into(),
                content: "Fix the code".into(),
                scope: pi_agent::command::CommandScope::User,
                accepts_args: false,
                argument_hint: None,
            },
        ])
    }

    #[test]
    fn slash_shows_builtins_plus_extras() {
        let builtin_count = synced("/").filtered.len();
        assert!(builtin_count > 0);

        let with_custom = synced_with_custom("/", sample_custom());
        assert_eq!(with_custom.filtered.len(), builtin_count + 2);
    }

    #[test]
    fn close_deactivates() {
        let mut p = synced("/");
        p.close();
        assert!(!p.is_open());
    }

    #[test_case("/mp", true ; "compact_substring")]
    #[test_case("/ew", true ; "lowercase_substring")]
    #[test_case("/EW", true ; "uppercase_substring")]
    #[test_case("/zzz", false ; "no_match")]
    fn filter_by_substring(input: &str, expect_active: bool) {
        let p = synced(input);
        assert_eq!(p.is_open(), expect_active);
    }

    #[test]
    fn filter_custom_by_substring() {
        let p = synced_with_custom("/review", sample_custom());
        assert!(p.is_open());
        assert_eq!(p.filtered.len(), 1);
        assert!(matches!(p.filtered[0].command_type, CommandType::Custom(0)));
    }

    #[test]
    fn navigation_wraps() {
        let mut p = synced("/");
        p.move_up();
        assert_eq!(p.selected, p.filtered.len() - 1);
        p.move_down();
        assert_eq!(p.selected, 0);
    }

    #[test]
    fn confirm_when_inactive_returns_none() {
        let p = CommandPalette::new(Arc::from([]));
        assert!(p.confirm().is_none());
    }

    #[test]
    fn sync_clamps_selected() {
        let mut p = synced("/");
        p.selected = 100;
        p.sync("/");
        assert_eq!(p.selected, p.filtered.len() - 1);
    }

    /// The list is the name menu: a space after the word is where the arguments begin, and a name the box
    /// already holds is finished. pi's own provider answers the same way, offering argument completions
    /// behind a space rather than the command list again.
    #[test_case("/cd", true             ; "a_name_with_no_arguments")]
    #[test_case(" /cd", true            ; "a_name_after_a_space")]
    #[test_case("/reload!", true        ; "a_name_with_a_bang")]
    #[test_case("/cd ", false           ; "a_space_after_the_name")]
    #[test_case("/cd ~/foo", false      ; "arguments_on_the_name")]
    #[test_case("/cd  ~/foo", false     ; "a_double_space_and_arguments")]
    #[test_case("/help me", false       ; "an_argument_a_zero_arg_name_does_not_read")]
    #[test_case("/compact keep the failing test names", false ; "guidance_behind_the_name")]
    #[test_case("/user:fix now", false  ; "a_host_command_with_an_argument")]
    #[test_case("/project:review some args", false ; "a_template_with_arguments")]
    fn the_list_shuts_at_the_first_space(input: &str, expect_active: bool) {
        let p = synced_with_custom(input, sample_custom());
        assert_eq!(p.is_open(), expect_active, "{input}");
    }

    #[test_case("/cd", "/cd"             ; "no_args")]
    #[test_case("/CD", "/cd"             ; "case_insensitive")]
    #[test_case("/cmp", "/compact"       ; "fuzzy-match-1")]
    #[test_case("/cpt", "/compact"       ; "fuzzy-match-2")]
    fn confirm_runs_the_row_under_the_cursor(input: &str, expected_name: &str) {
        let mut p = CommandPalette::new(Arc::from([]));
        p.sync(input);
        let cmd = p.confirm().unwrap();
        assert_eq!(cmd.name, expected_name);
        assert_eq!(cmd.args, "");
    }

    /// The arguments a built-in takes, read off a submitted line: the list shut at the space, so this is
    /// where `/compact keep the failing test names` becomes the command `/compact` runs with.
    #[test_case("/cd", "/cd", ""                         ; "no_args")]
    #[test_case("/cd ~/foo", "/cd", "~/foo"              ; "with_args")]
    #[test_case("/CD ~/foo", "/cd", "~/foo"              ; "case_insensitive")]
    #[test_case("/compact ", "/compact", ""              ; "whitespace_only_args_are_empty")]
    #[test_case("/compact keep the failing test names", "/compact", "keep the failing test names" ; "multi_word_args")]
    #[test_case("/thinking high", "/thinking", "high" ; "a_thinking_level")]
    #[test_case("/packupdate! ++lockfile demo", "/packupdate", "++lockfile demo" ; "a_bang_is_not_the_name_nor_the_args")]
    fn command_line_reads_the_arguments_a_builtin_takes(input: &str, name: &str, args: &str) {
        let palette = CommandPalette::new(Arc::from([]));
        let cmd = palette.command_line(input).unwrap();
        assert_eq!(cmd.name, name);
        assert_eq!(cmd.args, args);
    }

    /// A name the client does not own, a fuzzy neighbor of one it does, an argument count a command does
    /// not take, and a bang it does not read: all of them stay lines the host reports on.
    #[test_case("exit" ; "not_a_command_line")]
    #[test_case("/user:fix" ; "a_host_command")]
    #[test_case("/project:review some args" ; "a_template")]
    #[test_case("/cmp" ; "a_fuzzy_neighbor")]
    #[test_case("/help me" ; "more_args_than_help_takes")]
    #[test_case("/cd one two" ; "more_args_than_cd_takes")]
    #[test_case("/exit!" ; "a_bang_exit_does_not_read")]
    fn command_line_leaves_the_rest_to_the_host(input: &str) {
        let palette = CommandPalette::new(Arc::from([]));
        assert!(palette.command_line(input).is_none(), "{input}");
    }

    /// Choosing a command that reads arguments completes it instead of running it: the box holds
    /// `/name ` with the caret after the space, and the user types them. The space also ends the list,
    /// so the send is the composer's next Enter and the app settles the palette with the box it wrote.
    #[test]
    fn enter_on_a_custom_command_that_reads_arguments_completes_it() {
        let mut palette = synced_with_custom("/project:review", sample_custom());
        let mut buffer = typed("/project:review");
        assert_eq!(
            palette.item_name(&palette.filtered[0]),
            "/project:review",
            "the fixture selects the row it names"
        );

        match palette.handle_key(key(KeyCode::Enter), &buffer) {
            CommandAction::Complete(done) => {
                assert_eq!(done.text, "/project:review ");
                assert_eq!(done.caret, "/project:review ".len());
            }
            _ => panic!("a command with arguments must not run on a bare name"),
        }

        buffer.set_value("/project:review ");
        buffer.move_end();
        palette.settle(&buffer);
        assert!(!palette.is_active(&buffer), "a completion is the list's last word");
    }

    /// Only the command word moves, and the indentation in front of it stays: the list shuts at the first
    /// space, so a box `Tab` completes holds nothing behind the word.
    #[test_case("/proj" => "/project:review " ; "name_only_gets_a_space")]
    #[test_case("  /proj" => "  /project:review " ; "indentation_stays")]
    fn tab_completes_the_word_and_keeps_its_indentation(input: &str) -> String {
        let mut palette = synced_with_custom(input, sample_custom());
        let buffer = typed(input);
        match palette.handle_key(key(KeyCode::Tab), &buffer) {
            CommandAction::Complete(done) => done.text,
            _ => panic!("Tab completes the row under the cursor"),
        }
    }

    /// The menu reads the caret's line up to the caret, not the box: a draft with text already in it opens
    /// the list on `/` typed at its head, exactly as pi's provider reads `slice(0, cursorCol)`.
    #[test]
    fn a_slash_at_the_head_of_a_draft_opens_the_menu() {
        let mut palette = CommandPalette::new(Arc::from([]));
        let mut buffer = TextBuffer::new("/hello world".into());
        buffer.set_cursor(0, 1);

        assert!(
            palette.is_active(&buffer),
            "the word in front of the caret is the only one the menu reads"
        );
        assert_eq!(
            palette.filtered.len(),
            CommandPalette::items(&[]).count(),
            "a bare `/` lists every command, whatever the box holds behind it"
        );
    }

    /// The caret moves without a version, so the list has to be re-read on the caret too: `/he` opens the
    /// menu, and moving in front of the word — or back behind it — is read as the word it is in front of
    /// the caret.
    #[test]
    fn moving_the_caret_re_reads_the_word() {
        let mut palette = CommandPalette::new(Arc::from([]));
        let mut buffer = typed("/he");
        assert!(palette.is_active(&buffer));
        let filtered = palette.filtered.len();

        buffer.move_home();
        assert!(
            !palette.is_active(&buffer),
            "nothing is in front of a caret at the head"
        );

        buffer.move_end();
        assert!(palette.is_active(&buffer));
        assert_eq!(palette.filtered.len(), filtered);
    }

    /// The text behind the caret stays behind the name: the row replaces the word the caret is in, and
    /// what follows keeps its place, as pi's editor keeps `afterCursor` when it applies a completion.
    #[test]
    fn a_completion_keeps_the_text_behind_the_caret() {
        let mut palette = CommandPalette::new(sample_custom());
        let mut buffer = TextBuffer::new("/proj hello world".into());
        buffer.set_cursor(0, "/proj".len());

        match palette.handle_key(key(KeyCode::Tab), &buffer) {
            CommandAction::Complete(done) => {
                assert_eq!(done.text, "/project:review  hello world");
                assert_eq!(done.caret, "/project:review ".len());
            }
            _ => panic!("Tab completes the word the caret is behind"),
        }
    }

    /// The line the host accepts for a name the palette completed: its own, without the scope the client
    /// lists it under, and with the arguments the client's own commands render into their body.
    #[test]
    fn a_scoped_name_submits_as_the_command_line_the_host_expands() {
        let host = Arc::from([CustomCommand::host_command("skill:deep-research", "Research")]);
        let palette = synced_with_custom("/user:skill:deep-research", host);
        assert_eq!(
            palette.host_command_line("/user:skill:deep-research now").as_deref(),
            Some("/skill:deep-research now")
        );

        let palette = synced_with_custom("/project:review src", sample_custom());
        assert_eq!(
            palette.host_command_line("/project:review src/main.rs").as_deref(),
            Some("Review src/main.rs")
        );
        assert!(
            palette.host_command_line("/help").is_none(),
            "a built-in is the client's, not a line for the host"
        );
    }

    /// A command that reads no arguments runs on the first Enter.
    #[test]
    fn enter_runs_a_command_that_reads_no_arguments() {
        let mut palette = synced_with_custom("/user:fix", sample_custom());
        let buffer = typed("/user:fix");
        assert_eq!(palette.item_name(&palette.filtered[0]), "/user:fix");
        match palette.handle_key(key(KeyCode::Enter), &buffer) {
            CommandAction::Execute(cmd) => assert_eq!(cmd.name, "/user:fix"),
            _ => panic!("/user:fix runs on Enter"),
        }
    }

    /// A built-in keeps its own Enter: what no arguments mean is its handler's business (`/model` opens a
    /// picker, `/compact` compacts, `/cd` goes home), and a second Enter to reach it would be a regression.
    #[test]
    fn enter_still_runs_a_builtin_that_takes_arguments() {
        let mut palette = synced("/compact");
        let buffer = typed("/compact");
        assert_eq!(palette.item_name(&palette.filtered[0]), "/compact");
        match palette.handle_key(key(KeyCode::Enter), &buffer) {
            CommandAction::Execute(cmd) => assert_eq!(cmd.name, "/compact"),
            _ => panic!("/compact runs on Enter"),
        }
    }

    #[test]
    fn confirm_custom_command() {
        let custom = sample_custom();
        let mut p = CommandPalette::new(custom);
        p.sync("/project:review");
        assert!(p.is_open());
        let cmd = p.confirm().unwrap();
        assert_eq!(cmd.name, "/project:review");
        assert_eq!(cmd.args, "");
    }

    #[test]
    fn find_custom_command_lookup() {
        let custom = sample_custom();
        let p = CommandPalette::new(custom);
        let found = p.find_custom_command("/project:review");
        assert!(found.is_some());
        assert_eq!(found.unwrap().content, "Review $ARGUMENTS");
        assert!(p.find_custom_command("/nonexistent").is_none());
    }

    /// ACP advertises `compact` plus [`PromptCommand::catalog`] without the
    /// `/`, so each of those names typed here has to reach the same command.
    #[test]
    fn palette_runs_every_name_acp_advertises() {
        let custom = sample_custom();
        let p = CommandPalette::new(custom.clone());
        let compact = p.find_item(&format!("{COMMAND_PREFIX}{COMPACT_NAME}"));
        assert!(matches!(
            compact.map(|item| item.command_type),
            Some(CommandType::Builtin(_))
        ));
        for (_, command) in PromptCommand::catalog(&custom) {
            let item = p.find_item(&format!("{COMMAND_PREFIX}{command}"));
            let same = match (item.map(|item| item.command_type), command) {
                (Some(CommandType::Custom(i)), PromptCommand::Custom(cmd)) => custom[i] == *cmd,
                _ => false,
            };
            assert!(same, "{command} does not reach the same command in the TUI");
        }
    }

    #[test_case("/cmp", "/compact" ; "compact_fuzzy")]
    #[test_case("/new", "/new" ; "new_exact")]
    #[test_case("/thm", "/theme" ; "theme_fuzzy")]
    fn nucleo_highlights_matching_indices(input: &str, expected_cmd: &str) {
        let p = synced(input);
        assert!(p.is_open(), "Input '{}' should activate palette", input);
        // Find the expected match
        let matched = p
            .filtered
            .iter()
            .find(|m| p.item_name(m) == expected_cmd)
            .unwrap_or_else(|| panic!("Should find {} for input {}", expected_cmd, input));
        // Should have some highlight indices
        assert!(
            !matched.indices.is_empty(),
            "Match should have highlight indices"
        );
    }

    /// A full name the bang rules out empties the palette instead of leaving its fuzzy neighbors, which
    /// Enter would then run.
    #[test_case("/reload!", true        ; "bang_on_reload")]
    #[test_case("/packdel!", true       ; "bang_on_a_command_that_reads_one")]
    #[test_case("/exit!", false         ; "bang_on_a_command_that_ignores_it")]
    fn a_bang_decides_what_the_palette_offers(input: &str, active: bool) {
        assert_eq!(synced(input).is_open(), active);
    }

    /// `Esc` holds the list shut for the text it dismissed, and the caret moving inside that text does
    /// not bring it back; anything the user types does.
    #[test]
    fn reads_follow_the_buffer_and_esc_holds_until_it_changes() {
        let mut p = CommandPalette::new(Arc::from([]));
        let mut input = typed("/hel");
        assert!(p.is_active(&input));

        p.handle_key(key(KeyCode::Esc), &input);
        assert!(!p.is_active(&input));

        input.set_cursor(0, "/he".len());
        assert!(
            !p.is_active(&input),
            "the caret moved, the text did not: Esc still holds"
        );

        input.set_value("/hel");
        input.move_end();
        assert!(p.is_active(&input));

        input.set_value("hello");
        input.move_end();
        assert!(!p.is_active(&input));

        input.set_value("/help ");
        input.move_end();
        assert!(!p.is_active(&input), "a space ends the name menu");
    }

    fn many_custom(n: usize) -> Arc<[CustomCommand]> {
        Arc::from(
            (0..n)
                .map(|i| CustomCommand {
                    name: format!("cmd{i:02}"),
                    description: "d".into(),
                    content: String::new(),
                    scope: pi_agent::command::CommandScope::User,
                    accepts_args: false,
                    argument_hint: None,
                })
                .collect::<Vec<_>>(),
        )
    }

    fn render_rows(p: &mut CommandPalette, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let input_area = Rect::new(0, height - 1, width, 1);
        terminal
            .draw(|frame| {
                p.render(frame, input_area);
            })
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let area = buffer.area();
        (0..area.height)
            .map(|y| {
                (0..area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn view_scrolls_to_keep_the_selection_on_screen() {
        let mut p = synced_with_custom("/", many_custom(30));
        let last = p.filtered.len() - 1;
        p.selected = last;
        let last_name = p.item_name(&p.filtered[last]).to_string();
        let first_name = p.item_name(&p.filtered[0]).to_string();

        let text = render_rows(&mut p, 60, 10);
        assert!(
            text.contains(&last_name),
            "selected item off screen:\n{text}"
        );
        assert!(
            !text.contains(&first_name),
            "window did not scroll:\n{text}"
        );

        p.selected = 0;
        let text = render_rows(&mut p, 60, 10);
        assert!(
            text.contains(&first_name),
            "scroll did not return to top:\n{text}"
        );
    }

    #[test]
    fn view_keeps_the_window_when_selection_is_already_visible() {
        let mut p = synced_with_custom("/", many_custom(30));
        p.selected = 5;
        let first_name = p.item_name(&p.filtered[0]).to_string();
        let text = render_rows(&mut p, 60, 10);
        assert!(
            text.contains(&first_name),
            "window scrolled for no reason:\n{text}"
        );
    }

    #[test]
    fn view_clamps_the_window_after_the_list_shrinks() {
        let mut p = synced_with_custom("/", many_custom(30));
        p.selected = p.filtered.len() - 1;
        render_rows(&mut p, 60, 10);

        p.sync("/cmd0");
        let first_name = p.item_name(&p.filtered[0]).to_string();
        let text = render_rows(&mut p, 60, 20);
        assert!(
            text.contains(&first_name),
            "window stayed scrolled after the filter shrank the list:\n{text}"
        );
    }

    #[test]
    fn match_highlight_marks_only_the_matched_runs() {
        let base = Style::new().fg(Color::Black).bg(Color::Yellow);
        let highlight = base.add_modifier(Modifier::UNDERLINED);

        let spans = highlighted_spans("abcd", &[1, 2], base, highlight);

        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].content.as_ref(), "a");
        assert_eq!(spans[1].content.as_ref(), "bc");
        assert_eq!(spans[2].content.as_ref(), "d");
        assert_eq!(spans[0].style, base);
        assert_eq!(spans[1].style, highlight, "match keeps the selection bg");
        assert_eq!(spans[2].style, base);
    }
}
