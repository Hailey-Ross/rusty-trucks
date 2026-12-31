//! FELanguage formatting natives (registrar 825AA5E8): `{N:type[.P]}` placeholders, data separators.
//! Details and gaps: docs/hails-additions/31-retail-menus.md#felanguage-formatting
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, PartialEq)]
pub struct NumberFormat {
    pub decimal: char,
    pub group: char,
    pub group_size: usize,
}

impl Default for NumberFormat {
    fn default() -> Self {
        Self { decimal: '.', group: ',', group_size: 3 }
    }
}

/// The string id of a language's number pattern and retail's built-in pattern (8290E680).
pub const NUMBER_FORMAT_ID: &str = "ID_COMMON_NUMBER_FORMAT";
pub const DEFAULT_NUMBER_PATTERN: &str = "XXX,XXX.XX";

impl NumberFormat {
    /// Reads a number pattern like retail's 8290E680: '.', ',', space and no-break space are separators; the first
    /// one is the group separator and its position the group size, a later one the decimal point ('-' while unset).
    pub fn from_pattern(pattern: &str) -> Self {
        let (mut decimal, mut group, mut group_size) = ('-', '-', None);
        for (i, c) in pattern.chars().enumerate() {
            if matches!(c, '.' | ',' | ' ' | '\u{a0}') {
                group_size.get_or_insert(i);
                if group == '-' {
                    group = c;
                } else {
                    decimal = c;
                }
            }
        }
        Self { decimal, group, group_size: group_size.unwrap_or(0) }
    }

    /// The chosen language's format (its `ID_COMMON_NUMBER_FORMAT`, a mod's text over it), else the built-in one.
    pub fn current() -> Self {
        let pattern = crate::language::string(NUMBER_FORMAT_ID).filter(|p| !p.is_empty());
        Self::from_pattern(pattern.as_deref().unwrap_or(DEFAULT_NUMBER_PATTERN))
    }

    pub fn int(&self, n: i64) -> String {
        let digits = n.unsigned_abs().to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && self.group_size > 0 && (digits.len() - i) % self.group_size == 0 {
                out.push(self.group);
            }
            out.push(c);
        }
        if n < 0 {
            out.insert(0, '-');
        }
        out
    }
    /// Grouped integer digits, then exactly `decimals` digits, rounded half up with carry (8290E370: 9.999 at 2 gives 10.00).
    pub fn float(&self, x: f64, decimals: usize) -> String {
        if !x.is_finite() {
            return String::new();
        }
        let scale = 10f64.powi(decimals.min(9) as i32);
        let scaled = (x.abs() * scale + 0.5).floor();
        let whole = (scaled / scale).floor();
        let frac = scaled - whole * scale;
        let mut out = String::new();
        if x < 0.0 && scaled > 0.0 {
            out.push('-');
        }
        out.push_str(&self.int(whole as i64));
        if decimals > 0 {
            out.push(self.decimal);
            out.push_str(&format!("{:0width$}", frac as u64, width = decimals.min(9)));
        }
        out
    }
}

/// A script value as the natives see it.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Number(f64),
    Bool(bool),
    Text(String),
    Undefined,
}

fn integral(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0 && x.abs() < 9.0e15
}

/// GetLocalizedFormatNumberString (825AAB50): int grouped, float with `decimals` (default 3); other values give
/// an empty string (retail returns an uninitialised buffer).
pub fn number_string(format: &NumberFormat, value: &Arg, decimals: Option<usize>) -> String {
    match value {
        Arg::Number(x) if integral(*x) => format.int(*x as i64),
        Arg::Number(x) => format.float(*x, decimals.unwrap_or(3)),
        _ => String::new(),
    }
}

/// One placeholder `{N:type[.P]}` at `chars[i]`; returns (index, type, precision, length).
fn placeholder(chars: &[char], i: usize) -> Option<(usize, String, Option<usize>, usize)> {
    let close = chars[i..].iter().position(|c| *c == '}')? + i;
    let body: String = chars[i + 1..close].iter().collect();
    let (n, kind) = body.split_once(':').unwrap_or((&body, ""));
    let index = n.parse::<usize>().ok().filter(|n| *n <= 9 && n.to_string().len() == 1)?;
    let (kind, precision) = match kind.split_once('.') {
        Some((k, p)) => (k.to_string(), p.parse().ok()),
        None => (kind.to_string(), None),
    };
    Some((index, kind, precision, close - i + 1))
}

/// GetLocalizedFormatString (825AA8B8): every argument is turned into text first (int grouped, bool 0 / 1, float
/// with 2 decimals, text as is), then each placeholder is replaced by its argument's text; the type and precision
/// in the string are ignored. At most 6 arguments.
pub fn format_string(format: &NumberFormat, template: &str, args: &[Arg]) -> String {
    let texts: Vec<String> = args
        .iter()
        .take(6)
        .map(|a| match a {
            Arg::Number(x) if integral(*x) => format.int(*x as i64),
            Arg::Number(x) => format.float(*x, 2),
            Arg::Bool(b) => (*b as i32).to_string(),
            Arg::Text(t) => t.clone(),
            Arg::Undefined => String::new(),
        })
        .collect();
    substitute(template, |index, _, _| texts.get(index).cloned(), false)
}

