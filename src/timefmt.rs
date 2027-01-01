//! Small time formatting helpers for history rows and the session timer.

/// Converts Unix seconds to a civil (year, month 1..12, day 1..31) date.
pub fn civil(secs: u64) -> (i64, u64, u64) {
    let days = (secs / 86400) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719468;
    let era = if z >= 0 {
        z / 146097
    } else {
        (z - 146096) / 146097
    };
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u64, d as u64)
}

fn month_name(m: u64) -> &'static str {
    match m {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

/// "just now", "5m ago", "3h ago", "yesterday", "4d ago", or "Nov 14" / "Nov 14, 2023".
pub fn relative(at: u64, now: u64) -> String {
    if at == 0 {
        return String::new();
    }
    if at >= now {
        return "just now".to_string();
    }
    let delta = now - at;
    if delta < 60 {
        return "just now".to_string();
    }
    if delta < 3600 {
        return format!("{}m ago", delta / 60);
    }
    if delta < 86400 {
        return format!("{}h ago", delta / 3600);
    }
    if delta < 172800 {
        return "yesterday".to_string();
    }
    if delta < 604800 {
        return format!("{}d ago", delta / 86400);
    }
    let (y, m, d) = civil(at);
    let (ny, _, _) = civil(now);
    if y == ny {
        format!("{} {}", month_name(m), d)
    } else {
        format!("{} {}, {}", month_name(m), d, y)
    }
}

/// "0:07" style elapsed time from milliseconds (rounded down to seconds).
pub fn elapsed(ms: u64) -> String {
    let s = ms / 1000;
    let m = s / 60;
    let r = s % 60;
    format!("{m}:{r:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timefmt_relative_phrases() {
        assert_eq!(relative(0, 1000), "");
        assert_eq!(relative(1000, 1000), "just now");
        assert_eq!(relative(990, 1000), "just now");
        assert_eq!(relative(700, 1000), "5m ago");
        assert_eq!(relative(20_000 - 3 * 3600, 20_000), "3h ago");
    }

    #[test]
    fn timefmt_elapsed_is_minutes_and_seconds() {
        assert_eq!(elapsed(0), "0:00");
        assert_eq!(elapsed(7_400), "0:07");
        assert_eq!(elapsed(65_000), "1:05");
    }
}
