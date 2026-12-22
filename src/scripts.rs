//! Script commands: your own scripts, in a folder beside config.toml, found and run like any other
//! command. What they say about themselves is written as Raycast's script commands write it
//! (`# @raycast.title Say Hi`), so those work here too.

use crate::catalog::{Icon, Item, Kind, Run};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// How much of what a script prints is kept.
const MAX_OUTPUT: usize = 30_000;

/// What becomes of what a script prints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Tendril closes, and only speaks up if it fails.
    Silent,
    /// The last line, in the bar along the bottom.
    Compact,
    /// All of it, in Tendril.
    Full,
}

/// Something a script asks for before it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Argument {
    pub placeholder: String,
    pub optional: bool,
    /// Typed as dots.
    pub secret: bool,
    /// (what's shown, what the script gets), for one picked from a list; empty for one typed.
    pub choices: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct Script {
    pub path: PathBuf,
    pub mode: Mode,
    pub arguments: Vec<Argument>,
    pub confirm: bool,
}

pub fn folder() -> PathBuf {
    crate::data::dir(dirs::config_dir()).join("scripts")
}

/// When the folder or anything in it last changed, and how many are in it: whether to read it again.
pub type Stamp = (Option<std::time::SystemTime>, usize);

pub fn stamp() -> Stamp {
    let Ok(entries) = std::fs::read_dir(folder()) else { return (None, 0) };
    let times: Vec<_> = entries.flatten().map(|e| e.metadata().and_then(|m| m.modified()).ok()).collect();
    (times.iter().flatten().max().copied(), times.len())
}

/// The scripts in the folder, as things to find.
pub fn items() -> Vec<Item> {
    let Ok(entries) = std::fs::read_dir(folder()) else { return Vec::new() };
    let mut items: Vec<Item> = entries.flatten().filter_map(|e| item(&e.path())).collect();
    items.sort_by_key(|i| i.title.to_lowercase());
    items
}

fn item(path: &Path) -> Option<Item> {
    let name = path.file_name()?.to_str()?;
    // Raycast's own examples have ".template." in the name until they're filled in.
    if !path.is_file() || name.starts_with('.') || name.contains(".template.") || !runs(path) {
        return None;
    }
    let text = start_of(path)?;
    let about = headers(&text);
    let get = |key: &str| about.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    let icon = match get("icon") {
        Some(i) if emojis::get(i).is_some() => Icon::Emoji(i.into()),
        Some(i) if !i.contains("://") && path.with_file_name(i).is_file() => Icon::File(path.with_file_name(i)),
        _ => Icon::Builtin("terminal"),
    };
    let script = Script {
        path: path.to_path_buf(),
        mode: match get("mode") {
            Some("silent") => Mode::Silent,
            Some("fullOutput") => Mode::Full,
            _ => Mode::Compact,
        },
        arguments: ["argument1", "argument2", "argument3"].into_iter().filter_map(|k| argument(get(k)?)).collect(),
        confirm: get("needsConfirmation") == Some("true"),
    };
    Some(Item {
        id: format!("script:{name}"),
        title: get("title")
            .map_or_else(|| path.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_default(), Into::into),
        subtitle: get("packageName").or(get("description")).unwrap_or_default().into(),
        keywords: format!("script {name} {}", get("description").unwrap_or_default()),
        kind: Kind::Script,
        tint: if matches!(icon, Icon::Builtin(_)) { 7 } else { 0 },
        icon,
        run: Run::Script(script),
        path: Some(path.to_path_buf()),
    })
}

/// The first few kilobytes, where a script says what it is.
fn start_of(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut start = Vec::new();
    std::fs::File::open(path).ok()?.take(8 * 1024).read_to_end(&mut start).ok()?;
    Some(String::from_utf8_lossy(&start).into_owned())
}

/// `# @raycast.title Say Hi` as ("title", "Say Hi"), whatever the language's comments look like.
fn headers(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (before, rest) = line.split_once("@raycast.")?;
            if before.chars().any(char::is_alphanumeric) && !before.trim().eq_ignore_ascii_case("rem") {
                return None;
            }
            let (key, value) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            Some((key.to_string(), value.trim().to_string()))
        })
        .collect()
}

/// `{ "type": "text", "placeholder": "Name", "optional": true }`
fn argument(json: &str) -> Option<Argument> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |v: &serde_json::Value, key: &str| v.get(key).and_then(|t| t.as_str()).unwrap_or_default().to_string();
    let kind = text(&v, "type");
    let choices = v.get("data").and_then(|d| d.as_array()).filter(|_| kind == "dropdown");
    Some(Argument {
        placeholder: Some(text(&v, "placeholder")).filter(|p| !p.is_empty()).unwrap_or_else(|| "Text".into()),
        // Written both as true and as "true" out there.
        optional: v.get("optional").is_some_and(|o| o.as_bool().unwrap_or(o.as_str() == Some("true"))),
        secret: kind == "password",
        choices: choices.into_iter().flatten().map(|c| (text(c, "title"), text(c, "value"))).collect(),
    })
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Whether it's a script this system could run.
fn runs(path: &Path) -> bool {
    let known = matches!(extension(path).as_str(), "sh" | "bash" | "zsh" | "py" | "js" | "mjs" | "ts" | "rb" | "ps1");
    #[cfg(windows)]
    return known || matches!(extension(path).as_str(), "bat" | "cmd");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        known || path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
}

