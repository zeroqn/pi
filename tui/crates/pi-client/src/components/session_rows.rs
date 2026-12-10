//! The rows `rpi -r` lists, and the search that decides which of them are drawn.
//!
//! pi's own selector (`pi -r`: `packages/coding-agent/src/modes/interactive/components/
//! session-selector*.ts`) offers three things this module reproduces: the query dialect (`re:<pattern>`
//! for a regex, `"quoted text"` for an exact phrase, bare words for fuzzy tokens), three sort modes
//! (threaded, recent, relevance), and a threaded view that nests a fork under the session it came from.
//!
//! Two stores feed the rows, and one conversation written by both is one row: the client's file carries
//! the transcript, so its row is the one drawn and the pi file its record names (`host_session`) is
//! hidden behind it. Anything a row cannot answer yet — the message count and the text a search reaches
//! into — is `None`, not zero: the whole-file scan fills it in later.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use nucleo_matcher::Utf32Str;
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher};

use pi_storage::id::MakiId;
use pi_storage::pi_sessions::{self, PiSession};
use pi_storage::sessions::{SessionSummary, jsonl_path, title_from};

/// A row's title, cwd, id and text are every field a search reads; the tiers separate an exact hit
/// anywhere from a scattered subsequence. Higher is worse, like pi's own scores, so the sort is ascending.
const TIER_NAME: u64 = 0;
const TIER_TEXT: u64 = 1;
const TIER_FUZZY: u64 = 2;
const TIER_WEIGHT: u64 = 1_000_000;

/// Which store a row's file belongs to, and how the event loop opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionSource {
    /// A file this client wrote: its own transcript, plus the pi file its record names.
    Client(MakiId),
    /// pi's own session file, which this client never saw: the host is the only witness.
    Pi(PathBuf),
}


/// One session as a picker row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub source: SessionSource,
    /// The file this row is: a client session's own log, or pi's. It is the row's identity — what a
    /// scan result names, what a delete removes — because an id is only a file name in one store.
    pub file: PathBuf,
    /// The pi file this client session mirrors, when its record names one. A conversation with a file
    /// in both stores is one row: the client's, and this is what hides pi's.
    pub host_session: Option<PathBuf>,
    pub title: String,
    pub cwd: String,
    /// Epoch seconds: the file's meta record, or the file's mtime for pi's.
    pub updated_at: u64,
    /// Whether an entry named this session, rather than its first prompt standing in for a name:
    /// pi's `Name: Named` filter.
    pub named: bool,
    /// The session this row was forked from, when the header said so: the threaded view's parent.
    pub parent: Option<PathBuf>,
    /// How many messages the session holds. `None` until the whole-file scan reaches this row.
    pub messages: Option<u32>,
    /// The conversation's text, lowercased and whitespace-collapsed, for a search to reach into.
    /// `None` until the whole-file scan reaches this row.
    pub text: Option<String>,
    /// The session this tab already has open: accented rather than hidden, so the list still reads in
    /// time order and `Enter` on it is a no-op instead of a reload.
    pub current: bool,
    /// The age as words, computed once when the row is built: a row rebuilt every frame would age under
    /// the cursor, and the value only matters at the moment the list is drawn.
    age: String,
}

impl SessionRow {
    pub fn new(summary: SessionSummary, sources: &Sources) -> Self {
        let current = summary.id == sources.current;
        Self {
            age: age_of(summary.updated_at, sources.now),
            file: jsonl_path(&sources.client_dir, summary.id),
            host_session: summary.host_session.as_deref().map(PathBuf::from),
            source: SessionSource::Client(summary.id),
            named: is_named(&summary.title),
            title: title_of(summary.title),
            cwd: summary.cwd,
            updated_at: summary.updated_at,
            parent: None,
            messages: None,
            text: None,
            current,
        }
    }

    /// A row for pi's own file. The client's title rules still apply, so a session nothing named reads
    /// `(untitled)` here as well.
    pub fn from_pi(session: PiSession, sources: &Sources) -> Self {
        let current = sources.current_host.as_deref() == Some(session.path.as_path());
        Self {
            age: age_of(session.updated_at, sources.now),
            file: session.path.clone(),
            host_session: None,
            source: SessionSource::Pi(session.path),
            named: session.named,
            title: title_of(session.title),
            cwd: session.cwd,
            updated_at: session.updated_at,
            parent: session.parent,
            messages: None,
            text: None,
            current,
        }
    }

