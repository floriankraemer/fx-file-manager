//! The date format is process-wide, so it gets a test binary of its own.

use fx_app::{DateFormat, Language, format_time, format_time_seconds, i18n, set_date_format};
use std::time::UNIX_EPOCH;

#[test]
fn dates_follow_the_language_unless_iso_is_asked_for() {
    i18n::set_language(Language::De);
    let localized = [format_time(UNIX_EPOCH), format_time_seconds(UNIX_EPOCH)];
    set_date_format(DateFormat::Iso);
    let iso = [format_time(UNIX_EPOCH), format_time_seconds(UNIX_EPOCH)];
    assert_eq!(localized, ["01.01.1970 00:00", "01.01.1970 00:00:00"]);
    assert_eq!(iso, ["1970-01-01 00:00", "1970-01-01 00:00:00"]);
}
