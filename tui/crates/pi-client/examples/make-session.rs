//! Writes a session file this client can `--resume`, for the long-transcript acceptance run.
//!
//! It exists so the 4 000-message measurement is built by the *real* writer — `SessionClaim` +
//! `SessionDocument` through `claim.persist`, the same pair a tab's checkpoint uses — rather than by
//! hand-writing JSON that the reader might accept and the writer never produce.
//!
//! Usage: `cargo run -p pi-client --example make-session -- <state-dir> <messages> [cwd] [first-prompt]
//!        [title]`
//!
//! `first-prompt` replaces the first message (message 0), which is what a session is named from. With no
//! `title`, nothing is named: the file keeps storage's default, which is the state every session on disk
//! was in before the first prompt named one — the fixture the picker fix is about.
//!
//! Prints the session file's path on stdout, which is what `--resume` wants.

use std::path::PathBuf;

use pi_client::AppSession;
use pi_providers::{ContentBlock, Message};
use pi_storage::StateDir;
use pi_storage::sessions::{SESSIONS_DIR, SessionClaim, jsonl_path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let state = args
        .next()
        .ok_or("usage: make-session <state-dir> <messages> [cwd]")?;
    let count: usize = args.next().ok_or("missing message count")?.parse()?;
    let cwd = args.next().unwrap_or_else(|| "/workspace/pi".to_string());
    let first_prompt = args.next();
    let title = args.next();

    let storage = StateDir::from_path(PathBuf::from(&state));
    storage.ensure_subdir(SESSIONS_DIR)?;

    let claim = SessionClaim::fresh(&storage);
    let mut session = AppSession::new("deepseek/deepseek-flash", &cwd);
    session.id = claim.id();
    // The tail marker is what the pty harness looks for: the transcript renders at its end, so a mark
    // in the last message is proof the whole thing was laid out.
    for index in 0..count {
        if index % 2 == 0 {
            let text = match (index, first_prompt.as_deref()) {
                (0, Some(prompt)) => prompt.to_string(),
                _ => format!("question {index:04}"),
            };
            session.push_message(Message::user(text));
        } else {
            let body = if index + 1 == count {
                format!("answer {index:04} TAILMARK-BOTTOM-OF-TRANSCRIPT")
            } else {
                format!(
                    "answer {index:04}: a line of prose so the row is not one word wide, with enough \
                     text to wrap once in a 120-column window and make the cell count real"
                )
            };
            session.push_message(Message::assistant(vec![ContentBlock::Text { text: body }]));
        }
    }
    if let Some(title) = title {
        session.set_title(title);
    }

    claim.persist(&session)?;
    println!("{}", jsonl_path(&storage.path().join(SESSIONS_DIR), session.id).display());
    Ok(())
}
