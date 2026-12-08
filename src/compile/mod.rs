//! The material compiler: stories written from what the learner knows.
//!
//! A language model is a compiler here, not a conversation. The learner asks
//! for material; the stand takes a slice of the learner model ([`slice`]) and
//! keeps it with the request; a writer ([`provider`]) is handed the slice
//! through a template versioned in the repository ([`template`]) and writes
//! material of one shape. Every reply is kept with what it cost and checked
//! against the slice ([`story::check`]): a reply with a word the learner does
//! not hold, beyond the new ones it was allowed, is refused and written again
//! with the reasons, at most [`ATTEMPTS`] times. The learner reads what
//! passed and accepts it - the story becomes a text of the reader, its new
//! words go into the deck - or sets it aside.
//!
//! Two writers. The stand calls the Claude API itself when it has a key
//! ([`claude`]); without one - or by choice - the request waits on the stand
//! until the learner's own computer takes it, writes it with their Claude
//! Code and hands the reply back ([`desk`], `hilvan compile`). Either way the
//! stand checks and keeps the reply; which writer is on is a setting.

pub mod claude;
pub mod desk;
pub mod provider;
pub mod slice;
pub mod story;
pub mod template;

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use chrono::{DateTime, Datelike, Duration, TimeZone as _, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Row, SqlitePool};

use self::claude::Api;
use self::provider::{Kind, MODEL, Provider, Reply, Request, Usage};
use self::slice::Slice;
use self::story::Story;
use self::template::Template;
use crate::import::Format;
use crate::reading::{self, Addition, Library};
use crate::words;

/// How many replies a request gets before it fails: the first, and two
/// more with the reasons the one before was refused.
pub const ATTEMPTS: i64 = 3;

/// How long a writer holds a request it took. A desk that took one and went
/// quiet for longer has gone; the request waits for the next.
pub const CLAIM: Duration = Duration::minutes(15);

/// The one template there is today: the mini-story.
pub const STORY: &str = "story";

/// Where the chosen writer is kept.
const SETTING: &str = "compile.provider";

/// How many materials the list shows.
const LISTED: i64 = 30;

/// Where a request stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Asked for, waiting for a writer.
    Waiting,
    /// A writer has it.
    Compiling,
    /// Written and checked: the learner's to read.
    Ready,
    /// No reply passed, or the writer could not be had.
    Failed,
    /// Taken: a text of the reader, its new words in the deck.
    Accepted,
    /// Set aside.
    Dismissed,
}

impl State {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Compiling => "compiling",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Accepted => "accepted",
            Self::Dismissed => "dismissed",
        }
    }

    /// Reads a stored state.
    ///
    /// # Errors
    ///
    /// Fails on a state the product does not know.
    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "waiting" => Self::Waiting,
            "compiling" => Self::Compiling,
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            "accepted" => Self::Accepted,
            "dismissed" => Self::Dismissed,
            other => anyhow::bail!("{other:?} is not a state of material"),
        })
    }
}

/// Why a request was refused: the client's to fix.
#[derive(Debug, thiserror::Error)]
pub enum Refused {
    #[error("there is no material {0}")]
    NotFound(i64),
    #[error("material {0} is not ready to accept")]
    NotReady(i64),
    #[error("material {0} was accepted and stays")]
    Accepted(i64),
    #[error("hilvan has no template {0:?}")]
    NoTemplate(String),
    #[error("the stand has no Claude API key: set HILVAN_ANTHROPIC_KEY, or let your own computer write with `hilvan compile`")]
    NoKey,
    #[error("the stand writes material with its own Claude API key now; choose your computer on the Stories screen to write it there")]
    NotDesk,
    #[error(transparent)]
    Unready(#[from] slice::Unready),
    #[error(transparent)]
    Text(#[from] reading::Refused),
    #[error(transparent)]
    Database(#[from] anyhow::Error),
}

/// Why a reply was not taken.
#[derive(Debug, thiserror::Error)]
pub enum GiveError {
    #[error("there is no material {0}")]
    NotFound(i64),
    #[error("material {id} is {state} and takes no reply")]
    Closed { id: i64, state: &'static str },
    #[error("material {id} has had {had} replies; this one was written as reply {given}")]
    Stale { id: i64, had: i64, given: i64 },
    #[error(transparent)]
    Database(#[from] anyhow::Error),
}

/// What became of a reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    pub state: State,
    /// Why it was refused; empty for a reply kept.
    pub reasons: Vec<String>,
}

/// A request a desk took: what to write, and which reply it will be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    /// The reply's place among the request's, from 0: what the desk hands
    /// back with it, so a reply to a request someone else answered meanwhile
    /// is told apart.
    pub attempt: i64,
    pub template: String,
    pub request: Request,
}

/// The writers of this stand, and the one that writes.
#[derive(Clone, Default)]
pub struct Compiler {
    /// The Claude API, when the stand has a key.
    api: Option<Arc<Api>>,
}

impl std::fmt::Debug for Compiler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compiler").field("api", &self.api.is_some()).finish()
    }
}

impl Compiler {
    /// A compiler that writes with the API when it is given one.
    #[must_use]
    pub fn new(api: Option<Api>) -> Self {
        Self { api: api.map(Arc::new) }
    }

