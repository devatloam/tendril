//! Sums typed into the search field: `12 * (3 + 4)`, `2^10`, `sqrt 2`, `15% of 80`, `255 in hex`.
//! A small recursive descent parser; nothing is evaluated that isn't arithmetic.

pub struct Answer {
    /// The number as it's shown, with thousands separated: `1,048,576`.
    pub shown: String,
    /// The number as it's copied: `1048576`.
    pub plain: String,
}

/// The answer to `input`, if it's a sum or a conversion. A lone number isn't one, so typing `42`
/// still searches.
pub fn evaluate(input: &str) -> Option<Answer> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    if let Some(answer) = convert(input) {
        return Some(answer);
    }
    if let Some(answer) = crate::dates::evaluate(input, &crate::snippets::now()) {
        return Some(answer);
    }
    if !looks_like_sum(input) {
        return None;
    }
    let value = arithmetic(input)?;
    Some(Answer { shown: format(value, true), plain: format(value, false) })
}

fn arithmetic(input: &str) -> Option<f64> {
    let mut parser = Parser { src: input.as_bytes(), pos: 0, percent: false };
    let value = parser.expr()?;
    parser.space();
    (parser.pos == parser.src.len() && value.is_finite()).then_some(value)
}

#[derive(Clone, Copy, PartialEq)]
enum Measure {
    Length,
    Mass,
    Volume,
    Area,
    Time,
    Data,
    Speed,
    Temperature,
}

/// A unit: the names it's typed as (the first is how it's shown), what it measures, and how many
/// of the measure's base unit one of it is. Temperature's base is kelvin, with an offset.
struct Unit {
    names: &'static [&'static str],
    measure: Measure,
    factor: f64,
    offset: f64,
}

const fn unit(names: &'static [&'static str], measure: Measure, factor: f64) -> Unit {
    Unit { names, measure, factor, offset: 0.0 }
}

use Measure::*;
const UNITS: &[Unit] = &[
    unit(&["mm", "millimeter", "millimeters", "millimetre", "millimetres"], Length, 0.001),
    unit(&["cm", "centimeter", "centimeters", "centimetre", "centimetres"], Length, 0.01),
    unit(&["m", "meter", "meters", "metre", "metres"], Length, 1.0),
    unit(&["km", "kilometer", "kilometers", "kilometre", "kilometres"], Length, 1000.0),
    unit(&["in", "inch", "inches", "\""], Length, 0.0254),
    unit(&["ft", "foot", "feet", "'"], Length, 0.3048),
    unit(&["yd", "yard", "yards"], Length, 0.9144),
    unit(&["mi", "mile", "miles"], Length, 1609.344),
    unit(&["nmi", "nautical mile", "nautical miles"], Length, 1852.0),
    unit(&["mg", "milligram", "milligrams"], Mass, 1e-6),
    unit(&["g", "gram", "grams"], Mass, 0.001),
    unit(&["kg", "kilogram", "kilograms", "kilo", "kilos"], Mass, 1.0),
    unit(&["t", "tonne", "tonnes"], Mass, 1000.0),
    unit(&["oz", "ounce", "ounces"], Mass, 0.028349523125),
    unit(&["lb", "lbs", "pound", "pounds"], Mass, 0.45359237),
    unit(&["st", "stone", "stones"], Mass, 6.35029318),
    unit(&["ml", "milliliter", "milliliters", "millilitre", "millilitres"], Volume, 0.001),
    unit(&["cl", "centiliter", "centiliters", "centilitre", "centilitres"], Volume, 0.01),
    unit(&["l", "liter", "liters", "litre", "litres"], Volume, 1.0),
    unit(&["tsp", "teaspoon", "teaspoons"], Volume, 0.00492892159375),
    unit(&["tbsp", "tablespoon", "tablespoons"], Volume, 0.01478676478125),
    unit(&["floz", "fl oz", "fluid ounce", "fluid ounces"], Volume, 0.0295735295625),
    unit(&["cup", "cups"], Volume, 0.2365882365),
    unit(&["pt", "pint", "pints"], Volume, 0.473176473),
    unit(&["gal", "gallon", "gallons"], Volume, 3.785411784),
    unit(&["m2", "m²", "square meter", "square meters", "square metre", "square metres", "sqm"], Area, 1.0),
    unit(&["km2", "km²", "square kilometer", "square kilometers", "square kilometre", "square kilometres"], Area, 1e6),
    unit(&["ft2", "ft²", "square foot", "square feet", "sqft"], Area, 0.09290304),
    unit(&["ha", "hectare", "hectares"], Area, 10_000.0),
    unit(&["acre", "acres"], Area, 4046.8564224),
    unit(&["ms", "millisecond", "milliseconds"], Time, 0.001),
    unit(&["s", "sec", "secs", "second", "seconds"], Time, 1.0),
    unit(&["min", "mins", "minute", "minutes"], Time, 60.0),
    unit(&["h", "hr", "hrs", "hour", "hours"], Time, 3600.0),
    unit(&["d", "day", "days"], Time, 86_400.0),
    unit(&["wk", "week", "weeks"], Time, 604_800.0),
    unit(&["yr", "year", "years"], Time, 31_557_600.0),
    unit(&["bit", "bits"], Data, 0.125),
    unit(&["B", "byte", "bytes"], Data, 1.0),
    unit(&["KB", "kb", "kilobyte", "kilobytes"], Data, 1e3),
    unit(&["MB", "mb", "megabyte", "megabytes"], Data, 1e6),
    unit(&["GB", "gb", "gigabyte", "gigabytes"], Data, 1e9),
    unit(&["TB", "tb", "terabyte", "terabytes"], Data, 1e12),
    unit(&["KiB", "kib", "kibibyte", "kibibytes"], Data, 1024.0),
    unit(&["MiB", "mib", "mebibyte", "mebibytes"], Data, 1_048_576.0),
    unit(&["GiB", "gib", "gibibyte", "gibibytes"], Data, 1_073_741_824.0),
    unit(&["TiB", "tib", "tebibyte", "tebibytes"], Data, 1_099_511_627_776.0),
    unit(&["m/s", "mps"], Speed, 1.0),
    unit(&["km/h", "kmh", "kph"], Speed, 1.0 / 3.6),
    unit(&["mph"], Speed, 0.44704),
    unit(&["kn", "knot", "knots"], Speed, 0.514444),
    Unit { names: &["°C", "c", "celsius", "°c"], measure: Temperature, factor: 1.0, offset: 273.15 },
    Unit { names: &["°F", "f", "fahrenheit", "°f"], measure: Temperature, factor: 5.0 / 9.0, offset: 459.67 },
    Unit { names: &["K", "k", "kelvin"], measure: Temperature, factor: 1.0, offset: 0.0 },
];

