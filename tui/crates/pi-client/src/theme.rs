#[cfg(test)]
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use crate::appearance;
use crate::styled::SpanColor;
use arc_swap::ArcSwap;
use pi_highlight::SegmentColor;
use pi_providers::ThinkingConfig;
use pi_storage::StateDir;
use ratatui::style::{Color, Modifier, Style};
use serde::Deserialize;
use syntect::highlighting::{
    Color as SynColor, FontStyle, ScopeSelectors, StyleModifier, ThemeItem, ThemeSettings,
};

const DEFAULT_THEME: &str = "ayu_dark";
const BUNDLED_DEFAULT_THEME_LOADS: &str = "the bundled default theme must parse";
const THEMES_DIR: &str = "themes";
const RESERVED_KEYS: &[&str] = &["palette", "ui", "inherits"];

const HELIX_TO_TEXTMATE: &[(&str, &str)] = &[
    ("comment", "comment, comment punctuation.definition.comment"),
    (
        "comment.line",
        "comment.line, comment.line punctuation.definition.comment",
    ),
    (
        "comment.block",
        "comment.block, comment.block punctuation.definition.comment",
    ),
    (
        "comment.line.documentation",
        "comment.line.documentation, comment.line.documentation punctuation.definition.comment",
    ),
    (
        "comment.block.documentation",
        "comment.block.documentation, comment.block.documentation punctuation.definition.comment",
    ),
    ("string", "string, string punctuation.definition.string"),
    (
        "string.regexp",
        "string.regexp, string.regexp punctuation.definition.string",
    ),
    (
        "string.special",
        "string.special, string.quoted.single punctuation.definition.string, string.quoted.double.raw punctuation.definition.string",
    ),
    ("function", "entity.name.function, variable.function"),
    ("function.builtin", "support.function"),
    (
        "function.call",
        "entity.name.function, variable.function, support.function",
    ),
    (
        "function.macro",
        "entity.name.function.macro, support.macro",
    ),
    (
        "function.method",
        "entity.name.function, meta.function-call",
    ),
    ("constructor", "entity.name.function.constructor"),
    (
        "type",
        "entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, entity.name.union, entity.name.impl, support.type, support.class, meta.generic",
    ),
    ("type.builtin", "support.type, storage.type.primitive"),
    ("type.enum.variant", "entity.name.type.enum"),
    ("tag", "entity.name.tag"),
    ("tag.attribute", "entity.other.attribute-name"),
    ("tag.delimiter", "punctuation.definition.tag"),
    ("variable", "variable.other"),
    ("variable.builtin", "variable.language"),
    ("variable.parameter", "variable.parameter"),
    (
        "variable.other.member",
        "variable.other.member, variable.other.property",
    ),
    (
        "constant",
        "constant, variable.other.constant, entity.name.constant",
    ),
    ("constant.builtin", "constant.language"),
    (
        "constant.builtin.boolean",
        "constant.language.boolean, constant.language",
    ),
    (
        "constant.character.escape",
        "constant.character.escape, constant.character.escaped",
    ),
    (
        "keyword.storage.type",
        "storage.type, keyword.declaration, keyword.declaration.function, keyword.declaration.class, keyword.declaration.struct, keyword.declaration.enum, keyword.declaration.trait, keyword.declaration.impl",
    ),
    ("keyword.storage.modifier", "storage.modifier"),
    (
        "keyword.function",
        "keyword.declaration.function, storage.type.function",
    ),
    (
        "keyword.control.import",
        "keyword.control.import, keyword.other",
    ),
    ("keyword.return", "keyword.control.return, keyword.control"),
    ("keyword.directive", "meta.preprocessor"),
    ("keyword.control.exception", "keyword.control.exception"),
    ("punctuation", "punctuation, punctuation.accessor.dot"),
    (
        "punctuation.special",
        "punctuation.section.embedded, punctuation.section.interpolation, punctuation.separator.namespace, punctuation.accessor",
    ),
    ("label", "entity.name.label, storage.modifier.lifetime"),
    (
        "attribute",
        "entity.other.attribute-name, meta.annotation, variable.annotation, meta.annotation punctuation.definition.annotation, meta.annotation punctuation.section.group",
    ),
    (
        "namespace",
        "entity.name.namespace, entity.name.module, meta.path",
    ),
    (
        "markup.raw",
        "markup.raw, markup.raw.inline, markup.raw.block",
    ),
    ("markup.link.url", "markup.underline.link"),
    ("operator", "keyword.operator"),
];

pub struct ThemeEntry {
    pub name: &'static str,
    pub toml: &'static str,
}

pub static BUNDLED_THEMES: &[ThemeEntry] = &[
    ThemeEntry {
        name: "ayu_dark",
        toml: include_str!("themes/ayu_dark.toml"),
    },
    ThemeEntry {
        name: "ayu_light",
        toml: include_str!("themes/ayu_light.toml"),
    },
    ThemeEntry {
        name: "ayu_mirage",
        toml: include_str!("themes/ayu_mirage.toml"),
    },
    ThemeEntry {
        name: "carbonfox",
        toml: include_str!("themes/carbonfox.toml"),
    },
    ThemeEntry {
        name: "catppuccin_frappe",
        toml: include_str!("themes/catppuccin_frappe.toml"),
    },
    ThemeEntry {
        name: "catppuccin_latte",
        toml: include_str!("themes/catppuccin_latte.toml"),
    },
    ThemeEntry {
        name: "catppuccin_macchiato",
        toml: include_str!("themes/catppuccin_macchiato.toml"),
    },
    ThemeEntry {
        name: "catppuccin_mocha",
        toml: include_str!("themes/catppuccin_mocha.toml"),
    },
    ThemeEntry {
        name: "dark_daltonized",
        toml: include_str!("themes/dark_daltonized.toml"),
    },
    ThemeEntry {
        name: "dracula",
        toml: include_str!("themes/dracula.toml"),
    },
    ThemeEntry {
        name: "everforest_dark",
        toml: include_str!("themes/everforest_dark.toml"),
    },
    ThemeEntry {
        name: "fleet_dark",
        toml: include_str!("themes/fleet_dark.toml"),
    },
    ThemeEntry {
        name: "github_dark",
        toml: include_str!("themes/github_dark.toml"),
    },
    ThemeEntry {
        name: "gruvbox",
        toml: include_str!("themes/gruvbox.toml"),
    },
    ThemeEntry {
        name: "gruvbox_light",
        toml: include_str!("themes/gruvbox_light.toml"),
    },
    ThemeEntry {
        name: "kanagawa",
        toml: include_str!("themes/kanagawa.toml"),
    },
    ThemeEntry {
        name: "kanagawa_ink",
        toml: include_str!("themes/kanagawa_ink.toml"),
    },
    ThemeEntry {
        name: "kanagawa_plum",
        toml: include_str!("themes/kanagawa_plum.toml"),
    },
    ThemeEntry {
        name: "material_darker",
        toml: include_str!("themes/material_darker.toml"),
    },
    ThemeEntry {
        name: "monokai_pro",
        toml: include_str!("themes/monokai_pro.toml"),
    },
    ThemeEntry {
        name: "night_owl",
        toml: include_str!("themes/night_owl.toml"),
    },
    ThemeEntry {
        name: "nightfox",
        toml: include_str!("themes/nightfox.toml"),
    },
    ThemeEntry {
        name: "nord",
        toml: include_str!("themes/nord.toml"),
    },
    ThemeEntry {
        name: "onedark",
        toml: include_str!("themes/onedark.toml"),
    },
    ThemeEntry {
        name: "rose_pine",
        toml: include_str!("themes/rose_pine.toml"),
    },
    ThemeEntry {
        name: "rose_pine_dawn",
        toml: include_str!("themes/rose_pine_dawn.toml"),
    },
    ThemeEntry {
        name: "rose_pine_midnight",
        toml: include_str!("themes/rose_pine_midnight.toml"),
    },
    ThemeEntry {
        name: "rose_pine_moon",
        toml: include_str!("themes/rose_pine_moon.toml"),
    },
    ThemeEntry {
        name: "solarized_dark",
        toml: include_str!("themes/solarized_dark.toml"),
    },
    ThemeEntry {
        name: "solarized_light",
        toml: include_str!("themes/solarized_light.toml"),
    },
    ThemeEntry {
        name: "system",
        toml: include_str!("themes/system.toml"),
    },
    ThemeEntry {
        name: "tokyonight",
        toml: include_str!("themes/tokyonight.toml"),
    },
    ThemeEntry {
        name: "vscode_dark_plus",
        toml: include_str!("themes/vscode_dark_plus.toml"),
    },
    ThemeEntry {
        name: "zenburn",
        toml: include_str!("themes/zenburn.toml"),
    },
];

/// The theme a client with no `ui.theme` starts on: the user's saved pick, or the bundled default.
/// `/theme` persists a pick and `[ui] theme` overrides it, so this is what removing that override
/// returns to.
pub(crate) fn persisted() -> Theme {
    Theme::load_or_bundled(user_themes_dir().as_deref(), read_theme_name())
}

static THEME: LazyLock<ArcSwap<Theme>> = LazyLock::new(|| {
    ArcSwap::from_pointee(Theme::load_or_bundled(
        user_themes_dir().as_deref(),
        read_theme_name(),
    ))
});

static GENERATION: AtomicU64 = AtomicU64::new(0);

// The theme a test installed, for that test's thread alone. The suite runs tests in parallel in one
// process: a test that paints under its own palette would otherwise repaint every render its neighbours
// make while it runs, and leave the palette behind for the ones that start later. A thread that
// installed none reads the process theme, which is what the client does.
#[cfg(test)]
thread_local! {
    static TEST_THEME: RefCell<Option<(Arc<Theme>, u64)>> = const { RefCell::new(None) };
}

#[cfg(test)]
static TEST_GENERATION: AtomicU64 = AtomicU64::new(1);

// The same rule for the window's colour: `ui.background` is a process-wide setting, and a test that
// changes it would recolour a test drawing beside it — a band blended over another test's field. A test
// that set none reads the process setting, which is what the client does.
#[cfg(test)]
thread_local! {
    static TEST_WINDOW_BACKGROUND: Cell<Option<WindowBackground>> = const { Cell::new(None) };
}

pub fn current() -> Arc<Theme> {
    #[cfg(test)]
    if let Some((theme, _)) = test_theme() {
        return theme;
    }
    THEME.load_full()
}

