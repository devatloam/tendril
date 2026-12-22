//! The Settings window (ui/settings.slint): every setting, with search engines, quicklinks,
//! snippets and file search's folders editable too. Made when it's opened and dropped when it's
//! closed. Settings are saved to config.toml the moment they change, and lists when an entry is
//! saved, then applied to the launcher through App, the same way its Appearance view applies them.

use crate::app::with_app;
use crate::{
    Choice, ChoiceGroup, Entry, Look, Prefs, SettingsWindow, Stored, Swatch, Theme, appearance, config, hotkey, palettes, system, update,
};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};

/// Set when a change from this window restarts Tendril, so the next one opens it again.
pub static REOPEN_AFTER_RESTART: AtomicBool = AtomicBool::new(false);

type Groups = &'static [(&'static str, &'static [&'static str])];

const GENERAL: Groups = &[("Starting", &["login", "hide_on_blur", "open_on"]), ("Updates", &["updates", "previews"])];
/// Drawn as pictures on the Appearance page; a row only among search results.
const THEME: Groups = &[("Theme", &["theme"])];
const LOOK: Groups = &[
    ("Style", &["style", "selection", "icons"]),
    ("See-through", &["blur", "blur_style", "opacity"]),
    ("Touches", &["glow", "gradient_divider", "skin_tone"]),
];
const LAYOUT: Groups = &[("Layout", &["size", "details"]), ("Before you type", &["favourites", "quick_keys", "headings"])];
const FILES: Groups = &[("Searching", &["index", "hidden", "gitignore", "recent"])];
const KEPT: Groups = &[("Kept and fetched", &["clipboard_history", "site_icons"])];
/// Each page's settings, for the search box.
const PAGES: &[(&str, &[Groups])] =
    &[("General", &[GENERAL]), ("Appearance", &[THEME, LOOK, LAYOUT]), ("Files", &[FILES]), ("Privacy", &[KEPT])];