    /// The path pi's `parentSession` is compared with, and the file a delete removes. Only pi's rows
    /// nest: a client session is a conversation this client wrote, and `/fork` branches pi's session
    /// rather than writing a second file, so a client row is always a root.
    pub fn path(&self) -> &Path {
        &self.file
    }

    /// Whether this row belongs to the folder {cwd}, which is pi's `Current Folder` scope.
    ///
    /// Each store answers with the rule it was written by: pi keeps a folder's sessions in the
    /// directory named after that folder, so the file's own parent directory is the answer, while the
    /// client keeps every session in one directory and its header's `cwd` is the only thing that says
    /// where it belongs.
    pub fn in_scope(&self, cwd: &Path) -> bool {
        match &self.source {
            SessionSource::Client(_) => paths_match(&self.cwd, cwd),
            SessionSource::Pi(path) => {
                pi_sessions::session_dir_for(cwd).is_some_and(|dir| dir == path.parent().unwrap_or(path))
            }
        }
    }

    /// The text a query matches against as an id: the client's id, or the uuid pi put in the file name.
    pub fn id_text(&self) -> String {
        match &self.source {
            SessionSource::Client(id) => id.to_string(),
            SessionSource::Pi(path) => path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_string(),
        }
    }

    /// The short age cell, `now`/`7m`/`3h`/`2d`/`5w`.
    pub fn age(&self) -> &str {
        &self.age
    }
}

/// A session nothing has named yet says so, rather than repeating the name storage gives every file it
/// writes: a row reading "New session" in a list of sessions is noise, and it is what every session
/// written before its first prompt named it used to say.
fn title_of(title: String) -> String {
    let title = title.trim();
    if title.is_empty() || title == title_from(None) {
        "(untitled)".to_string()
    } else {
        title.to_string()
    }
}

/// Whether an entry named this session: a title that is not the placeholder storage writes.
fn is_named(title: &str) -> bool {
    let title = title.trim();
    !title.is_empty() && title != title_from(None)
}

/// How long ago {at} was, in one short cell: `now`, `7m`, `3h`, `2d`, `5w`.
pub fn age_of(at: u64, now: u64) -> String {
    let seconds = now.saturating_sub(at);
    match seconds {
        0..=59 => "now".to_string(),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        86_400..=604_799 => format!("{}d", seconds / 86_400),
        _ => format!("{}w", seconds / 604_800),
    }
}

/// Epoch seconds now, for a caller building rows: the picker does not read the clock itself.
pub fn epoch_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default()
}

/// What the rows are built from: the client's own directory, which derives a client row's file from
/// its id, and which session the focused tab is on — in each store, so its row is accented rather than
/// hidden and `Enter` on it is a no-op instead of a reload.
#[derive(Debug, Clone)]
pub struct Sources {
    pub client_dir: PathBuf,
    pub current: MakiId,
    /// The pi file the focused tab is on, when it has one.
    pub current_host: Option<PathBuf>,
    /// The folder this client runs in: what the `Current Folder` scope means.
    pub cwd: PathBuf,
    pub now: u64,
}

/// The two scans as one list, newest first.
///
/// A pi row whose file is the `host_session` of a client row is dropped: that conversation is already in
/// the list, under the row that can draw its transcript. Ties keep the client's rows first, because the
/// sort is stable and they are pushed first.
pub fn merge_rows(client: Vec<SessionSummary>, pi: Vec<PiSession>, sources: &Sources) -> Vec<SessionRow> {
    merge_live(client, pi, sources, &[])
}

/// [`merge_rows`], with the answers a scan has already given: a scan result for a file the list holds
/// fills the row's count and text instead of adding a second row for the same conversation.
pub fn merge_live(
    client: Vec<SessionSummary>,
    pi: Vec<PiSession>,
    sources: &Sources,
    scanned: &[ScanResult],
) -> Vec<SessionRow> {
    let mut rows: Vec<SessionRow> = client
        .into_iter()
        .map(|summary| SessionRow::new(summary, sources))
        .collect();
    let mirrored: std::collections::BTreeSet<PathBuf> = rows
        .iter()
        .filter_map(|row| row.host_session.clone())
        .collect();
    rows.extend(
        pi.into_iter()
            .filter(|session| !mirrored.contains(&session.path))
            .map(|session| SessionRow::from_pi(session, sources)),
    );
    rows.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
    for result in scanned {
        apply_scan(&mut rows, result);
    }
    rows
}