/// GetLocalizedFormatStringCustom (825AAAA8): the arguments come as one comma list (up to 20, 63 characters each);
/// `d` placeholders format an integer (grouped), `f` a float with the placeholder's precision (default 3), other
/// types the text as is. Retail leaves a placeholder literal when its index is not above the highest one used.
pub fn format_string_custom(format: &NumberFormat, template: &str, list: &str) -> String {
    let args: Vec<String> = list.split(',').take(20).map(|a| a.chars().take(63).collect()).collect();
    substitute(
        template,
        |index, kind, precision| {
            let a = args.get(index)?;
            Some(match kind {
                "d" => format.int(c_atoi(a)),
                "f" => format.float(a.trim().parse::<f64>().unwrap_or(0.0), precision.unwrap_or(3)),
                _ => a.clone(),
            })
        },
        true,
    )
}

/// The challenge description path (825C2018 -> 8290C9A0, research b977 §1.4): the arguments go to the placeholders in
/// ascending index order, one per index present (8290CBD8), so `{1:TEAMMATE}` with one argument takes it. `d` / `i`
/// format an integer, `f` a float, a registered type through `typed` (TEAMMATE 824FEAB8), anything else the text.
pub fn format_typed(format: &NumberFormat, template: &str, args: &[String], typed: impl Fn(&str, &str) -> Option<String>) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut indices: Vec<usize> = (0..chars.len()).filter(|&i| chars[i] == '{').filter_map(|i| placeholder(&chars, i).map(|p| p.0)).collect();
    indices.sort_unstable();
    indices.dedup();
    let by_index: BTreeMap<usize, &String> = indices.into_iter().zip(args).collect();
    substitute(
        template,
        |index, kind, precision| {
            let a = by_index.get(&index)?;
            Some(match kind {
                "d" | "i" => format.int(c_atoi(a)),
                "f" => format.float(a.trim().parse::<f64>().unwrap_or(0.0), precision.unwrap_or(3)),
                _ => typed(kind, a).unwrap_or_else(|| (*a).clone()),
            })
        },
        false,
    )
}

/// The typed formats a challenge text uses beyond d / i / f (824FE848 registers them): `points` (handler 824FEA28)
/// prints the int with the thousands separator and no suffix (research b1020), `distance` (824FE848) meters or feet.
/// Other types: None (the argument as is).
pub fn retail_typed(format: &NumberFormat, kind: &str, arg: &str) -> Option<String> {
    match kind {
        "points" => Some(format.int(c_atoi(arg))),
        "distance" => {
            let word = |id: &str, default: &str| crate::language::string(id).filter(|w| !w.is_empty()).unwrap_or_else(|| default.to_owned());
            Some(distance_typed(format, arg, IMPERIAL.load(Ordering::Relaxed), &word("ID_COMMON_METRIC_DISTANCE", "m"), &word("ID_COMMON_METRIC_NEW_FEET", "ft")))
        }
        _ => None,
    }
}

/// Game Settings > Units is imperial, kept current by the HUD.
static IMPERIAL: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_imperial(on: bool) {
    IMPERIAL.store(on, Ordering::Relaxed);
}

fn distance_typed(format: &NumberFormat, arg: &str, imperial: bool, metres: &str, feet: &str) -> String {
    let value = arg.trim().parse().unwrap_or(0.0);
    skate_core::career_stats::distance_text(value, imperial, &|x, d| format.float(x, d), metres, feet)
}

/// The TEAMMATE type (824FEAB8): teammate v's name while 0 < v <= the names given, else `unknown`.
pub fn teammate_text(arg: &str, names: &[String], unknown: &str) -> String {
    let v = c_atoi(arg);
    usize::try_from(v).ok().filter(|&v| v > 0).and_then(|v| names.get(v - 1)).cloned().unwrap_or_else(|| unknown.to_owned())
}

