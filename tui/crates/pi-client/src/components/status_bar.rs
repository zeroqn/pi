use std::borrow::Cow;
use std::collections::{BTreeMap, VecDeque};
use std::env;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use super::{RetryInfo, Status};

use crate::animation::spinner_frame;
use crate::components::keybindings::key;
use crate::theme;

use pi_providers::format_tokens;
use notify::{Config, Error, Event, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use tracing::warn;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::repaint::{Cadence, Dirty};

const TRUNCATE_PREFIX: &str = "..";
/// Rows the extension-status block may grow to under the bar. A cap rather than "as many as it needs":
/// three extensions at a narrow width want three rows, one each, which is this client's own set
/// (`mc:`, `rlm:`, `zg:`), and a runaway list of keys must not eat the transcript. Past it, the
/// remaining statuses share the last row and are cut there, as one row always was.
const MAX_STATUS_ROWS: usize = 3;
const CWD_MODEL_SEPARATOR: &str = "  ";
const FAST_LABEL: &str = " [fast]";
const WORKFLOW_LABEL: &str = " [workflow]";
const RESTRICTED_LABEL: &str = " [restricted]";
const YOLO_LABEL: &str = " [yolo]";
const YOLO_DIM_FACTOR: f32 = 0.15;

pub struct UsageStats {
    /// The whole session's bill, drawn next to the focused chat's own once
    /// subagents make the two differ.
    pub global_cost: Option<f64>,
    pub context_size: u32,
    pub cost: Option<f64>,
    /// What this chat's turns would have cost at the provider's published list
    /// price, shown next to `cost` only when the model is subsidised.
    pub list_cost: Option<f64>,
    /// Name of the subscription covering the bill (e.g. `"Max"`). `None`
    /// on every non-subsidised model, which keeps the list-price figure hidden.
    pub subsidy_source: Option<Arc<str>>,
    pub context_window: u32,
    pub show_global: bool,
}

/// Everything on the bar that moves with the clock. The view draws from it and
/// the cadence asks for frames from it, so a spinner can't freeze and an idle
/// bar can't keep painting.
pub struct Motion<'a> {
    pub working: bool,
    pub restoring: bool,
    pub retry: Option<&'a RetryInfo>,
}

pub struct StatusBarContext<'a> {
    pub status: &'a Status,
    pub motion: Motion<'a>,
    pub mode_label: Cow<'static, str>,
    pub mode_style: Style,
    pub model_id: &'a str,
    pub stats: UsageStats,
    pub auto_scroll: bool,
    pub chat_name: Option<&'a str>,
    pub thinking_label: Option<Cow<'static, str>>,
    pub fast: bool,
    pub workflow: bool,
    /// The folder has a trust question nobody answered with a yes. Sourced from
    /// the question, not from `!is_trusted()`, which is true in every folder
    /// with no `.maki` at all.
    pub restricted: bool,
    pub yolo: bool,
}

pub struct StatusBar {
    flash: Option<(String, Instant)>,
    /// Extension statuses by key, rendered on their own rows under the bar — one row where pi's footer
    /// spends one, more when they do not fit, so a narrow terminal cannot hide the last key's facts.
    ///
    /// Sorted by key when drawn (pi's own footer sorts with `localeCompare`), which makes the row's
    /// order independent of which extension reported first.
    statuses: BTreeMap<String, String>,
    /// Messages waiting for the line, oldest first.
    queued: VecDeque<String>,
    started_at: Instant,
    cwd_branch: String,
    pub flash_duration: Duration,
    branch_update_rx: Option<Receiver<()>>,
    /// Nobody reads this. It is here so it dies with the bar, and dropping it
    /// stops notify's event thread and closes the inotify fd. Every session
    /// builds its own bar, so a watcher that outlives it leaks a thread.
    _branch_watcher: Option<RecommendedWatcher>,
}

/// The status key pstack publishes its workflow row under (`STATUS_KEY` in pstack's `index.ts`).
const PSTACK_STATUS_KEY: &str = "pstack";
pub(crate) const POTETO_BADGE: &str = "[POTETO]";
pub(crate) const WAYFINDER_BADGE: &str = "[WAYFINDER]";
/// The badge pstack's row asks for, read from the marker it opens with: `🚀` names poteto mode and
/// `🔭` names Wayfinder's, while the loop count (`pstack: loop 3/5`) and the `poteto mode off` note
/// name neither. The marker is what the match reads, because the row arrives through pi's theme with
/// escape codes wrapped around the text.
const PSTACK_MARKERS: [(&str, &str); 2] = [
    ("\u{1f680}", POTETO_BADGE),
    ("\u{1f52d}", WAYFINDER_BADGE),
];

/// The footer badge a workflow row asks for, or `None` when it names no mode.
fn pstack_badge(text: &str) -> Option<&'static str> {
    PSTACK_MARKERS
        .iter()
        .find(|(marker, _)| text.contains(marker))
        .map(|(_, label)| *label)
}

impl StatusBar {
    pub fn new(flash_duration: Duration) -> Self {
        let (branch_update_rx, branch_watcher) = watch_branch().unzip();
        Self {
            flash: None,
            statuses: BTreeMap::new(),
            queued: VecDeque::new(),
            started_at: Instant::now(),
            cwd_branch: cwd_branch_label(),
            flash_duration,
            branch_update_rx,
            _branch_watcher: branch_watcher,
        }
    }

    /// Shows {msg} now, replacing whatever was showing. It answers something
    /// the user just did, and they want the latest state, not the one before.
    pub fn flash(&mut self, msg: String) {
        self.flash = Some((msg, Instant::now()));
    }

    /// Shows {msg} once the line is free, behind anything already waiting.
    /// Startup warnings come in a batch, and [`Self::flash`] would keep only
    /// the last of them.
    pub fn queue_flash(&mut self, msg: String) {
        if self.flash.is_some() {
            self.queued.push_back(msg);
            return;
        }
        self.flash = Some((msg, Instant::now()));
    }

    #[cfg(test)]
    pub fn flash_text(&self) -> Option<&str> {
        self.flash.as_ref().map(|(s, _)| s.as_str())
    }

    pub fn refresh_cwd(&mut self) {
        self.cwd_branch = cwd_branch_label();
        (self.branch_update_rx, self._branch_watcher) = watch_branch().unzip();
    }