/// One file's whole read, as the scan thread hands it over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanResult {
    pub path: PathBuf,
    pub messages: u32,
    pub text: String,
}

/// Puts a scan result on the row it belongs to. Returns whether any row took it.
pub fn apply_scan(rows: &mut [SessionRow], result: &ScanResult) -> bool {
    let Some(row) = rows.iter_mut().find(|row| row.file == result.path) else {
        return false;
    };
    row.messages = Some(result.messages);
    row.text = Some(result.text.clone());
    true
}

/// Adds a row a scan found in another project's directory, unless this client already draws that
/// conversation. Returns whether the list gained a row.
pub fn add_row(rows: &mut Vec<SessionRow>, session: PiSession, sources: &Sources) -> bool {
    if rows
        .iter()
        .any(|row| row.host_session.as_deref() == Some(session.path.as_path()))
    {
        return false;
    }
    let row = SessionRow::from_pi(session, sources);
    rows.push(row);
    rows.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
    true
}

/// Drops the row whose file is {file}: what a delete leaves behind.
pub fn remove_row(rows: &mut Vec<SessionRow>, file: &Path) -> bool {
    let Some(index) = rows.iter().position(|row| row.file == file) else {
        return false;
    };
    rows.remove(index);
    true
}

/// Whether two spellings of one folder are the same folder for the client's own store: the header's
/// `cwd` string against the folder this process runs in. A trailing separator is not a difference, and
/// neither is the two ways a lossy path is written on a platform with two separators.
fn paths_match(cwd: &str, folder: &Path) -> bool {
    let stored = cwd.trim_end_matches(['/', '\\']);
    let folder = folder.to_string_lossy();
    stored == folder.trim_end_matches(['/', '\\'])
}

/// Which order the list is drawn in. pi cycles threaded → recent → relevance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    /// Forks nested under the session they came from, roots newest first.
    Threaded,
    /// Newest first, and a query only hides rows.
    Recent,
    /// Best match first, newest first among equals.
    Relevance,
}

impl SortMode {
    pub fn label(self) -> &'static str {
        match self {
            SortMode::Threaded => "Threaded",
            SortMode::Recent => "Recent",
            SortMode::Relevance => "Fuzzy",
        }
    }

    /// The next mode in pi's cycle.
    pub fn next(self) -> Self {
        match self {
            SortMode::Threaded => SortMode::Recent,
            SortMode::Recent => SortMode::Relevance,
            SortMode::Relevance => SortMode::Threaded,
        }
    }
}

/// Whether every row is offered, or only the ones something named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameFilter {
    All,
    Named,
}

impl NameFilter {
    pub fn label(self) -> &'static str {
        match self {
            NameFilter::All => "All",
            NameFilter::Named => "Named",
        }
    }

    pub fn next(self) -> Self {
        match self {
            NameFilter::All => NameFilter::Named,
            NameFilter::Named => NameFilter::All,
        }
    }
}

/// One drawn row: which row, and how deep the threaded view draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowView {
    /// Index into the rows the picker holds.
    pub row: usize,
    /// 0 for a root, 1 for a fork of it, and so on.
    pub depth: usize,
    /// The last child of its parent: pi's `└─` rather than `├─`.
    pub is_last: bool,
    /// For each ancestor level, whether a sibling follows it: pi's `│` guide lines.
    pub ancestors: Vec<bool>,
}

/// The rows a query leaves, in the order they are drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Arrangement {
    pub views: Vec<RowView>,
    /// A query that could not be read — today only a `re:` pattern the regex engine refused.
    pub error: Option<String>,
}

/// The rows pi's selector would draw for this query, this order and this name filter, every row
/// offered. The picker passes a scope, so this is the tests' entry as well: one query dialect, one
/// arrangement.
#[cfg(test)]
pub fn arrange(rows: &[SessionRow], query: &str, sort: SortMode, names: NameFilter) -> Arrangement {
    arrange_where(rows, query, sort, names, &|_| true)
}

