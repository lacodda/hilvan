//! The day's lesson, made as the day begins.
//!
//! A learner who walks every morning should find the lesson there, not ask
//! for it and wait while Piper says forty lines. So the stand makes the
//! day's recall lesson as the tutor's day begins (midnight UTC, the day the
//! schedule counts), and once more when the server starts, in case it was
//! down at midnight - while the learner keeps taking lessons. A week with no
//! lesson asked for, fetched or graded and the mornings stop: a lesson
//! nobody takes is the Pi's time and, with the paid voice, the month's
//! credits spent for nothing. Asking for one starts them again.
//!
//! Not a switch in the settings: whether the learner is taking lessons is
//! something the tutor can see.

use std::time::Duration as StdDuration;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use sqlx::SqlitePool;

use super::{DEFAULT_MINUTES, Kind, Lessons, Order, Origin, Purse, State, chosen_minutes, insert, offered};
use crate::voice::Voices;

/// Where the last time a lesson was taken is kept.
const TAKEN: &str = "lesson.taken_at";

/// How long the mornings go on after the last lesson taken.
pub const HABIT_DAYS: i64 = 7;

/// How long after midnight the day's lesson is made: past the turn of the
/// day, so the queue it is made of is the new day's.
const AFTER_MIDNIGHT: StdDuration = StdDuration::from_secs(5 * 60);

/// How long after the server starts it looks for the day's lesson: the
/// voices are containers of their own, and come up alongside it.
const AFTER_START: StdDuration = StdDuration::from_secs(60);

/// Records that a lesson was taken at `at` - asked for, fetched or graded -
/// unless one was taken later already.
///
/// # Errors
///
/// Fails when the database rejects the write.
pub async fn taken(pool: &SqlitePool, at: DateTime<Utc>) -> Result<()> {
    let at = at.to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT (key) DO UPDATE SET value = max(value, excluded.value)",
    )
    .bind(TAKEN)
    .bind(at)
    .execute(pool)
    .await
    .context("failed to record that a lesson was taken")?;
    Ok(())
}

/// When a lesson was last taken.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn last_taken(pool: &SqlitePool) -> Result<Option<DateTime<Utc>>> {
    let value: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(TAKEN)
        .fetch_optional(pool)
        .await
        .context("failed to read when a lesson was last taken")?;
    Ok(value
        .and_then(|value| DateTime::parse_from_rfc3339(&value).ok())
        .map(|at| at.with_timezone(&Utc)))
}

/// Whether the mornings are on: a lesson was taken within [`HABIT_DAYS`].
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn on(pool: &SqlitePool, now: DateTime<Utc>) -> Result<bool> {
    Ok(last_taken(pool).await?.is_some_and(|at| at > now - Duration::days(HABIT_DAYS)))
}

/// Whether today's lesson is still to be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Yes,
    /// The day has a lesson already - asked for, made ahead, or tried this
    /// morning and failed: one try a day, and the learner can ask again.
    HasOne,
    /// No lesson was taken for a week.
    Idle,
}

/// Whether the day's lesson is to be made at `now`.
///
/// # Errors
///
/// Fails when the database rejects a query.
pub async fn wanted(pool: &SqlitePool, now: DateTime<Utc>) -> Result<Wanted> {
    let has: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM lesson WHERE day = ?)")
        .bind(day_of(now.date_naive()))
        .fetch_one(pool)
        .await
        .context("failed to look for today's lesson")?;
    if has {
        return Ok(Wanted::HasOne);
    }
    Ok(if on(pool, now).await? { Wanted::Yes } else { Wanted::Idle })
}

