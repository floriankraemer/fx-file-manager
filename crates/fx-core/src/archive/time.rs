//! MS-DOS timestamps of zip entries. They carry no time zone and are read and written as UTC;
//! the extended-timestamp field, which we write, is exact.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;

/// (year, month, day, hour, minute, second)
pub(super) type Civil = (u16, u8, u8, u8, u8, u8);

pub(super) fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub(super) fn from_unix_secs(secs: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

// Both conversions are Howard Hinnant's civil-calendar algorithms, for years from 1970.
pub(super) fn from_civil((y, m, d, hour, minute, second): Civil) -> Option<SystemTime> {
    let (y, m, d) = (u64::from(y), u64::from(m), u64::from(d));
    let y = if m <= 2 { y.checked_sub(1)? } else { y };
    let (era, year_of_era) = (y / 400, y % 400);
    let month_from_march = (m + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + d.checked_sub(1)?;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = (era * 146_097 + day_of_era).checked_sub(719_468)?;
    let time = u64::from(hour) * 3600 + u64::from(minute) * 60 + u64::from(second);
    from_unix_secs(days * DAY + time)
}

pub(super) fn to_civil(t: SystemTime) -> Civil {
    let secs = unix_secs(t);
    let z = secs / DAY + 719_468;
    let (era, day_of_era) = (z / 146_097, z % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let d = day_of_year - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = year_of_era + era * 400 + u64::from(m <= 2);
    let time = secs % DAY;
    (
        u16::try_from(y).unwrap_or(u16::MAX),
        m as u8,
        d as u8,
        (time / 3600) as u8,
        (time / 60 % 60) as u8,
        (time % 60) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates_round_trip() {
        for (secs, civil) in [
            (0, (1970, 1, 1, 0, 0, 0)),
            (951_827_696, (2000, 2, 29, 12, 34, 56)),
            (1_700_000_000, (2023, 11, 14, 22, 13, 20)),
            (4_102_444_799, (2099, 12, 31, 23, 59, 59)),
        ] {
            let t = from_unix_secs(secs).unwrap();
            assert_eq!(to_civil(t), civil);
            assert_eq!(from_civil(civil), Some(t));
        }
    }
}
