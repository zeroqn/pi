//! pi's own session store, read-only: the list `pi -r` draws.
//!
//! A `pi` process writes one file per session under
//! `<agent dir>/sessions/--<cwd>--/<timestamp>_<uuid>.jsonl`, and the RPC has no
//! command that lists them (`switch_session` takes a path). The picker wants the
//! same rows pi's own selector shows, so this module reads that directory with
//! pi's header shape: `cwd` from the header line, the name from the newest
//! `session_info` entry, and the first user message when nothing has named the
//! session yet.
//!
//! It reads and never writes. The conversation in one of these files belongs to
//! pi, and the tab that opens one asks the host for it; what the picker needs is
//! only enough to draw a row, so two bounded windows per file are read — the head
//! for the header, the first prompt and the name a session is given early, the
//! tail for a rename — and never the whole transcript. The one exception is
//! [`scanned`], the whole-file read that answers a row's message count and the
//! text a search reaches into; the picker runs it off the UI thread, after the
//! rows are already drawn.
//!
//! One thing this deliberately does not do: it reads the default layout only (a
//! `--session-dir` or `PI_CODING_AGENT_SESSION_DIR` override is not consulted). The
//! directory of one project is [`scan`]; every project's, which is what `pi -r`
//! draws after Tab, is [`scan_all`].

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::StorageError;
use crate::paths::home;
use crate::sessions::title_from;

/// How much of a file's head is read: the header, the first prompt and the name a
/// session is given early on.
///
/// Deeper than a client log needs, because pi writes its system prompt and its
/// extensions' entries before the first user message: measured 2026-11-30 over
/// the 327 sessions of one directory, that message sits at 52 KiB median and
/// 85 KiB at the tail of the distribution, so a 64 KiB window lost one row in
/// five to "(untitled)".
const HEAD_BYTES: u64 = 256 * 1024;
/// How much of its tail is read for a name: `set_session_name` appends an entry,
/// so a rename lands at the end of a session that may be megabytes long.
const TAIL_BYTES: u64 = 64 * 1024;

/// One session as pi's store holds it: enough to draw a picker row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PiSession {
    /// The file `switch_session{sessionPath}` opens.
    pub path: PathBuf,
    /// The directory the session was started in, from its header.
    pub cwd: String,
    /// The name a `session_info` entry set, else the first prompt, else storage's
    /// default — the same three the client's own rows draw.
    pub title: String,
    /// Epoch seconds, from the file's modification time. pi derives its own
    /// `modified` from the last entry; the file's mtime is the same fact without
    /// reading the file.
    pub updated_at: u64,
    /// The file this session was forked from, from the header's `parentSession`:
    /// what the picker's threaded view nests a row under. A parent in another
    /// project's directory is not a row of this list, and the row reads as a root.
    pub parent: Option<PathBuf>,
    /// Whether a `session_info` entry gave this session its name, rather than its
    /// first prompt standing in for one: the picker's `Name: Named` filter.
    pub named: bool,
}

/// pi's agent directory: `$PI_CODING_AGENT_DIR`, else `~/.pi/agent`.
pub fn agent_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PI_CODING_AGENT_DIR") {
        let dir = PathBuf::from(dir);
        if dir.is_absolute() {
            return Some(dir);
        }
        return std::env::current_dir().ok().map(|cwd| cwd.join(dir));
    }
    home().map(|home| home.join(".pi").join("agent"))
}

/// pi's sessions root: every project's directory lives under it. `None` when there is no agent
/// directory to name, which is the same case that leaves this client without a store.
pub fn sessions_root() -> Option<PathBuf> {
    Some(agent_dir()?.join("sessions"))
}

/// The directory pi keeps {cwd}'s sessions in, whether or not it exists yet.
pub fn session_dir_for(cwd: &Path) -> Option<PathBuf> {
    Some(agent_dir()?.join("sessions").join(dir_name_for(cwd)))
}

