//! Folder trust: what a working folder may load before pi has asked about it.
//!
//! pi requires a trust decision when a folder ships any of the resources in [`GatedFile`], and it takes
//! that decision *at startup*, in its own process: from `--approve`/`--no-approve`, from an extension
//! handling the `project_trust` event, from the saved decision in `~/.pi/agent/trust.json` (nearest
//! directory wins), or from the `defaultProjectTrust` setting. RPC mode cannot draw the prompt — it
//! answers `undefined` for every question — so a client that spawns pi is the only place a user can be
//! asked, and its two levers are the argv flags and that file.
//!
//! So this module is the *vocabulary* of that decision and not the decision itself: which files pose the
//! question, which folder an answer is about, what the question says, the three answers and the derived
//! state the UI reads. Writing the answer to `~/.pi/agent/trust.json` and reading it back is a document
//! over the state directory, not a type definition, and it is deliberately absent here.

use std::path::{Path, PathBuf};

use pi_storage::trusted_folders::CanonicalFolder;

/// An answer given without knowing what the question covers is not consent, and the card is too small
/// to explain the whole gate, so the body ends with a pointer.
pub const TRUST_DOCS: &str = "Learn more: https://pi.dev/docs/latest/security#project-trust";

const AGENTS_SKILLS: &str = ".agents/skills";
/// pi's own sentence for what a grant does, kept verbatim so the client and pi's built-in prompt cannot
/// describe the same decision differently.
const SHARED_FILE_POWERS: &str =
    "which lets pi load them, install missing project packages, and run project extensions";
const NO_SHARED_FILES_YET: &str =
    "This project ships no protected resources yet, but any added later would ask again.";
const ADDED_SINCE_TRUSTED: &str = "since you trusted it";

/// A resource only a trusted folder may hand to pi, in the order pi looks for them.
///
/// A bare `.pi` directory is not one: an empty folder of dotfiles grants nothing, and asking about it
/// would be a question with no honest answer. `.agents/skills` is here although it is not under `.pi`,
/// because pi gates it by the same rule — and it is found by walking up from the working directory,
/// which is why [`gated_files`] treats it differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatedFile {
    Settings,
    Mcp,
    Extensions,
    Skills,
    Prompts,
    Themes,
    SystemPrompt,
    AppendSystemPrompt,
    ProjectSkills,
}

impl GatedFile {
    /// Hand-written because the list is also the display order and the order the question names them
    /// in; a new kind belongs here and in [`Self::path`] at the same time.
    pub const ALL: &'static [GatedFile] = &[
        GatedFile::Settings,
        GatedFile::Mcp,
        GatedFile::Extensions,
        GatedFile::Skills,
        GatedFile::Prompts,
        GatedFile::Themes,
        GatedFile::SystemPrompt,
        GatedFile::AppendSystemPrompt,
        GatedFile::ProjectSkills,
    ];

    /// The path relative to the project root. One spelling on purpose: it is what the question shows,
    /// what the log line says, and what a user checks by hand afterwards.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Settings => ".pi/settings.json",
            Self::Mcp => ".pi/mcp.json",
            Self::Extensions => ".pi/extensions",
            Self::Skills => ".pi/skills",
            Self::Prompts => ".pi/prompts",
            Self::Themes => ".pi/themes",
            Self::SystemPrompt => ".pi/SYSTEM.md",
            Self::AppendSystemPrompt => ".pi/APPEND_SYSTEM.md",
            Self::ProjectSkills => AGENTS_SKILLS,
        }
    }

    /// Whether this resource is present for `cwd`, by pi's own rule for each kind.
    fn present(self, cwd: &Path) -> bool {
        match self {
            Self::ProjectSkills => project_skills_dir(cwd).is_some(),
            _ => cwd.join(self.path()).exists(),
        }
    }
}

impl std::fmt::Display for GatedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.path())
    }
}

/// Which protected resources a working folder ships right now. This is the set an answer is recorded
/// against, so the card and any saved decision agree on what a yes covers.
pub fn gated_files(cwd: &Path) -> Vec<GatedFile> {
    GatedFile::ALL
        .iter()
        .copied()
        .filter(|file| file.present(cwd))
        .collect()
}

