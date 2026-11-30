//! Slash commands that become a prompt: the files the client reads itself, the
//! frontmatter shape they share with maki's, and the palette vocabulary a
//! command name is spoken in.
//!
//! Carried from `maki-agent/src/command.rs` at maki `cdef2f59` (MIT,
//! (c) Tony Solomonik). The parsing, the scopes, the `$ARGUMENTS` rendering and
//! the discovery order are maki's. Two halves make up what the palette shows,
//! and only one of them is here:
//!
//! - **The client's own files.** This module walks `commands/*.md` under the
//!   config dir, `~/.claude/commands` and the project's `.maki/commands` and
//!   `.claude/commands`, parsing each file's `name`, `description` and
//!   `argument-hint` out of its frontmatter. A command found here carries the
//!   body it renders.
//! - **What the host lists.** pi's RPC answers `get_commands` with
//!   name/description/source (`extension`, `prompt` or `skill`) for the commands
//!   the host owns. Those are not files this client parses and nothing here
//!   reads them; the palette merges the two lists by name.
//!
//! The Lua, plugin and MCP-prompt command sources maki also had are gone: pi's
//! RPC has no MCP surface at all, so there is no prompt list to merge.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use tracing::{debug, warn};

const COMMANDS_DIR: &str = "commands";
const PROJECT_COMMAND_DIRS: &[&str] = &[".maki/commands", ".claude/commands"];
const GLOBAL_THIRD_PARTY_COMMAND_DIRS: &[&str] = &[".claude/commands"];
const ARGUMENTS_PLACEHOLDER: &str = "$ARGUMENTS";
pub const APPENDED_ARGUMENTS_LABEL: &str = "ARGUMENTS:";
const PROJECT_SCOPE: &str = "project";
const USER_SCOPE: &str = "user";
const SCOPE_SEPARATOR: char = ':';
pub const COMMAND_PREFIX: char = '/';
pub const COMPACT_NAME: &str = "compact";
pub const COMPACT_DESCRIPTION: &str =
    "Summarize and compact conversation history (optional guidance)";

/// The frontmatter keys a command file can set. `serde_saphyr` is not a
/// dependency of this crate, so the flat scalars are read by
/// [`parse_yaml_fields`] instead of a `Deserialize` derive; a key this struct
/// does not name is skipped, as serde skipped it before.
#[derive(Debug, Default)]
struct Frontmatter {
    name: Option<String>,
    description: Option<String>,
    argument_hint: Option<String>,
}

/// Walks up from `cwd` and stops at the first Git checkout, so a command in the
/// repository root is found from anywhere inside it without leaking into
/// whatever sits above the checkout.
pub(crate) fn project_ancestor_dirs(cwd: &Path) -> impl Iterator<Item = PathBuf> {
    let mut current = Some(cwd.to_path_buf());
    std::iter::from_fn(move || {
        let dir = current.take()?;
        if !dir.join(".git").exists() {
            current = dir.parent().map(Path::to_path_buf);
        }
        Some(dir)
    })
}

fn parse_frontmatter(content: &str) -> (Frontmatter, &str) {
    let content = content.trim_start();

    let Some(rest) = content.strip_prefix("---") else {
        return (Frontmatter::default(), content);
    };

    let Some(end) = rest.find("\n---") else {
        return (Frontmatter::default(), content);
    };

    let yaml = &rest[1..end + 1];
    let body = rest[end + 4..].trim();

    (parse_yaml_fields(yaml), body)
}

/// `key: value` lines, the only shape a command's frontmatter needs. A line
/// that is not one (a nested block, a broken quote) is skipped rather than
/// failing the file: a command with unreadable frontmatter still runs under its
/// file name with its body intact.
fn parse_yaml_fields(yaml: &str) -> Frontmatter {
    let mut frontmatter = Frontmatter::default();
    for line in yaml.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "name" => frontmatter.name = scalar(value),
            "description" => frontmatter.description = scalar(value),
            "argument-hint" => frontmatter.argument_hint = scalar(value),
            _ => {}
        }
    }
    frontmatter
}

/// One scalar: quoted or bare, trimmed, and `None` when it comes out blank, so
/// `argument-hint: "  "` reads as no hint at all.
fn scalar(value: &str) -> Option<String> {
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        })
        .unwrap_or(value);
    non_blank(value).map(str::to_owned)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandScope {
    Project,
    User,
}