thread_local! {
    static WINDOW: RefCell<Option<SettingsWindow>> = const { RefCell::new(None) };
    /// The lists as they are; an entry is written to config.toml when it's saved.
    static ENGINES: RefCell<Vec<config::Engine>> = const { RefCell::new(Vec::new()) };
    static LINKS: RefCell<Vec<config::Quicklink>> = const { RefCell::new(Vec::new()) };
    static SNIPPETS: RefCell<Vec<config::Snippet>> = const { RefCell::new(Vec::new()) };
    static ALIASES: RefCell<Vec<config::Alias>> = const { RefCell::new(Vec::new()) };
    static SHORTCUTS: RefCell<Vec<config::Shortcut>> = const { RefCell::new(Vec::new()) };
    /// File search's folders and patterns.
    static FILE_LISTS: RefCell<FileLists> = const { RefCell::new(FileLists { folders: Vec::new(), include: Vec::new(), exclude: Vec::new(), exclude_regex: Vec::new() }) };
    /// A change waiting for "Turn On" in the GPU question.
    static PENDING: Cell<Option<(&'static str, i32)>> = const { Cell::new(None) };
    /// The page that was showing before the search box took over, to go back to when it's cleared.
    static BEFORE_SEARCH: Cell<i32> = const { Cell::new(0) };
    /// Something kept, waiting for "Delete" in the confirm dialog.
    static PENDING_DELETE: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// A big folder just added, waiting for "Keep It" or "Choose Another".
    static PENDING_FOLDER: Cell<Option<String>> = const { Cell::new(None) };
}

struct FileLists {
    folders: Vec<String>,
    include: Vec<String>,
    exclude: Vec<String>,
    exclude_regex: Vec<String>,
}

impl FileLists {
    fn get(&mut self, name: &str) -> Option<&mut Vec<String>> {
        match name {
            "folders" => Some(&mut self.folders),
            "include" => Some(&mut self.include),
            "exclude" => Some(&mut self.exclude),
            "exclude_regex" => Some(&mut self.exclude_regex),
            _ => None,
        }
    }
}

/// The size it opens at, in points; the same as preferred-width and -height in settings.slint.
const OPENS_AT: (f64, f64) = (1100.0, 780.0);

/// Where the window was and how big, when it was last closed: "x y width height", in pixels.
fn place_path() -> std::path::PathBuf {
    crate::data::dir(dirs::data_dir()).join("settings-window")
}

fn saved_place() -> Option<(i32, i32, u32, u32)> {
    let text = std::fs::read_to_string(place_path()).ok()?;
    let mut n = text.split_whitespace();
    Some((n.next()?.parse().ok()?, n.next()?.parse().ok()?, n.next()?.parse().ok()?, n.next()?.parse().ok()?))
}

fn save_place(w: &SettingsWindow) {
    let (at, size) = (w.window().position(), w.window().size());
    if size.width > 0 && size.height > 0 {
        let _ = std::fs::write(place_path(), format!("{} {} {} {}", at.x, at.y, size.width, size.height));
    }
}

/// Opens the window at a page (0 General … 6 About), or brings it forward if it's open.
pub fn open(tab: i32) {
    let mut fresh = false;
    let made = WINDOW.with_borrow_mut(|slot| {
        if slot.is_none() {
            match crate::window::plain(SettingsWindow::new) {
                Ok(w) => {
                    let (frameless, corner, inset) = crate::window::settings_frame();
                    w.set_frameless(frameless);
                    w.set_corner(corner);
                    w.set_top_inset(inset);
                    wire(&w);
                    *slot = Some(w);
                    fresh = true;
                }
                Err(e) => {
                    eprintln!("tendril: couldn't open settings: {e}");
                    return false;
                }
            }
        }
        true
    });
    if !made {
        return;
    }
    let place = if fresh { saved_place() } else { None };
    with_window(|w| {
        w.set_tab(tab);
        fill(w);
        if let Err(e) = w.show() {
            eprintln!("tendril: couldn't show settings: {e}");
        }
        let weak = w.as_weak();
        let _ = slint::spawn_local(async move {
            if let Some(w) = weak.upgrade()
                && let Ok(winit) = w.window().winit_window().await
            {
                use slint::winit_030::winit::dpi::{PhysicalPosition, PhysicalSize};
                // The size it was left at, unless that's smaller than it opens at.
                let scale = winit.scale_factor();
                let size = match place {
                    Some((_, _, width, height)) if width as f64 >= OPENS_AT.0 * scale && height as f64 >= OPENS_AT.1 * scale => {
                        let _ = winit.request_inner_size(PhysicalSize::new(width, height));
                        PhysicalSize::new(width, height)
                    }
                    _ => winit.outer_size(),
                };
                // Where it was left, if all of it is still on a screen (one may have been unplugged).
                let on_screen = |x: i32, y: i32| {
                    winit.available_monitors().any(|m| {
                        let (at, screen) = (m.position(), m.size());
                        x >= at.x
                            && y >= at.y
                            && x + size.width as i32 <= at.x + screen.width as i32
                            && y + size.height as i32 <= at.y + screen.height as i32
                    })
                };
                if let Some((x, y, _, _)) = place
                    && on_screen(x, y)
                {
                    winit.set_outer_position(PhysicalPosition::new(x, y));
                } else if fresh && let Some(monitor) = winit.current_monitor().or_else(|| winit.primary_monitor()) {
                    // In the middle of the screen, where the system might put it anywhere. One
                    // already open stays where it is.
                    let (at, screen) = (monitor.position(), monitor.size());
                    let x = at.x + (screen.width as i32 - size.width as i32) / 2;
                    let y = at.y + (screen.height as i32 - size.height as i32) / 2;
                    winit.set_outer_position(PhysicalPosition::new(x, y));
                }
                crate::window::round(&winit);
                #[cfg(windows)]
                if w.global::<Look>().get_mica() {
                    let _ = window_vibrancy::apply_mica(&*winit, Some(w.global::<Theme>().get_dark()));
                }
                crate::window::focus(&winit);
            }
        });
    });
}

/// Shows the settings as they are now, if the window is open (file search's status changed).
/// The lists are left alone.
pub fn refresh() {
    with_window(|w| choices(w, &config::load()));
}

/// Only file search's status line: a few times a second while indexing.
pub fn show_files_status() {
    with_window(|w| w.global::<Prefs>().set_files_status(crate::files::status().into()));
}

fn with_window(f: impl FnOnce(&SettingsWindow)) {
    let w = WINDOW.with_borrow(|slot| slot.as_ref().map(ComponentHandle::clone_strong));
    if let Some(w) = w {
        f(&w);
    }
}

/// Closes the window and lets it go. Later, never from inside one of its own callbacks.
fn close() {
    with_window(|w| {
        if w.get_recording() {
            with_app(|a| a.pause_shortcut(false));
        }
        save_place(w);
        let _ = w.hide();
    });
    slint::Timer::single_shot(std::time::Duration::ZERO, || {
        WINDOW.with_borrow_mut(|slot| *slot = None);
    });
}

/// Everything the window shows, from config.toml as it is now.
fn fill(w: &SettingsWindow) {
    let config = config::load();
    choices(w, &config);
    let prefs = w.global::<Prefs>();

    let keys: Vec<SharedString> = hotkey::keycaps(&config.hotkey).into_iter().map(Into::into).collect();
    prefs.set_shortcut_keys(ModelRc::new(VecModel::from(keys)));
    let mut status = (String::new(), true);
    with_app(|a| status = a.shortcut_status());
    prefs.set_shortcut_note(status.0.into());
    prefs.set_shortcut_ok(status.1);

    ENGINES.with_borrow_mut(|e| *e = config.search.clone());
    LINKS.with_borrow_mut(|l| *l = config.quicklink.clone());
    // Older versions kept a new line as \n; the box shows it as one.
    SNIPPETS.with_borrow_mut(|s| {
        *s = config.snippet.iter().map(|s| config::Snippet { text: s.text.replace("\\n", "\n"), ..s.clone() }).collect()
    });
    ALIASES.with_borrow_mut(|a| *a = config.alias.clone());
    SHORTCUTS.with_borrow_mut(|s| *s = config.shortcut.clone());
    let f = &config.files;
    FILE_LISTS.with_borrow_mut(|l| {
        *l = FileLists {
            folders: f.folders.clone(),
            include: f.include.clone(),
            exclude: f.exclude.clone(),
            exclude_regex: f.exclude_regex.clone(),
        }
    });
    show_lists(w);
    show_stored(w);
    prefs.set_version(update::VERSION.into());
    theme(w);
}

/// Privacy: what's kept, where, and how big.
fn show_stored(w: &SettingsWindow) {
    let ranking = crate::usage::path();
    let mut stored = vec![Stored {
        key: "ranking".into(),
        title: "Ranking".into(),
        about: "What you open and pick, to order results".into(),
        path: ranking.to_string_lossy().as_ref().into(),
        size: crate::data::human(crate::data::size(&ranking)).into(),
        action: "Reset".into(),
    }];
    stored.extend(crate::data::kept().into_iter().map(|k| Stored {
        key: k.key.into(),
        title: k.title.into(),
        about: k.about.into(),
        path: k.path.to_string_lossy().as_ref().into(),
        size: crate::data::human(crate::data::size(&k.path)).into(),
        action: k.action.unwrap_or_default().into(),
    }));
    w.global::<Prefs>().set_stored(ModelRc::new(VecModel::from(stored)));
}

/// Where a kept thing is, for Show.
fn stored_path(key: &str) -> Option<std::path::PathBuf> {
    if key == "ranking" {
        return Some(crate::usage::path());
    }
    crate::data::kept().into_iter().find(|k| k.key == key).map(|k| k.path)
}

/// Asks before deleting something kept; `answer` does it.
fn ask_delete(key: &str) {
    let (key, title, message, label): (&'static str, &str, &str, &str) = match key {
        "ranking" => (
            "ranking",
            "Reset ranking?",
            "Tendril forgets what you've opened and what you picked for each search, so results go back to being ordered by name. Your favourites stay pinned.",
            "Reset",
        ),
        "clipboard" => {
            ("clipboard", "Clear clipboard history?", "Everything you've copied is deleted from Tendril. This can't be undone.", "Clear")
        }
        "files" => (
            "files",
            "Delete the file index?",
            "File search finds nothing until Tendril looks through your folders again, the next time it opens.",
            "Delete",
        ),
        "apps" => {
            ("apps", "Delete the app list?", "Your apps are found again on the next start. Until then the list stays as it is.", "Delete")
        }
        "icons" => ("icons", "Delete website icons?", "Quicklinks show a plain icon until theirs are fetched again.", "Delete"),
        "all" => (
            "all",
            "Delete everything but settings?",
            "Ranking, clipboard history, the file index, the app list and website icons are deleted. Your settings and favourites stay.",
            "Delete",
        ),
        _ => return,
    };
    confirm(title, message, label, "Cancel", true, "eraser");
    PENDING_DELETE.set(Some(key));
}

/// Shows the confirm dialog; `answer` gets what was pressed.
fn confirm(title: &str, message: &str, label: &str, cancel: &str, danger: bool, icon: &str) {
    with_window(|w| {
        w.set_confirm_title(title.into());
        w.set_confirm_message(message.into());
        w.set_confirm_label(label.into());
        w.set_confirm_cancel(cancel.into());
        w.set_confirm_danger(danger);
        let mut icons = crate::icons::Icons::default();
        w.set_confirm_icon(icons.builtin_solid(icon));
        w.set_confirm_open(true);
    });
}

/// Looks at how big a folder just added to file search is, off the UI thread, and if it's big
/// asks whether to keep it or choose one inside it.
fn check_folder(shown: String) {
    let files = config::load().files;
    let path = crate::paths::expand(&shown);
    with_window(|w| w.global::<Prefs>().set_files_status(format!("Looking at how big {shown} is…").into()));
    let _ = std::thread::Builder::new().name("folder-size".into()).spawn(move || {
        let big = crate::files::big(&path, &files);
        let _ = slint::invoke_from_event_loop(move || {
            show_files_status();
            let Some(found) = big else { return };
            // Found so far, in thousands: the count stops early, so it's "more than".
            let many = crate::files::thousands(found.min(crate::files::BIG) / 1000 * 1000);
            confirm(
                "That's a big folder",
                &format!(
                    "{shown} has more than {many} files and folders, so indexing it takes a while and keeps more memory \
                     in use. Choosing the folders inside it you need keeps Tendril quick."
                ),
                "Keep It",
                "Choose Another",
                false,
                "folder",
            );
            PENDING_FOLDER.set(Some(shown));
        });
    });
}

/// The system's folder picker, opening in `start`; the folder chosen goes in file search's list,
/// in place of `replacing` if that's given.
fn pick_folder(start: Option<std::path::PathBuf>, replacing: Option<String>) {
    let owner = handle();
    let _ = std::thread::Builder::new().name("folder-picker".into()).spawn(move || {
        let Some(path) = system::pick_folder(owner, start.as_deref()) else { return };
        let _ = slint::invoke_from_event_loop(move || {
            let shown = crate::paths::shorten_home(&path);
            let (added, changed) = FILE_LISTS.with_borrow_mut(|l| {
                let folders = &mut l.folders;
                folders.retain(|f| !f.trim().is_empty());
                let new = !folders.iter().any(|f| crate::paths::expand(f) == path);
                match replacing.and_then(|r| folders.iter().position(|f| *f == r)) {
                    Some(i) if new => folders[i] = shown.clone(),
                    Some(i) => _ = folders.remove(i),
                    None if new => folders.push(shown.clone()),
                    None => return (false, false),
                }
                (new, true)
            });
            if changed {
                save_file_list("folders");
            }
            with_window(show_lists);
            if added {
                check_folder(shown);
            }
        });
    });
}

/// The settings on each page, and the themes.
fn choices(w: &SettingsWindow, config: &config::Config) {
    let all = appearance::settings(config);
    let groups = |groups: Groups| -> ModelRc<ChoiceGroup> {
        let made: Vec<ChoiceGroup> = groups.iter().filter_map(|(title, keys)| group(&all, title, keys)).collect();
        ModelRc::new(VecModel::from(made))
    };
    let prefs = w.global::<Prefs>();
    prefs.set_general(groups(GENERAL));
    prefs.set_look(groups(LOOK));
    prefs.set_layout(groups(LAYOUT));
    prefs.set_files(groups(FILES));
    prefs.set_kept(groups(KEPT));
    prefs.set_themes(ModelRc::new(VecModel::from(swatches(config))));
    prefs.set_theme(all.iter().find(|s| s.key == "theme").map_or(0, |s| s.current as i32));
    prefs.set_files_status(crate::files::status().into());
    if w.get_tab() == SEARCH_TAB {
        found(w, &all);
    }
}

/// The page that shows what the search box found.
const SEARCH_TAB: i32 = 99;

/// One group of settings, of those of `keys` there are; None if none are.
fn group(all: &[appearance::Setting], title: &str, keys: &[&str]) -> Option<ChoiceGroup> {
    let mut icons = crate::icons::Icons::default();
    let choices: Vec<Choice> = keys
        .iter()
        .filter_map(|k| all.iter().find(|s| s.key == *k))
        .map(|s| {
            let labels: Vec<SharedString> = s.choices.iter().map(|(l, _)| l.as_str().into()).collect();
            let toggle = labels.len() == 2 && labels[0] == "On" && labels[1] == "Off";
            Choice {
                key: s.key.into(),
                title: s.title.into(),
                about: s.about.as_str().into(),
                icon: icons.builtin(s.icon),
                labels: ModelRc::new(VecModel::from(labels)),
                current: s.current as i32,
                toggle,
            }
        })
        .collect();
    (!choices.is_empty()).then(|| ChoiceGroup { title: title.into(), choices: ModelRc::new(VecModel::from(choices)) })
}

/// The themes as the Theme setting lists them (System first), each in its own colours.
fn swatches(config: &config::Config) -> Vec<Swatch> {
    let colours = |p: &palettes::Palette| (p.bg, p.panel, p.ink, p.blue);
    let light = palettes::find(&config.light_theme).unwrap_or(&palettes::PALETTES[0]);
    let dark = palettes::find(&config.dark_theme).unwrap_or(&palettes::PALETTES[0]);
    let ((bg, panel, ink, accent), (bg_2, panel_2, ink_2, _)) = (colours(light), colours(dark));
    let mut swatches = vec![Swatch { name: "System".into(), bg, panel, ink, accent, split: true, bg_2, panel_2, ink_2 }];
    swatches.extend(palettes::PALETTES.iter().map(|p| {
        let (bg, panel, ink, accent) = colours(p);
        Swatch { name: p.name.into(), bg, panel, ink, accent, split: false, bg_2: bg, panel_2: panel, ink_2: ink }
    }));
    swatches
}

/// The settings matching the search box, every word somewhere in a setting's name, description
/// or choices, grouped under the page each is on.
fn found(w: &SettingsWindow, all: &[appearance::Setting]) {
    let words: Vec<String> = w.get_search().to_lowercase().split_whitespace().map(str::to_string).collect();
    let matches = |key: &str| {
        all.iter().find(|s| s.key == key).is_some_and(|s| {
            let text =
                format!("{} {} {}", s.title, s.about, s.choices.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(" ")).to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        })
    };
    let made: Vec<ChoiceGroup> = PAGES
        .iter()
        .filter_map(|(page, groups)| {
            let keys: Vec<&str> =
                groups.iter().flat_map(|g| g.iter()).flat_map(|(_, keys)| keys.iter().copied()).filter(|k| matches(k)).collect();
            group(all, page, &keys)
        })
        .collect();
    w.global::<Prefs>().set_found(ModelRc::new(VecModel::from(made)));
}

fn show_lists(w: &SettingsWindow) {
    let prefs = w.global::<Prefs>();
    let model = |entries: Vec<Entry>| ModelRc::new(VecModel::from(entries));
    let entry = |name: &str, keyword: &str, url: &str| Entry { name: name.into(), keyword: keyword.into(), url: url.into() };
    prefs.set_engines(model(ENGINES.with_borrow(|e| e.iter().map(|e| entry(&e.name, "", &e.url)).collect())));
    prefs.set_links(model(LINKS.with_borrow(|l| l.iter().map(|l| entry(&l.name, &l.keyword, &l.url)).collect())));
    prefs.set_snippets(model(SNIPPETS.with_borrow(|s| s.iter().map(|s| entry(&s.name, &s.keyword, &s.text)).collect())));
    prefs.set_aliases(model(ALIASES.with_borrow(|a| {
        a.iter().map(|a| entry(&a.word, "", &format!("Opens {}", if a.name.is_empty() { &a.id } else { &a.name }))).collect()
    })));
    prefs.set_shortcuts(model(SHORTCUTS.with_borrow(|s| {
        s.iter()
            .map(|s| {
                entry(if s.name.is_empty() { &s.id } else { &s.name }, &crate::hotkey::keycaps(&s.keys).join(" "), "Runs from anywhere")
            })
            .collect()
    })));
    let strings = |list: &[String]| -> ModelRc<SharedString> {
        ModelRc::new(VecModel::from(list.iter().map(|s| s.as_str().into()).collect::<Vec<SharedString>>()))
    };
    FILE_LISTS.with_borrow(|l| {
        prefs.set_folders(strings(&l.folders));
        prefs.set_include(strings(&l.include));
        prefs.set_exclude(strings(&l.exclude));
        prefs.set_exclude_regex(strings(&l.exclude_regex));
    });
}

/// One entry saved from its editor: checked, put in its list, and the list written to
/// config.toml. Says what's wrong instead when it can't be saved.
fn save_entry(list: &str, i: usize, name: &str, keyword: &str, value: &str) -> Result<(), &'static str> {
    let (name, keyword) = (name.trim(), keyword.trim());
    if keyword.contains(char::is_whitespace) {
        return Err("A keyword is one word.");
    }
    match list {
        "search" => {
            let url = value.trim();
            if name.is_empty() {
                return Err("Give it a name.");
            }
            if !url.contains("{query}") {
                return Err("Put {query} in the address, where the search words go.");
            }
            ENGINES.with_borrow_mut(|e| e.get_mut(i).map(|e| *e = config::Engine { name: name.into(), url: url.into() }));
            save_engines();
        }
        "quicklink" => {
            let url = value.trim();
            if name.is_empty() || url.is_empty() {
                return Err("It needs a name and an address.");
            }
            LINKS.with_borrow_mut(|l| {
                l.get_mut(i).map(|l| *l = config::Quicklink { name: name.into(), keyword: keyword.to_lowercase(), url: url.into() })
            });
            save_links();
        }
        "snippet" => {
            if name.is_empty() || value.trim().is_empty() {
                return Err("It needs a name and some text.");
            }
            SNIPPETS.with_borrow_mut(|s| {
                s.get_mut(i).map(|s| *s = config::Snippet { name: name.into(), keyword: keyword.to_lowercase(), text: value.into() })
            });
            save_snippets();
        }
        "alias" => {
            if name.is_empty() {
                return Err("Type a word.");
            }
            if name.contains(char::is_whitespace) {
                return Err("An alias is one word.");
            }
            ALIASES.with_borrow_mut(|a| a.get_mut(i).map(|a| a.word = name.to_lowercase()));
            save_aliases();
        }
        _ => {}
    }
    Ok(())
}

