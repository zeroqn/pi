use std::collections::HashSet;

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher};

use crate::animation::{animation_elapsed_ms, spinner_str};
use crate::components::Overlay;
use crate::components::keybindings::key;
use crate::components::{hint_line, is_ctrl, render_field};
use crate::repaint::Cadence;
use crate::text_buffer::TextBuffer;
use crate::theme;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const NO_MATCHES: &str = "No matches";
const ERROR_LABEL: &str = "Error: ";
/// The panel's top rule and its bottom rule, one row each.
const RULES: u16 = 1;
const SEARCH_ROW: u16 = 1;
/// The blank line under the top rule and the one above the bottom rule, together.
const PANEL_PAD: u16 = 2;
/// pi draws its search field with a blank line under it, so the field reads as apart from the list
/// (`session-selector.ts:431-433`).
const SEARCH_GAP: u16 = 1;
const DETAIL_RIGHT_PAD: u16 = 1;

/// Key and action pairs for the line under the list, empty for none.
type Hints = &'static [(&'static str, &'static str)];

/// Which items a query leaves, in the order they are drawn, given every item and the query.
///
/// The default is nucleo's fuzzy match over the labels; a list with its own query dialect — the session
/// picker, whose `re:` and `"phrase"` search pi defines — supplies one instead.
type Filter<T> = Box<dyn Fn(&[T], &str) -> Vec<usize>>;

pub trait PickerItem {
    fn label(&self) -> &str;
    /// Drawn dim before the label, on the same line: the threaded session list's `├─`/`└─` guides.
    fn prefix(&self) -> &str {
        ""
    }
    fn suffix(&self) -> Option<&str> {
        None
    }
    fn detail(&self) -> Option<&str> {
        None
    }
    fn section(&self) -> Option<&str> {
        None
    }
    fn is_spinning(&self) -> bool {
        false
    }
    fn is_highlighted(&self) -> bool {
        false
    }
    /// Drawn in pi's warning colour, which this client names `warning` too: the session picker marks a
    /// session something gave a name to (`session-selector.ts:505`).
    fn is_named(&self) -> bool {
        false
    }
    /// Drawn in place of its section header, so the cursor can land on the
    /// section itself. It stands out by style, so it gets no spacer above.
    fn is_section_row(&self) -> bool {
        false
    }
    /// Left out of the list until a search reaches for it.
    fn is_hidden(&self) -> bool {
        false
    }
}

impl PickerItem for String {
    fn label(&self) -> &str {
        self
    }
}

/// What a list says above its search field: what it is on the left, the state it is in on the right, and
/// the hint lines under it. pi's session selector draws its query dialect and its keys there
/// (`session-selector.ts:146-170`), and the owner words them.
pub struct Header {
    pub left: String,
    pub right: String,
    pub hints: Vec<Line<'static>>,
}

pub enum PickerAction<T> {
    Consumed,
    Select(T),
    Toggle,
    Close,
    /// A one-line prompt was answered: the text, trimmed.
    Submit(String),
    /// A one-line prompt was dismissed, by `Esc` or `Ctrl+C`.
    CancelPrompt,
}

/// One line of text the list is asking for. pi's rename panel is the selector's own panel with the list
/// replaced by a title, a field and the keys that end it (`session-selector.ts:860-880`).
pub struct Prompt {
    title: String,
    buffer: TextBuffer,
    hint: Line<'static>,
}

pub struct ListPicker<T> {
    state: Option<State<T>>,
    max_visible: Option<u16>,
    footer: Hints,
    error_text: Option<String>,
    /// The block above the list: what the list is, the state it is in, and its hint lines.
    header: Option<Header>,
    filter: Option<Filter<T>>,
    /// Draw pi's `› ` on the cursor row: the session picker stands in for a selector that marks it
    /// (`session-selector.ts:490`), and the client's own lists highlight the row with colour alone.
    marker: bool,
    /// Stop at the ends of the list rather than wrap: pi's session selector clamps there (`:620-626`) and
    /// its other selectors wrap (`select-list.ts:150-157`).
    clamp: bool,
    /// A line of text the list is asking for, drawn in place of it until it is answered.
    prompt: Option<Prompt>,
}

struct State<T> {
    items: Vec<T>,
    filtered: Vec<usize>,
    selected: usize,
    search: TextBuffer,
    scroll_offset: usize,
    viewport_height: usize,
    inner_area: Rect,
    enabled: Option<Vec<bool>>,
    matcher: Matcher,
    notice: Option<String>,
}

impl<T: PickerItem> State<T> {
    fn new(items: Vec<T>, filter: Option<&Filter<T>>) -> Self {
        let mut state = Self {
            items,
            filtered: Vec::new(),
            selected: 0,
            search: TextBuffer::new(String::new()),
            scroll_offset: 0,
            viewport_height: 20,
            inner_area: Rect::default(),
            enabled: None,
            matcher: Matcher::new(Config::DEFAULT),
            notice: None,
        };
        state.rebuild_filter(filter);
        state
    }

    fn replace_items(&mut self, items: Vec<T>, filter: Option<&Filter<T>>) {
        self.items = items;
        self.rebuild_filter(filter);
        self.clamp_selection();
    }

    fn rebuild_filter(&mut self, filter: Option<&Filter<T>>) {
        let query = self.search.value();
        if let Some(filter) = filter {
            self.filtered = filter(&self.items, query);
            return;
        }
        if query.is_empty() {
            self.filtered = (0..self.items.len())
                .filter(|&idx| !self.items[idx].is_hidden())
                .collect();
        } else {
            let pattern = Pattern::new(
                query,
                CaseMatching::Smart,
                Normalization::Smart,
                AtomKind::Fuzzy,
            );
            // Create labels with their original indices
            let labeled: Vec<(usize, &str)> = self
                .items
                .iter()
                .enumerate()
                .map(|(idx, item)| (idx, item.label()))
                .collect();
            let matches: HashSet<&str> = pattern
                .match_list(labeled.iter().map(|(_, label)| *label), &mut self.matcher)
                .into_iter()
                .map(|(matched_str, _score)| matched_str)
                .collect();
            // Find back all indices that have matching labels
            self.filtered = labeled
                .into_iter()
                .filter(|(_, label)| matches.contains(label))
                .map(|(idx, _)| idx)
                .collect();
        }
    }

