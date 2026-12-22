//! Turns what you typed into the list: the calculator, matches best first, then the fallbacks.

use crate::calc;
use crate::catalog::{Icon, Item, Kind, Run};
use crate::config::{Alias, Engine, Quicklink};
use crate::usage::Usage;
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Matcher, Utf32Str};

pub enum Line {
    Section(String),
    Item(Item),
    /// Nothing matched and there's nowhere else to search it: said over the shapes.
    Empty(String),
    /// What you use most, shown before you type, as tiles or a list.
    Favourites(Vec<Item>),
    /// A big welcome, with the shapes: the walkthrough's first and last steps.
    Hero(String, String),
    /// The emoji picker's cells, side by side.
    Grid(Vec<Item>),
    /// Lines of text, as a terminal shows them, and the item they're all for.
    Text(Item, Vec<String>),
}

const MAX_RESULTS: usize = 40;
const SUGGESTIONS: usize = 6;

/// What the list is made from.
pub struct Sources<'a> {
    pub catalog: &'a [Item],
    /// Files matching what's typed, found on the file search thread (files.rs).
    pub files: &'a [Item],
    /// How many files matched in all, of which `files` are the best.
    pub files_total: usize,
    /// File search hasn't answered for what's typed yet: don't say nothing matched.
    pub files_pending: bool,
    pub usage: &'a Usage,
    pub aliases: &'a [Alias],
    pub engines: &'a [Engine],
    pub links: &'a [Quicklink],
}

pub fn lines(query: &str, s: &Sources, matcher: &mut Matcher) -> Vec<Line> {
    let Sources { catalog, files, files_total, files_pending, usage, aliases, engines, links } = *s;
    if crate::paths::is_path(query) {
        let found = crate::paths::entries(query);
        if found.is_empty() {
            return vec![Line::Empty("Nothing there matches".into())];
        }
        return std::iter::once(Line::Section("Files".into())).chain(found.into_iter().map(Line::Item)).collect();
    }
    let query = query.trim();
    if query.is_empty() {
        return root(catalog, usage);
    }
    let mut lines = Vec::new();
    let mut keyword_used = false;

    let answer = calc::evaluate(query);
    // A quicklink's keyword and some text: that link, filled in, first.
    if let Some((word, rest)) = query.split_once(' ')
        && !rest.trim().is_empty()
        && let Some(link) = links.iter().find(|l| l.takes_text() && crate::catalog::keyword_of(l) == word.to_lowercase())
    {
        keyword_used = true;
        lines.push(Line::Section("Quicklink".into()));
        lines.push(Line::Item(filled_link(link, rest.trim())));
    }
    // owner/repo, as GitHub names a repository: your GitHub quicklink, filled in, first, as if
    // you'd typed its keyword.
    if !keyword_used
        && answer.is_none()
        && is_repo(query)
        && let Some(link) = links.iter().find(|l| l.takes_text() && crate::sites::host(&l.url).is_some_and(|h| h == "github.com"))
    {
        keyword_used = true;
        lines.push(Line::Section("Quicklink".into()));
        lines.push(Line::Item(filled_link(link, query)));
    }

    if let Some(answer) = answer {
        lines.push(Line::Section("Calculator".into()));
        lines.push(Line::Item(Item {
            id: "calc".into(),
            title: query.into(),
            subtitle: answer.shown,
            keywords: "Answer".into(),
            kind: Kind::Calculator,
            icon: Icon::Builtin("calculator"),
            tint: 7,
            run: Run::Copy(answer.plain),
            path: None,
        }));
    }

    let matches = ranked(query, catalog, usage, aliases, matcher);
    let nothing = matches.is_empty() && lines.is_empty() && files.is_empty() && !files_pending;
    if !matches.is_empty() {
        lines.push(Line::Section("Results".into()));
        lines.extend(matches.into_iter().map(|i| Line::Item(i.clone())));
    }

    let mut file_lines = Vec::new();
    if !files.is_empty() {
        file_lines.push(Line::Section("Files".into()));
        file_lines.extend(files.iter().cloned().map(Line::Item));
        // More matched than fit here: the rest are a row away.
        if files_total > files.len() {
            file_lines.push(Line::Item(Item {
                id: "all-files".into(),
                title: format!("Show All {} Files", crate::files::thousands(files_total)),
                subtitle: format!("matching “{}”", shorten(query, 40)),
                keywords: String::new(),
                kind: Kind::Fallback,
                icon: Icon::Builtin("folder"),
                tint: 7,
                run: Run::AllFiles,
                path: None,
            }));
        }
    }
    // Files only go above the searches when one has what you typed in its name; letters found
    // loosely across a name are a guess, and you more likely meant to search the web.
    let lower = query.to_lowercase();
    let files_close = files.iter().any(|f| {
        let name = f.title.to_lowercase();
        lower.split_whitespace().all(|w| name.contains(w))
    });
    if files_close {
        lines.append(&mut file_lines);
    }

    let mut elsewhere = Vec::new();
    if let Some(url) = as_url(query) {
        elsewhere.push(fallback("open-url", "Open URL", query, "link", 7, url));
    }
    let mut searches = Vec::new();
    for engine in engines {
        let url = engine.url.replace("{query}", &encode(query));
        let title = format!("Search {}", engine.name);
        searches.push(fallback(&engine.name, &title, query, "globe", 7, url));
    }
    for link in links.iter().filter(|l| l.takes_text() && !keyword_used) {
        let target = crate::catalog::link_target(&fill(&link.url, query));
        let mut item = fallback(&link.name, &format!("Open {}", link.name), query, "link", 7, String::new());
        item.run = target;
        searches.push(item);
    }
    // The one you pick most often first; the order in config.toml otherwise.
    searches.sort_by_key(|i| std::cmp::Reverse(usage.bonus(&i.id, query)));
    elsewhere.extend(searches);
    // Nothing matched but it can still be searched for: the searches move up to where results
    // were, as Raycast does, rather than sitting under a big "nothing matches" that came and went
    // as you typed.
    if nothing && elsewhere.is_empty() {
        lines.push(Line::Empty(format!("Nothing matches “{}”", shorten(query, 40))));
    } else if !elsewhere.is_empty() {
        lines.push(Line::Section(format!("Use “{}” with…", shorten(query, 40))));
        lines.extend(elsewhere.into_iter().map(Line::Item));
    }
    lines.append(&mut file_lines);
    lines
}

