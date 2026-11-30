//! A week of lessons made ahead, for days away from the stand.
//!
//! A lesson made today for Thursday has to be Thursday's: what will be due
//! then, and not what today's lesson already asked. That depends on how
//! every lesson before it goes, which nobody knows yet; the honest guess is
//! that each goes well. So the week is foreseen on a copy of the learner's
//! record - every table but the sounds - where each day's lesson is chosen
//! from the queue as it would stand that day, and each phrase it asks is
//! then answered *held*, through the same code a real answer takes. The
//! queue, the room for new material and the scheduler are the real ones;
//! the copy is thrown away, and only the lessons are kept.
//!
//! What really happens on the road comes back as it always does: the
//! phrases that slipped are answered so when the phone is in reach again,
//! and the next lesson made at home is made from the truth.

use std::collections::HashMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{AssertSqlSafe, Connection, SqlitePool};

use super::{AskError, Kind, Lesson, Lessons, Offered, Order, Origin, Purse, State, choose, choose_minutes, insert, list, morning, offered};
use crate::scheduling::Rating;
use crate::study::{self, AnswerError, CardRef, Heard, Sent};
use crate::voice::Voices;

/// How many days a week ahead is: today and the six after it.
pub const DAYS: i64 = 7;

/// The tables a foreseen week does without: the sounds, which are large and
/// asked of the stand's own cache, and what has nothing to do with the
/// queue.
const LEFT_BEHIND: [&str; 4] = ["_sqlx_migrations", "audio", "lesson", "session"];

impl Lessons {
    /// Asks for the lessons of the week ahead that are not made yet - today
    /// and the six days after it, each a recall lesson of `minutes` - and
    /// keeps the length as the one the learner likes. They are made in the
    /// background, one after another; the answer is their ids. While lessons
    /// are being made, the answer is the one in the making.
    ///
    /// # Errors
    ///
    /// [`AskError::Length`] for a length not offered, `Internal` when the
    /// database rejects a write.
    pub async fn ask_week(&self, pool: &SqlitePool, voices: &Voices, minutes: u32, now: DateTime<Utc>) -> Result<Vec<i64>, AskError> {
        if !super::LENGTHS.contains(&minutes) {
            return Err(AskError::Length(minutes));
        }
        choose_minutes(pool, Some(minutes)).await?;
        morning::taken(pool, now).await?;
        let Ok(guard) = self.busy.clone().try_lock_owned() else {
            return Ok(super::in_making(pool).await?.into_iter().collect());
        };
        let rows = self.waiting_rows(pool, minutes, now).await?;
        let ids = rows.iter().map(|(id, _)| *id).collect();
        let (lessons, pool, voices) = (self.clone(), pool.clone(), voices.clone());
        tokio::spawn(async move {
            let _guard = guard;
            lessons.week(&pool, &voices, rows, minutes, now).await;
        });
        Ok(ids)
    }

    /// Makes the week ahead where the caller waits for it: what the tests
    /// do. The answer is the lessons it wrote down; those with nothing to
    /// say on their day are gone again.
    ///
    /// # Errors
    ///
    /// Fails when the database rejects a write.
    pub async fn make_week_now(&self, pool: &SqlitePool, voices: &Voices, minutes: u32, now: DateTime<Utc>) -> Result<Vec<i64>> {
        anyhow::ensure!(super::LENGTHS.contains(&minutes), "a lesson is 15, 25 or 40 minutes, not {minutes}");
        let _guard = self.hold().await;
        let rows = self.waiting_rows(pool, minutes, now).await?;
        let ids = rows.iter().map(|(id, _)| *id).collect();
        self.week(pool, voices, rows, minutes, now).await;
        Ok(ids)
    }

    /// Writes down a lesson waiting to be made for every day of the week
    /// that has none.
    async fn waiting_rows(&self, pool: &SqlitePool, minutes: u32, now: DateTime<Utc>) -> Result<Vec<(i64, NaiveDate)>> {
        let today = now.date_naive();
        let covered = covered(pool, today).await?;
        let mut rows = Vec::new();
        for day in (0..DAYS).map(|offset| today + Duration::days(offset)) {
            if covered.contains_key(&day) {
                continue;
            }
            let order = Order {
                kind: Kind::Recall,
                minutes,
                day,
                origin: Origin::Ahead,
            };
            rows.push((insert(pool, &order, State::Waiting, now).await?, day));
        }
        Ok(rows)
    }

