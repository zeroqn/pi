//! The client's own appearance settings.
//!
//! Everything here is a decision the *renderer* makes, which is why it lives in the client and not on
//! pi's wire: pi's RPC carries no theme, no thinking-collapse depth, no truncation length and no
//! notification method, and it never will — those are pixels and bytes this side of the pipe. What pi
//! does own is the session's `thinkingLevel` and its model, and nothing here duplicates that.
//!
//! The on-disk shape is a `[ui]` table in a TOML file. **Nothing in the client decides where that file
//! is yet** — no ticket has — so [`UiConfig::load`] exists with no caller and every construction site
//! today is [`UiConfig::default`]. Picking a path is one call to `load`, and the loader is written the
//! way a caller will want it: a missing file is silence, and a value it cannot read is a warning beside
//! defaults rather than a failure that costs the user their whole configuration.

use std::path::Path;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Long enough to read a flash message, short enough not to sit over the transcript.
pub const DEFAULT_FLASH_DURATION_MS: u64 = 1500;

/// Per character. Anything slower reads as a stuck UI on a fast model.
pub const DEFAULT_TYPEWRITER_MS_PER_CHAR: u64 = 4;

/// One line per notch on a Mac, where momentum already multiplies a gesture; three elsewhere, where the
/// wheel reports a notch per click and one line per notch crawls.
pub const DEFAULT_MOUSE_SCROLL_LINES: u32 = if cfg!(target_os = "macos") { 1 } else { 3 };

pub const DEFAULT_MAX_INPUT_LINES: u32 = 20;
pub const MIN_MAX_INPUT_LINES: u32 = 1;
pub const MIN_MOUSE_SCROLL_LINES: u32 = 1;

/// The file's spelling for "never collapse": `thinking_lines = -1`.
const NEVER_COLLAPSE_THINKING: i64 = -1;
const THINKING_LINES_RANGE: &str =
    "thinking_lines must be -1 (never collapse) or a row count of 0 or more";

/// Tools whose output is a file being written, so the tail is what the user checks afterwards. pi's own
/// names, plus the ones a fork or an extension has used.
const FILE_WRITE_TOOLS: &[&str] = &["write", "edit", "multiedit", "edit_lines", "insert_lines"];

/// What a band arrives at when `ui.band_opacity` names nothing and the window is the terminal's: most of the
/// theme's colour, enough that the block reads as one, mixed with the background it is drawn on instead of
/// painted over it.
pub const BAND_OPACITY_ON_TERMINALS_FIELD: u8 = 60;

/// `ui.background`: what the window's own cells are painted with.
///
/// The client used to paint every cell with the theme's palette background, which is a rectangle the
/// terminal cannot see through and cannot blend, blur or tint. pi's own TUI paints none, so the default
/// here is [`Self::Auto`]: the terminal's own background, unless a theme names one for itself.
///
/// `auto` (default) / `theme` / a colour. A colour is whatever a theme may say — `#rrggbb`, a palette
/// index, a name — plus `terminal`, `default` and `transparent` for "no paint at all", the same words a
/// theme file can use.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
// Written the way it is read: one string, whether the file says a keyword or a colour.
#[serde(into = "String")]
pub enum BackgroundChoice {
    /// The terminal's own, unless the theme's `[ui] background` names a colour.
    #[default]
    Auto,
    /// The theme's palette background, painted — what this client did before the setting existed.
    Theme,
    /// One colour, whatever the theme says.
    Color(String),
}

impl BackgroundChoice {
    const AUTO_NAMES: &'static [&'static str] = &["", "auto", "terminal", "default", "transparent"];
}

impl From<String> for BackgroundChoice {
    /// One string decides it, because that is what a TOML value is: a keyword, or the colour itself.
    fn from(spec: String) -> Self {
        let spec = spec.trim();
        if Self::AUTO_NAMES
            .iter()
            .any(|name| spec.eq_ignore_ascii_case(name))
        {
            Self::Auto
        } else if spec.eq_ignore_ascii_case("theme") {
            Self::Theme
        } else {
            Self::Color(spec.to_owned())
        }
    }
}

impl From<BackgroundChoice> for String {
    fn from(choice: BackgroundChoice) -> Self {
        match choice {
            BackgroundChoice::Auto => "auto".to_owned(),
            BackgroundChoice::Theme => "theme".to_owned(),
            BackgroundChoice::Color(spec) => spec,
        }
    }
}

