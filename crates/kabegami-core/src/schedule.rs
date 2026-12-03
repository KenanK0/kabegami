//! When the next download run is due: daily during the first week, then every 3 days, so a new
//! install fills up quickly and then settles down.

use chrono::{DateTime, Duration, Utc};

pub const FIRST_WEEK: Duration = Duration::days(7);
pub const EARLY_INTERVAL: Duration = Duration::days(1);
pub const SETTLED_INTERVAL: Duration = Duration::days(3);

/// The next due time. Never fetched: due at once.
pub fn next_fetch(installed_at: DateTime<Utc>, last_fetch: Option<DateTime<Utc>>) -> DateTime<Utc> {
    let Some(last) = last_fetch else {
        return installed_at;
    };
    let interval = if last - installed_at < FIRST_WEEK {
        EARLY_INTERVAL
    } else {
        SETTLED_INTERVAL
    };
    last + interval
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: i64) -> DateTime<Utc> {
        DateTime::<Utc>::from_timestamp(1_767_225_600, 0).unwrap() + Duration::days(day)
    }

    #[test]
    fn daily_for_a_week_then_every_three_days() {
        assert_eq!(next_fetch(at(0), None), at(0));
        assert_eq!(next_fetch(at(0), Some(at(2))), at(3));
        assert_eq!(next_fetch(at(0), Some(at(6))), at(7));
        assert_eq!(next_fetch(at(0), Some(at(7))), at(10));
    }
}
