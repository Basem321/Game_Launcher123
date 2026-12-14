use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    fn now_unix_ms(&self) -> i64;
}

#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

#[derive(Debug)]
pub struct FakeClock {
    now_ms: AtomicI64,
}

impl FakeClock {
    pub fn new(initial_ms: i64) -> Self {
        Self {
            now_ms: AtomicI64::new(initial_ms),
        }
    }

    pub fn advance_ms(&self, delta_ms: i64) {
        self.now_ms.fetch_add(delta_ms, Ordering::Relaxed);
    }

    pub fn advance_hours(&self, hours: i64) {
        self.advance_ms(hours * 3_600_000);
    }

    pub fn advance_days(&self, days: i64) {
        self.advance_hours(days * 24);
    }
}

impl Clock for FakeClock {
    fn now_unix_ms(&self) -> i64 {
        self.now_ms.load(Ordering::Relaxed)
    }
}

/// Formats UTC unix milliseconds as `YYYY-MM-DDTHH:MM:SS.fffZ` (compatible with the established round-trip format).
pub fn format_iso_utc_ms(unix_ms: i64) -> String {
    let secs = unix_ms.div_euclid(1000);
    let ms = unix_ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{ms:03}Z")
}

/// Parses ISO-8601 timestamp (`YYYY-MM-DDTHH:MM:SS[.fffffff]Z` or with
/// a `±HH:MM` offset) into unix milliseconds (BUG-079: offsets are
/// applied, fields range-checked, fractional seconds parsed by chars
/// so multi-byte input cannot panic on byte slicing).
pub fn parse_iso_utc_ms(raw: &str) -> Option<i64> {
    let trimmed = raw.trim().trim_end_matches('Z');
    let (date_part, time_part) = trimmed.split_once('T')?;
    let mut d = date_part.split('-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: i64 = d.next()?.parse().ok()?;
    let day: i64 = d.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year.abs() > 999_999 {
        return None;
    }

    // Split a trailing ±HH:MM[:SS] offset (after the time itself).
    let (time_no_tz, offset_secs) = split_offset(time_part);
    let (hms, frac) = match time_no_tz.split_once('.') {
        Some((h, f)) => (h, f),
        None => (time_no_tz, ""),
    };
    let mut t = hms.split(':');
    let hour: i64 = t.next()?.parse().ok()?;
    let min: i64 = t.next()?.parse().ok()?;
    let sec: i64 = t.next()?.parse().ok()?;
    if hour > 23 || min > 59 || sec > 61 {
        return None;
    }
    let ms: i64 = if frac.is_empty() {
        0
    } else {
        let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        let mut padded = digits;
        while padded.len() < 3 {
            padded.push('0');
        }
        padded.chars().take(3).collect::<String>().parse().ok()?
    };

    let days = days_from_civil(year, month, day);
    let local_secs = (days * 86_400) + (hour * 3_600) + (min * 60) + sec;
    Some((local_secs - offset_secs) * 1000 + ms)
}

/// Splits `HH:MM:SS[.frac]±HH:MM` into the local time text and offset
/// seconds (positive offset = east of UTC, so UTC = local - offset).
fn split_offset(time_part: &str) -> (&str, i64) {
    // The offset sign is the first + or - after the HH:MM:SS core.
    let Some(sign_pos) = time_part
        .char_indices()
        .skip_while(|(_, c)| *c != '+' && *c != '-')
        .map(|(i, _)| i)
        .find(|&i| i >= 8 || time_part[..i].matches(':').count() >= 2)
    else {
        return (time_part, 0);
    };
    let sign = if time_part.as_bytes()[sign_pos] == b'-' {
        -1
    } else {
        1
    };
    let offset_text = &time_part[sign_pos + 1..];
    let mut it = offset_text.split(':');
    let Some(hours) = it.next().and_then(|h| h.parse::<i64>().ok()) else {
        return (time_part, 0);
    };
    let minutes = it.next().and_then(|m| m.parse::<i64>().ok()).unwrap_or(0);
    (
        &time_part[..sign_pos],
        sign * (hours * 3_600 + minutes * 60),
    )
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
