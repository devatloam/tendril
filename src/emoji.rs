//! The emoji picker: every emoji, found by name or by what people call it, and drawn from the
//! system's own colour font.

use crate::catalog::{Icon, Item, Kind, Run};
use crate::usage::Usage;
use emojis::{Emoji, Group, SkinTone};
use swash::scale::{Render, ScaleContext, Source, StrikeWith, image::Content};
use swash::shape::ShapeContext;
use swash::{CacheKey, FontRef};

/// How many you use most are listed first.
const FREQUENT: usize = 24;

/// Other words people look for an emoji by, beside its name and shortcodes.
const WORDS: &[(&str, &str)] = &[
    ("😂", "lol lmao haha laugh funny crying"),
    ("🤣", "lol lmao rofl haha laugh funny"),
    ("😀", "happy smile"),
    ("😊", "happy smile thanks"),
    ("🙂", "smile fine"),
    ("😅", "phew awkward nervous"),
    ("😉", "wink"),
    ("😍", "love heart eyes"),
    ("🥰", "love"),
    ("😘", "kiss love"),
    ("😎", "cool sunglasses"),
    ("🤔", "hmm thinking wonder"),
    ("🫡", "salute yes sir respect"),
    ("🙄", "eye roll whatever"),
    ("😐", "meh neutral"),
    ("😬", "awkward yikes grimace"),
    ("😴", "sleep tired zzz"),
    ("🤯", "mind blown wow"),
    ("🥳", "party birthday celebrate congrats"),
    ("🥺", "please puppy eyes beg"),
    ("😢", "sad cry tear"),
    ("😭", "sad cry sob"),
    ("😡", "angry mad"),
    ("🤬", "angry swear"),
    ("😱", "scared scream shock"),
    ("🤷", "shrug dunno idk"),
    ("🤦", "facepalm ugh"),
    ("💀", "dead dying lol"),
    ("💩", "poop shit"),
    ("🤡", "clown joke"),
    ("👻", "ghost halloween boo"),
    ("🤖", "robot bot"),
    ("❤️", "love heart red"),
    ("💔", "sad heartbreak"),
    ("👍", "yes ok good agree approve like"),
    ("👎", "no bad disagree dislike"),
    ("👌", "ok fine perfect"),
    ("🙏", "please thanks thank you pray"),
    ("👏", "clap bravo well done"),
    ("🙌", "hooray praise celebrate"),
    ("👋", "hi hello bye wave"),
    ("🤝", "deal agree handshake"),
    ("💪", "strong muscle gym"),
    ("🤞", "luck hope fingers crossed"),
    ("✌️", "peace"),
    ("👉", "point right"),
    ("👈", "point left"),
    ("👆", "point up above this"),
    ("👇", "point down below"),
    ("👀", "look eyes watching see"),
    ("🧠", "brain smart"),
    ("🔥", "fire hot lit"),
    ("✨", "sparkle new shiny magic clean"),
    ("⭐", "star favourite favorite"),
    ("🎉", "party celebrate congrats tada hooray release"),
    ("🎂", "birthday cake"),
    ("🎁", "present gift birthday"),
    ("🎄", "christmas xmas tree"),
    ("🎃", "halloween pumpkin"),
    ("💯", "hundred perfect score"),
    ("✅", "yes done tick check complete"),
    ("❌", "no wrong cross delete"),
    ("⚠️", "warning careful caution"),
    ("❗", "important exclamation"),
    ("❓", "question what"),
    ("💡", "idea light bulb tip"),
    ("🚀", "launch ship rocket fast deploy release"),
    ("🐛", "bug insect"),
    ("🔧", "fix tool wrench"),
    ("🔨", "build tool hammer"),
    ("🔒", "lock secure private"),
    ("🔑", "key password"),
    ("📌", "pin"),
    ("📎", "attach clip"),
    ("📝", "note write memo docs"),
    ("📅", "date calendar"),
    ("📈", "up growth chart"),
    ("📉", "down loss chart"),
    ("💻", "computer laptop work code"),
    ("📱", "phone mobile"),
    ("💸", "money spend"),
    ("💰", "money rich"),
    ("🤑", "money rich"),
    ("☕", "coffee tea break"),
    ("🍺", "beer drink pub"),
    ("🍷", "wine drink"),
    ("🍕", "pizza food"),
    ("🐶", "dog puppy"),
    ("🐱", "cat kitten"),
    ("🌈", "rainbow pride"),
    ("☀️", "sun sunny weather"),
    ("🌧️", "rain weather"),
    ("❄️", "snow cold winter"),
    ("🏠", "house home"),
    ("🚗", "car drive"),
    ("✈️", "plane flight travel holiday"),
    ("🏆", "win trophy winner"),
    ("⚽", "football soccer"),
    ("🎮", "game gaming controller"),
    ("🎵", "music song note"),
    ("♻️", "recycle"),
    ("➡️", "arrow right next"),
    ("⬅️", "arrow left back"),
    ("⬆️", "arrow up"),
    ("⬇️", "arrow down"),
];