    pub fn poll_branch_update(&mut self) -> Dirty {
        let Some(rx) = &self.branch_update_rx else {
            return Dirty::NO;
        };
        if rx.try_iter().next().is_none() {
            return Dirty::NO;
        }
        let branch = cwd_branch_label();
        let changed = branch != self.cwd_branch;
        self.cwd_branch = branch;
        Dirty::from(changed)
    }

    /// Takes down what is showing and hands the line to the next waiting
    /// message. The queue is kept on purpose: a turn ending makes a hint like
    /// "press esc again" stale, but not a startup warning nobody read yet.
    pub fn clear_flash(&mut self) {
        self.show_next();
    }

    /// Takes the message down once its time is up, and hands the line to the next. {rows} is what the
    /// message took on screen last frame, which is where its time comes from ([`Self::held_for`]).
    pub fn clear_expired_hint(&mut self, rows: u16) -> Dirty {
        if self
            .flash
            .as_ref()
            .is_none_or(|(_, t)| t.elapsed() < self.held_for(rows))
        {
            return Dirty::NO;
        }
        self.show_next();
        Dirty::YES
    }

    /// How long the message may stay, {rows} being the rows it took on screen.
    ///
    /// The first row is the whole of [`Self::flash_duration`]. Every row after it buys a whole one again, so
    /// a message that wraps is not taken away on the time a single line was given: at the default 1500ms,
    /// two rows stay 3000ms and three stay 4500ms. The step is the configured time itself, not a second
    /// number, so a user who sets their own duration keeps the same rule.
    fn held_for(&self, rows: u16) -> Duration {
        self.flash_duration * u32::from(rows.max(1))
    }

    /// `setStatus`: an extension's own line under the bar. `None` clears that key, which is the clear pi
    /// sends as an absent `statusText`, and the row goes when the last key does.
    ///
    /// An empty text clears too: a key with nothing in it would draw an empty row that looks like a bug.
    pub fn set_status(&mut self, key: &str, text: Option<&str>) {
        if key.is_empty() {
            return;
        }
        match text.map(sanitize_status) {
            Some(text) if !text.is_empty() => {
                self.statuses.insert(key.to_string(), text);
            }
            _ => {
                self.statuses.remove(key);
            }
        }
    }

    /// Every extension status goes at once, for the one event that makes them all stale: the tab taking a
    /// different session, whose extensions are not the ones that set them.
    pub fn clear_statuses(&mut self) {
        self.statuses.clear();
    }

    /// Whether an extension holds this key right now. The footer badge reads the read-only mode this way,
    /// so the badge and the guard the extension actually applies cannot disagree.
    pub fn has_status(&self, key: &str) -> bool {
        self.statuses.contains_key(key)
    }