fn find_unit(name: &str) -> Option<&'static Unit> {
    let name = name.trim().trim_start_matches("degrees ").trim_start_matches("degree ");
    // Exact first, so "MB" and "mb" both work and "B" isn't "b".
    UNITS.iter().find(|u| u.names.contains(&name)).or_else(|| UNITS.iter().find(|u| u.names.iter().any(|n| n.eq_ignore_ascii_case(name))))
}

/// `5 km in miles`, `72 f to c`, `2 gb as mb`, `(3+4) hours -> min`: the amount in the other unit.
fn convert(input: &str) -> Option<Answer> {
    let (left, target) =
        [" in ", " to ", " as ", " -> ", "->"].iter().filter_map(|sep| input.rsplit_once(sep)).max_by_key(|(l, _)| l.len())?;
    if let Some(based) = in_base(left, target.trim()) {
        return Some(based);
    }
    let to = find_unit(target)?;
    // The amount, then the unit: the unit is what follows the last digit or bracket.
    let left = left.trim();
    let cut = left.rfind(|c: char| c.is_ascii_digit() || c == ')' || c == '.')? + 1;
    let (amount, from) = (left[..cut].trim(), left[cut..].trim());
    let from = find_unit(from)?;
    if from.measure != to.measure {
        return None;
    }
    let amount = if amount.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '_') {
        amount.replace('_', "").parse().ok()?
    } else {
        arithmetic(amount)?
    };
    let base = (amount + from.offset) * from.factor;
    let value = base / to.factor - to.offset;
    if !value.is_finite() {
        return None;
    }
    // Six decimals is plenty for a conversion; more is noise.
    let value = (value * 1e6).round() / 1e6;
    let name = to.names[0];
    let sep = if name.starts_with('°') { "" } else { " " };
    Some(Answer { shown: format!("{}{sep}{name}", format(value, true)), plain: format(value, false) })
}

/// `255 in hex`, `0xff to binary`: a whole number written another way.
fn in_base(left: &str, target: &str) -> Option<Answer> {
    let write: fn(u64) -> String = match target.to_lowercase().as_str() {
        "hex" | "hexadecimal" => |n| format!("0x{n:X}"),
        "bin" | "binary" => |n| format!("0b{n:b}"),
        "oct" | "octal" => |n| format!("0o{n:o}"),
        "dec" | "decimal" => |n| n.to_string(),
        _ => return None,
    };
    let value = arithmetic(left.trim())?;
    // Past 2^53 a sum isn't exact any more.
    if value < 0.0 || value.fract() != 0.0 || value > 9_007_199_254_740_992.0 {
        return None;
    }
    let text = write(value as u64);
    Some(Answer { shown: text.clone(), plain: text })
}

