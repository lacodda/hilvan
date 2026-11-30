//! Audio lessons: the day's queue, said aloud the way Pimsleur's courses are.
//!
//! "Today" comes in two forms: cards, or a lesson for the ears - one queue,
//! answered either way. A lesson is made on the stand: the phrases come from
//! the queue in its own order (what is due first) and then from what is
//! about to come back; the plan - which lines, in what order, with how much
//! silence - is the core's ([`hilvan_core::lesson`]); every line is said
//! through the audio cache, the learner's own language by the teacher's
//! voice and the language being learnt by the native one; and [`splice`]
//! makes one MP3 of it, with a chapter for every phrase. Before a credit of
//! the paid voice is spent, the lesson is priced: what the month's credits
//! cannot pay for is said by the stand-in voice, and the lesson says so.
//!
//! A lesson is for a day. The learner asks for one, or the day's is made as
//! the day begins ([`morning`]), or a week of them is made ahead for a trip
//! away from the stand ([`ahead`]). Each is a recall lesson - a question, a
//! pause to answer aloud, the answer - or an echo lesson, the phrase and
//! room to say it after, which asks nothing and is not graded. A podcast
//! app can fetch them by a private address ([`feed`]).
//!
//! The learner takes the file on the road and grades what they heard
//! afterwards; those answers come back like any others ([`crate::study::review_heard`]).

pub mod ahead;
pub mod feed;
pub mod morning;
pub mod splice;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use hilvan_core::lesson::{self as plan, Asks, Chapter, Item, Line, Part, Voice};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tokio::sync::{Mutex, OwnedMutexGuard};

pub use hilvan_core::lesson::Kind;

use crate::scheduling::Direction;
use crate::study::{self, CardRef, Due, Subject};
use crate::voice::{Cast, Said, Tempo, Voices};

/// The lengths a lesson can be asked for, in minutes: a short walk, the
/// usual one, a long one.
pub const LENGTHS: [u32; 3] = [15, 25, 40];

/// The length a learner who has not chosen gets.
pub const DEFAULT_MINUTES: u32 = 25;

/// Where the chosen length is kept.
const SETTING: &str = "lesson.minutes";

/// How many finished lessons are kept besides those of the days ahead: the
/// one on the phone, the one before it, and one more. Each is a few
/// megabytes in the database.
const KEPT: i64 = 3;

/// How long a line not yet said is guessed to last, a character at a time,
/// before its sound exists to measure.
const GUESS_MS_PER_CHAR: i64 = 70;
const GUESS_SLOW_MS_PER_CHAR: i64 = 90;
const GUESS_MIN_MS: i64 = 500;

/// How long the learner asks a lesson to be, when they have chosen.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn chosen_minutes<'e, E: sqlx::SqliteExecutor<'e>>(executor: E) -> Result<Option<u32>> {
    let value: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(SETTING)
        .fetch_optional(executor)
        .await
        .context("failed to read the length a lesson is asked for")?;
    Ok(value.and_then(|value| value.parse().ok()).filter(|minutes| LENGTHS.contains(minutes)))
}

/// Keeps the length the learner chose, or forgets it for `None`.
///
/// # Errors
///
/// Fails on a length that is not one of [`LENGTHS`], or when the database
/// rejects the write.
pub async fn choose_minutes<'e, E: sqlx::SqliteExecutor<'e>>(executor: E, minutes: Option<u32>) -> Result<()> {
    match minutes {
        Some(minutes) => {
            anyhow::ensure!(LENGTHS.contains(&minutes), "a lesson is 15, 25 or 40 minutes, not {minutes}");
            sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
                .bind(SETTING)
                .bind(minutes.to_string())
                .execute(executor)
                .await
                .context("failed to keep the length a lesson is asked for")?;
        }
        None => {
            sqlx::query("DELETE FROM settings WHERE key = ?")
                .bind(SETTING)
                .execute(executor)
                .await
                .context("failed to forget the length a lesson is asked for")?;
        }
    }
    Ok(())
}

/// One phrase of a lesson, as the app is told it: the card it answers, and
/// what is said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phrase {
    pub card: CardRef,
    /// What it means, in the learner's own language.
    pub native: String,
    /// The phrase, in the language being learnt.
    pub target: String,
    pub asks: Asks,
    /// Heard for the first time in this lesson.
    pub fresh: bool,
}

/// What a lesson is made from: a phrase the queue offers, and the
/// languages it is said in.
#[derive(Debug, Clone)]
pub struct Offered {
    pub card: CardRef,
    pub item: Item,
    pub native: String,
    pub target: String,
}

