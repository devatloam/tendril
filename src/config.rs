//! config.toml: what you can change, read again each time the window opens. The Appearance
//! view in Tendril writes the same file, one line at a time, leaving your comments alone.

use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub hotkey: String,
    pub theme: String,
    pub dark_theme: String,
    pub light_theme: String,
    pub hide_on_blur: bool,
    /// Which screen Tendril opens on: "window", the one with the window you're working in, or
    /// "pointer", the mouse pointer's. Windows only; elsewhere it's always the pointer's.
    pub open_on: String,
    /// Set once the first-run walkthrough is done or skipped.
    pub onboarded: bool,
    /// "auto" installs new versions, "notify" offers them, "off" never asks GitHub.
    pub updates: String,
    /// Preview versions, built nightly from main before a release: "ask" offers the newest one
    /// beside updates, "always" follows them, "never" stays on releases.
    pub previews: String,
    /// Keep what you copy, for Clipboard History.
    pub clipboard_history: bool,
    /// Fetch quicklinks' sites' own icons.
    pub site_icons: bool,
    pub appearance: Appearance,
    pub files: Files,
    pub search: Vec<Engine>,
    /// Your own links, [[quicklink]] in the file.
    pub quicklink: Vec<Quicklink>,
    /// Text you paste by name, [[snippet]] in the file.
    pub snippet: Vec<Snippet>,
    /// Your own words for things, [[alias]] in the file.
    pub alias: Vec<Alias>,
    /// Keys that run one thing from anywhere, [[shortcut]] in the file.
    pub shortcut: Vec<Shortcut>,
    /// The emoji picker's: "none", "light", "medium-light", "medium", "medium-dark" or "dark".
    pub skin_tone: String,
}

/// Keys of yours that run something without opening Tendril first.
#[derive(Deserialize, Clone)]
pub struct Shortcut {
    /// "Ctrl+Alt+ArrowLeft", as `hotkey` writes it.
    pub keys: String,
    /// What it runs, by its id in the list.
    pub id: String,
    /// What that's called, for reading the file.
    #[serde(default)]
    pub name: String,
}

/// A word of yours that always puts one thing first: "ps" for Photoshop.
#[derive(Deserialize, Clone)]
pub struct Alias {
    pub word: String,
    /// What it opens, by its id in the list.
    pub id: String,
    /// What that's called, to show in Settings.
    #[serde(default)]
    pub name: String,
}

/// Text kept to paste: found by its name or keyword.
#[derive(Deserialize, Clone)]
pub struct Snippet {
    pub name: String,
    #[serde(default)]
    pub keyword: String,
    /// {date}, {time} and {clipboard} are filled in as it's pasted; \n starts a new line.
    pub text: String,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Appearance {
    /// See through the window, with what's behind it blurred.
    pub blur: bool,
    /// What kind of see-through, where the system offers more than one: on Windows "acrylic",
    /// "mica", "mica-alt" or "blur"; on macOS "hud", "popover", "sidebar", "menu" or "under-window".
    pub blur_style: String,
    /// How solid the window is while blurred, from 0.4 to 1.
    pub opacity: f32,
    /// "off", "still" or "drift": colour glowing behind the list.
    pub glow: String,
    /// The line under the search field in colour.
    pub gradient_divider: bool,
    /// "regular" or "compact".
    pub size: String,
    /// A pane beside the list with the selected item's details.
    pub details: bool,
    /// "grid" or "list": how what you use most shows before you type.
    pub favourites: String,
    /// Ctrl 1–9 on the first nine rows, shown where the labels were.
    pub quick_keys: bool,
    /// "Results", "Commands" and the like above each group.
    pub headings: bool,
    /// "flat", or "modern": gradients and sheens, drawn with the GPU.
    pub style: String,
    /// The selected row: "white" or "blue".
    pub selection: String,
    /// "subtle" or "bold" squares behind the icons.
    pub icons: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            // On by default only where it's free: X11 draws see-through on the CPU.
            blur: !crate::window::needs_gpu_for_blur(),
            blur_style: default_blur_style().into(),
            opacity: 0.78,
            glow: if touches_by_default() { "still" } else { "off" }.into(),
            gradient_divider: touches_by_default(),
            size: "regular".into(),
            details: false,
            favourites: "grid".into(),
            quick_keys: false,
            headings: true,
            style: "flat".into(),
            selection: "white".into(),
            icons: "subtle".into(),
        }
    }
}