pub fn set(theme: Theme) {
    // Order matters: install colors before bumping the counter, otherwise a
    // reader could see the new generation but bake with the old palette.
    #[cfg(test)]
    {
        install_for_this_thread(theme);
    }
    #[cfg(not(test))]
    {
        THEME.store(Arc::new(theme));
        crate::highlight::refresh_syntax_theme();
        GENERATION.fetch_add(1, Ordering::Release);
    }
}

/// Renders what is already on screen again under the palette that is installed, without a new theme.
/// `ui.background` is exactly that case: a colour behind every band, and a band's cached shade was
/// blended with the one before.
pub(crate) fn rebuild() {
    set((*current()).clone());
}

pub fn generation() -> u64 {
    #[cfg(test)]
    if let Some((_, generation)) = test_theme() {
        return generation;
    }
    GENERATION.load(Ordering::Acquire)
}

#[cfg(test)]
fn test_theme() -> Option<(Arc<Theme>, u64)> {
    TEST_THEME.with(|slot| slot.borrow().clone())
}

/// A test's `set`: the palette lands in this thread's slots, in the client and in the highlighter, and
/// the process theme is left exactly as it was.
#[cfg(test)]
fn install_for_this_thread(theme: Theme) {
    let generation = TEST_GENERATION.fetch_add(1, Ordering::Relaxed);
    crate::highlight::install_syntax_theme(&theme);
    TEST_THEME.with(|slot| *slot.borrow_mut() = Some((Arc::new(theme), generation)));
}

/// What the window's own cells are painted with, which is the `[ui] background` setting: a TUI that
/// paints its own rectangle is a TUI whose transparency, blur and palette are not the user's any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WindowBackground {
    /// The terminal's own background, unless the theme names one of its own. The default, and what pi's
    /// TUI does.
    #[default]
    Auto,
    /// The theme's palette background, painted: what this client did before the knob existed, and what a
    /// theme that depends on its own colour wants.
    Theme,
    /// One colour, whatever the theme says.
    Color(Color),
}

static WINDOW_BACKGROUND: LazyLock<ArcSwap<WindowBackground>> =
    LazyLock::new(|| ArcSwap::from_pointee(WindowBackground::Auto));

/// The `ui.background` in force: this thread's in a test, the process's in a client.
fn window_background_mode() -> WindowBackground {
    #[cfg(test)]
    if let Some(choice) = TEST_WINDOW_BACKGROUND.with(|slot| slot.get()) {
        return choice;
    }
    **WINDOW_BACKGROUND.load()
}

/// The colour the window's own cells fall back to. Read where the root is painted and inside the panels
/// that would otherwise carry a theme's rectangle over it.
pub fn background() -> Color {
    window_background_of(&current())
}

/// [`background`] for a palette the caller holds. Installing one reads its own styles from that palette,
/// not from whatever `current()` still names while the install is half done — which is why `background`
/// takes the theme where every other named style does.
fn window_background_of(theme: &Theme) -> Color {
    match window_background_mode() {
        WindowBackground::Auto => theme.window_background(),
        WindowBackground::Theme => theme.background,
        WindowBackground::Color(color) => color,
    }
}

/// A message band — a tool row's, or a user message's — blended with the field it is drawn on.
///
/// A terminal has no alpha in its text attributes, so `ui.band_opacity = 95` is arithmetic rather than
/// a terminal feature: the theme's band colour arrives at 95% and the field behind it at 5%. The field
/// is [`background()`], so the result is a shade of whatever is really there — the theme's palette
/// colour on a painted window, the terminal's own on a transparent one. A field that cannot be read as
/// a colour (a palette index, or a terminal that never answered the probe) keeps the theme's colour
/// exactly: an unblended band is the theme's intent, a guess is not.
pub fn band(style: Style, percent: Option<u8>) -> Style {
    let Some(band) = style.bg.and_then(as_rgb) else {
        return style;
    };
    // Naming no percentage leaves it to the field: the theme's colour in full where the client paints the
    // window, and a blend of it with the terminal's own background where that background is the field.
    let percent = percent.unwrap_or(if window_is_painted() {
        100
    } else {
        pi_config::BAND_OPACITY_ON_TERMINALS_FIELD
    });
    if percent >= 100 {
        return style;
    }
    let Some(field) = field_rgb() else {
        return style;
    };
    let weight = f32::from(percent) / 100.0;
    let mix = |band: u8, field: u8| {
        (f32::from(band) * weight + f32::from(field) * (1.0 - weight)).round() as u8
    };
    Style {
        bg: Some(Color::Rgb(
            mix(band.0, field.0),
            mix(band.1, field.1),
            mix(band.2, field.2),
        )),
        ..style
    }
}

/// Whether the window's own cells paint a colour. `false` means the terminal's background is what the user
/// sees there, and a band drawn on it is a shade of that background rather than of the theme's.
pub fn window_is_painted() -> bool {
    background() != Color::Reset
}

/// The colour actually behind a band: the window's, or the terminal's when the window is the terminal's.
fn field_rgb() -> Option<(u8, u8, u8)> {
    match background() {
        Color::Reset => appearance::background_rgb(),
        color => as_rgb(color),
    }
}

fn as_rgb(color: Color) -> Option<(u8, u8, u8)> {
    match color {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    }
}

/// Applies the user's `[ui] background`, returning the line to show when it is a colour nothing can read.
/// A theme switch later in the session does not undo it: this is the user's choice, not the theme's.
pub(crate) fn set_window_background(choice: &pi_config::BackgroundChoice) -> Option<String> {
    let (window, warning) = match choice {
        pi_config::BackgroundChoice::Auto => (WindowBackground::Auto, None),
        pi_config::BackgroundChoice::Theme => (WindowBackground::Theme, None),
        pi_config::BackgroundChoice::Color(spec) => match parse_color(spec) {
            Some(color) => (WindowBackground::Color(color), None),
            None => (
                WindowBackground::Auto,
                Some(format!(
                    "ui.background: `{spec}` is not a colour (a hex value, a palette index, a name or `terminal`)"
                )),
            ),
        },
    };
    #[cfg(test)]
    TEST_WINDOW_BACKGROUND.with(|slot| slot.set(Some(window)));
    #[cfg(not(test))]
    WINDOW_BACKGROUND.store(Arc::new(window));
    warning
}

pub fn load_by_name(name: &str) -> Result<Theme, String> {
    load_from(user_themes_dir().as_deref(), name)
}

fn load_from(user_dir: Option<&Path>, name: &str) -> Result<Theme, String> {
    let theme = if let Some(path) = user_dir.map(|dir| dir.join(format!("{name}.toml")))
        && path.is_file()
        && let Ok(toml) = std::fs::read_to_string(&path)
    {
        Theme::from_toml(&toml).map_err(|e| format!("{}: {e}", path.display()))
    } else {
        BUNDLED_THEMES
            .iter()
            .find(|e| e.name == name)
            .map(|e| Theme::from_toml(e.toml))
            .unwrap_or_else(|| Err(format!("unknown theme: {name}")))
    }?;
    Ok(Theme {
        name: name.to_owned(),
        ..theme
    })
}

fn user_themes_dir() -> Option<PathBuf> {
    pi_storage::paths::config_dir()
        .ok()
        .map(|dir| dir.join(THEMES_DIR))
}

pub fn all_theme_names() -> Vec<String> {
    let user_names = user_themes_dir()
        .into_iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "toml" {
                return None;
            }
            Some(path.file_stem()?.to_str()?.to_owned())
        });
    merge_theme_names(user_names)
}

fn merge_theme_names(user_names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = BUNDLED_THEMES.iter().map(|e| e.name.to_owned()).collect();
    names.extend(user_names);
    names.sort_unstable();
    names.dedup();
    names
}

pub fn persist_theme(name: &str) {
    if let Ok(dir) = StateDir::resolve() {
        pi_storage::theme::persist_theme_name(&dir, name);
    }
}

fn read_theme_name() -> Option<String> {
    let dir = StateDir::resolve().ok()?;
    pi_storage::theme::read_theme_name(&dir)
}

pub fn current_theme_name() -> String {
    current().name.clone()
}

/// One list of names feeds both the span lookup and what Lua sees, so a name a
/// plugin can write in a span is always one it can look up too.
macro_rules! named_styles {
    ($t:ident => { $($($name:literal)|+ => $style:expr),+ $(,)? }) => {
        pub const STYLE_NAMES: &[&str] = &[$($($name),+),+];

        pub fn style_by_name(name: &str) -> Style {
            let $t = current();
            match name {
                $($($name)|+ => $style,)+
                _ => Style::default(),
            }
        }

        /// The same lookup on a theme the caller already holds. Installing a palette reads its styles
        /// from the palette itself, not from whatever `current()` says while it is being installed.
        pub(crate) fn style_in(theme: &Theme, name: &str) -> Style {
            let $t = theme;
            match name {
                $($($name)|+ => $style,)+
                _ => Style::default(),
            }
        }
    };
}

named_styles!(t => {
    "dim" | "tool_dim" => t.tool_dim,
    "path" | "tool_path" => t.tool_path,
    "tool" => t.tool,
    "tool_prefix" => t.tool_prefix,
    "tool_success" => t.tool_success,
    "tool_error" => t.tool_error,
    "tool_annotation" => t.tool_annotation,
    "spinner" => t.spinner,
    "thinking" => t.thinking,
    "user_bg" => t.user_bg,
    "user_text" => t.user_text,
    "error" => t.error,
    "bold" => t.bold,
    "italic" => t.italic,
    "bold_italic" => t.bold_italic,
    "inline_code" => t.inline_code,
    "strikethrough" => t.strikethrough,
    "heading" => t.heading,
    "list_marker" => t.list_marker,
    "horizontal_rule" => t.horizontal_rule,
    "code_gutter" => t.code_gutter,
    "table_border" => t.table_border,
    "keyword" | "index_keyword" => t.index_keyword,
    "section" | "index_section" => t.index_section,
    "line_nr" | "index_line_nr" => t.index_line_nr,
    "diff_old" => t.diff_old,
    "diff_new" => t.diff_new,
    "diff_old_sign" => t.diff_old_sign,
    "diff_new_sign" => t.diff_new_sign,
    "diff_line_nr" => t.diff_line_nr,
    "diff_old_line_nr" => t.diff_old_line_nr,
    "diff_new_line_nr" => t.diff_new_line_nr,
    "item" => t.item,
    "item_desc" => t.item_desc,
    "item_selected" | "selected" => t.item_selected,
    "item_match" | "match" => t.item_match,
    "item_match_selected" | "match_selected" => t.item_match_selected,
    "cursor" => t.cursor,
    "background" => Style::new().bg(window_background_of(&t)),
    "foreground" => Style::new().fg(t.foreground),
    "accent" => t.accent,
    "shell_prefix" => t.shell_prefix,
    "active" => t.active,
    "keybind_key" => t.keybind_key,
    "keybind_desc" => t.keybind_desc,
    "keybind_section" => t.keybind_section,
    "success" | "todo_completed" => t.todo_completed,
    "warning" | "todo_in_progress" => t.todo_in_progress,
    "todo_pending" | "pending" => t.todo_pending,
    "todo_cancelled" | "cancelled" => t.todo_cancelled,
});