/// Takes an entry out of its list, and saves the list.
fn remove_entry(list: &str, i: usize) {
    let take = |len: usize| i < len;
    match list {
        "search" => {
            ENGINES.with_borrow_mut(|e| take(e.len()).then(|| e.remove(i)));
            save_engines();
        }
        "quicklink" => {
            LINKS.with_borrow_mut(|l| take(l.len()).then(|| l.remove(i)));
            save_links();
        }
        "snippet" => {
            SNIPPETS.with_borrow_mut(|s| take(s.len()).then(|| s.remove(i)));
            save_snippets();
        }
        "alias" => {
            ALIASES.with_borrow_mut(|a| take(a.len()).then(|| a.remove(i)));
            save_aliases();
        }
        "shortcut" => {
            SHORTCUTS.with_borrow_mut(|s| take(s.len()).then(|| s.remove(i)));
            if let Err(e) = config::save_shortcuts(&SHORTCUTS.with_borrow(|s| s.clone())) {
                save_failed(e);
            }
            with_app(|a| a.settings_changed());
        }
        _ => {}
    }
}

/// Whether an entry was never filled in: one made by Add and then cancelled.
fn blank(list: &str, i: usize) -> bool {
    match list {
        "search" => ENGINES.with_borrow(|e| e.get(i).is_some_and(|e| e.name.is_empty() && e.url.is_empty())),
        "quicklink" => LINKS.with_borrow(|l| l.get(i).is_some_and(|l| l.name.is_empty() && l.url.is_empty())),
        "snippet" => SNIPPETS.with_borrow(|s| s.get(i).is_some_and(|s| s.name.is_empty() && s.text.is_empty())),
        _ => false,
    }
}