fn c_atoi(s: &str) -> i64 {
    let s = s.trim_start();
    let (neg, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let n: i64 = digits.chars().take_while(char::is_ascii_digit).fold(0i64, |n, c| {
        n.saturating_mul(10).saturating_add(c as i64 - '0' as i64)
    });
    if neg { -n } else { n }
}

fn substitute(
    template: &str,
    value: impl Fn(usize, &str, Option<usize>) -> Option<String>,
    increasing: bool,
) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut highest: Option<usize> = None;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if chars.get(i + 1) == Some(&'{') {
                out.push('{');
                i += 2;
                continue;
            }
            if let Some((index, kind, precision, len)) = placeholder(&chars, i) {
                let allowed = !increasing || highest.is_none_or(|h| index > h);
                if allowed {
                    if let Some(v) = value(index, &kind, precision) {
                        out.push_str(&v);
                        highest = Some(index);
                        i += len;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Resolves a label id (or `#literal`) to its template; unknown ids give the id itself (as `apt_text::localize`).
pub fn template<'a>(language: &'a BTreeMap<String, String>, id: &'a str) -> &'a str {
    if let Some(literal) = id.strip_prefix('#') {
        return literal;
    }
    language.get(id).map_or(id, String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fe_language_numbers_follow_retail() {
        let f = NumberFormat::default();
        assert_eq!(number_string(&f, &Arg::Number(25000.0), None), "25,000");
        assert_eq!(number_string(&f, &Arg::Number(-1234567.0), None), "-1,234,567");
        assert_eq!(number_string(&f, &Arg::Number(1.5), Some(2)), "1.50");
        assert_eq!(f.float(9.999, 2), "10.00");
        assert_eq!(number_string(&f, &Arg::Undefined, None), "");
    }

    #[test]
    fn number_patterns_parse_like_8290e680() {
        assert_eq!(NumberFormat::from_pattern(DEFAULT_NUMBER_PATTERN), NumberFormat::default());
        let german = NumberFormat::from_pattern("XXX.XXX,XX");
        assert_eq!((german.group, german.decimal, german.group_size), ('.', ',', 3));
        assert_eq!(number_string(&german, &Arg::Number(1234567.5), Some(2)), "1.234.567,50");
        let french = NumberFormat::from_pattern("XXX\u{a0}XXX,XX");
        assert_eq!(french.int(25000), "25\u{a0}000");
        let one = NumberFormat::from_pattern("XXXX");
        assert_eq!((one.group, one.decimal, one.group_size), ('-', '-', 0), "no separator leaves retail's '-' marks");
    }

    #[test]
    fn challenge_descriptions_name_the_teammate() {
        let names = vec!["Gerry".to_string(), "Sal".to_string()];
        let f = NumberFormat::default();
        let typed = |kind: &str, a: &str| (kind == "TEAMMATE").then(|| teammate_text(a, &names, "Unknown"));
        assert_eq!(format_typed(&f, "Shoot {1:TEAMMATE}", &["2".into()], typed), "Shoot Sal");
        assert_eq!(format_typed(&f, "Shoot {0:TEAMMATE}", &["3".into()], typed), "Shoot Unknown");
        assert_eq!(format_typed(&f, "Beat {0:d}", &["12000".into()], typed), format!("Beat {}", f.int(12000)));
        // the Hall of Meat titles (hom_indu_07: "50000"; hom_dwtn_03_sp "25000"); a title without a placeholder ignores it
        let points = |k: &str, a: &str| retail_typed(&f, k, a);
        assert_eq!(format_typed(&f, "Do a {0:points} point bail", &["50000".into()], points), format!("Do a {} point bail", f.int(50000)));
        assert_eq!(format_typed(&f, "Bail into a vehicle", &["1".into()], points), "Bail into a vehicle");
    }

    #[test]
    fn a_goal_distance_has_its_unit() {
        let f = NumberFormat::default();
        let text = |template: &str, arg: &str, imperial: bool| {
            format_typed(&f, template, &[arg.into()], |k, a| (k == "distance").then(|| distance_typed(&f, a, imperial, "m", "ft")))
        };
        assert_eq!(text("Stay within {0:distance.1}", "50", false), "Stay within 50.0 m");
        assert_eq!(text("Stay within {0:distance.1}", "50", true), "Stay within 150.0 ft");
        assert_eq!(text("Do a {0:distance} Grind", "18", false), "Do a 18.0 m Grind");
        assert!(retail_typed(&f, "distance", "50").is_some_and(|t| t.starts_with("50.0 ")));
    }

    #[test]
    fn fe_language_formats_follow_retail() {
        let f = NumberFormat::default();
        assert_eq!(format_string(&f, "{0:d}%", &[Arg::Number(50.0)]), "50%");
        assert_eq!(format_string(&f, "{0:d}%", &[Arg::Number(50.5)]), "50.50%");
        assert_eq!(format_string(&f, "{{0}} {0:s}", &[Arg::Text("x".into())]), "{0}} x");
        let milestone = "Board Sales Milestone {0:d}/{1:d}";
        assert_eq!(format_string_custom(&f, milestone, "2,6"), "Board Sales Milestone 2/6");
        assert_eq!(format_string_custom(&f, "{0:f.1} {1:d}", "1.25,12000"), "1.3 12,000");
        // Indices must increase: a repeated index stays literal.
        assert_eq!(format_string_custom(&f, "{0:d} {0:d}", "1"), "1 {0:d}");
    }
}
