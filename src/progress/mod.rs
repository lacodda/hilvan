//! How far the learner has come, in numbers that can be believed.
//!
//! Not points, not a streak: how much of one unchanging page is theirs now
//! and was in March ([`reference`]), what level their words and formulas add
//! up to and what is missing for the next ([`estimate`]), when a round
//! number of words comes at the pace they really keep ([`forecast`]), what a
//! week or a month changed ([`changes`]) - and all of it as one note a week
//! ([`week`], [`note`]).
//!
//! Everything is told from the review log ([`crate::history`]) at the moment
//! it is asked. Nothing here is kept, so nothing here can fall out of step
//! with what the learner answered.

pub mod changes;
pub mod estimate;
pub mod forecast;
pub mod note;
pub mod reference;
pub mod week;

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

pub use estimate::{Cefr, Estimate};
pub use forecast::Forecast;

use crate::history::History;
use crate::pack;

/// Where the learner has got to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    pub as_of: DateTime<Utc>,
    pub estimate: Estimate,
    /// `None` before a week of study, and past the last goal.
    pub forecast: Option<Forecast>,
    /// The reference text: the end of every month since the learner began,
    /// and now. Empty for one who has not begun, and for a language hilvan
    /// has no page of.
    pub reference: Vec<reference::Point>,
}

/// Where the learner has got to, as of `now`.
///
/// # Errors
///
/// Fails when the database rejects a query or holds what the product did not
/// write.
pub async fn progress(pool: &SqlitePool, now: DateTime<Utc>) -> Result<Progress> {
    let history = History::read(pool).await?;
    let language = pack::language_being_learnt(pool).await?;
    let estimate = estimate::at(pool, &history, language.as_deref(), now).await?;
    Ok(Progress {
        as_of: now,
        forecast: forecast::of(&history, &crate::breaks::of(&crate::breaks::all(pool).await?), estimate.words.guesses, now),
        reference: language
            .as_deref()
            .and_then(reference::of)
            .map(|page| page.curve(&history, now))
            .unwrap_or_default(),
        estimate,
    })
}