    /// Whether the stand can write material itself.
    #[must_use]
    pub const fn has_api(&self) -> bool {
        self.api.is_some()
    }

    /// The writer requests go to: the one chosen, when it can write; the
    /// API when nothing was chosen and there is a key; the desk otherwise.
    ///
    /// # Errors
    ///
    /// Fails when the database rejects the query.
    pub async fn chosen(&self, pool: &SqlitePool) -> Result<Kind> {
        let stored: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(SETTING)
            .fetch_optional(pool)
            .await
            .context("failed to read the chosen writer")?;
        Ok(match stored.as_deref().map(Kind::parse).transpose()? {
            Some(Kind::Api) | None if self.has_api() => Kind::Api,
            Some(Kind::Desk | Kind::Api) | None => Kind::Desk,
        })
    }

    /// Chooses the writer. Choosing the API sets it to the requests already
    /// waiting.
    ///
    /// # Errors
    ///
    /// [`Refused::NoKey`] for the API on a stand without a key.
    pub async fn choose(&self, pool: &SqlitePool, kind: Kind) -> Result<(), Refused> {
        if kind == Kind::Api && !self.has_api() {
            return Err(Refused::NoKey);
        }
        sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
            .bind(SETTING)
            .bind(kind.as_str())
            .execute(pool)
            .await
            .context("failed to keep the chosen writer")?;
        if kind == Kind::Api {
            self.start_waiting(pool).await?;
        }
        Ok(())
    }

    /// Asks for material of a template, written from the learner model as it
    /// stands. While one of that template is waiting or being written, the
    /// answer is that one: a second would be written from the same slice.
    ///
    /// # Errors
    ///
    /// [`Refused`] for a template that does not exist and a learner model a
    /// story cannot be written from.
    pub async fn ask(&self, pool: &SqlitePool, name: &str, now: DateTime<Utc>) -> Result<i64, Refused> {
        let template = Template::newest(name).ok_or_else(|| Refused::NoTemplate(name.to_string()))?;
        let making: Option<i64> = sqlx::query_scalar("SELECT id FROM material WHERE template = ? AND state IN ('waiting', 'compiling') ORDER BY id LIMIT 1")
            .bind(name)
            .fetch_optional(pool)
            .await
            .context("failed to look for material in the making")?;
        if let Some(id) = making {
            return Ok(id);
        }
        let slice = slice::take(pool, now).await?;
        let id: i64 = sqlx::query_scalar("INSERT INTO material (template, version, asked_at, state, slice) VALUES (?, ?, ?, 'waiting', ?) RETURNING id")
            .bind(template.name)
            .bind(i64::from(template.version))
            .bind(now.to_rfc3339())
            .bind(serde_json::to_string(&slice).context("failed to write the slice")?)
            .fetch_one(pool)
            .await
            .context("failed to keep a request for material")?;
        if self.chosen(pool).await? == Kind::Api {
            self.start(pool, id);
        }
        Ok(id)
    }

    /// Sets the API to every request waiting: what a stand does as it starts,
    /// and when the API is chosen.
    ///
    /// # Errors
    ///
    /// Fails when the database rejects the query.
    pub async fn start_waiting(&self, pool: &SqlitePool) -> Result<usize> {
        if self.chosen(pool).await? != Kind::Api {
            return Ok(0);
        }
        let waiting: Vec<i64> = sqlx::query_scalar("SELECT id FROM material WHERE state = 'waiting' ORDER BY id")
            .fetch_all(pool)
            .await
            .context("failed to read the requests waiting")?;
        for &id in &waiting {
            self.start(pool, id);
        }
        Ok(waiting.len())
    }