    /// The badge pstack's active workflow wants. The badge takes the row that names it, so
    /// [`Self::status_rows`] stops drawing that row: the mode appears once, in the bar's own slot.
    pub fn pstack_badge(&self) -> Option<&'static str> {
        self.statuses
            .get(PSTACK_STATUS_KEY)
            .and_then(|text| pstack_badge(text))
    }

    /// How many rows the statuses take at {width}, so the caller sizes the area they are drawn in.
    pub fn status_height(&self, width: u16) -> u16 {
        self.status_rows(width).len() as u16
    }

    /// Extension statuses, packed onto whole rows: every key's text in key order, as many per row as
    /// fit, never split between two rows.
    ///
    /// pi's own footer spends exactly **one** row and cuts the tail of the join. This spends up to
    /// [`MAX_STATUS_ROWS`] instead, because the facts at the end of that join are the ones that move:
    /// rlm's `ch:` / `bg:` / `run:` clause only exists while work is live, and a narrow terminal used to
    /// lose it to whichever extension happened to sort earlier (`mc:` before it, `zg:` after). A fact
    /// pi cuts off, this draws on its own row — the client may show more than pi, never less.
    ///
    /// Two cuts survive the single-row version, so the footer stays bounded: a status wider than the
    /// whole width keeps a row to itself and is cut to it, and past [`MAX_STATUS_ROWS`] every remaining
    /// status shares the last row and is cut there.
    fn status_rows(&self, width: u16) -> Vec<Line<'static>> {
        let width = usize::from(width);
        if self.statuses.is_empty() || width == 0 {
            return Vec::new();
        }
        let style = theme::current().status_dim;
        let mut rows: Vec<String> = Vec::new();
        for (key, text) in &self.statuses {
            // A workflow's row is not drawn: the badge in the bar carries the mode instead.
            if key == PSTACK_STATUS_KEY && pstack_badge(text).is_some() {
                continue;
            }
            let fits_last = rows
                .last()
                .is_some_and(|last| last.width() + 1 + text.width() <= width);
            if fits_last {
                let last = rows.last_mut().expect("a row that fits the text");
                last.push(' ');
                last.push_str(text);
            } else if rows.len() < MAX_STATUS_ROWS {
                rows.push(text.clone());
            } else {
                let last = rows.last_mut().expect("the cap means a row exists");
                last.push(' ');
                last.push_str(text);
            }
        }
        rows.into_iter()
            .map(|row| truncate_head(&row, width).into_owned())
            .filter(|row| !row.is_empty())
            .map(|row| Line::from(Span::styled(row, style)))
            .collect()
    }

    /// The one way a message leaves the line, so none can leave it without
    /// handing it to the next.
    fn show_next(&mut self) {
        self.flash = self.queued.pop_front().map(|msg| (msg, Instant::now()));
    }

    /// A queue claims frames too. Startup fills it and then the UI sits idle,
    /// so without frames the next message would never get its turn.
    pub fn cadence(&self, motion: &Motion) -> Cadence {
        Cadence::when(
            motion.working || motion.restoring || motion.retry.is_some() || !self.queued.is_empty(),
            Cadence::SPINNER,
        )
    }

    /// The bar, and the message it could not show.
    ///
    /// A flash is one row, and the path, the model and the counters keep theirs, so a message can outrun
    /// the room it has. The bar does not cut it silent: it withdraws the message, draws the row without it
    /// — the path and the model take their width back — and hands it to the caller, which shows it where it
    /// fits.
    pub fn view(&self, frame: &mut Frame, area: Rect, ctx: &StatusBarContext) -> Option<&str> {
        // The bar is one row; extension statuses get the rows under it, which is where pi's own footer
        // puts them — one row usually, more when the statuses do not fit across the width.
        let [area, status_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        let flash = self.flash.as_ref().map(|(msg, _)| msg.as_str());
        let (left, right) = self.spans(area.width, ctx, flash);
        let (left_spans, right_spans, unshown) =
            if flash.is_some() && too_wide(&left, &right, area.width) {
                let (left, right) = self.spans(area.width, ctx, None);
                (left, right, flash)
            } else {
                (left, right, None)
            };

        let [left_area, right_area] = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(right_spans.iter().map(|s| s.width() as u16).sum()),
        ])
        .areas(area);

        frame.render_widget(Paragraph::new(Line::from(left_spans)), left_area);
        frame.render_widget(
            Paragraph::new(Line::from(right_spans)).alignment(Alignment::Right),
            right_area,
        );
        let rows = self.status_rows(status_area.width);
        if !rows.is_empty() {
            frame.render_widget(Paragraph::new(rows), status_area);
        }
        unshown
    }

    /// The bar's two halves at {width}, with {flash} on the end of the left when it is given.
    ///
    /// The message is built into the row it would be drawn in, so the caller can measure what the bar
    /// would show before it decides to show it.
    fn spans<'a>(
        &'a self,
        width: u16,
        ctx: &'a StatusBarContext<'a>,
        flash: Option<&'a str>,
    ) -> (Vec<Span<'a>>, Vec<Span<'a>>) {
        let mut left_spans = Vec::new();

            if ctx.motion.working {
                let ch = spinner_frame(self.started_at.elapsed().as_millis());
                left_spans.push(Span::styled(format!(" {ch}"), theme::current().spinner));
            }

            if ctx.motion.restoring {
                let ch = spinner_frame(self.started_at.elapsed().as_millis());
                left_spans.push(Span::styled(
                    format!(" {ch}"),
                    theme::current().status_notice,
                ));
            }

            left_spans.push(Span::styled(format!(" {}", ctx.mode_label), ctx.mode_style));

            if let Some(name) = ctx.chat_name {
                left_spans.push(Span::styled(
                    format!(" [{name}]"),
                    theme::current().status_dim,
                ));
            }

            // The one place the footer says the transcript is unpinned, so it
            // names the key that pins it again.
            if !ctx.auto_scroll {
                left_spans.push(Span::styled(
                    format!(
                        " auto-scroll paused \u{00b7} {} resumes",
                        key::SCROLL_END.label
                    ),
                    theme::current().status_dim,
                ));
            }

            if let Some(retry) = ctx.motion.retry {
                left_spans.push(Span::styled(
                    format!(" {}", retry.message),
                    theme::current().status_retry_error,
                ));
                // A fresh API key, or a smaller ask, waits for nothing. With no
                // countdown to run, a frozen "in 0s" would only look stuck, so the
                // banner just stands until the next attempt says something.
                let secs = retry
                    .deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs();
                let countdown = if secs > 0 {
                    format!(" in {secs}s")
                } else {
                    String::new()
                };
                left_spans.push(Span::styled(
                    format!(" · retrying{countdown} (#{})", retry.attempt),
                    theme::current().status_retry_info,
                ));
            }

            let mut right_spans = Vec::new();

            // A flash answers what the user just did, while the path and the
            // model sit there all day. So they shrink to make room for it.
            let flash_span =
                flash.map(|msg| Span::styled(format!(" {msg}"), theme::current().status_notice));

            // An error takes the whole bar over. The label saying the agent
            // approves everything has to survive that, so it is built out here
            // and both arms place it.
            let yolo_span = ctx.yolo.then(|| {
                Span::styled(
                    YOLO_LABEL,
                    theme::dim_style(theme::current().error, YOLO_DIM_FACTOR),
                )
            });

            match ctx.status {
                Status::Error { message: e, .. } => {
                    left_spans.push(Span::styled(format!(" {e}"), theme::current().error));
                    right_spans.extend(yolo_span);
                }
                _ => {
                    let pct = if ctx.stats.context_window > 0 {
                        (ctx.stats.context_size as f64 / ctx.stats.context_window as f64 * 100.0) as u32
                    } else {
                        0
                    };

                    let mut rest_spans = Vec::new();

                    if let Some(ref label) = ctx.thinking_label {
                        rest_spans.push(Span::styled(
                            format!(" [{label}]"),
                            theme::current().status_dim,
                        ));
                    }

                    if ctx.fast {
                        rest_spans.push(Span::styled(FAST_LABEL, theme::current().status_dim));
                    }
                    if ctx.workflow {
                        rest_spans.push(Span::styled(WORKFLOW_LABEL, theme::current().status_dim));
                    }
                    if ctx.restricted {
                        rest_spans.push(Span::styled(RESTRICTED_LABEL, theme::current().status_dim));
                    }
                    rest_spans.extend(yolo_span);

                    let context_text = format!(
                        "  {}/{} ({}%)",
                        format_tokens(u64::from(ctx.stats.context_size)),
                        format_tokens(u64::from(ctx.stats.context_window)),
                        pct,
                    );
                    let rest_text = match (
                        ctx.stats.cost,
                        ctx.stats.list_cost,
                        &ctx.stats.subsidy_source,
                    ) {
                        (Some(cost), Some(list), Some(source)) if list > 0.0 => {
                            format!("{context_text} ${cost:.3} (~${list:.3} {source}) ")
                        }
                        (Some(cost), _, _) => format!("{context_text} ${cost:.3} "),
                        (None, _, _) => format!("{context_text} "),
                    };
                    rest_spans.push(Span::styled(
                        rest_text,
                        Style::new().fg(theme::current().foreground),
                    ));

                    if let Some(global) = ctx.stats.global_cost.filter(|_| ctx.stats.show_global) {
                        let global_text = format!(" \u{03a3}${global:.3} ");
                        rest_spans.push(Span::styled(
                            global_text,
                            Style::new().fg(theme::current().foreground),
                        ));
                    }

                    let reserved = left_spans
                        .iter()
                        .chain(rest_spans.iter())
                        .chain(flash_span.iter())
                        .map(Span::width)
                        .sum::<usize>()
                        + CWD_MODEL_SEPARATOR.width();
                    let available = (width as usize).saturating_sub(reserved);
                    let model = truncate_tail(ctx.model_id, available / 2);
                    let cwd = truncate_tail(&self.cwd_branch, available.saturating_sub(model.width()));

                    right_spans.push(Span::styled(cwd, theme::current().status_dim));
                    right_spans.push(Span::raw(CWD_MODEL_SEPARATOR));
                    right_spans.push(Span::styled(model, theme::current().status_dim));
                    right_spans.append(&mut rest_spans);
                }
            }

            left_spans.extend(flash_span);

            (left_spans, right_spans)
        }
}