impl CommandScope {
    fn label(&self) -> &'static str {
        match self {
            Self::Project => PROJECT_SCOPE,
            Self::User => USER_SCOPE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomCommand {
    pub name: String,
    pub description: String,
    pub content: String,
    pub scope: CommandScope,
    pub accepts_args: bool,
    pub argument_hint: Option<String>,
}

impl CustomCommand {
    pub fn display_name(&self) -> String {
        PromptCommand::Custom(self).slash_name()
    }

    /// A command the host owns, from what pi's `get_commands` answers: a name, a sentence for the
    /// palette, and nothing else — the body never crosses the wire, because the host expands a slash
    /// command itself ("run one through the `prompt` command by prefixing its name with `/`").
    ///
    /// So the body this client renders is the command line every source sends: `/name $ARGUMENTS`.
    /// [`Self::render`] fills the placeholder in, and with nothing to fill in it collapses to `/name`,
    /// which is why an empty argument list never produces an empty prompt.
    pub fn host_command(name: &str, description: &str) -> Self {
        Self {
            name: name.to_owned(),
            description: description.to_owned(),
            content: format!("{COMMAND_PREFIX}{name} {ARGUMENTS_PLACEHOLDER}"),
            scope: CommandScope::User,
            accepts_args: true,
            argument_hint: None,
        }
    }

    /// A body without `$ARGUMENTS` still gets {args}, appended on a labeled
    /// line, so an `argument-hint` alone never swallows what the user typed.
    ///
    /// A placeholder with nothing to substitute takes the space before it
    /// along: a host command's body is exactly `/name $ARGUMENTS`, and `/btw `
    /// is not the command line the host matches.
    pub fn render(&self, args: &str) -> String {
        if self.content.contains(ARGUMENTS_PLACEHOLDER) {
            if args.is_empty() {
                return self
                    .content
                    .replace(&format!(" {ARGUMENTS_PLACEHOLDER}"), "")
                    .replace(ARGUMENTS_PLACEHOLDER, "")
                    .trim_end()
                    .to_owned();
            }
            return self.content.replace(ARGUMENTS_PLACEHOLDER, args);
        }
        if args.is_empty() {
            self.content.clone()
        } else {
            format!("{}\n\n{APPENDED_ARGUMENTS_LABEL} {args}", self.content)
        }
    }

    fn is_named(&self, typed: &str) -> bool {
        typed
            .split_once(SCOPE_SEPARATOR)
            .is_some_and(|(scope, name)| {
                scope.eq_ignore_ascii_case(self.scope.label())
                    && name.eq_ignore_ascii_case(&self.name)
            })
    }

    fn summary(&self) -> &str {
        non_blank(&self.description)
            .or_else(|| self.content.lines().find_map(non_blank))
            .unwrap_or(&self.name)
    }
}

fn non_blank(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|text| !text.is_empty())
}

/// A command that becomes a prompt, besides the client's built-ins. The palette
/// reads it, and `Display` is the name after the `/`.
#[derive(Clone, Copy)]
pub enum PromptCommand<'a> {
    /// A command file the client read itself. pi's own commands arrive through
    /// `get_commands` and never appear here: they are the host's, not files.
    Custom(&'a CustomCommand),
}

impl<'a> PromptCommand<'a> {
    /// The client's own commands, each with its index in the slice.
    pub fn catalog(custom: &'a [CustomCommand]) -> impl Iterator<Item = (usize, Self)> + 'a {
        custom.iter().map(Self::Custom).enumerate()
    }

    pub fn slash_name(&self) -> String {
        format!("{COMMAND_PREFIX}{self}")
    }

    /// {typed} is the name without its `/`, compared case-blind.
    pub fn is_named(&self, typed: &str) -> bool {
        match self {
            Self::Custom(cmd) => cmd.is_named(typed),
        }
    }

    pub fn takes_args(&self) -> bool {
        match self {
            Self::Custom(cmd) => cmd.accepts_args,
        }
    }

    /// Never blank: a custom command falls back to the first line of its
    /// body, an MCP prompt to its name.
    pub fn description(&self) -> &'a str {
        match *self {
            Self::Custom(cmd) => cmd.summary(),
        }
    }
}

impl fmt::Display for PromptCommand<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Custom(cmd) => write!(f, "{}{SCOPE_SEPARATOR}{}", cmd.scope.label(), cmd.name),
        }
    }
}

/// The user's own command files, lower priority last: `<agent-dir>/rpi/commands`
/// and `~/.claude/commands` first, then each `.maki/commands` and
/// `.claude/commands` from the project root down to `cwd`, so the nearest
/// project file wins. The host's own commands come from `get_commands` over
/// RPC and are not discovered here.
pub fn discover_commands(cwd: &Path) -> Vec<CustomCommand> {
    discover_commands_inner(
        cwd,
        pi_storage::paths::home().as_deref(),
        pi_storage::paths::config_dir().ok().as_deref(),
    )
}

