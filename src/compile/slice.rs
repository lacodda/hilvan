//! The slice of the learner model a material is compiled from.
//!
//! What the writer is shown, and what its reply is checked against: the
//! words in hand, the formulas begun, and the candidates for something new.
//! It is kept with the request whole, so a material is checked against what
//! its writer saw - not against a deck that moved while it was writing - and
//! can be made again from the same slice.

use std::collections::{HashMap, HashSet};

use anyhow::{Context as _, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::lexicon;
use crate::pack;

/// How many candidates for a new word the writer is offered: enough that a
/// story can be found among them, few enough that the commonest are the ones
/// it reaches for.
pub const CANDIDATES: usize = 20;

/// How many of the latest stories the writer is told of, and the words of
/// which are not offered again: a word a story brought waits for its card,
/// and until it opens would lead the candidates of every story after.
pub const RECENT: i64 = 10;

/// The fewest words in hand a story can be written in. Under it the writer
/// is not asked: no honest story is three dozen words long, and every reply
/// would be refused.
pub const MIN_KNOWN: usize = 60;

/// The learner model, as far as a writer of material needs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slice {
    /// When it was taken.
    pub as_of: DateTime<Utc>,
    /// The learner's own language, ISO 639-1, and its English name.
    pub native: Language,
    /// The language being learnt.
    pub target: Language,
    /// The lemmas in hand - held or being learnt - commonest first, as the
    /// lexicon writes them.
    pub known: Vec<String>,
    /// The formulas begun, in the pack's order.
    pub formulas: Vec<Formula>,
    /// What could be new, the words already in the deck first, then the
    /// commonest of the language the learner does not hold: words a story can
    /// be about, and none that a recent one brought.
    pub candidates: Vec<Candidate>,
    /// The titles of the latest stories written for the learner, the newest
    /// first: what the next one is not to be about again.
    #[serde(default)]
    pub recent: Vec<String>,
}

/// A language, by code and by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Language {
    pub code: String,
    pub name: String,
}

/// A formula the learner has begun.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formula {
    pub id: String,
    pub name: String,
    pub pattern: String,
    /// Its first worked example, in the language being learnt.
    pub example: Option<String>,
}

/// A word that could be new.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// As the lexicon writes it.
    pub lemma: String,
    /// What it means in the learner's own language, when a pack says.
    pub gloss: Option<String>,
    /// Whether it is in the deck already, met and waiting to open.
    pub waiting: bool,
}