/// What one item of the queue offers a lesson, if anything.
///
/// A formula is heard in one of its samples - another each day, so a week
/// of lessons goes through them - and a new formula is led in by its
/// explanation. A word is heard in its anchor, with the sentence's
/// translation as its meaning; a word from a text, whose sentence has none,
/// is heard alone with its gloss; a word with neither is left to its card.
/// A pair is left to its card too: choosing a word for a gap is done with
/// the eyes.
#[must_use]
pub fn offer(due: &Due, day: i64) -> Option<Offered> {
    match &due.subject {
        Subject::Formula { formula, direction } => {
            let samples = &formula.samples;
            if samples.is_empty() {
                return None;
            }
            // Understanding takes the sample after the one saying takes, so
            // the two sides of a formula due on one day are two sentences.
            let turn = day + i64::from(*direction == Direction::Recognise);
            let at = usize::try_from(turn.rem_euclid(i64::try_from(samples.len()).ok()?)).ok()?;
            let sample = &samples[at];
            let fresh = due.is_new && *direction == Direction::Produce;
            let explanation = formula.explanation.trim();
            Some(Offered {
                card: CardRef::Formula {
                    id: formula.id.clone(),
                    direction: *direction,
                },
                item: Item {
                    native: sample.native.clone(),
                    target: sample.target.clone(),
                    asks: match direction {
                        Direction::Produce => Asks::Produce,
                        Direction::Recognise => Asks::Recognise,
                    },
                    fresh,
                    lead: (fresh && !explanation.is_empty()).then(|| explanation.to_string()),
                },
                native: formula.languages.native.clone(),
                target: formula.languages.target.clone(),
            })
        }
        Subject::Word { word } => {
            let anchor = word.contexts.first();
            let (native, target) = match (anchor.and_then(|context| context.translation.as_ref()), &word.gloss) {
                (Some(translation), _) => (translation.clone(), anchor?.text.clone()),
                (None, Some(gloss)) => (gloss.clone(), word.lemma.clone()),
                (None, None) => return None,
            };
            Some(Offered {
                card: CardRef::Word { id: word.id.clone() },
                item: Item {
                    native,
                    target,
                    asks: Asks::Recognise,
                    fresh: due.is_new,
                    lead: None,
                },
                native: word.languages.native.clone(),
                target: word.languages.target.clone(),
            })
        }
        Subject::Pair { .. } => None,
    }
}

/// Everything the queue offers a lesson at `now`, in one pair of languages:
/// the one the queue starts with, so a learner of two languages hears one at
/// a time.
///
/// # Errors
///
/// Fails when the database rejects a query.
pub async fn offered(pool: &SqlitePool, now: DateTime<Utc>) -> Result<Vec<Offered>> {
    let day = i64::from(now.date_naive().num_days_from_ce());
    let offered: Vec<Offered> = study::by_ear(pool, now).await?.iter().filter_map(|due| offer(due, day)).collect();
    let Some(first) = offered.first() else { return Ok(offered) };
    let languages = (first.native.clone(), first.target.clone());
    Ok(offered
        .into_iter()
        .filter(|offer| (offer.native.clone(), offer.target.clone()) == languages)
        .collect())
}

/// Where a lesson stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Made ahead and waiting its turn: a stand makes one lesson at a time.
    Waiting,
    Building,
    Ready,
    Failed,
}

impl State {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Building => "building",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }

    fn parse(word: &str) -> Result<Self> {
        match word {
            "waiting" => Ok(Self::Waiting),
            "building" => Ok(Self::Building),
            "ready" => Ok(Self::Ready),
            "failed" => Ok(Self::Failed),
            other => Err(anyhow!("{other:?} is not a state a lesson is in")),
        }
    }
}

/// What made a lesson.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// The learner asked for it.
    Asked,
    /// The day's lesson, made as the day began.
    Morning,
    /// One of a week made ahead.
    Ahead,
}

impl Origin {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Asked => "asked",
            Self::Morning => "morning",
            Self::Ahead => "ahead",
        }
    }

    fn parse(word: &str) -> Result<Self> {
        match word {
            "asked" => Ok(Self::Asked),
            "morning" => Ok(Self::Morning),
            "ahead" => Ok(Self::Ahead),
            other => Err(anyhow!("{other:?} is not what makes a lesson")),
        }
    }
}

/// A chapter as the app reads it: the phrase by its place in the lesson's
/// own list, and the stretch of the file it is heard in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stretch {
    pub phrase: usize,
    pub turn: plan::Turn,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// What a finished lesson holds besides its sound.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Contents {
    phrases: Vec<Phrase>,
    chapters: Vec<Stretch>,
}

/// A lesson as the app is told it.
#[derive(Debug, Clone, Serialize)]
pub struct Lesson {
    pub id: i64,
    pub asked_at: DateTime<Utc>,
    /// The tutor's day it is for.
    pub day: NaiveDate,
    pub kind: Kind,
    pub origin: Origin,
    pub minutes: u32,
    pub state: State,
    /// Why it failed, in words the learner can act on.
    pub error: Option<String>,
    /// While it is being made: the lines said so far, and how many it needs.
    pub done: i64,
    pub total: i64,
    pub built_at: Option<DateTime<Utc>>,
    pub length_ms: Option<i64>,
    /// What its new lines cost the paid voice.
    pub credits: i64,
    /// How many of its phrases the stand-in voice said, because the paid
    /// one could not pay for them or could not be reached.
    pub stand_in: i64,
    /// When the first answer heard in it arrived: it has been graded, on
    /// whichever device.
    pub graded_at: Option<DateTime<Utc>>,
    /// Its phrases, in the order they are first heard; empty until ready.
    pub phrases: Vec<Phrase>,
    /// Every time a phrase is heard or asked, in order.
    pub chapters: Vec<Stretch>,
}

impl Lesson {
    /// What the lesson is called in a player: its day, its kind, its length.
    #[must_use]
    pub fn title(&self) -> String {
        title(self.day, self.kind, self.length_ms.unwrap_or(i64::from(self.minutes) * 60_000))
    }
}

