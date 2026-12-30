//! Every answer the learner has given, to be asked about any day.
//!
//! How the learner stood on a day is the review log up to that day played
//! through the scheduler (ADR 0008). Asked of one day that is a query; asked
//! of the ends of twelve months, of this week against the last and of four
//! weeks ago, it is the log read once here and played as often as there are
//! days to tell.

use std::collections::HashMap;

use anyhow::{Context as _, Result};
use chrono::{DateTime, Utc};
use hilvan_core::cover::Hold;
use sqlx::{Row, SqlitePool};

use crate::scheduling::{Kind, Rating, Scheduler, Source, Stitch};
use crate::study::parse_stamp;

/// One answer, as far as the past is told from it.
#[derive(Debug, Clone, Copy)]
pub struct Answered {
    pub at: DateTime<Utc>,
    pub rating: Rating,
    pub source: Source,
    /// How long it took; `None` for one not timed - declared, or said aloud
    /// in a lesson.
    pub duration_ms: Option<i64>,
}

/// One card, and every answer given on it, oldest first.
#[derive(Debug, Clone)]
pub struct Past {
    pub kind: Kind,
    /// A formula's id, a word's - `en:house` - or a pair's.
    pub subject: String,
    pub answers: Vec<Answered>,
}

/// A card as the answers given by a moment left it.
#[derive(Debug, Clone, Copy)]
pub struct Then<'a> {
    pub kind: Kind,
    pub subject: &'a str,
    pub stitch: Stitch,
    /// Whether it stands on the learner's word alone: declared known, and
    /// not asked by then.
    pub declared: bool,
    /// Whether the learner came with it: declared known before it was ever
    /// asked, whatever the asking found since.
    pub came_with: bool,
}

/// The review log, by card.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub cards: Vec<Past>,
}

impl History {
    /// Reads the whole log.
    ///
    /// # Errors
    ///
    /// Fails when the database rejects the query or holds a kind, a rating
    /// or a moment written by something else.
    pub async fn read(pool: &SqlitePool) -> Result<Self> {
        let rows = sqlx::query(
            "SELECT c.id, c.kind, c.subject_id, r.reviewed_at, r.rating, r.source, r.duration_ms
             FROM review r JOIN card c ON c.id = r.card_id
             ORDER BY c.kind, c.subject_id, r.reviewed_at, r.id",
        )
        .fetch_all(pool)
        .await
        .context("failed to read the answers")?;
        let mut cards: Vec<Past> = Vec::new();
        let mut last: Option<i64> = None;
        for row in rows {
            let id: i64 = row.get("id");
            if last != Some(id) {
                last = Some(id);
                cards.push(Past {
                    kind: Kind::parse(&row.get::<String, _>("kind"))?,
                    subject: row.get("subject_id"),
                    answers: Vec::new(),
                });
            }
            let answered = Answered {
                at: parse_stamp(&row.get::<String, _>("reviewed_at"))?,
                rating: Rating::from_i64(row.get("rating"))?,
                source: Source::parse(&row.get::<String, _>("source"))?,
                duration_ms: row.get("duration_ms"),
            };
            if let Some(card) = cards.last_mut() {
                card.answers.push(answered);
            }
        }
        Ok(Self { cards })
    }

    /// Every card answered by `moment`, as those answers left it.
    #[must_use]
    pub fn at(&self, moment: DateTime<Utc>) -> Vec<Then<'_>> {
        let scheduler = Scheduler::new();
        self.cards
            .iter()
            .filter_map(|card| {
                let answers = card.answers.iter().take_while(|answer| answer.at <= moment);
                let declared = answers.clone().all(|answer| answer.source == Source::Declared);
                let came_with = card.answers.first().is_some_and(|answer| answer.source == Source::Declared);
                let stitch = scheduler.replay(answers.map(|answer| (answer.rating, answer.at)))?.stitch;
                Some(Then {
                    kind: card.kind,
                    subject: &card.subject,
                    stitch,
                    declared,
                    came_with,
                })
            })
            .collect()
    }

    /// When the tutor first got an answer to something it asked.
    #[must_use]
    pub fn began(&self) -> Option<DateTime<Utc>> {
        self.cards
            .iter()
            .flat_map(|card| &card.answers)
            .filter(|answer| answer.source == Source::Asked)
            .map(|answer| answer.at)
            .min()
    }
}

/// What the learner held of each word then, as a text is counted with.
#[must_use]
pub fn holds(then: &[Then<'_>]) -> HashMap<String, Hold> {
    then.iter()
        .filter(|card| card.kind == Kind::Word)
        .filter_map(|card| {
            let hold = match card.stitch {
                Stitch::Sewn => Hold::Sewn,
                Stitch::Basted => Hold::Basted,
                Stitch::New => return None,
            };
            Some((card.subject.to_string(), hold))
        })
        .collect()
}
