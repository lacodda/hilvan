//! One week of study, told once: what was done, what came of it, where it
//! leaves the learner.
//!
//! A week is Monday to Sunday on UTC days, like the slips' ([`crate::drift`]).
//! Told as it stood when it ended, so a week read again a year later says
//! what it said: only what the packs call things, and which slips have been
//! mended since, are of today.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

use super::changes::{self, Changes};
use super::estimate;
use super::forecast::{self, Forecast};
use crate::breaks;
use crate::drift::{self, Slip};
use crate::history::History;
use crate::pack;
use crate::scheduling::Source;
use crate::study::parse_stamp;

/// The most one answer counts for. A card left open while the kettle boils
/// is timed too, and is not a quarter of an hour of study.
const MOST_OF_AN_ANSWER: i64 = 3 * 60 * 1000;

/// One day of the week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Day {
    pub on: NaiveDate,
    /// Answers the tutor asked for.
    pub answers: u32,
    /// How long they took and the lessons listened to lasted, in
    /// milliseconds.
    pub ms: i64,
    /// Whether the day was part of a break.
    pub away: bool,
}

/// A week of study.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Week {
    /// Its Monday.
    pub starts_on: NaiveDate,
    /// Its Sunday.
    pub ends_on: NaiveDate,
    /// Whether it is still going on: told up to now.
    pub so_far: bool,
    /// Monday to Sunday, the days still to come left out.
    pub days: Vec<Day>,
    /// Days with an answer.
    pub studied: usize,
    pub answers: u32,
    /// Time in all, in milliseconds, and how much of it was lessons.
    pub ms: i64,
    pub lessons_ms: i64,
    pub changes: Changes,
    /// What slipped, the earliest first.
    pub slips: Vec<Slip>,
    pub forecast: Option<Forecast>,
    /// The month that ended in this week, whole; `None` in the other weeks.
    pub month: Option<Changes>,
}

/// A day of the week told when none is named: the last whole one's Monday.
/// The note is read on a Monday, about the week behind it.
#[must_use]
pub fn last(now: DateTime<Utc>) -> NaiveDate {
    (drift::start_of_week(now) - Duration::weeks(1)).date_naive()
}

/// The week `day` is in, as it stood when it ended - or now, for the week
/// going on. `None` for one that has not begun.
///
/// # Errors
///
/// Fails when the database rejects a query or holds what the product did not
/// write.
pub async fn of(pool: &SqlitePool, day: NaiveDate, now: DateTime<Utc>) -> Result<Option<Week>> {
    let Some(monday) = day.and_hms_opt(12, 0, 0).map(|noon| drift::start_of_week(noon.and_utc())) else {
        return Ok(None);
    };
    if monday > now {
        return Ok(None);
    }
    let next = monday + Duration::weeks(1);
    let so_far = next > now;
    // The last moment of the week: a slip or an answer at the next
    // midnight is the next week's.
    let end = if so_far { now } else { next - Duration::milliseconds(1) };

    let history = History::read(pool).await?;
    let language = pack::language_being_learnt(pool).await?;
    let taken = breaks::of(&breaks::all(pool).await?);
    let (days, lessons_ms) = days(&history, &lessons(pool).await?, monday, end, |at| taken.iter().any(|taken| taken.holds(at)));
    let estimate = estimate::at(pool, &history, language.as_deref(), end).await?;
    let month = match month_ended(monday, end) {
        Some((from, to)) => Some(changes::between(pool, from, to).await?),
        None => None,
    };
    Ok(Some(Week {
        starts_on: monday.date_naive(),
        ends_on: monday.date_naive() + Duration::days(6),
        so_far,
        studied: days.iter().filter(|day| day.answers > 0).count(),
        answers: days.iter().map(|day| day.answers).sum(),
        ms: days.iter().map(|day| day.ms).sum(),
        lessons_ms,
        days,
        changes: changes::between(pool, monday - Duration::milliseconds(1), end).await?,
        slips: drift::between(pool, monday, end).await?,
        forecast: forecast::of(&history, &taken, estimate.words.guesses, end),
        month,
    }))
}

/// The lessons listened to: when the first answer heard in each arrived, and
/// how long it lasts.
async fn lessons(pool: &SqlitePool) -> Result<Vec<(DateTime<Utc>, i64)>> {
    sqlx::query_as::<_, (String, i64)>("SELECT graded_at, length_ms FROM lesson WHERE graded_at IS NOT NULL AND length_ms IS NOT NULL")
        .fetch_all(pool)
        .await
        .context("failed to read the lessons listened to")?
        .into_iter()
        .map(|(at, length)| Ok((parse_stamp(&at)?, length)))
        .collect()
}