/// What a lesson is called in a player and a podcast app: "Mon 30 Nov ·
/// Answer aloud · 24 min".
#[must_use]
pub fn title(day: NaiveDate, kind: Kind, length_ms: i64) -> String {
    let kind = match kind {
        Kind::Recall => "Answer aloud",
        Kind::Echo => "Say it after",
    };
    format!("{} · {kind} · {} min", day.format("%a %-d %b"), (length_ms + 30_000) / 60_000)
}

/// The columns a lesson is read from, as a literal the queries are built of.
macro_rules! columns {
    () => {
        "id, asked_at, day, kind, origin, minutes, state, error, done, total, built_at, length_ms, credits, stand_in, graded_at, plan"
    };
}

/// One lesson by id.
///
/// # Errors
///
/// Fails when the database rejects the query, or a row cannot be read.
pub async fn get(pool: &SqlitePool, id: i64) -> Result<Option<Lesson>> {
    let row = sqlx::query(concat!("SELECT ", columns!(), " FROM lesson WHERE id = ?"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .context("failed to read a lesson")?;
    row.map(|row| lesson_of(&row)).transpose()
}

/// The lessons kept: the days ahead first, the latest day first, and the
/// latest made first within a day.
///
/// # Errors
///
/// Fails when the database rejects the query, or a row cannot be read.
pub async fn list(pool: &SqlitePool) -> Result<Vec<Lesson>> {
    sqlx::query(concat!("SELECT ", columns!(), " FROM lesson ORDER BY day DESC, id DESC"))
        .fetch_all(pool)
        .await
        .context("failed to read the lessons")?
        .iter()
        .map(lesson_of)
        .collect()
}

fn lesson_of(row: &sqlx::sqlite::SqliteRow) -> Result<Lesson> {
    let contents: Contents = row
        .get::<Option<String>, _>("plan")
        .map(|plan| serde_json::from_str(&plan))
        .transpose()
        .context("a lesson's plan cannot be read")?
        .unwrap_or_default();
    let kind: String = row.get("kind");
    Ok(Lesson {
        id: row.get("id"),
        asked_at: study::parse_stamp(&row.get::<String, _>("asked_at"))?,
        day: NaiveDate::parse_from_str(&row.get::<String, _>("day"), "%Y-%m-%d").context("a lesson's day is not a date")?,
        kind: Kind::parse(&kind).ok_or_else(|| anyhow!("{kind:?} is not a kind of lesson"))?,
        origin: Origin::parse(&row.get::<String, _>("origin"))?,
        minutes: u32::try_from(row.get::<i64, _>("minutes")).context("a lesson's length is not a number of minutes")?,
        state: State::parse(&row.get::<String, _>("state"))?,
        error: row.get("error"),
        done: row.get("done"),
        total: row.get("total"),
        built_at: row.get::<Option<String>, _>("built_at").as_deref().map(study::parse_stamp).transpose()?,
        length_ms: row.get("length_ms"),
        credits: row.get("credits"),
        stand_in: row.get("stand_in"),
        graded_at: row.get::<Option<String>, _>("graded_at").as_deref().map(study::parse_stamp).transpose()?,
        phrases: contents.phrases,
        chapters: contents.chapters,
    })
}

/// A lesson's sound, when it is ready.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn audio(pool: &SqlitePool, id: i64) -> Result<Option<Vec<u8>>> {
    sqlx::query_scalar("SELECT bytes FROM lesson WHERE id = ? AND state = 'ready'")
        .bind(id)
        .fetch_optional(pool)
        .await
        .context("failed to read a lesson's sound")
        .map(Option::flatten)
}

/// Records that a lesson was graded: the first answer heard in it arrived.
///
/// # Errors
///
/// Fails when the database rejects the write.
pub async fn graded(pool: &SqlitePool, id: i64, at: DateTime<Utc>) -> Result<()> {
    sqlx::query("UPDATE lesson SET graded_at = coalesce(graded_at, ?) WHERE id = ?")
        .bind(at.to_rfc3339())
        .bind(id)
        .execute(pool)
        .await
        .context("failed to record that a lesson was graded")?;
    morning::taken(pool, at).await
}

/// Marks the lessons that were being made, or waiting to be, when the
/// server stopped as failed: nothing is making them any more.
///
/// # Errors
///
/// Fails when the database rejects the write.
pub async fn abandon(pool: &SqlitePool) -> Result<u64> {
    let abandoned = sqlx::query("UPDATE lesson SET state = 'failed', error = ? WHERE state IN ('building', 'waiting')")
        .bind("The tutor restarted while this lesson was being made. Ask for it again.")
        .execute(pool)
        .await
        .context("failed to give up the lessons left half made")?;
    Ok(abandoned.rows_affected())
}

/// Why a lesson could not be asked for.
#[derive(Debug, thiserror::Error)]
pub enum AskError {
    #[error("a lesson is 15, 25 or 40 minutes, not {0}")]
    Length(u32),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// A lesson to make: what kind, how long, the day it is for and what asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub kind: Kind,
    pub minutes: u32,
    pub day: NaiveDate,
    pub origin: Origin,
}

/// What is left of the paid voice's month, as the lessons of one job know
/// it: asked once, then counted down by what each lesson spends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Purse {
    /// Not asked yet: nothing so far has cost anything.
    #[default]
    Unasked,
    /// This many credits are left.
    Known(i64),
    /// The account did not say.
    Unknown,
}