impl<'de> Deserialize<'de> for BackgroundChoice {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

/// `ui.theme`: one theme for each terminal background.
///
/// A single name is shorthand for the same theme on both, so a user who does not care about light
/// terminals writes one string and the startup background probe can skip its `OSC 11` round trip —
/// see [`ThemePair::follows_background`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "ThemeSpec")]
pub struct ThemePair {
    pub light: String,
    pub dark: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ThemeSpec {
    Name(String),
    Pair { light: String, dark: String },
}

impl From<ThemeSpec> for ThemePair {
    fn from(spec: ThemeSpec) -> Self {
        match spec {
            ThemeSpec::Name(name) => Self {
                light: name.clone(),
                dark: name,
            },
            ThemeSpec::Pair { light, dark } => Self { light, dark },
        }
    }
}

impl ThemePair {
    /// The name to load, given what the background probe found. A probe that did not run counts as
    /// dark, which is what the bundled default theme is.
    pub fn name(&self, light_background: bool) -> &str {
        if light_background {
            &self.light
        } else {
            &self.dark
        }
    }

    /// Whether the background probe has anything to decide.
    pub fn follows_background(&self) -> bool {
        self.light != self.dark
    }
}

/// How much of a model's reasoning the transcript keeps.
///
/// Counted in *rows as drawn*, not source lines: collapsing by source lines lets a long paragraph
/// through the limit on a narrow terminal, which is exactly when the limit matters.
///
/// The default is [`ThinkingLines::Never`]: pi draws reasoning in full unless `hideThinkingBlock` is
/// set, and a transcript read back after a restart is compared against pi's, so the client must not
/// hide what pi shows. `thinking_lines = <n>` in `[ui]` opts back into a tail of `n` rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThinkingLines {
    Never,
    Tail(usize),
}

impl Serialize for ThinkingLines {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Never => serializer.serialize_i64(NEVER_COLLAPSE_THINKING),
            Self::Tail(rows) => serializer.serialize_u64(*rows as u64),
        }
    }
}

impl<'de> Deserialize<'de> for ThinkingLines {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match i64::deserialize(deserializer)? {
            NEVER_COLLAPSE_THINKING => Ok(Self::Never),
            rows => usize::try_from(rows)
                .map(Self::Tail)
                .map_err(|_| serde::de::Error::custom(THINKING_LINES_RANGE)),
        }
    }
}

/// How the client gets the user's attention when a turn ends while they are looking elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationMethod {
    /// `osc9` where the terminal was detected to support it, `bell` otherwise.
    #[default]
    Auto,
    Osc9,
    Bell,
    /// A desktop notification through `notify-rust`.
    Notify,
    Off,
}

/// The timestamp format, or the OS's preference when the user has not said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ClockFormat {
    #[serde(rename = "12h")]
    Hour12,
    #[serde(rename = "24h")]
    Hour24,
    /// Ask the OS once (`LC_TIME`/`T_FMT`) and stay with the answer.
    #[default]
    #[serde(rename = "system")]
    System,
}

/// Rows of a tool's output the transcript shows before truncating, per tool.
///
/// A rendering limit, not a context limit: pi has already truncated what the model sees. The two
/// differ on purpose — `read` defaults to every row because a file is what the user asked to see, while
/// `bash` defaults to the tail, because a build log is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolOutputLines {
    pub bash: usize,
    pub code_execution: usize,
    pub task: usize,
    pub index: usize,
    pub grep: usize,
    pub read: usize,
    pub write: usize,
    pub web: usize,
    pub other: usize,
}

impl ToolOutputLines {
    /// pi's own numbers, measured on a synthetic session whose ten tools each answered forty plain
    /// lines: `bash` draws the last 5, `read` and `edit` draw only their row, `write` 10, `grep` 15,
    /// `python` (code-mode's, the `code_execution` class) 10, and an unrecognised tool's output in full
    /// — which this table cannot say, so the catch-all keeps 10. A transcript read back after a restart
    /// is compared against pi's, so the client keeps what pi keeps.
    pub const DEFAULT: Self = Self {
        bash: 5,
        code_execution: 10,
        task: 10,
        index: 0,
        grep: 15,
        read: 0,
        write: 10,
        web: 10,
        other: 10,
    };

    /// What the transcript shows for one tool. An unknown tool — an extension's, usually — takes
    /// `other` rather than nothing: a new tool must still render.
    pub fn get(&self, tool: &str) -> usize {
        match field_for(tool) {
            "bash" => self.bash,
            "code_execution" => self.code_execution,
            "task" => self.task,
            "index" => self.index,
            "grep" => self.grep,
            "read" => self.read,
            "write" => self.write,
            "web" => self.web,
            _ => self.other,
        }
    }
}