/// The days from `monday` to `end`, and how long the lessons in them lasted.
fn days(
    history: &History,
    lessons: &[(DateTime<Utc>, i64)],
    monday: DateTime<Utc>,
    end: DateTime<Utc>,
    away: impl Fn(DateTime<Utc>) -> bool,
) -> (Vec<Day>, i64) {
    let mut days: BTreeMap<NaiveDate, Day> = monday
        .date_naive()
        .iter_days()
        .take_while(|day| *day <= end.date_naive())
        .map(|on| {
            let noon = on.and_hms_opt(12, 0, 0).map(|noon| noon.and_utc());
            let day = Day {
                on,
                answers: 0,
                ms: 0,
                away: noon.is_some_and(&away),
            };
            (on, day)
        })
        .collect();
    let within = |at: DateTime<Utc>| at >= monday && at <= end;
    for answer in history.cards.iter().flat_map(|card| &card.answers) {
        if answer.source != Source::Asked || !within(answer.at) {
            continue;
        }
        if let Some(day) = days.get_mut(&answer.at.date_naive()) {
            day.answers += 1;
            day.ms += answer.duration_ms.unwrap_or(0).clamp(0, MOST_OF_AN_ANSWER);
        }
    }
    let mut in_lessons = 0;
    for (at, length) in lessons.iter().filter(|(at, _)| within(*at)) {
        if let Some(day) = days.get_mut(&at.date_naive()) {
            day.ms += length;
            in_lessons += length;
        }
    }
    (days.into_values().collect(), in_lessons)
}

/// The month that ended between a Monday and the end of its week: from the
/// moment before it to its last.
fn month_ended(monday: DateTime<Utc>, end: DateTime<Utc>) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let first = monday
        .date_naive()
        .iter_days()
        .skip(1)
        .take(7)
        .find(|day| day.day() == 1)?
        .and_hms_opt(0, 0, 0)?
        .and_utc();
    let last = first - Duration::milliseconds(1);
    if last > end {
        return None;
    }
    let began = last.date_naive().with_day(1)?.and_hms_opt(0, 0, 0)?.and_utc();
    Some((began - Duration::milliseconds(1), last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Answered, Past};
    use crate::scheduling::{Kind, Rating};

    fn on(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn a_day_adds_up_its_answers_and_its_lessons() {
        let monday = on("2026-12-21T00:00:00Z");
        let answer = |at: &str, source, duration_ms| Answered {
            at: on(at),
            rating: Rating::Good,
            source,
            duration_ms,
        };
        let history = History {
            cards: vec![Past {
                kind: Kind::Word,
                subject: "en:house".to_string(),
                answers: vec![
                    answer("2026-12-20T23:59:59Z", Source::Asked, Some(5000)),
                    answer("2026-12-21T07:00:00Z", Source::Declared, None),
                    answer("2026-12-21T07:00:05Z", Source::Asked, Some(5000)),
                    // The phone put down for an hour, and an answer in a
                    // lesson, not timed.
                    answer("2026-12-23T07:00:00Z", Source::Asked, Some(3_600_000)),
                    answer("2026-12-23T08:00:00Z", Source::Asked, None),
                    answer("2026-12-24T09:00:00Z", Source::Asked, Some(4000)),
                ],
            }],
        };
        let lessons = [(on("2026-12-23T08:10:00Z"), 900_000), (on("2026-12-20T08:10:00Z"), 900_000)];
        let friday = on("2026-12-25T00:00:00Z");
        let (days, in_lessons) = days(&history, &lessons, monday, on("2026-12-25T10:00:00Z"), |at| at > friday);
        let told: Vec<(u32, i64, bool)> = days.iter().map(|day| (day.answers, day.ms, day.away)).collect();
        assert_eq!(
            told,
            [(1, 5000, false), (0, 0, false), (2, 180_000 + 900_000, false), (1, 4000, false), (0, 0, true)],
            "no Saturday and no Sunday yet"
        );
        assert_eq!(in_lessons, 900_000);
    }

    #[test]
    fn a_month_is_told_in_the_week_it_ends_in_and_no_other() {
        let end = |monday: &str| {
            let monday = on(monday);
            month_ended(monday, monday + Duration::weeks(1) - Duration::milliseconds(1)).map(|(from, to)| (from.to_rfc3339(), to.date_naive().to_string()))
        };
        assert_eq!(end("2026-12-21T00:00:00Z"), None);
        let december = end("2026-12-28T00:00:00Z").unwrap();
        assert_eq!(december, ("2026-11-30T23:59:59.999+00:00".to_string(), "2026-12-31".to_string()));
        assert_eq!(end("2027-01-04T00:00:00Z"), None);
        // A month that ends on the Sunday itself, and one that starts on a
        // Monday: February's end is the week before.
        assert_eq!(end("2027-02-22T00:00:00Z").unwrap().1, "2027-02-28");
        assert_eq!(end("2027-03-01T00:00:00Z"), None);
        // Wednesday the 30th: the month is not over yet.
        assert_eq!(month_ended(on("2026-12-28T00:00:00Z"), on("2026-12-30T12:00:00Z")), None);
    }
}
