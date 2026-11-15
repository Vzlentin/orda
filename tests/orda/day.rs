use orda::day::{Day, Zone, age, day, day_time, started, when};

const UTC: Zone = Zone::Fixed(0);

/// India, 5 hours 30 minutes east of UTC.
const INDIA: Zone = Zone::Fixed(19_800);

#[test]
fn a_day_is_the_civil_date_in_utc() {
    let days = [
        1_735_689_599_999,
        1_735_689_600_000,
        951_782_400_000,
        1_794_571_200_000,
    ]
    .map(|at| Day::of(at).to_string());

    assert_eq!(
        days,
        ["2024-12-31", "2025-01-01", "2000-02-29", "2026-11-13"]
    );
}

#[test]
fn the_start_of_a_day_is_its_first_millisecond_in_utc() {
    for (day, at) in [
        ((1970, 1, 1), 0),
        ((2000, 2, 29), 951_782_400_000),
        ((2000, 3, 1), 951_868_800_000),
        ((2025, 1, 1), 1_735_689_600_000),
        ((2026, 11, 13), 1_794_528_000_000),
    ] {
        let (year, month, day) = day;
        let day = Day { year, month, day };

        assert_eq!(day.start(), at, "{day}");
        assert_eq!(Day::of(at), day);
    }
}

#[test]
fn a_short_day_is_its_day_and_month_in_the_time_zone() {
    assert_eq!(day(1_735_689_599_999, UTC), "31 Dec");
    assert_eq!(day(951_782_400_000, UTC), "29 Feb");
    assert_eq!(day(1_735_689_599_999, INDIA), "1 Jan");
    assert_eq!(day(1_735_689_600_000, Zone::Fixed(-3600)), "31 Dec");
}

#[test]
fn a_time_is_its_day_month_hour_and_minute_in_the_time_zone() {
    for (at, text) in [
        (0, "1 Jan 00:00"),
        (951_868_800_000, "1 Mar 00:00"),
        (1_704_067_140_000, "31 Dec 23:59"),
        (1_709_208_300_000, "29 Feb 12:05"),
        (1_794_575_549_013, "13 Nov 13:12"),
    ] {
        assert_eq!(day_time(at, UTC), text);
    }

    assert_eq!(day_time(1_794_575_549_013, INDIA), "13 Nov 18:42");
    assert_eq!(day_time(1_704_067_140_000, INDIA), "1 Jan 05:29");
}

#[test]
fn when_is_the_date_and_time_of_the_run_id() {
    assert_eq!(
        when("20261109T074611-83f4987b", UTC).as_deref(),
        Some("11-09 07:46")
    );
    assert_eq!(when("20261109T0746", UTC).as_deref(), Some("11-09 07:46"));

    for id in [
        "",
        "2026110",
        "20261109T074",
        "20261109-074611-83f4987b",
        "2026a109T074611-83f4987b",
        "20261109T07a611-83f4987b",
        "2026110éT074611",
        "20261109T07é611",
    ] {
        assert_eq!(when(id, UTC), None, "{id}");
    }
}

#[test]
fn when_shows_the_utc_run_id_in_the_time_zone() {
    let india = Zone::Fixed(19_800);

    assert_eq!(
        when("20261109T074611-83f4987b", india).as_deref(),
        Some("11-09 13:16")
    );
    assert_eq!(
        when("20261109T200000-83f4987b", india).as_deref(),
        Some("11-10 01:30")
    );
    assert_eq!(
        when("20261231T200000", india).as_deref(),
        Some("01-01 01:30")
    );
    assert_eq!(
        when("20260301T020000", Zone::Fixed(-18_000)).as_deref(),
        Some("02-28 21:00")
    );
}

#[test]
fn an_age_is_rounded_down_in_seconds_minutes_hours_or_days() {
    let now = 1_794_577_360_000;
    let ages = [
        0,
        999,
        59_999,
        60_000,
        3_599_999,
        3_600_000,
        86_399_999,
        86_400_000,
        1_000_000_000,
    ]
    .map(|ago| age(now - ago, now));

    assert_eq!(
        ages,
        ["0s", "0s", "59s", "1m", "59m", "1h", "23h", "1d", "11d"]
    );
    assert_eq!(age(now + 5_000, now), "0s");
}

#[test]
fn a_run_started_at_the_second_of_its_run_id() {
    assert_eq!(started("20261113T134240-83f4987b"), Some(1_794_577_360_000));
    assert_eq!(started("20261113T1342"), Some(1_794_577_320_000));
    assert_eq!(started("20261113T13a2"), None);
}