/// [`arrange`], for the rows a scope keeps: `Current Folder` hides the sessions other projects hold
/// before the query is read, so a hidden row can never be matched or drawn.
pub fn arrange_where(
    rows: &[SessionRow],
    query: &str,
    sort: SortMode,
    names: NameFilter,
    keep: &dyn Fn(&SessionRow) -> bool,
) -> Arrangement {
    let visible: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| names == NameFilter::All || row.named)
        .filter(|(_, row)| keep(row))
        .map(|(index, _)| index)
        .collect();

    let trimmed = query.trim();
    if trimmed.is_empty() {
        // Threaded mode with nothing to search for is the whole point of the tree. A query flattens it:
        // a hidden fork would leave its children hanging under a row that is not drawn.
        return Arrangement {
            views: match sort {
                SortMode::Threaded => threaded(rows, &visible),
                SortMode::Recent | SortMode::Relevance => plain(&visible),
            },
            error: None,
        };
    }

    let parsed = parse_query(trimmed);
    if let Some(error) = parsed.error.clone() {
        return Arrangement {
            views: Vec::new(),
            error: Some(error),
        };
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut scored: Vec<(usize, u64)> = Vec::with_capacity(visible.len());
    for index in visible {
        if let Some(score) = score_row(&rows[index], &parsed, &mut matcher) {
            scored.push((index, score));
        }
    }
    // Recent mode keeps the incoming order — filtering is all a query does there. The other two rank:
    // best score first, newest first among equals.
    if sort == SortMode::Relevance {
        scored.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| rows[b.0].updated_at.cmp(&rows[a.0].updated_at))
        });
    }
    Arrangement {
        views: scored
            .into_iter()
            .map(|(row, _)| RowView {
                row,
                depth: 0,
                is_last: true,
                ancestors: Vec::new(),
            })
            .collect(),
        error: None,
    }
}

/// The rows in the order they arrived, flat.
fn plain(visible: &[usize]) -> Vec<RowView> {
    visible
        .iter()
        .map(|&row| RowView {
            row,
            depth: 0,
            is_last: true,
            ancestors: Vec::new(),
        })
        .collect()
}

/// Forks nested under their parent, roots and siblings sorted by the newest activity in their subtree,
/// drawn with pi's `├─`/`└─`/`│` prefixes.
fn threaded(rows: &[SessionRow], visible: &[usize]) -> Vec<RowView> {
    let mut by_path: std::collections::HashMap<PathBuf, usize> = std::collections::HashMap::new();
    for (position, &row) in visible.iter().enumerate() {
        by_path.insert(rows[row].path().to_path_buf(), position);
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); visible.len()];
    let mut roots: Vec<usize> = Vec::new();
    for (position, &row) in visible.iter().enumerate() {
        // A parent outside this list — another project's directory, or hidden by the name filter —
        // leaves the row a root, which is what pi does with a parent it does not hold.
        match rows[row]
            .parent
            .as_ref()
            .and_then(|parent| by_path.get(parent))
        {
            Some(&parent) if parent != position => children[parent].push(position),
            _ => roots.push(position),
        }
    }

    // A root sorts by what happened under it rather than by its own last turn: a fork is more recent
    // than the session it came from.
    let activity = subtree_activity(rows, visible, &children);
    roots.sort_by_key(|&position| std::cmp::Reverse(activity[position]));
    for list in &mut children {
        list.sort_by_key(|&position| std::cmp::Reverse(activity[position]));
    }

    let mut views = Vec::with_capacity(visible.len());
    let mut drawn: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for &root in &roots {
        draw_from(root, &children, visible, &mut views, &mut drawn);
    }
    // A corrupt store can name a cycle — a session forked from itself, or two from each other — and
    // nothing in it is reachable from a root. Those rows are drawn as roots rather than left out: a
    // session in the store is never lost from the list, whatever its parent chain says.
    for position in 0..visible.len() {
        if !drawn.contains(&position) {
            draw_from(position, &children, visible, &mut views, &mut drawn);
        }
    }
    views
}

/// One subtree, depth first, into `views`. An explicit stack rather than recursion: a fork chain can be
/// as long as the list, and the one thing a corrupt store must not do is overflow the stack.
fn draw_from(
    start: usize,
    children: &[Vec<usize>],
    visible: &[usize],
    views: &mut Vec<RowView>,
    drawn: &mut std::collections::HashSet<usize>,
) {
    let mut stack: Vec<(usize, usize, bool, Vec<bool>)> = vec![(start, 0, true, Vec::new())];
    while let Some((position, depth, is_last, ancestors)) = stack.pop() {
        if !drawn.insert(position) {
            continue;
        }
        views.push(RowView {
            row: visible[position],
            depth,
            is_last,
            ancestors: ancestors.clone(),
        });
        let count = children[position].len();
        for (index, &child) in children[position].iter().enumerate().rev() {
            let mut spine = ancestors.clone();
            // Only a non-root ancestor draws a guide line beside its descendants.
            if depth > 0 {
                spine.push(!is_last);
            }
            stack.push((child, depth + 1, index == count - 1, spine));
        }
    }
}

