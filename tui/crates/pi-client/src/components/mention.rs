//! `@`-mention file completion: the list of paths that opens under the token
//! being typed, drawn above the composer.
//!
//! pi's own editor asks a provider chain, which shells out to `fd` on every
//! keystroke (`pi/packages/tui/src/autocomplete.ts`). The client cannot call
//! that over the wire, and a process plus a tree walk between two key presses
//! is not what a popup should cost, so the candidates come from the walk every
//! other file ranking in this process already shares ([`pi_agent::file_index`]):
//! the corpus `Ctrl+S` lists, ranked by the same nucleo matcher, one walk per
//! root for the whole session.
//!
//! The walk is the session's working directory, so a mention that names a path outside it — an absolute
//! one, or one under `~` — lists no rows: the text still types, and the agent reads it all the same.
//!
//! An `@path` mention is **text**. RPC mode rejects `@file` prompt arguments
//! (`pi/packages/coding-agent/src/main.ts:703`), so the client inserts the path
//! and the agent's `read` does the rest: no context is spent on a file nobody
//! asked for. What it inserts is pi's own shape — `@` and the path, quoted when
//! the path holds a space, a trailing space after a file and none after a
//! directory, whose caret goes inside the quotes so a second accept descends
//! into it.
//!
//! *Derivation from maki `cdef2f59`, `maki-lua/src/api/completion.rs` (MIT, (c)
//! Tony Solomonik): the token and its wrapper. The ranking that file computed
//! itself is this crate's file index now.*

use std::path::{MAIN_SEPARATOR, Path};
use std::sync::atomic::AtomicBool;

use crossterm::event::{KeyCode, KeyEvent};
use pi_agent::{FileQuery, FileReader, file_index};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};
use unicode_width::UnicodeWidthStr;

use crate::components::command::Completion;
use crate::repaint::Dirty;
use crate::text_buffer::TextBuffer;
use crate::theme;

/// Rows the list draws over the transcript. pi's own default is five
/// (`autocompleteMaxVisible`), and a client list of paths reads the same at
/// eight; the client has no setting for it, so this is the cap.
const MAX_VISIBLE: u16 = 8;
/// Rows ranked rather than only shown: up and down walk the whole list, so a
/// path the query narrowed away is still reachable by arrowing to it.
const MAX_MATCHES: usize = 40;
/// One cell of gutter on each side, and the gap between a name and its path.
const PAD: usize = 1;
const GAP: usize = 2;
/// Nothing cancels a ranking here. One keystroke's pass over the corpus is
/// over before the next key arrives, and a half-ranked list would be a wrong
/// list rather than a late one.
static NEVER: AtomicBool = AtomicBool::new(false);

/// The `@` token the caret sits in, and the wrapper an insertion needs.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Prefix {
    /// Byte offset of the `@` in the value: where an insertion starts.
    start: usize,
    /// The path text typed after the `@`, or after the `@"`.
    query: String,
    /// The token opened a quote (`@"…`), so its insertion closes one too.
    quoted: bool,
}

/// What a key did to the list.
pub enum MentionAction {
    /// Not this list's key: the composer answers it.
    Passthrough,
    /// The list answered the key, and nothing else may see it.
    Consumed,
    /// The box with the token swapped for the row under the cursor.
    Complete(Completion),
}