/// A program on the PATH.
fn find(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    names.iter().find_map(|name| {
        let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
        std::env::split_paths(&path).map(|dir| dir.join(&file)).find(|p| p.is_file())
    })
}

/// Git's own bash. Not whatever `bash` finds: on Windows that's often WSL's, which can't see the
/// script by its Windows path.
#[cfg(windows)]
fn git_bash() -> Option<PathBuf> {
    let beside = find(&["git"]).and_then(|git| Some(git.parent()?.parent()?.join(r"bin\bash.exe")));
    let usual = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"Git\bin\bash.exe"));
    beside.into_iter().chain(usual).find(|p| p.is_file())
}

fn command(path: &Path) -> Result<Command, String> {
    let with = |program: Option<PathBuf>, what: &str, args: &[&str]| {
        let mut c = Command::new(program.ok_or_else(|| format!("it needs {what}, which isn't installed"))?);
        c.args(args).arg(path);
        Ok(c)
    };
    // One marked as a program says itself what runs it, in its first line.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let marked = path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
        if marked && start_of(path).is_some_and(|t| t.starts_with("#!") || extension(path).is_empty()) {
            return Ok(Command::new(path));
        }
    }
    match extension(path).as_str() {
        // RemoteSigned: your own scripts run; ones marked as downloaded still don't.
        "ps1" if cfg!(windows) => with(
            find(&["pwsh", "powershell"]),
            "PowerShell",
            &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File"],
        ),
        "ps1" => with(find(&["pwsh"]), "PowerShell", &["-NoProfile", "-NonInteractive", "-File"]),
        "py" => with(find(&["python3", "python", "py"]), "Python", &[]),
        "js" | "mjs" => with(find(&["node", "bun"]), "Node", &[]),
        "ts" => with(find(&["bun", "node"]), "Bun", &[]),
        "rb" => with(find(&["ruby"]), "Ruby", &[]),
        #[cfg(windows)]
        "sh" | "bash" | "zsh" => with(git_bash(), "Git for Windows", &[]),
        #[cfg(windows)]
        "bat" | "cmd" => Ok(Command::new(path)),
        #[cfg(unix)]
        "zsh" => with(find(&["zsh"]), "zsh", &[]),
        #[cfg(unix)]
        "bash" => with(find(&["bash"]), "bash", &[]),
        _ => with(find(&["sh"]), "sh", &[]),
    }
}

/// Runs a script and waits for it: what it printed, or why it failed. Not for the UI thread.
pub fn run(script: &Script, arguments: &[String]) -> Result<String, String> {
    let mut command = command(&script.path)?;
    command.args(arguments).stdin(Stdio::null());
    if let Some(dir) = script.path.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let out = command.output().map_err(|e| e.to_string())?;
    let said = tidy(&decode(&out.stdout));
    if out.status.success() {
        return Ok(said);
    }
    // Its own words for what went wrong, wherever it put them.
    let error = tidy(&decode(&out.stderr));
    let code = out.status.code().map_or_else(|| "it was stopped".into(), |c| format!("it ended with code {c}"));
    Err([error, said].into_iter().find(|t| !t.is_empty()).unwrap_or(code))
}

fn decode(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    // Older Windows programs write in the console's own code page.
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
        let mut wide = vec![0u16; bytes.len()];
        let n = unsafe { MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide)) };
        if n > 0 {
            return String::from_utf16_lossy(&wide[..n as usize]);
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Without a terminal's colour codes, and no longer than fits.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_OUTPUT));
    let mut chars = text.trim_end().chars().peekable();
    let mut kept = 0;
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                // ESC [ … a letter
                Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
                // ESC ] … BEL or ESC \ (links and titles)
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' {
                            break;
                        }
                        if c == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\t' => out.push_str("    "),
            c if c.is_control() && c != '\n' => {}
            c => out.push(c),
        }
        kept += 1;
        if kept >= MAX_OUTPUT && chars.peek().is_some() {
            out.push_str("\n…");
            break;
        }
    }
    out
}

/// Text in lines of at most `width` characters, broken between words where it can be.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut rest: Vec<char> = line.chars().collect();
        while rest.len() > width {
            let cut = rest[..width].iter().rposition(|c| *c == ' ').filter(|&i| i > width / 2).map_or(width, |i| i + 1);
            lines.push(rest[..cut].iter().collect());
            rest.drain(..cut);
        }
        lines.push(rest.into_iter().collect());
    }
    lines
}