/// The newest activity in each subtree, so the tree sorts by what happened under a node.
fn subtree_activity(rows: &[SessionRow], visible: &[usize], children: &[Vec<usize>]) -> Vec<u64> {
    let mut activity: Vec<u64> = visible.iter().map(|&row| rows[row].updated_at).collect();
    // Children before parents, through an explicit stack, so a cycle cannot loop.
    let mut order: Vec<usize> = Vec::with_capacity(visible.len());
    let mut queued: Vec<bool> = vec![false; visible.len()];
    let mut finished: Vec<bool> = vec![false; visible.len()];
    let mut stack: Vec<(usize, bool)> = (0..visible.len()).rev().map(|i| (i, false)).collect();
    while let Some((position, done)) = stack.pop() {
        if done {
            if !finished[position] {
                finished[position] = true;
                order.push(position);
            }
            continue;
        }
        if queued[position] {
            continue;
        }
        queued[position] = true;
        stack.push((position, true));
        for &child in &children[position] {
            stack.push((child, false));
        }
    }
    for position in order {
        for &child in &children[position] {
            activity[position] = activity[position].max(activity[child]);
        }
    }
    activity
}

/// A query, read the way pi reads one: a `re:` pattern, or words and `"phrases"`.
///
/// The engine is Rust's `regex`, not the JavaScript `RegExp` pi compiles with, so a pattern that needs
/// lookaround or a backreference — `foo(?=bar)`, `(a)\1` — is refused here and accepted there. The refusal
/// is not silent: it becomes the notice line, and the list is empty until the pattern is fixed. Everything
/// the two engines share (classes, anchors, alternation, groups, repetition, the `i` flag) reads the same.
#[derive(Debug, Clone, Default)]
struct Query {
    tokens: Vec<(TokenKind, String)>,
    regex: Option<regex::Regex>,
    error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    /// A bare word: tries an exact hit first, then a scattered one in the name and the path.
    Fuzzy,
    /// `"quoted text"`: the words must appear next to each other, whatever the whitespace was.
    Phrase,
}

fn parse_query(query: &str) -> Query {
    let trimmed = query.trim();
    if let Some(pattern) = trimmed.strip_prefix("re:") {
        let pattern = pattern.trim();
        if pattern.is_empty() {
            return Query {
                tokens: Vec::new(),
                regex: None,
                error: Some("empty regex".to_string()),
            };
        }
        return match regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .size_limit(1 << 20)
            .build()
        {
            Ok(regex) => Query {
                tokens: Vec::new(),
                regex: Some(regex),
                error: None,
            },
            Err(error) => Query {
                tokens: Vec::new(),
                regex: None,
                error: Some(regex_cause(&error)),
            },
        };
    }

    // Words outside quotes, phrases inside them. Unbalanced quotes fall back to plain words, which is
    // what pi does rather than refusing the query the user is still typing.
    let mut tokens: Vec<(TokenKind, String)> = Vec::new();
    let mut buf = String::new();
    let mut in_quote = false;
    let mut unbalanced = false;
    for ch in trimmed.chars() {
        if ch == '"' {
            if in_quote {
                push_token(&mut tokens, TokenKind::Phrase, &mut buf);
            } else {
                push_token(&mut tokens, TokenKind::Fuzzy, &mut buf);
            }
            in_quote = !in_quote;
            continue;
        }
        if !in_quote && ch.is_whitespace() {
            push_token(&mut tokens, TokenKind::Fuzzy, &mut buf);
            continue;
        }
        buf.push(ch);
    }
    if in_quote {
        unbalanced = true;
    }
    push_token(&mut tokens, TokenKind::Fuzzy, &mut buf);
    if unbalanced {
        tokens = trimmed
            .split_whitespace()
            .map(|word| (TokenKind::Fuzzy, word.to_string()))
            .collect();
    }
    Query {
        tokens,
        regex: None,
        error: None,
    }
}

/// The one line of `regex`'s multi-line parse report worth showing: it draws the pattern and a caret
/// first, then states the cause as `error: …`. The cause is what a person needs to fix the query.
fn regex_cause(error: &regex::Error) -> String {
    let text = error.to_string();
    text.lines()
        .find_map(|line| line.trim().strip_prefix("error: "))
        .map(str::to_string)
        .unwrap_or_else(|| {
            text.lines()
                .next()
                .unwrap_or("invalid regex")
                .trim()
                .to_string()
        })
}