/// Saves one of file search's lists, leaving out entries not filled in yet. The launcher looks
/// through the folders again the next time it opens, or now with Index Now.
fn save_file_list(name: &'static str) {
    let list = FILE_LISTS
        .with_borrow_mut(|l| l.get(name).map(|v| v.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>()));
    let Some(list) = list else { return };
    if let Err(e) = config::set(Some("files"), name, config::Value::List(&list)) {
        with_window(|w| w.global::<Prefs>().set_files_status(format!("Couldn't save: {e}").into()));
    }
    with_app(|a| a.settings_changed());
}

fn list_name(name: &str) -> Option<&'static str> {
    ["folders", "include", "exclude", "exclude_regex"].into_iter().find(|n| *n == name)
}

/// The same colours as the launcher.
fn theme(w: &SettingsWindow) {
    let mut palette = &palettes::PALETTES[0];
    let mut flags = (false, false);
    with_app(|a| {
        palette = a.palette();
        let c = a.config.borrow();
        flags = (c.appearance.selection == "blue", c.appearance.icons == "bold");
    });
    let t = w.global::<Theme>();
    palettes::apply(&t, palette);
    t.set_blue_selection(flags.0);
    t.set_bold_icons(flags.1);
    if crate::fluent::on() {
        let (on_dark, on_light) = crate::fluent::apply(&t);
        let look = w.global::<Look>();
        look.set_fluent(true);
        // Mica needs a see-through window, which only the GPU renderer draws on Windows.
        look.set_mica(cfg!(windows) && crate::window::is_gpu());
        look.set_accent_on_dark(on_dark);
        look.set_accent_on_light(on_light);
    }
}

