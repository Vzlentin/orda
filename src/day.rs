//! The day of the civil calendar in UTC of a time in epoch milliseconds, the time zone that shows a time, and the
//! display forms: `YYYY-MM-DD` in UTC, and `13 Nov`, `13 Nov 13:12`, `13 Nov 2026 13:12` and `11-09 07:46` in the time
//! zone, with the parse of `13 Nov 2026 13:12`, and the stamp `2026-11-13-134240` of a file name. Also the clock that
//! gives the time now, and the age of a time, such as `2m`.

use std::fmt;
use std::mem::MaybeUninit;
use std::time::{SystemTime, UNIX_EPOCH};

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

    /// The epoch milliseconds of the start of this day in UTC, or none for a day before 1970 or that its month does
    /// not have.
    fn start(self) -> Option<u64> {
        if !(1..=12).contains(&self.month) || self.day == 0 || self.year < 1970 {
            return None;
        }
        // The count of days since 1970-01-01 of a civil date, in eras of 400 years that start on 1 March.
        let year = self.year - u64::from(self.month <= 2);
        let era = year / 400;
        let year_of_era = year % 400;
        let of_year = (153 * ((self.month + 9) % 12) + 2) / 5 + self.day - 1;
        let of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;
        let at = (era * 146_097 + of_era).checked_sub(719_468)? * 86_400_000;

        (Day::of(at) == self).then_some(at)
    }
}

/// The time zone that shows a time: the local time zone of the system, or a fixed offset in seconds east of UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Local,
    Fixed(i64),
}

impl Zone {
    /// The offset in seconds east of UTC at the epoch milliseconds `at`. The local time zone gives the offset of that
    /// time, with daylight saving time, or 0 when the system does not know it.
    pub fn offset(self, at: u64) -> i64 {
        match self {
            Zone::Fixed(offset) => offset,
            Zone::Local => {
                let seconds = libc::time_t::try_from(at / 1000).unwrap_or(libc::time_t::MAX);
                let mut tm = MaybeUninit::<libc::tm>::zeroed();
                // SAFETY: `seconds` and `tm` are valid for the call, and `localtime_r` writes only to `tm`. A `tm` of
                // zeros is a valid `tm`, and `localtime_r` fills it when it does not return null.
                let offset = unsafe {
                    let local = libc::localtime_r(&seconds, tm.as_mut_ptr());
                    (!local.is_null()).then(|| tm.assume_init().tm_gmtoff)
                };

                offset.unwrap_or(0)
            }
        }
    }

    /// The epoch milliseconds whose time in UTC is the time in this zone of the epoch milliseconds `at`.
    pub fn shift(self, at: u64) -> u64 {
        at.saturating_add_signed(self.offset(at) * 1000)
    }
}

/// The clock that gives the time now: the clock of the system, or a fixed time in epoch milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    System,
    Fixed(u64),
}

impl Clock {
    /// The time now in epoch milliseconds. A system clock before 1970 gives 0.
    pub fn now(self) -> u64 {
        match self {
            Clock::Fixed(at) => at,
            Clock::System => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| {
                    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
                }),
        }
    }
}

/// The age at the epoch milliseconds `now` of the epoch milliseconds `at`, rounded down: `<n>s` below a minute, `<n>m`
/// below an hour, `<n>h` below a day, else `<n>d`. A time after `now` gives `0s`.
pub fn age(at: u64, now: u64) -> String {
    let seconds = now.saturating_sub(at) / 1000;

    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        3600..86_400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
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

/// The day and the minutes since its start in `zone` of the epoch milliseconds `at`.
fn local(at: u64, zone: Zone) -> (Day, u64) {
    let shifted = zone.shift(at);

    (Day::of(shifted), shifted / 60_000 % 1440)
}

/// `<day> <month>` of `day`, such as `13 Nov`.
fn day_month(day: Day) -> String {
    format!("{} {}", day.day, MONTHS[(day.month - 1) as usize])
}

/// `<day> <month>` in `zone` of the epoch milliseconds `at`, such as `13 Nov`.
pub fn day(at: u64, zone: Zone) -> String {
    day_month(local(at, zone).0)
}

/// `<day> <month> <HH:MM>` in `zone` of the epoch milliseconds `at`, such as `13 Nov 13:12`.
pub fn day_time(at: u64, zone: Zone) -> String {
    let (day, minutes) = local(at, zone);

    format!("{} {:02}:{:02}", day_month(day), minutes / 60, minutes % 60)
}

/// `<day> <month> <year> <HH:MM>` in `zone` of the epoch milliseconds `at`, such as `13 Nov 2026 13:12`.
pub fn day_year_time(at: u64, zone: Zone) -> String {
    let (day, minutes) = local(at, zone);

    format!(
        "{} {} {:02}:{:02}",
        day_month(day),
        day.year,
        minutes / 60,
        minutes % 60
    )
}

/// The epoch milliseconds of `text` in `zone`, as `day_year_time` writes it, such as `13 Nov 2026 13:12`, or none when
/// `text` is not such a time.
pub fn parse_day_year_time(text: &str, zone: Zone) -> Option<u64> {
    let [day, month, year, time] = text.split_whitespace().collect::<Vec<_>>()[..] else {
        return None;
    };
    let (hours, minutes) = time.split_once(':')?;
    let (hours, minutes) = (hours.parse::<u64>().ok()?, minutes.parse::<u64>().ok()?);
    if hours > 23 || minutes > 59 {
        return None;
    }
    let month = MONTHS.iter().position(|name| *name == month)? as u64 + 1;
    let day = Day {
        year: year.parse().ok()?,
        month,
        day: day.parse().ok()?,
    };
    let local = day.start()? + (hours * 60 + minutes) * 60_000;
    // The offset of the zone at the time in UTC, which the offset at the local time first finds.
    let guess = local.checked_add_signed(-zone.offset(local) * 1000)?;

    local.checked_add_signed(-zone.offset(guess) * 1000)
}

/// `<MM>-<DD> <HH:MM>` in `zone` of the epoch milliseconds `at`, such as `11-09 07:46`.
pub fn month_day_time(at: u64, zone: Zone) -> String {
    let (day, minutes) = local(at, zone);

    format!(
        "{:02}-{:02} {:02}:{:02}",
        day.month,
        day.day,
        minutes / 60,
        minutes % 60
    )
}

/// `<YYYY>-<MM>-<DD>-<HHMMSS>` in `zone` of the epoch milliseconds `at`, such as `2026-11-13-134240`: the name of a
/// file that the time names.
pub fn stamp(at: u64, zone: Zone) -> String {
    let shifted = zone.shift(at);
    let seconds = shifted / 1000 % 86_400;

    format!(
        "{}-{:02}{:02}{:02}",
        Day::of(shifted),
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}