    fn clamp_selection(&mut self) {
        if self.filtered.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
        } else {
            self.selected = self.selected.min(self.filtered.len() - 1);
            self.scroll_offset = self.scroll_offset.min(self.selected);
        }
    }

    fn update_search_and_clamp(&mut self, filter: Option<&Filter<T>>) {
        self.rebuild_filter(filter);
        self.clamp_selection();
    }

    fn move_up(&mut self, clamp: bool) {
        let len = self.filtered.len();
        if len == 0 {
            return;
        }
        self.selected = match self.selected {
            0 if clamp => 0,
            0 => len - 1,
            selected => selected - 1,
        };
        self.ensure_visible();
    }

    fn page_up(&mut self) {
        let len = self.filtered.len();
        if len == 0 {
            return;
        }
        let step = self.viewport_height.max(1);
        self.selected = self.selected.saturating_sub(step);
        self.ensure_visible();
    }

    fn page_down(&mut self) {
        let len = self.filtered.len();
        if len == 0 {
            return;
        }
        let step = self.viewport_height.max(1);
        self.selected = (self.selected + step).min(len - 1);
        self.ensure_visible();
    }

    fn move_down(&mut self, clamp: bool) {
        let len = self.filtered.len();
        if len == 0 {
            return;
        }
        self.selected = match self.selected {
            selected if clamp && selected == len - 1 => selected,
            selected if selected == len - 1 => 0,
            selected => selected + 1,
        };
        self.ensure_visible();
    }

    fn ensure_visible(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        }
        let visual = visual_rows_in_range(
            &self.filtered,
            &self.items,
            self.scroll_offset,
            self.selected + 1,
        );
        if visual > self.viewport_height {
            self.scroll_offset = find_scroll_offset_for(
                &self.filtered,
                &self.items,
                self.selected,
                self.viewport_height,
            );
        }
        let max_offset =
            find_scroll_offset_for_bottom(&self.filtered, &self.items, self.viewport_height);
        self.scroll_offset = self.scroll_offset.min(max_offset);
    }

    fn selected_item_index(&self) -> Option<usize> {
        self.filtered.get(self.selected).copied()
    }
}

impl<T: PickerItem> ListPicker<T> {
    pub fn new() -> Self {
        Self {
            state: None,
            max_visible: None,
            footer: &[],
            error_text: None,
            header: None,
            filter: None,
            marker: false,
            clamp: false,
            prompt: None,
        }
    }

    pub fn with_max_visible(mut self, max: u16) -> Self {
        self.max_visible = Some(max);
        self
    }

    pub fn with_footer(mut self, hints: Hints) -> Self {
        self.footer = hints;
        self
    }

    /// A query dialect of the owner's own, replacing nucleo's fuzzy match over the labels.
    pub fn with_filter(mut self, filter: Filter<T>) -> Self {
        self.filter = Some(filter);
        self
    }

    /// Mark the cursor row with pi's `› `.
    pub fn with_cursor_marker(mut self) -> Self {
        self.marker = true;
        self
    }

    /// Stop at the ends of the list instead of wrapping around.
    pub fn with_clamped_navigation(mut self) -> Self {
        self.clamp = true;
        self
    }

    /// The block above the list: what the list is of, on the left, the state it is in on the right, and
    /// the hint lines under both.
    pub fn set_header(&mut self, header: Option<Header>) {
        self.header = header;
    }

    pub fn open(&mut self, items: Vec<T>) {
        let state = State::new(items, self.filter.as_ref());
        self.state = Some(state);
    }

    pub fn select(&mut self, index: usize) {
        if let Some(s) = self.state.as_mut() {
            s.selected = index.min(s.filtered.len().saturating_sub(1));
            s.ensure_visible();
        }
    }

    pub fn select_item_by(&mut self, predicate: impl Fn(&T) -> bool) -> bool {
        let Some(s) = self.state.as_mut() else {
            return false;
        };
        let Some(selected) = s
            .filtered
            .iter()
            .position(|&item_idx| predicate(&s.items[item_idx]))
        else {
            return false;
        };
        s.selected = selected;
        s.ensure_visible();
        true
    }

    pub fn set_error_text(&mut self, text: Option<String>) {
        self.error_text = text.map(|text| format!("{ERROR_LABEL}{text}"));
    }

    /// A dim line under the list, for state that is not an item.
    pub fn set_notice(&mut self, notice: Option<String>) {
        if let Some(s) = self.state.as_mut() {
            s.notice = notice;
        }
    }

    pub fn replace_items(&mut self, items: Vec<T>) {
        let filter = self.filter.as_ref();
        if let Some(s) = self.state.as_mut() {
            s.replace_items(items, filter);
        }
    }

    /// The query the search field holds, for a list whose owner filters the items itself.
    pub fn query(&self) -> &str {
        self.state.as_ref().map_or("", |s| s.search.value())
    }

    pub fn is_open(&self) -> bool {
        self.state.is_some()
    }

    pub fn cadence(&self) -> Cadence {
        Cadence::when(
            self.state
                .as_ref()
                .is_some_and(|s| s.items.iter().any(PickerItem::is_spinning)),
            Cadence::SPINNER,
        )
    }

    pub fn close(&mut self) {
        self.state = None;
    }