fn discover_commands_inner(
    cwd: &Path,
    home: Option<&Path>,
    global_config: Option<&Path>,
) -> Vec<CustomCommand> {
    let mut commands: HashMap<String, CustomCommand> = HashMap::new();

    if let Some(dir) = global_config {
        scan_command_dir(&dir.join(COMMANDS_DIR), CommandScope::User, &mut commands);
    }
    if let Some(home) = home {
        for dir in GLOBAL_THIRD_PARTY_COMMAND_DIRS {
            scan_command_dir(&home.join(dir), CommandScope::User, &mut commands);
        }
    }

    for dir in project_ancestor_dirs(cwd) {
        for cmd_dir in PROJECT_COMMAND_DIRS {
            scan_command_dir(&dir.join(cmd_dir), CommandScope::Project, &mut commands);
        }
    }

    let mut result: Vec<_> = commands.into_values().collect();
    result.sort_by(|a, b| a.name.cmp(&b.name));
    debug!(count = result.len(), "commands discovered");
    result
}

fn scan_command_dir(
    dir: &Path,
    scope: CommandScope,
    commands: &mut HashMap<String, CustomCommand>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(ext) = path.extension() else {
            continue;
        };
        if ext != "md" {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&path)
            && let Some(cmd) = parse_command(&content, &path, scope.clone())
            && let Some(existing) = commands.insert(cmd.name.clone(), cmd)
        {
            debug!(
                command = existing.name,
                path = ?path,
                "command overridden by later priority"
            );
        }
    }
}