/// Whether the bar's two halves outrun the row they share. The right half keeps its length, so whatever
/// is left over is the room the left half has to draw its message in.
fn too_wide(left: &[Span<'_>], right: &[Span<'_>], width: u16) -> bool {
    left.iter()
        .chain(right.iter())
        .map(Span::width)
        .sum::<usize>()
        > usize::from(width)
}

fn truncate_tail(s: &str, max_width: usize) -> Cow<'_, str> {
    if s.width() <= max_width {
        return Cow::Borrowed(s);
    }
    let budget = max_width.saturating_sub(TRUNCATE_PREFIX.width());
    let mut used = 0;
    let mut start = s.len();
    for (i, c) in s.char_indices().rev() {
        let w = c.width().unwrap_or(0);
        if used + w > budget {
            break;
        }
        used += w;
        start = i;
    }
    Cow::Owned(format!("{TRUNCATE_PREFIX}{}", &s[start..]))
}

/// pi's own footer's sanitizer: newlines, tabs and carriage returns become spaces and runs collapse, so a
/// multi-line status cannot break the row or the layout under it.
fn sanitize_status(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// {s} cut to {max_width} cells, with `...` where it was cut. Unlike [`truncate_tail`] the head is what a
/// status keeps, because its first words are the ones naming the work.
fn truncate_head(s: &str, max_width: usize) -> Cow<'_, str> {
    if s.width() <= max_width {
        return Cow::Borrowed(s);
    }
    let ellipsis = "...";
    if max_width <= ellipsis.width() {
        return Cow::Borrowed("");
    }
    let budget = max_width - ellipsis.width();
    let mut used = 0;
    let mut end = 0;
    for (i, c) in s.char_indices() {
        let w = c.width().unwrap_or(0);
        if used + w > budget {
            break;
        }
        used += w;
        end = i + c.len_utf8();
    }
    Cow::Owned(format!("{}{ellipsis}", &s[..end]))
}

fn collapse_home(path: &str) -> String {
    let Some(home) = pi_storage::paths::home() else {
        return path.to_string();
    };
    collapse_home_with(path, &home.to_string_lossy())
}

fn collapse_home_with(path: &str, home: &str) -> String {
    path.strip_prefix(home)
        .map(|rest| format!("~{rest}"))
        .unwrap_or_else(|| path.to_string())
}

fn cwd_branch_label() -> String {
    let cwd = env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| ".".into());
    let label = collapse_home(&cwd);
    match detect_branch(&cwd) {
        Some(branch) => format!("{label}:{branch}"),
        None => label,
    }
}

fn detect_branch(cwd: &str) -> Option<String> {
    let head = std::fs::read_to_string(find_git_dir(Path::new(cwd))?.join("HEAD")).ok()?;
    let head = head.trim();
    head.strip_prefix("ref: refs/heads/")
        .map(str::to_string)
        .or_else(|| Some(head.get(..7)?.to_string()))
}

fn find_git_dir(cwd: &Path) -> Option<std::path::PathBuf> {
    let mut dir = cwd;
    loop {
        let git = dir.join(".git");
        if git.is_dir() {
            return Some(git);
        }
        if let Ok(contents) = std::fs::read_to_string(&git) {
            let path = contents.trim().strip_prefix("gitdir: ")?.trim_start();
            let path = Path::new(path);
            return Some(if path.is_absolute() {
                path.to_path_buf()
            } else {
                dir.join(path)
            });
        }
        dir = dir.parent()?;
    }
}