impl Default for ToolOutputLines {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Which key of [`ToolOutputLines`] a tool name belongs to.
///
/// pi's own tool names are here (`bash`, `read`, `edit`, `write`, `grep`, `find`, `ls`, `codemode`),
/// and grouping is a rendering judgement: `find` and `glob` read like `grep` (a list of hits), `ls`
/// reads like `read` (a listing the user asked for), and everything a fork adds lands in `other`.
fn field_for(tool: &str) -> &'static str {
    match tool {
        "bash" | "powershell" => "bash",
        "codemode" | "code_execution" => "code_execution",
        "task" => "task",
        "index" => "index",
        "grep" | "glob" | "find" => "grep",
        "read" | "ls" | "list" => "read",
        "webfetch" | "websearch" | "web_search" => "web",
        tool if FILE_WRITE_TOOLS.contains(&tool) => "write",
        _ => "other",
    }
}

/// The program `!` runs a command with.
///
/// Unix always runs `bash -c`, so only Windows has a choice to make — and there is no `Cmd` variant
/// because `cmd` is just a program too, one that wants `/C`. [`Self::Program`] is that escape hatch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellPreference {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(untagged)]
    Program(std::path::PathBuf),
}

/// Everything under `[ui]`.
///
/// Every field has a default, because the client must render something before — and without — any config
/// file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// The startup animation. Off is for recordings and for terminals that repaint badly.
    pub splash_animation: bool,
    /// The vertical scrollbar in scrollable areas.
    pub scrollbar: bool,
    /// Inline images in terminals that support them, and an `[image]` line where the terminal cannot
    /// draw one.
    pub inline_images: bool,
    pub notifications: NotificationMethod,
    /// Report the session's state (idle, working, blocked, done, error) with `OSC 7501`, which is what
    /// a status line in the surrounding terminal reads.
    pub program_status: bool,
    pub flash_duration_ms: u64,
    pub typewriter_ms_per_char: u64,
    pub mouse_scroll_lines: u32,
    pub max_input_lines: u32,
    pub thinking_lines: ThinkingLines,
    pub clock_format: ClockFormat,
    /// `None` keeps the theme the client starts with; a pair here hands the choice to the terminal's
    /// background.
    pub theme: Option<ThemePair>,
    /// What the window's own cells are painted with, see [`BackgroundChoice`].
    pub background: BackgroundChoice,
    /// How much of a message band's own colour survives on the field behind it, as a percentage: `100`
    /// paints the theme's colour, `0` leaves the band invisible, and naming none lets the client decide —
    /// in full on a painted window, and [`BAND_OPACITY_ON_TERMINALS_FIELD`] on the terminal's own, where
    /// a full-strength band is a slab over the desktop. The gap is filled with the field, so a band can
    /// be a shade of what is really there.
    pub band_opacity: Option<u8>,
    pub tool_output_lines: ToolOutputLines,
    /// The program a bare `!` line runs under. `auto` is the platform default (the same shell pi's own bash
    /// tool uses), and a path is a shell the user chose because theirs is none of those.
    pub shell: ShellPreference,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            splash_animation: true,
            scrollbar: true,
            inline_images: true,
            notifications: NotificationMethod::default(),
            program_status: true,
            flash_duration_ms: DEFAULT_FLASH_DURATION_MS,
            typewriter_ms_per_char: DEFAULT_TYPEWRITER_MS_PER_CHAR,
            mouse_scroll_lines: DEFAULT_MOUSE_SCROLL_LINES,
            max_input_lines: DEFAULT_MAX_INPUT_LINES,
            thinking_lines: ThinkingLines::Never,
            clock_format: ClockFormat::default(),
            theme: None,
            background: BackgroundChoice::default(),
            band_opacity: None,
            tool_output_lines: ToolOutputLines::DEFAULT,
            shell: ShellPreference::default(),
        }
    }
}

impl UiConfig {
    pub fn flash_duration(&self) -> Duration {
        Duration::from_millis(self.flash_duration_ms)
    }