fn wire(w: &SettingsWindow) {
    let prefs = w.global::<Prefs>();
    prefs.on_chosen(|key, index| choose(&key, index));
    w.on_searched(|text| {
        with_window(|w| {
            if text.trim().is_empty() {
                if w.get_tab() == SEARCH_TAB {
                    w.set_tab(BEFORE_SEARCH.get());
                }
                return;
            }
            if w.get_tab() != SEARCH_TAB {
                BEFORE_SEARCH.set(w.get_tab());
                w.set_tab(SEARCH_TAB);
            }
            found(w, &appearance::settings(&config::load()));
        })
    });
    w.on_dismiss(close);
    // Its own title bar, where the window has no frame from the system.
    w.on_drag(|| {
        with_window(|w| {
            let _ = w.window().with_winit_window(|winit| winit.drag_window());
        })
    });
    w.on_maximize(|| {
        with_window(|w| {
            let _ = w.window().with_winit_window(|winit| winit.set_maximized(!winit.is_maximized()));
        })
    });
    w.on_minimize(|| {
        with_window(|w| {
            let _ = w.window().with_winit_window(|winit| winit.set_minimized(true));
        })
    });
    w.window().on_close_requested(|| {
        close();
        slint::CloseRequestResponse::KeepWindowShown
    });
    prefs.on_start_recording(|| {
        with_app(|a| a.pause_shortcut(true));
        with_window(|w| w.global::<Prefs>().set_recording(true));
    });
    prefs.on_stop_recording(|| {
        with_app(|a| a.pause_shortcut(false));
        with_window(|w| w.global::<Prefs>().set_recording(false));
    });
    w.on_record(|text, control, alt, shift, meta| {
        let Some(combo) = hotkey::shortcut(&text, control, alt, shift, meta) else { return false };
        let mut taken = Err(String::new());
        with_app(|a| taken = a.take_shortcut(&combo));
        with_window(|w| {
            let prefs = w.global::<Prefs>();
            match taken {
                Ok(()) => {
                    with_app(|a| a.pause_shortcut(false));
                    prefs.set_recording(false);
                    fill(w);
                    prefs.set_shortcut_note("Saved".into());
                }
                Err(e) => {
                    prefs.set_shortcut_note(format!("Not those: {e}. Try others.").into());
                    prefs.set_shortcut_ok(false);
                }
            }
        });
        true
    });
    prefs.on_entry_saved(|list, i, name, keyword, value| {
        let saved = save_entry(&list, i as usize, &name, &keyword, &value);
        with_window(show_lists);
        saved.err().unwrap_or_default().into()
    });
    prefs.on_entry_added(|list| {
        match list.as_str() {
            "search" => ENGINES.with_borrow_mut(|e| e.push(config::Engine { name: String::new(), url: String::new() })),
            "quicklink" => {
                LINKS.with_borrow_mut(|l| l.push(config::Quicklink { name: String::new(), keyword: String::new(), url: String::new() }))
            }
            "snippet" => {
                SNIPPETS.with_borrow_mut(|s| s.push(config::Snippet { name: String::new(), keyword: String::new(), text: String::new() }))
            }
            _ => return,
        }
        with_window(show_lists);
    });
    prefs.on_entry_removed(|list, i| {
        remove_entry(&list, i as usize);
        with_window(show_lists);
    });
    // Added, then cancelled before it was ever saved: it goes again.
    prefs.on_entry_cancelled(|list, i| {
        if blank(&list, i as usize) {
            remove_entry(&list, i as usize);
            with_window(show_lists);
        }
    });
    prefs.on_list_committed(|name, i, text| {
        let Some(name) = list_name(&name) else { return };
        let changed = FILE_LISTS.with_borrow_mut(|l| {
            let entry = l.get(name).and_then(|v| v.get_mut(i as usize));
            match entry {
                Some(entry) if *entry != text.as_str() => {
                    *entry = text.to_string();
                    true
                }
                _ => false,
            }
        });
        if changed {
            save_file_list(name);
            if name == "folders" && !text.trim().is_empty() {
                check_folder(text.trim().to_string());
            }
        }
    });
    prefs.on_list_add(|name| {
        let Some(name) = list_name(&name) else { return };
        FILE_LISTS.with_borrow_mut(|l| {
            if let Some(v) = l.get(name) {
                v.push(String::new());
            }
        });
        with_window(show_lists);
    });
    prefs.on_list_remove(|name, i| {
        let Some(name) = list_name(&name) else { return };
        FILE_LISTS.with_borrow_mut(|l| {
            if let Some(v) = l.get(name)
                && (i as usize) < v.len()
            {
                v.remove(i as usize);
            }
        });
        save_file_list(name);
        with_window(show_lists);
    });
    prefs.on_pick_folder(|| pick_folder(None, None));
    prefs.on_index_now(|| {
        with_app(|a| a.index_files(true));
        show_files_status();
    });
    prefs.on_check_updates(check_updates);
    prefs.on_open_file(|| {
        if let Err(e) = system::open(&config::path().to_string_lossy()) {
            with_window(|w| w.global::<Prefs>().set_update_note(format!("Couldn't open it: {e}").into()));
        }
    });
    w.on_answer(|yes| {
        with_window(|w| w.set_confirm_open(false));
        if let Some((key, delta)) = PENDING.take()
            && yes
        {
            apply(key, delta);
        }
        // "Choose Another": the picker again, inside the big folder.
        if let Some(shown) = PENDING_FOLDER.take()
            && !yes
        {
            pick_folder(Some(crate::paths::expand(&shown)), Some(shown));
        }
        if let Some(key) = PENDING_DELETE.take()
            && yes
        {
            let mut result = Err(String::from("Tendril isn't running"));
            with_app(|a| result = a.delete_data(key));
            with_window(|w| {
                let prefs = w.global::<Prefs>();
                prefs.set_data_note(result.unwrap_or_else(|e| format!("Couldn't delete it: {e}")).into());
                show_stored(w);
                prefs.set_files_status(crate::files::status().into());
            });
        }
    });
    prefs.on_data_show(|key| {
        let Some(path) = stored_path(&key) else { return };
        // A file is shown selected in its folder; a folder (or a file not made yet) is opened.
        let shown = if path.is_file() {
            system::reveal(&path)
        } else {
            let folder = if path.is_dir() { path } else { path.parent().map(|p| p.to_path_buf()).unwrap_or(path) };
            let _ = std::fs::create_dir_all(&folder);
            system::open(&folder.to_string_lossy())
        };
        if let Err(e) = shown {
            with_window(|w| w.global::<Prefs>().set_data_note(format!("Couldn't show it: {e}").into()));
        }
    });
    prefs.on_data_delete(|key| ask_delete(&key));
    w.on_resize(|dir| {
        use slint::winit_030::winit::window::ResizeDirection as R;
        let direction = match dir.as_str() {
            "n" => R::North,
            "s" => R::South,
            "e" => R::East,
            "w" => R::West,
            "ne" => R::NorthEast,
            "nw" => R::NorthWest,
            "se" => R::SouthEast,
            _ => R::SouthWest,
        };
        with_window(|w| {
            let _ = w.window().with_winit_window(|winit| winit.drag_resize_window(direction));
        });
    });
}