pub struct MentionPopup {
    /// The token the rows were ranked for: its start, its query and its quote,
    /// which is everything the ranking reads. A caret that moves inside the
    /// token re-reads the prefix and ranks nothing again.
    ranked_for: Option<(usize, String, bool)>,
    /// The token under the caret right now, which an insertion replaces.
    prefix: Option<Prefix>,
    /// The rows, best first, as the paths an insertion writes.
    matches: Vec<String>,
    selected: usize,
    scroll_offset: usize,
    /// How many rows the last frame had room for, kept for the keys that move
    /// the selection between two frames.
    viewport: usize,
    /// The token start the user shut with `Esc`. pi's editor cancels its menu
    /// there and only a fresh trigger character opens it again, so typing on
    /// inside the dismissed token leaves the list shut.
    dismissed: Option<usize>,
    /// The walk this list ranks. Opened on the first mention rather than at
    /// startup, because opening one walks a tree.
    reader: Option<FileReader>,
    /// The directory `reader` walks, so a session that changes cwd ranks
    /// against the tree it is actually in.
    root: Option<String>,
    /// The corpus the rows were ranked against. A walk that publishes more
    /// paths stales the list without any key being pressed.
    ranked: Option<(u64, usize)>,
}

impl MentionPopup {
    pub fn new() -> Self {
        Self {
            ranked_for: None,
            prefix: None,
            matches: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            viewport: 0,
            dismissed: None,
            reader: None,
            root: None,
            ranked: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.prefix.is_some() && !self.matches.is_empty()
    }

    /// Catches up with {input}: opens the list under a mention, ranks the
    /// token again when it changed, and shuts when the caret leaves one.
    ///
    /// Every public method that reads the box calls this first, the way the
    /// command palette does. Plenty of paths change the text with no keypress
    /// aimed at this list (a chat switch, `$EDITOR`, history recall), and a
    /// list built for a token that is no longer there is a row that inserts
    /// the wrong path.
    pub fn follow(&mut self, input: &TextBuffer, cwd: &str) {
        let Some(prefix) = prefix_before(input) else {
            self.close();
            // The caret left every mention, so there is nothing left to hold
            // shut: the next `@` the user types opens its own list.
            self.dismissed = None;
            return;
        };
        if self.dismissed == Some(prefix.start) {
            self.close();
            return;
        }
        self.dismissed = None;

        if self.root.as_deref() != Some(cwd) {
            self.reader = Some(file_index(Path::new(cwd)).reader());
            self.root = Some(cwd.to_owned());
            self.matches.clear();
            self.ranked_for = None;
            self.ranked = None;
        }

        let token = (prefix.start, prefix.query.clone(), prefix.quoted);
        let fresh = self.ranked_for.as_ref() != Some(&token);
        self.prefix = Some(prefix);
        if fresh {
            self.ranked_for = Some(token);
            // A new token is a new question, so the first row is the row the
            // cursor is on: pi resets its selection the same way, and a
            // highlight left from the last token would name a file the
            // narrower query no longer offers.
            self.rerank(false);
            self.selected = 0;
            self.scroll_offset = 0;
        }
    }

    /// Re-ranks when the walk behind the list has moved, which is a change
    /// nothing else announces: the corpus fills while the list is on screen,
    /// and the path the query already wants only becomes reachable then.
    pub fn tick(&mut self) -> Dirty {
        // A mention under the caret, ranked at least once. The list being shut
        // is no reason to skip this: a walk that was not far enough along to
        // match the token at all is the case where the rows are most wanted,
        // and nothing would ever open a list whose first answer was empty.
        if self.ranked_for.is_none() {
            return Dirty::NO;
        }
        let stamp = {
            let Some(reader) = self.reader.as_ref() else {
                return Dirty::NO;
            };
            let corpus = reader.corpus();
            (corpus.generation(), corpus.len())
        };
        if self.ranked == Some(stamp) {
            return Dirty::NO;
        }
        Dirty::from(self.rerank(true))
    }

    pub fn handle_key(&mut self, key: KeyEvent, input: &TextBuffer) -> MentionAction {
        if !self.is_open() {
            return MentionAction::Passthrough;
        }
        match key.code {
            KeyCode::Esc => {
                // pi's `tui.select.cancel` shuts the menu and leaves the text
                // alone: the token stays, and the user finishes typing it.
                self.dismissed = self.prefix.as_ref().map(|prefix| prefix.start);
                self.close();
                MentionAction::Consumed
            }
            KeyCode::Up => {
                self.move_selection(-1);
                MentionAction::Consumed
            }
            KeyCode::Down => {
                self.move_selection(1);
                MentionAction::Consumed
            }
            // pi's two accept keys: `Tab` in its editor and the select's
            // confirm. Neither sends: a mention is text, and an `Enter` that
            // sent here would send a prompt the completion was about to
            // finish. `Tab` also has a client meaning (`read-only mode`),
            // which it keeps whenever this list is not on screen.
            KeyCode::Tab | KeyCode::Enter => match self.completion(input) {
                Some(done) => MentionAction::Complete(done),
                None => MentionAction::Passthrough,
            },
            _ => MentionAction::Passthrough,
        }
    }

    pub fn close(&mut self) {
        self.ranked_for = None;
        self.matches.clear();
        self.selected = 0;
        self.scroll_offset = 0;
    }

    /// The box with the token under the caret swapped for the row under the
    /// cursor, and the caret put at [`insertion`]'s offset.
    ///
    /// Only the token moves: text in front of it and text behind the caret
    /// stay where they are, the way the palette's completion leaves the rest
    /// of the line.
    fn completion(&self, input: &TextBuffer) -> Option<Completion> {
        let prefix = self.prefix.as_ref()?;
        let path = self.matches.get(self.selected)?;
        let (insert, caret) = insertion(prefix, path);
        let value = input.value();
        let at = input.cursor_byte();
        Some(Completion {
            text: format!("{}{insert}{}", &value[..prefix.start], &value[at..]),
            caret: prefix.start + caret,
        })
    }

    /// Ranks the token again over the shared walk. With {restore} the row the
    /// cursor is on is put back by name, because a walk that publishes more
    /// paths re-ranks a list the user is already reading.
    fn rerank(&mut self, restore: bool) -> bool {
        let (Some(root), Some(prefix)) = (self.root.clone(), self.prefix.clone()) else {
            return false;
        };
        let previous = match restore {
            true => self.matches.get(self.selected).cloned(),
            false => None,
        };
        let rows = rank(Path::new(&root), self.reader.as_ref(), &prefix.query);
        let stamp = self.reader.as_ref().map(|reader| {
            let corpus = reader.corpus();
            (corpus.generation(), corpus.len())
        });
        self.selected = previous
            .and_then(|path| rows.iter().position(|row| *row == path))
            .unwrap_or(0);
        let changed = self.matches != rows;
        self.matches = rows;
        self.ranked = stamp;
        changed
    }

    fn move_selection(&mut self, delta: isize) {
        if self.matches.is_empty() {
            return;
        }
        let last = self.matches.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
        self.ensure_visible();
    }

    fn ensure_visible(&mut self) {
        let len = self.matches.len();
        if len > self.viewport {
            self.scroll_offset = self.scroll_offset.min(len - self.viewport);
        } else {
            self.scroll_offset = 0;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + self.viewport {
            self.scroll_offset = self.selected + 1 - self.viewport;
        }
    }

    pub fn view(
        &mut self,
        frame: &mut Frame,
        input_area: Rect,
        input: &TextBuffer,
        cwd: &str,
    ) -> Option<Rect> {
        self.follow(input, cwd);
        self.render(frame, input_area)
    }

    /// Draws the list above {input_area}, like the command palette: a list
    /// drawn in the composer's slot would hide the text being typed, and one
    /// queued as a dialog would be a question the host is not waiting on.
    fn render(&mut self, frame: &mut Frame, input_area: Rect) -> Option<Rect> {
        if !self.is_open() {
            return None;
        }
        // A row per match, up to the cap, and never more rows than there are
        // above the composer to draw them in.
        let height = (self.matches.len() as u16)
            .min(MAX_VISIBLE)
            .min(input_area.y);
        if height == 0 {
            return None;
        }
        self.viewport = height as usize;
        self.ensure_visible();
        let start = self.scroll_offset;
        let end = (start + self.viewport).min(self.matches.len());

        let names = self
            .matches
            .iter()
            .map(|path| label(path).width())
            .max()
            .unwrap_or(0);
        let paths = self
            .matches
            .iter()
            .map(|path| path.width())
            .max()
            .unwrap_or(0);
        let width = (PAD + names + GAP + paths + PAD).min(usize::from(input_area.width)) as u16;
        let popup = Rect {
            x: input_area.x,
            y: input_area.y.saturating_sub(height),
            width,
            height,
        };

        let t = theme::current();
        let lines: Vec<Line> = self.matches[start..end]
            .iter()
            .enumerate()
            .map(|(row, path)| {
                let i = start + row;
                let selected = i == self.selected;
                let (base, desc) = match selected {
                    true => (t.item_selected, t.item_selected),
                    false => (t.item, t.item_desc),
                };
                let name = label(path);
                let name_pad = names - name.width() + GAP;
                Line::from(vec![
                    Span::styled(" ".repeat(PAD), base),
                    Span::styled(name.to_owned(), base),
                    Span::styled(" ".repeat(name_pad), base),
                    Span::styled(path.clone(), desc),
                    Span::styled(" ".repeat(PAD), base),
                ])
            })
            .collect();

        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(lines).style(Style::new().bg(theme::background())),
            popup,
        );
        Some(popup)
    }

    /// A popup over {reader} whatever the cwd is, so a test can put the walk
    /// in any state it likes and have it stay there.
    #[cfg(test)]
    fn over(root: &str, index: pi_agent::FileIndex) -> Self {
        Self {
            reader: Some(index.reader()),
            root: Some(root.to_owned()),
            ..Self::new()
        }
    }
}

impl Default for MentionPopup {
    fn default() -> Self {
        Self::new()
    }
}

/// The rows for {query} over the walk, best first, as the paths an insertion
/// writes.
fn rank(root: &Path, reader: Option<&FileReader>, query: &str) -> Vec<String> {
    // An empty token is the user asking what is here, not what matches
    // nothing. The index would answer with the first rows its walker reached,
    // which is an order no user reads as "this directory", so the directory
    // itself answers, the way pi's provider does for an empty prefix.
    if query.is_empty() {
        return base_dir(root);
    }
    let Some(reader) = reader else {
        return Vec::new();
    };
    let Some(ranked) = reader.query(
        &FileQuery {
            query,
            limit: MAX_MATCHES,
            highlights: false,
        },
        &NEVER,
    ) else {
        return Vec::new();
    };
    ranked.items.into_iter().map(|item| item.path).collect()
}

/// The entries of {root}, directories first and then by name, as pi's own
/// readdir branch of the provider sorts them.
fn base_dir(root: &Path) -> Vec<String> {
    let Ok(entries) = root.read_dir() else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            // A directory keeps the separator the walk's own paths carry, so
            // one comparison (`ends_with`) tells every row what it is.
            Some(match is_dir {
                true => format!("{name}{MAIN_SEPARATOR}"),
                false => name,
            })
        })
        .collect();
    names.sort();
    // Stable, so the names stay alphabetical inside each group.
    names.sort_by_key(|name| !name.ends_with(MAIN_SEPARATOR));
    names.truncate(MAX_MATCHES);
    names
}