    pub fn contains(&self, pos: Position) -> bool {
        self.state
            .as_ref()
            .is_some_and(|s| s.inner_area.contains(pos))
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> PickerAction<T> {
        if self.prompt.is_some() {
            return self.handle_prompt_key(key);
        }
        if self.state.is_none() {
            return PickerAction::Close;
        }
        self.handle_ready_key(key)
    }

    fn handle_prompt_key(&mut self, key: KeyEvent) -> PickerAction<T> {
        let Some(mut prompt) = self.prompt.take() else {
            return PickerAction::Consumed;
        };
        if key::QUIT.matches(key) || key.code == KeyCode::Esc {
            return PickerAction::CancelPrompt;
        }
        if key.code == KeyCode::Enter {
            // The prompt stays taken: the answer ends it.
            return PickerAction::Submit(prompt.buffer.value().trim().to_string());
        }
        if key::DELETE_WORD.matches(key) {
            prompt.buffer.remove_word_before_cursor();
        } else if !is_ctrl(&key) {
            match key.code {
                KeyCode::Char(c) => prompt.buffer.push_char(c),
                KeyCode::Backspace => prompt.buffer.remove_char(),
                KeyCode::Delete => prompt.buffer.delete_char(),
                KeyCode::Left => prompt.buffer.move_left(),
                KeyCode::Right => prompt.buffer.move_right(),
                KeyCode::Home => prompt.buffer.move_home(),
                KeyCode::End => prompt.buffer.move_end(),
                _ => {}
            }
        }
        self.prompt = Some(prompt);
        PickerAction::Consumed
    }

    fn handle_ready_key(&mut self, key: KeyEvent) -> PickerAction<T> {
        let filter = self.filter.as_ref();
        let clamp = self.clamp;
        let s = self
            .state
            .as_mut()
            .expect("handle_ready_key called without state");

        if key::QUIT.matches(key) {
            self.state = None;
            return PickerAction::Close;
        }
        if key::DELETE_WORD.matches(key) {
            s.search.remove_word_before_cursor();
            s.update_search_and_clamp(filter);
            return PickerAction::Consumed;
        }
        if key::SCROLL_HALF_UP.matches(key) {
            s.page_up();
            return PickerAction::Consumed;
        }
        if key::SCROLL_HALF_DOWN.matches(key) {
            s.page_down();
            return PickerAction::Consumed;
        }
        if is_ctrl(&key) {
            return PickerAction::Consumed;
        }
        match key.code {
            KeyCode::Up => {
                s.move_up(clamp);
                PickerAction::Consumed
            }
            KeyCode::Down => {
                s.move_down(clamp);
                PickerAction::Consumed
            }
            KeyCode::PageUp => {
                s.page_up();
                PickerAction::Consumed
            }
            KeyCode::PageDown => {
                s.page_down();
                PickerAction::Consumed
            }
            KeyCode::Enter => {
                let idx = s.selected_item_index();
                if let (Some(enabled), Some(idx)) = (&mut s.enabled, idx) {
                    enabled[idx] = !enabled[idx];
                    return PickerAction::Toggle;
                }
                if s.enabled.is_some() {
                    return PickerAction::Consumed;
                }
                match idx {
                    Some(idx) => {
                        let mut state = self.state.take().unwrap();
                        PickerAction::Select(state.items.swap_remove(idx))
                    }
                    None => PickerAction::Consumed,
                }
            }
            KeyCode::Esc => {
                self.state = None;
                PickerAction::Close
            }
            KeyCode::Char(c) => {
                s.search.push_char(c);
                s.update_search_and_clamp(filter);
                PickerAction::Consumed
            }
            KeyCode::Backspace => {
                s.search.remove_char();
                s.update_search_and_clamp(filter);
                PickerAction::Consumed
            }
            KeyCode::Left => {
                s.search.move_left();
                PickerAction::Consumed
            }
            KeyCode::Right => {
                s.search.move_right();
                PickerAction::Consumed
            }
            KeyCode::Home => {
                s.search.move_home();
                PickerAction::Consumed
            }
            KeyCode::End => {
                s.search.move_end();
                PickerAction::Consumed
            }
            _ => PickerAction::Consumed,
        }
    }

    pub fn selected_item(&self) -> Option<&T> {
        let s = self.state.as_ref()?;
        s.selected_item_index().map(|i| &s.items[i])
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.state.as_ref().and_then(|s| s.selected_item_index())
    }

    /// Closes with the selected item, for pickers that commit on more than
    /// Enter. Stays open when nothing is selected.
    pub fn take_selected(&mut self) -> Option<T> {
        let idx = self.selected_index()?;
        let mut state = self.state.take()?;
        Some(state.items.swap_remove(idx))
    }

    /// Replaces the list with a one-line prompt: {value} as the text and {hint} under it. `Enter` answers
    /// with `PickerAction::Submit`, `Esc` or `Ctrl+C` with `CancelPrompt`, and the list comes back.
    pub fn ask(&mut self, title: impl Into<String>, value: &str, hint: Line<'static>) {
        let mut buffer = TextBuffer::new(String::new());
        buffer.insert_text(value);
        self.prompt = Some(Prompt {
            title: title.into(),
            buffer,
            hint,
        });
    }

    /// Whether a one-line prompt is up in place of the list.
    pub fn is_asking(&self) -> bool {
        self.prompt.is_some()
    }

    pub fn handle_paste(&mut self, text: &str) {
        if let Some(prompt) = self.prompt.as_mut() {
            prompt.buffer.insert_text(text);
            return;
        }
        let filter = self.filter.as_ref();
        let Some(s) = self.state.as_mut() else {
            return;
        };
        s.search.insert_text(text);
        s.update_search_and_clamp(filter);
    }

    pub fn scroll(&mut self, delta: i32) {
        let Some(s) = self.state.as_mut() else {
            return;
        };
        if delta > 0 {
            s.scroll_offset = s.scroll_offset.saturating_sub(delta as usize);
        } else {
            let total_visual = visual_rows_in_range(&s.filtered, &s.items, 0, s.filtered.len());
            let max_offset = if total_visual <= s.viewport_height {
                0
            } else {
                find_scroll_offset_for_bottom(&s.filtered, &s.items, s.viewport_height)
            };
            s.scroll_offset = (s.scroll_offset + delta.unsigned_abs() as usize).min(max_offset);
        }
    }

    pub fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        if let Some(prompt) = self.prompt.as_ref() {
            return render_prompt(frame, area, prompt);
        }
        let footer = self.footer;
        match self.state.as_mut() {
            None => (Rect::default(), None),
            Some(s) => render_ready(
                frame,
                area,
                s,
                self.max_visible,
                footer,
                self.error_text.as_deref(),
                self.header.as_ref(),
                self.marker,
            ),
        }
    }
}

impl<T: PickerItem> Overlay for ListPicker<T> {
    fn is_open(&self) -> bool {
        self.is_open()
    }

    fn close(&mut self) {
        self.close()
    }

    fn cadence(&self) -> Cadence {
        self.cadence()
    }
}

#[allow(clippy::too_many_arguments)]
fn render_ready<T: PickerItem>(
    frame: &mut Frame,
    area: Rect,
    s: &mut State<T>,
    max_visible: Option<u16>,
    footer: Hints,
    error_text: Option<&str>,
    header: Option<&Header>,
    marker: bool,
) -> (Rect, Option<Position>) {
    let notice_rows = s.notice.is_some() as u16;
    let content_rows = if s.filtered.is_empty() {
        1
    } else {
        let rows = visual_rows_in_range(&s.filtered, &s.items, 0, s.filtered.len()) as u16;
        match max_visible {
            Some(max) => rows.min(max),
            None => rows,
        }
    };
    let error_rows = error_text.is_some() as u16;
    let footer_rows = u16::from(!footer.is_empty());
    let header_rows = header.map_or(0, |header| 1 + header.hints.len() as u16);
    let header_gap = u16::from(header_rows > 0);
    // pi's panel, row for row: a rule, a blank line, the state line and its hints and a blank under
    // them, the search field and a blank under it, the list, the key hints, a blank line, a rule
    // (`session-selector.ts:767-779`, `model-selector.ts:103-155`). One count spaces the viewport and
    // sizes the panel, so the two cannot drift apart.
    let fixed = PANEL_PAD
        + header_rows
        + header_gap
        + SEARCH_ROW
        + SEARCH_GAP
        + error_rows
        + notice_rows
        + footer_rows;
    // pi counts the rows it cannot show on a line under them, `(3/419)`, rather than drawing a bar
    // (`session-selector.ts:526-530`). That line is a row, so it has to be counted before the panel is
    // sized; adding it can only make the list shorter, so one pass settles it.
    let total_visual = visual_rows_in_range(&s.filtered, &s.items, 0, s.filtered.len());
    let max_inner = area.height.saturating_sub(RULES * 2);
    let inner_for = |counter: u16| (fixed + counter + content_rows).min(max_inner).max(1);
    let mut counter_rows = 0;
    let mut inner_height = inner_for(0);
    if total_visual > inner_height.saturating_sub(fixed) as usize {
        counter_rows = 1;
        inner_height = inner_for(1);
    }
    let chrome = fixed + counter_rows;
    let (panel, inner) = draw_panel(frame, area, inner_height);
    let viewport_h = inner.height.saturating_sub(chrome);
    s.viewport_height = viewport_h as usize;
    s.ensure_visible();

    let mut constraints: Vec<Constraint> = Vec::with_capacity(3 + chrome as usize);
    constraints.push(Constraint::Length(1)); // the blank line under the top rule
    if header_rows > 0 {
        constraints.push(Constraint::Length(header_rows)); // the state line and its hint lines
        constraints.push(Constraint::Length(header_gap)); // the blank line under them
    }
    constraints.push(Constraint::Length(SEARCH_ROW));
    constraints.push(Constraint::Length(SEARCH_GAP));
    if error_text.is_some() {
        constraints.push(Constraint::Length(1)); // error line
    }
    constraints.push(Constraint::Min(1)); // list
    if counter_rows > 0 {
        constraints.push(Constraint::Length(1)); // the rows it cannot show, `(3/419)`
    }
    if notice_rows > 0 {
        constraints.push(Constraint::Length(1));
    }
    if footer_rows > 0 {
        constraints.push(Constraint::Length(1));
    }
    constraints.push(Constraint::Length(1)); // the blank line above the bottom rule

    let areas = Layout::vertical(constraints).split(inner);
    // The padding rows draw nothing: the index starts past the one under the top rule.
    let mut area_idx = 1;

    if let Some(header) = header {
        let mut lines = vec![header_line(
            &header.left,
            &header.right,
            areas[area_idx].width,
        )];
        lines.extend(header.hints.iter().cloned());
        frame.render_widget(Paragraph::new(lines), areas[area_idx]);
        area_idx += 2; // the block and the blank line under it
    }

    let search_area = areas[area_idx];
    let caret = render_search(frame, search_area, &s.search);
    area_idx += 2; // the field and the blank line under it

    if let Some(err) = error_text {
        let line = Line::from(Span::styled(format!("  {err}"), theme::current().error));
        frame.render_widget(Paragraph::new(vec![line]), areas[area_idx]);
        area_idx += 1;
    }

    let list_area = areas[area_idx];
    area_idx += 1;

    if counter_rows > 0 {
        let counter = format!("  ({}/{})", s.selected + 1, s.filtered.len());
        let line = Line::from(Span::styled(counter, theme::current().item_desc));
        frame.render_widget(Paragraph::new(vec![line]), areas[area_idx]);
        area_idx += 1;
    }

    if let Some(notice) = s.notice.as_deref() {
        let line = Line::from(Span::styled(
            format!("  {notice}"),
            theme::current().tool_dim,
        ));
        frame.render_widget(Paragraph::new(vec![line]), areas[area_idx]);
        area_idx += 1;
    }

    if !footer.is_empty() {
        frame.render_widget(Paragraph::new(vec![hint_line(footer)]), areas[area_idx]);
    }

    render_list(
        frame,
        list_area,
        &s.filtered,
        &s.items,
        s.selected,
        s.scroll_offset,
        s.viewport_height,
        s.enabled.as_deref(),
        marker,
    );
    s.inner_area = panel;
    (panel, caret)
}