/// A quicklink with the text put in, as a row.
fn filled_link(link: &Quicklink, text: &str) -> Item {
    let filled = fill(&link.url, text);
    Item {
        id: format!("link:{}", link.name),
        title: format!("{}: {}", link.name, shorten(text, 50)),
        subtitle: shorten(&filled, 60),
        keywords: String::new(),
        kind: Kind::Link,
        icon: Icon::Builtin("link"),
        tint: 7,
        run: crate::catalog::link_target(&filled),
        path: None,
    }
}

/// `owner/repo`: letters, digits and dashes, a slash, and a name that may have dots and
/// underscores too. Both halves need a letter, so a sum like 6/3 isn't one.
fn is_repo(s: &str) -> bool {
    let Some((owner, repo)) = s.split_once('/') else { return false };
    let part = |p: &str, extra: &[char]| {
        !p.is_empty()
            && p.chars().any(|c| c.is_ascii_alphabetic())
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || extra.contains(&c))
    };
    part(owner, &[]) && part(repo, &['.', '_']) && !owner.starts_with('-')
}

/// A quicklink's address with the text put in: {query} made safe for a URL, {raw} as typed.
fn fill(url: &str, text: &str) -> String {
    url.replace("{query}", &encode(text)).replace("{raw}", text)
}

/// What you pinned, in your order, then what you use most.
pub fn favourites<'a>(catalog: &'a [Item], usage: &Usage) -> Vec<&'a Item> {
    let pinned = usage.pinned().iter().filter_map(|id| catalog.iter().find(|i| &i.id == id));
    let used = usage.top(usize::MAX).into_iter().filter_map(|id| catalog.iter().find(|i| i.id == id));
    let mut top: Vec<&Item> = Vec::new();
    for item in pinned.chain(used) {
        if top.len() < SUGGESTIONS.max(usage.pinned().len()) && !top.iter().any(|t| t.id == item.id) {
            top.push(item);
        }
    }
    top
}