pub fn default_blur_style() -> &'static str {
    if cfg!(target_os = "macos") { "hud" } else { "acrylic" }
}

impl Appearance {
    pub fn compact(&self) -> bool {
        self.size.eq_ignore_ascii_case("compact")
    }

    pub fn grid(&self) -> bool {
        self.favourites.eq_ignore_ascii_case("grid")
    }

    pub fn opacity(&self) -> f32 {
        self.opacity.clamp(0.4, 1.0)
    }

    /// 0 off, 1 still, 2 drifting.
    pub fn glow_mode(&self) -> i32 {
        match self.glow.to_lowercase().as_str() {
            "off" | "none" => 0,
            "drift" | "drifting" | "moving" => 2,
            _ => 1,
        }
    }
}

/// File search: which folders are looked through, and what's left out.
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Files {
    /// Find files by name as you type.
    pub index: bool,
    /// Where to look. Empty means your usual folders: Desktop, Documents, Downloads and the like.
    pub folders: Vec<String>,
    /// Only files matching one of these (gitignore-style, like "*.pdf"); empty means every file.
    pub include: Vec<String>,
    /// Left out, gitignore-style: "node_modules" anywhere, "*.log", "~/Downloads/old".
    pub exclude: Vec<String>,
    /// Left out when the whole path matches one of these regular expressions.
    pub exclude_regex: Vec<String>,
    /// Files and folders whose names start with a dot (and Windows' hidden ones).
    pub hidden: bool,
    /// Skip what .gitignore and .ignore files list, in any folder that has one.
    pub gitignore: bool,
    /// How many folders down to go.
    pub max_depth: usize,
    /// Stops there; 0 is no limit (big folders are walked more slowly instead).
    pub max_files: usize,
    /// Files you open from Tendril, shown as Recent Files before you type.
    pub recent: bool,
}

impl Files {
    /// The settings that decide what's walked, for telling whether to walk again.
    pub fn walk_rules(&self) -> Files {
        Files { recent: true, ..self.clone() }
    }
}

impl Default for Files {
    fn default() -> Self {
        Files {
            index: true,
            folders: Vec::new(),
            include: Vec::new(),
            exclude: vec!["node_modules".into(), "__pycache__".into()],
            exclude_regex: Vec::new(),
            hidden: false,
            gitignore: true,
            max_depth: 8,
            max_files: 0,
            recent: true,
        }
    }
}

/// A link of your own: found by name, or opened with what you type after its keyword.
#[derive(Deserialize, Clone)]
pub struct Quicklink {
    pub name: String,
    #[serde(default)]
    pub keyword: String,
    /// `{query}` is what's typed after the keyword, made safe for a URL; `{raw}` is it as typed.
    /// A path or folder works as well as a web address.
    pub url: String,
}

impl Quicklink {
    pub fn takes_text(&self) -> bool {
        self.url.contains("{query}") || self.url.contains("{raw}")
    }
}