fn push_token(tokens: &mut Vec<(TokenKind, String)>, kind: TokenKind, buf: &mut String) {
    let value = buf.trim();
    if value.is_empty() {
        buf.clear();
        return;
    }
    tokens.push((kind, value.to_string()));
    buf.clear();
}

/// Lowercased, whitespace collapsed: what a phrase and a row's text are both compared as, so any
/// spacing or case difference between the two is not a difference at all.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

/// The score of one row, or `None` when the query does not match it. Lower is better.
fn score_row(row: &SessionRow, query: &Query, matcher: &mut Matcher) -> Option<u64> {
    if let Some(regex) = &query.regex {
        if regex.is_match(&row.title) {
            return Some(TIER_NAME * TIER_WEIGHT);
        }
        let id = row.id_text();
        if regex.is_match(&id) || regex.is_match(&row.cwd) {
            return Some(TIER_TEXT * TIER_WEIGHT);
        }
        if let Some(text) = &row.text
            && regex.is_match(text)
        {
            return Some(TIER_TEXT * TIER_WEIGHT);
        }
        return None;
    }

    let mut total = 0u64;
    for (kind, value) in &query.tokens {
        total += match kind {
            TokenKind::Phrase => phrase_score(row, value)?,
            TokenKind::Fuzzy => fuzzy_score(row, value, matcher)?,
        };
    }
    // A query of only spaces has nothing to match, and hides nothing either.
    (!query.tokens.is_empty()).then_some(total)
}

/// An exact hit, wherever it lands: the name first, then the id, the path, and the conversation.
fn literal_score(row: &SessionRow, needle: &str) -> Option<u64> {
    let needle = needle.to_lowercase();
    if !needle.is_empty() {
        if normalize(&row.title).contains(&needle) {
            return Some(TIER_NAME * TIER_WEIGHT);
        }
        if row.id_text().to_lowercase().contains(&needle) || normalize(&row.cwd).contains(&needle) {
            return Some(TIER_TEXT * TIER_WEIGHT);
        }
        if let Some(text) = &row.text
            && text.contains(&needle)
        {
            return Some(TIER_TEXT * TIER_WEIGHT);
        }
    }
    None
}

fn phrase_score(row: &SessionRow, phrase: &str) -> Option<u64> {
    literal_score(row, &normalize(phrase))
}