/// Access events are left out. Reading `HEAD` is one, so a watcher that
/// took them would wake the poll that reads it, and that read would wake
/// it again, every tick for as long as the app runs.
fn watch_branch() -> Option<(Receiver<()>, RecommendedWatcher)> {
    let cwd = env::current_dir().ok()?;
    let git_dir = find_git_dir(&cwd)?;
    let (tx, rx) = sync_channel(1);
    let on_event = move |res: Result<Event, _>| {
        if res.is_ok_and(|e| e.paths.iter().any(|p| p.ends_with("HEAD"))) {
            let _ = tx.try_send(());
        }
    };
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    let unavailable = |e: &Error| {
        warn!(error = %e, git_dir = %git_dir.display(), "git branch watcher unavailable");
    };
    let mut watcher = RecommendedWatcher::new(on_event, config)
        .inspect_err(unavailable)
        .ok()?;
    watcher
        .watch(&git_dir, RecursiveMode::NonRecursive)
        .inspect_err(unavailable)
        .ok()?;
    Some((rx, watcher))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::repaint::expect::QUIET;
    use tempfile::TempDir;
    use test_case::test_case;

    const FLASH_TTL: Duration = Duration::from_secs(3600);
    const FLASH_MSG: &str = "Copied";
    const EXPECT_FLASH: &str = "a queued message has to reach the bar";
    const EXPECT_EVERY_MESSAGE: &str = "every flashed message has to be shown, in order";
    const EXPECT_DRAINS: &str = "the bar has to end up empty";
    const EXPECT_IDLE: &str = "nothing waiting means no frames to claim";
    const EXPECT_TICKING: &str = "a waiting message has to claim the frames that advance it";
    const EXPECT_NEWEST: &str = "a flash answers the user's last action, not an earlier one";
    const STALE_BRANCH: &str = "/nowhere:gone";
    const LONG_CWD: &str = "~/projects/a/rather/deep/folder/for/this/repository:feature/branch";
    const LONG_FLASH: &str =
        "a plugin wrote part of this shell line: retype it yourself in a fresh input";
    const NO_HOST_MSG: &str =
        "no pi host for this tab: it shows its stored transcript and cannot send";
    /// The terminal this message outran, measured: it fitted at 120 and stopped mid-word at 80.
    const NARROW_BAR: u16 = 80;
    const WIDE_BAR: u16 = 160;
    const EXPECT_HANDED_BACK: &str =
        "the caller gets the whole message, so it can be drawn where it fits";
    const EXPECT_NOT_CUT: &str = "the bar must not show a cut of a message it handed back";
    const EXPECT_ROOM_BACK: &str = "the path and the model take back the width the message had";
    const EXPECT_KEPT: &str = "a message the bar holds in full is not handed back";
    const EXPECT_WHOLE: &str = "and it is shown whole";
    /// The key pstack publishes an armed loop's count under (`LOOP_STATUS_KEY` in pstack's `index.ts`).
    /// The badge ignores it: a count is not a workflow, and pstack writes it while the mode's row stands.
    const PSTACK_LOOP_STATUS_KEY: &str = "pstack-loop";
    const BAR_WIDTH: u16 = 120;
    const MODEL_ID: &str = "test-model";
    const CONTEXT_SIZE: u32 = 12_000;
    const CHAT_COST: f64 = 0.25;
    const CHAT_COST_TEXT: &str = "$0.250";
    const SESSION_COST: f64 = 1.5;
    const SESSION_COST_TEXT: &str = "\u{03a3}$1.500";
    const SIGMA: char = '\u{03a3}';
    const RETRY_MESSAGE: &str = "rate limited";
    const RETRY_ATTEMPT: u32 = 2;
    const COUNTDOWN: &str = "retrying in";
    const STILL: Motion = Motion {
        working: false,
        restoring: false,
        retry: None,
    };
    /// Long enough that the countdown cannot lapse mid-render.
    const RETRY_DELAY: Duration = Duration::from_secs(600);

    fn render(global_cost: Option<f64>, show_global: bool, yolo: bool) -> String {
        render_status(&Status::Idle, global_cost, show_global, yolo)
    }

    fn render_status(
        status: &Status,
        global_cost: Option<f64>,
        show_global: bool,
        yolo: bool,
    ) -> String {
        draw(&context(status, global_cost, show_global, yolo))
    }

    fn draw(ctx: &StatusBarContext<'_>) -> String {
        draw_bar(&StatusBar::new(FLASH_TTL), ctx)
    }

    fn draw_bar(bar: &StatusBar, ctx: &StatusBarContext<'_>) -> String {
        bar_at(bar, ctx, BAR_WIDTH).0
    }

    /// What the bar draws at {width}, and the message it handed back rather than cutting it.
    fn bar_at(bar: &StatusBar, ctx: &StatusBarContext<'_>, width: u16) -> (String, Option<String>) {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 1)).unwrap();
        let mut unshown = None;
        terminal
            .draw(|f| unshown = bar.view(f, f.area(), ctx).map(str::to_owned))
            .unwrap();
        (
            crate::components::buffer_text(terminal.backend().buffer()),
            unshown,
        )
    }

    fn context<'a>(
        status: &'a Status,
        global_cost: Option<f64>,
        show_global: bool,
        yolo: bool,
    ) -> StatusBarContext<'a> {
        StatusBarContext {
            status,
            motion: STILL,
            mode_label: "build".into(),
            mode_style: Style::new(),
            model_id: MODEL_ID,
            stats: UsageStats {
                global_cost,
                context_size: CONTEXT_SIZE,
                cost: Some(CHAT_COST),
                list_cost: None,
                subsidy_source: None,
                context_window: crate::components::TEST_CONTEXT_WINDOW,
                show_global,
            },
            auto_scroll: true,
            chat_name: None,
            thinking_label: None,
            fast: false,
            workflow: false,
            restricted: false,
            yolo,
        }
    }

    /// Every cell of one row, so a test can assert on the bar's own line and the status row separately.
    fn row_text(buf: &ratatui::buffer::Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| {
                buf.cell(ratatui::layout::Position::new(x, y))
                    .map_or(' ', |cell| cell.symbol().chars().next().unwrap_or(' '))
            })
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    /// The bar in a two-row terminal: its own line, then the row extension statuses get.
    fn draw_rows(bar: &StatusBar, ctx: &StatusBarContext<'_>) -> [String; 2] {
        let rows = draw_tall(bar, ctx, 2);
        [rows[0].clone(), rows[1].clone()]
    }

    /// The bar in a terminal of {height} rows: its own line, then every row the statuses spill onto.
    fn draw_tall(bar: &StatusBar, ctx: &StatusBarContext<'_>, height: u16) -> Vec<String> {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(BAR_WIDTH, height)).unwrap();
        terminal
            .draw(|f| {
                bar.view(f, f.area(), ctx);
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        (0..height).map(|y| row_text(buf, y)).collect()
    }

    /// Reading back through the transcript is the one state the footer spends words on: it names the key
    /// that follows the latest message again, and says nothing at all while the view is pinned.
    #[test]
    fn an_unpinned_view_names_the_key_that_follows_the_latest_message() {
        let mut ctx = context(&Status::Idle, None, false, false);
        ctx.auto_scroll = false;
        let bar = draw(&ctx);
        let paused = format!(
            "auto-scroll paused \u{00b7} {} resumes",
            key::SCROLL_END.label
        );
        assert!(bar.contains(&paused), "the footer names the key: {bar}");

        ctx.auto_scroll = true;
        let bar = draw(&ctx);
        assert!(
            !bar.contains("auto-scroll paused"),
            "a pinned view says nothing: {bar}"
        );
    }

    /// pstack publishes the workflow under its own key and the client says it in the badge instead: that row
    /// is not drawn. The loop count has a key of its own, so arming one leaves the badge alone and keeps the
    /// count's row. The mode's row arrives through pi's theme, so its text is wrapped in escape codes and the
    /// marker is what the match reads.
    #[test]
    fn a_workflow_mode_lands_in_the_badge_instead_of_a_row() {
        let ctx = context(&Status::Idle, None, false, false);
        let mut bar = StatusBar::new(FLASH_TTL);

        bar.set_status(PSTACK_STATUS_KEY, Some("\u{1b}[38;2;1;2;3m🚀 poteto mode\u{1b}[39m"));
        assert_eq!(bar.pstack_badge(), Some("[POTETO]"));
        assert_eq!(draw_rows(&bar, &ctx)[1], "", "the badge carries the mode: no row");

        // An armed loop is a second key, so the count is drawn while the badge still names the mode.
        bar.set_status(PSTACK_LOOP_STATUS_KEY, Some("pstack: loop 3/5"));
        assert_eq!(bar.pstack_badge(), Some("[POTETO]"), "a count does not take the mode away");
        assert_eq!(draw_rows(&bar, &ctx)[1], "pstack: loop 3/5");

        // Wayfinder pauses the loop, so the extension clears the count's row along with it.
        bar.set_status(PSTACK_STATUS_KEY, Some("🔭 wayfinder mode"));
        bar.set_status(PSTACK_LOOP_STATUS_KEY, None);
        assert_eq!(bar.pstack_badge(), Some("[WAYFINDER]"));
        assert_eq!(draw_rows(&bar, &ctx)[1], "", "the badge is the only place the mode appears");

        bar.set_status(PSTACK_LOOP_STATUS_KEY, Some("pstack: loop 3/5"));
        bar.set_status(PSTACK_STATUS_KEY, Some("· poteto mode off"));
        assert_eq!(bar.pstack_badge(), None, "the off note names no mode");
        assert_eq!(
            draw_rows(&bar, &ctx)[1],
            "· poteto mode off pstack: loop 3/5",
            "the note and the count share the row"
        );
    }

    /// pi draws extension statuses on the footer's third row, under the bar's own line. The row is the
    /// last key's to remove: a clear that empties the map takes the row away rather than leaving it blank.
    #[test]
    fn an_extension_status_gets_the_third_row_and_clearing_it_removes_the_row() {
        let mut bar = StatusBar::new(FLASH_TTL);
        let ctx = context(&Status::Idle, None, false, false);
        let rows = draw_rows(&bar, &ctx);
        assert!(rows[0].contains(MODEL_ID), "the bar keeps its own line: {rows:?}");
        assert_eq!(rows[1], "", "no status means no third row: {rows:?}");

        bar.set_status("my-ext", Some("Turn 3 running..."));
        let rows = draw_rows(&bar, &ctx);
        assert_eq!(rows[1], "Turn 3 running...", "{rows:?}");

        bar.set_status("my-ext", None);
        let rows = draw_rows(&bar, &ctx);
        assert_eq!(rows[1], "", "clearing the last key removes the row: {rows:?}");

        // Two keys are joined in key order, not in the order they were set.
        bar.set_status("zeta", Some("last"));
        bar.set_status("alpha", Some("first"));
        let rows = draw_rows(&bar, &ctx);
        assert_eq!(rows[1], "first last", "{rows:?}");
    }

    /// A status is one line: what an extension puts in it cannot break the row or the layout under it.
    #[test]
    fn a_multi_line_status_collapses_onto_the_one_row() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.set_status("ext", Some("line one\nline\ttwo"));
        let rows = draw_rows(&bar, &context(&Status::Idle, None, false, false));
        assert_eq!(rows[1], "line one line two", "{rows:?}");
    }

    /// A long status keeps its first words and says where it was cut, and a too-narrow terminal draws
    /// nothing rather than a bare ellipsis.
    #[test_case(&["a very long status that will not fit the bar at all"], BAR_WIDTH
        => "a very long status that will not fit the bar at all" ; "it_fits_untouched")]
    #[test_case(&["abcdefghij"], 6 => "abc..." ; "the_head_survives")]
    #[test_case(&["abcdefghij"], 3 => "" ; "no_room_for_words")]
    fn a_status_row_is_cut_at_the_width(statuses: &[&str], width: u16) -> String {
        let mut bar = StatusBar::new(FLASH_TTL);
        for (i, status) in statuses.iter().enumerate() {
            bar.set_status(&format!("k{i}"), Some(status));
        }
        bar.status_rows(width)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// Whole statuses pack onto rows and spill over rather than being cut: nothing is lost while there
    /// is a row left to give, which is what keeps rlm's live-work clause visible at a narrow width.
    #[test]
    fn statuses_pack_onto_whole_rows() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.set_status("a", Some("first status"));
        bar.set_status("b", Some("second status"));
        bar.set_status("c", Some("third status"));
        // 12 + 1 + 13 = 26 cells: two fit at 30, the third does not.
        let rows: Vec<String> = bar.status_rows(30).iter().map(ToString::to_string).collect();
        assert_eq!(rows, ["first status second status", "third status"]);
        assert_eq!(bar.status_height(30), 2);
        // At 18 not even two fit, so every status keeps its own row.
        let rows: Vec<String> = bar.status_rows(18).iter().map(ToString::to_string).collect();
        assert_eq!(rows, ["first status", "second status", "third status"]);
        assert_eq!(bar.status_height(18), 3);
    }

    /// A status wider than the whole row still gets a row of its own, cut to the width: an extension
    /// that writes a paragraph cannot take the row below it away from the others.
    #[test]
    fn a_status_wider_than_the_row_is_cut_on_its_own_row() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.set_status("a", Some("a status far wider than any row this bar has"));
        bar.set_status("b", Some("short"));
        let rows: Vec<String> = bar.status_rows(20).iter().map(ToString::to_string).collect();
        assert_eq!(rows, ["a status far wide...", "short"], "{rows:?}");
    }

    /// Past the cap the rest share the last row and are cut there, so a list of keys cannot grow the
    /// footer without a bound and the keys before it stay whole.
    #[test]
    fn past_the_row_cap_the_rest_share_the_last_row() {
        let mut bar = StatusBar::new(FLASH_TTL);
        for i in 0..12 {
            bar.set_status(&format!("k{i:02}"), Some(&format!("status {i}")));
        }
        let rows: Vec<String> = bar.status_rows(10).iter().map(ToString::to_string).collect();
        assert_eq!(rows.len(), MAX_STATUS_ROWS, "{rows:?}");
        assert_eq!(rows[0], "status 0");
        assert_eq!(bar.status_height(10), MAX_STATUS_ROWS as u16, "the cap is what the layout is told");
        assert!(rows[MAX_STATUS_ROWS - 1].ends_with("..."), "the spilled tail is cut: {rows:?}");
    }

    /// The spilled status rows are drawn under the bar, not just measured: the layout height and the
    /// painter must agree, or a wrapped status would be cut by the area that holds it.
    #[test]
    fn spilled_status_rows_are_drawn_under_the_bar() {
        let mut bar = StatusBar::new(FLASH_TTL);
        let wide = "x".repeat(100);
        bar.set_status("a", Some(&format!("first {wide}")));
        bar.set_status("b", Some(&format!("second {wide}")));
        let ctx = context(&Status::Idle, None, false, false);
        let rows = draw_tall(&bar, &ctx, 3);
        assert!(rows[1].starts_with("first "), "{rows:?}");
        assert!(rows[2].starts_with("second "), "{rows:?}");
    }

    /// A restricted folder says so for the whole session: the startup card is
    /// long gone by the time the user wonders why their project config did
    /// nothing.
    #[test_case(true  => true  ; "a_restricted_folder_says_so")]
    #[test_case(false => false ; "a_trusted_folder_stays_quiet")]
    fn the_bar_advertises_restricted(restricted: bool) -> bool {
        let mut ctx = context(&Status::Idle, None, false, false);
        ctx.restricted = restricted;

        draw(&ctx).contains(RESTRICTED_LABEL.trim())
    }

    /// The sigma is the whole session's bill, and only the session can hand it
    /// over. Pricing the focused chat's counters instead (what the bar used to
    /// do) tells the user a paid session was free, or bills another chat's
    /// tokens at this model's rates. A lone chat has nothing extra to show.
    #[test_case(Some(SESSION_COST), true  => true  ; "subagents_add_the_session_total")]
    #[test_case(Some(SESSION_COST), false => false ; "single_chat_shows_its_own_cost_only")]
    #[test_case(None,               true  => false ; "unpriced_session_claims_nothing")]
    fn session_total_appears_only_when_there_is_one_to_show(
        global_cost: Option<f64>,
        show_global: bool,
    ) -> bool {
        let text = render(global_cost, show_global, false);
        assert_eq!(text.matches(CHAT_COST_TEXT).count(), 1, "{text}");
        let shown = text.matches(SESSION_COST_TEXT).count() == 1;
        assert_eq!(
            text.contains(SIGMA),
            shown,
            "a sigma carrying another number is a misrender: {text}"
        );
        shown
    }

    /// Yolo now outlives the process that turned it on, so the one-shot flash
    /// is no longer enough to tell the user their prompts are being skipped.
    #[test_case(true  => true  ; "a_bypassed_session_says_so")]
    #[test_case(false => false ; "a_prompting_session_stays_quiet")]
    fn the_bar_advertises_yolo(yolo: bool) -> bool {
        render(None, false, yolo).contains(YOLO_LABEL.trim())
    }

    /// The path and the model are there all day, so a message answering
    /// what the user just did is read in full before them.
    #[test]
    fn a_flash_pushes_the_path_and_model_aside() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.cwd_branch = LONG_CWD.into();
        bar.flash(LONG_FLASH.into());

        let text = draw_bar(&bar, &context(&Status::Idle, None, false, false));

        assert!(text.contains(LONG_FLASH), "{text}");
    }

    /// The defect the toast exists for: a message wider than the row was drawn cut, and the cut said
    /// nothing.
    #[test]
    fn a_message_the_bar_cannot_hold_goes_back_to_the_caller() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.cwd_branch = LONG_CWD.into();
        bar.flash(NO_HOST_MSG.into());

        let (text, unshown) = bar_at(&bar, &context(&Status::Idle, None, false, false), NARROW_BAR);

        assert_eq!(unshown.as_deref(), Some(NO_HOST_MSG), "{EXPECT_HANDED_BACK}");
        assert!(!text.contains("cannot send"), "{EXPECT_NOT_CUT}: {text}");
        assert!(text.contains(MODEL_ID), "{EXPECT_ROOM_BACK}: {text}");
    }

    #[test]
    fn a_message_the_bar_can_hold_stays_in_it() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.flash(NO_HOST_MSG.into());

        let (text, unshown) = bar_at(&bar, &context(&Status::Idle, None, false, false), WIDE_BAR);

        assert_eq!(unshown, None, "{EXPECT_KEPT}");
        assert!(text.contains("cannot send"), "{EXPECT_WHOLE}: {text}");
    }

    #[test]
    fn an_error_does_not_hide_yolo() {
        let status = Status::Error {
            message: "something went wrong".into(),
            since: Instant::now(),
        };
        let text = render_status(&status, None, false, true);
        assert!(text.contains(YOLO_LABEL.trim()), "{text}");
    }

    #[test_case("/home/user/projects/app", "/home/user", "~/projects/app" ; "inside_home")]
    #[test_case("/tmp/other", "/home/user", "/tmp/other"                  ; "outside_home")]
    #[test_case("/home/user", "/home/user", "~"                           ; "exact_home")]
    fn collapse_home_cases(path: &str, home: &str, expected: &str) {
        assert_eq!(collapse_home_with(path, home), expected);
    }

    #[test_case("~/projects/maki:main", 30, "~/projects/maki:main" ; "fits_untouched")]
    #[test_case("~/projects/maki:main", 10, "..aki:main"           ; "ascii_tail")]
    #[test_case("~/文档/proj:分支", 8, "..j:分支"                  ; "cjk_path_and_branch")]
    #[test_case("release/🚀-v2", 6, "..-v2"                        ; "emoji_branch")]
    #[test_case("abc", 2, ".."                                     ; "prefix_only")]
    #[test_case("", 0, ""                                          ; "empty")]
    fn truncate_tail_cases(input: &str, max_width: usize, expected: &str) {
        assert_eq!(truncate_tail(input, max_width), expected);
    }

    fn tmp_with_head(content: Option<&str>) -> (TempDir, String) {
        let dir = TempDir::new().unwrap();
        if let Some(head) = content {
            let git = dir.path().join(".git");
            fs::create_dir(&git).unwrap();
            fs::write(git.join("HEAD"), head).unwrap();
        }
        let path = dir.path().to_string_lossy().into_owned();
        (dir, path)
    }

    #[test]
    fn detect_branch_from_worktree() {
        let dir = TempDir::new().unwrap();
        let wt_head = dir.path().join("main/.git/worktrees/wt");
        fs::create_dir_all(&wt_head).unwrap();
        fs::write(dir.path().join("main/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(wt_head.join("HEAD"), "ref: refs/heads/db/worktree-branch\n").unwrap();
        let wt = dir.path().join("wt");
        fs::create_dir(&wt).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", wt_head.display())).unwrap();
        assert_eq!(
            detect_branch(&wt.to_string_lossy()),
            Some("db/worktree-branch".to_string())
        );
    }

    #[test_case(Some("ref: refs/heads/feature/foo\n"), Some("feature/foo") ; "regular_ref")]
    #[test_case(Some("abc1234deadbeef\n"),            Some("abc1234")      ; "detached_head")]
    #[test_case(None,                                 None                 ; "no_git_dir")]
    fn detect_branch_cases(head: Option<&str>, expected: Option<&str>) {
        let (_dir, path) = tmp_with_head(head);
        assert_eq!(detect_branch(&path), expected.map(String::from));
    }

    #[test]
    fn detect_branch_from_subdirectory() {
        let (_dir, path) = tmp_with_head(Some("ref: refs/heads/main\n"));
        let sub = Path::new(&path).join("sub");
        fs::create_dir(&sub).unwrap();
        assert_eq!(
            detect_branch(&sub.to_string_lossy()),
            Some("main".to_string())
        );
    }

    /// Once the flash is gone nothing clears the debt, so only the tick that
    /// removes it may report a change, or the loop never settles. The two
    /// lifetimes stand in for time passing: rewinding an `Instant` by an hour
    /// panics on a machine that booted less than an hour ago.
    #[test_case(false, FLASH_TTL      => Dirty::NO  ; "no_flash")]
    #[test_case(true,  FLASH_TTL      => Dirty::NO  ; "flash_still_visible")]
    #[test_case(true,  Duration::ZERO => Dirty::YES ; "flash_expired")]
    fn clear_expired_hint_owes_the_frame_only_once(flashing: bool, ttl: Duration) -> Dirty {
        let mut bar = StatusBar::new(ttl);
        if flashing {
            bar.flash(FLASH_MSG.into());
        }

        let first = bar.clear_expired_hint(1);
        assert_eq!(bar.clear_expired_hint(1), Dirty::NO, "{QUIET}");
        first
    }

    /// A wrapped message is not taken away on the time one line was given: the card's rows buy time, and
    /// each extra row buys a whole configured duration, so one number still governs all of them.
    #[test_case(0 => Duration::from_millis(1500) ; "nothing counted is the bar's one row")]
    #[test_case(1 => Duration::from_millis(1500) ; "the bar's own line")]
    #[test_case(2 => Duration::from_millis(3000) ; "one extra row")]
    #[test_case(3 => Duration::from_millis(4500) ; "two extra rows")]
    fn a_message_is_held_for_the_rows_it_took(rows: u16) -> Duration {
        let bar = StatusBar::new(Duration::from_millis(1500));

        bar.held_for(rows)
    }


    /// A toggle says what just happened, and the user is looking when it
    /// does. Queuing these would answer the press before last.
    #[test]
    fn flashing_replaces_what_is_showing() {
        let mut bar = StatusBar::new(FLASH_TTL);

        bar.flash("enabled".into());
        bar.flash("disabled".into());

        assert_eq!(bar.flash_text(), Some("disabled"), "{EXPECT_NEWEST}");
        assert_eq!(bar.cadence(&STILL), Cadence::IDLE, "{EXPECT_IDLE}");
    }

    #[test]
    fn every_queued_message_gets_its_turn() {
        let mut bar = StatusBar::new(Duration::ZERO);
        let msgs = ["first", "second", "third"];

        for msg in msgs {
            bar.queue_flash((*msg).into());
        }

        let mut seen = Vec::new();
        for _ in 0..msgs.len() {
            seen.push(bar.flash_text().expect(EXPECT_FLASH).to_owned());
            let _ = bar.clear_expired_hint(1);
        }

        assert_eq!(seen, msgs, "{EXPECT_EVERY_MESSAGE}");
        assert_eq!(bar.flash_text(), None, "{EXPECT_DRAINS}");
    }

    #[test]
    fn a_queue_claims_frames() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.queue_flash(FLASH_MSG.into());
        assert_eq!(bar.cadence(&STILL), Cadence::IDLE, "{EXPECT_IDLE}");

        bar.queue_flash(FLASH_MSG.into());

        assert_eq!(bar.cadence(&STILL), Cadence::SPINNER, "{EXPECT_TICKING}");
    }

    #[test]
    fn clearing_hands_the_line_to_what_is_waiting() {
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.queue_flash("first".into());
        bar.queue_flash("second".into());

        bar.clear_flash();
        assert_eq!(bar.flash_text(), Some("second"), "{EXPECT_EVERY_MESSAGE}");

        bar.clear_flash();
        assert_eq!(bar.flash_text(), None, "{EXPECT_DRAINS}");
        assert_eq!(bar.cadence(&STILL), Cadence::IDLE, "{EXPECT_IDLE}");
    }

    /// The watcher fires for any write near `.git/HEAD`, most of which leave
    /// the branch alone, so repainting on each one means a repaint per commit,
    /// stash and index refresh while a build touches the repo. Either way the
    /// poll has to leave the bounded channel empty, or the watcher's
    /// `try_send` drops the next real switch.
    #[test_case(false => Dirty::NO  ; "unchanged_branch")]
    #[test_case(true  => Dirty::YES ; "switched_branch")]
    fn poll_branch_update_reports_only_real_changes(stale: bool) -> Dirty {
        let label = cwd_branch_label();
        let (tx, rx) = sync_channel(1);
        let mut bar = StatusBar::new(FLASH_TTL);
        bar.cwd_branch = if stale {
            STALE_BRANCH.into()
        } else {
            label.clone()
        };
        bar.branch_update_rx = Some(rx);
        tx.send(()).unwrap();

        let dirty = bar.poll_branch_update();
        assert_eq!(bar.cwd_branch, label);
        assert!(
            tx.try_send(()).is_ok(),
            "a full channel makes the watcher drop the next switch"
        );
        dirty
    }

    /// A key rotation and a shrunk output budget both retry with no delay, so
    /// their banner has nothing to count down and must not freeze on "in 0s".
    #[test_case(Duration::ZERO => false ; "an_instant_retry_has_no_countdown")]
    #[test_case(RETRY_DELAY    => true  ; "a_delayed_retry_counts_down")]
    fn the_retry_banner_counts_down_only_when_there_is_a_wait(delay: Duration) -> bool {
        let retry = RetryInfo {
            attempt: RETRY_ATTEMPT,
            message: RETRY_MESSAGE.into(),
            deadline: Instant::now() + delay,
        };
        let mut ctx = context(&Status::Streaming, None, false, false);
        ctx.motion.retry = Some(&retry);

        let text = draw(&ctx);
        assert!(text.contains(RETRY_MESSAGE), "{text}");
        assert!(
            text.contains(&format!("(#{RETRY_ATTEMPT})")),
            "the attempt number survives either way: {text}"
        );
        text.contains(COUNTDOWN)
    }

    #[test_case(false, false ; "still")]
    #[test_case(true,  false ; "working")]
    #[test_case(false, true  ; "restoring")]
    fn a_spinner_is_drawn_exactly_while_the_bar_claims_frames(working: bool, restoring: bool) {
        let bar = StatusBar::new(FLASH_TTL);
        let still = context(&Status::Idle, None, false, false);
        let mut ctx = context(&Status::Idle, None, false, false);
        ctx.motion = Motion {
            working,
            restoring,
            retry: None,
        };
        let drawn = draw_bar(&bar, &ctx) != draw_bar(&bar, &still);
        let ticking = bar.cadence(&ctx.motion) == Cadence::SPINNER;
        let moving = working || restoring;
        assert_eq!((drawn, ticking), (moving, moving));
    }

    #[test]
    fn clear_flash_removes_flash() {
        let mut bar = StatusBar::new(Duration::from_secs(999));
        bar.flash("Copied".into());
        bar.clear_flash();
        assert!(bar.flash.is_none());
    }
}
