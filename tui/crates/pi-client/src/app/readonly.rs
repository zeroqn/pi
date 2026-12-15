//! The footer badge and the read-only switch.
//!
//! The badge has four labels: `[BASH]` while the box holds a shell line,
//! `[READ-ONLY]` while the extension says the mode is on, `[POTETO]` or
//! `[WAYFINDER]` while pstack publishes the workflow that is on, and `[BUILD]`
//! otherwise. `[PLAN]` went with plan mode, which pi's wire could not express.
//!
//! Read-only mode is `pi-readonly-mode`'s, not this client's: the switch sends
//! the extension's `/readonly` command and the badge reads the status line the
//! extension publishes back. Nothing here keeps its own copy of the answer — a
//! keypress is a request, and the extension can refuse it (a spawning session
//! holds this one read-only) or defer it (background shells are still running).
//!
//! The workflow label is pstack's the same way: its mode row names the mode and
//! the badge takes it, so the bar does not draw that row (`StatusBar::status_rows`
//! is where the row is dropped). A row naming no mode — the loop count, the `off`
//! note — leaves the badge at `[BUILD]`, because nothing here keeps a copy of the
//! mode the row no longer states.

use std::borrow::Cow;

use crate::components::status_bar::{POTETO_BADGE, WAYFINDER_BADGE};
use crate::components::Action;
use crate::theme;
use ratatui::style::{Color, Modifier, Style};

use super::App;

/// The status key `pi-readonly-mode` publishes under.
pub(crate) const READ_ONLY_STATUS_KEY: &str = "readonly-mode";
/// The extension command that flips the mode.
pub(crate) const READ_ONLY_COMMAND: &str = "/readonly";
const READ_ONLY_MISSING_MSG: &str =
    "read-only mode needs the readonly-mode extension: /readonly is not a host command in this session";

impl App {
    /// The switch: the host's own command, sent straight to the driver.
    ///
    /// It cannot go through the queue. pi handles an extension command before
    /// any turn starts and answers `disposition: "handled"`, so no
    /// `queue_update` ever comes back and the entry would sit in the panel
    /// forever. And a `/readonly` the host never advertised would reach the
    /// model as ordinary text, so the command has to be one the host listed.
    pub(super) fn toggle_read_only(&mut self) -> Vec<Action> {
        if !self.command_palette.has_command(READ_ONLY_COMMAND) {
            self.flash(READ_ONLY_MISSING_MSG.into());
            return vec![];
        }
        vec![Action::ToggleReadOnly]
    }

    pub(crate) fn is_bash_input(&self) -> bool {
        self.input_box.buffer.value().starts_with('!')
    }

    /// The mode the extension says is on. Read from the status line it publishes,
    /// which a resume republishes on `session_start`, so the badge cannot drift
    /// from the guard that is actually in force.
    pub(super) fn read_only(&self) -> bool {
        self.status_bar.has_status(READ_ONLY_STATUS_KEY)
    }

    pub(super) fn badge(&self) -> (Cow<'static, str>, Style) {
        let label: Cow<'static, str> = if self.is_bash_input() {
            "[BASH]".into()
        } else if self.read_only() {
            "[READ-ONLY]".into()
        } else if let Some(label) = self.status_bar.pstack_badge() {
            label.into()
        } else {
            "[BUILD]".into()
        };
        let style = Style::new()
            .fg(self.effective_mode_color())
            .add_modifier(Modifier::BOLD);
        (label, style)
    }

    pub(super) fn effective_mode_color(&self) -> Color {
        let theme = theme::current();
        if self.is_bash_input() {
            theme.mode_bash
        } else if self.read_only() {
            theme.mode_read_only
        } else {
            match self.status_bar.pstack_badge() {
                Some(POTETO_BADGE) => theme.mode_poteto,
                Some(WAYFINDER_BADGE) => theme.mode_wayfinder,
                _ => theme.mode_build,
            }
        }
    }

    /// The composer frame's style: dim while the agent in front works, so a
    /// running task's tab reads busy like a streaming main chat.
    ///
    /// Idle, the frame carries what the box is set to be — the colour of a shell
    /// line, of the read-only switch, or else the thinking level the next call
    /// reasons with. The level is the frame's own signal, as pi's editor border is;
    /// the badge in the bar keeps naming the mode, which the frame no longer colours.
    pub(super) fn separator_style(&self) -> Style {
        if self.active_chat_working() {
            theme::current().input_border
        } else if self.is_bash_input() {
            Style::new().fg(theme::current().mode_bash)
        } else if self.read_only() {
            Style::new().fg(theme::current().mode_read_only)
        } else {
            Style::new().fg(theme::current().thinking_border(self.state.thinking))
        }
    }
}