/// The list before you type: what you use most, then every command.
fn root(catalog: &[Item], usage: &Usage) -> Vec<Line> {
    let mut lines = Vec::new();
    let top = favourites(catalog, usage);
    if !top.is_empty() {
        lines.push(Line::Favourites(top.iter().map(|i| (*i).clone()).collect()));
    }
    // Files you opened from Tendril lately, those still there.
    let recent: Vec<Item> = usage
        .recent_files()
        .iter()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .take(5)
        .map(|p| crate::paths::item(false, p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), p))
        .collect();
    if !recent.is_empty() {
        lines.push(Line::Section("Recent Files".into()));
        lines.extend(recent.into_iter().map(Line::Item));
    }
    lines.push(Line::Section("Commands".into()));
    lines.extend(
        catalog
            .iter()
            .filter(|i| {
                i.kind == Kind::Command
                    && !matches!(i.run, Run::Theme(_) | Run::Setting(_) | Run::Arrange(_))
                    && !i.id.starts_with("cmd:ms-settings")
            })
            .filter(|i| !top.iter().any(|t| t.id == i.id))
            .map(|i| Line::Item(i.clone())),
    );
    lines
}

fn ranked<'a>(query: &str, catalog: &'a [Item], usage: &Usage, aliases: &[Alias], matcher: &mut Matcher) -> Vec<&'a Item> {
    let pattern = Pattern::new(query, CaseMatching::Ignore, Normalization::Smart, AtomKind::Fuzzy);
    let lower = query.to_lowercase();
    // Your alias for something, typed exactly: that comes first, above everything you've picked.
    let aliased: Vec<&str> = aliases.iter().filter(|a| a.word.eq_ignore_ascii_case(query.trim())).map(|a| a.id.as_str()).collect();
    let mut buf = Vec::new();
    let words: Vec<String> = lower.split_whitespace().map(str::to_string).collect();
    let mut scored: Vec<(u32, &Item)> = catalog
        .iter()
        .filter_map(|item| {
            let name = item.title.to_lowercase();
            // The name is matched loosely ("vsc" finds Visual Studio Code), but only when the
            // letters hang together; descriptions and keywords only by the start of a word,
            // so "shut" doesn't find an app whose blurb has an s, h, u and t somewhere in it.
            let title = pattern
                .score(Utf32Str::new(&item.title, &mut buf), matcher)
                .filter(|&s| s >= 12 * lower.chars().filter(|c| !c.is_whitespace()).count() as u32 || name.contains(&lower));
            let other = format!("{} {}", item.subtitle, item.keywords).to_lowercase();
            let other_words: Vec<&str> = other.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
            let described = words.iter().all(|q| other_words.iter().any(|w| w.starts_with(q.as_str())) || name.contains(q.as_str()));
            let other = described.then(|| 10 * lower.len() as u32);
            let alias = if aliased.contains(&item.id.as_str()) { 1000 } else { 0 };
            let base = title.max(other).or((alias > 0).then_some(alias))?;
            let starts = if name.starts_with(&lower) {
                40
            } else if name.split([' ', '-', '_', '.']).any(|w| w.starts_with(&lower)) {
                20
            } else {
                0
            };
            Some((base + alias + starts + usage.bonus(&item.id, query), item))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.len().cmp(&b.1.title.len())).then(a.1.title.cmp(&b.1.title)));
    scored.into_iter().take(MAX_RESULTS).map(|(_, i)| i).collect()
}

fn fallback(id: &str, title: &str, query: &str, icon: &'static str, tint: i32, url: String) -> Item {
    Item {
        id: format!("fallback:{}", id.to_lowercase()),
        title: title.into(),
        subtitle: format!("“{}”", shorten(query, 60)),
        keywords: String::new(),
        kind: Kind::Fallback,
        icon: Icon::Builtin(icon),
        tint,
        run: Run::Url(url),
        path: None,
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max - 1).collect();
    format!("{cut}…")
}

