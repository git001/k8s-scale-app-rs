use super::*;

fn at(time: &str) -> Timestamp {
    time.parse().unwrap()
}

fn tick(pattern: &str, zone: &str, now: &str) -> Timestamp {
    occurrence(pattern, zone, at(now)).unwrap()
}

#[test]
fn every_source_starts_with_the_job() {
    let now = at("2026-12-14T10:07:00Z");
    let key = |source| run_key("job", &source, now).unwrap();
    assert_eq!(key(Source::Explicit("x")), "job:x");
    assert_eq!(
        key(Source::Schedule {
            pattern: "0 * * * *",
            time_zone: "UTC"
        }),
        format!("job:tick-{}", at("2026-12-14T10:00:00Z").as_second())
    );
    assert_eq!(
        key(Source::Api { window_seconds: 30 }),
        format!("job:http-{}", now.as_second() / 30)
    );
}

#[test]
fn two_jobs_at_the_same_occurrence_have_different_keys() {
    let now = at("2026-12-14T10:07:00Z");
    let source = Source::Schedule {
        pattern: "0 * * * *",
        time_zone: "UTC",
    };
    assert_ne!(
        run_key("a", &source, now).unwrap(),
        run_key("b", &source, now).unwrap()
    );
}

#[test]
fn a_manual_run_gets_the_key_of_the_interval() {
    let quarter = |now| tick("*/15 * * * *", "UTC", now);
    assert_eq!(quarter("2026-12-14T10:15:00Z"), at("2026-12-14T10:15:00Z"));
    assert_eq!(quarter("2026-12-14T10:29:00Z"), at("2026-12-14T10:15:00Z"));
    // Monday, between the two morning runs, and on the weekend before.
    let irregular = |now| tick("0 6,7 * * 1-5", "UTC", now);
    assert_eq!(
        irregular("2026-12-14T06:40:00Z"),
        at("2026-12-14T06:00:00Z")
    );
    assert_eq!(
        irregular("2026-12-13T12:00:00Z"),
        at("2026-12-11T07:00:00Z")
    );
}

#[test]
fn an_early_start_belongs_to_the_coming_occurrence() {
    assert_eq!(
        tick("*/15 * * * *", "UTC", "2026-12-14T10:14:59.995Z"),
        at("2026-12-14T10:15:00Z")
    );
    assert_eq!(
        tick("*/15 * * * *", "UTC", "2026-12-14T10:14:29Z"),
        at("2026-12-14T10:00:00Z")
    );
}

#[test]
fn the_tolerance_is_at_most_half_the_interval() {
    // Every 20 seconds: 10 seconds of tolerance.
    let pattern = "*/20 * * * * *";
    assert_eq!(
        tick(pattern, "UTC", "2026-12-14T10:00:09Z"),
        at("2026-12-14T10:00:00Z")
    );
    assert_eq!(
        tick(pattern, "UTC", "2026-12-14T10:00:10Z"),
        at("2026-12-14T10:00:20Z")
    );
}

#[test]
fn the_night_the_clocks_go_back_has_one_occurrence() {
    // 02:30 exists twice, at 00:30 and 01:30 UTC. Both starts get one key.
    let night = |now| tick("30 2 * * *", "Europe/Vienna", now);
    let first = at("2026-10-25T00:30:00Z");
    assert_eq!(night("2026-10-25T00:30:01Z"), first);
    assert_eq!(night("2026-10-25T01:30:01Z"), first);
    assert_eq!(night("2026-10-26T01:30:01Z"), at("2026-10-26T01:30:00Z"));
}

#[test]
fn invalid_settings_are_named() {
    let now = at("2026-12-14T10:07:00Z");
    for (pattern, zone, expected) in [
        ("@every 5m", "UTC", "invalid schedule"),
        ("0 0 * * *", "Mars/Olympus", "unknown time zone"),
    ] {
        let error = occurrence(pattern, zone, now).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}