fn day_of(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

/// When the next day's lesson is made, after `now`.
#[must_use]
pub fn next_morning(now: DateTime<Utc>) -> DateTime<Utc> {
    let midnight = now.date_naive().and_hms_opt(0, 0, 0).map_or(now, |naive| naive.and_utc());
    midnight + Duration::days(1) + Duration::from_std(AFTER_MIDNIGHT).unwrap_or_default()
}

impl Lessons {
    /// Makes the day's lesson at `now`, when it is wanted and the queue has
    /// something to say: a recall lesson of the length the learner likes.
    /// Waits while another lesson is being made. The answer is the lesson
    /// made, if one was; one that failed says why in its row.
    ///
    /// # Errors
    ///
    /// Fails when the database rejects a query.
    pub async fn morning(&self, pool: &SqlitePool, voices: &Voices, now: DateTime<Utc>) -> Result<Option<i64>> {
        let _guard = self.hold().await;
        if wanted(pool, now).await? != Wanted::Yes {
            return Ok(None);
        }
        let offered = offered(pool, now).await?;
        if offered.is_empty() {
            tracing::info!("nothing is waiting to be heard: no lesson this morning");
            return Ok(None);
        }
        let order = Order {
            kind: Kind::Recall,
            minutes: chosen_minutes(pool).await?.unwrap_or(DEFAULT_MINUTES),
            day: now.date_naive(),
            origin: Origin::Morning,
        };
        let id = insert(pool, &order, State::Building, now).await?;
        // A lesson that cannot be made says why in its row.
        let _ = self.run(pool, voices, id, order, Some(offered), &mut Purse::default(), now).await;
        Ok(Some(id))
    }

    /// Makes the day's lesson every morning, for as long as the server
    /// runs: shortly after it starts, then just after each midnight.
    pub fn keep_mornings(self, pool: SqlitePool, voices: Voices) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            tokio::time::sleep(AFTER_START).await;
            loop {
                let now = Utc::now();
                match self.morning(&pool, &voices, now).await {
                    Ok(Some(id)) => tracing::info!(lesson = id, "the day's lesson is made"),
                    Ok(None) => {}
                    Err(error) => tracing::warn!(error = format!("{error:#}"), "the day's lesson could not be looked for"),
                }
                let wait = (next_morning(now) - Utc::now()).to_std().unwrap_or(AFTER_MIDNIGHT);
                tokio::time::sleep(wait).await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(moment: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(moment).unwrap().with_timezone(&Utc)
    }

    async fn pool() -> SqlitePool {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        pool
    }

    #[test]
    fn the_next_morning_is_just_past_the_next_midnight() {
        assert_eq!(next_morning(at("2026-11-30T21:40:00Z")), at("2026-12-01T00:05:00Z"));
        assert_eq!(next_morning(at("2026-12-01T00:00:00Z")), at("2026-12-02T00:05:00Z"));
    }

    #[tokio::test]
    async fn the_mornings_go_on_for_a_week_after_a_lesson_is_taken() {
        let pool = pool().await;
        let now = at("2026-11-30T00:05:00Z");
        assert_eq!(wanted(&pool, now).await.unwrap(), Wanted::Idle, "never taken: nothing is made");

        taken(&pool, at("2026-11-25T08:00:00Z")).await.unwrap();
        assert_eq!(wanted(&pool, now).await.unwrap(), Wanted::Yes);
        // An older moment never moves the last one back.
        taken(&pool, at("2026-11-20T08:00:00Z")).await.unwrap();
        assert_eq!(last_taken(&pool).await.unwrap(), Some(at("2026-11-25T08:00:00Z")));

        assert_eq!(
            wanted(&pool, at("2026-12-02T07:59:00Z")).await.unwrap(),
            Wanted::Yes,
            "the last day of the week"
        );
        assert_eq!(
            wanted(&pool, at("2026-12-03T00:05:00Z")).await.unwrap(),
            Wanted::Idle,
            "a week on, the mornings wait"
        );
    }

    #[tokio::test]
    async fn a_day_with_a_lesson_is_not_given_another() {
        let pool = pool().await;
        taken(&pool, at("2026-11-29T08:00:00Z")).await.unwrap();
        sqlx::query(
            "INSERT INTO lesson (asked_at, day, kind, origin, minutes, state) VALUES ('2026-11-29T12:00:00Z', '2026-11-30', 'recall', 'ahead', 15, 'failed')",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(wanted(&pool, at("2026-11-30T00:05:00Z")).await.unwrap(), Wanted::HasOne);
        assert_eq!(wanted(&pool, at("2026-12-01T00:05:00Z")).await.unwrap(), Wanted::Yes);
    }
}
