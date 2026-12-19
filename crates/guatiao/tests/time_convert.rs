// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `Timestamp` to and from `DateTime` and `Date`, read as UTC.

use guatiao::{Date, DateTime, Span, Timestamp};

fn ts(seconds: i64, nanoseconds: u32) -> Timestamp {
    Timestamp::from_unix(seconds, nanoseconds).expect("in range")
}

#[test]
fn the_epoch_is_1970_01_01_midnight() {
    let epoch = ts(0, 0);
    assert_eq!(epoch.to_utc().to_string(), "1970-01-01T00:00:00");
    assert_eq!(epoch.date_utc().to_string(), "1970-01-01");
    assert_eq!(epoch.to_utc().to_timestamp(), epoch);
    assert_eq!(epoch.date_utc().to_timestamp(), epoch);
}

#[test]
fn one_nanosecond_before_the_epoch_is_the_last_instant_of_1969() {
    let t = ts(-1, 999_999_999);
    assert_eq!(t.to_utc().to_string(), "1969-12-31T23:59:59.999999999");
    assert_eq!(t.date_utc().to_string(), "1969-12-31");
    assert_eq!(DateTime::from(t).to_timestamp(), t);
    assert_eq!(
        t.date_utc().to_timestamp(),
        ts(-86_400, 0),
        "midnight starting that date"
    );
}

#[test]
fn the_writable_edges_round_trip() {
    let first = ts(-62_167_219_200, 0);
    assert_eq!(first.to_utc().to_string(), "0000-01-01T00:00:00");
    assert_eq!(first.to_utc().to_timestamp(), first);
    assert_eq!(first.date_utc().to_timestamp(), first);

    let last = ts(253_402_300_799, 999_999_999);
    assert_eq!(last.to_utc().to_string(), "9999-12-31T23:59:59.999999999");
    assert_eq!(Timestamp::from(last.to_utc()), last);
    assert_eq!(
        last.date_utc().to_timestamp(),
        ts(253_402_214_400, 0),
        "midnight of 9999-12-31"
    );
}

#[test]
fn a_leap_day_exists_and_a_century_year_is_not_leap() {
    let leap: Date = "2024-02-29".parse().unwrap();
    assert_eq!(leap.to_timestamp().to_string(), "2024-02-29T00:00:00Z");
    assert_eq!(
        ts(leap.to_timestamp().seconds() + 86_399, 0).date_utc(),
        leap
    );

    // 1900 is a century year not divisible by 400: March 1 follows Feb 28.
    let march: Date = "1900-03-01".parse().unwrap();
    let day_before = ts(march.to_timestamp().seconds() - 1, 0);
    assert_eq!(day_before.date_utc().to_string(), "1900-02-28");
    assert_eq!(day_before.to_utc().to_string(), "1900-02-28T23:59:59");

    // 2000 is divisible by 400: it has a Feb 29.
    let m2000: Date = "2000-03-01".parse().unwrap();
    let before = ts(m2000.to_timestamp().seconds() - 1, 0);
    assert_eq!(before.date_utc().to_string(), "2000-02-29");
}

#[test]
fn a_date_that_does_not_exist_is_refused_at_construction() {
    assert!(Date::try_new(2026, 2, 31).is_err());
    assert!(Date::try_new(2026, 2, 29).is_err());
    assert!(Date::try_new(1900, 2, 29).is_err());
    assert!(Date::try_new(2024, 2, 29).is_ok());
    assert!(Date::try_new(2026, 4, 31).is_err());
}

#[test]
fn a_day_added_through_a_span_matches_the_timestamp() {
    let at: DateTime = "2026-12-31T23:59:59.5".parse().unwrap();
    let next = at.checked_add("PT1S".parse::<Span>().unwrap()).unwrap();
    let a = at.to_timestamp();
    let b = next.to_timestamp();
    assert_eq!(b.seconds() - a.seconds(), 1);
    assert_eq!(a.nanoseconds(), b.nanoseconds());
}

/// A deterministic spread of instants over every writable year and every
/// fraction of a second, from a linear congruential generator.
#[test]
fn a_few_thousand_instants_round_trip_both_ways() {
    const FIRST: i64 = -62_167_219_200;
    const SPAN: u64 = 253_402_300_800 + 62_167_219_200;
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        state >> 11
    };
    for _ in 0..4000 {
        let seconds = FIRST + (next() % SPAN) as i64;
        let nanos = (next() % 1_000_000_000) as u32;
        let t = ts(seconds, nanos);
        let at = t.to_utc();
        assert_eq!(at.to_timestamp(), t, "{t:?}");
        assert_eq!(Timestamp::from(at), t);
        assert_eq!(DateTime::from(t), at);
        assert_eq!(t.date_utc(), at.date());
        assert_eq!(
            at.date().to_timestamp().seconds(),
            seconds - seconds.rem_euclid(86_400)
        );
        // Text agrees with the DateTime's, whatever the conversions did.
        assert_eq!(t.to_string(), format!("{at}Z"));
    }
}