impl Purse {
    async fn left(&mut self, pool: &SqlitePool, voices: &Voices) -> Option<i64> {
        if *self == Self::Unasked {
            *self = voices.budget(pool).await.map_or(Self::Unknown, |budget| Self::Known(budget.remaining));
        }
        match *self {
            Self::Known(left) => Some(left),
            Self::Unasked | Self::Unknown => None,
        }
    }

    fn spend(&mut self, credits: i64) {
        if let Self::Known(left) = self {
            *left = (*left - credits).max(0);
        }
    }
}

/// What makes lessons: ffmpeg, and one job at a time.
#[derive(Clone)]
pub struct Lessons {
    ffmpeg: Arc<PathBuf>,
    /// Held while lessons are being made: a stand makes one at a time, and a
    /// second ask while it does is told about the first.
    busy: Arc<Mutex<()>>,
}

impl Lessons {
    /// Lessons made with this ffmpeg.
    #[must_use]
    pub fn new(ffmpeg: PathBuf) -> Self {
        Self {
            ffmpeg: Arc::new(ffmpeg),
            busy: Arc::default(),
        }
    }

    /// The ffmpeg lessons are made with.
    #[must_use]
    pub fn ffmpeg(&self) -> &std::path::Path {
        &self.ffmpeg
    }

    /// Asks for a lesson of `kind` and `minutes` for today, and keeps the
    /// length as the one the learner likes. The lesson is made in the
    /// background; the answer is its id, to follow it by. While lessons are
    /// being made, asking again is answered with the one in the making.
    ///
    /// # Errors
    ///
    /// [`AskError::Length`] for a length not offered, `Internal` when the
    /// database rejects a write.
    pub async fn ask(&self, pool: &SqlitePool, voices: &Voices, kind: Kind, minutes: u32, now: DateTime<Utc>) -> Result<i64, AskError> {
        if !LENGTHS.contains(&minutes) {
            return Err(AskError::Length(minutes));
        }
        choose_minutes(pool, Some(minutes)).await?;
        morning::taken(pool, now).await?;
        let guard = match self.busy.clone().try_lock_owned() {
            Ok(guard) => guard,
            Err(_) => match in_making(pool).await? {
                Some(id) => return Ok(id),
                // Between two lessons of a job: wait for it to let go.
                None => self.busy.clone().lock_owned().await,
            },
        };
        let order = Order {
            kind,
            minutes,
            day: now.date_naive(),
            origin: Origin::Asked,
        };
        let id = insert(pool, &order, State::Building, now).await?;
        let (lessons, pool, voices) = (self.clone(), pool.clone(), voices.clone());
        tokio::spawn(async move {
            let _guard = guard;
            let mut purse = Purse::default();
            let _ = lessons.run(&pool, &voices, id, order, None, &mut purse, now).await;
        });
        Ok(id)
    }

    /// Makes a lesson where the caller waits for it: what the tests and the
    /// command line do.
    ///
    /// # Errors
    ///
    /// Whatever stopped the lesson, as [`Lessons::ask`] would record it.
    pub async fn make_now(&self, pool: &SqlitePool, voices: &Voices, kind: Kind, minutes: u32, now: DateTime<Utc>) -> Result<i64> {
        anyhow::ensure!(LENGTHS.contains(&minutes), "a lesson is 15, 25 or 40 minutes, not {minutes}");
        let _guard = self.busy.clone().lock_owned().await;
        let order = Order {
            kind,
            minutes,
            day: now.date_naive(),
            origin: Origin::Asked,
        };
        let id = insert(pool, &order, State::Building, now).await?;
        self.run(pool, voices, id, order, None, &mut Purse::default(), now).await?;
        Ok(id)
    }

    /// Takes the stand for a job of several lessons, waiting while another
    /// is being made.
    async fn hold(&self) -> OwnedMutexGuard<()> {
        self.busy.clone().lock_owned().await
    }

    /// Makes lesson `id` of `order` - from `offered`, or from the queue at
    /// `now` when `None` - and marks it failed, saying why, when it cannot
    /// be made.
    #[allow(clippy::too_many_arguments)]
    async fn run(
        &self,
        pool: &SqlitePool,
        voices: &Voices,
        id: i64,
        order: Order,
        offered: Option<Vec<Offered>>,
        purse: &mut Purse,
        now: DateTime<Utc>,
    ) -> Result<()> {
        let started = std::time::Instant::now();
        let made = async {
            sqlx::query("UPDATE lesson SET state = 'building' WHERE id = ?")
                .bind(id)
                .execute(pool)
                .await
                .context("failed to start a lesson")?;
            let offered = match offered {
                Some(offered) => offered,
                None => self::offered(pool, now).await?,
            };
            make(pool, voices, &self.ffmpeg, id, order, &offered, purse, now).await
        }
        .await;
        match made {
            Ok(()) => {
                tracing::info!(
                    lesson = id,
                    minutes = order.minutes,
                    kind = order.kind.as_str(),
                    origin = order.origin.as_str(),
                    elapsed_ms = started.elapsed().as_millis(),
                    "a lesson is ready"
                );
                Ok(())
            }
            Err(error) => {
                tracing::warn!(lesson = id, error = format!("{error:#}"), "a lesson could not be made");
                let said = sqlx::query("UPDATE lesson SET state = 'failed', error = ? WHERE id = ?")
                    .bind(format!("{error:#}"))
                    .bind(id)
                    .execute(pool)
                    .await;
                if let Err(failure) = said {
                    tracing::error!(lesson = id, error = %failure, "a failed lesson could not be marked failed");
                }
                Err(error)
            }
        }
    }
}

