//! Dates typed into the search field: `days until 25 dec`, `today + 3 weeks`, `2 months ago`.

use crate::calc::Answer;
use crate::snippets::Now;

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// Days since 1 January 1970, so dates can be added to and taken from each other.
type Day = i64;

/// The day a date is on. Any month number works: the 13th of a year is the next one's first.
fn day(year: i64, month: i64, date: i64) -> Day {
    let (year, month) = (year + (month - 1).div_euclid(12), (month - 1).rem_euclid(12) + 1);
    // Counted in years from March, so a leap day comes last.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + date - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The year, month and date a day is.
fn date(day: Day) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (year + era * 400 + i64::from(month <= 2), month, of_year - (153 * m + 2) / 5 + 1)
}

fn weekday(day: Day) -> usize {
    (day + 3).rem_euclid(7) as usize
}

/// The day, if that month has one: there's no 31 June.
fn real(year: i64, month: i64, d: i64) -> Option<Day> {
    let found = day(year, month, d);
    (date(found) == (year, month, d)).then_some(found)
}

/// The same date some months on, or that month's last if it's shorter (31 January + 1 month).
fn add_months(from: Day, months: i64) -> Day {
    let (y, m, d) = date(from);
    let last = day(y, m + months + 1, 1) - 1;
    (day(y, m + months, 1) + d - 1).min(last)
}

#[derive(Clone, Copy)]
enum Unit {
    Minutes(i64),
    Days(i64),
    Months(i64),
}

fn unit(word: &str) -> Option<Unit> {
    Some(match word.strip_suffix('s').unwrap_or(word) {
        "minute" | "min" => Unit::Minutes(1),
        "hour" | "hr" => Unit::Minutes(60),
        "day" => Unit::Days(1),
        "week" => Unit::Days(7),
        "fortnight" => Unit::Days(14),
        "month" => Unit::Months(1),
        "year" => Unit::Months(12),
        _ => return None,
    })
}

/// `3 weeks`, `a month`.
fn length(text: &str) -> Option<(i64, Unit)> {
    let (n, word) = text.trim().split_once(' ')?;
    let n = if matches!(n, "a" | "an" | "one") { 1 } else { n.parse().ok().filter(|n| (0..100_000).contains(n))? };
    Some((n, unit(word.trim())?))
}

/// Which way to look for a date said without its year.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Ahead,
    Back,
}

