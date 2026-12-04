//! Timestamps the way S3 writes them.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn number(text: &str) -> Option<i64> {
    text.parse().ok()
}

/// Parses `2009-10-12T17:50:30.000Z`, as found in object listings.
pub(super) fn parse_iso8601(text: &str) -> Option<SystemTime> {
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let time = time.split('.').next()?;
    let mut date = date.split('-');
    let mut time = time.split(':');
    let days = days_from_civil(
        number(date.next()?)?,
        number(date.next()?)?,
        number(date.next()?)?,
    );
    let seconds = days * 86_400
        + number(time.next()?)? * 3600
        + number(time.next()?)? * 60
        + number(time.next()?)?;
    let seconds = u64::try_from(seconds).ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(text: &str) -> Option<u64> {
        parse_iso8601(text).map(|t| t.duration_since(UNIX_EPOCH).unwrap().as_secs())
    }

    #[test]
    fn parses_listing_timestamps() {
        assert_eq!(secs("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(secs("2009-10-12T17:50:30.000Z"), Some(1_255_369_830));
        assert_eq!(secs("2009-10-12T17:50:30Z"), Some(1_255_369_830));
    }

    #[test]
    fn leap_days_and_century_rules_hold() {
        assert_eq!(secs("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert_eq!(secs("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert_eq!(secs("2100-03-01T00:00:00Z"), Some(4_107_542_400));
    }

    #[test]
    fn malformed_or_pre_epoch_text_is_none() {
        for text in [
            "",
            "2009-10-12T17:50:30",
            "2009-10-12 17:50:30Z",
            "x-y-zT00:00:00Z",
            "2009-10T00:00:00Z",
            "2009-10-12T17:50Z",
            "1969-12-31T23:59:59Z",
        ] {
            assert_eq!(secs(text), None, "{text:?}");
        }
    }
}