/// A setting set to its `index`th choice, asking first when that means drawing with the GPU or
/// finding hidden files.
fn choose(key: &str, index: i32) {
    let config = config::load();
    let Some(setting) = appearance::settings(&config).into_iter().find(|s| s.key == key) else { return };
    let delta = index - setting.current as i32;
    if delta == 0 {
        return;
    }
    let key = setting.key;
    let mut question = None;
    with_app(|a| question = a.question(key, delta));
    if let Some((title, message, icon)) = question {
        confirm(title, &message, "Turn On", "Cancel", false, icon);
        PENDING.set(Some((key, delta)));
        return;
    }
    apply(key, delta);
}

fn apply(key: &'static str, delta: i32) {
    REOPEN_AFTER_RESTART.store(true, Ordering::SeqCst);
    with_app(|a| a.apply_setting(key, delta));
    // Not restarting after all: nothing to reopen.
    if !crate::app::RESTART.load(Ordering::SeqCst) {
        REOPEN_AFTER_RESTART.store(false, Ordering::SeqCst);
    }
    // Settings and colours as they are now; the lists, which aren't settings, stay as they are.
    with_window(|w| {
        choices(w, &config::load());
        theme(w);
    });
}

/// Tells the window a list couldn't be written.
fn save_failed(e: std::io::Error) {
    with_window(|w| w.global::<Prefs>().set_update_note(format!("Couldn't save: {e}").into()));
}