/// pi's panel: two full-width rules, {inner_height} rows between them, as wide as the area and anchored
/// at its top (`session-selector.ts:767-779`). A modal is not what pi's selector is, so neither is this.
fn draw_panel(frame: &mut Frame, area: Rect, inner_height: u16) -> (Rect, Rect) {
    let panel = Rect {
        height: inner_height + RULES * 2,
        ..area
    };
    let inner = Rect {
        y: panel.y + RULES,
        height: inner_height,
        ..panel
    };
    frame.render_widget(Clear, panel);
    frame.render_widget(
        Block::new().style(Style::new().bg(theme::background())),
        panel,
    );
    let rule = Line::from(Span::styled(
        "─".repeat(panel.width as usize),
        theme::current().panel_border,
    ));
    for y in [panel.y, panel.bottom() - RULES] {
        frame.render_widget(
            Paragraph::new(vec![rule.clone()]),
            Rect {
                y,
                height: RULES,
                ..panel
            },
        );
    }
    (panel, inner)
}

/// The prompt pi's rename draws: the panel, its title, the field, and the keys that end it.
fn render_prompt(frame: &mut Frame, area: Rect, prompt: &Prompt) -> (Rect, Option<Position>) {
    // pad, title, blank, field, blank, hint, pad
    let inner_height = (PANEL_PAD + 5)
        .min(area.height.saturating_sub(RULES * 2))
        .max(1);
    let (panel, inner) = draw_panel(frame, area, inner_height);
    let rows = Layout::vertical([
        Constraint::Length(1), // pad
        Constraint::Length(1), // title
        Constraint::Length(1), // blank
        Constraint::Length(1), // field
        Constraint::Length(1), // blank
        Constraint::Length(1), // hint
        Constraint::Min(0),    // pad
    ])
    .split(inner);
    let title = Line::from(Span::styled(
        format!("  {}", prompt.title),
        theme::current().panel_title,
    ));
    frame.render_widget(Paragraph::new(vec![title]), rows[1]);
    let caret = render_search(frame, rows[3], &prompt.buffer);
    frame.render_widget(Paragraph::new(vec![prompt.hint.clone()]), rows[5]);
    (panel, caret)
}

fn section_gap<T: PickerItem>(filtered: &[usize], items: &[T], idx: usize, start: usize) -> usize {
    let item = &items[filtered[idx]];
    let Some(sec) = item.section().filter(|_| !item.is_section_row()) else {
        return 0;
    };
    if idx == start {
        return 1;
    }
    let is_break = items[filtered[idx - 1]]
        .section()
        .is_none_or(|prev| prev != sec);
    if is_break { 2 } else { 0 }
}

fn visual_rows_in_range<T: PickerItem>(
    filtered: &[usize],
    items: &[T],
    start: usize,
    end: usize,
) -> usize {
    let item_count = end.saturating_sub(start);
    let section_rows: usize = (start..end)
        .map(|i| section_gap(filtered, items, i, start))
        .sum();
    item_count + section_rows
}

fn find_scroll_offset_for<T: PickerItem>(
    filtered: &[usize],
    items: &[T],
    target: usize,
    viewport_height: usize,
) -> usize {
    for start in (0..=target).rev() {
        let rows = visual_rows_in_range(filtered, items, start, target + 1);
        if rows > viewport_height {
            return (start + 1).min(target);
        }
    }
    0
}

fn find_scroll_offset_for_bottom<T: PickerItem>(
    filtered: &[usize],
    items: &[T],
    viewport_height: usize,
) -> usize {
    let len = filtered.len();
    if len == 0 {
        return 0;
    }
    find_scroll_offset_for(filtered, items, len - 1, viewport_height)
}

fn truncate_label(label: &str, max_width: usize) -> String {
    if label.width() <= max_width {
        return label.to_string();
    }
    let target = max_width.saturating_sub(1);
    let mut width = 0;
    let mut result = String::with_capacity(label.len());
    for ch in label.chars() {
        let cw = ch.width().unwrap_or(0);
        if width + cw > target {
            break;
        }
        width += cw;
        result.push(ch);
    }
    result.push('\u{2026}');
    result
}

