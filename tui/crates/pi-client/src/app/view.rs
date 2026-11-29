use crate::components::Overlay;
use crate::components::input::BORDER_ROWS;
use crate::components::split_layout::MIN_CHAT_ROWS;
use crate::components::queue_panel;
use crate::components::scrollbar::Thumbs;

use crate::components::status_bar::{StatusBarContext, UsageStats};
use crate::components::usage_modal::UsageModalContext;
use crate::selection::{self, SelectableZone, SelectionZone, ZoneRegistry};
use crate::theme;
use crate::plugin_types::CursorStyle;
use pi_providers::RequestOptions;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Widget};

use super::{App, KeyboardOwner};

const PICKING_ARROW: &str = " → ";

/// A tab without an input box, a finished task's or a moved call's, has
/// only this hint to say how to get out and where to stop it.
pub(super) const NO_INPUT_TAB_HINT: &str = " esc back · ctrl+x tasks ";

struct ViewLayout {
    msg_area: Rect,
    bottom_area: Rect,
    status_area: Rect,
    queue_area: Rect,
    panel_windows: Vec<(usize, Rect)>,
    input_area: Rect,
    bottom_takeover: bool,
}

impl App {
    fn prompt_open(&self) -> bool {
        self.permission_prompt.is_open()
    }

    pub(super) fn form_visible(&self) -> bool {
        self.prompt_open()
    }

    /// The caret of {owner}, the holder of the keyboard: the input box's
    /// {input}, the permission prompt's {prompt}, the focused window's own, or
    /// the {picker} one for a picker. None for an owner with no text field.
    fn keyboard_caret(
        &self,
        owner: KeyboardOwner,
        input: Option<Position>,
        prompt: Option<Position>,
        picker: Option<Position>,
    ) -> Option<Position> {
        match owner {
            KeyboardOwner::Chat => input,
            KeyboardOwner::Permission => prompt,
            KeyboardOwner::Search
            | KeyboardOwner::FilePicker
            | KeyboardOwner::RewindPicker
            | KeyboardOwner::ThemePicker
            | KeyboardOwner::ModelPicker => picker,
            KeyboardOwner::Alert
            | KeyboardOwner::Help
            | KeyboardOwner::Usage
            | KeyboardOwner::Btw
            | KeyboardOwner::Queue => None,
        }
    }

    /// Whether the chat input would land in a box the user can see: nothing
    /// covering it, no form in the bottom panel, and a {area} tall enough to
    /// leave the box a text row.
    pub(crate) fn input_live(&self, area: Rect) -> bool {
        self.chat_accepts_input()
            && !self.any_overlay_open()
            && self.compute_layout(area).input_area.height > BORDER_ROWS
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

        let ((overlay_rect, caret, prompt_caret, picker_caret), thumbs) = Thumbs::record(|| {
            self.render_background(frame);
            self.render_messages(frame, &layout, render_chat);
            let (caret, prompt_caret) = self.render_bottom_panel(frame, &layout);
            let (overlay_rect, picker_caret) = self.render_picker_overlays(frame, &layout, owner);
            self.render_status_bar(frame, layout.status_area, render_chat);
            let overlay_rect = self.render_top_modals(frame, overlay_rect);
            (overlay_rect, caret, prompt_caret, picker_caret)
        });
        self.register_zones(&layout, overlay_rect);
        self.apply_selection(frame, render_chat, &thumbs);
        self.keyboard_caret(owner, caret, prompt_caret, picker_caret)
    }

    /// Whether the terminal draws the caret. Only the chat input stopped
    /// painting its own; every other field still paints one.
    pub(crate) fn shows_terminal_cursor(&self) -> bool {
        self.keyboard_owner() == KeyboardOwner::Chat
    }

    /// The caret shape the terminal draws; `None` keeps whatever the user
    /// configured their terminal to draw, which is what an idle chat wants.
    pub(crate) fn cursor_style(&self) -> Option<CursorStyle> {
        None
    }

    fn compute_layout(&self, area: Rect) -> ViewLayout {
        // The full-width status bar comes first, so the panel below only ever
        // deals with the content region above it.
        let [content, status_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);

        let bottom_takeover = self.form_visible();
        let max_bottom = content.height.saturating_sub(MIN_CHAT_ROWS);
        let bottom_height = if self.permission_prompt.is_open() {
            self.permission_prompt.height(content.width).min(max_bottom)
        } else if self.form_visible() {
            self.input_box.height(content.width).min(max_bottom)
        } else if self.chat_accepts_input() {
            queue_panel::height(self.active_queue_len())
                + self.input_box.height(content.width).min(max_bottom)
        } else {
            1
        };

        let [msg_area, bottom_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(bottom_height)]).areas(content);