/// The name a row shows, with a directory's separator kept so the row says
/// which of them a descent goes into.
fn label(path: &str) -> &str {
    let sep = MAIN_SEPARATOR.len_utf8();
    let body = match path.ends_with(MAIN_SEPARATOR) {
        true => &path[..path.len() - sep],
        false => path,
    };
    let start = match body.rfind(MAIN_SEPARATOR) {
        Some(at) => at + sep,
        None => 0,
    };
    &path[start..]
}

/// What replaces the token when {path} is accepted, and how far into it the
/// caret lands.
///
/// pi's own shape (`buildCompletionValue`): `@` and the path, quoted when the
/// path holds a space or the token already opened a quote. A file takes a
/// trailing space so the next word typed is a word; a directory takes none,
/// because what follows it is a descent — its caret sits inside the closing
/// quote, so the token left in the box is a quoted mention of that directory
/// and the next accept lists its contents.
fn insertion(prefix: &Prefix, path: &str) -> (String, usize) {
    let is_dir = path.ends_with(MAIN_SEPARATOR);
    let quotes = prefix.quoted || path.chars().any(char::is_whitespace);
    let mut text = String::from("@");
    if quotes {
        text.push('"');
    }
    text.push_str(path);
    if quotes {
        text.push('"');
    }
    if !is_dir {
        text.push(' ');
    }
    let caret = match is_dir && quotes {
        true => text.len() - 1,
        false => text.len(),
    };
    (text, caret)
}

