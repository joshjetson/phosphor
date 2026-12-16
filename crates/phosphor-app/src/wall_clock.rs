//! The time where the player is, for the few things that put a date or a
//! time into a file name: an export's default name and a saved version's.
//!
//! A local time is kept as seconds since 1970 *on the player's clock* — the
//! Unix time plus the zone's offset — so that dividing by a day gives the
//! player's calendar day and comparing two is comparing what the player saw.
//! On Windows the zone's offset is the one in force now (see `utc_offset`).

use std::time::SystemTime;

/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// A moment on the player's clock, as local seconds since 1970.
pub type Local = i64;

/// Now, on the player's clock.
#[must_use]
pub fn now() -> Local {
    of(SystemTime::now())
}

/// `time` on the player's clock — a file's modified time, say.
#[must_use]
pub fn of(time: SystemTime) -> Local {
    let unix = time.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    unix + utc_offset(unix)
}

/// The calendar day `at` falls on, `(year, month, day)`.
#[must_use]
pub fn date(at: Local) -> (i32, u32, u32) {
    civil_from_days(at.div_euclid(DAY))
}

/// The time of day `at` names, `(hour, minute, second)`.
#[must_use]
pub fn time(at: Local) -> (u32, u32, u32) {
    let secs = at.rem_euclid(DAY) as u32;
    (secs / 3600, secs / 60 % 60, secs % 60)
}

/// The moment a calendar date and time of day name, or `None` for one that
/// is not on the calendar.
#[must_use]
pub fn at((year, month, day): (i32, u32, u32), (hour, minute, second): (u32, u32, u32)) -> Option<Local> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    (civil_from_days(days) == (year, month, day))
        .then(|| days * DAY + i64::from(hour * 3600 + minute * 60 + second))
}

#[cfg(unix)]
fn utc_offset(now: i64) -> i64 {
    let time = now as libc::time_t;
    // SAFETY: `localtime_r` reads the one `time_t` and writes the zeroed
    // `tm` it is handed; both outlive the call.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return 0;
    }
    #[allow(clippy::unnecessary_cast)] // `c_long` is not `i64` everywhere
    let offset = tm.tm_gmtoff as i64;
    offset
}

/// Windows says the zone's offset as it is now, not as it was at `now`:
/// a time from the other side of a daylight-saving change reads an hour
/// out, which is the price of not carrying a time zone database.
#[cfg(windows)]
fn utc_offset(_now: i64) -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    /// `TIME_ZONE_ID_DAYLIGHT`, `TIME_ZONE_ID_INVALID`.
    const DAYLIGHT: u32 = 2;
    const INVALID: u32 = u32::MAX;
    // SAFETY: `GetTimeZoneInformation` writes into the zeroed struct it is
    // handed, which outlives the call.
    let mut zone: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    let which = unsafe { GetTimeZoneInformation(&mut zone) };
    if which == INVALID {
        return 0;
    }
    // The bias is minutes to add to local time to reach UTC.
    let bias = zone.Bias + if which == DAYLIGHT { zone.DaylightBias } else { zone.StandardBias };
    -i64::from(bias) * 60
}

#[cfg(not(any(unix, windows)))]
fn utc_offset(_now: i64) -> i64 {
    0
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
#[must_use]
pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day)
}

/// A calendar date to days since 1970-01-01, the other way round.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_and_time_go_there_and_back() {
        let moment = at((2026, 12, 16), (14, 32, 5)).unwrap();
        assert_eq!(date(moment), (2026, 12, 16));
        assert_eq!(time(moment), (14, 32, 5));
        assert_eq!(at((2024, 2, 29), (0, 0, 0)).map(date), Some((2024, 2, 29)));
        assert_eq!(at((2026, 2, 30), (0, 0, 0)), None, "a day the calendar does not have");
        assert_eq!(at((2026, 1, 1), (24, 0, 0)), None);
    }
}