fn looks_like_sum(s: &str) -> bool {
    let has_op = s.chars().skip(1).any(|c| "+-*/^%×÷(".contains(c)) || s.starts_with('(') || s.contains(" mod ");
    let has_fn = FUNCTIONS.iter().any(|(name, _)| s.starts_with(name));
    let starts_well = s.starts_with(|c: char| c.is_ascii_digit() || "(.-".contains(c));
    let based = ["0x", "0b", "0o"].iter().any(|p| s.to_lowercase().starts_with(p));
    (has_op && starts_well) || has_fn || based || s == "pi"
}

type Function = (&'static str, fn(f64) -> f64);

const FUNCTIONS: &[Function] = &[
    ("sqrt", f64::sqrt),
    ("cbrt", f64::cbrt),
    ("sin", f64::sin),
    ("cos", f64::cos),
    ("tan", f64::tan),
    ("asin", f64::asin),
    ("acos", f64::acos),
    ("atan", f64::atan),
    ("ln", f64::ln),
    ("log", f64::log10),
    ("abs", f64::abs),
    ("round", f64::round),
    ("floor", f64::floor),
    ("ceil", f64::ceil),
];

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
    /// What was read last was a percentage on its own, like the 15% in `80 + 15%`.
    percent: bool,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.src.get(self.pos).is_some_and(u8::is_ascii_whitespace) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        self.space();
        if self.src[self.pos..].starts_with(token.as_bytes()) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }

    // expr := term (('+' | '-') term)*
    fn expr(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        let mut percent = self.percent;
        loop {
            let sign = if self.eat("+") {
                1.0
            } else if self.eat("-") {
                -1.0
            } else {
                self.percent = percent;
                return Some(value);
            };
            let next = self.term()?;
            // 80 + 15% is 15% more than 80; 5% + 15% is just 20%.
            value += sign * if self.percent && !percent { value * next } else { next };
            percent &= self.percent;
        }
    }

    // term := power (('*' | '/' | 'mod' | 'of' | 'off') power)*
    fn term(&mut self) -> Option<f64> {
        let mut value = self.power()?;
        loop {
            if self.eat("*") || self.eat("×") || self.eat("x ") {
                value *= self.power()?;
            } else if self.eat("/") || self.eat("÷") {
                value /= self.power()?;
            } else if self.eat("mod") {
                value %= self.power()?;
            } else if self.percent && self.eat("off ") {
                value = self.power()? * (1.0 - value);
            } else if self.percent && self.eat("of ") {
                value *= self.power()?;
            } else {
                return Some(value);
            }
            self.percent = false;
        }
    }

    // power := unary ('^' power)?   (right associative: 2^3^2 is 2^9)
    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.eat("^") || self.eat("**") {
            let raised = base.powf(self.power()?);
            self.percent = false;
            return Some(raised);
        }
        Some(base)
    }

    fn unary(&mut self) -> Option<f64> {
        if self.eat("-") {
            return Some(-self.unary()?);
        }
        if self.eat("+") {
            return self.unary();
        }
        let value = self.atom()?;
        // A percent sign after a number is that many hundredths.
        self.percent = self.eat("%");
        if self.percent { Some(value / 100.0) } else { Some(value) }
    }

    fn atom(&mut self) -> Option<f64> {
        self.space();
        if self.eat("(") {
            let value = self.expr()?;
            // Forgive a missing closing bracket at the very end, as you're still typing it.
            if !self.eat(")") && self.pos < self.src.len() {
                return None;
            }
            return Some(value);
        }
        for (name, f) in FUNCTIONS {
            if self.eat(name) {
                return Some(f(self.unary()?));
            }
        }
        if self.eat("pi") || self.eat("π") {
            return Some(std::f64::consts::PI);
        }
        if self.eat("e") {
            return Some(std::f64::consts::E);
        }
        self.number()
    }

    fn number(&mut self) -> Option<f64> {
        self.space();
        for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
            if self.src[self.pos..].get(..2).is_some_and(|s| s.eq_ignore_ascii_case(prefix.as_bytes())) {
                let digits = &self.src[self.pos + 2..];
                let n = digits.iter().take_while(|c| c.is_ascii_alphanumeric()).count();
                self.pos += 2 + n;
                return u64::from_str_radix(std::str::from_utf8(&digits[..n]).ok()?, radix).ok().map(|v| v as f64);
            }
        }
        let start = self.pos;
        while let Some(c) = self.src.get(self.pos) {
            // A comma only as it separates thousands: 1,250.
            let after = &self.src[self.pos + 1..];
            let thousands = *c == b',' && after.iter().take_while(|c| c.is_ascii_digit()).count() == 3 && self.pos > start;
            if !(c.is_ascii_digit() || *c == b'.' || *c == b'_' || thousands) {
                break;
            }
            self.pos += 1;
        }
        std::str::from_utf8(&self.src[start..self.pos]).ok()?.replace(['_', ','], "").parse().ok()
    }
}