        let queue_height = if bottom_takeover {
            0
        } else {
            queue_panel::height(self.active_queue_len())
        };

        let constraints = [Constraint::Length(queue_height), Constraint::Min(1)];

        let areas = Layout::vertical(constraints).split(bottom_area);
        let queue_area = areas[0];
        let input_area = areas[areas.len() - 1];

        ViewLayout {
            msg_area,
            bottom_area,
            status_area,
            queue_area,
            panel_windows: Vec::new(),
            input_area,
            bottom_takeover,
        }
    }

    fn render_background(&self, frame: &mut Frame) {
        let bg =
            Block::default().style(ratatui::style::Style::new().bg(theme::current().background));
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

    /// Returns the cell the input box drew its caret in and the cell the
    /// permission prompt drew its deny field's in, when they drew one at all.
    /// A prompt or a chat that takes no messages takes the box off screen, and
    /// a box scrolled off its own viewport draws without a caret. A running
    /// subagent's chat keeps the box, so a message can be queued for that
    /// subagent while watching it.
    fn render_bottom_panel(
        &mut self,
        frame: &mut Frame,
        layout: &ViewLayout,
    ) -> (Option<Position>, Option<Position>) {
        if self.permission_prompt.is_open() {
            let prompt_caret = self.permission_prompt.view(frame, layout.bottom_area);
            return (None, prompt_caret);
        } else if !self.chat_accepts_input() {
            let hint = Line::from(Span::styled(NO_INPUT_TAB_HINT, theme::current().tool_dim));
            let sep = Block::default()
                .borders(Borders::TOP)
                .border_style(self.separator_style())
                .title_top(hint.right_aligned());
            frame.render_widget(sep, layout.bottom_area);
        } else if layout.bottom_area.height > 0 {
            let queue_entries = self.active_queue_entries();
            let focus = self.queue.focus().filter(|_| self.is_main_chat());
            queue_panel::view(frame, layout.queue_area, &queue_entries, focus);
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
        if self.rewind_picker.is_open() {
            record(
                KeyboardOwner::RewindPicker,
                self.rewind_picker.view(frame, full),
            );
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

        (overlay_rect, picker_caret)
    }

    fn render_top_modals(
        &mut self,
        frame: &mut Frame,
        mut overlay_rect: Rect,
    ) -> Rect {
        let full = frame.area();
        let r = self.btw_modal.view(frame, full);
        if r.width > 0 {
            overlay_rect = r;
        }
        let r = self.help_modal.view(frame, full);
        if r.width > 0 {
            overlay_rect = r;
        }
        if self.usage_modal.is_open() {
            let ctx = UsageModalContext {
                total: &self.state.token_usage,
                total_cost: self.state.cost,
                total_list_cost: self.state.subsidised_list_cost,
                by_model: self.state.session.usage_by_model(),
                model: &self.state.model,
                fast: self.state.fast,
                clock_format: self.ui_config.clock_format,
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
        overlay_rect
    }

    fn render_status_bar(&mut self, frame: &mut Frame, status_area: Rect, render_chat: usize) {
        let chat = &self.chats[render_chat];
        let chat_name = (self.chats.len() > 1).then_some(chat.name.as_str());
        // Only the session's model is at hand here, and a subagent may run on
        // another, so a subagent's options are shown as stored.
        let opts = chat.opts.unwrap_or(RequestOptions {
            thinking: self.state.thinking.shown(&self.state.model),
            fast: self.state.fast,
        });
        let (mode_label, mode_style) = self.mode_label();
        let picking = self
            .picking
            .as_ref()
            .filter(|_| chat.model_id.is_none())
            .map(|picked| format!("{}{PICKING_ARROW}{picked}", self.state.session.model));
        let ctx = StatusBarContext {
            status: &self.status,
            motion: self.status_motion(),
            mode_label,
            mode_style,
            model_id: picking
                .as_deref()
                .or(chat.model_id.as_deref())
                .unwrap_or(&self.state.session.model),
            stats: UsageStats {
                global_cost: self.state.cost,
                context_size: chat.context_size,
                cost: chat.cost,
                list_cost: chat.list_cost,
                subsidy_source: self.state.model.subsidised_by.clone(),
                context_window: self.state.model.context_window,
                show_global: self.chats.len() > 1,
            },
            auto_scroll: chat.auto_scroll(),
            chat_name,
            thinking_label: opts.thinking.status_label(),
            fast: opts.fast,
            workflow: self.state.workflow,
            restricted: self.trust.question().is_some(),
            yolo: self.permissions.is_yolo(),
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
            self.zones.push_overlay(layout.bottom_area);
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