/// pi's name for a working directory's session directory: `--workspace-pi--`.
///
/// The rule is pi's own (`session-manager.ts`): drop the leading separator, turn
/// every `/`, `\` and `:` into `-`, and wrap the result in double dashes.
pub fn dir_name_for(cwd: &Path) -> String {
    let text = cwd.to_string_lossy();
    let trimmed = text
        .strip_prefix('/')
        .or_else(|| text.strip_prefix('\\'))
        .unwrap_or(&text);
    let mut name = String::with_capacity(trimmed.len() + 4);
    name.push_str("--");
    name.extend(trimmed.chars().map(|ch| match ch {
        '/' | '\\' | ':' => '-',
        other => other,
    }));
    name.push_str("--");
    name
}

/// Every session file in `dir`, newest first. A directory that is not there is
/// an empty list, not an error: a machine that never ran `pi` in this directory
/// has nothing to offer.
pub fn scan(dir: &Path) -> Result<Vec<PiSession>, StorageError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(StorageError::Io(error)),
    };
    let mut sessions: Vec<PiSession> = entries
        .flatten()
        .filter(|entry| is_session_file(&entry.path()))
        .filter_map(|entry| summary_of(&entry.path()))
        .collect();
    sessions.sort_unstable_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.path.cmp(&a.path))
    });
    Ok(sessions)
}

/// Every project directory under `root`, the sessions root, in name order. A
/// root that is not there is an empty list, like a single project's directory.
///
/// pi names a directory after the working directory it holds sessions for
/// (`--workspace-pi--`), so these are every folder a `pi` process has run in.
pub fn project_dirs(root: &Path) -> Vec<PathBuf> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.path())
        .collect();
    dirs.sort_unstable();
    dirs
}

/// Every session in every project's directory, newest first: the list `pi -r`
/// draws once Tab has been pressed.
///
/// One project's directory that cannot be read is skipped rather than failing the
/// list: a store with one unreadable folder still has every other folder to offer.
pub fn scan_all(root: &Path) -> Result<Vec<PiSession>, StorageError> {
    let mut sessions = Vec::new();
    for dir in project_dirs(root) {
        if let Ok(rows) = scan(&dir) {
            sessions.extend(rows);
        }
    }
    sessions.sort_unstable_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.path.cmp(&a.path))
    });
    Ok(sessions)
}

/// Removes one of pi's session files, the way `pi -r` does: `trash` when the tool is installed, so a
/// deleted conversation can still be recovered, and an unlink when it is not.
///
/// `trash` is another program, and its exit status is the only answer it gives; a run that fails for
/// its own reasons (no display, an unwritable trash directory) falls back to the unlink rather than
/// leaving the file behind, which is what pi's own `deleteSessionFile` does.
pub fn delete(path: &Path) -> Result<(), StorageError> {
    if std::process::Command::new("trash")
        .arg(path)
        .output()
        .is_ok_and(|output| output.status.success() || !path.exists())
    {
        return Ok(());
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(StorageError::NotFound(path.display().to_string()))
        }
        Err(error) => Err(StorageError::Io(error)),
    }
}

/// What a whole-file read adds to a row: how many messages the session holds, and
/// the text a search reaches into.
///
/// pi's own selector reads every session file in full for exactly these two facts
/// (`buildSessionInfo`), which is why `pi -r` streams a progress line while it
/// fills. This client draws its rows first and calls this off the UI thread.
pub fn scanned(path: &Path) -> Option<crate::sessions::Scanned> {
    let file = File::open(path).ok()?;
    let mut scanned = crate::sessions::Scanned::default();
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if record.get("type").and_then(Value::as_str) != Some("message") {
            continue;
        }
        scanned.messages += 1;
        let Some(message) = record.get("message") else {
            continue;
        };
        if !is_conversation_role(message) {
            continue;
        }
        if let Some(text) = message
            .get("content")
            .and_then(crate::sessions::text_of_blocks)
        {
            scanned.append(&text);
        }
    }
    Some(scanned)
}

/// Whether this message is one a person or the model typed: the two roles a search
/// reads. A tool result and the system prompt are neither, and pi's own selector
/// skips them the same way.
fn is_conversation_role(message: &Value) -> bool {
    matches!(
        message.get("role").and_then(Value::as_str),
        Some("user" | "assistant")
    )
}

