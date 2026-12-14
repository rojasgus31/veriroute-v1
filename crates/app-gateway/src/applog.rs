//! Minimal logging to stderr. Never pass secrets here: log that a key exists and its length, not the key.

use std::fmt::Arguments;
use std::time::{SystemTime, UNIX_EPOCH};

/// UTC `YYYY-MM-DDTHH:MM:SS.mmmZ` from a unix time in milliseconds (civil-from-days, no dependency).
fn iso(ms: u128) -> String {
    let secs = (ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms % 1000
    )
}

pub fn write(level: &str, args: Arguments) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    eprintln!("{} {level:<5} {args}", iso(now));
}

#[macro_export]
macro_rules! log_info { ($($t:tt)*) => { $crate::applog::write("INFO", format_args!($($t)*)) }; }
#[macro_export]
macro_rules! log_warn { ($($t:tt)*) => { $crate::applog::write("WARN", format_args!($($t)*)) }; }

#[cfg(test)]
mod tests {
    #[test]
    fn formats_known_instants() {
        assert_eq!(super::iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(super::iso(1_797_229_670_637), "2026-12-14T06:27:50.637Z");
        assert_eq!(super::iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }
}