#[allow(clippy::too_many_arguments)]
fn render_list<T: PickerItem>(
    frame: &mut Frame,
    area: Rect,
    filtered: &[usize],
    items: &[T],
    selected: usize,
    scroll_offset: usize,
    viewport_height: usize,
    enabled: Option<&[bool]>,
    marker: bool,
) {
    if filtered.is_empty() {
        let line = Line::from(Span::styled(
            format!("  {NO_MATCHES}"),
            theme::current().item_desc,
        ));
        frame.render_widget(Paragraph::new(vec![line]), area);
        return;
    }

    let mut lines: Vec<Line> = Vec::new();
    let mut i = scroll_offset;
    let mut last_section: Option<&str> = None;

    while lines.len() < viewport_height && i < filtered.len() {
        let item_idx = filtered[i];
        let item = &items[item_idx];

        if let Some(sec) = item.section()
            && last_section.is_none_or(|prev| prev != sec)
        {
            if !item.is_section_row() {
                if !lines.is_empty() && lines.len() < viewport_height {
                    lines.push(Line::raw(""));
                }
                if lines.len() < viewport_height {
                    lines.push(Line::from(Span::styled(
                        format!("  {sec}"),
                        theme::current().keybind_section,
                    )));
                }
            }
            last_section = Some(sec);
        }

        if lines.len() >= viewport_height {
            break;
        }

        let highlighted = item.is_highlighted();
        let t = theme::current();
        let (style, detail_style) = match (i == selected, highlighted) {
            (true, true) => {
                let s = t.item_selected.fg(t.accent.fg.unwrap_or_default());
                (s, theme::dim_style(s, 0.4))
            }
            (true, false) => (t.item_selected, t.item_selected),
            (false, true) => (t.accent, theme::dim_style(t.accent, 0.4)),
            (false, false) if item.is_section_row() => {
                (t.keybind_section, theme::dim_style(t.keybind_section, 0.4))
            }
            (false, false) if item.is_named() => {
                let named = theme::style_by_name("warning");
                (named, theme::dim_style(named, 0.4))
            }
            (false, false) => (t.item, t.item_desc),
        };
        let prefix = item.prefix();
        let checkbox = enabled.map(|en| {
            let sym = if en[item_idx] { "✓ " } else { "✗ " };
            let sty = if i == selected {
                style
            } else if en[item_idx] {
                theme::current().item
            } else {
                theme::current().item_desc
            };
            Span::styled(sym, sty)
        });
        let label = format!("  {prefix}{}", item.label());
        // The cursor replaces the two cells every row is indented by, so a marked row keeps its place.
        let cursor = if marker && i == selected {
            "› "
        } else {
            "  "
        };
        let cursor_style = if marker && i == selected {
            style.fg(t.accent.fg.unwrap_or_default())
        } else {
            style
        };
        let suffix = item.suffix();
        let detail: Option<&str> = if item.is_spinning() {
            Some(spinner_str(animation_elapsed_ms()))
        } else {
            item.detail()
        };
        let suffix_gap = 2usize;
        let suffix_w = suffix.map(|s| s.width()).unwrap_or(0);
        let trailing_gap = suffix_w + if suffix_w > 0 { suffix_gap } else { 0 };
        let line = match detail {
            Some(detail) => {
                let max_label = area.width.saturating_sub(
                    detail.width() as u16
                        + trailing_gap as u16
                        + prefix.width() as u16
                        + 1
                        + DETAIL_RIGHT_PAD,
                ) as usize;
                let label = truncate_label(&label, max_label);
                let body = label.strip_prefix("  ").unwrap_or(&label).to_string();
                let pad = (area.width as usize).saturating_sub(
                    label.width() + trailing_gap + detail.width() + DETAIL_RIGHT_PAD as usize + 1,
                );
                let mut spans = Vec::with_capacity(9);
                if let Some(cb) = checkbox {
                    spans.push(cb);
                }
                spans.push(Span::styled(cursor.to_string(), cursor_style));
                match body.strip_prefix(prefix) {
                    // The guides stay dim whatever state the row is in, so the name is what the eye lands
                    // on.
                    Some(rest) if !prefix.is_empty() => {
                        spans.push(Span::styled(
                            prefix.to_string(),
                            theme::dim_style(style, 0.5),
                        ));
                        spans.push(Span::styled(rest.to_string(), style));
                    }
                    _ => spans.push(Span::styled(body, style)),
                }
                if let Some(s) = suffix {
                    spans.push(Span::styled(" ".repeat(suffix_gap), style));
                    spans.push(Span::styled(s.to_string(), theme::dim_style(style, 0.4)));
                }
                spans.push(Span::styled(" ".repeat(pad), style));
                spans.push(Span::styled(detail.to_string(), detail_style));
                spans.push(Span::styled(" ".repeat(DETAIL_RIGHT_PAD as usize), style));
                Line::from(spans)
            }
            None => {
                let mut spans: Vec<Span> = Vec::with_capacity(5);
                if let Some(cb) = checkbox {
                    spans.push(cb);
                }
                let body = label.strip_prefix("  ").unwrap_or(&label).to_string();
                spans.push(Span::styled(cursor.to_string(), cursor_style));
                match body.strip_prefix(prefix) {
                    Some(rest) if !prefix.is_empty() => {
                        spans.push(Span::styled(
                            prefix.to_string(),
                            theme::dim_style(style, 0.5),
                        ));
                        spans.push(Span::styled(rest.to_string(), style));
                    }
                    _ => spans.push(Span::styled(body, style)),
                }
                if let Some(s) = suffix {
                    spans.push(Span::styled(" ".repeat(suffix_gap), style));
                    spans.push(Span::styled(s.to_string(), theme::dim_style(style, 0.4)));
                }
                Line::from(spans)
            }
        };
        lines.push(line);
        i += 1;
    }

    frame.render_widget(Paragraph::new(lines), area);
}

/// The list's own state line: what the list holds on the left, the state it is in on the right, each
/// cut to the room it has. pi draws its selector header this way.
fn header_line(left: &str, right: &str, width: u16) -> Line<'static> {
    let width = width as usize;
    let t = theme::current();
    let right_width = right.width();
    let left_room = width.saturating_sub(right_width + 1);
    let left = truncate_label(&format!("  {left}"), left_room);
    let gap = width.saturating_sub(left.width() + right_width);
    Line::from(vec![
        Span::styled(left, t.panel_title),
        Span::styled(" ".repeat(gap), t.item_desc),
        Span::styled(right.to_string(), t.item_desc),
    ])
}