#[derive(Deserialize, Clone)]
pub struct Engine {
    pub name: String,
    pub url: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: "Alt+Space".into(),
            theme: "system".into(),
            dark_theme: "ember".into(),
            light_theme: "paper".into(),
            hide_on_blur: true,
            open_on: "window".into(),
            onboarded: false,
            updates: "auto".into(),
            previews: "ask".into(),
            clipboard_history: true,
            site_icons: true,
            appearance: Appearance::default(),
            files: Files::default(),
            search: vec![
                Engine { name: "Google".into(), url: "https://www.google.com/search?q={query}".into() },
                Engine { name: "DuckDuckGo".into(), url: "https://duckduckgo.com/?q={query}".into() },
            ],
            quicklink: vec![Quicklink { name: "GitHub repository".into(), keyword: "gh".into(), url: "https://github.com/{raw}".into() }],
            snippet: Vec::new(),
            alias: Vec::new(),
            shortcut: Vec::new(),
            skin_tone: "none".into(),
        }
    }
}

const TEMPLATE: &str = r#"# Tendril's settings. Saved changes apply the next time the window opens.
# Most of these can also be changed from Tendril itself: search for "Appearance".

# The keys that open Tendril from anywhere, like "Alt+Space", "Ctrl+Shift+Space" or "Super+KeyF".
# On Wayland, bind `tendril toggle` in your compositor instead: global keys are an X11, Windows and macOS thing.
hotkey = "Alt+Space"

# "system" follows your light or dark setting, with the two palettes below.
# Or name one palette to always use it: ember, midnight, moss, dusk, black, paper, sepia, mist.
theme = "system"
dark_theme = "ember"
light_theme = "paper"

# Close when you click somewhere else.
hide_on_blur = true

# The screen Tendril opens on (Windows): "window", the one with the window you're working in, or
# "pointer", the one the mouse pointer is on. Elsewhere it's the pointer's.
open_on = "window"

# Set once you've been through the first-run walkthrough ("Set Up Tendril" runs it again).
onboarded = false

# New versions: "auto" downloads and installs them (used from the next start), "notify" only
# offers them, "off" never asks. Checking is the one thing Tendril sends anywhere: a request to
# GitHub for the latest release, every six hours while it runs.
updates = "auto"

# Preview versions are built every night from the newest changes, before they're in a release, so they get new things
# first and can be rough. "ask" offers the newest one beside updates, "always" installs them as
# they come (and the next release once it's newer), "never" sticks to releases.
previews = "ask"

# Keep text and pictures you copy (up to 200 copies, 50 of them pictures, and any you pin) for
# Clipboard History. They're kept on this computer only, in clipboard.json and the clips folder next
# to usage.toml. Copies a password manager marks as secret are skipped where the
# system shows the mark (Windows, and KDE on X11). Turning this off deletes what's kept.
clipboard_history = true

# Show your quicklinks with their sites' own icons. Each site's icon is fetched once, from that site
# only, and kept in the cache folder.
site_icons = true

# The emoji picker's skin tone: "none", "light", "medium-light", "medium", "medium-dark" or "dark".
skin_tone = "none"

[appearance]
# See through the window, with what's behind it blurred. On Linux under X11 this costs nothing
# extra and is on to start with; on Windows, macOS and Wayland it switches Tendril to drawing with
# the GPU, which keeps tens of megabytes more while Tendril runs, so it starts off there. Blur itself comes from the system: Windows'
# acrylic, macOS' vibrancy, KDE, or your compositor's blur setting (Hyprland, picom, …).
blur = true
# The kind of see-through, where the system has more than one. Windows: "acrylic" (blurs what's
# behind), "mica" (tinted by your wallpaper), "mica-alt" (a stronger tint) or "blur" (Windows 10).
# macOS: "hud", "popover", "sidebar", "menu" or "under-window". Linux leaves it to the compositor.
blur_style = "acrylic"
# How solid the window is while blurred, from 0.4 to 1.
opacity = 0.78
# Colour glowing behind the list: "off", "still", or "drift" (moves slowly; redraws while open).
glow = "still"
# The line under the search field in Blight's clay, blue and green.
gradient_divider = true
# "flat" draws plain fills, on the CPU. "modern" adds gradients and sheens, and draws with the GPU
# to keep their corners round, which keeps tens of megabytes more while Tendril runs.
style = "flat"
# The selected row: a "white" wash, or a soft "blue" one.
selection = "white"
# The squares behind icons: "subtle", or "bold" (with a blue selection, the selected one turns blue).
icons = "subtle"
# "regular" (750 × 474) or "compact" (narrower, shorter rows, no bar along the bottom).
size = "regular"
# A pane beside the list with the selected item's details.
details = false
# How what you use most shows before you type: "grid" or "list".
favourites = "grid"
# Ctrl 1–9 open the first nine rows, shown where the labels were.
quick_keys = false
# "Results", "Commands" and the like above each group.
headings = true