/// Saves the engines that have both a name and an address.
fn save_engines() {
    let engines = ENGINES.with_borrow(|e| e.clone());
    let entries: Vec<Vec<(&str, config::Value)>> = engines
        .iter()
        .filter(|e| !e.name.trim().is_empty() && !e.url.trim().is_empty())
        .map(|e| vec![("name", config::Value::Text(e.name.trim())), ("url", config::Value::Text(e.url.trim()))])
        .collect();
    if let Err(e) = config::set_list("search", &entries) {
        save_failed(e);
    }
    with_app(|a| a.settings_changed());
}

fn save_links() {
    let links = LINKS.with_borrow(|l| l.clone());
    let entries: Vec<Vec<(&str, config::Value)>> = links
        .iter()
        .filter(|l| !l.name.trim().is_empty() && !l.url.trim().is_empty())
        .map(|l| {
            let mut entry = vec![("name", config::Value::Text(l.name.trim()))];
            if !l.keyword.trim().is_empty() {
                entry.push(("keyword", config::Value::Text(l.keyword.trim())));
            }
            entry.push(("url", config::Value::Text(l.url.trim())));
            entry
        })
        .collect();
    if let Err(e) = config::set_list("quicklink", &entries) {
        save_failed(e);
    }
    with_app(|a| a.settings_changed());
}