/// The lesson being made, or the first waiting to be.
async fn in_making(pool: &SqlitePool) -> Result<Option<i64>> {
    sqlx::query_scalar("SELECT id FROM lesson WHERE state IN ('building', 'waiting') ORDER BY state = 'waiting', id LIMIT 1")
        .fetch_optional(pool)
        .await
        .context("failed to look for a lesson in the making")
}

/// Writes down a lesson to be made.
async fn insert(pool: &SqlitePool, order: &Order, state: State, now: DateTime<Utc>) -> Result<i64> {
    sqlx::query_scalar("INSERT INTO lesson (asked_at, day, kind, origin, minutes, state) VALUES (?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(now.to_rfc3339())
        .bind(order.day.format("%Y-%m-%d").to_string())
        .bind(order.kind.as_str())
        .bind(order.origin.as_str())
        .bind(i64::from(order.minutes))
        .bind(state.as_str())
        .fetch_one(pool)
        .await
        .context("failed to start a lesson")
}

/// The language and the tempo a line is said in.
fn voice_of<'a>(line: &Line, native: &'a str, target: &'a str) -> (&'a str, Tempo) {
    match line.voice {
        Voice::Teacher => (native, Tempo::Normal),
        Voice::Speaker => (target, if line.slow { Tempo::Slow } else { Tempo::Normal }),
    }
}

/// How long a line not yet said is guessed to last.
fn guess(line: &Line) -> i64 {
    let chars = i64::try_from(line.text.chars().count()).unwrap_or(i64::MAX / 1_000);
    (chars * if line.slow { GUESS_SLOW_MS_PER_CHAR } else { GUESS_MS_PER_CHAR }).max(GUESS_MIN_MS)
}