/// The token the caret sits in, when it is an `@` mention.
///
/// Read off the caret's line up to the caret, the way pi's provider reads
/// `currentLine.slice(0, cursorCol)`: text behind the caret is never part of
/// the word being typed, so a caret inside a sentence completes the sentence's
/// mention and not the one after it.
fn prefix_before(input: &TextBuffer) -> Option<Prefix> {
    let at = input.cursor_byte();
    let line_start = input.line_range(input.line_of(at)).start;
    let line = &input.value()[line_start..at];

    // An opened quote wins over everything after it: a path with spaces is a
    // token the delimiters inside it do not end, so `@"docs/my fi` is the one
    // token `docs/my fi`.
    if let Some(quote) = unclosed_quote(line) {
        let named = &line[..quote];
        let rest = named.strip_suffix('@')?;
        if !token_start(rest) {
            return None;
        }
        return Some(Prefix {
            start: line_start + quote - '@'.len_utf8(),
            query: line[quote + 1..].to_owned(),
            quoted: true,
        });
    }

    // Anything else is the run after the last delimiter, minus the wrappers
    // prose puts in front of a path — `(src/ma` is the token `src/ma`, while
    // `app/[slug]/pa` keeps its bracket because the token also has its
    // closer.
    let boundary = line
        .char_indices()
        .rev()
        .find(|(_, c)| is_delimiter(*c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let token = strip_wrappers(&line[boundary..]);
    let query = token.strip_prefix('@')?;
    Some(Prefix {
        start: line_start + line.len() - token.len(),
        query: query.to_owned(),
        quoted: false,
    })
}

/// The byte offset of the `"` that was opened and never closed, if any. pi
/// tracks the same state over the text before the caret.
fn unclosed_quote(line: &str) -> Option<usize> {
    let mut open = None;
    for (i, c) in line.char_indices() {
        if c == '"' {
            open = match open {
                Some(_) => None,
                None => Some(i),
            };
        }
    }
    open
}

/// Characters that end a token, which are pi's own set: whitespace and the
/// punctuation prose separates a path from (`"`, `'`, `=`). A `@` inside a
/// word is prose — `me@pi.com` is not a mention — so only one that follows a
/// boundary opens a list.
fn is_delimiter(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '=')
}

/// The opening wrappers a path may sit behind in prose.
fn is_wrapper(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '<' | '`')
}