[files]
# Find files and folders by name as you type. The folders below are looked through again, quietly,
# when you open Tendril and the list is over 20 minutes old. Only names and paths are kept, in
# memory and in the cache folder, so starting Tendril again doesn't mean looking through them all.
index = true
# Where to look. Empty means your usual folders: Desktop, Documents, Downloads, Pictures, Music
# and Videos. Or list your own: folders = ["~/Documents", "~/Projects", "D:/Work"].
folders = []
# Only files matching one of these, like ["*.pdf", "*.docx"]. Empty means every file.
include = []
# Left out, written like a .gitignore line: "node_modules" is any file or folder by that name,
# "*.log" any name ending so, "~/Downloads/old" that one folder.
exclude = ["node_modules", "__pycache__"]
# Left out when the whole path matches one of these regular expressions (written with / between
# folders on every system), like ["/build/", "\\.(tmp|bak)$"].
exclude_regex = []
# Names starting with a dot, like .config or .git (and files Windows marks hidden).
hidden = false
# Skip what a folder's .gitignore (or .ignore) lists, wherever there is one.
gitignore = true
# How many folders down to go, and the most files to keep (0: no limit; past the first 20,000 the
# walk slows itself down and runs at low priority, so a big folder doesn't busy the computer).
max_depth = 8
max_files = 0
# Files you open from Tendril, listed as Recent Files before you type (kept in usage.toml).
recent = true

# Offered under your results as "Search <name> for …". {query} is what you typed.
[[search]]
name = "Google"
url = "https://www.google.com/search?q={query}"

[[search]]
name = "DuckDuckGo"
url = "https://duckduckgo.com/?q={query}"

# Your own links. Type the keyword, a space and some text: {query} is that text made safe for a
# web address, {raw} is it as typed. A link with neither is a bookmark you find by its name.
# Folders and files work too: url = "~/Projects".
[[quicklink]]
name = "GitHub repository"
keyword = "gh"
url = "https://github.com/{raw}"

# Snippets: text you paste by finding it by name or keyword. {date}, {time} and {clipboard} are
# filled in as it's pasted, and \n starts a new line. Settings → Snippets edits these too.
# [[snippet]]
# name = "Sign-off"
# keyword = "sig"
# text = "Thanks,\nSam"

# Aliases: your own word for an app, command, snippet or quicklink, which then always comes
# first. Set them in Tendril: select something, Ctrl K, Set Alias. Settings → Aliases lists them.

# Shortcuts: keys that run an app, command, snippet, script or quicklink from anywhere, without
# opening Tendril first. Set them in Tendril: select something, Ctrl K, Set Shortcut.
"#;

/// The commented file, with this system's own default blur style.
fn template() -> String {
    template_for(default_blur_style(), Appearance::default().blur, touches_by_default())
}

/// The file with this system's defaults filled in. Whole lines only: `blur = true` is also the
/// end of `hide_on_blur = true`, and replacing that too turned closing on click-away off for
/// everyone on Windows and macOS in 0.1.0 and 0.1.1.
/// Blight's glow and gradient line start on, except on Windows, where Tendril follows Windows'
/// own design and they'd be out of place. They're a switch away in Appearance.
fn touches_by_default() -> bool {
    !cfg!(windows)
}