/// The nearest `.agents/skills` above `cwd`, stopping before the user's own — which pi does not treat as
/// a project resource, because it is where global skills live.
fn project_skills_dir(cwd: &Path) -> Option<PathBuf> {
    let own = home().map(|home| home.join(AGENTS_SKILLS));
    cwd.ancestors()
        .map(|dir| dir.join(AGENTS_SKILLS))
        .find(|skills| Some(skills) != own.as_ref() && skills.exists())
}

fn home() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.map(PathBuf::from).map(|home| canonical(&home))
}

/// Canonical where the path exists, and the path itself where it does not: a folder the user is about to
/// create still has to answer, and pi's trust store is keyed by canonical paths.
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The folder a trust answer is recorded against: the checkout that holds the working directory.
///
/// pi looks for a saved decision in the working directory *and every directory above it*, taking the
/// closest one, so a decision recorded here covers the whole checkout while one recorded in an
/// arbitrary subdirectory would cover that subdirectory alone. Recording at the checkout is the smallest
/// answer that covers the repository, and the one a user means by "trust this project".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    config_root: PathBuf,
}

impl ProjectConfig {
    pub fn discover(cwd: &Path) -> Self {
        Self {
            config_root: project_root(cwd),
        }
    }

    pub fn config_root(&self) -> &Path {
        &self.config_root
    }
}

/// The checkout that holds `cwd`: the nearest ancestor with a `.git`, and `cwd` itself when there is
/// none. A directory that no longer exists — a remembered session's folder — resolves to itself, which
/// grants nothing until somebody recreates exactly the directory that had the history.
///
/// The walk stops below the home directory. A dotfiles repository at `$HOME` is not a project, and
/// treating it as one would make every folder under home share a single trust answer and read the user's
/// own `~/.pi` as if a repository had shipped it.
pub fn project_root(cwd: &Path) -> PathBuf {
    let cwd = canonical(cwd);
    let home = home();
    cwd.ancestors()
        .take_while(|path| Some(*path) != home.as_deref())
        .find(|path| std::fs::symlink_metadata(path.join(".git")).is_ok())
        .map_or_else(|| cwd.clone(), canonical)
}

/// The question a folder poses, and the only thing an answer is recorded against.
///
/// Passed whole rather than as loose arguments, so a recorded yes covers exactly the kinds of file the
/// user was shown — including the ones that appeared since they last said yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustQuestion {
    /// The one spelling of the folder, from the trust store's own name type, so two spellings of one
    /// directory can never be two different answers.
    pub folder: CanonicalFolder,
    /// The kinds present now.
    pub present: Vec<GatedFile>,
    /// Kinds gained since a previous yes; empty when there is no earlier answer.
    pub added: Vec<GatedFile>,
}

impl TrustQuestion {
    /// What a folder would be asked about right now, with no saved answer consulted.
    pub fn for_folder(folder: &CanonicalFolder) -> Self {
        Self {
            folder: folder.clone(),
            present: gated_files(folder.path()),
            added: Vec::new(),
        }
    }

    /// The files the question is really about: what the project added since it was trusted, or
    /// everything it ships when there is no answer yet.
    fn named(&self) -> &[GatedFile] {
        if self.added.is_empty() {
            &self.present
        } else {
            &self.added
        }
    }
}

/// The whole answer about a folder. Every derived fact reads off this, so "trusted" and "why" cannot
/// drift apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustState {
    /// Protected resources load: a recorded yes, a grandfathered folder, or `--approve`.
    Trusted,
    /// Nothing loads and no answer can be given: a folder or store this run could not read.
    Inert,
    /// Nothing protected and no answer recorded. Nothing was skipped, so it stays quiet — but a yes
    /// typed on purpose still counts, and is what covers the resources the folder adds later.
    Vacant(TrustQuestion),
    /// Protected resources present, no answer recorded. This is what the card asks.
    Unanswered(TrustQuestion),
    /// A recorded no, even if the folder ships nothing now. Indicator and `/trust`, no card.
    Declined(TrustQuestion),
}