#[derive(Debug, Clone)]
pub struct Theme {
    name: String,
    /// The theme's own window colour: `[ui] background` when it names one, else the palette's
    /// `background`. What is *painted* is [`background`], which lets the user's config and the terminal
    /// have the last word.
    pub background: Color,
    /// The theme named that colour itself (`[ui] background`), rather than inheriting the palette entry
    /// every theme carries for blending. A theme that says so wants its window painted; one that does not
    /// leaves the terminal's own background alone, which is what pi's TUI does.
    pub declares_background: bool,
    pub foreground: Color,

    pub user: Style,
    pub user_bg: Style,
    pub user_text: Style,
    pub assistant: Style,
    pub assistant_prefix: Style,
    pub thinking: Style,
    pub tool_bg: Style,
    pub tool: Style,
    pub tool_path: Style,
    pub tool_annotation: Style,
    pub tool_prefix: Style,
    pub tool_success: Style,
    pub tool_error: Style,
    pub tool_dim: Style,
    pub error: Style,
    pub status_dim: Style,
    pub bold: Style,
    pub italic: Style,
    pub bold_italic: Style,
    pub inline_code: Style,
    pub code_block: Style,
    pub code_gutter: Style,
    pub strikethrough: Style,
    pub heading: Style,
    pub list_marker: Style,
    pub horizontal_rule: Style,
    pub table_border: Style,
    pub diff_old: Style,
    pub diff_new: Style,
    pub diff_old_sign: Style,
    pub diff_new_sign: Style,
    pub diff_old_emphasis: Style,
    pub diff_new_emphasis: Style,
    pub diff_line_nr: Style,
    pub diff_old_line_nr: Style,
    pub diff_new_line_nr: Style,
    pub todo_completed: Style,
    pub todo_in_progress: Style,
    pub todo_pending: Style,
    pub todo_cancelled: Style,
    pub item_selected: Style,
    pub item: Style,
    pub item_desc: Style,
    pub item_match: Style,
    pub item_match_selected: Style,
    pub panel_border: Style,
    pub panel_title: Style,
    pub cursor: Style,
    pub input_border: Style,
    pub accent: Style,
    pub active: Style,
    pub keybind_key: Style,
    pub keybind_desc: Style,
    pub keybind_section: Style,
    pub mode_build: Color,
    pub mode_read_only: Color,
    pub mode_bash: Color,
    pub mode_poteto: Color,
    pub mode_wayfinder: Color,
    /// The composer frame's colour on each rung of pi's thinking ladder, in
    /// [`ThinkingConfig::LADDER`]'s order: off, minimal, low, medium, high, xhigh, max. The frame is the
    /// composer's own signal, as pi's editor border is, so a glance says what the next call reasons with.
    pub thinking_ramp: [Color; 7],
    pub status_notice: Style,
    pub status_retry_error: Style,
    pub status_retry_info: Style,
    pub input_placeholder: Style,
    pub queue_delete: Style,
    pub timestamp: Style,
    pub spinner: Style,
    pub index_section: Style,
    pub index_line_nr: Style,
    pub index_keyword: Style,
    pub shell_prefix: Style,
    pub scrollbar_thumb: Style,

    pub syntax: syntect::highlighting::Theme,
}

#[derive(Deserialize)]
struct StyleDef {
    fg: Option<String>,
    bg: Option<String>,
    #[serde(default)]
    modifiers: Vec<String>,
}

fn helix_to_textmate_scope(key: &str) -> &str {
    for &(helix, tm) in HELIX_TO_TEXTMATE {
        if key == helix {
            return tm;
        }
    }
    key
}

/// The names that ask for the terminal's own colour rather than a paint. `default` is pi's and helix's
/// spelling and the one a theme file should use; the other two are what people reach for, and refusing
/// them would be pedantry about a word that cannot be confused with a palette name.
const TRANSPARENT_NAMES: &[&str] = &["default", "transparent", "terminal"];

fn parse_color(s: &str) -> Option<Color> {
    if TRANSPARENT_NAMES.contains(&s) {
        // The one place `default` becomes a ratatui colour: everything downstream (`Color::Reset`) means
        // "whatever the terminal already has", which is what a transparent window is.
        return Some(Color::Reset);
    }
    SegmentColor::parse(s).map(to_color)
}

/// Named variants beat `Indexed(0..=7)` because terminals treat the bold
/// attribute differently for the two, and ANSI themes expect named behaviour.
fn indexed_to_color(i: u8) -> Color {
    match i {
        0 => Color::Black,
        1 => Color::Red,
        2 => Color::Green,
        3 => Color::Yellow,
        4 => Color::Blue,
        5 => Color::Magenta,
        6 => Color::Cyan,
        7 => Color::Gray,
        8 => Color::DarkGray,
        9 => Color::LightRed,
        10 => Color::LightGreen,
        11 => Color::LightYellow,
        12 => Color::LightBlue,
        13 => Color::LightMagenta,
        14 => Color::LightCyan,
        15 => Color::White,
        n => Color::Indexed(n),
    }
}

fn parse_syn_color(s: &str, palette: &HashMap<String, String>) -> Option<SynColor> {
    let resolved = if s.starts_with('#') {
        s
    } else {
        palette.get(s).map(String::as_str).unwrap_or(s)
    };
    SegmentColor::parse(resolved).map(SegmentColor::to_syntect)
}

/// The highlighter speaks [`SegmentColor`], ratatui speaks [`Color`]. Anything
/// the terminal resolves itself (named, indexed, reset) crosses over as a
/// palette index so it stays symbolic.
pub(crate) fn segment_color(c: Color) -> SegmentColor {
    match c {
        Color::Rgb(r, g, b) => SegmentColor::Rgb((r, g, b)),
        Color::Indexed(i) => SegmentColor::Ansi(i),
        Color::Reset => SegmentColor::Default,
        Color::Black => SegmentColor::Ansi(0),
        Color::Red => SegmentColor::Ansi(1),
        Color::Green => SegmentColor::Ansi(2),
        Color::Yellow => SegmentColor::Ansi(3),
        Color::Blue => SegmentColor::Ansi(4),
        Color::Magenta => SegmentColor::Ansi(5),
        Color::Cyan => SegmentColor::Ansi(6),
        Color::Gray => SegmentColor::Ansi(7),
        Color::DarkGray => SegmentColor::Ansi(8),
        Color::LightRed => SegmentColor::Ansi(9),
        Color::LightGreen => SegmentColor::Ansi(10),
        Color::LightYellow => SegmentColor::Ansi(11),
        Color::LightBlue => SegmentColor::Ansi(12),
        Color::LightMagenta => SegmentColor::Ansi(13),
        Color::LightCyan => SegmentColor::Ansi(14),
        Color::White => SegmentColor::Ansi(15),
    }
}

/// Inverse of [`segment_color`]. `Default` becomes [`Color::Reset`] rather
/// than a guess, so the terminal keeps deciding.
pub(crate) fn to_color(c: SegmentColor) -> Color {
    match c {
        SegmentColor::Rgb((r, g, b)) => Color::Rgb(r, g, b),
        SegmentColor::Ansi(i) => indexed_to_color(i),
        SegmentColor::Default => Color::Reset,
    }
}

/// Plugin spans speak [`SpanColor`] because their crate is a wire format that
/// must not pull in the highlighter. Both types are foreign here, so the
/// orphan rule rules out a `From` impl.
pub(crate) fn segment_color_from_span(c: SpanColor) -> SegmentColor {
    match c {
        SpanColor::Rgb(rgb) => SegmentColor::Rgb(rgb),
        SpanColor::Ansi(i) => SegmentColor::Ansi(i),
        SpanColor::Default(_) => SegmentColor::Default,
    }
}

/// A segment asking for the terminal default leaves the slot unset so the
/// enclosing style still shows through, which [`Color::Reset`] would override.
pub(crate) fn segment_slot(c: SegmentColor) -> Option<Color> {
    (c != SegmentColor::Default).then(|| to_color(c))
}

pub(crate) fn segment_style(c: SegmentColor) -> Style {
    segment_slot(c).map_or(Style::new(), |c| Style::new().fg(c))
}

fn resolve_color(name: &str, palette: &HashMap<String, Color>) -> Option<Color> {
    palette.get(name).copied().or_else(|| parse_color(name))
}

fn resolve_modifier(name: &str) -> Modifier {
    match name {
        "bold" => Modifier::BOLD,
        "italic" => Modifier::ITALIC,
        "underlined" => Modifier::UNDERLINED,
        "crossed_out" => Modifier::CROSSED_OUT,
        "dim" => Modifier::DIM,
        "reversed" => Modifier::REVERSED,
        _ => Modifier::empty(),
    }
}

fn resolve_style(def: &StyleDef, palette: &HashMap<String, Color>) -> Style {
    let mut style = Style::new();
    if let Some(fg) = def.fg.as_ref().and_then(|n| resolve_color(n, palette)) {
        style = style.fg(fg);
    }
    if let Some(bg) = def.bg.as_ref().and_then(|n| resolve_color(n, palette)) {
        style = style.bg(bg);
    }
    for m in &def.modifiers {
        style = style.add_modifier(resolve_modifier(m));
    }
    style
}

fn scope_fg(
    full_table: &toml::Table,
    palette: &HashMap<String, Color>,
    scope: &str,
) -> Option<Color> {
    let table = full_table.get(scope)?.as_table()?;
    resolve_color(table.get("fg")?.as_str()?, palette)
}

