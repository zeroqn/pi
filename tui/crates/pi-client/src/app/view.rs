use crate::components::Overlay;
use crate::components::folded_dialog_line;
use crate::components::queue_panel;
use crate::components::scrollbar::Thumbs;

use crate::components::status_bar::{StatusBarContext, UsageStats};
use crate::components::usage_modal::UsageModalContext;
use crate::selection::{self, SelectableZone, SelectionZone, ZoneRegistry};
use crate::theme;
use pi_providers::RequestOptions;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Widget};

use super::{App, KeyboardOwner};

/// The one floor that protects the chat from vanishing: the app clamps the bottom panel against it, so
/// no feature can shrink the chat below this no matter how it grows.
const MIN_CHAT_ROWS: u16 = 2;

/// A tab without an input box, a finished task's or a moved call's, has
/// only this hint to say how to get out and where to stop it.
pub(super) const NO_INPUT_TAB_HINT: &str = " esc back · ctrl+x tasks ";

/// One widget block: each line a row, indented one cell the way pi's own widgets are, clipped rather
/// than wrapped so a widget can never take more rows than the layout gave it.
fn render_widget_rows(frame: &mut Frame, area: Rect, rows: &[&str]) {
    if area.height == 0 {
        return;
    }
    let style = Style::new().fg(theme::current().foreground);
    let lines: Vec<Line> = rows
        .iter()
        .take(usize::from(area.height))
        .map(|row| Line::from(vec![Span::raw(" "), Span::styled((*row).to_string(), style)]))
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

struct ViewLayout {
    msg_area: Rect,
    status_area: Rect,
    queue_area: Rect,
    panel_windows: Vec<(usize, Rect)>,
    /// The composer's own rows, or a host dialog's / the hint's when one takes the panel.
    editor_area: Rect,
    /// Extension widget rows pinned above and below the composer (`setWidget`).
    widgets_above: Rect,
    widgets_below: Rect,
    input_area: Rect,
    bottom_takeover: bool,
}

impl App {
    fn prompt_open(&self) -> bool {
        self.choice_prompt.is_open()
    }

    pub(super) fn form_visible(&self) -> bool {
        self.prompt_open()
    }

    /// The caret of {owner}, the holder of the keyboard: the input box's
    /// {input}, a host dialog's {prompt}, the focused window's own, or the
    /// {picker} one for a picker. None for an owner with no text field.
    fn keyboard_caret(
        &self,
        owner: KeyboardOwner,
        input: Option<Position>,
        prompt: Option<Position>,
        picker: Option<Position>,
        dialog: Option<Position>,
    ) -> Option<Position> {
        match owner {
            KeyboardOwner::Chat => input,
            KeyboardOwner::Choice => prompt,
            KeyboardOwner::TextPrompt => dialog,
            KeyboardOwner::Search
            | KeyboardOwner::FilePicker
            | KeyboardOwner::ForkPicker
            | KeyboardOwner::ThemePicker
            | KeyboardOwner::ModelPicker
            | KeyboardOwner::SessionPicker => picker,
            KeyboardOwner::Alert | KeyboardOwner::Help | KeyboardOwner::Usage | KeyboardOwner::Queue => {
                None
            }
        }
    }

    /// Returns the cell the terminal cursor belongs on, so an IME draws its
    /// preedit there: the input box's caret, or while an overlay owns the
    /// keyboard, the caret of the field its keys reach. None when that field
    /// wraps, is clipped, or the overlay has no field.
    ///
    /// Where the caret was drawn is a separate question, and a caret-anchored
    /// float is placed from that: the caret outlives an overlay taking focus,
    /// or a window on it would jump to the middle of the screen the moment it
    /// started reading keys.
    pub fn view(&mut self, frame: &mut Frame) -> Option<Position> {
        let layout = self.compute_layout(frame.area());
        let render_chat = self.active_chat;
        let owner = self.keyboard_owner();

        let ((overlay_rect, caret, prompt_caret, picker_caret, dialog_caret), thumbs) = Thumbs::record(|| {
            self.render_background(frame);
            self.render_messages(frame, &layout, render_chat);
            self.render_widgets(frame, &layout);
            let (caret, prompt_caret) = self.render_bottom_panel(frame, &layout);
            let (overlay_rect, picker_caret) = self.render_picker_overlays(frame, &layout, owner);
            self.render_status_bar(frame, layout.status_area, render_chat);
            let (overlay_rect, dialog_caret) = self.render_top_modals(frame, overlay_rect);
            (overlay_rect, caret, prompt_caret, picker_caret, dialog_caret)
        });
        self.register_zones(&layout, overlay_rect);
        self.apply_selection(frame, render_chat, &thumbs);
        self.keyboard_caret(owner, caret, prompt_caret, picker_caret, dialog_caret)
    }

    /// Whether the terminal draws the caret. Only the chat input stopped
    /// painting its own; every other field still paints one.
    pub(crate) fn shows_terminal_cursor(&self) -> bool {
        self.keyboard_owner() == KeyboardOwner::Chat
    }

    fn compute_layout(&self, area: Rect) -> ViewLayout {
        // The full-width status bar comes first, so the panel below only ever
        // deals with the content region above it. Extension statuses get the rows
        // under the bar, which is where pi's own footer draws them: one row when
        // they fit across the width, more when they do not.
        let status_height = 1 + self.status_bar.status_height(area.width);
        let [content, status_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(status_height)]).areas(area);

        let bottom_takeover = self.form_visible();
        // A folded text dialog gives its popup's rows back to the transcript and keeps one row above the
        // composer saying where the question went. The choice card folds inside its own band, so its
        // height already answers for itself.
        let folded_text_prompt = self.text_prompt.is_folded();
        let composer_height = if self.choice_prompt.is_open() {
            self.choice_prompt.height(content.width)
        } else if self.form_visible() {
            self.input_box.height(content.width)
        } else if self.chat_accepts_input() {
            let band = if folded_text_prompt {
                1
            } else {
                queue_panel::height(self.active_queue_len())
            };
            band + self.input_box.height(content.width)
        } else {
            1
        };

        // The composer keeps its rows before a widget gets any: a widget is decoration, and the box the
        // user types into is not. Both then yield to the chat's own minimum window.
        let max_bottom = content.height.saturating_sub(MIN_CHAT_ROWS);
        let composer_height = composer_height.min(max_bottom);
        let room = max_bottom - composer_height;
        let above_height = self.widgets.height(false).min(room);
        let below_height = self.widgets.height(true).min(room - above_height);
        let bottom_height = above_height + composer_height + below_height;

        let [msg_area, bottom_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(bottom_height)]).areas(content);
        let [widgets_above, rest] =
            Layout::vertical([Constraint::Length(above_height), Constraint::Min(0)]).areas(bottom_area);
        let [editor_area, widgets_below] =
            Layout::vertical([Constraint::Length(composer_height), Constraint::Min(0)]).areas(rest);

        let queue_height = if bottom_takeover {
            0
        } else if folded_text_prompt {
            1
        } else {
            queue_panel::height(self.active_queue_len())
        };

        let constraints = [Constraint::Length(queue_height), Constraint::Min(1)];

        let areas = Layout::vertical(constraints).split(editor_area);
        let queue_area = areas[0];
        let input_area = areas[areas.len() - 1];

        ViewLayout {
            msg_area,
            status_area,
            queue_area,
            panel_windows: Vec::new(),
            editor_area,
            widgets_above,
            widgets_below,
            input_area,
            bottom_takeover,
        }
    }

    /// Extension widgets (`setWidget`): plain lines above and below the composer, in key order. They are
    /// not selectable and take no focus — an extension pins text here, it does not get a widget.
    fn render_widgets(&self, frame: &mut Frame, layout: &ViewLayout) {
        if self.widgets.is_empty() {
            return;
        }
        render_widget_rows(frame, layout.widgets_above, &self.widgets.rows(false));
        render_widget_rows(frame, layout.widgets_below, &self.widgets.rows(true));
    }

    /// The window's own background, which is the terminal's unless the config or the theme says
    /// otherwise ([`crate::theme::background`]): painting a theme's colour over every cell is what made
    /// the client opaque next to pi's own TUI.
    fn render_background(&self, frame: &mut Frame) {
        let bg = Block::default().style(ratatui::style::Style::new().bg(theme::background()));
        bg.render(frame.area(), frame.buffer_mut());
    }

    fn render_messages(&mut self, frame: &mut Frame, layout: &ViewLayout, render_chat: usize) {
        let accent = self.effective_mode_color();
        self.chats[render_chat].set_accent(accent);
        let images_visible = !self.any_overlay_open();
        self.chats[render_chat].view(
            frame,
            layout.msg_area,
            self.selection_state.is_some(),
            images_visible,
        );
    }

    /// Returns the cell the input box drew its caret in and the cell a host
    /// dialog drew its field's in, when they drew one at all.
    /// A prompt or a chat that takes no messages takes the box off screen, and
    /// a box scrolled off its own viewport draws without a caret. A running
    /// subagent's chat keeps the box, so a message can be queued for that
    /// subagent while watching it.
    fn render_bottom_panel(
        &mut self,
        frame: &mut Frame,
        layout: &ViewLayout,
    ) -> (Option<Position>, Option<Position>) {
        if self.choice_prompt.is_open() {
            let prompt_caret = self.choice_prompt.view(frame, layout.editor_area);
            return (None, prompt_caret);
        } else if !self.chat_accepts_input() {
            let hint = Line::from(Span::styled(NO_INPUT_TAB_HINT, theme::current().tool_dim));
            let sep = Block::default()
                .borders(Borders::TOP)
                .border_style(self.separator_style())
                .title_top(hint.right_aligned());
            frame.render_widget(sep, layout.editor_area);
        } else if layout.editor_area.height > 0 {
            if self.text_prompt.is_folded() {
                // The row the folded popup left behind, in the band the queue would have taken.
                frame.render_widget(Paragraph::new(folded_dialog_line()), layout.queue_area);
            } else {
                let queue_entries = self.active_queue_entries();
                let focus = self.queue.focus().filter(|_| self.is_main_chat());
                queue_panel::view(frame, layout.queue_area, &queue_entries, focus);
            }
            let placeholder = self.input_placeholder();
            let caret = self.input_box.view(
                frame,
                layout.input_area,
                placeholder,
                self.separator_style(),
                None,
            );
            self.command_palette
                .view(frame, layout.input_area, &self.input_box.buffer);
            return (caret, None);
        }
        (None, None)
    }

    /// A later picker is drawn over an earlier one. {overlay_rect} is the
    /// topmost picker's, and the caret is the one of the picker that is
    /// {owner}, None when {owner} is not a picker.
    fn render_picker_overlays(
        &mut self,
        frame: &mut Frame,
        layout: &ViewLayout,
        owner: KeyboardOwner,
    ) -> (Rect, Option<Position>) {
        let mut overlay_rect = Rect::default();
        let mut picker_caret = None;
        let full = frame.area();
        let mut record = |picker: KeyboardOwner, (rect, caret): (Rect, Option<Position>)| {
            overlay_rect = rect;
            if picker == owner {
                picker_caret = caret;
            }
        };

        if self.search_modal.is_open() {
            record(
                KeyboardOwner::Search,
                self.search_modal.view(frame, layout.msg_area),
            );
        }
        if self.file_picker.is_open() {
            record(
                KeyboardOwner::FilePicker,
                self.file_picker.view(frame, full),
            );
        }
        if self.fork_picker.is_open() {
            record(KeyboardOwner::ForkPicker, self.fork_picker.view(frame, full));
        }
        if self.theme_picker.is_open() {
            record(
                KeyboardOwner::ThemePicker,
                self.theme_picker.view(frame, full),
            );
        }
        if self.model_picker.is_open() {
            record(
                KeyboardOwner::ModelPicker,
                self.model_picker.view(frame, full),
            );
        }
        if self.session_picker.is_open() {
            record(
                KeyboardOwner::SessionPicker,
                self.session_picker.view(frame, full),
            );
        }

        (overlay_rect, picker_caret)
    }

    fn render_top_modals(
        &mut self,
        frame: &mut Frame,
        mut overlay_rect: Rect,
    ) -> (Rect, Option<Position>) {
        let full = frame.area();
        let r = self.help_modal.view(frame, full);
        if r.width > 0 {
            overlay_rect = r;
        }
        if self.usage_modal.is_open() {
            let ctx = UsageModalContext {
                total: &self.state.token_usage,
                total_cost: self.state.cost,
                by_model: self.state.session.usage_by_model(),
            };
            let r = self.usage_modal.view(frame, full, &ctx);
            if r.width > 0 {
                overlay_rect = r;
            }
        }
        let r = self.alert_modal.view(frame, full);
        if r.width > 0 {
            overlay_rect = r;
        }
        // The host's text dialog is drawn last: it is the one thing on screen the host is blocked on.
        let (r, caret) = self.text_prompt.view(frame, full);
        if r.width > 0 {
            overlay_rect = r;
        }
        (overlay_rect, caret)
    }

    fn render_status_bar(&mut self, frame: &mut Frame, status_area: Rect, render_chat: usize) {
        let chat = &self.chats[render_chat];
        let chat_name = (self.chats.len() > 1).then_some(chat.name.as_str());
        // Only the session's model is at hand here, and a stored subagent's tab may name another, so a
        // subagent's options are shown as stored.
        let opts = chat.opts.unwrap_or(RequestOptions {
            thinking: self.state.thinking.shown(&self.state.model),
        });
        let (mode_label, mode_style) = self.badge();
        let ctx = StatusBarContext {
            status: &self.status,
            motion: self.status_motion(),
            mode_label,
            mode_style,
            model_id: chat.model_id.as_deref().unwrap_or(&self.state.session.model),
            stats: UsageStats {
                global_cost: self.state.cost,
                context_size: chat.context_size,
                cost: chat.cost,
                list_cost: chat.list_cost,
                // pi sends one price per model and no subsidy source, so there is no reference figure to
                // attribute; a flat-subscription turn arrives priced at zero instead.
                subsidy_source: None,
                context_window: self.state.model.context_window,
                show_global: self.chats.len() > 1,
            },
            auto_scroll: chat.auto_scroll(),
            chat_name,
            thinking_label: opts
                .thinking
                .status_label()
                .map(std::borrow::Cow::Owned),
            // Fast mode and workflow mode were maki's agent asking for a different request shape and tool
            // set; pi's wire has neither, so the bar never advertises them.
            fast: false,
            workflow: false,
            restricted: self.trust.question().is_some(),
            yolo: false,
        };
        self.status_bar.view(frame, status_area, &ctx);
    }

    fn register_zones(&mut self, layout: &ViewLayout, overlay_rect: Rect) {
        // Push order = z-order. zone_at() walks in reverse, so later entries win.
        self.zones = ZoneRegistry::new();

        self.zones.push(SelectableZone {
            area: layout.msg_area,
            zone: SelectionZone::Messages,
        });

        if layout.input_area.height > 0 && !layout.bottom_takeover && self.chat_accepts_input() {
            let input_inner = Rect::new(
                layout.input_area.x,
                layout.input_area.y + 1,
                layout.input_area.width,
                layout.input_area.height.saturating_sub(2),
            );
            self.zones.push(SelectableZone {
                area: input_inner,
                zone: SelectionZone::Input,
            });
        }

        self.zones.push_overlay(layout.status_area);

        if self.form_visible() || !self.chat_accepts_input() {
            self.zones.push_overlay(layout.editor_area);
        }

        for &(_, rect) in &layout.panel_windows {
            self.zones.push_overlay(selection::inset_border(rect));
        }

        if layout.queue_area.height > 0 && !layout.bottom_takeover {
            self.zones.push_overlay(layout.queue_area);
        }

        if overlay_rect.width > 0 {
            self.zones
                .push_overlay(selection::inset_border(overlay_rect));
        }

        // Overlay zone was removed (e.g. dialog closed), drop the dangling selection
        if let Some(ref state) = self.selection_state
            && state.sel().zone == SelectionZone::Overlay
            && self.zones.find_area(state.sel().area).is_none()
        {
            self.selection_state = None;
        }
    }

    fn apply_selection(&mut self, frame: &mut Frame, render_chat: usize, thumbs: &Thumbs) {
        let Some(ref state) = self.selection_state else {
            return;
        };

        let sel = state.sel();
        if let Some(screen_sel) = self.screen_selection(sel, render_chat) {
            selection::apply_highlight(
                frame.buffer_mut(),
                sel.highlight_area(),
                &screen_sel,
                thumbs,
            );
        }
        if state.is_pending_copy() {
            let sel = *sel;
            self.copy_selection(frame.buffer_mut(), &sel, render_chat, thumbs);
        }
    }
}
