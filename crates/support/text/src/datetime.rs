//! Date and time fields: the text a date field (`field: "dateTime"`) shows for a moment, from its
//! `format`, a Unicode date pattern (`"MMMM d, yyyy"`), and the local clock.
//!
//! A date field without a format shows the run's language's short date. Numeric parts are written
//! the same in every language; a pattern with month or day names or AM/PM is only computed for
//! English and Chinese, so in another language the field keeps the text it was saved with.

/// A local date and time: what the clock read, or a fixed moment (tests, deterministic output).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: i32,
    /// 1–12.
    pub month: u32,
    /// 1–31.
    pub day: u32,
    /// 0–23.
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl DateTime {
    pub fn new(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Self {
        DateTime { year, month, day, hour, minute, second }
    }

    /// The local date and time now (the user's time zone); `None` where there is no clock (wasm).
    /// With `SOURCE_DATE_EPOCH` set (seconds since 1970, the reproducible-builds convention),
    /// it is that instant in UTC instead, so headless renders of date fields are reproducible.
    pub fn now_local() -> Option<DateTime> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use chrono::{Datelike, Timelike};
            if let Some(n) = std::env::var("SOURCE_DATE_EPOCH")
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .and_then(|secs| chrono::DateTime::from_timestamp(secs, 0))
            {
                return Some(DateTime::new(n.year(), n.month(), n.day(), n.hour(), n.minute(), n.second()));
            }
            let n = chrono::Local::now();
            Some(DateTime::new(n.year(), n.month(), n.day(), n.hour(), n.minute(), n.second()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
    }

    /// A real calendar date and time of day.
    fn is_valid(&self) -> bool {
        let leap = self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0);
        let days = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return false,
        };
        (1..=9999).contains(&self.year) && (1..=days).contains(&self.day) && self.hour < 24 && self.minute < 60 && self.second < 61
    }

    /// Day of the week, 0 = Sunday (days since 1970-01-01, Howard Hinnant's algorithm).
    fn weekday(&self) -> usize {
        let (y, m, d) = (i64::from(self.year), i64::from(self.month), i64::from(self.day));
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        (days + 4).rem_euclid(7) as usize
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Chinese weekday names follow "星期" (Sunday first), and the morning/afternoon markers.
const ZH_WEEK: &str = "\u{661F}\u{671F}";
const ZH_WEEKDAYS: [char; 7] = ['\u{65E5}', '\u{4E00}', '\u{4E8C}', '\u{4E09}', '\u{56DB}', '\u{4E94}', '\u{516D}'];
const ZH_MONTH: char = '\u{6708}';
const ZH_AM: &str = "\u{4E0A}\u{5348}";
const ZH_PM: &str = "\u{4E0B}\u{5348}";

/// Is `field` a date field (`dateTime`, or the `datetimeFigureOut` a file may hold)?
pub fn is_date_field(field: &str) -> bool {
    field == "dateTime" || field == "datetimeFigureOut"
}

/// The text date field `field` with pattern `format` shows at `now` in a run of language `lang`
/// (BCP 47, e.g. `en-US`); without a format, the language's short date. `None` when `field` isn't
/// a date field, `now` isn't a real date, the pattern has a letter it does not know, or it needs
/// names or AM/PM in a language other than English or Chinese: the field keeps its saved text.
pub fn field_text(field: &str, format: Option<&str>, lang: Option<&str>, now: DateTime) -> Option<String> {
    if !is_date_field(field) || !now.is_valid() {
        return None;
    }
    let lang = lang.map(str::trim).filter(|l| !l.is_empty()).unwrap_or("en-US").to_ascii_lowercase();
    match format {
        None => Some(short_date(&lang, now)),
        Some(pattern) => pattern_text(pattern, &lang, now),
    }
}

/// `pattern` (Unicode date pattern letters `y M d E H h m s a`; text in single quotes, `''` a
/// quote; other characters as they are) written for `now` in language `lang` (lower case).
fn pattern_text(pattern: &str, lang: &str, now: DateTime) -> Option<String> {
    let english = lang == "en" || lang.starts_with("en-");
    let chinese = lang == "zh" || lang.starts_with("zh-");
    let named = |text: String| (english || chinese).then_some(text);
    let (y, m, d, h, mi, s) = (now.year, now.month, now.day, now.hour, now.minute, now.second);
    let h12 = match h % 12 {
        0 => 12,
        v => v,
    };
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if c == '\'' {
            // Quoted text; `''` is a quote.
            if chars.get(i + 1) == Some(&'\'') {
                out.push('\'');
                i += 2;
                continue;
            }
            i += 1;
            while let Some(&q) = chars.get(i) {
                if q == '\'' {
                    if chars.get(i + 1) == Some(&'\'') {
                        out.push('\'');
                        i += 2;
                        continue;
                    }
                    break;
                }
                out.push(q);
                i += 1;
            }
            i += 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            out.push(c);
            i += 1;
            continue;
        }
        let mut n = 1;
        while chars.get(i + n) == Some(&c) {
            n += 1;
        }
        i += n;
        let part = match (c, n) {
            ('y', 2) => format!("{:02}", y.rem_euclid(100)),
            ('y', _) => y.to_string(),
            ('M', 1) => m.to_string(),
            ('M', 2) => format!("{m:02}"),
            ('M', _) if chinese => format!("{m}{ZH_MONTH}"),
            ('M', 3) => named(MONTHS.get(m.checked_sub(1)? as usize)?.get(..3)?.to_string())?,
            ('M', _) => named(MONTHS.get(m.checked_sub(1)? as usize)?.to_string())?,
            ('d', 1) => d.to_string(),
            ('d', 2) => format!("{d:02}"),
            ('E', _) if chinese => format!("{ZH_WEEK}{}", ZH_WEEKDAYS.get(now.weekday())?),
            ('E', 1..=3) => named(DAYS.get(now.weekday())?.get(..3)?.to_string())?,
            ('E', _) => named(DAYS.get(now.weekday())?.to_string())?,
            ('H', 1) => h.to_string(),
            ('H', 2) => format!("{h:02}"),
            ('h', 1) => h12.to_string(),
            ('h', 2) => format!("{h12:02}"),
            ('m', 1) => mi.to_string(),
            ('m', 2) => format!("{mi:02}"),
            ('s', 1) => s.to_string(),
            ('s', 2) => format!("{s:02}"),
            ('a', 1) if chinese => (if h < 12 { ZH_AM } else { ZH_PM }).to_string(),
            ('a', 1) => named((if h < 12 { "AM" } else { "PM" }).to_string())?,
            _ => return None,
        };
        out.push_str(&part);
    }
    Some(out)
}

/// The short (numeric) date of language `lang` (lower case), US order unless the language is
/// known to write its dates another way.
fn short_date(lang: &str, t: DateTime) -> String {
    let (y, m, d) = (t.year, t.month, t.day);
    let primary = lang.split(['-', '_']).next().unwrap_or("");
    match lang {
        "en-gb" | "en-au" | "en-nz" | "en-ie" | "en-in" => return format!("{d:02}/{m:02}/{y}"),
        "en-ca" | "fr-ca" | "en-za" => return format!("{y}-{m:02}-{d:02}"),
        _ => {}
    }
    match primary {
        "fr" | "es" | "it" | "pt" | "el" | "ca" | "vi" => format!("{d:02}/{m:02}/{y}"),
        "de" | "ru" | "pl" | "cs" | "sk" | "tr" | "fi" | "nb" | "nn" | "no" | "da" | "uk" | "ro" => format!("{d:02}.{m:02}.{y}"),
        "nl" => format!("{d}-{m}-{y}"),
        "ja" | "zh" => format!("{y}/{m}/{d}"),
        "ko" | "sv" | "lt" => format!("{y}-{m:02}-{d:02}"),
        _ => format!("{m}/{d}/{y}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRI: DateTime = DateTime { year: 2026, month: 10, day: 9, hour: 20, minute: 5, second: 7 };

    /// The patterns of DrawingML's `datetime1`…`datetime13` in US English (kition-office-core
    /// `drawingml::DATE_FORMATS_EN_US`), and what each shows.
    const EN_US: [(&str, &str); 13] = [
        ("M/d/yyyy", "10/9/2026"),
        ("EEEE, MMMM d, yyyy", "Friday, October 9, 2026"),
        ("d MMMM yyyy", "9 October 2026"),
        ("MMMM d, yyyy", "October 9, 2026"),
        ("d-MMM-yy", "9-Oct-26"),
        ("MMMM yy", "October 26"),
        ("MMM-yy", "Oct-26"),
        ("M/d/yyyy h:mm a", "10/9/2026 8:05 PM"),
        ("M/d/yyyy h:mm:ss a", "10/9/2026 8:05:07 PM"),
        ("H:mm", "20:05"),
        ("H:mm:ss", "20:05:07"),
        ("h:mm a", "8:05 PM"),
        ("h:mm:ss a", "8:05:07 PM"),
    ];

    #[test]
    fn english_patterns_of_every_drawingml_date_type() {
        for (pattern, shown) in EN_US {
            assert_eq!(field_text("dateTime", Some(pattern), Some("en-US"), FRI).as_deref(), Some(shown), "{pattern}");
        }
        assert_eq!(kition_office_core::drawingml::DATE_FORMATS_EN_US, EN_US.map(|(pattern, _)| pattern));
        assert_eq!(field_text("dateTime", None, Some("en-US"), FRI).as_deref(), Some("10/9/2026"));
        assert_eq!(field_text("datetimeFigureOut", None, Some("en-US"), FRI).as_deref(), Some("10/9/2026"));
        // No language: US English. Midnight and noon are 12 on the clock.
        assert_eq!(field_text("dateTime", Some("h:mm a"), None, DateTime::new(2024, 2, 29, 0, 0, 0)).as_deref(), Some("12:00 AM"));
        assert_eq!(field_text("dateTime", Some("h:mm a"), None, DateTime::new(2024, 2, 29, 12, 30, 0)).as_deref(), Some("12:30 PM"));
        assert_eq!(
            field_text("dateTime", Some("EEEE, MMMM d, yyyy"), None, DateTime::new(2000, 1, 1, 0, 0, 0)).as_deref(),
            Some("Saturday, January 1, 2000")
        );
        // Quoted text and padded parts.
        assert_eq!(field_text("dateTime", Some("'Day' dd.MM.yy HH'h'"), None, FRI).as_deref(), Some("Day 09.10.26 20h"));
    }

    #[test]
    fn language_orders_the_short_date_and_keeps_names_english_or_chinese_only() {
        assert_eq!(field_text("dateTime", None, Some("en-GB"), FRI).as_deref(), Some("09/10/2026"));
        assert_eq!(field_text("datetimeFigureOut", None, Some("de-DE"), FRI).as_deref(), Some("09.10.2026"));
        assert_eq!(field_text("dateTime", None, Some("ja-JP"), FRI).as_deref(), Some("2026/10/9"));
        assert_eq!(field_text("dateTime", None, Some("sv-SE"), FRI).as_deref(), Some("2026-10-09"));
        assert_eq!(field_text("dateTime", Some("H:mm"), Some("fr-FR"), FRI).as_deref(), Some("20:05"));
        // Month names or AM/PM in another language: not computed (the field keeps its saved text).
        assert_eq!(field_text("dateTime", Some("EEEE, MMMM d, yyyy"), Some("de-DE"), FRI), None);
        assert_eq!(field_text("dateTime", Some("h:mm a"), Some("fr-FR"), FRI), None);
        assert_eq!(field_text("dateTime", Some("MMMM d, yyyy"), Some("en-GB"), FRI).as_deref(), Some("October 9, 2026"));
    }

    #[test]
    fn chinese_patterns_of_every_drawingml_date_type() {
        let t = DateTime::new(2026, 9, 20, 16, 9, 5);
        let shown = [
            "2026/9/20",
            "2026\u{5E74}9\u{6708}20\u{65E5}\u{661F}\u{671F}\u{65E5}",
            "2026\u{5E74}9\u{6708}20\u{65E5}",
            "2026\u{5E74}9\u{6708}",
            "2026-9-20",
            "9\u{6708}20\u{65E5}",
            "26\u{5E74}9\u{6708}",
            "2026/9/20 16:09",
            "2026/9/20 16:09:05",
            "16:09",
            "16:09:05",
            "\u{4E0B}\u{5348}4:09",
            "\u{4E0B}\u{5348}4:09:05",
        ];
        for (pattern, shown) in kition_office_core::drawingml::DATE_FORMATS_ZH.iter().zip(shown) {
            assert_eq!(field_text("dateTime", Some(pattern), Some("zh-CN"), t).as_deref(), Some(shown), "{pattern}");
        }
        assert_eq!(
            field_text("dateTime", Some("ah:mm"), Some("zh-TW"), DateTime::new(2026, 9, 20, 0, 5, 0)).as_deref(),
            Some("\u{4E0A}\u{5348}12:05")
        );
    }

    #[test]
    fn other_fields_unknown_letters_and_impossible_dates_give_nothing() {
        assert_eq!(field_text("slideNumber", None, None, FRI), None);
        assert_eq!(field_text("datetime4", None, None, FRI), None, "a DrawingML code is not a stored field");
        assert_eq!(field_text("dateTime", Some("d Q yyyy"), None, FRI), None);
        for bad in [
            DateTime::new(2026, 0, 9, 0, 0, 0),
            DateTime::new(2026, 13, 9, 0, 0, 0),
            DateTime::new(2026, 2, 29, 0, 0, 0),
            DateTime::new(2026, 4, 31, 0, 0, 0),
            DateTime::new(2026, 1, 1, 24, 0, 0),
            DateTime::new(i32::MIN, 1, 1, 0, 0, 0),
            DateTime::new(i32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX),
        ] {
            assert_eq!(field_text("dateTime", Some("EEEE, MMMM d, yyyy"), None, bad), None, "{bad:?}");
        }
        assert!(is_date_field("datetimeFigureOut") && is_date_field("dateTime") && !is_date_field("slideNumber"));
    }

    #[test]
    fn the_clock_reads_a_real_date() {
        if let Some(now) = DateTime::now_local() {
            assert!(field_text("dateTime", None, None, now).is_some(), "{now:?}");
        }
    }
}
