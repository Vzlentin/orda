//! The day of the civil calendar in UTC of a time in epoch milliseconds, and its display forms: `YYYY-MM-DD`,
//! `13 Nov` and `13 Nov 13:12`.

use std::fmt;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A day of the civil calendar in UTC. It shows as `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: u64,
    /// From 1 for January to 12 for December.
    pub month: u64,
    pub day: u64,
}

impl Day {
    /// The day in UTC of the epoch milliseconds `at`.
    pub fn of(at: u64) -> Day {
        // The civil date of a count of days since 1970-01-01, in eras of 400 years that start on 1 March.
        let shifted = at / 86_400_000 + 719_468;
        let era = shifted / 146_097;
        let of_era = shifted % 146_097;
        let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let from_march = (5 * of_year + 2) / 153;
        let day = of_year - (153 * from_march + 2) / 5 + 1;
        let month = (from_march + 2) % 12 + 1;
        let year = era * 400 + year_of_era + u64::from(month <= 2);

        Day { year, month, day }
    }
}

impl fmt::Display for Day {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

/// `<day> <month>` in UTC of the epoch milliseconds `at`, such as `13 Nov`.
pub fn day(at: u64) -> String {
    let day = Day::of(at);

    format!("{} {}", day.day, MONTHS[(day.month - 1) as usize])
}

/// `<day> <month> <HH:MM>` in UTC of the epoch milliseconds `at`, such as `13 Nov 13:12`.
pub fn day_time(at: u64) -> String {
    let minutes = at / 60_000;

    format!("{} {:02}:{:02}", day(at), minutes / 60 % 24, minutes % 60)
}