fn template_for(blur_style: &str, blur: bool, touches: bool) -> String {
    TEMPLATE
        .lines()
        .map(|line| match line {
            "blur_style = \"acrylic\"" => format!("blur_style = \"{blur_style}\""),
            "blur = true" => format!("blur = {blur}"),
            "glow = \"still\"" if !touches => "glow = \"off\"".to_string(),
            "gradient_divider = true" if !touches => "gradient_divider = false".to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// When config.toml last changed and how big it is: whether it needs reading again.
pub type Stamp = (std::time::SystemTime, u64);

pub fn stamp() -> Option<Stamp> {
    let meta = std::fs::metadata(path()).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

pub fn path() -> PathBuf {
    crate::data::dir(dirs::config_dir()).join("config.toml")
}

/// Reads config.toml, writing the commented default the first time. A file that doesn't parse
/// falls back to the defaults and says why on stderr rather than refusing to open.
pub fn load() -> Config {
    let path = path();
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let mut config = toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("tendril: {} has a mistake, using the defaults: {e}", path.display());
                Config::default()
            });
            undo_click_away_bug(&mut config);
            // 0.3.0 wrote a limit of 100,000 files into every new file; there's no limit now.
            if config.files.max_files == 100_000 {
                config.files.max_files = 0;
                let _ = set(Some("files"), "max_files", Value::Number(0.0));
            }
            config
        }
        Err(_) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, template());
            Config::default()
        }
    }
}

/// 0.1.0 and 0.1.1 wrote `hide_on_blur = false` into every new config.toml where blur starts
/// off (Windows, macOS, Wayland); see `template_for`. Turned back on once, then left to you.
fn undo_click_away_bug(config: &mut Config) {
    if Appearance::default().blur {
        return;
    }
    let marker = crate::data::dir(dirs::data_dir()).join("click-away-fixed");
    if marker.exists() {
        return;
    }
    if let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&marker, b"").is_ok() && !config.hide_on_blur {
        config.hide_on_blur = true;
        let _ = set(None, "hide_on_blur", Value::Bool(true));
        eprintln!("tendril: turned closing on click-away back on (an earlier version turned it off by mistake)");
    }
}

/// A value as TOML writes it.
#[derive(Clone)]
pub enum Value<'a> {
    Text(&'a str),
    Bool(bool),
    Number(f32),
    /// A list of text, written on one line: ["a", "b"].
    List(&'a [String]),
}

impl Value<'_> {
    fn literal(&self) -> String {
        match self {
            Value::Text(t) => {
                format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"").replace('\r', "").replace('\n', "\\n").replace('\t', "\\t"))
            }
            Value::List(items) => format!("[{}]", items.iter().map(|i| Value::Text(i).literal()).collect::<Vec<_>>().join(", ")),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => format!("{:.2}", n).trim_end_matches('0').trim_end_matches('.').to_string(),
        }
    }
}

/// Sets one key in config.toml, at the top level (`section` None) or in a [section],
/// changing only that line, or adding it if it isn't there.
pub fn set(section: Option<&str>, key: &str, value: Value) -> std::io::Result<()> {
    let path = path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| template());
    std::fs::write(&path, with(&text, section, key, &value.literal()))
}

/// Writes your shortcuts, in place of the ones in the file.
pub fn save_shortcuts(shortcuts: &[Shortcut]) -> std::io::Result<()> {
    let entries: Vec<Vec<(&str, Value)>> = shortcuts
        .iter()
        .map(|s| vec![("keys", Value::Text(&s.keys)), ("id", Value::Text(&s.id)), ("name", Value::Text(&s.name))])
        .collect();
    set_list("shortcut", &entries)
}

/// Replaces every `[[name]]` block in config.toml with these entries, each a list of
/// (key, value) pairs, keeping everything else in the file, comments included.
pub fn set_list(name: &str, entries: &[Vec<(&str, Value)>]) -> std::io::Result<()> {
    let path = path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| template());
    std::fs::write(&path, with_list(&text, name, entries))
}