/// The window's handle, so the folder picker opens in front of it (Windows); 0 elsewhere.
#[cfg(windows)]
fn handle() -> isize {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let mut owner = 0;
    with_window(|w| {
        let _ = w.window().with_winit_window(|winit| {
            if let Ok(handle) = winit.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                owner = h.hwnd.get();
            }
        });
    });
    owner
}

#[cfg(not(windows))]
fn handle() -> isize {
    0
}

/// Saves the aliases that have a word, one word each.
fn save_aliases() {
    let aliases = ALIASES.with_borrow(|a| a.clone());
    let entries: Vec<Vec<(&str, config::Value)>> = aliases
        .iter()
        .filter(|a| !a.word.is_empty() && !a.word.contains(char::is_whitespace))
        .map(|a| vec![("word", config::Value::Text(&a.word)), ("id", config::Value::Text(&a.id)), ("name", config::Value::Text(&a.name))])
        .collect();
    if let Err(e) = config::set_list("alias", &entries) {
        save_failed(e);
    }
    with_app(|a| a.settings_changed());
}

/// Saves the snippets that have a name and some text.
fn save_snippets() {
    let snippets = SNIPPETS.with_borrow(|s| s.clone());
    let entries: Vec<Vec<(&str, config::Value)>> = snippets
        .iter()
        .filter(|s| !s.name.trim().is_empty() && !s.text.is_empty())
        .map(|s| {
            let mut entry = vec![("name", config::Value::Text(s.name.trim()))];
            if !s.keyword.trim().is_empty() {
                entry.push(("keyword", config::Value::Text(s.keyword.trim())));
            }
            entry.push(("text", config::Value::Text(&s.text)));
            entry
        })
        .collect();
    if let Err(e) = config::set_list("snippet", &entries) {
        save_failed(e);
    }
    with_app(|a| a.settings_changed());
}

/// "Check for Updates" in About: asks GitHub and says what came of it here; the launcher then
/// installs or offers it as its Updates setting says.
fn check_updates() {
    with_window(|w| w.global::<Prefs>().set_update_note("Checking…".into()));
    let _ = std::thread::Builder::new().name("settings-update".into()).spawn(|| {
        let result = update::check();
        let _ = slint::invoke_from_event_loop(move || {
            let note = match &result {
                Ok(found) => match &found.release {
                    Some(r) if update::newer(&r.version, update::VERSION) => {
                        format!("Tendril {} is out. It's on its way, as your Updates setting says.", r.version)
                    }
                    _ => format!("You're on the latest version ({}).", update::VERSION),
                },
                Err(e) => format!("Couldn't check: {e}"),
            };
            with_window(|w| w.global::<Prefs>().set_update_note(note.into()));
            with_app(|a| a.update_checked(result, false));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_on_a_page() {
        let all = appearance::settings(&config::Config::default());
        let placed: Vec<&str> =
            [GENERAL, THEME, LOOK, LAYOUT, FILES, KEPT].iter().flat_map(|g| g.iter()).flat_map(|(_, k)| k.iter().copied()).collect();
        for s in &all {
            assert!(placed.contains(&s.key), "{} isn't on any page", s.key);
        }
        let searched: Vec<&str> =
            PAGES.iter().flat_map(|(_, groups)| groups.iter()).flat_map(|g| g.iter()).flat_map(|(_, k)| k.iter().copied()).collect();
        assert_eq!(placed.len(), searched.len(), "the search box looks at every page");
    }

    #[test]
    fn entries_are_checked_before_saving() {
        assert_eq!(
            save_entry("search", 0, "Kagi", "", "https://kagi.com/search"),
            Err("Put {query} in the address, where the search words go.")
        );
        assert_eq!(save_entry("quicklink", 0, "GitHub", "g h", "https://github.com"), Err("A keyword is one word."));
        assert_eq!(save_entry("snippet", 0, "Sign-off", "", "  "), Err("It needs a name and some text."));
        assert_eq!(save_entry("alias", 0, "two words", "", ""), Err("An alias is one word."));
    }
}