const GROUPS: [(Group, &str); 9] = [
    (Group::SmileysAndEmotion, "Smileys & Emotion"),
    (Group::PeopleAndBody, "People & Body"),
    (Group::AnimalsAndNature, "Animals & Nature"),
    (Group::FoodAndDrink, "Food & Drink"),
    (Group::TravelAndPlaces, "Travel & Places"),
    (Group::Activities, "Activities"),
    (Group::Objects, "Objects"),
    (Group::Symbols, "Symbols"),
    (Group::Flags, "Flags"),
];

fn tone(setting: &str) -> SkinTone {
    match setting {
        "light" => SkinTone::Light,
        "medium-light" => SkinTone::MediumLight,
        "medium" => SkinTone::Medium,
        "medium-dark" => SkinTone::MediumDark,
        "dark" => SkinTone::Dark,
        _ => SkinTone::Default,
    }
}

/// An emoji as something to paste. Its id is the plain one, whatever skin tone you use.
fn item(emoji: &'static Emoji, skin: SkinTone) -> Item {
    let text = emoji.with_skin_tone(skin).unwrap_or(emoji).as_str();
    let mut name = emoji.name().chars();
    Item {
        id: format!("emoji:{}", emoji.as_str()),
        title: name.next().map(|c| c.to_uppercase().collect::<String>() + name.as_str()).unwrap_or_default(),
        subtitle: String::new(),
        keywords: String::new(),
        kind: Kind::Emoji,
        icon: Icon::Emoji(text.into()),
        tint: 0,
        run: Run::Emoji(text.into()),
        path: None,
    }
}

/// How well an emoji fits what's typed, 0 best; None if it doesn't. Every word typed has to start
/// one of its words.
fn fits(emoji: &Emoji, query: &str) -> Option<usize> {
    let listed = WORDS.iter().position(|(e, _)| *e == emoji.as_str());
    let extra = listed.map_or("", |i| WORDS[i].1);
    if emoji.shortcodes().any(|s| s == query) || emoji.name() == query {
        return Some(0);
    }
    // The list above has the likelier one for a word first.
    if let Some(i) = listed.filter(|_| extra.split(' ').any(|w| w == query)) {
        return Some(1 + i);
    }
    const LOOSER: usize = WORDS.len() + 1;
    let has = |text: &str, q: &str| text.split([' ', '_', '-', ':', ',']).any(|w| w.starts_with(q));
    let all = |f: &dyn Fn(&str) -> bool| query.split_whitespace().all(f);
    let name = emoji.name().to_lowercase();
    if name.starts_with(query) {
        Some(LOOSER)
    } else if all(&|q| has(&name, q)) {
        Some(LOOSER + 1)
    } else {
        all(&|q| has(&name, q) || has(extra, q) || emoji.shortcodes().any(|s| has(s, q))).then_some(LOOSER + 2)
    }
}

