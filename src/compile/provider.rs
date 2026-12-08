//! Who writes material: anything that takes a prompt and a schema and gives
//! back a reply of that shape, with what it took.
//!
//! Two writers today. [`super::claude::Api`] calls the Messages API from the
//! stand with a key of its own; [`super::desk::ClaudeCode`] runs the
//! learner's Claude Code on their own computer, which a subscription pays
//! for. The stand checks and keeps every reply the same way whichever wrote
//! it ([`super::give`]); a third writer - a model on the stand itself - is
//! one more implementation of [`Provider`].

use std::future::Future;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The model material is written with, by either writer: one model, so a
/// story from the desk and one from the stand are the same story.
pub const MODEL: &str = "claude-opus-5-5";

/// How hard the model thinks: a story kept to a word list is careful work,
/// and the medium effort holds it without paying for the top of the range.
pub const EFFORT: &str = "medium";

/// Which writer wrote a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The Messages API, from the stand.
    Api,
    /// Claude Code on the learner's computer.
    Desk,
}

impl Kind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Desk => "desk",
        }
    }

    /// Reads a stored name.
    ///
    /// # Errors
    ///
    /// Fails on a name that is neither.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        match text {
            "api" => Ok(Self::Api),
            "desk" => Ok(Self::Desk),
            other => anyhow::bail!("{other:?} is not a writer of material"),
        }
    }
}

/// What a writer is asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub model: String,
    pub system: String,
    pub prompt: String,
    /// The JSON Schema the reply keeps to.
    pub schema: Value,
}

/// What a reply took, in tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input: i64,
    pub output: i64,
    #[serde(default)]
    pub cache_write: i64,
    #[serde(default)]
    pub cache_read: i64,
}

impl Usage {
    /// Every token, read and written.
    #[must_use]
    pub const fn total(&self) -> i64 {
        self.input + self.output + self.cache_write + self.cache_read
    }

    /// Adds another reply's.
    pub const fn add(&mut self, other: &Self) {
        self.input += other.input;
        self.output += other.output;
        self.cache_write += other.cache_write;
        self.cache_read += other.cache_read;
    }
}

/// A writer's reply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// What it wrote, in the schema's shape when it kept to it; `null` when
    /// it wrote nothing that could be read.
    pub output: Value,
    /// Why there is no output, when there is none: a refusal, a reply cut
    /// short.
    #[serde(default)]
    pub note: Option<String>,
    /// The model that wrote it, as the writer reports it.
    pub model: String,
    pub usage: Usage,
    /// What it cost in millionths of a dollar; `None` when a subscription
    /// paid for it.
    #[serde(default)]
    pub cost_micros: Option<i64>,
}

/// Why a writer gave no reply at all.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    /// It could not be reached, or would not answer: worth asking again
    /// later.
    #[error("{0}")]
    Unreachable(String),
    /// It answered that it will not: a key refused, an account out of
    /// credit.
    #[error("{0}")]
    Declined(String),
}

/// A writer of material.
pub trait Provider: Send + Sync {
    /// Which writer this is.
    fn kind(&self) -> Kind;

    /// Writes a reply to a request.
    fn write(&self, request: &Request) -> impl Future<Output = Result<Reply, Failure>> + Send;
}