/// pi's own files only: `<timestamp>_<uuid>.jsonl`. A session's extensions park
/// siblings beside it whose names also end in `.jsonl`
/// (`<file>.jsonl.rlm-journal.jsonl`), so a name that carries another suffix is
/// not a session. pi's timestamps spell `:` and `.` as `-`, so a real name holds
/// exactly one dot.
fn is_session_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some(stem) = name.strip_suffix(".jsonl") else {
        return false;
    };
    !stem.is_empty() && !stem.contains('.')
}

fn summary_of(path: &Path) -> Option<PiSession> {
    let updated_at = fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let head = head_of(path)?;
    // A rename appends, so a name found in the tail is newer than one in the head; a session named early
    // and then never again keeps the name its head carries.
    let name = last_name(path).or(head.name);
    let title = title_from(name.as_deref().or(head.first_prompt.as_deref()));
    Some(PiSession {
        path: path.to_path_buf(),
        cwd: head.cwd,
        title,
        updated_at,
        parent: head.parent,
        named: name.is_some(),
    })
}

/// What the head of a file says: the header's `cwd`, the first user message, and
/// the newest name in it.
///
/// pi's entries are `{"type":…,"id":…,"parentId":…,"timestamp":…}` plus their own
/// fields; a message entry carries the agent's own message object, whose content
/// is a string or a list of blocks.
struct Head {
    cwd: String,
    /// The header's `parentSession`: the file this session was forked from.
    parent: Option<PathBuf>,
    first_prompt: Option<String>,
    name: Option<String>,
}

fn head_of(path: &Path) -> Option<Head> {
    let reader = BufReader::new(File::open(path).ok()?.take(HEAD_BYTES));
    let mut head = Head {
        cwd: String::new(),
        parent: None,
        first_prompt: None,
        name: None,
    };
    for line in reader.lines() {
        let Ok(line) = line else { return Some(head) };
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match record.get("type").and_then(Value::as_str) {
            Some("session") => {
                head.cwd = record
                    .get("cwd")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                head.parent = record
                    .get("parentSession")
                    .and_then(Value::as_str)
                    .map(PathBuf::from);
            }
            Some("message") if head.first_prompt.is_none() => {
                let message = record.get("message");
                if message.and_then(|m| m.get("role")).and_then(Value::as_str) != Some("user") {
                    continue;
                }
                head.first_prompt = message
                    .and_then(|m| m.get("content"))
                    .and_then(text_of_content);
            }
            // The window can hold several, and pi overwrites by appending: the last one in it wins.
            Some("session_info") => {
                head.name = record
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_string);
            }
            _ => {}
        }
    }
    Some(head)
}

/// The newest `session_info` name, from the tail of the file: a rename appends an
/// entry, so the name a session goes by is the last one written.
fn last_name(path: &Path) -> Option<String> {
    let size = fs::metadata(path).ok()?.len();
    let mut file = File::open(path).ok()?;
    let skip = size > TAIL_BYTES;
    if skip {
        file.seek(SeekFrom::Start(size - TAIL_BYTES)).ok()?;
    }
    let mut text = String::new();
    file.take(TAIL_BYTES).read_to_string(&mut text).ok()?;
    let mut name = None;
    // A window that started mid-file starts mid-line, and that fragment is not a
    // record: parsing it would either fail (harmless) or match something partial.
    for line in text.lines().skip(usize::from(skip)) {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if record.get("type").and_then(Value::as_str) != Some("session_info") {
            continue;
        }
        name = record
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string);
    }
    name
}