/// The picker's groups: with nothing typed, what you use most and then all of them; otherwise
/// what matches, best first.
pub fn groups(query: &str, skin: &str, usage: &Usage) -> Vec<(String, Vec<Item>)> {
    let skin = tone(skin);
    let query = query.trim().to_lowercase();
    let query = query.trim_matches(':');
    if query.is_empty() {
        let frequent: Vec<Item> = usage
            .top(usize::MAX)
            .into_iter()
            .filter_map(|id| emojis::get(id.strip_prefix("emoji:")?))
            .take(FREQUENT)
            .map(|e| item(e, skin))
            .collect();
        let all = GROUPS.iter().map(|(group, name)| (name.to_string(), group.emojis().map(|e| item(e, skin)).collect()));
        return std::iter::once(("Frequently Used".to_string(), frequent)).chain(all).filter(|(_, items)| !items.is_empty()).collect();
    }
    let mut found: Vec<(usize, u32, Item)> = emojis::iter()
        .filter_map(|e| {
            let fit = fits(e, query)?;
            let item = item(e, skin);
            Some((fit, usage.bonus(&item.id, query), item))
        })
        .collect();
    // What you picked for this last time first; equals stay in the emoji's own order.
    found.sort_by_key(|(fit, bonus, _)| (std::cmp::Reverse(bonus / 300), *fit, std::cmp::Reverse(*bonus)));
    if found.is_empty() { Vec::new() } else { vec![("Emoji".into(), found.into_iter().map(|(_, _, i)| i).collect())] }
}

/// The system's emoji font, held only while emoji are being drawn: it's 10 MB and more.
pub struct Font {
    data: Vec<u8>,
    offset: u32,
    key: CacheKey,
    shape: ShapeContext,
    scale: ScaleContext,
}

impl Font {
    pub fn load() -> Option<Font> {
        let data = path().and_then(|p| std::fs::read(p).ok())?;
        let FontRef { offset, key, .. } = FontRef::from_index(&data, 0)?;
        Some(Font { data, offset, key, shape: ShapeContext::new(), scale: ScaleContext::new() })
    }

    /// An emoji in a square of `px`, as premultiplied RGBA. None if the font hasn't got it.
    pub fn draw(&mut self, text: &str, px: u32) -> Option<(u32, u32, Vec<u8>)> {
        // Drawn again a little smaller if it came out bigger than the square.
        let mut size = px as f32;
        for _ in 0..3 {
            let (width, height, rgba) = self.draw_at(text, size)?;
            let longest = width.max(height);
            if longest > px {
                size *= px as f32 / (longest + 1) as f32;
                continue;
            }
            let mut out = vec![0; (px * px * 4) as usize];
            let (left, top) = ((px - width) / 2, (px - height) / 2);
            for y in 0..height {
                let (from, to) = ((y * width * 4) as usize, (((y + top) * px + left) * 4) as usize);
                let row = (width * 4) as usize;
                out[to..to + row].copy_from_slice(&rgba[from..from + row]);
            }
            return Some((px, px, out));
        }
        None
    }

    /// Its glyphs over each other, cropped to what's drawn.
    fn draw_at(&mut self, text: &str, size: f32) -> Option<(u32, u32, Vec<u8>)> {
        let font = FontRef { data: &self.data, offset: self.offset, key: self.key };
        let mut glyphs = Vec::new();
        let mut x = 0.0;
        let mut shaper = self.shape.builder(font).size(size).build();
        // "Draw this as an emoji" is what this font does anyway, and the mark keeps some (1️⃣) from
        // being joined into one.
        shaper.add_str(&text.replace('\u{fe0f}', ""));
        shaper.shape_with(|cluster| {
            for g in cluster.glyphs {
                glyphs.push((g.id, x + g.x, g.y));
                x += g.advance;
            }
        });
        if glyphs.iter().any(|(id, ..)| *id == 0) {
            return None;
        }
        let mut scaler = self.scale.builder(font).size(size).build();
        let sources = [Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline];
        let mut parts = Vec::new();
        for (id, x, y) in glyphs {
            let Some(image) = Render::new(&sources).render(&mut scaler, id) else { continue };
            let at = image.placement;
            if at.width > 0 && at.height > 0 {
                parts.push((x.round() as i32 + at.left, -(y.round() as i32) - at.top, image));
            }
        }
        let left = parts.iter().map(|(x, ..)| *x).min()?;
        let top = parts.iter().map(|(_, y, _)| *y).min()?;
        let right = parts.iter().map(|(x, _, i)| x + i.placement.width as i32).max()?;
        let bottom = parts.iter().map(|(_, y, i)| y + i.placement.height as i32).max()?;
        let (width, height) = ((right - left) as u32, (bottom - top) as u32);
        let mut out = vec![0u8; (width * height * 4) as usize];
        for (x, y, image) in parts {
            for (i, to) in (0..image.placement.height).flat_map(|row| {
                let start = ((y - top) as u32 + row) * width + (x - left) as u32;
                (0..image.placement.width).map(move |col| ((row * image.placement.width + col) as usize, ((start + col) * 4) as usize))
            }) {
                let over = match (image.content, image.source) {
                    // The font's PNGs aren't premultiplied; its layers come out so.
                    (Content::Color, Source::ColorBitmap(_)) => {
                        let [r, g, b, a] = [0, 1, 2, 3].map(|c| image.data[i * 4 + c]);
                        let by = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
                        [by(r), by(g), by(b), a]
                    }
                    (Content::Color, _) => [0, 1, 2, 3].map(|c| image.data[i * 4 + c]),
                    // No colours of its own (Windows writes a flag as its letters): a grey that
                    // reads on light and dark.
                    _ => {
                        let a = u16::from(image.data[i]);
                        [142u16, 147, 156, 255].map(|c| (c * a / 255) as u8)
                    }
                };
                for c in 0..4 {
                    let under = u16::from(out[to + c]) * (255 - u16::from(over[3])) / 255;
                    out[to + c] = (u16::from(over[c]) + under).min(255) as u8;
                }
            }
        }
        Some((width, height, out))
    }
}

