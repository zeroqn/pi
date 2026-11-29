//! The model and thinking the next start opens on, kept as small files in the
//! state dir rather than inside a session: they are a property of the person,
//! not of the conversation, and `/new` must inherit them.
//!
//! Each is a plain file a human can edit and a stale value simply fails to
//! parse, which is the point: a hand-edited `thinking` must never be able to
//! wedge a start.

use std::collections::BTreeSet;
use std::fs;
use std::iter;

use serde::{Deserialize, Serialize};

use crate::sessions::StoredThinking;
use crate::{StateDir, atomic_write};

const MODEL_FILE: &str = "model";
const RECENT_FILE: &str = "recent-models";
const THINKING_FILE: &str = "thinking";
const EXPANDED_FILE: &str = "expanded-providers";
const MAX_RECENTS: usize = 6;

pub fn persist_model(dir: &StateDir, spec: &str) {
    let _ = atomic_write(&dir.path().join(MODEL_FILE), spec.as_bytes());
}

pub fn read_model(dir: &StateDir) -> Option<String> {
    let raw = fs::read_to_string(dir.path().join(MODEL_FILE)).ok()?;
    let spec = raw.trim();
    (!spec.is_empty()).then(|| spec.to_owned())
}

/// Written in the `/thinking` spelling so the file reads like the command that
/// produced it.
pub fn persist_thinking(dir: &StateDir, thinking: StoredThinking) {
    let _ = atomic_write(
        &dir.path().join(THINKING_FILE),
        thinking.to_string().as_bytes(),
    );
}

/// No client site reads this yet — the tab restores its thinking from the
/// session — but the file exists and a reader is what makes it a setting rather
/// than a write-only note.
pub fn read_thinking(dir: &StateDir) -> Option<StoredThinking> {
    let raw = fs::read_to_string(dir.path().join(THINKING_FILE)).ok()?;
    StoredThinking::parse_setting(&raw).ok()
}

/// Providers the model picker lists unfolded, by slug, since it folds the rest.
/// Kept as a sorted set, so unfolding and folding the same provider leaves the
/// file as it was.
pub fn read_expanded_providers(dir: &StateDir) -> BTreeSet<String> {
    fs::read_to_string(dir.path().join(EXPANDED_FILE))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn persist_expanded_providers(dir: &StateDir, slugs: &BTreeSet<String>) {
    if let Ok(json) = serde_json::to_vec_pretty(slugs) {
        let _ = atomic_write(&dir.path().join(EXPANDED_FILE), &json);
    }
}

#[derive(Serialize, Deserialize, Default)]
struct RecentList(Vec<String>);

/// Merges onto the list on disk, so a pick made by another client since this one
/// read it survives.
pub fn push_recent(dir: &StateDir, spec: &str) {
    write_recents(dir, &with_recent(&read_recents(dir), spec));
}

pub fn with_recent(recents: &[String], spec: &str) -> Vec<String> {
    iter::once(spec)
        .chain(recents.iter().map(String::as_str).filter(|s| *s != spec))
        .take(MAX_RECENTS)
        .map(str::to_owned)
        .collect()
}

/// Newest first, so a list written by a launch that predates a migration does
/// not bury the history it replaced.
pub fn merge_recents(new: &[String], old: &[String]) -> Vec<String> {
    let mut merged = new.to_vec();
    for spec in old {
        if !merged.contains(spec) {
            merged.push(spec.clone());
        }
    }
    merged.truncate(MAX_RECENTS);
    merged
}

pub fn read_recents(dir: &StateDir) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(dir.path().join(RECENT_FILE)) else {
        return Vec::new();
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<RecentList>(trimmed) {
        Ok(list) => list.0,
        Err(_) => Vec::new(),
    }
}

fn write_recents(dir: &StateDir, recents: &[String]) {
    let Ok(json) = serde_json::to_vec_pretty(&RecentList(recents.to_vec())) else {
        return;
    };
    let _ = atomic_write(&dir.path().join(RECENT_FILE), &json);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::Effort;
    use std::path::PathBuf;

    const OLD_SPEC: &str = "anthropic/claude-sonnet-4";
    const NEW_SPEC: &str = "openai/gpt-5.4-nano";

    fn state_dir() -> (PathBuf, StateDir) {
        let path = std::env::temp_dir().join(format!(
            "pi-storage-model-{}-{}",
            std::process::id(),
            crate::random_token()
        ));
        fs::create_dir_all(&path).unwrap();
        let dir = StateDir::from_path(path.clone());
        (path, dir)
    }

    #[test]
    fn the_model_round_trips_and_blank_reads_as_none() {
        let (path, dir) = state_dir();
        assert!(read_model(&dir).is_none());
        persist_model(&dir, OLD_SPEC);
        assert_eq!(read_model(&dir).as_deref(), Some(OLD_SPEC));
        fs::write(path.join(MODEL_FILE), "  \n").unwrap();
        assert!(read_model(&dir).is_none());
    }

    #[test]
    fn thinking_round_trips_as_its_setting_string() {
        let (path, dir) = state_dir();
        for thinking in [
            StoredThinking::Off,
            StoredThinking::Adaptive,
            StoredThinking::Effort {
                level: Effort::High,
            },
            StoredThinking::Budget { tokens: 8192 },
        ] {
            persist_thinking(&dir, thinking);
            assert_eq!(read_thinking(&dir), Some(thinking));
        }
        fs::write(path.join(THINKING_FILE), "turbo").unwrap();
        assert!(read_thinking(&dir).is_none());
    }

    #[test]
    fn push_recent_merges_onto_the_list_on_disk() {
        let (_path, dir) = state_dir();
        push_recent(&dir, OLD_SPEC);
        push_recent(&dir, NEW_SPEC);
        assert_eq!(read_recents(&dir), [NEW_SPEC, OLD_SPEC]);
    }

    #[test]
    fn with_recent_puts_the_pick_first_and_drops_the_oldest() {
        let full: Vec<String> = (0..MAX_RECENTS).map(|i| format!("p/model-{i}")).collect();
        assert_eq!(with_recent(&[], NEW_SPEC), [NEW_SPEC]);
        assert_eq!(
            with_recent(&[OLD_SPEC.to_owned()], NEW_SPEC),
            [NEW_SPEC, OLD_SPEC]
        );
        let recents = with_recent(&full, NEW_SPEC);
        assert_eq!(recents.len(), MAX_RECENTS);
        assert_eq!(recents[0], NEW_SPEC);
    }

    #[test]
    fn expanded_providers_round_trip_as_a_sorted_set() {
        let (_path, dir) = state_dir();
        assert!(read_expanded_providers(&dir).is_empty());
        let slugs = BTreeSet::from(["openai".to_owned(), "anthropic".to_owned()]);
        persist_expanded_providers(&dir, &slugs);
        assert_eq!(read_expanded_providers(&dir), slugs);
    }
}