fn closer_for(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '<' => Some('>'),
        '`' => Some('`'),
        _ => None,
    }
}

/// Whether {before} ends where a token may begin: the start of the line, a
/// delimiter, or a wrapper in front of one (`(@src/`).
fn token_start(before: &str) -> bool {
    match before.chars().next_back() {
        None => true,
        Some(c) if is_delimiter(c) => true,
        Some(c) if is_wrapper(c) => token_start(&before[..before.len() - c.len_utf8()]),
        Some(_) => false,
    }
}

/// {token} without the wrappers in front of it, keeping one whose closer the
/// token holds: `app/[slug]` is a path, `(src/ma` is a token behind a bracket.
fn strip_wrappers(mut token: &str) -> &str {
    while let Some(first) = token.chars().next() {
        let Some(closer) = closer_for(first) else {
            break;
        };
        if token[first.len_utf8()..].contains(closer) {
            break;
        }
        token = &token[first.len_utf8()..];
    }
    token
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repaint::expect::{OWED, QUIET};
    use crossterm::event::{KeyEventKind, KeyEventState, KeyModifiers};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tempfile::TempDir;
    use test_case::test_case;

    /// A root nothing walks, so a test's corpus is the one it publishes and
    /// nothing else touches it.
    const ROOT: &str = "/detached";
    const MAIN: &str = "src/main.rs";
    const README: &str = "docs/readme.md";
    const NOTES_FILE: &str = "my notes/todo.txt";
    const NOTES_DIR: &str = "my notes/";
    const DIRECTORY_NAME: &str = "src/";

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    /// A box holding {text} with the caret after its last character.
    fn boxed(text: &str) -> TextBuffer {
        let mut buffer = TextBuffer::new(text.to_owned());
        buffer.move_to_end();
        buffer
    }

    /// Puts the caret at byte {at} of {buffer}, which is where a test wants it
    /// inside a token.
    fn caret(buffer: &mut TextBuffer, at: usize) {
        let y = buffer.line_of(at);
        let start = buffer.line_range(y).start;
        let x = buffer.value()[start..at].chars().count();
        buffer.set_cursor(y, x);
    }

    fn index_with(paths: &[&str]) -> pi_agent::FileIndex {
        let index = pi_agent::FileIndex::detached(ROOT);
        index.publish(paths.iter().map(|path| (*path).to_owned()).collect(), true);
        index
    }

    fn popup(index: &pi_agent::FileIndex) -> MentionPopup {
        MentionPopup::over(ROOT, index.clone())
    }

    /// The token under the caret: its query and its wrapper, with the `@` the
    /// insertion replaces checked as the token's first byte.
    fn token(text: &str) -> Option<(String, bool)> {
        let buffer = boxed(text);
        let prefix = prefix_before(&buffer)?;
        assert_eq!(
            &buffer.value()[prefix.start..prefix.start + '@'.len_utf8()],
            "@",
            "the token starts on its own @"
        );
        Some((prefix.query, prefix.quoted))
    }

    #[test_case("@", "", false ; "a bare trigger")]
    #[test_case("@src/ma", "src/ma", false ; "a path")]
    #[test_case("read @src/ma", "src/ma", false ; "after a word")]
    #[test_case("read\t@src/ma", "src/ma", false ; "after a tab")]
    #[test_case("(@src/ma", "src/ma", false ; "behind a bracket")]
    #[test_case("look (at) @src/ma", "src/ma", false ; "behind a bracket prose closed")]
    #[test_case("@\"docs/my fi", "docs/my fi", true ; "an opened quote holds the spaces")]
    fn a_mention_is_the_token_after_a_boundary(text: &str, query: &str, quoted: bool) {
        assert_eq!(token(text), Some((query.to_owned(), quoted)));
    }

    #[test_case("me@pi" ; "an at inside a word is prose")]
    #[test_case("hello there" ; "no token")]
    #[test_case("(x)@src" ; "a wrapper between a word and the at")]
    #[test_case("\"docs/my fi" ; "an opened quote with no at in front of it")]
    fn prose_is_not_a_mention(text: &str) {
        assert_eq!(token(text), None);
    }

    /// `app/[slug]/pa` is a path: the bracket before it has its closer inside
    /// the token, so it is not prose the wrapper rule strips.
    #[test]
    fn a_wrapper_kept_because_its_closer_is_inside_the_token() {
        assert_eq!(
            token("@app/[slug]/pa"),
            Some(("app/[slug]/pa".to_owned(), false))
        );
    }

    fn prefix(query: &str, quoted: bool) -> Prefix {
        Prefix {
            start: 0,
            query: query.to_owned(),
            quoted,
        }
    }

    #[test]
    fn a_file_takes_a_trailing_space_and_a_directory_takes_none() {
        let (text, caret) = insertion(&prefix("src/ma", false), MAIN);
        assert_eq!(text, "@src/main.rs ");
        assert_eq!(caret, text.len(), "the caret lands after the space");

        let (text, caret) = insertion(&prefix("sr", false), DIRECTORY_NAME);
        assert_eq!(text, "@src/");
        assert_eq!(caret, text.len(), "a directory's caret lands at its end");
    }

    #[test]
    fn a_path_with_a_space_is_quoted_and_a_directory_keeps_the_caret_inside() {
        let (text, caret) = insertion(&prefix("my", false), NOTES_FILE);
        assert_eq!(text, "@\"my notes/todo.txt\" ");
        assert_eq!(caret, text.len());

        let (text, caret) = insertion(&prefix("my", false), NOTES_DIR);
        assert_eq!(text, "@\"my notes/\"");
        assert_eq!(
            caret,
            text.len() - 1,
            "inside the closing quote, so the next accept descends"
        );
    }

    /// The token the user already wrapped, whose insertion must close it
    /// rather than leave a second quote behind.
    #[test]
    fn a_quoted_token_inserts_one_quoted_value() {
        let (text, _) = insertion(&prefix("my", true), NOTES_FILE);
        assert_eq!(text, "@\"my notes/todo.txt\" ");
    }

    #[test]
    fn an_accept_replaces_the_token_and_leaves_the_rest_of_the_line() {
        let index = index_with(&[MAIN]);
        let mut popup = popup(&index);
        let mut buffer = boxed("read @src/ma now");
        caret(&mut buffer, "read @src/ma".len());
        popup.follow(&buffer, ROOT);
        assert!(popup.is_open());

        let MentionAction::Complete(done) = popup.handle_key(key(KeyCode::Tab), &buffer) else {
            panic!("Tab on an open list accepts its row");
        };
        assert_eq!(done.text, "read @src/main.rs  now");
        assert_eq!(done.caret, "read @src/main.rs ".len());
    }

    #[test]
    fn enter_accepts_and_never_sends() {
        let index = index_with(&[MAIN]);
        let mut popup = popup(&index);
        let buffer = boxed("@mai");
        popup.follow(&buffer, ROOT);
        assert!(popup.is_open());
        assert!(matches!(
            popup.handle_key(key(KeyCode::Enter), &buffer),
            MentionAction::Complete(_)
        ));
    }

    #[test]
    fn escape_shuts_the_list_for_that_token_and_another_one_opens_its_own() {
        let index = index_with(&[MAIN, README]);
        let mut popup = popup(&index);
        let mut buffer = boxed("@src/ma");
        popup.follow(&buffer, ROOT);
        assert!(popup.is_open());

        assert!(matches!(
            popup.handle_key(key(KeyCode::Esc), &buffer),
            MentionAction::Consumed
        ));
        assert!(!popup.is_open());

        // Typing on inside the token the user dismissed leaves it shut: pi's
        // editor cancels its menu there and only a fresh trigger opens it.
        buffer.push_char('i');
        popup.follow(&buffer, ROOT);
        assert!(!popup.is_open());
        assert_eq!(popup.tick(), Dirty::NO, "{}", QUIET);

        // Another mention is another question.
        let other = boxed("and @docs");
        popup.follow(&other, ROOT);
        assert!(popup.is_open(), "a new mention opens its own list");
    }

    #[test]
    fn a_token_with_no_matches_draws_nothing_and_passes_its_keys_on() {
        let index = index_with(&[MAIN]);
        let mut popup = popup(&index);
        let buffer = boxed("@zzz");
        popup.follow(&buffer, ROOT);
        assert!(!popup.is_open());
        assert!(matches!(
            popup.handle_key(key(KeyCode::Down), &buffer),
            MentionAction::Passthrough
        ));
    }

    #[test]
    fn up_and_down_walk_the_rows_without_leaving_the_list() {
        let index = index_with(&["src/a.rs", "src/b.rs", "src/c.rs"]);
        let mut popup = popup(&index);
        let buffer = boxed("@src/");
        popup.follow(&buffer, ROOT);
        assert_eq!(popup.matches.len(), 3);
        assert_eq!(popup.selected, 0, "a fresh token starts on the first row");

        assert!(matches!(
            popup.handle_key(key(KeyCode::Down), &buffer),
            MentionAction::Consumed
        ));
        assert_eq!(popup.selected, 1);
        popup.handle_key(key(KeyCode::Down), &buffer);
        assert_eq!(popup.selected, 2);
        popup.handle_key(key(KeyCode::Down), &buffer);
        assert_eq!(popup.selected, 2, "the last row is the end of the list");
        popup.handle_key(key(KeyCode::Up), &buffer);
        assert_eq!(popup.selected, 1);
    }

    #[test]
    fn a_walk_that_publishes_more_stales_the_list_and_the_tick_ranks_again() {
        let index = pi_agent::FileIndex::detached(ROOT);
        index.publish(vec![README.to_owned()], false);
        let mut popup = popup(&index);
        let buffer = boxed("@mai");
        popup.follow(&buffer, ROOT);
        assert!(!popup.is_open(), "the walk has not reached the file yet");
        assert_eq!(
            popup.tick(),
            Dirty::NO,
            "nothing was published since the ranking"
        );

        index.extend(vec![MAIN.to_owned()], false);
        assert_eq!(popup.tick(), Dirty::YES, "{}", OWED);
        assert!(
            popup.is_open(),
            "the path the query wanted is reachable now"
        );
    }

    #[test]
    fn a_published_list_that_changes_nothing_owes_no_frame() {
        let index = index_with(&[MAIN]);
        let mut popup = popup(&index);
        let buffer = boxed("@mai");
        popup.follow(&buffer, ROOT);
        assert_eq!(popup.tick(), Dirty::NO, "{}", QUIET);

        // A path the query cannot reach makes rows the same rows, so the
        // screen the user is reading does not move.
        index.extend(vec![README.to_owned()], false);
        assert_eq!(popup.tick(), Dirty::NO, "{}", QUIET);
    }

    #[test]
    fn an_empty_mention_lists_the_directory_with_directories_first() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "").unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        let root = dir.path().to_str().unwrap();
        let index = pi_agent::FileIndex::detached(ROOT);
        let mut popup = MentionPopup::over(root, index);
        let buffer = boxed("@");
        popup.follow(&buffer, root);
        assert_eq!(
            popup.matches,
            vec![DIRECTORY_NAME.to_owned(), "notes.txt".to_owned()],
            "what is here, a directory first"
        );
    }

    #[test]
    fn the_list_draws_above_the_composer_and_names_the_row_under_the_cursor() {
        let index = index_with(&[MAIN]);
        let mut popup = popup(&index);
        let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
        let buffer = boxed("@mai");
        let mut drawn = None;
        terminal
            .draw(|frame| {
                let area = frame.area();
                let input = Rect::new(area.x, area.bottom() - 2, area.width, 2);
                drawn = popup.view(frame, input, &buffer, ROOT);
            })
            .unwrap();

        let popup_rect = drawn.expect("an open list draws");
        assert_eq!(
            popup_rect.bottom(),
            terminal.get_frame().area().bottom() - 2
        );
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("main.rs"), "the row names its file");
        assert!(
            text.contains("src/main.rs"),
            "the row carries the path it inserts"
        );
    }
}