fn path() -> Option<std::path::PathBuf> {
    let known: &[&str] = if cfg!(windows) {
        &[r"C:\Windows\Fonts\seguiemj.ttf"]
    } else if cfg!(target_os = "macos") {
        &["/System/Library/Fonts/Apple Color Emoji.ttc"]
    } else {
        &[
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
            "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto-emoji/NotoColorEmoji.ttf",
        ]
    };
    if let Some(found) = known.iter().map(std::path::PathBuf::from).find(|p| p.exists()) {
        return Some(found);
    }
    // Somewhere else (NixOS, a font of your own): fontconfig knows.
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("fc-match").args(["-f", "%{file}", "emoji"]).output().ok()?;
        let path = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        path.is_file().then_some(path)
    }
    #[cfg(not(target_os = "linux"))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(query: &str) -> String {
        let found = groups(query, "none", &Usage::default());
        found.first().map(|(_, items)| items[0].id.clone()).unwrap_or_default()
    }

    #[test]
    fn found_by_what_people_call_it() {
        assert_eq!(first("tada"), "emoji:🎉");
        assert_eq!(first(":rocket:"), "emoji:🚀");
        assert_eq!(first("lol"), "emoji:😂");
        assert_eq!(first("red heart"), "emoji:❤️");
        assert_eq!(first("zzqx"), "");
        for (emoji, _) in WORDS {
            assert!(emojis::get(emoji).is_some_and(|e| e.as_str() == *emoji), "{emoji} isn't written as the list writes it");
        }
    }

    #[test]
    fn your_pick_and_skin_tone() {
        let mut usage = Usage::default();
        usage.record("emoji:🫶", "heart");
        let found = groups("heart", "dark", &usage);
        assert_eq!(found[0].1[0].id, "emoji:🫶");
        assert!(matches!(&found[0].1[0].run, Run::Emoji(e) if e == "🫶🏿"), "pasted in your skin tone");
        let all = groups("", "none", &usage);
        assert_eq!(all[0].0, "Frequently Used");
        assert_eq!(all.len(), 10);
    }

    #[test]
    #[cfg(windows)]
    fn draws_from_the_system_font() {
        let mut font = Font::load().expect("Windows has an emoji font");
        for emoji in ["😀", "1️⃣", "👩‍❤️‍👨", "🇩🇪", "👍🏽"] {
            let (w, h, rgba) = font.draw(emoji, 42).unwrap();
            assert_eq!((w, h, rgba.len()), (42, 42, 42 * 42 * 4));
            let solid = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 200).count();
            assert!(solid > 100, "{emoji} has only {solid} solid pixels");
        }
        assert!(font.draw("\u{10ffff}", 42).is_none());
    }
}