fn resolve_font_style(modifiers: &[String]) -> FontStyle {
    let mut fs = FontStyle::empty();
    for m in modifiers {
        match m.as_str() {
            "bold" => fs |= FontStyle::BOLD,
            "italic" => fs |= FontStyle::ITALIC,
            "underlined" => fs |= FontStyle::UNDERLINE,
            _ => {}
        }
    }
    fs
}

fn style_def_to_syn(def: &StyleDef, raw_palette: &HashMap<String, String>) -> StyleModifier {
    let has_color = def.fg.is_some() || def.bg.is_some();
    StyleModifier {
        foreground: def
            .fg
            .as_ref()
            .and_then(|n| parse_syn_color(n, raw_palette)),
        background: def
            .bg
            .as_ref()
            .and_then(|n| parse_syn_color(n, raw_palette)),
        font_style: if def.modifiers.is_empty() {
            if has_color {
                Some(FontStyle::empty())
            } else {
                None
            }
        } else {
            Some(resolve_font_style(&def.modifiers))
        },
    }
}

fn build_syntax_theme(
    toml_table: &toml::Table,
    raw_palette: &HashMap<String, String>,
) -> syntect::highlighting::Theme {
    let fg = parse_syn_color("foreground", raw_palette);
    let bg = parse_syn_color("background", raw_palette);

    let settings = ThemeSettings {
        foreground: fg,
        background: bg,
        caret: fg,
        line_highlight: parse_syn_color("current_line", raw_palette)
            .or_else(|| parse_syn_color("selection", raw_palette)),
        selection: parse_syn_color("selection", raw_palette)
            .or_else(|| parse_syn_color("current_line", raw_palette)),
        ..Default::default()
    };

    let mut scopes = Vec::new();

    for (key, value) in toml_table {
        if RESERVED_KEYS.contains(&key.as_str()) || key.starts_with("ui.") {
            continue;
        }

        let Some(table) = value.as_table() else {
            continue;
        };

        let def: StyleDef = match toml::Value::Table(table.clone()).try_into() {
            Ok(d) => d,
            Err(_) => continue,
        };

        let tm_scope = helix_to_textmate_scope(key);

        let Ok(scope) = tm_scope.parse::<ScopeSelectors>() else {
            continue;
        };

        scopes.push(ThemeItem {
            scope,
            style: style_def_to_syn(&def, raw_palette),
        });
    }

    syntect::highlighting::Theme {
        name: None,
        author: None,
        settings,
        scopes,
    }
}

impl Theme {
    /// The window colour this theme asks for when nobody overrides it: the one it named itself, else the
    /// terminal's own. A theme carrying only a palette `background` asked for a blending colour, not for a
    /// rectangle around every cell.
    pub fn window_background(&self) -> Color {
        if self.declares_background {
            self.background
        } else {
            Color::Reset
        }
    }

    /// The composer frame's colour for a level. `Adaptive` has no rung on pi's ladder, so it shows the
    /// off colour until a level names itself.
    pub fn thinking_border(&self, level: ThinkingConfig) -> Color {
        self.thinking_ramp[level.ladder_index().unwrap_or(0)]
    }

    pub(crate) fn from_toml(toml_str: &str) -> Result<Self, String> {
        let full_table: toml::Table = toml::from_str(toml_str).map_err(|e| e.to_string())?;

        let raw_palette: HashMap<String, String> = full_table
            .get("palette")
            .and_then(|v| v.as_table())
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                    .collect()
            })
            .unwrap_or_default();

        let palette: HashMap<String, Color> = raw_palette
            .iter()
            .filter_map(|(k, v)| parse_color(v).map(|c| (k.clone(), c)))
            .collect();

        let ui: HashMap<String, StyleDef> = full_table
            .get("ui")
            .and_then(|v| v.as_table())
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| {
                        let def: StyleDef = v.clone().try_into().ok()?;
                        Some((k.clone(), def))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let style = |key: &str| -> Style {
            ui.get(key)
                .map(|d| resolve_style(d, &palette))
                .unwrap_or_default()
        };
        let style_or = |key: &str, fallback: &str| -> Style { style(fallback).patch(style(key)) };

        let derived_color = |ui_key: &str, scopes: &[&str]| -> Color {
            if let Some(c) = palette.get(ui_key) {
                return *c;
            }
            for scope in scopes {
                if let Some(c) = scope_fg(&full_table, &palette, scope) {
                    return c;
                }
            }
            Color::Reset
        };

        let palette_color = |key: &str, seeds: &[&str]| -> Color {
            if let Some(c) = palette.get(key) {
                return *c;
            }
            seeds
                .iter()
                .find_map(|seed| palette.get(*seed).copied())
                .unwrap_or(Color::Reset)
        };

        let derived_style = |ui_key: &str, scopes: &[&str], mods: Modifier| -> Style {
            if let Some(d) = ui.get(ui_key) {
                return resolve_style(d, &palette);
            }
            for scope in scopes {
                if let Some(c) = scope_fg(&full_table, &palette, scope) {
                    return Style::new().fg(c).add_modifier(mods);
                }
            }
            Style::default()
        };

        let syntax = build_syntax_theme(&full_table, &raw_palette);

        let color = |key: &str| -> Color { palette.get(key).copied().unwrap_or(Color::Reset) };

        // A theme's window is its own to name, and `[ui] background` is how it says so: `bg = "default"`
        // is a window it leaves to the terminal. Without it the palette's `background` is the window
        // colour every theme carries (it is also what code blocks blend toward), so the theme is taken to
        // want it painted — a `[palette] background` alone is a colour, not a decision about the window.
        let declared = ui
            .get("background")
            .and_then(|def| def.bg.as_ref())
            .and_then(|name| resolve_color(name, &palette));

        let bold_style = derived_style(
            "bold",
            &["markup.bold", "variable.parameter"],
            Modifier::BOLD,
        );

        // The composer frame's rungs. A theme names a rung in `[palette]` when it wants a colour of its
        // own (`thinking_max = "#ff5555"`); the rest come from the palette names every bundled theme
        // carries, so the ramp runs grey → slate → teal → violet → pink → red → orange without a table in
        // 34 theme files. A theme with fewer hues than rungs repeats one, which is the most its palette
        // can say; naming a rung is how its author says more.
        let thinking_rung = |key: &str, seeds: &[&str]| -> Color {
            if let Some(c) = palette.get(key) {
                return *c;
            }
            seeds
                .iter()
                .find_map(|seed| palette.get(*seed).copied())
                .unwrap_or_else(|| color("foreground"))
        };
        let thinking_border = [
            thinking_rung("thinking_off", &["comment", "foreground"]),
            thinking_rung("thinking_minimal", &["comment_lighter", "blue", "purple"]),
            thinking_rung("thinking_low", &["cyan", "blue", "purple"]),
            thinking_rung("thinking_medium", &["purple", "blue", "pink"]),
            thinking_rung("thinking_high", &["pink", "purple", "red"]),
            thinking_rung("thinking_xhigh", &["red", "pink", "orange"]),
            thinking_rung("thinking_max", &["orange", "red", "yellow"]),
        ];

        // The pickers and plugins paint their own carets with `cursor`, so a
        // theme that leaves it unset still gets a visible one.
        let cursor = match style("cursor") {
            s if s == Style::default() => Style::new().reversed(),
            s => s,
        };

        Ok(Self {
            name: String::new(),
            background: declared.unwrap_or_else(|| color("background")),
            declares_background: declared.is_some(),
            foreground: color("foreground"),

            user: style("user"),
            user_bg: style("user_bg"),
            user_text: style_or("user_text", "assistant"),
            assistant: style("assistant"),
            assistant_prefix: style("assistant_prefix"),
            thinking: brighten_toward(
                style("thinking"),
                color("comment"),
                color("foreground"),
                0.3,
            ),
            tool_bg: style("tool_bg"),
            tool: style("tool"),
            tool_path: style("tool_path"),
            tool_annotation: style("tool_annotation"),
            tool_prefix: style("tool_prefix"),
            tool_success: style("tool_success"),
            tool_error: style("tool_error"),
            tool_dim: style("tool_dim"),
            error: style("error"),
            status_dim: style("status_dim"),
            bold: bold_style,
            italic: ui
                .get("italic")
                .map(|d| resolve_style(d, &palette))
                .unwrap_or_else(|| Style::default().add_modifier(Modifier::ITALIC)),
            bold_italic: ui
                .get("bold_italic")
                .map(|d| resolve_style(d, &palette))
                .unwrap_or_else(|| bold_style.add_modifier(Modifier::ITALIC)),
            inline_code: derived_style(
                "inline_code",
                &["function.call", "function"],
                Modifier::empty(),
            ),
            code_block: style("code_block"),
            code_gutter: derived_style(
                "code_gutter",
                &["variable.parameter", "string"],
                Modifier::empty(),
            ),
            strikethrough: style("strikethrough"),
            heading: derived_style(
                "heading",
                &["keyword.storage.type", "keyword"],
                Modifier::BOLD,
            ),
            list_marker: derived_style(
                "list_marker",
                &["keyword.storage.type", "keyword"],
                Modifier::empty(),
            ),
            horizontal_rule: style("horizontal_rule"),
            table_border: style("table_border"),
            diff_old: style("diff_old"),
            diff_new: style("diff_new"),
            diff_old_sign: style_or("diff_old_sign", "diff_old"),
            diff_new_sign: style_or("diff_new_sign", "diff_new"),
            diff_old_emphasis: style("diff_old_emphasis"),
            diff_new_emphasis: style("diff_new_emphasis"),
            diff_line_nr: style("diff_line_nr"),
            diff_old_line_nr: style_or("diff_old_line_nr", "diff_line_nr"),
            diff_new_line_nr: style_or("diff_new_line_nr", "diff_line_nr"),
            todo_completed: style("todo_completed"),
            todo_in_progress: style("todo_in_progress"),
            todo_pending: style("todo_pending"),
            todo_cancelled: style("todo_cancelled"),
            item_selected: style("item_selected"),
            item: style("item"),
            item_desc: style("item_desc"),
            item_match: {
                let s = style("item_match");
                if s == Style::default() {
                    style("item")
                        .fg(style("accent").fg.unwrap_or_default())
                        .add_modifier(Modifier::BOLD)
                } else {
                    s
                }
            },
            item_match_selected: {
                let s = style("item_match_selected");
                if s == Style::default() {
                    style("item_selected")
                        .fg(style("accent").fg.unwrap_or_default())
                        .add_modifier(Modifier::BOLD)
                } else {
                    s
                }
            },
            panel_border: style("panel_border"),
            panel_title: style("panel_title"),
            cursor,
            input_border: style("input_border"),
            accent: style("accent"),
            active: {
                let s = style("active");
                if s == Style::default() {
                    style("accent")
                } else {
                    s
                }
            },
            keybind_key: style("keybind_key"),
            keybind_desc: style("keybind_desc"),
            keybind_section: style("keybind_section"),
            mode_build: derived_color("mode_build", &["keyword.storage.type", "keyword"]),
            mode_read_only: derived_color("mode_read_only", &["keyword", "keyword.storage.type"]),
            mode_bash: derived_color("mode_bash", &["function.builtin", "function"]),
            mode_poteto: palette_color("mode_poteto", &["purple", "pink"]),
            mode_wayfinder: palette_color("mode_wayfinder", &["blue", "gold", "orange", "cyan"]),
            thinking_ramp: thinking_border,
            status_notice: style("status_notice"),
            status_retry_error: style("status_retry_error"),
            status_retry_info: style("status_retry_info"),
            input_placeholder: style("input_placeholder"),
            queue_delete: style("queue_delete"),
            timestamp: style("timestamp"),
            spinner: style("spinner"),
            index_section: derived_style(
                "index_section",
                &["keyword.storage.type", "keyword"],
                Modifier::BOLD,
            ),
            index_line_nr: derived_style("index_line_nr", &["comment"], Modifier::empty()),
            index_keyword: derived_style("index_keyword", &["keyword"], Modifier::empty()),
            shell_prefix: derived_style("shell_prefix", &["string"], Modifier::BOLD),
            scrollbar_thumb: {
                // ListPicker paints highlighted rows over the scrollbar track,
                // so the thumb carries its own bg instead of inheriting row
                // backgrounds. Defaults to the window's own fg/bg colors.
                let s = style("scrollbar_thumb");
                s.fg(s.fg.unwrap_or(color("foreground")))
                    .bg(s.bg.unwrap_or(color("background")))
            },
            syntax,
        })
    }

    fn load_or_bundled(user_dir: Option<&Path>, saved_name: Option<String>) -> Self {
        saved_name
            .and_then(|name| load_from(user_dir, &name).ok())
            .or_else(|| load_from(user_dir, DEFAULT_THEME).ok())
            .unwrap_or_else(|| load_from(None, DEFAULT_THEME).expect(BUNDLED_DEFAULT_THEME_LOADS))
    }
}