    /// Read the `[ui]` table of a TOML file, returning the config and one line per thing that had to be
    /// ignored.
    ///
    /// A missing file is not a warning — that is the common case and it means "all defaults". A broken
    /// file, an unreadable one, an unknown key and a value of the wrong type each cost only themselves:
    /// a config file that half-parses still gives the user every setting it *did* parse, which is what
    /// they will want after a typo, and the warnings are the only place the typo is ever mentioned.
    ///
    /// Two fields carry a floor (`max_input_lines`, `mouse_scroll_lines`): a zero there is a UI the user
    /// cannot recover from, so it is raised to the floor with a warning instead.
    pub fn load(path: &Path) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let mut config = Self::default();

        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return (config, warnings);
            }
            Err(error) => {
                warnings.push(format!("could not read {}: {error}", path.display()));
                return (config, warnings);
            }
        };
        let document: toml::Table = match toml::from_str(&text) {
            Ok(document) => document,
            Err(error) => {
                warnings.push(format!("{} is not valid TOML: {error}", path.display()));
                return (config, warnings);
            }
        };
        // A file this crate did not write may hold other sections (`[agent]`, `[keys]`); they are not
        // ours to judge, so nothing outside `[ui]` is looked at, warned about or touched.
        let Some(section) = document.get("ui") else {
            return (config, warnings);
        };
        let Some(section) = section.as_table() else {
            warnings.push(format!("{}: `ui` must be a table", path.display()));
            return (config, warnings);
        };

        for (key, value) in section {
            match key.as_str() {
                "splash_animation" => {
                    apply(value, &mut config.splash_animation, key, &mut warnings)
                }
                "scrollbar" => apply(value, &mut config.scrollbar, key, &mut warnings),
                "inline_images" => apply(value, &mut config.inline_images, key, &mut warnings),
                "notifications" => apply(value, &mut config.notifications, key, &mut warnings),
                "program_status" => apply(value, &mut config.program_status, key, &mut warnings),
                "flash_duration_ms" => {
                    apply(value, &mut config.flash_duration_ms, key, &mut warnings)
                }
                "typewriter_ms_per_char" => {
                    apply(
                        value,
                        &mut config.typewriter_ms_per_char,
                        key,
                        &mut warnings,
                    );
                }
                "mouse_scroll_lines" => {
                    apply(value, &mut config.mouse_scroll_lines, key, &mut warnings)
                }
                "max_input_lines" => apply(value, &mut config.max_input_lines, key, &mut warnings),
                "thinking_lines" => apply(value, &mut config.thinking_lines, key, &mut warnings),
                "clock_format" => apply(value, &mut config.clock_format, key, &mut warnings),
                "theme" => apply(value, &mut config.theme, key, &mut warnings),
                "background" => apply(value, &mut config.background, key, &mut warnings),
                "band_opacity" => match value.as_integer() {
                    Some(percent) if (0..=100).contains(&percent) => {
                        config.band_opacity = Some(percent as u8);
                    }
                    Some(percent) => {
                        warnings.push(format!(
                            "ui.band_opacity: {percent} is a percentage from 0 to 100; clamped"
                        ));
                        config.band_opacity = Some(percent.clamp(0, 100) as u8);
                    }
                    None => warnings.push(
                        "ui.band_opacity: expected a percentage from 0 to 100, or leave it out"
                            .to_string(),
                    ),
                },
                "tool_output_lines" => {
                    apply(value, &mut config.tool_output_lines, key, &mut warnings);
                }
                // The one maki key the loader had dropped: without it a `!` line always ran the platform
                // default, whatever the user's shell actually was.
                "shell" => match value.as_str() {
                    Some("auto") => config.shell = ShellPreference::Auto,
                    Some(program) => {
                        config.shell = ShellPreference::Program(std::path::PathBuf::from(program))
                    }
                    None => {
                        warnings.push("ui.shell: expected a program path or \"auto\"".to_string())
                    }
                },
                unknown => warnings.push(format!("ui.{unknown}: unknown setting, ignored")),
            }
        }

        if config.mouse_scroll_lines < MIN_MOUSE_SCROLL_LINES {
            warnings.push(format!(
                "ui.mouse_scroll_lines: {MIN_MOUSE_SCROLL_LINES} is the smallest that scrolls; raised"
            ));
            config.mouse_scroll_lines = MIN_MOUSE_SCROLL_LINES;
        }
        if config.max_input_lines < MIN_MAX_INPUT_LINES {
            warnings.push(format!(
                "ui.max_input_lines: {MIN_MAX_INPUT_LINES} is the smallest input box that can be used; raised"
            ));
            config.max_input_lines = MIN_MAX_INPUT_LINES;
        }
        (config, warnings)
    }
}