fn fuzzy_score(row: &SessionRow, needle: &str, matcher: &mut Matcher) -> Option<u64> {
    if let Some(score) = literal_score(row, needle) {
        return Some(score);
    }
    // Only the name and the path are searched for a scattered match: a subsequence hit inside a
    // conversation is noise, which is pi's own rule.
    let mut best: Option<u32> = None;
    let mut buf: Vec<char> = Vec::new();
    for field in [&row.title, &row.cwd] {
        let pattern = Pattern::new(
            needle,
            CaseMatching::Smart,
            Normalization::Smart,
            AtomKind::Fuzzy,
        );
        let haystack = Utf32Str::new(field, &mut buf);
        let score = pattern.score(haystack, matcher);
        if let Some(score) = score
            && best.is_none_or(|best| score > best)
        {
            best = Some(score);
        }
    }
    // Nucleo's score is higher for a better match, and pi's is lower: the tier dominates, then quality.
    best.map(|score| TIER_FUZZY * TIER_WEIGHT + u64::from(u32::MAX - score))
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    const NOW: u64 = 1_800_000_000;

    fn id(tail: u32) -> MakiId {
        format!("01a2271f-0b7c-71bf-93fb-{tail:012x}")
            .parse()
            .expect("a hyphenated uuid parses")
    }

    fn summary(tail: u32, title: &str, cwd: &str, age: u64, host: Option<&str>) -> SessionSummary {
        SessionSummary {
            id: id(tail),
            title: title.to_string(),
            cwd: cwd.to_string(),
            updated_at: NOW - age,
            host_session: host.map(str::to_string),
        }
    }

    fn pi(path: &str, title: &str, age: u64, parent: Option<&str>, named: bool) -> PiSession {
        PiSession {
            path: PathBuf::from(path),
            cwd: "/workspace/pi".to_string(),
            title: title.to_string(),
            updated_at: NOW - age,
            parent: parent.map(PathBuf::from),
            named,
        }
    }

    fn sources(current: u32) -> Sources {
        Sources {
            client_dir: PathBuf::from("/state/sessions"),
            current: id(current),
            current_host: None,
            cwd: PathBuf::from("/workspace/pi"),
            now: NOW,
        }
    }

    /// Two client sessions and two of pi's, the newest a fork of the oldest.
    fn rows() -> Vec<SessionRow> {
        merge_rows(
            vec![
                summary(9, "the picker", "/workspace/pi", 30, Some("/pi/twin.jsonl")),
                summary(8, "older work", "/workspace/maki", 7_200, None),
            ],
            vec![
                pi("/pi/twin.jsonl", "the picker", 20, None, false),
                pi("/pi/fork.jsonl", "a fork", 5, Some("/pi/root.jsonl"), false),
                pi("/pi/root.jsonl", "the root", 900_000, None, true),
            ],
            &sources(8),
        )
    }

    #[test_case(0 => "now" ; "just_now")]
    #[test_case(90 => "1m" ; "a_minute")]
    #[test_case(3_600 => "1h" ; "an_hour")]
    #[test_case(90_000 => "1d" ; "a_day")]
    #[test_case(1_209_600 => "2w" ; "a_fortnight")]
    fn ages_read_as_one_cell(seconds: u64) -> String {
        age_of(NOW.saturating_sub(seconds), NOW)
    }

    #[test]
    fn pi_rows_join_the_list_and_a_client_row_hides_its_twin() {
        let rows = rows();
        let titles: Vec<&str> = rows.iter().map(|row| row.title.as_str()).collect();
        assert_eq!(
            titles,
            vec!["a fork", "the picker", "older work", "the root"],
            "newest first, and the pi file a client row mirrors is not a second row"
        );
        assert!(
            rows[2].current,
            "the tab's own session is accented, not hidden"
        );
        assert_eq!(rows[1].file, PathBuf::from(format!("/state/sessions/{}.jsonl", id(9))));
        assert_eq!(rows[0].file, PathBuf::from("/pi/fork.jsonl"));
        // Each store answers "named" for itself: pi's row when a `session_info` entry named it, the
        // client's row when its own title is not the placeholder storage writes for a fresh session.
        assert!(rows[3].named, "the root was given a name");
        assert!(rows[1].named, "the client titled its own session");
    }

    #[test]
    fn a_scan_result_upgrades_the_row_it_names() {
        let mut rows = rows();
        let path = rows[1].file.clone();
        assert!(rows[1].text.is_none() && rows[1].messages.is_none());
        let result = ScanResult {
            path: path.clone(),
            messages: 42,
            text: "wire the picker rows".to_string(),
        };
        assert!(apply_scan(&mut rows, &result));
        assert_eq!(rows[1].messages, Some(42));
        assert_eq!(rows[1].text.as_deref(), Some("wire the picker rows"));
        assert!(
            !apply_scan(
                &mut rows,
                &ScanResult {
                    path: PathBuf::from("/pi/nowhere.jsonl"),
                    ..result
                }
            ),
            "a result for a file the list no longer holds changes nothing"
        );
    }

    #[test]
    fn a_query_hides_rows_and_recent_mode_keeps_the_order() {
        let rows = rows();
        let arrangement = arrange(&rows, "older", SortMode::Recent, NameFilter::All);
        assert_eq!(arrangement.views.len(), 1);
        assert_eq!(rows[arrangement.views[0].row].title, "older work");

        // Relevance ranks a name hit above a hit in the path, and both above nothing.
        let ranked = arrange(&rows, "picker", SortMode::Relevance, NameFilter::All);
        assert_eq!(ranked.views.len(), 1);
        assert_eq!(rows[ranked.views[0].row].title, "the picker");
    }

    #[test]
    fn a_phrase_needs_its_words_next_to_each_other_and_a_regex_is_a_pattern() {
        let mut rows = rows();
        rows[1].text = Some("we wired the picker rows today".to_string());
        let phrase = arrange(
            &rows,
            r#""wired the picker""#,
            SortMode::Recent,
            NameFilter::All,
        );
        assert_eq!(
            phrase.views.len(),
            1,
            "the phrase is in the conversation's text"
        );
        let apart = arrange(
            &rows,
            r#""the wired picker""#,
            SortMode::Recent,
            NameFilter::All,
        );
        assert!(
            apart.views.is_empty(),
            "the same words in another order do not match"
        );

        let regex = arrange(&rows, "re:pick.r", SortMode::Recent, NameFilter::All);
        assert_eq!(regex.views.len(), 1);
        let broken = arrange(&rows, "re:pick(", SortMode::Recent, NameFilter::All);
        assert!(broken.views.is_empty());
        assert!(
            broken
                .error
                .as_deref()
                .is_some_and(|error| !error.is_empty())
        );

        // What pi's `RegExp` accepts and this engine cannot. The list is empty and the notice says why,
        // rather than a query nobody can explain hiding every row.
        let lookahead = arrange(&rows, "re:pick(?=er)", SortMode::Recent, NameFilter::All);
        assert!(lookahead.views.is_empty());
        assert!(
            lookahead
                .error
                .as_deref()
                .is_some_and(|error| error.contains("not supported")),
            "{:?}",
            lookahead.error
        );
    }

    #[test]
    fn the_named_filter_keeps_only_sessions_something_named() {
        let rows = merge_rows(
            vec![
                summary(9, "a client title", "/workspace/pi", 30, None),
                // What a fresh session carries until its first prompt names it.
                summary(8, &title_from(None), "/workspace/pi", 60, None),
            ],
            vec![
                // A pi session nobody named: its first prompt stands in for a title, and the filter
                // hides it, which is what pi does with a session that has no `session_info` entry.
                pi("/pi/prompt.jsonl", "the first prompt", 40, None, false),
                pi("/pi/named.jsonl", "a name", 20, None, true),
            ],
            &sources(1),
        );
        let named = arrange(&rows, "", SortMode::Recent, NameFilter::Named);
        let titles: Vec<&str> = named
            .views
            .iter()
            .map(|view| rows[view.row].title.as_str())
            .collect();
        assert_eq!(titles, vec!["a name", "a client title"]);
        assert_eq!(
            arrange(&rows, "", SortMode::Recent, NameFilter::All)
                .views
                .len(),
            4
        );
    }

    #[test]
    fn threaded_mode_nests_a_fork_under_its_parent() {
        let rows = rows();
        let threaded = arrange(&rows, "", SortMode::Threaded, NameFilter::All);
        // The fork is the newest activity in its root's subtree, so the root leads with it.
        assert_eq!(rows[threaded.views[0].row].title, "the root");
        assert_eq!(threaded.views[0].depth, 0);
        assert_eq!(rows[threaded.views[1].row].title, "a fork");
        assert_eq!(threaded.views[1].depth, 1);
        assert!(
            threaded.views[1].is_last,
            "the only child is the last child"
        );
        let rest: Vec<&str> = threaded.views[2..]
            .iter()
            .map(|view| rows[view.row].title.as_str())
            .collect();
        assert_eq!(
            rest,
            vec!["the picker", "older work"],
            "the other roots follow, newest first"
        );

        // A search flattens the tree: a hidden fork must not leave its children under a missing row.
        let searched = arrange(&rows, "fork", SortMode::Threaded, NameFilter::All);
        assert_eq!(searched.views.len(), 1);
        assert_eq!(searched.views[0].depth, 0);
    }

    #[test]
    fn a_fork_chain_this_store_never_wrote_is_drawn_as_roots() {
        // A cycle: each session names the other as its parent. Neither is reachable from a root, and
        // both must still be drawn.
        let client = Vec::new();
        let cycle = vec![
            pi("/pi/a.jsonl", "a", 10, Some("/pi/b.jsonl"), false),
            pi("/pi/b.jsonl", "b", 20, Some("/pi/a.jsonl"), false),
        ];
        let rows = merge_rows(client, cycle, &sources(1));
        let arrangement = arrange(&rows, "", SortMode::Threaded, NameFilter::All);
        assert_eq!(arrangement.views.len(), 2);
        assert_eq!(
            arrangement.views[0].depth, 0,
            "a cycle hides nothing from the list"
        );
        assert_eq!(arrangement.views[1].depth, 1);
    }

    #[test]
    fn the_sort_cycle_is_threaded_then_recent_then_fuzzy() {
        assert_eq!(SortMode::Threaded.next(), SortMode::Recent);
        assert_eq!(SortMode::Recent.next(), SortMode::Relevance);
        assert_eq!(SortMode::Relevance.next(), SortMode::Threaded);
        assert_eq!(SortMode::Relevance.label(), "Fuzzy");
        assert_eq!(NameFilter::All.next(), NameFilter::Named);
    }
}
