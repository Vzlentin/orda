use orda::day::{Day, day, day_time};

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
fn a_short_day_is_its_day_and_month_in_utc() {
    assert_eq!(day(1_735_689_599_999), "31 Dec");
    assert_eq!(day(951_782_400_000), "29 Feb");
}

#[test]
fn a_time_is_its_day_month_hour_and_minute_in_utc() {
    for (at, text) in [
        (0, "1 Jan 00:00"),
        (951_868_800_000, "1 Mar 00:00"),
        (1_704_067_140_000, "31 Dec 23:59"),
        (1_709_208_300_000, "29 Feb 12:05"),
        (1_794_575_549_013, "13 Nov 13:12"),
    ] {
        assert_eq!(day_time(at), text);
    }
}