/// Makes a script to start from, under a name that isn't taken.
pub fn create() -> Result<PathBuf, String> {
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = if cfg!(windows) { "ps1" } else { "sh" };
    let path = (1..)
        .map(|n| dir.join(if n == 1 { format!("my-script.{ext}") } else { format!("my-script-{n}.{ext}") }))
        .find(|p| !p.exists())
        .expect("some name is free");
    let text =
        if cfg!(windows) { format!("{ABOUT}\nWrite-Output \"Hello!\"\n") } else { format!("#!/bin/sh\n\n{ABOUT}\necho \"Hello!\"\n") };
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(path)
}

const ABOUT: &str = r#"# What Tendril shows. Raycast's script commands are written the same way.
# @raycast.title My Script
# @raycast.packageName Scripts
# @raycast.icon 👋
#
# "silent" closes Tendril, "compact" shows the last line printed, "fullOutput" shows all of it.
# @raycast.mode compact
#
# Up to three things to ask for first, passed to the script in order:
# @raycast.argument1 { "type": "text", "placeholder": "Name", "optional": true }
# To be asked before it runs:
# @raycast.needsConfirmation false
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_raycast_headers() {
        let dir = std::env::temp_dir().join(format!("tendril-scripts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hi.py");
        let text = "#!/usr/bin/env python3\n# Required parameters:\n# @raycast.schemaVersion 1\n# @raycast.title Say Hi\n\
                    # @raycast.mode fullOutput\n# @raycast.packageName Greetings\n# @raycast.icon 👋\n\
                    # @raycast.argument1 { \"type\": \"text\", \"placeholder\": \"Name\" }\n\
                    # @raycast.argument2 { \"type\": \"dropdown\", \"placeholder\": \"Tone\", \"optional\": true, \"data\": [{\"title\": \"Warm\", \"value\": \"w\"}] }\n\
                    print('# @raycast.title no')\n";
        std::fs::write(&path, text).unwrap();
        let found = item(&path).unwrap();
        assert_eq!((found.title.as_str(), found.subtitle.as_str(), found.id.as_str()), ("Say Hi", "Greetings", "script:hi.py"));
        assert!(matches!(found.icon, Icon::Emoji(ref e) if e == "👋"));
        let Run::Script(script) = found.run else { panic!("runs a script") };
        assert_eq!(script.mode, Mode::Full);
        assert_eq!(script.arguments.len(), 2);
        assert!(!script.arguments[0].optional && script.arguments[1].optional);
        assert_eq!(script.arguments[1].choices, [("Warm".to_string(), "w".to_string())]);

        // One that says nothing about itself goes by its file's name.
        std::fs::write(dir.join("clean-up.py"), "print(1)").unwrap();
        assert_eq!(item(&dir.join("clean-up.py")).unwrap().title, "clean up");
        std::fs::write(dir.join("notes.txt"), "hello").unwrap();
        assert!(item(&dir.join("notes.txt")).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_starting_script_explains_itself() {
        let about = headers(ABOUT);
        let get = |k: &str| about.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("title"), Some("My Script"));
        assert_eq!(get("mode"), Some("compact"));
        assert!(argument(get("argument1").unwrap()).unwrap().optional);
    }

    #[test]
    fn output_is_tidied() {
        assert_eq!(tidy("\u{1b}[31mred\u{1b}[0m\r\n\tin\n\n"), "red\n    in");
        assert_eq!(tidy("\u{1b}]8;;https://a.b\u{7}link\u{1b}]8;;\u{7}"), "link");
        let long = tidy(&"x".repeat(MAX_OUTPUT + 50));
        assert!(long.ends_with("\n…") && long.len() < MAX_OUTPUT + 10);
        assert_eq!(wrap("one two three", 8), ["one two ", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\n\nb", 4), ["a", "", "b"]);
    }

    #[test]
    #[cfg(windows)]
    fn runs_and_says_why_not() {
        let dir = std::env::temp_dir().join(format!("tendril run {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, text: &str| {
            std::fs::write(dir.join(name), text).unwrap();
            Script { path: dir.join(name), mode: Mode::Full, arguments: Vec::new(), confirm: false }
        };
        let hi = script("hi.bat", "@echo off\r\necho hi %~1\r\n");
        assert_eq!(run(&hi, &["a b".into()]).as_deref(), Ok("hi a b"));
        let bad = script("bad.bat", "@echo off\r\necho went wrong 1>&2\r\nexit /b 3\r\n");
        assert_eq!(run(&bad, &[]).unwrap_err(), "went wrong");
        let quiet = script("quiet.bat", "@exit /b 3\r\n");
        assert_eq!(run(&quiet, &[]).unwrap_err(), "it ended with code 3");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