fn parse_command(content: &str, path: &Path, scope: CommandScope) -> Option<CustomCommand> {
    let name_from_file = path.file_stem()?.to_string_lossy().into_owned();
    let (fm, body) = parse_frontmatter(content);

    if body.is_empty() {
        let name = fm.name.as_deref().unwrap_or(&name_from_file);
        warn!(command = name, path = ?path, "command file has no content, skipping");
        return None;
    }

    let argument_hint = fm.argument_hint.filter(|hint| !hint.trim().is_empty());
    let accepts_args = argument_hint.is_some() || body.contains(ARGUMENTS_PLACEHOLDER);

    Some(CustomCommand {
        name: fm.name.unwrap_or(name_from_file),
        description: fm.description.unwrap_or_default(),
        content: body.to_string(),
        scope,
        accepts_args,
        argument_hint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIX: &str = "fix";
    const FIX_BODY: &str = "Fix the code";
    const FIX_DESCRIPTION: &str = "Quick fix";
    const REVIEW_BODY: &str = "Review $ARGUMENTS";
    const ARGS: &str = "src/main.rs";
    const REVIEW_RENDERED: &str = "Review src/main.rs";
    const HOST_DESCRIPTION: &str = "extension command";
    const MULTILINE_BODY: &str = "\n  First line  \nSecond line";
    const MULTILINE_FIRST_LINE: &str = "First line";

    /// `tempfile` is not a dependency of this crate, so discovery tests make
    /// their own directory under the system temp dir and remove it on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock reads after the epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "pi-agent-command-{name}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("a temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn custom(scope: CommandScope, content: &str, description: &str) -> CustomCommand {
        CustomCommand {
            name: FIX.into(),
            description: description.into(),
            content: content.into(),
            scope,
            accepts_args: true,
            argument_hint: None,
        }
    }

    fn assert_description(description: &str, content: &str, expected: &str) {
        let cmd = custom(CommandScope::User, content, description);
        assert_eq!(PromptCommand::Custom(&cmd).description(), expected);
    }

    fn assert_is_named(scope: CommandScope, typed: &str, expected: bool) {
        let cmd = custom(scope, FIX_BODY, "");
        assert_eq!(PromptCommand::Custom(&cmd).is_named(typed), expected);
    }

    fn assert_parsed_fields(
        content: &str,
        expected_name: &str,
        expected_desc: &str,
        expected_has_args: bool,
        expected_hint: Option<&str>,
    ) {
        let path = PathBuf::from("/fake/test-cmd.md");
        let cmd = parse_command(content, &path, CommandScope::Project).unwrap();
        assert_eq!(cmd.name, expected_name);
        assert_eq!(cmd.description, expected_desc);
        assert_eq!(cmd.accepts_args, expected_has_args);
        assert_eq!(cmd.argument_hint.as_deref(), expected_hint);
    }

    fn assert_frontmatter(input: &str, expected_name: Option<&str>, expected_body: &str) {
        let (fm, body) = parse_frontmatter(input);
        assert_eq!(fm.name.as_deref(), expected_name);
        assert_eq!(body, expected_body);
    }

    #[test]
    fn render_fills_the_placeholder() {
        let cmd = custom(CommandScope::User, REVIEW_BODY, "");
        assert_eq!(cmd.render(ARGS), REVIEW_RENDERED);
    }

    #[test]
    fn render_with_no_args_keeps_the_body() {
        let cmd = custom(CommandScope::User, FIX_BODY, "");
        assert_eq!(cmd.render(""), FIX_BODY);
    }

    #[test]
    fn a_placeholder_with_no_arguments_leaves_the_command_line() {
        let cmd = custom(CommandScope::User, REVIEW_BODY, "");
        assert_eq!(cmd.render(""), "Review");
        assert_eq!(custom(CommandScope::User, "/btw $ARGUMENTS", "").render(""), "/btw");
    }

    /// What the palette sends for a host command with no arguments is the command line, and with
    /// arguments it is that line plus them: the body never arrives on the wire, so the line is all the
    /// client can render, and an empty body would have sent an empty prompt.
    #[test]
    fn a_host_command_renders_the_command_line() {
        let cmd = CustomCommand::host_command("btw", HOST_DESCRIPTION);
        assert_eq!(cmd.description, HOST_DESCRIPTION);
        assert!(cmd.accepts_args);
        assert_eq!(cmd.render(""), "/btw");
        assert_eq!(cmd.render("why is the sky"), "/btw why is the sky");
    }

    #[test]
    fn render_appends_args_without_placeholder() {
        let cmd = custom(CommandScope::User, FIX_BODY, "");
        assert_eq!(
            cmd.render(ARGS),
            format!("{FIX_BODY}\n\n{APPENDED_ARGUMENTS_LABEL} {ARGS}")
        );
    }

    #[test]
    fn description_prefers_its_own() {
        assert_description(FIX_DESCRIPTION, FIX_BODY, FIX_DESCRIPTION);
    }

    #[test]
    fn description_falls_back_to_the_first_body_line() {
        assert_description("", MULTILINE_BODY, MULTILINE_FIRST_LINE);
    }

    #[test]
    fn description_ignores_a_blank_one() {
        assert_description("  ", FIX_BODY, FIX_BODY);
    }

    #[test]
    fn description_falls_back_to_the_name() {
        assert_description("", "", FIX);
    }

    #[test]
    fn is_named_exact() {
        assert_is_named(CommandScope::User, "user:fix", true);
    }

    #[test]
    fn is_named_case_blind() {
        assert_is_named(CommandScope::User, "USER:Fix", true);
    }

    #[test]
    fn is_named_rejects_another_scope() {
        assert_is_named(CommandScope::Project, "user:fix", false);
    }

    #[test]
    fn is_named_needs_the_scope() {
        assert_is_named(CommandScope::User, "fix", false);
    }

    #[test]
    fn is_named_is_not_a_prefix() {
        assert_is_named(CommandScope::User, "user:fi", false);
    }

    #[test]
    fn parse_command_reads_full_frontmatter() {
        assert_parsed_fields(
            "---\nname: review\ndescription: Code review\nargument-hint: <file>\n---\nReview $ARGUMENTS",
            "review",
            "Code review",
            true,
            Some("<file>"),
        );
    }

    #[test]
    fn parse_command_takes_args_from_a_body_placeholder() {
        assert_parsed_fields("Review $ARGUMENTS", "test-cmd", "", true, None);
    }

    #[test]
    fn parse_command_without_frontmatter_uses_the_file_name() {
        assert_parsed_fields("Just do things", "test-cmd", "", false, None);
    }

    #[test]
    fn parse_command_without_a_placeholder_takes_no_args() {
        assert_parsed_fields(
            "---\ndescription: Quick fix\n---\nFix the code",
            "test-cmd",
            "Quick fix",
            false,
            None,
        );
    }

    #[test]
    fn parse_command_treats_a_blank_hint_as_no_hint() {
        assert_parsed_fields(
            "---\nargument-hint: \"  \"\n---\nFix the code",
            "test-cmd",
            "",
            false,
            None,
        );
    }

    #[test]
    fn parse_command_empty_body_returns_none() {
        let path = PathBuf::from("/fake/empty.md");
        assert!(parse_command("---\nname: empty\n---\n   \n", &path, CommandScope::User).is_none());
    }

    #[test]
    fn display_name_is_project_scoped() {
        let cmd = CustomCommand {
            name: "review".into(),
            description: String::new(),
            content: "body".into(),
            scope: CommandScope::Project,
            accepts_args: false,
            argument_hint: None,
        };
        assert_eq!(cmd.display_name(), "/project:review");
    }

    #[test]
    fn display_name_is_user_scoped() {
        let cmd = CustomCommand {
            name: "review".into(),
            description: String::new(),
            content: "body".into(),
            scope: CommandScope::User,
            accepts_args: false,
            argument_hint: None,
        };
        assert_eq!(cmd.display_name(), "/user:review");
    }

    #[test]
    fn discover_project_overrides_global() {
        let project = TempDir::new("project");
        let cmd_dir = project.path().join(".maki/commands");
        fs::create_dir_all(&cmd_dir).unwrap();
        fs::write(
            cmd_dir.join("overlap.md"),
            "---\ndescription: Project version\n---\nProject content",
        )
        .unwrap();

        let global = TempDir::new("global");
        let global_cmd_dir = global.path().join(".maki/commands");
        fs::create_dir_all(&global_cmd_dir).unwrap();
        fs::write(
            global_cmd_dir.join("overlap.md"),
            "---\ndescription: Global version\n---\nGlobal content",
        )
        .unwrap();

        let commands = discover_commands_inner(project.path(), Some(global.path()), None);
        let overlap: Vec<_> = commands.iter().filter(|c| c.name == "overlap").collect();
        assert_eq!(overlap.len(), 1);
        assert_eq!(overlap[0].description, "Project version");
        assert_eq!(overlap[0].scope, CommandScope::Project);
    }

    #[test]
    fn discover_supports_both_dir_sources() {
        let dir = TempDir::new("both-sources");

        for (cmd_dir, filename) in [
            (".maki/commands", "a-cmd.md"),
            (".claude/commands", "b-cmd.md"),
        ] {
            let path = dir.path().join(cmd_dir);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join(filename), "Content").unwrap();
        }

        let commands = discover_commands_inner(dir.path(), None, None);
        let names: Vec<_> = commands.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"a-cmd"));
        assert!(names.contains(&"b-cmd"));
    }

    #[test]
    fn discover_loads_commands_from_each_project_owner() {
        let root = TempDir::new("owners");
        fs::create_dir(root.path().join(".git")).unwrap();
        let child = root.path().join("child");
        for (owner, name) in [(root.path(), "root"), (child.as_path(), "child")] {
            let command_dir = owner.join(".maki/commands");
            fs::create_dir_all(&command_dir).unwrap();
            fs::write(command_dir.join(format!("{name}.md")), name).unwrap();
        }

        let commands = discover_commands_inner(&child, None, None);
        let names = commands
            .iter()
            .map(|command| command.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["child", "root"]);
    }

    #[test]
    fn discover_ignores_non_md_files() {
        let dir = TempDir::new("non-md");
        let cmd_dir = dir.path().join(".maki/commands");
        fs::create_dir_all(&cmd_dir).unwrap();
        fs::write(cmd_dir.join("valid.md"), "Content").unwrap();
        fs::write(cmd_dir.join("invalid.txt"), "Content").unwrap();

        let commands = discover_commands_inner(dir.path(), None, None);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].name, "valid");
    }

    #[test]
    fn frontmatter_that_is_not_yaml_falls_back() {
        assert_frontmatter("---\n: invalid: yaml: [[\n---\nBody", None, "Body");
    }

    #[test]
    fn frontmatter_without_a_closing_delimiter_is_body() {
        assert_frontmatter(
            "---\nname: oops\nThis never closes",
            None,
            "---\nname: oops\nThis never closes",
        );
    }

    #[test]
    fn frontmatter_after_leading_whitespace_still_opens() {
        assert_frontmatter("  \n---\nname: trimmed\n---\nBody", Some("trimmed"), "Body");
    }

    #[test]
    fn project_ancestor_dirs_stop_at_git() {
        let tmp = TempDir::new("ancestors");
        let deep = tmp.path().join("a/b/c");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(tmp.path().join("a/.git")).unwrap();

        let dirs: Vec<_> = project_ancestor_dirs(&deep).collect();
        let dir_strs: Vec<_> = dirs
            .iter()
            .map(|d| d.to_string_lossy().into_owned())
            .collect();

        assert!(dir_strs.contains(&deep.to_string_lossy().into_owned()));
        assert!(dir_strs.contains(&tmp.path().join("a/b").to_string_lossy().into_owned()));
        assert!(dir_strs.contains(&tmp.path().join("a").to_string_lossy().into_owned()));
        assert!(
            !dir_strs.contains(&tmp.path().to_string_lossy().into_owned()),
            "should not traverse past .git"
        );
    }
}