fn render_search(frame: &mut Frame, area: Rect, search: &TextBuffer) -> Option<Position> {
    // pi's field opens with `> ` (pi-tui `input.ts:57`), and a screenshot of the two should read alike.
    let prompt = Span::styled("> ", theme::current().tool_dim);
    render_field(
        frame,
        area,
        vec![prompt],
        search.value(),
        search.cursor_byte(),
        theme::current().cursor,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::key;
    use crate::components::keybindings::key as kb;
    use crossterm::event::KeyCode;
    use test_case::test_case;

    fn ready_state<T>(p: &ListPicker<T>) -> &State<T> {
        p.state.as_ref().expect("expected open state")
    }

    fn ready_state_mut<T>(p: &mut ListPicker<T>) -> &mut State<T> {
        p.state.as_mut().expect("expected open state")
    }

    /// The frame as text, one string per row.
    fn frame_rows<T: PickerItem>(p: &mut ListPicker<T>, width: u16, height: u16) -> Vec<String> {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))
                .expect("a test terminal");
        terminal
            .draw(|f| {
                p.view(f, f.area());
            })
            .expect("the frame draws");
        let text = crate::components::buffer_text(terminal.backend().buffer());
        let signs: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        (0..height as usize)
            .map(|row| signs[row * width as usize..(row + 1) * width as usize].concat())
            .collect()
    }

    struct Entry {
        label: String,
        detail: Option<String>,
        spinning: bool,
    }

    impl Entry {
        fn new(label: &str) -> Self {
            Self {
                label: label.into(),
                detail: None,
                spinning: false,
            }
        }
    }

    impl PickerItem for Entry {
        fn label(&self) -> &str {
            &self.label
        }
        fn detail(&self) -> Option<&str> {
            self.detail.as_deref()
        }
        fn is_spinning(&self) -> bool {
            self.spinning
        }
    }

    /// The running-task spinner is drawn here and nowhere else, so this is the
    /// only place that can tell the loop to keep painting it.
    #[test]
    fn a_spinning_item_animates_the_picker() {
        let mut p = ListPicker::new();
        p.open(entries(&["idle task"]));
        assert_eq!(p.cadence(), Cadence::IDLE);

        let mut running = Entry::new("running task");
        running.spinning = true;
        p.replace_items(vec![running]);
        assert_eq!(p.cadence(), Cadence::SPINNER);

        p.close();
        assert_eq!(p.cadence(), Cadence::IDLE, "a closed picker draws nothing");
    }

    fn entries(names: &[&str]) -> Vec<Entry> {
        names.iter().map(|n| Entry::new(n)).collect()
    }

    #[test]
    fn select_item_by_uses_visible_row_and_preserves_filter() {
        let mut p = ListPicker::new();
        p.open(entries(&["Alpha", "Beta", "Alpine"]));
        p.handle_key(key(KeyCode::Char('a')));
        p.handle_key(key(KeyCode::Char('l')));

        assert!(p.select_item_by(|entry| entry.label == "Alpine"));
        assert_eq!(p.selected_item().unwrap().label, "Alpine");
        assert_eq!(ready_state(&p).search.value(), "al");
        assert!(!p.select_item_by(|entry| entry.label == "Beta"));
        assert_eq!(p.selected_item().unwrap().label, "Alpine");
    }

    #[test]
    fn navigation_wraps_around() {
        let mut p = ListPicker::new();
        p.open(entries(&["A", "B", "C"]));

        p.handle_key(key(KeyCode::Up));
        assert_eq!(ready_state(&p).selected, 2);

        p.handle_key(key(KeyCode::Down));
        assert_eq!(ready_state(&p).selected, 0);
    }

    #[test]
    fn page_down_advances_and_clamps() {
        let items: Vec<Entry> = (0..50).map(|i| Entry::new(&format!("Item {i}"))).collect();
        let mut p = ListPicker::new();
        p.open(items);
        ready_state_mut(&mut p).viewport_height = 10;

        p.handle_key(key(KeyCode::PageDown));
        assert_eq!(ready_state(&p).selected, 10);

        for _ in 0..10 {
            p.handle_key(key(KeyCode::PageDown));
        }
        assert_eq!(ready_state(&p).selected, 49);
    }

    #[test]
    fn page_up_retreats_and_clamps() {
        let items: Vec<Entry> = (0..50).map(|i| Entry::new(&format!("Item {i}"))).collect();
        let mut p = ListPicker::new();
        p.open(items);
        let s = ready_state_mut(&mut p);
        s.viewport_height = 10;
        s.selected = 25;

        p.handle_key(key(KeyCode::PageUp));
        assert_eq!(ready_state(&p).selected, 15);

        for _ in 0..5 {
            p.handle_key(key(KeyCode::PageUp));
        }
        assert_eq!(ready_state(&p).selected, 0);
    }

    #[test]
    fn ctrl_d_and_ctrl_u_page_like_page_keys() {
        let items: Vec<Entry> = (0..50).map(|i| Entry::new(&format!("Item {i}"))).collect();
        let mut p = ListPicker::new();
        p.open(items);
        ready_state_mut(&mut p).viewport_height = 10;

        p.handle_key(key::SCROLL_HALF_DOWN.to_key_event());
        assert_eq!(ready_state(&p).selected, 10);

        p.handle_key(key::SCROLL_HALF_UP.to_key_event());
        assert_eq!(ready_state(&p).selected, 0);
    }

    #[test]
    fn search_filters_progressively() {
        let mut p = ListPicker::new();
        p.open(entries(&["Alpha", "Beta"]));
        assert_eq!(ready_state(&p).filtered, vec![0, 1]);

        p.handle_key(key(KeyCode::Char('a')));
        assert_eq!(ready_state(&p).filtered, vec![0, 1]);

        p.handle_key(key(KeyCode::Char('l')));
        assert_eq!(ready_state(&p).filtered, vec![0]);
    }

    #[test]
    fn fuzzy_search_with_nucleo_matcher() {
        let mut p = ListPicker::new();
        p.open(entries(&[
            "claude-sonnet",
            "claude-opus",
            "gemini-pro",
            "gpt-4",
        ]));

        // Test fuzzy matching - should find "claude-sonnet" with "clu"
        p.handle_key(key(KeyCode::Char('c')));
        p.handle_key(key(KeyCode::Char('l')));
        p.handle_key(key(KeyCode::Char('u')));
        let filtered = ready_state(&p).filtered.clone();
        assert!(filtered.contains(&0)); // claude-sonnet should match
        assert!(filtered.contains(&1)); // claude-opus should match

        // Test that non-matching items are filtered out
        p.close();
        p.open(entries(&["claude-sonnet", "gemini-pro", "gpt-4"]));
        p.handle_key(key(KeyCode::Char('c')));
        p.handle_key(key(KeyCode::Char('l')));
        p.handle_key(key(KeyCode::Char('u')));
        let filtered = ready_state(&p).filtered.clone();
        assert_eq!(filtered, vec![0]); // only claude-sonnet should match
    }

    #[test]
    fn enter_returns_selected_item() {
        let mut p = ListPicker::new();
        p.open(entries(&["A", "B", "C"]));
        p.handle_key(key(KeyCode::Down));

        let action = p.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, PickerAction::Select(ref e) if e.label == "B"));
        assert!(!p.is_open());
    }

    #[test_case(key(KeyCode::Esc) ; "esc_returns_close")]
    #[test_case(kb::QUIT.to_key_event() ; "ctrl_c_returns_close")]
    fn cancel_returns_close(cancel_key: KeyEvent) {
        let mut p = ListPicker::new();
        p.open(entries(&["A", "B"]));

        let action = p.handle_key(cancel_key);
        assert!(matches!(action, PickerAction::Close));
        assert!(!p.is_open());
    }

    #[test]
    fn enter_on_empty_results_consumed() {
        let mut p = ListPicker::new();
        p.open(entries(&["Alpha"]));
        p.handle_key(key(KeyCode::Char('z')));

        let action = p.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, PickerAction::Consumed));
    }

    #[test_case(0, -3, 3  ; "scroll_down")]
    #[test_case(0, 100, 0  ; "clamp_at_top")]
    #[test_case(5, 3, 2    ; "scroll_up")]
    #[test_case(0, -100, 20 ; "clamp_at_bottom")]
    fn scroll_bounds(initial: usize, delta: i32, expected: usize) {
        let items: Vec<Entry> = (0..30).map(|i| Entry::new(&format!("Item {i}"))).collect();
        let mut p = ListPicker::new();
        p.open(items);
        let s = ready_state_mut(&mut p);
        s.viewport_height = 10;
        s.scroll_offset = initial;

        p.scroll(delta);
        assert_eq!(ready_state(&p).scroll_offset, expected);
    }

    #[test]
    fn ctrl_w_deletes_word() {
        let mut p = ListPicker::new();
        p.open(entries(&["A", "B"]));
        p.handle_key(key(KeyCode::Char('h')));
        p.handle_key(key(KeyCode::Char('i')));
        assert_eq!(ready_state(&p).search.value(), "hi");

        p.handle_key(kb::DELETE_WORD.to_key_event());
        assert_eq!(ready_state(&p).search.value(), "");
    }

    struct SectionEntry {
        label: String,
        section: &'static str,
        is_section_row: bool,
    }

    impl PickerItem for SectionEntry {
        fn label(&self) -> &str {
            &self.label
        }
        fn section(&self) -> Option<&str> {
            Some(self.section)
        }
        fn is_section_row(&self) -> bool {
            self.is_section_row
        }
    }

    fn in_section(label: &str, section: &'static str) -> SectionEntry {
        SectionEntry {
            label: label.into(),
            section,
            is_section_row: false,
        }
    }

    fn heading(section: &'static str) -> SectionEntry {
        SectionEntry {
            label: section.into(),
            section,
            is_section_row: true,
        }
    }

    fn section_entries() -> Vec<SectionEntry> {
        vec![
            in_section("a1", "A"),
            in_section("a2", "A"),
            in_section("b1", "B"),
        ]
    }

    fn headed_entries() -> Vec<SectionEntry> {
        vec![
            heading("Anthropic"),
            in_section("a1", "Anthropic"),
            heading("Openrouter"),
            in_section("b1", "Openrouter"),
        ]
    }

    #[test]
    fn section_headers_counted_in_visual_rows() {
        let items = section_entries();
        let filtered: Vec<usize> = (0..items.len()).collect();
        let rows = visual_rows_in_range(&filtered, &items, 0, items.len());
        assert_eq!(rows, 6);
    }

    #[test]
    fn a_section_row_is_its_own_header() {
        let items = headed_entries();
        let filtered: Vec<usize> = (0..items.len()).collect();

        let rows = visual_rows_in_range(&filtered, &items, 0, items.len());
        assert_eq!(rows, 4, "no spacer or header text beside the section rows");
        assert_eq!(
            find_scroll_offset_for(&filtered, &items, 3, 3),
            2,
            "a view that opens under a section row still draws that header"
        );
    }

    #[test]
    fn section_navigation_accounts_for_headers() {
        let mut p = ListPicker::new();
        p.open(section_entries());
        let s = ready_state_mut(&mut p);
        s.viewport_height = 3;

        s.selected = 2;
        s.ensure_visible();
        assert_eq!(s.scroll_offset, 2);
    }

    #[test]
    fn ensure_visible_clamps_scroll_offset_after_filter() {
        let mut p = ListPicker::new();
        let items: Vec<Entry> = (0..20).map(|i| Entry::new(&format!("Item {i}"))).collect();
        p.open(items);
        let s = ready_state_mut(&mut p);
        s.viewport_height = 10;
        s.scroll_offset = 10;
        s.selected = 15;

        s.search.insert_text("0");
        s.update_search_and_clamp(None);
        s.ensure_visible();
        assert_eq!(s.scroll_offset, 0);
    }

    #[test_case("short", 10 => "short" ; "no_truncation_needed")]
    #[test_case("abcdefghijklmno", 10 => "abcdefghi\u{2026}" ; "long_ascii_truncated")]
    #[test_case("ab\u{4e16}\u{754c}cde", 6 => "ab\u{4e16}\u{2026}" ; "wide_chars_truncated")]
    fn truncate_label_cases(label: &str, max_width: usize) -> String {
        truncate_label(label, max_width)
    }

    #[test]
    fn detail_right_edge_consistent_for_long_and_short_labels() {
        let width: u16 = 40;
        let detail = "2h ago";
        let suffix_gap = 2usize;

        let end_col = |label: &str, suffix_w: usize| -> usize {
            let trailing = suffix_w + if suffix_w > 0 { suffix_gap } else { 0 };
            let max_label = width
                .saturating_sub(detail.width() as u16 + trailing as u16 + 1 + DETAIL_RIGHT_PAD)
                as usize;
            let t = truncate_label(label, max_label);
            let pad = (width as usize).saturating_sub(
                t.width() + trailing + detail.width() + DETAIL_RIGHT_PAD as usize + 1,
            );
            t.width() + trailing + pad + detail.width() + DETAIL_RIGHT_PAD as usize
        };

        let long = "  ".to_string() + &"x".repeat(60);
        assert_eq!(end_col(&long, 0), end_col("  hi", 0));
        assert!(end_col(&long, 0) <= width as usize);

        let sfx = "Anthropic".width();
        assert_eq!(end_col(&long, sfx), end_col("  hi", sfx));
        assert!(end_col(&long, sfx) <= width as usize);
    }
    /// pi's panel is full width and top-anchored: a rule, a blank line, the state line and its hints,
    /// a blank, the field, a blank, the list, the key hints, a blank, a rule, and the field opens with
    /// `> `. A picker drawn here has to read like the one it stands in for.
    #[test]
    fn the_panel_is_full_width_and_the_search_field_sits_above_the_list() {
        let mut p = ListPicker::new().with_footer(&[("Tab", "scope")]);
        p.open(entries(&["first row", "second row"]));
        p.set_header(Some(Header {
            left: "Resume Session".into(),
            right: "Sort: Threaded".into(),
            hints: vec![],
        }));
        let width = 60u16;
        let height = 14u16;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))
                .expect("a test terminal");
        terminal
            .draw(|f| {
                p.view(f, f.area());
            })
            .expect("the frame draws");
        let text = crate::components::buffer_text(terminal.backend().buffer());
        let signs: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        let rows: Vec<String> = (0..height as usize)
            .map(|row| signs[row * width as usize..(row + 1) * width as usize].concat())
            .collect();
        let blank = |row: usize| rows[row].trim().is_empty();
        let row_of = |needle: &str| {
            rows.iter()
                .position(|row| row.contains(needle))
                .unwrap_or_else(|| panic!("no row holds {needle}: {rows:?}"))
        };

        // The top rule spans every column the picker was given.
        assert_eq!(
            rows[0],
            "─".repeat(width as usize),
            "pi's panel starts with a full-width rule"
        );
        let header = row_of("Resume Session");
        let prompt = row_of("> ");
        let first = row_of("first row");
        let footer = row_of("Tab");
        let bottom = rows
            .iter()
            .rposition(|row| row == &"─".repeat(width as usize))
            .expect("a bottom rule");
        assert!(blank(1), "a blank line sits under the top rule");
        assert!(
            header < prompt && prompt < first,
            "the field is above the list"
        );
        assert!(
            blank(header + 1),
            "a blank line separates the header from the field"
        );
        assert!(blank(prompt + 1), "and the field from the list");
        assert!(first < footer, "the key hints come under the list");
        assert!(bottom > footer, "the bottom rule closes the panel");
        assert!(
            rows[bottom + 1..].iter().all(|row| row.trim().is_empty()),
            "and the screen past the panel is left alone"
        );
    }

    /// pi's session selector stops at the ends of its list (`session-selector.ts:620-626`) while its other
    /// selectors wrap (`select-list.ts:150-157`), so a list has to be able to ask for either.
    #[test]
    fn a_clamped_list_stops_at_its_ends_where_a_wrapping_one_moves_past_them() {
        let mut wrapping = ListPicker::new();
        wrapping.open(entries(&["one", "two"]));
        wrapping.handle_key(key(KeyCode::Up));
        assert_eq!(
            wrapping.selected_index(),
            Some(1),
            "the default wraps, as pi's SelectList does"
        );

        let mut clamped = ListPicker::new().with_clamped_navigation();
        clamped.open(entries(&["one", "two"]));
        clamped.handle_key(key(KeyCode::Up));
        assert_eq!(
            clamped.selected_index(),
            Some(0),
            "a clamped list stops at the top"
        );
        clamped.handle_key(key(KeyCode::Down));
        clamped.handle_key(key(KeyCode::Down));
        assert_eq!(clamped.selected_index(), Some(1), "and at the bottom");
    }

    /// A marked list draws pi's `› ` on the cursor row, and two spaces on every other row, so the rows
    /// keep one column.
    #[test]
    fn a_marked_cursor_row_opens_with_pi_s_glyph() {
        let mut p = ListPicker::new().with_cursor_marker();
        p.open(entries(&["first row", "second row"]));
        let width = 40u16;
        let height = 10u16;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))
                .expect("a test terminal");
        terminal
            .draw(|f| {
                p.view(f, f.area());
            })
            .expect("the frame draws");
        let text = crate::components::buffer_text(terminal.backend().buffer());
        let signs: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        let rows: Vec<String> = (0..height as usize)
            .map(|row| signs[row * width as usize..(row + 1) * width as usize].concat())
            .collect();
        let mark = |needle: &str| {
            let row = rows
                .iter()
                .position(|row| row.contains(needle))
                .unwrap_or_else(|| panic!("no row holds {needle}"));
            rows[row].to_string()
        };
        assert!(mark("first row").starts_with("› "), "the cursor is marked");
        assert!(mark("second row").starts_with("  "), "and no other row is");
    }
    /// pi counts the rows it cannot show on a line under them, `(3/419)`, instead of drawing a bar
    /// (`session-selector.ts:526-530`).
    #[test]
    fn a_list_too_long_for_its_cap_counts_the_rows_it_hides() {
        let names: Vec<String> = (1..=30).map(|n| format!("row {n}")).collect();
        let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut p = ListPicker::new()
            .with_max_visible(5)
            .with_footer(&[("Enter", "pick")]);
        p.open(entries(&borrowed));
        let width = 60u16;
        let height = 16u16;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))
                .expect("a test terminal");
        terminal
            .draw(|f| {
                p.view(f, f.area());
            })
            .expect("the frame draws");
        let text = crate::components::buffer_text(terminal.backend().buffer());
        let signs: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        let rows: Vec<String> = (0..height as usize)
            .map(|row| signs[row * width as usize..(row + 1) * width as usize].concat())
            .collect();
        let counter = rows
            .iter()
            .position(|row| row.contains("(1/30)"))
            .unwrap_or_else(|| panic!("no counter line: {rows:?}"));
        let last = rows
            .iter()
            .position(|row| row.contains("row 5"))
            .expect("the fifth row is drawn");
        let footer = rows
            .iter()
            .position(|row| row.contains("Enter"))
            .expect("the hints are drawn");
        assert!(last < counter, "the count follows the rows it counts");
        assert!(counter < footer, "and comes before the key hints");

        // A list that fits says nothing: pi appends its line only while the range is partial.
        let mut short = ListPicker::new()
            .with_max_visible(5)
            .with_footer(&[("Enter", "pick")]);
        short.open(entries(&["one", "two"]));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))
                .expect("a test terminal");
        terminal
            .draw(|f| {
                short.view(f, f.area());
            })
            .expect("the frame draws");
        let text = crate::components::buffer_text(terminal.backend().buffer());
        assert!(
            !text.contains("(1/2)"),
            "a complete list carries no counter"
        );
    }
    /// A prompt takes the list's place: pi's rename draws a title, its field and the keys that end it
    /// (`session-selector.ts:860-880`), and `Enter` answers with the text.
    #[test]
    fn a_prompt_takes_the_list_s_place_and_answers_with_its_text() {
        let mut p = ListPicker::new();
        p.open(entries(&["first row", "second row"]));
        p.ask("Rename Session", "old name", Line::from("  enter to save"));
        assert!(p.is_asking());
        let rows = frame_rows(&mut p, 50, 10);
        let drawn = rows.join("\n");
        assert!(drawn.contains("Rename Session"), "{drawn}");
        assert!(
            drawn.contains("> old name"),
            "the field opens on the value: {drawn}"
        );
        assert!(drawn.contains("enter to save"), "{drawn}");
        assert!(
            !drawn.contains("first row"),
            "the list is out of the way: {drawn}"
        );

        p.handle_key(key(KeyCode::Backspace));
        p.handle_key(key(KeyCode::Char('x')));
        match p.handle_key(key(KeyCode::Enter)) {
            PickerAction::Submit(name) => assert_eq!(name, "old namx"),
            _ => panic!("Enter answers the prompt"),
        }
        assert!(!p.is_asking(), "the answer ends the prompt");
        assert!(
            frame_rows(&mut p, 50, 10).join("\n").contains("first row"),
            "and the list comes back"
        );
    }

    /// `Esc` leaves the prompt without an answer, and a paste lands in the field, not in the query.
    #[test]
    fn a_prompt_cancels_and_takes_a_paste() {
        let mut p = ListPicker::new();
        p.open(entries(&["first row"]));
        p.ask("Rename Session", "old", Line::from(""));
        p.handle_paste(" name");
        assert!(matches!(
            p.handle_key(key(KeyCode::Esc)),
            PickerAction::CancelPrompt
        ));
        assert!(!p.is_asking());
        assert_eq!(p.query(), "", "the paste never reached the search field");

        let mut again = ListPicker::new();
        again.open(entries(&["first row"]));
        again.ask("Rename Session", "old", Line::from(""));
        again.handle_paste(" name");
        match again.handle_key(key(KeyCode::Enter)) {
            PickerAction::Submit(name) => assert_eq!(name, "old name"),
            _ => panic!("the paste is the field's text"),
        }
    }
}