/// `example.com/path` or `https://…` as something a browser opens; anything else isn't a URL.
pub fn as_url(s: &str) -> Option<String> {
    if s.contains(char::is_whitespace) {
        return None;
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        return Some(s.to_string());
    }
    if s.starts_with("localhost:") {
        return Some(format!("http://{s}"));
    }
    let host = s.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once(':').map_or(host, |(h, port)| if port.chars().all(|c| c.is_ascii_digit()) { h } else { host });
    let labels: Vec<&str> = host.split('.').collect();
    let tld = labels.last()?;
    let ok = labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic());
    ok.then(|| format!("https://{s}"))
}

/// Percent-encodes a query for a search URL.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::commands;

    fn find(query: &str, catalog: &[Item], usage: &Usage, aliases: &[Alias], links: &[Quicklink]) -> Vec<Line> {
        let mut matcher = Matcher::new(nucleo_matcher::Config::DEFAULT);
        lines(
            query,
            &Sources { catalog, files: &[], files_total: 0, files_pending: false, usage, aliases, engines: &[], links },
            &mut matcher,
        )
    }

    fn titles(query: &str, usage: &Usage) -> Vec<String> {
        let catalog = commands();
        find(query, &catalog, usage, &[], &[])
            .into_iter()
            .filter_map(|l| match l {
                Line::Item(i) if i.kind == Kind::Command => Some(i.title),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn finds_by_title_and_keyword() {
        let usage = Usage::default();
        assert_eq!(titles("lock", &usage).first().map(String::as_str), Some("Lock Screen"));
        assert_eq!(titles("reboot", &usage).first().map(String::as_str), Some("Restart"));
        assert_eq!(titles("shut", &usage).first().map(String::as_str), Some("Shut Down"));
    }

    #[test]
    fn your_pick_comes_first() {
        let mut usage = Usage::default();
        let before = titles("s", &usage);
        let last = before.last().unwrap().clone();
        assert_ne!(before.first(), Some(&last));
        let id = commands().into_iter().find(|i| i.title == last).unwrap().id;
        usage.record(&id, "s");
        assert_eq!(titles("s", &usage).first(), Some(&last));
    }

    #[test]
    fn descriptions_match_by_word_start() {
        let usage = Usage::default();
        assert!(titles("shut", &usage).iter().all(|t| t == "Shut Down"), "{:?}", titles("shut", &usage));
        assert!(titles("calc", &usage).is_empty(), "{:?}", titles("calc", &usage));
        // Every palette, by its description; on Windows the Settings app's Colors pages come too.
        let colours = titles("colo", &usage);
        for p in crate::palettes::PALETTES {
            assert!(colours.iter().any(|t| t.contains(p.name)), "{} missing from {colours:?}", p.name);
        }
    }

    #[test]
    fn says_when_nothing_matches() {
        let catalog = commands();
        let lines = find("zzqx", &catalog, &Usage::default(), &[], &[]);
        assert!(matches!(lines.first(), Some(Line::Empty(m)) if m.contains("zzqx")));
        let lines = find("2+2", &catalog, &Usage::default(), &[], &[]);
        assert!(!lines.iter().any(|l| matches!(l, Line::Empty(_))), "a sum isn't 'nothing found'");
        // With somewhere to search it instead, the searches come first.
        let links = vec![crate::config::Quicklink { name: "GitHub".into(), keyword: "gh".into(), url: "https://github.com/{raw}".into() }];
        let lines = find("zzqx", &catalog, &Usage::default(), &[], &links);
        assert!(matches!(&lines[0], Line::Section(h) if h.starts_with("Use") && h.contains("zzqx")));
        assert!(matches!(&lines[1], Line::Item(i) if i.title == "Open GitHub"));
        assert!(!lines.iter().any(|l| matches!(l, Line::Empty(_))));
    }

    #[test]
    fn quicklinks_take_text() {
        let links = vec![crate::config::Quicklink { name: "GitHub".into(), keyword: "gh".into(), url: "https://github.com/{raw}".into() }];
        let catalog = commands();
        let found = find("gh devatloam/tendril", &catalog, &Usage::default(), &[], &links);
        match &found[1] {
            Line::Item(item) => assert!(matches!(&item.run, Run::Url(u) if u == "https://github.com/devatloam/tendril")),
            _ => panic!("the quicklink comes first"),
        }
        assert_eq!(fill("https://x.test/?q={query}", "a b"), "https://x.test/?q=a+b");
    }

    #[test]
    fn repos_open_on_github() {
        let links = vec![crate::config::Quicklink { name: "GitHub".into(), keyword: "gh".into(), url: "https://github.com/{raw}".into() }];
        let found = find("bluejutzu/tendril", &commands(), &Usage::default(), &[], &links);
        assert!(matches!(&found[0], Line::Section(h) if h == "Quicklink"));
        assert!(matches!(&found[1], Line::Item(i) if matches!(&i.run, Run::Url(u) if u == "https://github.com/bluejutzu/tendril")));
        assert!(!found.iter().any(|l| matches!(l, Line::Item(i) if i.title == "Open GitHub")), "not again below");
        assert!(is_repo("devatloam/tendril.rs") && is_repo("a-b/c_d"));
        assert!(!is_repo("6/3") && !is_repo("a/") && !is_repo("a/b/c") && !is_repo("-a/b"));
        let sum = find("6/3", &commands(), &Usage::default(), &[], &links);
        assert!(matches!(&sum[0], Line::Section(h) if h == "Calculator"));
    }

    #[test]
    fn loose_files_go_below_the_searches() {
        let usage = Usage::default();
        let engines = vec![Engine { name: "Google".into(), url: "https://www.google.com/search?q={query}".into() }];
        let file = |name: &str| crate::paths::item(false, name.into(), std::path::PathBuf::from(name));
        let heads = |query: &str, files: &[Item]| -> Vec<String> {
            let mut matcher = Matcher::new(nucleo_matcher::Config::DEFAULT);
            let sources = Sources {
                catalog: &[],
                files,
                files_total: files.len(),
                files_pending: false,
                usage: &usage,
                aliases: &[],
                engines: &engines,
                links: &[],
            };
            lines(query, &sources, &mut matcher).into_iter().filter_map(|l| if let Line::Section(h) = l { Some(h) } else { None }).collect()
        };
        assert_eq!(heads("wthr", &[file("weather.txt")]), ["Use “wthr” with…", "Files"]);
        assert_eq!(heads("weath", &[file("weather.txt")]), ["Files", "Use “weath” with…"]);
    }

    #[test]
    fn aliases_come_first() {
        let catalog = commands();
        let aliases = vec![Alias { word: "zz".into(), id: "cmd:shutdown".into(), name: "Shut Down".into() }];
        let found = find("ZZ", &catalog, &Usage::default(), &aliases, &[]);
        let first = found.iter().find_map(|l| if let Line::Item(i) = l { Some(i.title.as_str()) } else { None });
        assert_eq!(first, Some("Shut Down"));
        // Typed whole, an alias beats a closer name ("lo" would otherwise find Lock first).
        let aliases = vec![Alias { word: "lo".into(), id: "cmd:logout".into(), name: "Log Out".into() }];
        let found = find("lo", &catalog, &Usage::default(), &aliases, &[]);
        let first = found.iter().find_map(|l| if let Line::Item(i) = l { Some(i.title.as_str()) } else { None });
        assert_eq!(first, Some("Log Out"));
    }

    #[test]
    fn urls() {
        assert_eq!(as_url("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(as_url("github.com/a/b?q=1").as_deref(), Some("https://github.com/a/b?q=1"));
        assert_eq!(as_url("localhost:3000").as_deref(), Some("http://localhost:3000"));
        assert!(as_url("1.5").is_none());
        assert!(as_url("hello world.com").is_none());
        assert!(as_url("firefox").is_none());
    }

    #[test]
    fn encodes() {
        assert_eq!(encode("a b&c"), "a+b%26c");
        assert_eq!(encode("é"), "%C3%A9");
    }
}