    /// Foresees the week, then makes each lesson written down in turn. A day
    /// with nothing to hear loses its row; a lesson that cannot be made says
    /// why in its own, and the next one is made all the same.
    async fn week(&self, pool: &SqlitePool, voices: &Voices, rows: Vec<(i64, NaiveDate)>, minutes: u32, now: DateTime<Utc>) {
        let days: Vec<NaiveDate> = rows.iter().map(|(_, day)| *day).collect();
        let mut foreseen = match foresee(pool, voices, minutes, now, &days).await {
            Ok(foreseen) => foreseen,
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "the week ahead could not be foreseen");
                for (id, _) in &rows {
                    let _ = sqlx::query("UPDATE lesson SET state = 'failed', error = ? WHERE id = ?")
                        .bind(format!("The week ahead could not be foreseen: {error:#}"))
                        .bind(id)
                        .execute(pool)
                        .await;
                }
                return;
            }
        };
        let mut purse = Purse::default();
        for (id, day) in rows {
            let Some(picked) = foreseen.remove(&day) else {
                let _ = sqlx::query("DELETE FROM lesson WHERE id = ? AND state = 'waiting'")
                    .bind(id)
                    .execute(pool)
                    .await;
                continue;
            };
            let order = Order {
                kind: Kind::Recall,
                minutes,
                day,
                origin: Origin::Ahead,
            };
            let _ = self.run(pool, voices, id, order, Some(picked), &mut purse, now).await;
        }
    }
}

/// The lessons that cover each day from `today` on: made, being made, or
/// waiting to be. A day whose only lesson failed is not covered.
async fn covered(pool: &SqlitePool, today: NaiveDate) -> Result<HashMap<NaiveDate, Vec<Lesson>>> {
    let mut covered: HashMap<NaiveDate, Vec<Lesson>> = HashMap::new();
    for lesson in list(pool).await? {
        if lesson.day >= today && lesson.state != State::Failed {
            covered.entry(lesson.day).or_default().push(lesson);
        }
    }
    Ok(covered)
}

/// Chooses the phrases of a recall lesson for each of `days`, on a copy of
/// the record where every lesson of the week before it - those already made
/// and those chosen here - went well.
///
/// # Errors
///
/// Fails when the copy cannot be made, or a database rejects a query.
pub async fn foresee(pool: &SqlitePool, voices: &Voices, minutes: u32, now: DateTime<Utc>, days: &[NaiveDate]) -> Result<HashMap<NaiveDate, Vec<Offered>>> {
    let (copy, dir) = copy(pool).await?;
    let made = covered(pool, now.date_naive()).await?;
    let mut foreseen = HashMap::new();
    let mut answers = 0;
    for offset in 0..DAYS {
        let day = now.date_naive() + Duration::days(offset);
        let at = now + Duration::days(offset);
        if days.contains(&day) {
            let offered = offered(&copy, at).await?;
            let Ok(chosen) = choose(pool, voices, &offered, Kind::Recall, minutes).await else {
                continue;
            };
            let picked: Vec<Offered> = chosen.plan.items.iter().map(|item| offered[*item].clone()).collect();
            hold(&copy, picked.iter().map(|offer| &offer.card), at, &mut answers).await?;
            foreseen.insert(day, picked);
        } else if let Some(lessons) = made.get(&day) {
            // A day that has its lesson: what it asks is taken as held too,
            // unless it was graded and the answers are in the record already.
            for lesson in lessons.iter().filter(|lesson| lesson.kind == Kind::Recall && lesson.graded_at.is_none()) {
                hold(&copy, lesson.phrases.iter().map(|phrase| &phrase.card), at, &mut answers).await?;
            }
        }
    }
    copy.close().await;
    drop(dir);
    Ok(foreseen)
}

/// Answers each card held, at `at`, on the copy; `answers` counts them, so
/// each has an identity of its own.
async fn hold<'a>(copy: &SqlitePool, cards: impl Iterator<Item = &'a CardRef>, at: DateTime<Utc>, answers: &mut u64) -> Result<()> {
    for card in cards {
        *answers += 1;
        let sent = Sent {
            answer_id: format!("ahead-{answers}"),
            answered_at: at,
            answer: Heard {
                card: card.clone(),
                rating: Rating::Good,
                lesson: None,
            },
        };
        match study::review_heard(copy, sent, at).await {
            // A card the record does not hold yet - a side of a formula that
            // opens with its first answer - is not there to move.
            Ok(_) | Err(AnswerError::NotFound(_) | AnswerError::Unanswerable(_)) => {}
            Err(AnswerError::Database(error)) => return Err(error),
        }
    }
    Ok(())
}