fn parse(text: &str, today: Day, look: Look) -> Option<Day> {
    let text = text.trim().trim_start_matches("the ");
    match text {
        "today" | "now" => return Some(today),
        "tomorrow" => return Some(today + 1),
        "yesterday" => return Some(today - 1),
        _ => {}
    }
    let named = |names: &[&str], w: &str| names.iter().position(|n| w.len() >= 3 && n.to_lowercase().starts_with(w));
    let weekday_name = text.trim_start_matches("next ").trim_start_matches("last ");
    if let Some(wanted) = named(&WEEKDAYS, weekday_name) {
        let ahead = (wanted + 7 - weekday(today)) % 7;
        let ahead = if ahead == 0 { 7 } else { ahead as i64 };
        return Some(if look == Look::Back || text.starts_with("last ") {
            today + ahead - if ahead == 7 { 14 } else { 7 }
        } else {
            today + ahead
        });
    }
    // 2026-12-25
    if let [y, m, d] = text.split('-').collect::<Vec<_>>()[..]
        && y.len() == 4
    {
        return real(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    }
    let (month, d, year) = match text {
        "christmas" | "xmas" | "christmas day" => (12, 25, None),
        "christmas eve" => (12, 24, None),
        "new year" | "new years" | "new year's" | "new years day" | "new year's day" => (1, 1, None),
        "halloween" => (10, 31, None),
        "valentines" | "valentine's" | "valentines day" | "valentine's day" => (2, 14, None),
        _ => {
            // 25 dec, dec 25, 25th of december 2026
            let words: Vec<&str> = text.split([' ', ',']).filter(|w| !w.is_empty() && *w != "of").collect();
            let number = |w: &str| ["st", "nd", "rd", "th"].iter().find_map(|s| w.strip_suffix(s)).unwrap_or(w).parse::<i64>().ok();
            let (a, b) = (*words.first()?, *words.get(1)?);
            let (d, month) = match (number(a), number(b)) {
                (Some(d), None) => (d, named(&MONTHS, b)?),
                (None, Some(d)) => (d, named(&MONTHS, a)?),
                _ => return None,
            };
            let year = match words.get(2) {
                Some(y) if y.len() == 4 && words.len() == 3 => Some(y.parse::<i64>().ok()?),
                Some(_) => return None,
                None => None,
            };
            (month as i64 + 1, d, year)
        }
    };
    if let Some(year) = year {
        return real(year, month, d);
    }
    let this = date(today).0;
    let fits = |found: &Day| if look == Look::Ahead { *found >= today } else { *found <= today };
    // Far enough either way to reach a 29 February.
    (0..=8).map(|n| if look == Look::Ahead { this + n } else { this - n }).filter_map(|y| real(y, month, d)).find(fits)
}

fn said(day: Day) -> Answer {
    let (y, m, d) = date(day);
    Answer { shown: format!("{} {d} {} {y}", &WEEKDAYS[weekday(day)][..3], MONTHS[m as usize - 1]), plain: format!("{y:04}-{m:02}-{d:02}") }
}

/// How far apart, in the unit asked for.
fn apart(days: i64, wanted: &str) -> Option<Answer> {
    let days = days.abs();
    let plural = |n: i64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let shown = match wanted {
        "days" => plural(days, "day"),
        "weeks" if days % 7 == 0 => plural(days / 7, "week"),
        "weeks" => format!("{} and {}", plural(days / 7, "week"), plural(days % 7, "day")),
        _ => return None,
    };
    let plain = if wanted == "days" { days.to_string() } else { shown.clone() };
    Some(Answer { shown, plain })
}

/// The answer to a question about dates, if `input` is one.
pub fn evaluate(input: &str, now: &Now) -> Option<Answer> {
    let input = input.trim().trim_end_matches('?').to_lowercase();
    let input = input.trim_start_matches("how many ").trim_start_matches("how long ");
    let today = day(i64::from(now.year), i64::from(now.month), i64::from(now.day));
    let moved = |from: Day, by: i64, unit: Unit| match unit {
        Unit::Days(n) => Some(said(from + by * n)),
        Unit::Months(n) => Some(said(add_months(from, by * n))),
        // Only from now: a day on its own has no time.
        Unit::Minutes(_) => None,
    };
    let from_now = |by: i64, unit: Unit| {
        let Unit::Minutes(n) = unit else { return moved(today, by, unit) };
        let at = i64::from(now.hour * 60 + now.minute) + by * n;
        let (days, minutes) = (at.div_euclid(1440), at.rem_euclid(1440));
        let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
        let shown = if days == 0 { time.clone() } else { format!("{time}, {}", said(today + days).shown) };
        Some(Answer { shown, plain: time })
    };

    if let Some(text) = input.strip_prefix("in ") {
        let (n, unit) = length(text)?;
        return from_now(n, unit);
    }
    if let Some(text) = input.strip_suffix(" ago") {
        let (n, unit) = length(text)?;
        return from_now(-n, unit);
    }
    if let Some(text) = input.strip_suffix(" from now").or(input.strip_suffix(" from today")) {
        let (n, unit) = length(text)?;
        return from_now(n, unit);
    }
    for (word, look) in [("until", Look::Ahead), ("till", Look::Ahead), ("since", Look::Back)] {
        let rest = input.strip_prefix(word).map(|rest| ("days", rest)).or_else(|| input.split_once(&format!(" {word}")));
        if let Some((wanted, text)) = rest
            && text.starts_with(' ')
        {
            return apart(parse(text, today, look)? - today, wanted);
        }
    }
    if let Some((wanted, text)) = input.split_once(" between ") {
        let (a, b) = text.split_once(" and ")?;
        return apart(parse(b, today, Look::Ahead)? - parse(a, today, Look::Ahead)?, wanted);
    }
    for (sign, by) in [(" + ", 1), (" - ", -1)] {
        if let Some((from, text)) = input.split_once(sign) {
            let (n, unit) = length(text)?;
            return if from.trim() == "now" { from_now(by * n, unit) } else { moved(parse(from, today, Look::Ahead)?, by * n, unit) };
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On Tuesday 22 December 2026, at 22:30.
    fn shown(input: &str) -> Option<String> {
        evaluate(input, &Now { year: 2026, month: 12, day: 22, hour: 22, minute: 30 }).map(|a| a.shown)
    }

    #[test]
    fn days_and_back() {
        assert_eq!(day(1970, 1, 1), 0);
        assert_eq!(day(2000, 3, 1), 11_017);
        for d in (-800_000..800_000).step_by(97) {
            let (y, m, date_) = date(d);
            assert_eq!(day(y, m, date_), d);
        }
        assert_eq!(WEEKDAYS[weekday(day(2026, 12, 22))], "Tuesday");
    }

    #[test]
    fn how_long() {
        assert_eq!(shown("days until 25 dec").as_deref(), Some("3 days"));
        assert_eq!(shown("how many days until christmas?").as_deref(), Some("3 days"));
        assert_eq!(shown("days until 1 january").as_deref(), Some("10 days"));
        assert_eq!(shown("weeks until 1st of jan 2027").as_deref(), Some("1 week and 3 days"));
        assert_eq!(shown("days since 2026-12-01").as_deref(), Some("21 days"));
        assert_eq!(shown("days since dec 25").as_deref(), Some("362 days"));
        assert_eq!(shown("days until friday").as_deref(), Some("3 days"));
        assert_eq!(shown("days until 29 feb").as_deref(), Some("434 days"));
        assert_eq!(shown("days between 1 jan 2024 and 1 jan 2025").as_deref(), Some("366 days"));
    }

    #[test]
    fn moved_on() {
        assert_eq!(shown("today + 3 weeks").as_deref(), Some("Tue 12 January 2027"));
        assert_eq!(shown("2 days ago").as_deref(), Some("Sun 20 December 2026"));
        assert_eq!(shown("a month from now").as_deref(), Some("Fri 22 January 2027"));
        assert_eq!(shown("31 jan 2027 + 1 month").as_deref(), Some("Sun 28 February 2027"));
        assert_eq!(shown("in 30 minutes").as_deref(), Some("23:00"));
        assert_eq!(shown("in 2 hours").as_deref(), Some("00:30, Wed 23 December 2026"));
    }

    #[test]
    fn not_dates() {
        for text in ["today", "until", "in progress", "photos since", "days until", "31 june + 1 day", "5 + 3", "long ago", "since when"] {
            assert_eq!(shown(text), None, "{text}");
        }
    }
}