    /// Writes a request with the API in the background.
    fn start(&self, pool: &SqlitePool, id: i64) {
        let Some(api) = self.api.clone() else { return };
        let pool = pool.clone();
        tokio::spawn(async move {
            if let Err(error) = write(api.as_ref(), &pool, id).await {
                tracing::error!(id, error = format!("{error:#}"), "material could not be written");
            }
        });
    }
}

/// Writes a request with a writer on the stand, reply after reply, until one
/// passes or the request fails: what the API does in the background, and
/// what a test does with a writer of its own.
///
/// # Errors
///
/// Fails when the database rejects a statement; a writer that fails fails
/// the request, which says why.
pub async fn write(provider: &impl Provider, pool: &SqlitePool, id: i64) -> Result<()> {
    loop {
        let now = Utc::now();
        let claimed = sqlx::query("UPDATE material SET state = 'compiling', claimed_at = ? WHERE id = ? AND state = 'waiting'")
            .bind(now.to_rfc3339())
            .bind(id)
            .execute(pool)
            .await
            .context("failed to take a request")?
            .rows_affected();
        if claimed == 0 {
            // Someone else has it, or it was set aside.
            return Ok(());
        }
        let (attempt, request) = request(pool, id).await?;
        let reply = match provider.write(&request).await {
            Ok(reply) => reply,
            Err(failure) => {
                fail(pool, id, &failure.to_string()).await?;
                return Ok(());
            }
        };
        match give(pool, id, attempt, provider.kind(), &reply, Utc::now()).await {
            Ok(given) if given.state == State::Waiting => {}
            Ok(_) | Err(GiveError::Closed { .. } | GiveError::Stale { .. } | GiveError::NotFound(_)) => return Ok(()),
            Err(GiveError::Database(error)) => return Err(error),
        }
    }
}

/// Marks a request failed, in words the learner reads.
async fn fail(pool: &SqlitePool, id: i64, error: &str) -> Result<()> {
    sqlx::query("UPDATE material SET state = 'failed', error = ?, claimed_at = NULL WHERE id = ? AND state IN ('waiting', 'compiling')")
        .bind(error)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to mark material failed")?;
    Ok(())
}

/// What a writer is asked for a request, and which reply it will be: the
/// template's prompt filled from the slice, and after a refusal the retry
/// with the reply refused and the reasons.
///
/// # Errors
///
/// Fails when the request does not exist, names a template the binary does
/// not carry, or the database rejects a query.
pub async fn request(pool: &SqlitePool, id: i64) -> Result<(i64, Request)> {
    let row = sqlx::query("SELECT template, version, slice FROM material WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .context("failed to read a request for material")?
        .with_context(|| format!("there is no material {id}"))?;
    let name: String = row.get("template");
    let version = u32::try_from(row.get::<i64, _>("version")).context("a template version out of range")?;
    let template = Template::of(&name, version).with_context(|| format!("this hilvan does not carry template {name} {version}"))?;
    let slice: Slice = serde_json::from_str(row.get("slice")).context("a request's slice is not one")?;
    let prompts = template.prompts()?;
    let prompt = template::fill(prompts.prompt.trim(), &values(&slice))?;

    let last = sqlx::query("SELECT position, reply, refused FROM compilation WHERE material_id = ? ORDER BY position DESC LIMIT 1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .context("failed to read the replies to a request")?;
    let (attempt, prompt) = match last {
        None => (0, prompt),
        Some(row) => {
            let reply: String = row.get("reply");
            let previous = serde_json::from_str::<Value>(&reply)
                .ok()
                .and_then(|value| serde_json::to_string_pretty(&value).ok())
                .unwrap_or(reply);
            let reasons = row
                .get::<Option<String>, _>("refused")
                .unwrap_or_default()
                .lines()
                .map(|reason| format!("- {reason}"))
                .collect::<Vec<_>>()
                .join("\n");
            let filled = template::fill(
                prompts.retry.trim(),
                &HashMap::from([("prompt", prompt), ("previous", previous), ("reasons", reasons)]),
            )?;
            (row.get::<i64, _>("position") + 1, filled)
        }
    };
    Ok((
        attempt,
        Request {
            model: MODEL.to_string(),
            system: prompts.system.trim().to_string(),
            prompt,
            schema: schema(&name)?,
        },
    ))
}

/// The JSON Schema of a template's material.
fn schema(name: &str) -> Result<Value> {
    match name {
        STORY => Ok(story::schema()),
        other => anyhow::bail!("no material has the shape of {other:?}"),
    }
}

/// Checks a reply to a template against its slice, and gives the body to
/// keep.
fn check(name: &str, slice: &Slice, output: &Value) -> Result<Value, Vec<String>> {
    match name {
        STORY => story::check(slice, output).map(|story| serde_json::to_value(story).unwrap_or(Value::Null)),
        other => Err(vec![format!("no material has the shape of {other:?}")]),
    }
}

/// What the template's placeholders are filled with.
fn values(slice: &Slice) -> HashMap<&'static str, String> {
    let candidates = slice
        .candidates
        .iter()
        .map(|candidate| match &candidate.gloss {
            Some(gloss) => format!("- {} - {gloss}", candidate.lemma),
            None => format!("- {}", candidate.lemma),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let formulas = if slice.formulas.is_empty() {
        "(none begun yet: keep to the simplest sentences)".to_string()
    } else {
        slice
            .formulas
            .iter()
            .map(|formula| match &formula.example {
                Some(example) => format!("- {}: {} - {} (for example: {example})", formula.id, formula.name, formula.pattern),
                None => format!("- {}: {} - {}", formula.id, formula.name, formula.pattern),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let recent = if slice.recent.is_empty() {
        "(none yet)".to_string()
    } else {
        slice.recent.iter().map(|title| format!("- {title}")).collect::<Vec<_>>().join("\n")
    };
    HashMap::from([
        ("recent", recent),
        ("native", slice.native.name.clone()),
        ("target", slice.target.name.clone()),
        ("known_count", slice.known.len().to_string()),
        ("known", slice.known.join(", ")),
        ("new_count", story::NEW_WORDS.to_string()),
        ("candidates", candidates),
        ("formulas", formulas),
        ("sentences_min", story::SENTENCES.start().to_string()),
        ("sentences_max", story::SENTENCES.end().to_string()),
        ("questions_min", story::QUESTIONS.start().to_string()),
        ("questions_max", story::QUESTIONS.end().to_string()),
    ])
}

/// Takes a reply to a request: keeps it with what it cost, checks it
/// against the request's slice, and moves the request on - ready, waiting
/// for the next reply, or failed after [`ATTEMPTS`] refused. The one way a
/// reply comes in, from the API on the stand and from a desk alike.
///
/// # Errors
///
/// [`GiveError`] for a request that does not exist, takes no reply any more,
/// or has had another reply in this one's place.
pub async fn give(pool: &SqlitePool, id: i64, attempt: i64, provider: Kind, reply: &Reply, now: DateTime<Utc>) -> Result<Given, GiveError> {
    let mut tx = pool.begin().await.context("failed to open a transaction")?;
    let row = sqlx::query(
        "SELECT m.state, m.template, m.slice, (SELECT count(*) FROM compilation c WHERE c.material_id = m.id) AS had
         FROM material m WHERE m.id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to read a request for material")?
    .ok_or(GiveError::NotFound(id))?;
    let state = State::parse(row.get("state"))?;
    if !matches!(state, State::Waiting | State::Compiling) {
        return Err(GiveError::Closed { id, state: state.as_str() });
    }
    let had: i64 = row.get("had");
    if had != attempt {
        return Err(GiveError::Stale { id, had, given: attempt });
    }
    let name: String = row.get("template");
    let slice: Slice = serde_json::from_str(row.get("slice")).context("a request's slice is not one")?;
    let checked = if reply.output.is_null() {
        Err(vec![reply.note.clone().unwrap_or_else(|| "the writer wrote nothing".to_string())])
    } else {
        check(&name, &slice, &reply.output)
    };

    sqlx::query(
        "INSERT INTO compilation (material_id, position, provider, model, at, input_tokens, output_tokens,
                                  cache_write_tokens, cache_read_tokens, cost_micros, reply, refused)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(attempt)
    .bind(provider.as_str())
    .bind(&reply.model)
    .bind(now.to_rfc3339())
    .bind(reply.usage.input)
    .bind(reply.usage.output)
    .bind(reply.usage.cache_write)
    .bind(reply.usage.cache_read)
    // What a subscription paid for is tokens without money, whatever the
    // desk reports it would have cost.
    .bind(if provider == Kind::Desk { None } else { reply.cost_micros })
    .bind(serde_json::to_string(&reply.output).context("failed to write a reply")?)
    .bind(checked.as_ref().err().map(|reasons| reasons.join("\n")))
    .execute(&mut *tx)
    .await
    .context("failed to keep a reply")?;

    let given = match checked {
        Ok(body) => {
            sqlx::query("UPDATE material SET state = 'ready', body = ?, built_at = ?, claimed_at = NULL, error = NULL WHERE id = ?")
                .bind(serde_json::to_string(&body).context("failed to write material")?)
                .bind(now.to_rfc3339())
                .bind(id)
                .execute(&mut *tx)
                .await
                .context("failed to keep material")?;
            Given {
                state: State::Ready,
                reasons: Vec::new(),
            }
        }
        Err(reasons) if attempt + 1 >= ATTEMPTS => {
            let error = format!(
                "the writer strayed from your words {ATTEMPTS} times; the last time: {}",
                reasons.first().map_or("no reason given", String::as_str)
            );
            sqlx::query("UPDATE material SET state = 'failed', error = ?, claimed_at = NULL WHERE id = ?")
                .bind(error)
                .bind(id)
                .execute(&mut *tx)
                .await
                .context("failed to mark material failed")?;
            Given { state: State::Failed, reasons }
        }
        Err(reasons) => {
            sqlx::query("UPDATE material SET state = 'waiting', claimed_at = NULL WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await
                .context("failed to put a request back")?;
            Given {
                state: State::Waiting,
                reasons,
            }
        }
    };
    tx.commit().await.context("failed to commit a reply")?;
    Ok(given)
}

/// Hands a desk the oldest request waiting - or one another desk took and
/// let go quiet - and holds it for this one for [`CLAIM`]. `None` when there
/// is nothing to write.
///
/// # Errors
///
/// [`Refused::NotDesk`] while the stand writes with the API: a desk is not
/// what writes then.
pub async fn take(compiler: &Compiler, pool: &SqlitePool, now: DateTime<Utc>) -> Result<Option<Order>, Refused> {
    if compiler.chosen(pool).await? != Kind::Desk {
        return Err(Refused::NotDesk);
    }
    let id: Option<i64> = sqlx::query_scalar(
        "UPDATE material SET state = 'compiling', claimed_at = ?
         WHERE id = (SELECT id FROM material
                     WHERE state = 'waiting' OR (state = 'compiling' AND claimed_at < ?)
                     ORDER BY id LIMIT 1)
         RETURNING id",
    )
    .bind(now.to_rfc3339())
    .bind((now - CLAIM).to_rfc3339())
    .fetch_optional(pool)
    .await
    .context("failed to take a request")?;
    let Some(id) = id else { return Ok(None) };
    let template: String = sqlx::query_scalar("SELECT template FROM material WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await
        .context("failed to read a request")?;
    let (attempt, request) = request(pool, id).await?;
    Ok(Some(Order {
        id,
        attempt,
        template,
        request,
    }))
}

/// Puts a request a desk could not write back to wait, with nothing kept.
///
/// # Errors
///
/// Fails when the database rejects the statement.
pub async fn release(pool: &SqlitePool, id: i64) -> Result<()> {
    sqlx::query("UPDATE material SET state = 'waiting', claimed_at = NULL WHERE id = ? AND state = 'compiling'")
        .bind(id)
        .execute(pool)
        .await
        .context("failed to put a request back")?;
    Ok(())
}

/// Puts the requests that were being written when the server stopped back
/// to wait: the API's writing stopped with it, and a desk still writing one
/// finds it again by its number.
///
/// # Errors
///
/// Fails when the database rejects the statement.
pub async fn resume(pool: &SqlitePool) -> Result<u64> {
    Ok(
        sqlx::query("UPDATE material SET state = 'waiting', claimed_at = NULL WHERE state = 'compiling'")
            .execute(pool)
            .await
            .context("failed to put the requests in the making back")?
            .rows_affected(),
    )
}

/// What a material cost: every reply it took, the refused ones too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Cost {
    pub tokens: Usage,
    /// Millionths of a dollar, of the replies the API wrote at a known price.
    pub micros: i64,
    /// Whether some of it the learner's subscription paid for: tokens
    /// without money.
    pub subscription: bool,
    /// Whether some reply came from a model with no known price: its money
    /// is not in [`Cost::micros`].
    pub unpriced: bool,
}

/// A material as the list shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub id: i64,
    pub template: String,
    pub version: u32,
    pub state: State,
    pub asked_at: DateTime<Utc>,
    pub built_at: Option<DateTime<Utc>>,
    pub title: Option<String>,
    pub new_words: Vec<String>,
    pub error: Option<String>,
    /// Replies written so far.
    pub attempts: i64,
    pub cost: Cost,
    /// The text an accepted story became.
    pub text_id: Option<i64>,
}

/// A new word as the learner reads it before deciding.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    pub word: String,
    /// What it means in the story, as the writer says.
    pub meaning: String,
    /// What the pack's glossary says it means, when it says.
    pub gloss: Option<String>,
}

/// A story as the learner reads it.
#[derive(Debug, Clone, Serialize)]
pub struct StoryView {
    pub title: String,
    pub paragraphs: Vec<Vec<story::Line>>,
    pub new_words: Vec<Shown>,
    pub questions: Vec<story::Question>,
    /// The formulas it is built on, by name.
    pub formulas: Vec<String>,
}

/// One material whole.
#[derive(Debug, Clone, Serialize)]
pub struct Material {
    #[serde(flatten)]
    pub summary: Summary,
    pub story: Option<StoryView>,
    /// The model the kept reply came from.
    pub model: Option<String>,
    /// Which writer wrote it.
    pub provider: Option<Kind>,
    /// Why the replies before it were refused, the first first.
    pub refused: Vec<String>,
    /// How many words were in hand when it was asked for.
    pub known: usize,
}

/// The compiler as the learner's screen shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Writer {
    /// Who writes.
    pub provider: Kind,
    /// Whether the stand has a key of its own.
    pub api: bool,
    pub model: &'static str,
}

/// What the list of materials answers.
#[derive(Debug, Clone, Serialize)]
pub struct Materials {
    pub compiler: Writer,
    pub materials: Vec<Summary>,
}

/// Every material but those set aside, the newest first, with who writes.
///
/// # Errors
///
/// Fails when the database rejects a query.
pub async fn list(compiler: &Compiler, pool: &SqlitePool) -> Result<Materials> {
    let rows = sqlx::query("SELECT * FROM material WHERE state != 'dismissed' ORDER BY id DESC LIMIT ?")
        .bind(LISTED)
        .fetch_all(pool)
        .await
        .context("failed to read the materials")?;
    let costs = costs(pool, None).await?;
    let mut materials = Vec::with_capacity(rows.len());
    for row in &rows {
        materials.push(summary(row, &costs)?);
    }
    Ok(Materials {
        compiler: Writer {
            provider: compiler.chosen(pool).await?,
            api: compiler.has_api(),
            model: MODEL,
        },
        materials,
    })
}

/// One material whole.
///
/// # Errors
///
/// [`Refused::NotFound`] for no such material.
pub async fn read(pool: &SqlitePool, id: i64) -> Result<Material, Refused> {
    let row = sqlx::query("SELECT * FROM material WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .context("failed to read a material")?
        .ok_or(Refused::NotFound(id))?;
    let costs = costs(pool, Some(id)).await?;
    let summary = summary(&row, &costs)?;
    let slice: Slice = serde_json::from_str(row.get("slice")).context("a request's slice is not one")?;
    let story = row
        .get::<Option<String>, _>("body")
        .map(|body| serde_json::from_str::<Story>(&body))
        .transpose()
        .context("a material's story is not one")?
        .map(|story| view(&slice, &story));
    let replies = sqlx::query("SELECT provider, model, refused FROM compilation WHERE material_id = ? ORDER BY position")
        .bind(id)
        .fetch_all(pool)
        .await
        .context("failed to read the replies to a material")?;
    let mut refused = Vec::new();
    let mut kept = None;
    for reply in &replies {
        match reply.get::<Option<String>, _>("refused") {
            Some(reasons) => refused.push(reasons),
            None => kept = Some((reply.get::<String, _>("model"), Kind::parse(reply.get("provider"))?)),
        }
    }
    Ok(Material {
        summary,
        story,
        model: kept.as_ref().map(|(model, _)| model.clone()),
        provider: kept.map(|(_, provider)| provider),
        refused,
        known: slice.known.len(),
    })
}

/// A story as the learner reads it, its new words marked and glossed.
fn view(slice: &Slice, story: &Story) -> StoryView {
    let gloss = |word: &str| {
        slice
            .candidates
            .iter()
            .find(|candidate| candidate.lemma.eq_ignore_ascii_case(word))
            .and_then(|candidate| candidate.gloss.clone())
    };
    StoryView {
        title: story.title.clone(),
        paragraphs: story::marked(story, &slice.target.code),
        new_words: story
            .new_words
            .iter()
            .map(|new| Shown {
                word: new.word.clone(),
                meaning: new.meaning.clone(),
                gloss: gloss(&new.word),
            })
            .collect(),
        questions: story.questions.clone(),
        formulas: story
            .formulas
            .iter()
            .map(|id| {
                slice
                    .formulas
                    .iter()
                    .find(|formula| &formula.id == id)
                    .map_or_else(|| id.clone(), |formula| formula.name.clone())
            })
            .collect(),
    }
}

fn summary(row: &sqlx::sqlite::SqliteRow, costs: &HashMap<i64, (i64, Cost)>) -> Result<Summary> {
    let id: i64 = row.get("id");
    let stamp = |column: &str| -> Result<Option<DateTime<Utc>>> {
        row.get::<Option<String>, _>(column)
            .map(|at| DateTime::parse_from_rfc3339(&at).map(|at| at.with_timezone(&Utc)))
            .transpose()
            .with_context(|| format!("material {id} has a {column} that is no moment"))
    };
    let story = row
        .get::<Option<String>, _>("body")
        .map(|body| serde_json::from_str::<Story>(&body))
        .transpose()
        .context("a material's story is not one")?;
    let (attempts, cost) = costs.get(&id).copied().unwrap_or_default();
    Ok(Summary {
        id,
        template: row.get("template"),
        version: u32::try_from(row.get::<i64, _>("version")).unwrap_or(0),
        state: State::parse(row.get("state"))?,
        asked_at: stamp("asked_at")?.with_context(|| format!("material {id} was never asked for"))?,
        built_at: stamp("built_at")?,
        title: story.as_ref().map(|story| story.title.clone()),
        new_words: story.map(|story| story.new_words.into_iter().map(|new| new.word).collect()).unwrap_or_default(),
        error: row.get("error"),
        attempts,
        cost,
        text_id: row.get("text_id"),
    })
}

/// What each material's replies cost, with how many there were: of one
/// material, or of all.
async fn costs(pool: &SqlitePool, id: Option<i64>) -> Result<HashMap<i64, (i64, Cost)>> {
    let rows = sqlx::query(
        "SELECT material_id, count(*) AS replies,
                sum(input_tokens) AS input, sum(output_tokens) AS output,
                sum(cache_write_tokens) AS cache_write, sum(cache_read_tokens) AS cache_read,
                coalesce(sum(cost_micros), 0) AS micros,
                max(provider = 'desk') AS subscription,
                max(provider = 'api' AND cost_micros IS NULL) AS unpriced
         FROM compilation WHERE ? IS NULL OR material_id = ?
         GROUP BY material_id",
    )
    .bind(id)
    .bind(id)
    .fetch_all(pool)
    .await
    .context("failed to read what materials cost")?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.get::<i64, _>("material_id"),
                (
                    row.get("replies"),
                    Cost {
                        tokens: Usage {
                            input: row.get("input"),
                            output: row.get("output"),
                            cache_write: row.get("cache_write"),
                            cache_read: row.get("cache_read"),
                        },
                        micros: row.get("micros"),
                        subscription: row.get("subscription"),
                        unpriced: row.get("unpriced"),
                    },
                ),
            )
        })
        .collect())
}

/// What an accepted story became.
#[derive(Debug, Clone, Serialize)]
pub struct Accepted {
    /// The text of the reader it is now.
    pub text_id: i64,
    /// The new words put into the deck.
    pub picked: Vec<String>,
}

/// Accepts a ready material: the story becomes a text of the reader, and
/// each new word goes into the deck from the first sentence it stands in -
/// as a word taken in the reader does, to be asked in that sentence.
///
/// # Errors
///
/// [`Refused::NotFound`] and [`Refused::NotReady`] for a material that is
/// not there to accept.
pub async fn accept(pool: &SqlitePool, library: &Library, id: i64, now: DateTime<Utc>) -> Result<Accepted, Refused> {
    let row = sqlx::query("UPDATE material SET state = 'accepted', decided_at = ? WHERE id = ? AND state = 'ready' RETURNING body, slice")
        .bind(now.to_rfc3339())
        .bind(id)
        .fetch_optional(pool)
        .await
        .context("failed to accept a material")?;
    let Some(row) = row else {
        let state: Option<String> = sqlx::query_scalar("SELECT state FROM material WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await
            .context("failed to read a material")?;
        return Err(if state.is_some() { Refused::NotReady(id) } else { Refused::NotFound(id) });
    };
    match settle(pool, library, id, &row, now).await {
        Ok(accepted) => Ok(accepted),
        Err(error) => {
            // Ready again, to be accepted when what stopped it is gone.
            sqlx::query("UPDATE material SET state = 'ready', decided_at = NULL WHERE id = ?")
                .bind(id)
                .execute(pool)
                .await
                .context("failed to put a material back")?;
            Err(error)
        }
    }
}

async fn settle(pool: &SqlitePool, library: &Library, id: i64, row: &sqlx::sqlite::SqliteRow, now: DateTime<Utc>) -> Result<Accepted, Refused> {
    let body: Option<String> = row.get("body");
    let story: Story = serde_json::from_str(&body.context("a ready material has no story")?).context("a material's story is not one")?;
    let slice: Slice = serde_json::from_str(row.get("slice")).context("a request's slice is not one")?;
    let language = slice.target.code.as_str();
    let text = reading::add(
        pool,
        library,
        &Addition {
            title: Some(story.title.clone()),
            // The story and its questions: the text the check read.
            body: story.text(),
            format: Some(Format::Plain),
        },
        now,
    )
    .await?;

    // The text's sentences open with the story's, cut the same way: the
    // marks of the one stand in the other. The questions follow.
    let sentences: Vec<(i64, String)> =
        sqlx::query_as("SELECT s.id, s.text FROM text_sentence ts JOIN sentence s ON s.id = ts.sentence_id WHERE ts.text_id = ? ORDER BY ts.position")
            .bind(text.id)
            .fetch_all(pool)
            .await
            .context("failed to read the sentences of a story")?;
    let lines: Vec<story::Line> = story::marked(&story, language).into_iter().flatten().collect();
    let new_ids = story.new_ids(language);
    let mut picked = Vec::new();
    for (word, id) in new_ids.iter().enumerate() {
        let found = lines.iter().zip(&sentences).find_map(|(line, (sentence, text))| {
            let mark = line.marks.iter().find(|mark| mark.word == word)?;
            (line.text == *text).then_some((*sentence, mark.start))
        });
        let Some((sentence, start)) = found else {
            tracing::warn!(word = id, "a new word of a story was not found in its text, and was not put into the deck");
            continue;
        };
        match words::pick(pool, id, sentence, i64::from(start), now).await {
            Ok(()) => picked.push(id.clone()),
            Err(error) => tracing::warn!(word = id, %error, "a new word of a story could not be put into the deck"),
        }
    }
    sqlx::query("UPDATE material SET text_id = ? WHERE id = ?")
        .bind(text.id)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to tie a story to its text")?;
    Ok(Accepted { text_id: text.id, picked })
}

/// Sets a material aside: a request still waiting is called off, a story is
/// not taken. Its replies stay, with what they cost.
///
/// # Errors
///
/// [`Refused::Accepted`] for a story already taken - it is a text now, and
/// goes from the reader - and [`Refused::NotFound`] for no such material.
pub async fn dismiss(pool: &SqlitePool, id: i64, now: DateTime<Utc>) -> Result<(), Refused> {
    let state: Option<String> = sqlx::query_scalar("SELECT state FROM material WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .context("failed to read a material")?;
    match state.as_deref().map(State::parse).transpose()? {
        None => Err(Refused::NotFound(id)),
        Some(State::Accepted) => Err(Refused::Accepted(id)),
        Some(_) => {
            sqlx::query("UPDATE material SET state = 'dismissed', decided_at = ?, claimed_at = NULL WHERE id = ?")
                .bind(now.to_rfc3339())
                .bind(id)
                .execute(pool)
                .await
                .context("failed to set a material aside")?;
            Ok(())
        }
    }
}

/// The compiler as health reports it.
#[derive(Debug, Clone, Serialize)]
pub struct Health {
    pub provider: Kind,
    pub api: bool,
    pub model: &'static str,
    /// Requests waiting for a writer or being written.
    pub waiting: i64,
    /// What this calendar month's replies took.
    pub month: Month,
}

/// What a month's replies took.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Month {
    /// Materials written to, ready or not.
    pub materials: i64,
    pub replies: i64,
    pub tokens: Usage,
    /// Millionths of a dollar the API was paid.
    pub micros: i64,
}

/// The compiler as health reports it, the month counted from its first day
/// (UTC).
///
/// # Errors
///
/// Fails when the database rejects a query.
pub async fn health(compiler: &Compiler, pool: &SqlitePool, now: DateTime<Utc>) -> Result<Health> {
    let first = Utc
        .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
        .single()
        .context("a month without a first day")?;
    let row = sqlx::query(
        "SELECT count(DISTINCT material_id) AS materials, count(*) AS replies,
                coalesce(sum(input_tokens), 0) AS input, coalesce(sum(output_tokens), 0) AS output,
                coalesce(sum(cache_write_tokens), 0) AS cache_write, coalesce(sum(cache_read_tokens), 0) AS cache_read,
                coalesce(sum(cost_micros), 0) AS micros
         FROM compilation WHERE at >= ?",
    )
    .bind(first.to_rfc3339())
    .fetch_one(pool)
    .await
    .context("failed to read what the month's material took")?;
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM material WHERE state IN ('waiting', 'compiling')")
        .fetch_one(pool)
        .await
        .context("failed to count the requests waiting")?;
    Ok(Health {
        provider: compiler.chosen(pool).await?,
        api: compiler.has_api(),
        model: MODEL,
        waiting,
        month: Month {
            materials: row.get("materials"),
            replies: row.get("replies"),
            tokens: Usage {
                input: row.get("input"),
                output: row.get("output"),
                cache_write: row.get("cache_write"),
                cache_read: row.get("cache_read"),
            },
            micros: row.get("micros"),
        },
    })
}