pub(crate) fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)) as u8
}

/// A palette color has no numeric value to blend toward the background, so
/// those themes fall back to the terminal's own dim attribute.
pub(crate) fn dim_style(style: Style, factor: f32) -> Style {
    match (style.fg, current().background) {
        (Some(Color::Rgb(fr, fg, fb)), Color::Rgb(br, bg, bb)) => style.fg(Color::Rgb(
            lerp_u8(fr, br, factor),
            lerp_u8(fg, bg, factor),
            lerp_u8(fb, bb, factor),
        )),
        _ => style.add_modifier(Modifier::DIM),
    }
}

fn brighten_toward(style: Style, from: Color, to: Color, t: f32) -> Style {
    match (from, to) {
        (Color::Rgb(fr, fg, fb), Color::Rgb(tr, tg, tb)) => style.fg(Color::Rgb(
            lerp_u8(fr, tr, t),
            lerp_u8(fg, tg, t),
            lerp_u8(fb, tb, t),
        )),
        _ => style,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pi_highlight::UiStyle;
    use pi_providers::Effort;
    use tempfile::TempDir;
    use test_case::test_case;

    const ZENBURN: &str = "zenburn";
    const ZENBURN_BG: Color = Color::Rgb(0x3f, 0x3f, 0x3f);
    const UNKNOWN_THEME: &str = "nonexistent";
    const BROKEN_TOML: &str = "not valid {{{{";
    const BLACK_TOML: &str = "[palette]\nbackground = \"black\"";

    #[test_case(Color::Rgb(1, 2, 3), SegmentColor::Rgb((1, 2, 3)); "truecolor")]
    #[test_case(Color::Indexed(200), SegmentColor::Ansi(200); "indexed")]
    #[test_case(Color::Reset, SegmentColor::Default; "reset")]
    #[test_case(Color::LightBlue, SegmentColor::Ansi(12); "named maps to its palette index")]
    fn ratatui_colors_convert_to_segment_colors(color: Color, expected: SegmentColor) {
        assert_eq!(segment_color(color), expected);
    }

    #[test]
    fn dim_style_falls_back_to_the_dim_modifier_for_palette_colors() {
        let dimmed = dim_style(Style::new().fg(Color::Blue), 0.4);
        assert_eq!(dimmed.fg, Some(Color::Blue), "palette color stays symbolic");
        assert!(dimmed.add_modifier.contains(Modifier::DIM));
    }

    fn dracula_toml() -> &'static str {
        BUNDLED_THEMES
            .iter()
            .find(|e| e.name == "dracula")
            .expect("dracula theme must exist")
            .toml
    }

    fn dracula() -> Theme {
        Theme::from_toml(dracula_toml()).unwrap()
    }

    #[test]
    fn dracula_theme_fields() {
        let t = dracula();
        assert_eq!(t.background, Color::Rgb(0x28, 0x2a, 0x36));
        assert_eq!(t.foreground, Color::Rgb(0xf8, 0xf8, 0xf2));
        assert_eq!(t.user.fg, Some(Color::Rgb(0x8b, 0xe9, 0xfd)));
        assert_eq!(t.user_text.fg, Some(Color::Rgb(0xf8, 0xf8, 0xf2)));
        assert_eq!(t.error.fg, Some(Color::Rgb(0xff, 0x55, 0x55)));
        assert!(t.bold.add_modifier.contains(Modifier::BOLD));
        assert!(t.thinking.add_modifier.contains(Modifier::ITALIC));
        assert!(t.strikethrough.add_modifier.contains(Modifier::CROSSED_OUT));
        assert_eq!(t.diff_old.bg, Some(Color::Rgb(0x4D, 0x1F, 0x1F)));
        assert_eq!(t.diff_new.bg, Some(Color::Rgb(0x1F, 0x3D, 0x1F)));
        assert_eq!(t.input_border.fg, Some(Color::Rgb(0x62, 0x72, 0xa4)));
    }

    #[test]
    fn dracula_derivations() {
        let t = dracula();
        assert_eq!(t.mode_build, Color::Rgb(0x8b, 0xe9, 0xfd));
        assert_eq!(t.mode_read_only, Color::Rgb(0xff, 0x79, 0xc6));
        assert_eq!(t.mode_poteto, Color::Rgb(0xbd, 0x93, 0xf9));
        assert_eq!(
            t.mode_wayfinder,
            Color::Rgb(0xff, 0xb8, 0x6c),
            "dracula has no blue, so the wayfinder badge falls back to orange"
        );
        assert_ne!(t.mode_poteto, t.mode_wayfinder);
        // The frame's ramp off dracula's own palette names. It carries no `blue`, so minimal and medium
        // share purple; the rest step grey → teal → pink → red → orange.
        assert_eq!(t.thinking_ramp[0], Color::Rgb(0x62, 0x72, 0xa4));
        assert_eq!(t.thinking_ramp[1], Color::Rgb(0xbd, 0x93, 0xf9));
        assert_eq!(t.thinking_ramp[2], Color::Rgb(0x8b, 0xe9, 0xfd));
        assert_eq!(t.thinking_ramp[6], Color::Rgb(0xff, 0xb8, 0x6c));
        assert_eq!(t.heading.fg, Some(Color::Rgb(0x8b, 0xe9, 0xfd)));
        assert!(t.heading.add_modifier.contains(Modifier::BOLD));
        assert_eq!(t.inline_code.fg, Some(Color::Rgb(0x50, 0xfa, 0x7b)));
        assert_eq!(t.code_gutter.fg, Some(Color::Rgb(0xff, 0xb8, 0x6c)));
        assert_eq!(t.list_marker.fg, Some(Color::Rgb(0x8b, 0xe9, 0xfd)));
        assert_eq!(t.bold.fg, Some(Color::Rgb(0xff, 0xb8, 0x6c)));
    }

    #[test]
    fn system_theme_keeps_colors_symbolic() {
        let t = load_by_name("system").expect("system theme must exist");
        assert_eq!(t.background, Color::Reset);
        assert_eq!(t.foreground, Color::Reset);
        assert_eq!(t.user.fg, Some(Color::Cyan));
        assert_eq!(
            t.syntax.settings.background,
            Some(SegmentColor::Default.to_syntect())
        );
        // The one theme with no hues to name: the frame's ramp is the palette's own ANSI names.
        assert_eq!(
            t.thinking_border(ThinkingConfig::Off),
            Color::DarkGray,
            "light-gray is ANSI 8"
        );
        assert_eq!(t.thinking_border(ThinkingConfig::Effort(Effort::Max)), Color::LightRed);
        assert_eq!(t.mode_poteto, Color::Red);
        assert_eq!(t.mode_wayfinder, Color::Blue);
    }

    #[test]
    fn dracula_syntax_scopes() {
        let t = dracula();
        assert!(!t.syntax.scopes.is_empty());
        assert!(t.syntax.settings.foreground.is_some());
        assert!(t.syntax.settings.background.is_some());
    }

    const COMMENT_COLOR: SynColor = SynColor {
        r: 0x62,
        g: 0x72,
        b: 0xa4,
        a: 0xFF,
    };
    const STRING_COLOR: SynColor = SynColor {
        r: 0xf1,
        g: 0xfa,
        b: 0x8c,
        a: 0xFF,
    };
    const PINK_COLOR: SynColor = SynColor {
        r: 0xff,
        g: 0x79,
        b: 0xc6,
        a: 0xFF,
    };
    const CYAN_COLOR: SynColor = SynColor {
        r: 0x8b,
        g: 0xe9,
        b: 0xfd,
        a: 0xFF,
    };

    fn resolve_color_for_scope(
        theme: &syntect::highlighting::Theme,
        scope_str: &str,
    ) -> Option<SynColor> {
        use syntect::parsing::ScopeStack;

        let stack: ScopeStack = scope_str.parse().unwrap();
        let mut best_item: Option<&ThemeItem> = None;
        let mut best_score: f64 = 0.0;
        for item in &theme.scopes {
            if let Some(score) = item.scope.does_match(stack.as_slice())
                && score.0 > best_score
            {
                best_score = score.0;
                best_item = Some(item);
            }
        }
        best_item.and_then(|item| item.style.foreground)
    }

    #[test]
    fn scope_resolution_maps_helix_to_textmate() {
        let t = dracula();
        let cases: &[(&str, SynColor)] = &[
            (
                "source.rust comment.line.double-slash.rust punctuation.definition.comment.rust",
                COMMENT_COLOR,
            ),
            ("source.rust comment.line.double-slash.rust", COMMENT_COLOR),
            (
                "source.rust string.quoted.double.rust punctuation.definition.string.begin.rust",
                STRING_COLOR,
            ),
            ("source.rust meta.generic.rust", CYAN_COLOR),
            (
                "source.rust meta.path.rust punctuation.accessor.rust",
                PINK_COLOR,
            ),
        ];
        for (scope, expected) in cases {
            assert_eq!(
                resolve_color_for_scope(&t.syntax, scope),
                Some(*expected),
                "scope {scope} should resolve correctly"
            );
        }
    }

    #[test]
    fn a_theme_without_colors_keeps_the_terminal_default_thumb() {
        let theme = Theme::from_toml("[palette]\n[ui]\n").unwrap();
        assert_eq!(
            theme.scrollbar_thumb,
            Style::new().fg(Color::Reset).bg(Color::Reset)
        );
    }

    #[test]
    fn scrollbar_thumb_defaults_to_the_theme_window_colors() {
        let t = dracula();
        assert_eq!(
            t.scrollbar_thumb,
            Style::new()
                .fg(Color::Rgb(0xf8, 0xf8, 0xf2))
                .bg(Color::Rgb(0x28, 0x2a, 0x36))
        );
    }

    #[test]
    fn scrollbar_thumb_keeps_its_own_explicit_colors() {
        let toml = r##"
[palette]
magenta = "#ff00ff"
[ui]
scrollbar_thumb = { fg = "magenta", bg = "default" }
"##;
        let t = Theme::from_toml(toml).unwrap();
        assert_eq!(t.scrollbar_thumb.fg, Some(Color::Rgb(0xff, 0x00, 0xff)));
        assert_eq!(t.scrollbar_thumb.bg, Some(Color::Reset));
    }

    #[test]
    fn missing_ui_key_defaults_to_empty_style() {
        let toml = r#"
[palette]
[ui]
"#;
        let theme = Theme::from_toml(toml).unwrap();
        assert_eq!(theme.user, Style::default());
        assert_eq!(theme.user_bg, Style::default());
        assert_eq!(theme.user_text, theme.assistant);
    }

    #[test]
    fn invalid_toml_returns_error() {
        assert!(Theme::from_toml("not valid {{{{").is_err());
    }

    #[test]
    fn all_bundled_themes_parse() {
        for entry in BUNDLED_THEMES {
            let result = Theme::from_toml(entry.toml);
            assert!(
                result.is_ok(),
                "theme '{}' failed to parse: {}",
                entry.name,
                result.unwrap_err()
            );
        }
    }

    #[test]
    fn load_by_name_unknown() {
        assert!(load_by_name(UNKNOWN_THEME).is_err());
    }

    #[test]
    fn merge_theme_names_dedups_user_override_and_sorts_in_custom() {
        let names = merge_theme_names(["dracula".to_owned(), "aaa_custom".to_owned()]);
        assert_eq!(names.iter().filter(|n| *n == "dracula").count(), 1);
        assert_eq!(names.first().map(String::as_str), Some("aaa_custom"));
    }

    #[test]
    fn current_theme_name_follows_the_set_theme() {
        for name in [DEFAULT_THEME, ZENBURN] {
            set(load_by_name(name).expect(name));
            assert_eq!(current_theme_name(), name);
        }
    }

    #[test_case(BROKEN_TOML, None, DEFAULT_THEME, DEFAULT_BG ; "nothing_saved")]
    #[test_case(BROKEN_TOML, Some(DEFAULT_THEME), DEFAULT_THEME, DEFAULT_BG ; "broken_default_saved")]
    #[test_case(BROKEN_TOML, Some(UNKNOWN_THEME), DEFAULT_THEME, DEFAULT_BG ; "unknown_saved")]
    #[test_case(BROKEN_TOML, Some(ZENBURN), ZENBURN, ZENBURN_BG ; "bundled_saved")]
    #[test_case(BLACK_TOML, None, DEFAULT_THEME, Color::Black ; "user_default_beats_bundled")]
    fn startup_loads_saved_then_user_default_then_bundled_default(
        user_default: &str,
        saved: Option<&str>,
        expected_name: &str,
        expected_background: Color,
    ) {
        let user_dir = TempDir::new().unwrap();
        std::fs::write(
            user_dir.path().join(format!("{DEFAULT_THEME}.toml")),
            user_default,
        )
        .unwrap();

        let theme = Theme::load_or_bundled(Some(user_dir.path()), saved.map(str::to_owned));

        assert_eq!(theme.name, expected_name);
        assert_eq!(theme.background, expected_background);
    }

    #[test]
    fn helix_theme_loads_without_ui_section() {
        let toml = r##"
"keyword" = { fg = "pink" }
"string" = { fg = "yellow" }
"comment" = { fg = "comment" }

[palette]
foreground = "#f8f8f2"
background = "#282a36"
pink = "#ff79c6"
yellow = "#f1fa8c"
comment = "#6272a4"
"##;
        let theme = Theme::from_toml(toml).unwrap();
        assert!(!theme.syntax.scopes.is_empty());
        assert_eq!(theme.background, Color::Rgb(0x28, 0x2a, 0x36));
    }

    #[test]
    fn ui_override_takes_precedence_over_derivation() {
        let toml = r##"
"keyword.storage.type" = { fg = "cyan" }
"keyword" = { fg = "pink" }
"function.call" = { fg = "green" }

[palette]
foreground = "#f8f8f2"
background = "#282a36"
cyan = "#8be9fd"
pink = "#ff79c6"
green = "#50fa7b"
custom = "#aabbcc"

[ui]
heading = { fg = "custom", modifiers = ["bold"] }
"##;
        let theme = Theme::from_toml(toml).unwrap();
        assert_eq!(theme.heading.fg, Some(Color::Rgb(0xaa, 0xbb, 0xcc)));
        assert_eq!(theme.mode_build, Color::Rgb(0x8b, 0xe9, 0xfd));
    }

    #[test]
    fn derivation_without_ui_section() {
        let toml = r##"
"keyword.storage.type" = { fg = "#8be9fd" }
"keyword" = { fg = "#ff79c6" }
"constant" = { fg = "#bd93f9" }
"function.call" = { fg = "#50fa7b" }
"variable.parameter" = { fg = "#ffb86c" }
"markup.bold" = { fg = "#ffb86c" }

[palette]
foreground = "#f8f8f2"
background = "#282a36"
"##;
        let theme = Theme::from_toml(toml).unwrap();
        assert_eq!(theme.mode_build, Color::Rgb(0x8b, 0xe9, 0xfd));
        assert_eq!(theme.mode_read_only, Color::Rgb(0xff, 0x79, 0xc6));
        assert_eq!(theme.heading.fg, Some(Color::Rgb(0x8b, 0xe9, 0xfd)));
        assert!(theme.heading.add_modifier.contains(Modifier::BOLD));
        assert_eq!(theme.inline_code.fg, Some(Color::Rgb(0x50, 0xfa, 0x7b)));
        assert_eq!(theme.code_gutter.fg, Some(Color::Rgb(0xff, 0xb8, 0x6c)));
    }

    /// A theme may name any rung of the frame's ramp itself; the rungs it leaves out are derived from
    /// the palette names it carries.
    #[test]
    fn a_theme_names_a_rung_of_the_frame_ramp() {
        let toml = r##"
[palette]
foreground   = "#f8f8f2"
background   = "#282a36"
comment      = "#556677"
red          = "#ff5555"
thinking_max = "#112233"
"##;
        let theme = Theme::from_toml(toml).unwrap();
        assert_eq!(theme.thinking_ramp[0], Color::Rgb(0x55, 0x66, 0x77));
        assert_eq!(theme.thinking_ramp[5], Color::Rgb(0xff, 0x55, 0x55));
        assert_eq!(
            theme.thinking_ramp[6],
            Color::Rgb(0x11, 0x22, 0x33),
            "a named rung beats the seed it would have taken"
        );
    }

    /// The frame asks the theme for a rung by level: every rung of pi's ladder has one, and the client's
    /// `Adaptive` — no rung on pi's wire — shows off.
    #[test]
    fn the_frame_colour_follows_the_ladder() {
        let t = dracula();
        for (rung, level) in ThinkingConfig::LADDER.into_iter().enumerate() {
            assert_eq!(t.thinking_border(level), t.thinking_ramp[rung], "{level} shows rung {rung}");
        }
        assert_eq!(t.thinking_border(ThinkingConfig::Adaptive), t.thinking_ramp[0]);
    }

    #[test]
    fn palette_override_takes_precedence_for_color() {
        let toml = r##"
"keyword.storage.type" = { fg = "#8be9fd" }

[palette]
foreground = "#f8f8f2"
background = "#282a36"
mode_build = "#112233"
mode_poteto = "#445566"
mode_wayfinder = "#778899"
"##;
        let theme = Theme::from_toml(toml).unwrap();
        assert_eq!(theme.mode_build, Color::Rgb(0x11, 0x22, 0x33));
        assert_eq!(theme.mode_poteto, Color::Rgb(0x44, 0x55, 0x66));
        assert_eq!(theme.mode_wayfinder, Color::Rgb(0x77, 0x88, 0x99));
    }

    #[test]
    fn diff_sign_and_line_nr_fall_back_to_legacy_keys_when_unset() {
        let toml = r##"
[palette]
foreground = "#f8f8f2"
background = "#282a36"
red = "#ff5555"
green = "#50fa7b"
grey = "#6272a4"

[ui]
diff_old = { fg = "red" }
diff_new = { fg = "green" }
diff_line_nr = { fg = "grey" }
"##;
        let t = Theme::from_toml(toml).unwrap();
        assert_eq!(t.diff_old_sign, t.diff_old);
        assert_eq!(t.diff_new_sign, t.diff_new);
        assert_eq!(t.diff_old_line_nr, t.diff_line_nr);
        assert_eq!(t.diff_new_line_nr, t.diff_line_nr);
    }

    #[test]
    fn diff_sign_and_line_nr_keys_override_legacy_fallback() {
        let toml = r##"
[palette]
foreground = "#f8f8f2"
background = "#282a36"
red = "#ff5555"
green = "#50fa7b"
grey = "#6272a4"
old_sign = "#aa1111"
new_sign = "#11aa11"
old_nr = "#222222"
new_nr = "#333333"

[ui]
diff_old = { fg = "red" }
diff_new = { fg = "green" }
diff_line_nr = { fg = "grey" }
diff_old_sign = { fg = "old_sign" }
diff_new_sign = { fg = "new_sign" }
diff_old_line_nr = { fg = "old_nr" }
diff_new_line_nr = { fg = "new_nr" }
"##;
        let t = Theme::from_toml(toml).unwrap();
        assert_eq!(t.diff_old_sign.fg, Some(Color::Rgb(0xaa, 0x11, 0x11)));
        assert_ne!(t.diff_old_sign, t.diff_old);
        assert_eq!(t.diff_new_sign.fg, Some(Color::Rgb(0x11, 0xaa, 0x11)));
        assert_ne!(t.diff_new_sign, t.diff_new);
        assert_eq!(t.diff_old_line_nr.fg, Some(Color::Rgb(0x22, 0x22, 0x22)));
        assert_ne!(t.diff_old_line_nr, t.diff_line_nr);
        assert_eq!(t.diff_new_line_nr.fg, Some(Color::Rgb(0x33, 0x33, 0x33)));
        assert_ne!(t.diff_new_line_nr, t.diff_line_nr);
    }

    #[test]
    fn diff_sign_and_line_nr_keys_merge_over_legacy_fallback() {
        let toml = r##"
[palette]
foreground = "#f8f8f2"
background = "#282a36"
red = "#ff5555"
old_bg = "#4d1f1f"
new_bg = "#1f4d1f"
grey_bg = "#333333"

[ui]
diff_old = { bg = "old_bg" }
diff_new = { bg = "new_bg" }
diff_line_nr = { bg = "grey_bg" }
diff_old_sign = { fg = "red" }
diff_new_line_nr = { fg = "red" }
"##;
        let t = Theme::from_toml(toml).unwrap();
        assert_eq!(t.diff_old_sign.fg, Some(Color::Rgb(0xff, 0x55, 0x55)));
        assert_eq!(t.diff_old_sign.bg, t.diff_old.bg);
        assert_eq!(t.diff_new_line_nr.fg, Some(Color::Rgb(0xff, 0x55, 0x55)));
        assert_eq!(t.diff_new_line_nr.bg, t.diff_line_nr.bg);
    }

    #[test]
    fn style_by_name_resolves() {
        set(dracula());
        let t = current();
        assert_eq!(style_by_name("user_bg"), t.user_bg);
        assert_eq!(style_by_name("user_text"), t.user_text);
        assert_eq!(style_by_name("dim"), t.tool_dim);
        assert_eq!(style_by_name("tool_dim"), t.tool_dim);
        assert_eq!(style_by_name("path"), t.tool_path);
        assert_eq!(style_by_name("tool_path"), t.tool_path);
        assert_eq!(style_by_name("keyword"), t.index_keyword);
        assert_eq!(style_by_name("index_keyword"), t.index_keyword);
        assert_eq!(style_by_name("section"), t.index_section);
        assert_eq!(style_by_name("index_section"), t.index_section);
        assert_eq!(style_by_name("line_nr"), t.index_line_nr);
        assert_eq!(style_by_name("index_line_nr"), t.index_line_nr);
        assert_eq!(style_by_name("tool"), t.tool);
        assert_eq!(style_by_name("error"), t.error);
        assert_eq!(style_by_name("bold"), t.bold);
        assert_eq!(style_by_name("italic"), t.italic);
        assert_eq!(style_by_name("bold_italic"), t.bold_italic);
        assert_eq!(style_by_name("diff_old"), t.diff_old);
        assert_eq!(style_by_name("diff_new"), t.diff_new);
        assert_eq!(style_by_name("diff_old_sign"), t.diff_old_sign);
        assert_eq!(style_by_name("diff_new_sign"), t.diff_new_sign);
        assert_eq!(style_by_name("diff_line_nr"), t.diff_line_nr);
        assert_eq!(style_by_name("diff_old_line_nr"), t.diff_old_line_nr);
        assert_eq!(style_by_name("diff_new_line_nr"), t.diff_new_line_nr);
        assert_eq!(style_by_name("item_selected"), t.item_selected);
        assert_eq!(style_by_name("item"), t.item);
        assert_eq!(style_by_name("item_desc"), t.item_desc);
        assert_eq!(style_by_name("cursor"), t.cursor);
        assert_eq!(style_by_name("accent"), t.accent);
        assert_eq!(style_by_name("active"), t.active);
        assert_eq!(style_by_name("foreground"), Style::new().fg(t.foreground));
        assert_eq!(style_by_name("keybind_key"), t.keybind_key);
        assert_eq!(style_by_name("keybind_desc"), t.keybind_desc);
        assert_eq!(style_by_name("keybind_section"), t.keybind_section);
        assert_eq!(style_by_name("selected"), t.item_selected);
        assert_eq!(style_by_name("success"), t.todo_completed);
        assert_eq!(style_by_name("warning"), t.todo_in_progress);
        assert_eq!(style_by_name("match"), t.item_match);
        assert_eq!(style_by_name("match_selected"), t.item_match_selected);
        assert_eq!(style_by_name("thinking"), t.thinking);
    }

    #[test_case("nonexistent_style")]
    #[test_case("")]
    #[test_case("typo_keyword")]
    fn style_by_name_unknown_returns_default(name: &str) {
        assert_eq!(style_by_name(name), Style::default());
    }

    const DEFAULT_BG: Color = Color::Rgb(0x0d, 0x10, 0x17);
    const DRACULA_BG: Color = Color::Rgb(0x28, 0x2a, 0x36);
    const TOKYONIGHT_BG: Color = Color::Rgb(0x1a, 0x1b, 0x26);

    fn tokyonight() -> Theme {
        load_by_name("tokyonight").expect("tokyonight theme must exist")
    }

    #[test]
    fn set_advances_generation() {
        let before = generation();
        set(dracula());
        assert!(generation() > before);
    }

    #[test]
    fn set_installs_theme_before_generation_observed() {
        let theme = tokyonight();
        let expected_syntax_bg = theme.syntax.settings.background;
        let before = generation();

        set(theme);

        let observed = generation();
        assert!(observed > before);
        assert_eq!(current().background, TOKYONIGHT_BG);
        assert_eq!(
            pi_highlight::theme().settings.background,
            expected_syntax_bg,
            "syntax palette must reflect the new theme once generation advances",
        );
    }

    #[test]
    fn set_publishes_every_named_style_to_lua() {
        set(tokyonight());

        for name in STYLE_NAMES {
            let style = style_by_name(name);
            let published = pi_highlight::ui_style(name)
                .unwrap_or_else(|| panic!("{name} must be published"));
            let has = |m: Modifier| style.add_modifier.contains(m);
            assert_eq!(published.fg, style.fg.map(segment_color), "{name} fg");
            assert_eq!(published.bg, style.bg.map(segment_color), "{name} bg");
            assert_eq!(published.bold, has(Modifier::BOLD), "{name} bold");
            assert_eq!(published.italic, has(Modifier::ITALIC), "{name} italic");
            assert_eq!(published.dim, has(Modifier::DIM), "{name} dim");
        }
    }

    /// The styles an install publishes are read from the palette it installs, not from whatever
    /// `current()` still names while the install is half done: `background` was the one arm that read the
    /// globals, so a `set` published the window colour of the palette it was leaving.
    #[test]
    fn an_install_reads_the_window_colour_from_the_palette_it_installs() {
        set_window_background(&pi_config::BackgroundChoice::Theme);
        set(tokyonight());
        let dracula = dracula();
        assert_eq!(
            style_in(&dracula, "background").bg,
            Some(dracula.background),
            "the palette being installed names its own window"
        );
        set_window_background(&pi_config::BackgroundChoice::Auto);
    }

    // The Lua picker tints its peer rows out of these, so a renamed theme field
    // breaks here and not in a plugin.
    #[test_case("item_selected", |s: &UiStyle| s.bg ; "selection background")]
    #[test_case("background", |s: &UiStyle| s.bg ; "window background")]
    #[test_case("item", |s: &UiStyle| s.fg ; "item foreground")]
    #[test_case("keybind_section", |s: &UiStyle| s.fg ; "section foreground")]
    #[test_case("dim", |s: &UiStyle| s.fg ; "dim foreground")]
    fn set_colors_the_styles_the_picker_reads(
        name: &str,
        slot: fn(&UiStyle) -> Option<SegmentColor>,
    ) {
        set(tokyonight());

        let published =
            pi_highlight::ui_style(name).unwrap_or_else(|| panic!("{name} must be published"));
        assert!(
            slot(&published).is_some(),
            "{name} must be styled by the theme"
        );
    }

    #[test]
    fn set_generation_is_monotonic_across_switches() {
        let g0 = generation();
        set(dracula());
        let g1 = generation();
        assert!(g1 > g0);
        assert_eq!(current().background, DRACULA_BG);

        set(tokyonight());
        let g2 = generation();
        assert!(g2 > g1);
        assert_eq!(current().background, TOKYONIGHT_BG);
        assert_eq!(
            pi_highlight::theme().settings.background,
            tokyonight().syntax.settings.background,
        );
    }

    /// The leak that made `cargo test` red at random: a test installs a palette, and every render another
    /// test makes beside it — and every test that runs after it — paints under that palette instead of its
    /// own. The palette must stay on the thread that installed it.
    #[test]
    fn a_palette_installed_here_is_invisible_to_other_threads() {
        set(dracula());
        let here = current();
        let generation_here = generation();
        let syntax_here = pi_highlight::theme().settings.background;

        let (theme, generation_there, syntax_there) = std::thread::spawn(|| {
            (
                current(),
                generation(),
                pi_highlight::theme().settings.background,
            )
        })
        .join()
        .expect("the reader thread must not panic");

        assert!(
            !Arc::ptr_eq(&theme, &here),
            "another thread read this thread's palette"
        );
        assert_ne!(
            generation_there, generation_here,
            "another thread saw this thread's generation"
        );
        assert_ne!(
            syntax_there, syntax_here,
            "another thread's highlighters painted with this thread's palette"
        );
        // And the thread that installed it keeps it.
        assert_eq!(current().background, DRACULA_BG);
    }

    #[test_case("light-gray", Color::DarkGray; "name")]
    #[test_case("4", Color::Blue; "low index prefers the named variant")]
    #[test_case("42", Color::Indexed(42); "high index stays indexed")]
    #[test_case("#fda331", Color::Rgb(0xfd, 0xa3, 0x31); "hex")]
    fn theme_accepts_documented_spellings(input: &str, expected: Color) {
        assert_eq!(parse_color(input), Some(expected));
    }

    #[test_case("lightgray"; "missing separator")]
    #[test_case("256"; "index out of range")]
    fn theme_rejects_sloppy_spellings(input: &str) {
        assert_eq!(parse_color(input), None);
    }

    /// A theme (or a style inside one) can ask for the terminal's own colour, in pi's spelling or in either
    /// of the two people reach for. `Color::Reset` is what the terminal answers with, so it has to survive
    /// the trip through a theme unchanged.
    #[test_case("default"; "pi_spelling")]
    #[test_case("transparent"; "the_word_the_setting_uses")]
    #[test_case("terminal"; "the_other_word")]
    fn a_transparent_colour_name_resolves_to_reset(input: &str) {
        assert_eq!(parse_color(input), Some(Color::Reset));
    }

    #[test]
    fn a_transparent_root_background_survives_a_theme_round_trip() {
        let toml = r##"
[palette]
foreground = "white"

[ui]
background = { bg = "transparent" }
user = { fg = "white", bg = "default" }
"##;
        let t = Theme::from_toml(toml).expect("a theme with no colour of its own");
        assert_eq!(t.background, Color::Reset);
        assert!(t.declares_background, "the theme said it wants a painted window");
        assert_eq!(t.window_background(), Color::Reset);
        assert_eq!(t.user.bg, Some(Color::Reset));
        assert_eq!(t.foreground, Color::White);

        // And a palette `background` alone is a colour, not a request to paint the window.
        let t = Theme::from_toml("[palette]\nbackground = \"#0d1017\"").expect("ayu's window colour");
        assert_eq!(t.background, Color::Rgb(0x0d, 0x10, 0x17));
        assert!(!t.declares_background);
        assert_eq!(t.window_background(), Color::Reset);
    }

    /// The three choices the setting offers, on a theme that paints its own window and on one that does
    /// not. `Auto` is the default: the terminal's, unless the theme named a colour itself.
    #[test]
    fn the_window_background_follows_the_setting_and_the_theme() {
        let painted = Theme::from_toml(
            "[palette]\nbackground = \"#0d1017\"\n[ui]\nbackground = { bg = \"#0d1017\" }",
        )
        .expect("a theme with a window of its own");
        set(painted);
        assert_eq!(background(), Color::Rgb(0x0d, 0x10, 0x17), "auto honours the theme");

        set(dracula());
        assert_eq!(background(), Color::Reset, "auto leaves a quiet theme to the terminal");

        set_window_background(&pi_config::BackgroundChoice::Color("black".into()));
        assert_eq!(background(), Color::Black, "a colour the user named wins");
        set_window_background(&pi_config::BackgroundChoice::Theme);
        assert_eq!(
            background(),
            dracula().background,
            "`theme` paints the palette colour again"
        );
        assert_eq!(
            set_window_background(&pi_config::BackgroundChoice::Color("not a colour".into())),
            Some(
                "ui.background: `not a colour` is not a colour (a hex value, a palette index, a name or `terminal`)"
                    .to_string()
            )
        );
        set_window_background(&pi_config::BackgroundChoice::Auto);
        assert_eq!(background(), Color::Reset, "and the default is restored");
    }

    /// A band is a shade of the field it sits on. `ui.band_opacity` says how much of the band's own
    /// colour survives; the rest is the field, which is the theme's window colour while the window is
    /// painted and the terminal's background while it is not.
    #[test]
    fn a_band_arrives_at_the_opacity_over_the_field_behind_it() {
        let themed = Theme::from_toml(
            "[palette]\nbackground = \"#f8f9fa\"\n[ui]\nbackground = { bg = \"#f8f9fa\" }\ntool_bg = { bg = \"#16161e\" }",
        )
        .expect("a light window with a dark band");
        set(themed);
        let style = current().tool_bg;
        assert_eq!(style.bg, Some(Color::Rgb(0x16, 0x16, 0x1e)));

        set_window_background(&pi_config::BackgroundChoice::Theme);
        assert_eq!(
            band(style, Some(100)).bg,
            Some(Color::Rgb(0x16, 0x16, 0x1e)),
            "a hundred keeps the theme's colour"
        );
        // 95% of #16161e over #f8f9fa: 0.95*0x16 + 0.05*0xf8 = 0x21, and 0x1e/0xfa = 0x29.
        assert_eq!(
            band(style, Some(95)).bg,
            Some(Color::Rgb(0x21, 0x21, 0x29)),
            "five percent of the field shows through"
        );
        assert_eq!(
            band(style, Some(0)).bg,
            Some(Color::Rgb(0xf8, 0xf9, 0xfa)),
            "none of the band is left at zero"
        );

        // `auto` honours a theme that names its own window, so the field is still that colour.
        set_window_background(&pi_config::BackgroundChoice::Auto);
        assert_eq!(
            band(style, Some(95)).bg,
            Some(Color::Rgb(0x21, 0x21, 0x29)),
            "a theme's own window is the field even on auto"
        );

        // A theme that names none leaves the window to the terminal. A test has no tty to ask, which is
        // the same as a terminal that stays quiet: nothing to mix with, so the theme's colour stands.
        set(Theme::from_toml("[ui]\ntool_bg = { bg = \"#16161e\" }").expect("a quiet window"));
        assert_eq!(background(), Color::Reset);
        let style = current().tool_bg;
        assert_eq!(band(style, Some(95)).bg, style.bg);

        // Naming no percentage leaves it to the field, and the field is the terminal's here.
        assert!(!window_is_painted());
        assert_eq!(
            band(style, None).bg,
            style.bg,
            "no answer from the terminal means nothing to blend with"
        );
        // On a painted window the default is the theme's colour in full — the shade a theme chose for
        // its own field.
        set(Theme::from_toml("[ui]\ntool_bg = { bg = \"#16161e\" }").expect("quiet"));
        set_window_background(&pi_config::BackgroundChoice::Color("#0d1017".into()));
        assert!(window_is_painted());
        assert_eq!(band(current().tool_bg, None).bg, Some(Color::Rgb(0x16, 0x16, 0x1e)));
        set_window_background(&pi_config::BackgroundChoice::Auto);
    }

    #[test]
    fn ansi_syntax_scopes_encode_palette_markers() {
        let toml = r##"
"keyword" = { fg = "magenta" }
"comment" = { fg = "default" }
"type"    = { fg = "#fda331" }

[palette]
background = "black"
foreground = "white"
magenta    = "magenta"
"##;
        let t = Theme::from_toml(toml).unwrap();

        let fg = t
            .syntax
            .settings
            .foreground
            .expect("foreground must resolve");
        assert_eq!(
            SegmentColor::from_syntect(fg),
            SegmentColor::Ansi(15),
            "white is palette 15"
        );

        let bg = t
            .syntax
            .settings
            .background
            .expect("background must resolve");
        assert_eq!(
            SegmentColor::from_syntect(bg),
            SegmentColor::Ansi(0),
            "black is palette 0"
        );

        let scope = |name: &str| {
            let item = t
                .syntax
                .scopes
                .iter()
                .find(|i| format!("{:?}", i.scope).contains(name))
                .unwrap_or_else(|| panic!("scope {name} must exist"));
            item.style.foreground.expect("scope fg must resolve")
        };

        let kw = scope("keyword");
        assert_eq!(SegmentColor::from_syntect(kw), SegmentColor::Ansi(5));

        let comment = scope("comment");
        assert_eq!(
            SegmentColor::from_syntect(comment),
            SegmentColor::Default,
            "default means terminal default"
        );

        let ty = scope("type");
        assert_eq!((ty.r, ty.g, ty.b, ty.a), (0xfd, 0xa3, 0x31, 0xFF));
    }

    #[test]
    fn item_match_selected_keeps_todays_default_and_yields_to_an_override() {
        let t = Theme::from_toml(
            r##"
[palette]
item_fg = "#010203"
item_bg = "#040506"

[ui]
item_selected = { fg = "item_fg", bg = "item_bg" }
accent = { fg = "#ff0000" }
"##,
        )
        .unwrap();
        assert_eq!(
            t.item_match_selected.fg, t.accent.fg,
            "an unset match keeps today's accent ink so no theme changes without opting in"
        );
        assert_eq!(t.item_match_selected.bg, t.item_selected.bg);

        let t = Theme::from_toml(
            r##"
[ui]
item_selected = { fg = "#010203", bg = "#040506" }
item_match_selected = { fg = "#040506", bg = "#010203", modifiers = ["underlined"] }
"##,
        )
        .unwrap();
        assert_eq!(t.item_match_selected.fg, Some(Color::Rgb(4, 5, 6)));
        assert!(
            t.item_match_selected
                .add_modifier
                .contains(Modifier::UNDERLINED)
        );
    }

    #[test]
    fn ui_entries_resolve_through_the_palette() {
        let toml = r##"
[palette]
background = "black"
orange = "light-red"

[ui]
accent = { fg = "orange" }
error = { fg = "red" }
"##;
        let t = Theme::from_toml(toml).unwrap();
        assert_eq!(t.background, Color::Black);
        assert_eq!(t.accent.fg, Some(Color::LightRed), "via palette key");
        assert_eq!(
            t.error.fg,
            Some(Color::Red),
            "direct name, no palette entry"
        );
    }
}