/// Decode one key into the field it names, or say why it could not be. The decode goes through the
/// field's own `Deserialize`, so the file's spelling and the type's spelling cannot drift apart.
fn apply<T: DeserializeOwned>(
    value: &toml::Value,
    field: &mut T,
    key: &str,
    warnings: &mut Vec<String>,
) {
    match value.clone().try_into::<T>() {
        Ok(decoded) => *field = decoded,
        Err(error) => warnings.push(format!("ui.{key}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A file in a directory of its own, so parallel tests never share a config.
    fn written(name: &str, text: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pi-config-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.toml");
        let mut file = std::fs::File::create(&path).expect("create");
        file.write_all(text.as_bytes()).expect("write");
        path
    }

    #[test]
    fn the_shell_setting_is_a_program_or_auto() {
        // The one maki key the loader had dropped: a `!` line runs the user's shell, not always bash.
        let path = written("shell", "[ui]\nshell = \"/bin/zsh\"\n");
        let (config, warnings) = UiConfig::load(&path);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            config.shell,
            ShellPreference::Program(std::path::PathBuf::from("/bin/zsh"))
        );
        let path = written("shell-auto", "[ui]\nshell = \"auto\"\n");
        assert_eq!(UiConfig::load(&path).0.shell, ShellPreference::Auto);
        let path = written("shell-bad", "[ui]\nshell = 7\n");
        let (config, warnings) = UiConfig::load(&path);
        assert_eq!(config.shell, ShellPreference::Auto);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    /// `ui.band_opacity` is a percentage, so anything outside 0..=100 is clamped rather than refused: a
    /// typo should cost the value, not the rest of the file. Naming none is how the client decides, which
    /// is 20 on the terminal's own field and the theme's colour in full on a painted one.
    #[test]
    fn the_band_opacity_is_a_percentage_and_clamps() {
        assert_eq!(UiConfig::default().band_opacity, None);
        let load = |value: &str| {
            let path = written("band", &format!("[ui]\nband_opacity = {value}\n"));
            UiConfig::load(&path)
        };
        let (config, warnings) = load("95");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(config.band_opacity, Some(95));
        for value in ["0", "100"] {
            let (config, warnings) = load(value);
            assert_eq!(
                config.band_opacity,
                Some(value.parse::<u8>().unwrap()),
                "{value}"
            );
            assert!(warnings.is_empty(), "{value}: {warnings:?}");
        }
        for (value, expected) in [("140", 100), ("-20", 0)] {
            let (config, warnings) = load(value);
            assert_eq!(config.band_opacity, Some(expected), "{value}");
            assert_eq!(warnings.len(), 1, "{value}: {warnings:?}");
        }
        let (config, warnings) = load("\"lots\"");
        assert_eq!(
            config.band_opacity, None,
            "a value of the wrong type costs only itself"
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    /// `ui.background` is one string: a keyword, or the colour itself. The default is the terminal's own
    /// background, which is what makes the client transparent like pi's own TUI.
    #[test]
    fn the_background_setting_is_a_keyword_or_a_colour() {
        assert_eq!(UiConfig::default().background, BackgroundChoice::Auto);
        let load = |value: &str| {
            let path = written("background", &format!("[ui]\nbackground = \"{value}\"\n"));
            let (config, warnings) = UiConfig::load(&path);
            assert!(warnings.is_empty(), "{warnings:?}");
            config.background
        };
        assert_eq!(load("auto"), BackgroundChoice::Auto);
        for spelling in ["terminal", "default", "transparent"] {
            assert_eq!(load(spelling), BackgroundChoice::Auto, "{spelling}");
        }
        assert_eq!(load("theme"), BackgroundChoice::Theme);
        assert_eq!(
            load("#0d1017"),
            BackgroundChoice::Color("#0d1017".into())
        );
        assert_eq!(load("238"), BackgroundChoice::Color("238".into()));
    }

    #[test]
    fn a_missing_file_is_silence_and_defaults() {
        let path = std::env::temp_dir().join("pi-config-no-such-file/config.toml");
        let (config, warnings) = UiConfig::load(&path);
        assert_eq!(config, UiConfig::default());
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn every_key_lands_in_its_field() {
        let path = written(
            "everything",
            r#"
[ui]
splash_animation = false
scrollbar = false
inline_images = false
notifications = "off"
program_status = false
flash_duration_ms = 900
typewriter_ms_per_char = 0
mouse_scroll_lines = 5
max_input_lines = 8
thinking_lines = -1
clock_format = "12h"
theme = "dracula"
background = "theme"
band_opacity = 95

[ui.tool_output_lines]
bash = 10
read = 4
"#,
        );
        let (config, warnings) = UiConfig::load(&path);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!config.splash_animation);
        assert!(!config.scrollbar);
        assert!(!config.inline_images);
        assert_eq!(config.notifications, NotificationMethod::Off);
        assert!(!config.program_status);
        assert_eq!(config.flash_duration_ms, 900);
        assert_eq!(config.typewriter_ms_per_char, 0);
        assert_eq!(config.mouse_scroll_lines, 5);
        assert_eq!(config.max_input_lines, 8);
        assert_eq!(config.thinking_lines, ThinkingLines::Never);
        assert_eq!(config.clock_format, ClockFormat::Hour12);
        // A single theme name is the same theme on both backgrounds, so the probe has nothing to decide.
        let theme = config.theme.expect("a theme");
        assert_eq!(theme.name(true), "dracula");
        assert_eq!(theme.name(false), "dracula");
        assert!(!theme.follows_background());
        assert_eq!(config.background, BackgroundChoice::Theme);
        assert_eq!(config.band_opacity, Some(95));
        // Keys absent from the nested table keep their own defaults, not the struct's.
        assert_eq!(config.tool_output_lines.bash, 10);
        assert_eq!(config.tool_output_lines.read, 4);
        assert_eq!(
            config.tool_output_lines.write,
            ToolOutputLines::DEFAULT.write
        );
    }

    #[test]
    fn a_theme_pair_follows_the_background() {
        let path = written(
            "pair",
            "[ui]\ntheme = { light = \"solarized-light\", dark = \"solarized-dark\" }\n",
        );
        let (config, warnings) = UiConfig::load(&path);
        assert!(warnings.is_empty(), "{warnings:?}");
        let theme = config.theme.expect("a theme");
        assert_eq!(theme.name(true), "solarized-light");
        assert_eq!(theme.name(false), "solarized-dark");
        assert!(theme.follows_background());
    }

    #[test]
    fn one_bad_key_costs_only_itself() {
        let path = written(
            "bad-key",
            "[ui]\nscrollbar = false\nmax_input_lines = \"twenty\"\nnot_a_setting = 1\n",
        );
        let (config, warnings) = UiConfig::load(&path);
        assert!(!config.scrollbar, "the keys that parsed still apply");
        assert_eq!(config.max_input_lines, DEFAULT_MAX_INPUT_LINES);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("max_input_lines"), "{warnings:?}");
        assert!(warnings[1].contains("not_a_setting"), "{warnings:?}");
    }

    #[test]
    fn a_broken_file_is_one_warning_and_defaults() {
        let path = written("broken", "[ui\nscrollbar = false\n");
        let (config, warnings) = UiConfig::load(&path);
        assert_eq!(config, UiConfig::default());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("not valid TOML"), "{warnings:?}");
    }

    #[test]
    fn a_zero_that_cannot_be_used_is_raised() {
        let path = written(
            "floor",
            "[ui]\nmax_input_lines = 0\nmouse_scroll_lines = 0\n",
        );
        let (config, warnings) = UiConfig::load(&path);
        assert_eq!(config.max_input_lines, MIN_MAX_INPUT_LINES);
        assert_eq!(config.mouse_scroll_lines, MIN_MOUSE_SCROLL_LINES);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn other_sections_are_not_ours_to_judge() {
        let path = written(
            "sections",
            "[agent]\nmax_output_bytes = 1024\n\n[ui]\nscrollbar = false\n",
        );
        let (config, warnings) = UiConfig::load(&path);
        assert!(!config.scrollbar);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn output_rows_follow_the_tool() {
        let cases = [
            ("bash", 5),
            ("powershell", 5),
            // A list of hits reads like grep; a listing the user asked for reads like read.
            ("find", 15),
            ("ls", 0),
            ("codemode", 10),
            ("edit", 10),
            // An extension's tool still renders, at the catch-all length.
            ("browser_navigate", 10),
        ];
        for (tool, rows) in cases {
            assert_eq!(ToolOutputLines::DEFAULT.get(tool), rows, "{tool}");
        }
    }

    #[test]
    fn flash_duration_is_milliseconds() {
        let config = UiConfig::default();
        assert_eq!(config.flash_duration(), Duration::from_millis(1500));
    }
}