fn with_list(text: &str, name: &str, entries: &[Vec<(&str, Value)>]) -> String {
    let header = format!("[[{name}]]");
    let lines: Vec<&str> = text.lines().collect();
    let mut kept: Vec<String> = Vec::with_capacity(lines.len());
    let mut first_block = None;
    let empty = format!("{name} = []");
    let mut i = 0;
    while i < lines.len() {
        // `name = []`, written when the list was emptied: replaced by whatever's written now.
        if lines[i].trim() == empty {
            i += 1;
            continue;
        }
        if lines[i].trim() == header {
            first_block.get_or_insert(kept.len());
            // The block: its header and the settings and blank lines after it. A comment or a
            // header starts whatever comes next.
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with(['[', '#']) {
                i += 1;
            }
            continue;
        }
        kept.push(lines[i].to_string());
        i += 1;
    }
    let mut blocks = Vec::new();
    for entry in entries {
        blocks.push(header.clone());
        blocks.extend(entry.iter().map(|(k, v)| format!("{k} = {}", v.literal())));
        blocks.push(String::new());
    }
    let at = first_block.unwrap_or_else(|| {
        if kept.last().is_some_and(|l| !l.trim().is_empty()) {
            kept.push(String::new());
        }
        kept.len()
    });
    kept.splice(at..at, blocks);
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    let text = kept.join("\n") + "\n";
    // No blocks at all would read as "not set" and bring the built-in examples back, so an empty
    // list is said out loud, at the top where TOML wants plain keys.
    if entries.is_empty() { with(&text, None, name, "[]") } else { text }
}