/// A copy of the record in a file of its own, without the sounds: what a
/// week is foreseen on. The directory goes when the answer is dropped.
///
/// # Errors
///
/// Fails when the file cannot be made, or a table cannot be copied.
pub async fn copy(pool: &SqlitePool) -> Result<(SqlitePool, tempfile::TempDir)> {
    let dir = tempfile::tempdir().context("failed to make a place to foresee the week in")?;
    let path = dir.path().join("ahead.db");
    let copy = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::new().filename(&path).create_if_missing(true).foreign_keys(true))
        .await
        .context("failed to open the copy the week is foreseen on")?;
    sqlx::migrate!().run(&copy).await.context("failed to shape the copy the week is foreseen on")?;
    let tables: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .fetch_all(&copy)
        .await
        .context("failed to list the tables to copy")?;
    let tables: Vec<String> = tables.into_iter().filter(|table| !LEFT_BEHIND.contains(&table.as_str())).collect();

    // Copied from the stand's side, which can attach a file; the copy has
    // the same schema, made by the same migrations, so the columns line up.
    // Foreign keys are off on that one connection while it fills tables in
    // whatever order they come, and on again before it goes back.
    let mut connection = pool.acquire().await.context("failed to borrow a connection to copy the record")?;
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&mut *connection)
        .await
        .context("failed to copy the record")?;
    let attached = sqlx::query("ATTACH DATABASE ? AS ahead")
        .bind(uri(&path))
        .execute(&mut *connection)
        .await
        .context("failed to attach the copy");
    let copied = match &attached {
        Ok(_) => fill(&mut connection, &tables).await,
        Err(_) => Ok(()),
    };
    let detached = match &attached {
        Ok(_) => sqlx::query("DETACH DATABASE ahead").execute(&mut *connection).await.map(|_| ()),
        Err(_) => Ok(()),
    };
    let restored = sqlx::query("PRAGMA foreign_keys = ON").execute(&mut *connection).await;
    if detached.is_err() || restored.is_err() {
        // Not handed back to the pool in a state nobody expects.
        connection.close_on_drop();
    }
    attached?;
    copied?;
    Ok((copy, dir))
}

/// A file as `ATTACH` reads it: a URI that opens it on disk for reading and
/// writing. A plain name is opened the way the connection's own database
/// was - in memory, for an in-memory one - and comes up empty.
fn uri(path: &std::path::Path) -> String {
    let mut name = path.to_string_lossy().replace('\\', "/");
    if !name.starts_with('/') {
        name.insert(0, '/');
    }
    let mut out = String::from("file:");
    for character in name.chars() {
        match character {
            '%' => out.push_str("%25"),
            ' ' => out.push_str("%20"),
            '?' => out.push_str("%3f"),
            '#' => out.push_str("%23"),
            c => out.push(c),
        }
    }
    out.push_str("?mode=rw");
    out
}

async fn fill(connection: &mut sqlx::pool::PoolConnection<sqlx::Sqlite>, tables: &[String]) -> Result<()> {
    let mut tx = connection.begin().await.context("failed to copy the record")?;
    for table in tables {
        // The names come from the copy's own schema, quoted: nothing anyone
        // typed reaches these statements.
        let table = table.replace('"', "\"\"");
        sqlx::query(AssertSqlSafe(format!("DELETE FROM ahead.\"{table}\"")))
            .execute(&mut *tx)
            .await
            .with_context(|| format!("failed to clear {table} in the copy"))?;
        sqlx::query(AssertSqlSafe(format!("INSERT INTO ahead.\"{table}\" SELECT * FROM main.\"{table}\"")))
            .execute(&mut *tx)
            .await
            .with_context(|| format!("failed to copy {table}"))?;
    }
    tx.commit().await.context("failed to copy the record")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_attached_by_a_uri_that_opens_it_on_disk() {
        assert_eq!(uri(std::path::Path::new("/tmp/a b/ahead.db")), "file:/tmp/a%20b/ahead.db?mode=rw");
        assert_eq!(uri(std::path::Path::new(r"C:\Temp\x#1\ahead.db")), "file:/C:/Temp/x%231/ahead.db?mode=rw");
    }

    #[tokio::test]
    async fn the_copy_holds_the_record_and_not_the_sounds_and_the_record_is_left_as_it_was() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        sqlx::query("INSERT INTO settings (key, value) VALUES ('lesson.minutes', '40')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO lesson (asked_at, day, kind, origin, minutes, state, bytes) VALUES ('2026-11-30T00:00:00Z', '2026-11-30', 'recall', 'asked', 15, 'ready', x'00')")
            .execute(&pool)
            .await
            .unwrap();

        let (copy, _dir) = copy(&pool).await.unwrap();
        let minutes: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'lesson.minutes'")
            .fetch_one(&copy)
            .await
            .unwrap();
        assert_eq!(minutes, "40");
        let lessons: i64 = sqlx::query_scalar("SELECT count(*) FROM lesson").fetch_one(&copy).await.unwrap();
        assert_eq!(lessons, 0, "the sounds stay behind");

        // A write to the copy is not a write to the record, and the record's
        // connections still check their foreign keys.
        sqlx::query("UPDATE settings SET value = '15'").execute(&copy).await.unwrap();
        let kept: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'lesson.minutes'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(kept, "40");
        for _ in 0..4 {
            let checked: i64 = sqlx::query_scalar("PRAGMA foreign_keys").fetch_one(&pool).await.unwrap();
            assert_eq!(checked, 1);
            let attached: i64 = sqlx::query_scalar("SELECT count(*) FROM pragma_database_list WHERE name = 'ahead'")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(attached, 0, "the copy is left attached to a connection of the record");
        }
    }
}