/// The lines a plan says, each once.
fn lines_of(parts: &[Part]) -> Vec<Line> {
    parts
        .iter()
        .filter_map(|part| match part {
            Part::Say { line } => Some(line.clone()),
            Part::Silence { .. } => None,
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// A lesson's phrases chosen on what the cache knows and guesses for the
/// rest, with what each line would cost: what is said, paid for and made.
pub(crate) struct Chosen {
    pub(crate) plan: plan::Plan,
    quotes: HashMap<Line, crate::voice::Quote>,
}

/// Chooses a lesson's phrases from those offered.
///
/// # Errors
///
/// Fails when nothing speaks a language the lesson needs, or when the
/// database rejects a query.
pub(crate) async fn choose(pool: &SqlitePool, voices: &Voices, offered: &[Offered], kind: Kind, minutes: u32) -> Result<Chosen> {
    anyhow::ensure!(
        !offered.is_empty(),
        "Nothing is waiting to be heard: today's cards are done and nothing comes back this week."
    );
    let (native, target) = (&offered[0].native, &offered[0].target);
    let mut quotes = HashMap::new();
    let lines: BTreeSet<Line> = offered.iter().flat_map(|offer| offer.item.lines(kind)).collect();
    for line in lines {
        let (language, tempo) = voice_of(&line, native, target);
        let quote = voices.quote(pool, language, &line.text, tempo).await.map_err(|error| anyhow!("{error}"))?;
        quotes.insert(line, quote);
    }
    let items: Vec<Item> = offered.iter().map(|offer| offer.item.clone()).collect();
    let plan = plan::plan(&items, kind, i64::from(minutes) * 60_000, |line| {
        quotes.get(line).map(|quote| quote.cached_ms.unwrap_or_else(|| guess(line)))
    });
    anyhow::ensure!(!plan.items.is_empty(), "No phrase fits in a lesson of {minutes} minutes.");
    Ok(Chosen { plan, quotes })
}

/// Which of the chosen phrases the stand-in voice says: those the month
/// cannot pay for, in the order the lesson takes them in, and every one
/// while the paid voice cannot be reached. The lines of the language being
/// learnt in them are the stand-in's.
///
/// # Errors
///
/// Fails, saying the price, when a phrase cannot be paid for and nothing
/// can stand in.
async fn cast_lines(pool: &SqlitePool, voices: &Voices, chosen: &Chosen, offered: &[Offered], kind: Kind, purse: &mut Purse) -> Result<HashSet<Line>> {
    let target = &offered[0].target;
    let cast = voices.cast(pool, target).await.map_err(|error| anyhow!("{error}"))?;
    let speaker_lines = |item: usize| -> Vec<Line> { offered[item].item.lines(kind).into_iter().filter(|line| line.voice == Voice::Speaker).collect() };
    match cast {
        Cast::Free => Ok(HashSet::new()),
        Cast::StandingIn => Ok(chosen.plan.items.iter().flat_map(|item| speaker_lines(*item)).collect()),
        Cast::Paid { stand_in } => {
            let needed = lines_of(&chosen.plan.parts);
            let total: i64 = needed.iter().filter_map(|line| chosen.quotes.get(line)).map(|quote| quote.credits).sum();
            if total == 0 {
                return Ok(HashSet::new());
            }
            let left = purse.left(pool, voices).await;
            let mut room = left.unwrap_or(0);
            let mut priced = HashSet::new();
            let mut standing_in = HashSet::new();
            for item in &chosen.plan.items {
                let lines = speaker_lines(*item);
                let price: i64 = lines
                    .iter()
                    .filter(|line| !priced.contains(*line))
                    .filter_map(|line| chosen.quotes.get(line))
                    .map(|quote| quote.credits)
                    .sum();
                if price <= room {
                    room -= price;
                    priced.extend(lines);
                } else {
                    standing_in.extend(lines);
                }
            }
            if !standing_in.is_empty() && !stand_in {
                let reset = voices
                    .budget(pool)
                    .await
                    .and_then(|budget| budget.resets_at)
                    .map_or_else(String::new, |at| format!(" until {}", at.format("%-d %B")));
                return Err(match left {
                    Some(left) => anyhow!(
                        "This lesson needs about {total} credits of the native voice, and {left} are left{reset}. A shorter lesson needs fewer; so does one made of what has been heard before."
                    ),
                    None => anyhow!("The native voice's account did not say how many credits are left, so the lesson was not started."),
                });
            }
            Ok(standing_in)
        }
    }
}

/// Makes lesson `id`: chosen on guesses, priced and cast, said, decoded,
/// planned again on what was said, spliced and kept.
#[allow(clippy::too_many_arguments)]
async fn make(
    pool: &SqlitePool,
    voices: &Voices,
    ffmpeg: &std::path::Path,
    id: i64,
    order: Order,
    offered: &[Offered],
    purse: &mut Purse,
    now: DateTime<Utc>,
) -> Result<()> {
    let Order { kind, minutes, day, .. } = order;
    let chosen = choose(pool, voices, offered, kind, minutes).await?;
    let (native, target) = (offered[0].native.clone(), offered[0].target.clone());
    let standing_in = cast_lines(pool, voices, &chosen, offered, kind, purse).await?;
    let needed = lines_of(&chosen.plan.parts);

    let total = i64::try_from(needed.len()).unwrap_or(i64::MAX);
    sqlx::query("UPDATE lesson SET total = ?, done = 0 WHERE id = ?")
        .bind(total)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to say how much of the lesson there is to make")?;
    let mut decoded = HashMap::new();
    let mut by_stand_in = HashSet::new();
    let mut spent = 0;
    for (done, line) in needed.into_iter().enumerate() {
        let (language, tempo) = voice_of(&line, &native, &target);
        let said: Said = if standing_in.contains(&line) {
            voices.line_by_stand_in(pool, language, &line.text, tempo).await
        } else {
            voices.line(pool, language, &line.text, tempo).await
        }
        .map_err(|error| anyhow!("{:?} could not be said: {error}", line.text))?;
        if said.stand_in {
            by_stand_in.insert(line.clone());
        } else if !said.sound.cached {
            spent += chosen.quotes.get(&line).map_or(0, |quote| quote.credits);
        }
        decoded.insert(line, splice::decode(ffmpeg, &said.sound.bytes).await?);
        sqlx::query("UPDATE lesson SET done = ? WHERE id = ?")
            .bind(i64::try_from(done + 1).unwrap_or(i64::MAX))
            .bind(id)
            .execute(pool)
            .await
            .context("failed to say how far the lesson has got")?;
    }
    purse.spend(spent);

    // Planned again on the real lengths, from the phrases the guess chose.
    let picked: Vec<&Offered> = chosen.plan.items.iter().map(|index| &offered[*index]).collect();
    let picked_items: Vec<Item> = picked.iter().map(|offer| offer.item.clone()).collect();
    let real = plan::plan(&picked_items, kind, i64::from(minutes) * 60_000, |line| {
        decoded.get(line).map(splice::Decoded::ms)
    });
    anyhow::ensure!(!real.items.is_empty(), "No phrase fits in a lesson of {minutes} minutes.");

    let stand_in = real
        .items
        .iter()
        .filter(|item| picked[**item].item.lines(kind).iter().any(|line| by_stand_in.contains(line)))
        .count();
    let (contents, marks) = contents_of(&real, &picked);
    let bytes = splice::encode(ffmpeg, &real.parts, &decoded, &marks, &title(day, kind, real.length_ms)).await?;

    sqlx::query(
        "UPDATE lesson SET state = 'ready', built_at = ?, length_ms = ?, plan = ?, credits = ?, stand_in = ?, bytes = ?, done = total
         WHERE id = ?",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(real.length_ms)
    .bind(serde_json::to_string(&contents).context("failed to write a lesson's plan")?)
    .bind(spent)
    .bind(i64::try_from(stand_in).unwrap_or(i64::MAX))
    .bind(bytes)
    .bind(id)
    .execute(pool)
    .await
    .context("failed to keep the lesson")?;
    prune(pool, now.date_naive()).await
}

/// The phrases and chapters of a plan, as the app and the file read them.
fn contents_of(real: &plan::Plan, chosen: &[&Offered]) -> (Contents, Vec<splice::Mark>) {
    // A phrase's place in the lesson is the order it is first heard in.
    let place: HashMap<usize, usize> = real.items.iter().enumerate().map(|(place, item)| (*item, place)).collect();
    let phrases: Vec<Phrase> = real
        .items
        .iter()
        .map(|item| {
            let offer = chosen[*item];
            Phrase {
                card: offer.card.clone(),
                native: offer.item.native.clone(),
                target: offer.item.target.clone(),
                asks: offer.item.asks,
                fresh: offer.item.fresh,
            }
        })
        .collect();
    let chapters: Vec<Stretch> = real
        .chapters
        .iter()
        .map(|chapter: &Chapter| Stretch {
            phrase: place[&chapter.item],
            turn: chapter.turn,
            start_ms: chapter.start_ms,
            end_ms: chapter.end_ms,
        })
        .collect();
    let marks = chapters
        .iter()
        .map(|stretch| splice::Mark {
            start_ms: stretch.start_ms,
            end_ms: stretch.end_ms,
            title: phrases[stretch.phrase].target.clone(),
        })
        .collect();
    (Contents { phrases, chapters }, marks)
}

/// Lets go of old lessons: kept are the [`KEPT`] latest done being made,
/// and the latest ready lesson of each day from `today` on - the days a
/// week made ahead is for. Nothing being made, or waiting to be, goes.
async fn prune(pool: &SqlitePool, today: NaiveDate) -> Result<()> {
    sqlx::query(
        "DELETE FROM lesson WHERE state IN ('ready', 'failed')
         AND id NOT IN (SELECT id FROM lesson WHERE state IN ('ready', 'failed') ORDER BY id DESC LIMIT ?)
         AND id NOT IN (SELECT max(id) FROM lesson WHERE state = 'ready' AND day >= ? GROUP BY day)",
    )
    .bind(KEPT)
    .bind(today.format("%Y-%m-%d").to_string())
    .execute(pool)
    .await
    .context("failed to let go of old lessons")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduling::Stitch;
    use crate::study::{Formula, Languages, Sample};
    use crate::words::{self, Word};

    fn languages() -> Languages {
        Languages {
            native: "ru".to_string(),
            target: "en".to_string(),
        }
    }

    fn sample(sentence: i64, native: &str, target: &str) -> Sample {
        Sample {
            sentence,
            native: native.to_string(),
            target: target.to_string(),
            words: Vec::new(),
            accept: Vec::new(),
            topics: Vec::new(),
        }
    }

    fn due(subject: Subject, is_new: bool) -> Due {
        Due {
            subject,
            stitch: if is_new { Stitch::New } else { Stitch::Basted },
            is_new,
            due: Utc::now(),
            pace: None,
            stability: 0.0,
            topics: Vec::new(),
        }
    }

    fn formula(direction: Direction, is_new: bool) -> Due {
        let formula = Formula {
            id: "be".to_string(),
            name: "To be".to_string(),
            pattern: "<pronoun> + am/is/are".to_string(),
            say: None,
            explanation: "Связка обязательна.".to_string(),
            samples: vec![sample(1, "Я дома.", "I am at home."), sample(2, "Он устал.", "He is tired.")],
            slots: Vec::new(),
            family: None,
            form: None,
            sisters: Vec::new(),
            accept: Vec::new(),
            parents: Vec::new(),
            languages: languages(),
        };
        due(Subject::Formula { formula, direction }, is_new)
    }

    fn word(translation: Option<&str>, gloss: Option<&str>) -> Due {
        let word = Word {
            id: "en:home".to_string(),
            lemma: "home".to_string(),
            gloss: gloss.map(str::to_string),
            ipa: None,
            rank: None,
            level: None,
            contexts: vec![words::Context {
                sentence: 1,
                text: "I am at home.".to_string(),
                translation: translation.map(str::to_string),
                form: "home".to_string(),
                start: 8,
                source: words::Source::Text { id: None, title: None },
                anchor: true,
            }],
            family: Vec::new(),
            languages: languages(),
        };
        due(Subject::Word { word }, false)
    }

    #[test]
    fn the_two_sides_of_a_formula_due_on_one_day_are_two_sentences_and_the_next_day_two_others() {
        let saying = offer(&formula(Direction::Produce, false), 10).unwrap();
        let understanding = offer(&formula(Direction::Recognise, false), 10).unwrap();
        assert_ne!(saying.item.target, understanding.item.target);
        assert_eq!(saying.item.asks, Asks::Produce);
        assert_eq!(understanding.item.asks, Asks::Recognise);
        let tomorrow = offer(&formula(Direction::Produce, false), 11).unwrap();
        assert_ne!(saying.item.target, tomorrow.item.target, "another sample each day");
    }

    #[test]
    fn a_new_formula_is_led_in_by_its_explanation_and_only_when_said() {
        let new = offer(&formula(Direction::Produce, true), 0).unwrap();
        assert!(new.item.fresh);
        assert_eq!(new.item.lead.as_deref(), Some("Связка обязательна."));
        // The understanding side opens once the formula has been said: it is
        // new to the schedule, not to the learner.
        let opened = offer(&formula(Direction::Recognise, true), 0).unwrap();
        assert!(!opened.item.fresh);
        assert_eq!(opened.item.lead, None);
        assert_eq!(
            new.card,
            CardRef::Formula {
                id: "be".to_string(),
                direction: Direction::Produce
            }
        );
    }

    #[test]
    fn a_word_is_heard_in_its_sentence_or_alone_with_its_gloss_or_not_at_all() {
        let in_sentence = offer(&word(Some("Я дома."), Some("дом")), 0).unwrap();
        assert_eq!(
            (in_sentence.item.target.as_str(), in_sentence.item.native.as_str()),
            ("I am at home.", "Я дома.")
        );
        assert_eq!(in_sentence.item.asks, Asks::Recognise);
        let alone = offer(&word(None, Some("дом")), 0).unwrap();
        assert_eq!((alone.item.target.as_str(), alone.item.native.as_str()), ("home", "дом"));
        assert!(offer(&word(None, None), 0).is_none(), "nothing to say it means");
    }

    #[test]
    fn a_guess_grows_with_the_line_and_slows_with_it() {
        let line = |text: &str, slow| Line {
            voice: Voice::Speaker,
            text: text.to_string(),
            slow,
        };
        assert_eq!(guess(&line("Hi.", false)), GUESS_MIN_MS, "a word is not said in a blink");
        assert!(guess(&line("I am at home today.", true)) > guess(&line("I am at home today.", false)));
    }

    #[test]
    fn a_line_is_said_by_the_teacher_in_the_learners_language_and_the_native_voice_in_the_other() {
        let teacher = Line {
            voice: Voice::Teacher,
            text: "Я дома.".to_string(),
            slow: false,
        };
        let slow = Line {
            voice: Voice::Speaker,
            text: "I am at home.".to_string(),
            slow: true,
        };
        assert_eq!(voice_of(&teacher, "ru", "en"), ("ru", Tempo::Normal));
        assert_eq!(voice_of(&slow, "ru", "en"), ("en", Tempo::Slow));
    }

    #[test]
    fn a_lesson_is_titled_by_its_day_its_kind_and_its_length() {
        let day = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        assert_eq!(title(day, Kind::Recall, 24 * 60_000 + 40_000), "Mon 30 Nov · Answer aloud · 25 min");
        assert_eq!(title(day, Kind::Echo, 14 * 60_000), "Mon 30 Nov · Say it after · 14 min");
    }

    #[test]
    fn a_purse_counts_down_and_never_below_nothing() {
        let mut purse = Purse::Known(100);
        purse.spend(30);
        assert_eq!(purse, Purse::Known(70));
        purse.spend(500);
        assert_eq!(purse, Purse::Known(0));
        let mut unknown = Purse::Unknown;
        unknown.spend(10);
        assert_eq!(unknown, Purse::Unknown);
    }

    async fn pool() -> SqlitePool {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        pool
    }

    async fn row(pool: &SqlitePool, day: &str, state: &str) -> i64 {
        sqlx::query_scalar(
            "INSERT INTO lesson (asked_at, day, kind, origin, minutes, state) VALUES ('2026-11-30T00:00:00Z', ?, 'recall', 'asked', 15, ?) RETURNING id",
        )
        .bind(day)
        .bind(state)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn old_lessons_go_and_those_of_the_days_ahead_stay() {
        let pool = pool().await;
        let past: Vec<i64> = rows(&pool, &["2026-11-20", "2026-11-21", "2026-11-22", "2026-11-23", "2026-11-24"]).await;
        let replaced = row(&pool, "2026-12-02", "ready").await;
        let ahead = [
            row(&pool, "2026-12-01", "ready").await,
            row(&pool, "2026-12-02", "ready").await,
            row(&pool, "2026-12-03", "ready").await,
        ];
        let waiting = row(&pool, "2026-12-04", "waiting").await;
        let failed = row(&pool, "2026-11-30", "failed").await;

        prune(&pool, NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()).await.unwrap();
        let kept: BTreeSet<i64> = sqlx::query_scalar("SELECT id FROM lesson")
            .fetch_all(&pool)
            .await
            .unwrap()
            .into_iter()
            .collect();
        for id in ahead {
            assert!(kept.contains(&id), "lesson {id} of a day ahead was let go");
        }
        assert!(kept.contains(&waiting), "a lesson waiting to be made was let go");
        assert!(kept.contains(&failed), "the latest is kept");
        assert!(!kept.contains(&replaced), "a day ahead keeps its latest lesson, not every one");
        assert!(
            past.iter().all(|id| !kept.contains(id)),
            "the days gone keep nothing beyond the latest three: {kept:?}"
        );
    }

    async fn rows(pool: &SqlitePool, days: &[&str]) -> Vec<i64> {
        let mut ids = Vec::new();
        for day in days {
            ids.push(row(pool, day, "ready").await);
        }
        ids
    }

    #[tokio::test]
    async fn a_lesson_left_half_made_or_waiting_is_given_up_at_the_next_start() {
        let pool = pool().await;
        let building = row(&pool, "2026-11-30", "building").await;
        let waiting = row(&pool, "2026-12-01", "waiting").await;
        let ready = row(&pool, "2026-11-29", "ready").await;
        assert_eq!(abandon(&pool).await.unwrap(), 2);
        for (id, state) in [(building, State::Failed), (waiting, State::Failed), (ready, State::Ready)] {
            assert_eq!(get(&pool, id).await.unwrap().unwrap().state, state);
        }
    }
}