impl TrustState {
    /// `Some` when something was skipped or refused, which is what the `[restricted]` indicator keys
    /// off. Not `!is_trusted()`, which is also true in every folder with no `.pi` at all.
    pub fn question(&self) -> Option<&TrustQuestion> {
        match self {
            Self::Unanswered(question) | Self::Declined(question) => Some(question),
            Self::Trusted | Self::Inert | Self::Vacant(_) => None,
        }
    }

    /// The question the card asks. A folder with nothing protected is never asked about, and a no is
    /// never asked again.
    pub fn unanswered(&self) -> Option<&TrustQuestion> {
        match self {
            Self::Unanswered(question) => Some(question),
            Self::Trusted | Self::Inert | Self::Vacant(_) | Self::Declined(_) => None,
        }
    }

    /// What a typed `/trust` says yes to. Typing the command is the consent, so it may overturn a no.
    pub fn grantable(&self) -> Option<&TrustQuestion> {
        match self {
            Self::Unanswered(question) | Self::Vacant(question) | Self::Declined(question) => {
                Some(question)
            }
            Self::Trusted | Self::Inert => None,
        }
    }
}

/// The three answers the card offers.
///
/// "Not now" is a no that records nothing: it holds for this run through the child's argv and no
/// longer, which is the only way to stay restricted without writing a decision down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustAnswer {
    Trust,
    NotNow,
    Never,
}

/// The body of the question, the same words everywhere it is asked, so what the user agreed to does not
/// depend on which entry point they came through.
pub fn trust_question_lines(question: &TrustQuestion) -> Vec<String> {
    let mut lines = vec![format!(
        "Pi can load shared project configuration from {}.",
        question.folder.path().display()
    )];
    lines.push(
        match name_list(question.named().iter().map(|file| file.path())) {
            Some(files) if question.added.is_empty() => {
                format!("This project ships {files}, {SHARED_FILE_POWERS}.")
            }
            Some(files) => {
                format!("This project added {files} {ADDED_SINCE_TRUSTED}, {SHARED_FILE_POWERS}.")
            }
            None => NO_SHARED_FILES_YET.to_owned(),
        },
    );
    lines.push(String::new());
    lines.push(TRUST_DOCS.to_owned());
    lines
}