fn format(value: f64, grouped: bool) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if value.abs() >= 1e15 || value.abs() < 1e-9 {
        return format!("{value:e}");
    }
    let text = format!("{:.10}", value);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if !grouped {
        return text.to_string();
    }
    let (sign, rest) = text.strip_prefix('-').map_or(("", text), |r| ("-", r));
    let (whole, fraction) = rest.split_once('.').map_or((rest, None), |(w, f)| (w, Some(f)));
    let mut out = String::with_capacity(text.len() + whole.len() / 3);
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    match fraction {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

#[cfg(test)]
mod tests {
    use super::evaluate;

    fn shown(s: &str) -> Option<String> {
        evaluate(s).map(|a| a.shown)
    }

    #[test]
    fn sums() {
        assert_eq!(shown("1+2*3").as_deref(), Some("7"));
        assert_eq!(shown("(1+2)*3").as_deref(), Some("9"));
        assert_eq!(shown("2^3^2").as_deref(), Some("512"));
        assert_eq!(shown("10/4").as_deref(), Some("2.5"));
        assert_eq!(shown("-3 + 5").as_deref(), Some("2"));
        assert_eq!(shown("1024*1024").as_deref(), Some("1,048,576"));
        assert_eq!(shown("15% * 80").as_deref(), Some("12"));
        assert_eq!(shown("7 mod 3").as_deref(), Some("1"));
        assert_eq!(shown("sqrt 16").as_deref(), Some("4"));
        assert_eq!(shown("2 × 3").as_deref(), Some("6"));
        assert_eq!(shown("(2+3").as_deref(), Some("5"));
        assert_eq!(evaluate("0.1+0.2").map(|a| a.plain).as_deref(), Some("0.3"));
    }

    #[test]
    fn percentages() {
        assert_eq!(shown("20% of 80").as_deref(), Some("16"));
        assert_eq!(shown("80 + 15%").as_deref(), Some("92"));
        assert_eq!(shown("80 - 25%").as_deref(), Some("60"));
        assert_eq!(shown("100 + 10% + 10%").as_deref(), Some("121"));
        assert_eq!(shown("5% + 15%").as_deref(), Some("0.2"));
        assert_eq!(shown("80 + 15% * 2").as_deref(), Some("80.3"));
        assert_eq!(shown("30% off 1,250").as_deref(), Some("875"));
        assert!(evaluate("100% of the time").is_none());
    }

    #[test]
    fn other_bases() {
        assert_eq!(shown("255 in hex").as_deref(), Some("0xFF"));
        assert_eq!(shown("0xff").as_deref(), Some("255"));
        assert_eq!(shown("0xFF + 1").as_deref(), Some("256"));
        assert_eq!(shown("0b1010 to decimal").as_deref(), Some("10"));
        assert_eq!(shown("2^10 in binary").as_deref(), Some("0b10000000000"));
        assert_eq!(shown("1,250 + 1,000,000").as_deref(), Some("1,001,250"));
        assert!(evaluate("1.5 in hex").is_none());
        assert!(evaluate("0xzz").is_none());
        assert!(evaluate("days until christmas").is_some(), "dates are asked about here too");
    }

    #[test]
    fn conversions() {
        assert_eq!(shown("5 km in miles").as_deref(), Some("3.106856 mi"));
        assert_eq!(shown("72 f to c").as_deref(), Some("22.222222°C"));
        assert_eq!(shown("100 c to f").as_deref(), Some("212°F"));
        assert_eq!(shown("0 k in c").as_deref(), Some("-273.15°C"));
        assert_eq!(shown("2 GB in MB").as_deref(), Some("2,000 MB"));
        assert_eq!(shown("1 GiB to MiB").as_deref(), Some("1,024 MiB"));
        assert_eq!(shown("90 min in hours").as_deref(), Some("1.5 h"));
        assert_eq!(shown("6 ft to cm").as_deref(), Some("182.88 cm"));
        assert_eq!(shown("(2+3)kg in lb").as_deref(), Some("11.023113 lb"));
        assert_eq!(shown("100 km/h to mph").as_deref(), Some("62.137119 mph"));
        assert_eq!(evaluate("5 km in miles").map(|a| a.plain).as_deref(), Some("3.106856"));
        assert!(evaluate("5 km in kg").is_none(), "different measures");
        assert!(evaluate("log in to github").is_none());
        assert!(evaluate("photos in 2024").is_none());
    }

    #[test]
    fn not_sums() {
        assert!(evaluate("42").is_none());
        assert!(evaluate("firefox").is_none());
        assert!(evaluate("1/0").is_none());
        assert!(evaluate("3 +").is_none());
        assert!(evaluate("e-mail").is_none());
        assert!(evaluate("7-zip").is_none());
    }
}