/// Why no slice can be taken.
#[derive(Debug, thiserror::Error)]
pub enum Unready {
    #[error("load a pack first: material is written in the language a pack teaches")]
    NoPack,
    #[error("hilvan has no lexicon of {0} to check material with")]
    NoLexicon(String),
    #[error("a story needs at least {needed} words in hand, and {held} are: answer a few more days of cards, or go through the inventory")]
    TooFew { held: usize, needed: usize },
    #[error(transparent)]
    Database(#[from] anyhow::Error),
}

impl Slice {
    /// The word ids of the words in hand: what the check holds a reply to.
    #[must_use]
    pub fn known_ids(&self) -> HashSet<String> {
        self.known.iter().map(|lemma| pack::word_id(&self.target.code, lemma)).collect()
    }
}

/// Takes the slice of the learner model as it stands.
///
/// # Errors
///
/// [`Unready`] before a pack is loaded, for a language without a lexicon,
/// and for a learner with too few words in hand.
pub async fn take(pool: &SqlitePool, now: DateTime<Utc>) -> Result<Slice, Unready> {
    let row = sqlx::query(
        "SELECT p.native, p.target, n.name AS native_name, t.name AS target_name
         FROM pack p JOIN language n ON n.code = p.native JOIN language t ON t.code = p.target
         ORDER BY p.loaded_at, p.id LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .context("failed to read the languages of the packs")?
    .ok_or(Unready::NoPack)?;
    let native = Language {
        code: row.get("native"),
        name: row.get("native_name"),
    };
    let target = Language {
        code: row.get("target"),
        name: row.get("target_name"),
    };
    let lexicon = lexicon::of(&target.code).ok_or_else(|| Unready::NoLexicon(target.name.clone()))?;
    let prefix = format!("{}:", target.code);
    let lemma_of = |id: &str| id.strip_prefix(&prefix).map(str::to_string);
    let rank = |lemma: &str| lexicon.entry(lemma).map_or(u32::MAX, |entry| entry.rank);

    // The words in hand, and the words of the deck waiting to open.
    let rows = sqlx::query(
        "SELECT c.subject_id, c.state, EXISTS (SELECT 1 FROM met m WHERE m.word_id = c.subject_id) AS met
         FROM card c WHERE c.kind = 'word'",
    )
    .fetch_all(pool)
    .await
    .context("failed to read the words of the deck")?;
    let mut known: Vec<String> = Vec::new();
    let mut waiting: Vec<String> = Vec::new();
    let mut carded: HashSet<String> = HashSet::new();
    for row in rows {
        let id: String = row.get("subject_id");
        let Some(lemma) = lemma_of(&id) else { continue };
        // As the lexicon writes it - "I", "Monday" - where it has the word.
        let lemma = lexicon.entry(&lemma).map_or(lemma, |entry| entry.lemma.clone());
        carded.insert(lemma.to_lowercase());
        match row.get::<&str, _>("state") {
            "sewn" | "basted" => known.push(lemma),
            _ if row.get::<bool, _>("met") && lexicon.entry(&lemma).is_some() => waiting.push(lemma),
            _ => {}
        }
    }
    if known.len() < MIN_KNOWN {
        return Err(Unready::TooFew {
            held: known.len(),
            needed: MIN_KNOWN,
        });
    }
    let order = |words: &mut Vec<String>| words.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
    order(&mut known);
    order(&mut waiting);

    let glosses = glosses(pool, &native.code).await?;
    let gloss = |lemma: &str| glosses.get(&pack::word_id(&target.code, lemma)).cloned();

    // A word of grammar - "whether" - is learnt from a formula and from its
    // card, not from a plot.
    let brought = brought(pool).await?;
    let tells = |lemma: &str| !lexicon.is_function_word(lemma) && !brought.contains(&lemma.to_lowercase());
    let mut candidates: Vec<Candidate> = waiting
        .iter()
        .filter(|lemma| tells(lemma))
        .take(CANDIDATES)
        .map(|lemma| Candidate {
            lemma: lemma.clone(),
            gloss: gloss(lemma),
            waiting: true,
        })
        .collect();
    for entry in lexicon.entries() {
        if candidates.len() >= CANDIDATES {
            break;
        }
        // A word with a card is in hand or in the deck already; one the
        // lexicon cannot read in a sentence is no candidate for a story.
        if carded.contains(&entry.lemma.to_lowercase()) || entry.lemma.chars().count() < 2 || !tells(&entry.lemma) {
            continue;
        }
        candidates.push(Candidate {
            lemma: entry.lemma.clone(),
            gloss: gloss(&entry.lemma),
            waiting: false,
        });
    }

    let formulas = formulas(pool, &target.code).await?;
    // Asked twice from the same deck, a writer tells the same story twice.
    let recent: Vec<String> = sqlx::query_scalar(
        "SELECT json_extract(body, '$.title') FROM material
         WHERE body IS NOT NULL AND json_extract(body, '$.title') IS NOT NULL ORDER BY id DESC LIMIT ?",
    )
    .bind(RECENT)
    .fetch_all(pool)
    .await
    .context("failed to read the latest stories")?;

    Ok(Slice {
        as_of: now,
        native,
        target,
        known,
        formulas,
        candidates,
        recent,
    })
}

/// The words the latest stories brought, lowercase: as new, whether or not
/// the learner took them.
async fn brought(pool: &SqlitePool) -> Result<HashSet<String>> {
    let words: Vec<String> = sqlx::query_scalar(
        "SELECT lower(json_extract(new.value, '$.word'))
         FROM (SELECT body FROM material WHERE body IS NOT NULL ORDER BY id DESC LIMIT ?) AS story,
              json_each(story.body, '$.new_words') AS new
         WHERE json_extract(new.value, '$.word') IS NOT NULL",
    )
    .bind(RECENT)
    .fetch_all(pool)
    .await
    .context("failed to read the words the latest stories brought")?;
    Ok(words.into_iter().collect())
}

/// What the words mean in the learner's own language, by word id: a pack's
/// own word in the sense its sentences use, its glossary otherwise.
async fn glosses(pool: &SqlitePool, native: &str) -> Result<HashMap<String, String>> {
    let mut glosses = HashMap::new();
    // The pack's words come last and win.
    for (id, text) in sqlx::query_as::<_, (String, String)>(
        "SELECT g.word_id, g.text FROM gloss g JOIN pack p ON p.id = g.pack_id WHERE p.native = ?
         UNION ALL
         SELECT w.id, w.gloss FROM word w JOIN pack p ON p.id = w.pack_id WHERE p.native = ?",
    )
    .bind(native)
    .bind(native)
    .fetch_all(pool)
    .await
    .context("failed to read what the words mean")?
    {
        glosses.insert(id, text);
    }
    Ok(glosses)
}

/// The formulas begun in a language, in the pack's order, each with its
/// first worked example.
async fn formulas(pool: &SqlitePool, target: &str) -> Result<Vec<Formula>> {
    Ok(sqlx::query(
        "SELECT f.id, f.name, f.pattern,
                (SELECT s.text FROM formula_sentence fs JOIN sentence s ON s.id = fs.sentence_id
                 WHERE fs.formula_id = f.id ORDER BY fs.position LIMIT 1) AS example
         FROM card c JOIN formula f ON f.id = c.subject_id
         WHERE c.kind = 'formula' AND c.state != 'new' AND f.target = ?
         ORDER BY f.position, f.id",
    )
    .bind(target)
    .fetch_all(pool)
    .await
    .context("failed to read the formulas begun")?
    .into_iter()
    .map(|row| Formula {
        id: row.get("id"),
        name: row.get("name"),
        pattern: row.get("pattern"),
        example: row.get("example"),
    })
    .collect())
}