/// `a, b and c`, and `None` for nothing at all.
fn name_list<'a>(files: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let names: Vec<&str> = files.into_iter().collect();
    match names.split_last()? {
        (last, []) => Some((*last).to_owned()),
        (last, rest) => Some(format!("{} and {last}", rest.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder a test owns, so nothing here reads the repository it runs in.
    fn folder(root: &Path) -> CanonicalFolder {
        CanonicalFolder::resolve(root).expect("the folder exists")
    }

    fn project(name: &str, files: &[&str]) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("pi-config-project-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
            std::fs::write(&path, "").expect("write");
        }
        std::fs::create_dir_all(&root).expect("mkdir");
        canonical(&root)
    }

    #[test]
    fn a_bare_dot_pi_possesses_nothing() {
        let root = project("bare", &[".pi/README"]);
        assert!(gated_files(&root).is_empty());
    }

    #[test]
    fn every_protected_kind_is_found_in_pi_s_order() {
        let root = project(
            "all",
            &[
                ".pi/APPEND_SYSTEM.md",
                ".pi/SYSTEM.md",
                ".pi/settings.json",
                ".pi/mcp.json",
                ".pi/extensions/x.ts",
                ".pi/skills/SKILL.md",
                ".pi/prompts/p.md",
                ".pi/themes/dracula.toml",
            ],
        );
        // `.agents/skills` is the ninth kind and is absent here, so it is absent from the answer too.
        assert_eq!(
            gated_files(&root),
            vec![
                GatedFile::Settings,
                GatedFile::Mcp,
                GatedFile::Extensions,
                GatedFile::Skills,
                GatedFile::Prompts,
                GatedFile::Themes,
                GatedFile::SystemPrompt,
                GatedFile::AppendSystemPrompt,
            ]
        );
    }

    #[test]
    fn a_listing_names_every_file_it_shows() {
        let root = project("lines", &[".pi/settings.json", ".pi/mcp.json"]);
        let lines = trust_question_lines(&TrustQuestion::for_folder(&folder(&root)));
        assert!(lines[0].contains(&*root.display().to_string()), "{lines:?}");
        assert!(
            lines[1].contains(".pi/settings.json and .pi/mcp.json"),
            "last two joined with `and`: {lines:?}"
        );
        assert_eq!(lines[2], "");
        assert_eq!(lines[3], TRUST_DOCS);
    }

    #[test]
    fn an_added_file_says_it_was_added() {
        let root = project("added", &[".pi/settings.json", ".pi/mcp.json"]);
        let mut question = TrustQuestion::for_folder(&folder(&root));
        question.added = vec![GatedFile::Mcp];
        let lines = trust_question_lines(&question);
        assert!(lines[1].contains("added .pi/mcp.json"), "{lines:?}");
        assert!(!lines[1].contains("settings.json"), "{lines:?}");
    }

    #[test]
    fn a_folder_with_nothing_protected_says_so() {
        let root = project("nothing", &[]);
        let lines = trust_question_lines(&TrustQuestion::for_folder(&folder(&root)));
        assert_eq!(lines[1], NO_SHARED_FILES_YET);
    }

    #[test]
    fn the_card_asks_only_an_unanswered_question() {
        let root = project("state", &[".pi/settings.json"]);
        let question = TrustQuestion::for_folder(&folder(&root));
        let states = [
            (TrustState::Unanswered(question.clone()), true),
            (TrustState::Vacant(question.clone()), false),
            (TrustState::Declined(question.clone()), false),
            (TrustState::Trusted, false),
            (TrustState::Inert, false),
        ];
        for (state, asked) in states {
            assert_eq!(state.unanswered().is_some(), asked, "{state:?}");
        }
    }

    #[test]
    fn only_a_refusal_or_a_skip_makes_the_indicator_speak() {
        let root = project("indicator", &[".pi/settings.json"]);
        let question = TrustQuestion::for_folder(&folder(&root));
        assert!(
            TrustState::Unanswered(question.clone())
                .question()
                .is_some()
        );
        assert!(TrustState::Declined(question.clone()).question().is_some());
        // A vacant folder was asked nothing, so nothing was skipped: `!is_trusted()` would be wrong here.
        assert!(TrustState::Vacant(question.clone()).question().is_none());
        assert!(TrustState::Trusted.question().is_none());
        assert!(TrustState::Inert.question().is_none());
    }

    #[test]
    fn a_typed_trust_may_overturn_a_refusal_but_the_card_may_not() {
        let root = project("grantable", &[".pi/settings.json"]);
        let question = TrustQuestion::for_folder(&folder(&root));
        assert!(TrustState::Declined(question.clone()).grantable().is_some());
        assert!(TrustState::Declined(question).unanswered().is_none());
    }

    #[test]
    fn pi_reads_its_protected_resources_from_the_working_directory() {
        let root = project("discover", &[".pi/settings.json"]);
        // Nothing above the folder is consulted for `.pi`, which is pi's own rule: a checkout's config is
        // not loaded for a session whose working directory is a subdirectory of it.
        let child = root.join("crates");
        std::fs::create_dir_all(&child).expect("mkdir");
        assert!(gated_files(&child).is_empty());
        assert_eq!(gated_files(&root), vec![GatedFile::Settings]);
    }

    #[test]
    fn a_trust_answer_is_recorded_against_the_checkout() {
        let root = project("checkout", &[".git/HEAD", ".pi/settings.json"]);
        let child = root.join("crates");
        std::fs::create_dir_all(&child).expect("mkdir");
        // The same answer for every subdirectory, so a user asked in `crates/` is not asked again in the
        // repository next door and a decision covers the whole checkout.
        assert_eq!(ProjectConfig::discover(&child).config_root(), root);
        assert_eq!(project_root(&root), root);
    }

    #[test]
    fn a_folder_with_no_checkout_is_its_own_project() {
        let root = project("plain", &[]);
        assert_eq!(project_root(&root), root);
    }
}