/// A message's content as one line of text: the string form, or the first text
/// block of the list form (an image-only prompt names nothing).
fn text_of_content(content: &Value) -> Option<String> {
    match content {
        Value::String(text) => Some(text.clone()),
        Value::Array(blocks) => blocks
            .iter()
            .find_map(|block| block.get("text").and_then(Value::as_str).map(str::to_string)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pi-pi-sessions-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The two encodings pi's own directories show on this machine.
    #[test]
    fn a_directory_is_encoded_the_way_pi_encodes_it() {
        assert_eq!(dir_name_for(Path::new("/workspace/pi")), "--workspace-pi--");
        assert_eq!(
            dir_name_for(Path::new("/workspace/pi/.scratch")),
            "--workspace-pi-.scratch--"
        );
        assert_eq!(dir_name_for(Path::new("/tmp")), "--tmp--");
        assert_eq!(dir_name_for(Path::new("/")), "----");
    }

    #[test]
    fn a_row_is_pi_s_header_prompt_and_a_name_when_one_was_set() {
        let dir = temp_dir();
        let named = dir.join("2026-11-29T13-55-02-248Z_01a22796-77e8-71bf-93fb-7279a7f8a00a.jsonl");
        let lines = [
            r#"{"type":"session","version":3,"id":"01a22796","timestamp":"2026-11-29T13:55:02.248Z","cwd":"/workspace/pi"}"#,
            r#"{"type":"message","id":"a1","parentId":null,"timestamp":"2026-11-29T13:55:09.000Z","message":{"role":"user","content":[{"type":"text","text":"wire the picker rows"}],"timestamp":1}}"#,
            r#"{"type":"message","id":"a2","parentId":"a1","timestamp":"2026-11-29T13:55:20.000Z","message":{"role":"assistant","content":[]}}"#,
            r#"{"type":"session_info","id":"b1","parentId":"a2","timestamp":"2026-11-29T13:56:00.000Z","name":"the merged picker"}"#,
        ]
        .join("\n");
        fs::write(&named, lines).unwrap();
        // An extension's journal ends in `.jsonl` too and is not a session.
        fs::write(format!("{}.rlm-journal.jsonl", named.display()), "{}\n").unwrap();

        let rows = scan(&dir).unwrap();
        assert_eq!(rows.len(), 1, "the journal is not a session");
        assert_eq!(rows[0].cwd, "/workspace/pi");
        // The last name written wins over the prompt.
        assert_eq!(rows[0].title, "the merged picker");
        assert_eq!(rows[0].path, named);

        // A session nothing named is drawn from its first prompt.
        let unnamed = dir.join("2026-11-30T08-10-39-350Z_01a22b81-8976-709b-af2d-b4dbac3b3ca4.jsonl");
        fs::write(
            &unnamed,
            [
                r#"{"type":"session","version":3,"id":"01a22b81","timestamp":"2026-11-30T08:10:39.350Z","cwd":"/workspace/pi"}"#,
                r#"{"type":"message","id":"a1","parentId":null,"timestamp":"2026-11-30T08:10:44.000Z","message":{"role":"user","content":"show me what an extension can put on screen","timestamp":1}}"#,
            ]
            .join("\n"),
        )
        .unwrap();
        let rows = scan(&dir).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "show me what an extension can put on screen");

        // pi writes its system prompt and its extensions' entries before the first user message, so a
        // name and a prompt can both sit past a shallow window. One filler line stands in for them.
        let deep = dir.join("2026-11-30T08-12-43-060Z_01a22b83-6cb3-743e-99ff-752cfff18467.jsonl");
        let filler = "x".repeat(200 * 1024);
        fs::write(
            &deep,
            [
                r#"{"type":"session","version":3,"id":"01a22b83","timestamp":"2026-11-30T08:12:43.060Z","cwd":"/workspace/pi"}"#,
                &format!(r#"{{"type":"message","id":"s1","parentId":null,"timestamp":"2026-11-30T08:12:44.000Z","message":{{"role":"system","content":"{filler}"}}}}"#),
                r#"{"type":"session_info","id":"b2","parentId":"s1","timestamp":"2026-11-30T08:13:57.000Z","name":"`rpi -r` does not show pi's rows"}"#,
                r#"{"type":"message","id":"u1","parentId":"b2","timestamp":"2026-11-30T08:14:00.000Z","message":{"role":"user","content":"why"}}"#,
            ]
            .join("
"),
        )
        .unwrap();
        let rows = scan(&dir).unwrap();
        let deep_row = rows.iter().find(|row| row.path == deep).expect("the deep session");
        assert_eq!(deep_row.title, "`rpi -r` does not show pi's rows");

        // A directory that is not there is an empty list rather than an error.
        assert!(scan(&dir.join("nowhere")).unwrap().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_project_directory_is_one_list_and_a_fork_names_its_parent() {
        let root = temp_dir();
        let one = root.join("--one--");
        let two = root.join("--two--");
        fs::create_dir_all(&one).unwrap();
        fs::create_dir_all(&two).unwrap();
        let parent = one.join("2026-12-01T10-00-00-000Z_01a30000-0000-7000-8000-000000000001.jsonl");
        let child = two.join("2026-12-02T10-00-00-000Z_01a30000-0000-7000-8000-000000000002.jsonl");
        fs::write(
            &parent,
            r#"{"type":"session","version":3,"id":"01a30000","timestamp":"2026-12-01T10:00:00.000Z","cwd":"/one"}
{"type":"message","id":"u1","parentId":null,"timestamp":"2026-12-01T10:00:01.000Z","message":{"role":"user","content":"the parent session"}}
"#,
        )
        .unwrap();
        fs::write(
            &child,
            format!(
                r#"{{"type":"session","version":3,"id":"01a30000","timestamp":"2026-12-02T10:00:00.000Z","cwd":"/two","parentSession":"{}"}}
{{"type":"message","id":"u1","parentId":null,"timestamp":"2026-12-02T10:00:01.000Z","message":{{"role":"user","content":"the fork"}}}}
"#,
                parent.display()
            ),
        )
        .unwrap();

        let rows = scan_all(&root).unwrap();
        assert_eq!(rows.len(), 2, "both projects are in the list");
        let fork = rows.iter().find(|row| row.path == child).expect("the fork");
        assert_eq!(fork.cwd, "/two");
        assert_eq!(
            fork.parent.as_deref(),
            Some(parent.as_path()),
            "a forked session names the file it came from"
        );
        let root_row = rows.iter().find(|row| row.path == parent).expect("the parent");
        assert_eq!(root_row.parent, None, "a session that was not forked has no parent");

        // A root that is not there is an empty list, like one project's directory.
        assert!(scan_all(&root.join("nowhere")).unwrap().is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_whole_read_counts_every_message_and_keeps_the_conversation_text() {
        let dir = temp_dir();
        let path = dir.join("2026-12-03T10-00-00-000Z_01a30000-0000-7000-8000-000000000003.jsonl");
        fs::write(
            &path,
            [
                r#"{"type":"session","version":3,"id":"01a30000","timestamp":"2026-12-03T10:00:00.000Z","cwd":"/workspace/pi"}"#,
                r#"{"type":"message","id":"s1","parentId":null,"timestamp":"2026-12-03T10:00:01.000Z","message":{"role":"system","content":"you are a helpful assistant"}}"#,
                r#"{"type":"message","id":"u1","parentId":"s1","timestamp":"2026-12-03T10:00:02.000Z","message":{"role":"user","content":[{"type":"text","text":"Hello   World again"}]}}"#,
                r#"{"type":"message","id":"a1","parentId":"u1","timestamp":"2026-12-03T10:00:03.000Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"secret"},{"type":"text","text":"Answer: YES"}]}}"#,
                r#"{"type":"message","id":"t1","parentId":"a1","timestamp":"2026-12-03T10:00:04.000Z","message":{"role":"toolResult","content":[{"type":"text","text":"tool output"}]}}"#,
            ]
            .join("\n"),
        )
        .unwrap();

        let read = scanned(&path).expect("a file that reads");
        assert_eq!(read.messages, 4, "every message record is counted, tool results too");
        assert_eq!(
            read.text, "hello world again answer: yes",
            "the conversation is lowercased and its whitespace collapsed; the system prompt and the tool \
             result are not searchable text"
        );

        // The cap is what bounds a store holding one very long session.
        let mut capped = crate::sessions::Scanned::default();
        let long = "word ".repeat(crate::sessions::TEXT_CAP / 2);
        capped.append(&long);
        assert!(capped.text.len() <= crate::sessions::TEXT_CAP);
        assert!(capped.text.starts_with("word word"));

        assert!(scanned(&dir.join("nowhere.jsonl")).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
