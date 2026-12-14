//! The run key `<job>:<occurrence>`, which identifies one execution.

use anyhow::{Context, Result, anyhow};
use croner::Cron;
use croner::parser::{CronParser, Seconds, Year};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

/// A scheduler may fire a moment before the occurrence. Without a tolerance,
/// that run would get the key of the previous occurrence and be skipped.
const TOLERANCE: SignedDuration = SignedDuration::from_secs(30);

/// Where the occurrence comes from.
pub enum Source<'a> {
    Explicit(&'a str),
    Schedule {
        pattern: &'a str,
        time_zone: &'a str,
    },
    Api {
        window_seconds: i64,
    },
}

impl Source<'_> {
    pub fn as_str(&self) -> &'static str {
        match self {
            Source::Explicit(_) => "run-key",
            Source::Schedule { .. } => "schedule",
            Source::Api { .. } => "api",
        }
    }
}

pub fn run_key(job: &str, source: &Source<'_>, now: Timestamp) -> Result<String> {
    Ok(match source {
        Source::Explicit(value) => format!("{job}:{value}"),
        Source::Schedule { pattern, time_zone } => {
            let occurrence = occurrence(pattern, time_zone, now)?;
            format!("{job}:tick-{}", occurrence.as_second())
        }
        Source::Api { window_seconds } => {
            format!("{job}:http-{}", now.as_second().div_euclid(*window_seconds))
        }
    })
}

/// The last occurrence of the schedule at or before `now` plus the tolerance.
/// The tolerance is at most half the interval around `now`.
fn occurrence(pattern: &str, time_zone: &str, now: Timestamp) -> Result<Timestamp> {
    // The same settings as in vigild.
    let cron: Cron = CronParser::builder()
        .seconds(Seconds::Optional)
        .year(Year::Disallowed)
        .build()
        .parse(pattern)
        .map_err(|error| anyhow!("invalid schedule {pattern:?}: {error}"))?;
    let zone = TimeZone::get(time_zone).with_context(|| {
        format!("unknown time zone {time_zone:?} (is the time zone database installed?)")
    })?;

    let now_there = now.to_zoned(zone);
    let previous = cron
        .find_previous_occurrence(&now_there, true)
        .ok()
        .map(|time| time.timestamp());
    let next = cron
        .find_next_occurrence(&now_there, false)
        .ok()
        .map(|time| time.timestamp());
    match (previous, next) {
        (Some(previous), Some(next)) => {
            let tolerance = TOLERANCE.min(next.duration_since(previous) / 2);
            Ok(if next.duration_since(now) <= tolerance {
                next
            } else {
                previous
            })
        }
        (Some(previous), None) => Ok(previous),
        (None, _) => Err(anyhow!("the schedule {pattern:?} has no past occurrence")),
    }
}

#[cfg(test)]
mod tests;