fn with(text: &str, section: Option<&str>, key: &str, literal: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let line = format!("{key} = {literal}");
    let is_key = |l: &str| l.trim_start().strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='));
    let is_header = |l: &str| l.trim_start().starts_with('[');
    // Where the section's lines run: from after its header (or the top) to the next header.
    let start = match section {
        None => Some(0),
        Some(name) => lines.iter().position(|l| l.trim() == format!("[{name}]")).map(|i| i + 1),
    };
    match start {
        Some(start) => {
            let end = lines[start..].iter().position(|l| is_header(l)).map_or(lines.len(), |i| start + i);
            if let Some(i) = (start..end).find(|&i| is_key(&lines[i])) {
                // A list written over several lines by hand goes, all of it, up to its "]".
                let value = lines[i].split_once('=').map_or("", |(_, v)| v).trim();
                if value.starts_with('[') && !value.contains(']') {
                    let close = (i + 1..end).find(|&j| lines[j].contains(']'));
                    if let Some(close) = close {
                        lines.drain(i + 1..=close);
                    }
                }
                lines[i] = line;
            } else {
                // After the section's last setting, so it doesn't land below a blank line or a
                // comment meant for the next section.
                let at = (start..end).rev().find(|&i| !lines[i].trim().is_empty() && !lines[i].trim_start().starts_with('#'));
                lines.insert(at.map_or(start, |i| i + 1), line);
            }
        }
        None => {
            lines.push(String::new());
            lines.push(format!("[{}]", section.unwrap_or_default()));
            lines.push(line);
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_to_the_defaults() {
        // This system's version of the file, as written on first run.
        let config: Config = toml::from_str(&template()).unwrap();
        let default = Config::default();
        assert_eq!(config.hotkey, default.hotkey);
        assert_eq!(config.search.len(), default.search.len());
        assert_eq!(config.theme, default.theme);
        assert!(config.appearance == default.appearance);
        assert_eq!(config.files, default.files);
        assert_eq!(config.skin_tone, default.skin_tone);
    }

    #[test]
    fn rewrites_lists_and_keeps_comments() {
        let text = with_list(
            TEMPLATE,
            "search",
            &[vec![("name", Value::Text("Kagi")), ("url", Value::Text("https://kagi.com/search?q={query}"))]],
        );
        let config: Config = toml::from_str(&text).unwrap();
        assert_eq!(config.search.len(), 1);
        assert_eq!(config.search[0].name, "Kagi");
        assert_eq!(config.quicklink.len(), 1, "the quicklinks are left alone");
        assert!(text.contains("# Your own links."), "the comment before the next list stays");
        assert!(text.contains("# Offered under your results"), "and the one before this list");

        let none = with_list(&text, "quicklink", &[]);
        let config: Config = toml::from_str(&none).unwrap();
        assert!(config.quicklink.is_empty());
        let added = with_list(
            &none,
            "quicklink",
            &[vec![("name", Value::Text("Docs")), ("keyword", Value::Text("d")), ("url", Value::Text("~/Documents"))]],
        );
        let config: Config = toml::from_str(&added).unwrap();
        assert_eq!(config.quicklink[0].url, "~/Documents");
        assert_eq!(config.search[0].name, "Kagi");
    }

    #[test]
    fn blur_off_leaves_click_away_on() {
        for blur in [true, false] {
            let config: Config = toml::from_str(&template_for("mica", blur, true)).unwrap();
            assert!(config.hide_on_blur, "closing on click-away stays on with blur {blur}");
            assert_eq!(config.appearance.blur, blur);
            assert_eq!(config.appearance.blur_style, "mica");
        }
    }

    #[test]
    fn touches_off_where_asked() {
        let config: Config = toml::from_str(&template_for("mica", false, false)).unwrap();
        assert_eq!(config.appearance.glow, "off");
        assert!(!config.appearance.gradient_divider);
        let config: Config = toml::from_str(&template_for("mica", false, true)).unwrap();
        assert_eq!(config.appearance.glow, "still");
        assert!(config.appearance.gradient_divider);
    }

    #[test]
    fn sets_one_line() {
        let text = with(TEMPLATE, Some("appearance"), "glow", "\"drift\"");
        let config: Config = toml::from_str(&text).unwrap();
        assert_eq!(config.appearance.glow, "drift");
        assert_eq!(text.lines().count(), TEMPLATE.lines().count());
        assert!(text.contains("# Colour glowing behind the list"));

        let text = with(&text, None, "theme", "\"moss\"");
        assert_eq!(toml::from_str::<Config>(&text).unwrap().theme, "moss");

        // Missing from an older file: added to the section, or the section added.
        let old = "theme = \"ember\"\n\n[appearance]\nblur = false\n\n[[search]]\nname = \"A\"\nurl = \"b\"\n";
        let text = with(old, Some("appearance"), "details", "true");
        let config: Config = toml::from_str(&text).unwrap();
        assert!(config.appearance.details && !config.appearance.blur);
        let text = with("theme = \"ember\"\n", Some("appearance"), "blur", "false");
        assert!(!toml::from_str::<Config>(&text).unwrap().appearance.blur);
    }

    #[test]
    fn sets_lists() {
        let folders = vec!["~/Projects".to_string(), "D:\\Work".to_string()];
        let text = with(TEMPLATE, Some("files"), "folders", &Value::List(&folders).literal());
        let config: Config = toml::from_str(&text).unwrap();
        assert_eq!(config.files.folders, folders);
        assert_eq!(text.lines().count(), TEMPLATE.lines().count());

        // Written over several lines by hand: replaced whole.
        let by_hand = "[files]\nexclude = [\n  \"a\",\n  \"b\",\n]\nhidden = true\n";
        let text = with(by_hand, Some("files"), "exclude", &Value::List(&["c".to_string()]).literal());
        let config: Config = toml::from_str(&text).unwrap();
        assert_eq!(config.files.exclude, ["c"]);
        assert!(config.files.hidden);
    }

    #[test]
    fn numbers_and_text() {
        assert_eq!(Value::Number(0.7).literal(), "0.7");
        assert_eq!(Value::Number(1.0).literal(), "1");
        assert_eq!(Value::Text("a\"b").literal(), "\"a\\\"b\"");
    }
}
