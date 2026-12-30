//! The inventory: starting from what the learner already knows.
//!
//! A learner who arrives with a few years of school English knows hundreds of
//! the commonest words already, and a deck that opens "house" as new in its
//! third week spends a sitting on nothing. The inventory walks the commonest
//! words of the language being learnt, commonest first, and asks one thing of
//! each: do you know it? A yes is a declared answer on the word's card - sewn
//! at once, and checked when a sentence brings the word (see
//! [`crate::scheduling::Source`]). A no is kept as well, so the run never
//! asks it again. A thousand words is an evening.
//!
//! A learner who goes through a thousand words at a thumb's rhythm says yes
//! to some they only half know, and nothing in a yes tells which. So the run
//! asks a word that is not one now and then - "strelve", spelt and said as
//! the language does and in no dictionary of it. How often those are known
//! is how often the learner says yes to a guess, and that corrects what is
//! told of the rest: see [`Trust`]. This is how the Yes/No tests of
//! vocabulary have measured since Meara and Buxton, 1987.

use std::collections::{HashMap, HashSet, VecDeque};

use anyhow::{Context as _, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::lexicon::{self, LEVELS, MadeUp};
use crate::pack::{self, word_id};
use crate::study;

/// How far down the frequency list the inventory goes: the last level. Past
/// it a word is a matter for the reader, not for placing a learner.
pub const REACH: u32 = LEVELS[LEVELS.len() - 1];

/// How many words one read of the run hands out: enough for the screen to
/// stay a few dozen ahead of the learner's thumb.
pub const BATCH: usize = 50;

/// How far past its place a made-up word may still be asked. Its neighbours
/// all behind the learner, it is not asked at all: a screen of nothing but
/// made-up words would be a screen that explains itself.
const NEAR: u32 = 15;

/// How many made-up words have to be asked before anything is said of them:
/// one yes in three is a slip of the thumb, one in ten a habit.
pub const ENOUGH: i64 = 10;

/// A word the run asks about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// `en:house`: what the answer is sent back under.
    pub word: String,
    /// As written: "house", "I", "Monday".
    pub lemma: String,
    /// How it sounds, IPA, when the lexicon has it. The inventory shows it
    /// rather than saying the word: a word outside the material is not sent
    /// to a paid voice a thousand times in an evening.
    pub ipa: Option<String>,
    /// Its place in the frequency list, 1 for the commonest.
    pub rank: u32,
    /// What it means, by the glossary of the pack. Shown once the word is
    /// answered, never before: a meaning on the screen turns "do I know
    /// this?" into "do I recognise the translation?".
    pub gloss: Option<String>,
    /// Whether it is made up. Told to the screen so that it can say so once
    /// the word is answered, and - as the meaning - never before.
    pub made_up: bool,
}

impl Item {
    fn made_up(word: String, one: &MadeUp) -> Self {
        Self {
            word,
            lemma: one.word.clone(),
            ipa: Some(one.ipa.clone()),
            rank: one.place,
            gloss: None,
            made_up: true,
        }
    }
}

/// How far "I know it" can be trusted, by the words that are not words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Trust {
    /// Made-up words asked.
    pub asked: i64,
    /// Those of them the learner said they know.
    pub claimed: i64,
    /// The share of "I know it" said of real words that is likely a guess,
    /// from 0 to 1; `None` before [`ENOUGH`] made-up words are asked.
    pub guessed: Option<f64>,
}

impl Trust {
    /// What the answers say: `known` real words of `answered`, `claimed`
    /// made-up ones of `asked`.
    ///
    /// The learner holds a share of the words, and says yes to a word they
    /// do not hold as often as to one that nobody can: of the yeses the
    /// correction for guessing leaves `(h - f) / (1 - f)` of all the words,
    /// where `h` is the share known and `f` the share claimed. The rest of
    /// the yeses are guesses.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn of(answered: i64, known: i64, asked: i64, claimed: i64) -> Self {
        let guessed = (asked >= ENOUGH).then(|| {
            if known <= 0 || answered <= 0 {
                return 0.0;
            }
            let (h, f) = (known as f64 / answered as f64, claimed as f64 / asked as f64);
            if f >= h { 1.0 } else { f * (1.0 - h) / (h * (1.0 - f)) }
        });
        Self { asked, claimed, guessed }
    }

    /// How many of `declared` words, held on the learner's word alone, are
    /// likely guesses. None while there is not [`ENOUGH`] to say it by.
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn doubtful(&self, declared: i64) -> i64 {
        self.guessed.map_or(0, |share| (declared as f64 * share).round() as i64)
    }
}

/// One level, and how far the run has gone through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Reach {
    /// How many lemmas the level is: 1000, 2000, 5000.
    pub size: u32,
    /// Words of the level still to be asked.
    pub left: u32,
    /// Words of the level answered "I know it".
    pub known: u32,
}

/// Where the inventory stands, and what it asks next.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    /// The language being learnt; `None` before a pack is loaded.
    pub language: Option<String>,
    /// The next words to ask, commonest first. Empty once the run reaches
    /// [`REACH`], or when the language has no lexicon to walk.
    pub next: Vec<Item>,
    /// The levels, and how far the run has gone through each.
    pub levels: Vec<Reach>,
    /// Answers given, either way, to words that are words.
    pub answered: i64,
    /// Answers that were "I know it".
    pub known: i64,
    /// What the made-up words say of those answers.
    pub trust: Trust,
}

/// One answer, as the screen sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct Answer {
    /// `en:house`.
    pub word: String,
    pub known: bool,
}

/// Why an answer was not taken: the client's to fix, said in a sentence.
#[derive(Debug, thiserror::Error)]
pub enum Refused {
    #[error("{0:?} is not a word of the language being learnt")]
    NotAWord(String),
    #[error("{0:?} has been answered in the drill since, so it is the drill's now")]
    Asked(String),
    #[error(transparent)]
    Database(#[from] anyhow::Error),
}

/// The run as it stands: the next `limit` words to ask and how far it has
/// gone.
///
/// A word the learner is already learning - started in the drill - is not
/// asked: the drill knows more about it than a yes would say. A made-up word
/// is asked before the first word still to be asked at its place or a little
/// past it.
///
/// # Errors
///
/// Fails when the database rejects a query.
pub async fn run(pool: &SqlitePool, limit: usize) -> Result<Run> {
    let Some(language) = pack::language_being_learnt(pool).await? else {
        return Ok(Run {
            language: None,
            next: Vec::new(),
            levels: Vec::new(),
            answered: 0,
            known: 0,
            trust: Trust::default(),
        });
    };
    let prefix = format!("{language}:");

    let given: Vec<(String, bool, bool)> = sqlx::query_as("SELECT word_id, known, made_up FROM inventory WHERE substr(word_id, 1, ?) = ?")
        .bind(i64::try_from(prefix.len()).unwrap_or(i64::MAX))
        .bind(&prefix)
        .fetch_all(pool)
        .await
        .context("failed to read the inventory")?;
    let trust = trust_of(given.iter().map(|(_, known, made_up)| (*known, *made_up)));
    let answers: HashMap<String, bool> = given
        .iter()
        .filter(|(_, _, made_up)| !made_up)
        .map(|(word, known, _)| (word.clone(), *known))
        .collect();
    let claims: HashSet<&str> = given.iter().filter(|(_, _, made_up)| *made_up).map(|(word, _, _)| word.as_str()).collect();
    let learning: HashSet<String> = sqlx::query_scalar("SELECT subject_id FROM card WHERE kind = 'word' AND state != 'new' AND substr(subject_id, 1, ?) = ?")
        .bind(i64::try_from(prefix.len()).unwrap_or(i64::MAX))
        .bind(&prefix)
        .fetch_all(pool)
        .await
        .context("failed to read the words being learnt")?
        .into_iter()
        .collect();

    let mut next = Vec::new();
    let mut levels: Vec<Reach> = LEVELS.iter().map(|&size| Reach { size, left: 0, known: 0 }).collect();
    let mut waiting = made_up_waiting(&language, &claims);
    for entry in lexicon::of(&language).into_iter().flat_map(lexicon::Lexicon::entries) {
        if entry.rank > REACH {
            break;
        }
        let id = word_id(&language, &entry.lemma);
        let answer = answers.get(&id).copied();
        let asked = answer.is_some() || learning.contains(&id);
        for level in levels.iter_mut().filter(|level| entry.rank <= level.size) {
            if !asked {
                level.left += 1;
            }
            if answer == Some(true) {
                level.known += 1;
            }
        }
        if asked {
            continue;
        }
        while waiting.front().is_some_and(|(_, one)| one.place <= entry.rank) {
            let Some((word, one)) = waiting.pop_front() else { break };
            if entry.rank - one.place < NEAR && next.len() < limit {
                next.push(Item::made_up(word, one));
            }
        }
        if next.len() < limit {
            next.push(Item {
                word: id,
                lemma: entry.lemma.clone(),
                ipa: entry.ipa.clone(),
                rank: entry.rank,
                gloss: None,
                made_up: false,
            });
        }
    }
    for item in next.iter_mut().filter(|item| !item.made_up) {
        item.gloss = sqlx::query_scalar(
            "SELECT g.text FROM gloss g JOIN pack p ON p.id = g.pack_id
             WHERE g.word_id = ? AND p.target = ? ORDER BY p.loaded_at, p.id LIMIT 1",
        )
        .bind(&item.word)
        .bind(&language)
        .fetch_optional(pool)
        .await
        .context("failed to read the gloss of a word")?;
    }

    Ok(Run {
        // A language without a lexicon has no frequency list to walk.
        levels: if lexicon::of(&language).is_some() { levels } else { Vec::new() },
        language: Some(language),
        next,
        answered: i64::try_from(answers.len()).unwrap_or(i64::MAX),
        known: i64::try_from(answers.values().filter(|known| **known).count()).unwrap_or(i64::MAX),
        trust,
    })
}

/// The made-up words of a language not answered yet, in the order they are
/// asked in, each with its id.
fn made_up_waiting(language: &str, answered: &HashSet<&str>) -> VecDeque<(String, &'static MadeUp)> {
    lexicon::of(language)
        .into_iter()
        .flat_map(lexicon::Lexicon::made_up)
        .map(|one| (word_id(language, &one.word), one))
        .filter(|(id, _)| !answered.contains(id.as_str()))
        .collect()
}

/// What a set of answers says of itself: each whether the word was known,
/// and whether it was made up.
fn trust_of(answers: impl Iterator<Item = (bool, bool)>) -> Trust {
    let (mut answered, mut known, mut asked, mut claimed) = (0, 0, 0, 0);
    for (yes, made_up) in answers {
        let (all, yeses) = if made_up { (&mut asked, &mut claimed) } else { (&mut answered, &mut known) };
        *all += 1;
        *yeses += i64::from(yes);
    }
    Trust::of(answered, known, asked, claimed)
}

/// How far the learner's "I know it" can be trusted, by the answers of the
/// inventory given by `at`; all of them when left out.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn trust(pool: &SqlitePool, at: Option<DateTime<Utc>>) -> Result<Trust> {
    let mut answers = Vec::new();
    for (known, made_up, answered_at) in sqlx::query_as::<_, (bool, bool, String)>("SELECT known, made_up, answered_at FROM inventory")
        .fetch_all(pool)
        .await
        .context("failed to read the answers of the inventory")?
    {
        if at.is_none_or(|at| study::parse_stamp(&answered_at).is_ok_and(|given| given <= at)) {
            answers.push((known, made_up));
        }
    }
    Ok(trust_of(answers.into_iter()))
}

/// Takes answers, in the order given: a yes declares the word known on its
/// card, a no is only kept - and so is either answer to a made-up word. One
/// transaction for all of them.
///
/// An answer to a word already answered, or already being learnt, changes
/// nothing - a screen that sends the same answer twice after a dropped
/// connection is not asking twice.
///
/// # Errors
///
/// Refuses a word that is not a lemma of the language being learnt, and
/// fails when the database rejects a statement.
pub async fn answer(pool: &SqlitePool, answers: &[Answer], now: DateTime<Utc>) -> Result<(), Refused> {
    let language = pack::language_being_learnt(pool).await?;
    let made_up = |word: &str| {
        word.split_once(':')
            .filter(|(code, _)| Some(*code) == language.as_deref())
            .is_some_and(|(code, word)| lexicon::of(code).is_some_and(|lexicon| lexicon.is_made_up(word)))
    };
    for answer in answers {
        if made_up(&answer.word) {
            continue;
        }
        let lemma = answer
            .word
            .split_once(':')
            .filter(|(code, _)| Some(*code) == language.as_deref())
            .and_then(|(code, lemma)| lexicon::of(code)?.entry(lemma));
        if lemma.is_none_or(|entry| word_id(language.as_deref().unwrap_or_default(), &entry.lemma) != answer.word) {
            return Err(Refused::NotAWord(answer.word.clone()));
        }
    }

    let mut tx = pool.begin().await.context("failed to open a transaction")?;
    for answer in answers {
        let made_up = made_up(&answer.word);
        let taken = sqlx::query(
            "INSERT INTO inventory (word_id, known, answered_at, made_up)
             SELECT ?1, ?2, ?3, ?4
             WHERE NOT EXISTS (SELECT 1 FROM card WHERE kind = 'word' AND subject_id = ?1 AND state != 'new')
             ON CONFLICT (word_id) DO NOTHING",
        )
        .bind(&answer.word)
        .bind(answer.known)
        .bind(now.to_rfc3339())
        .bind(made_up)
        .execute(&mut *tx)
        .await
        .context("failed to keep an answer of the inventory")?
        .rows_affected()
            == 1;
        if taken && answer.known && !made_up {
            study::declare(&mut tx, &answer.word, now).await?;
        }
    }
    tx.commit().await.context("failed to commit the answers of the inventory")?;
    Ok(())
}

/// Takes an answer back: the run asks the word again, and a yes leaves the
/// word's card as it was before it - new for a word a pack teaches, gone for
/// one only the declaration had made a card for. A made-up word never had a
/// card.
///
/// Taking back an answer never given is not an error: the learner wanted it
/// gone, and it is.
///
/// # Errors
///
/// Refuses a yes whose word has been answered in the drill since - that
/// history stands on the declaration - and fails when the database rejects a
/// statement.
pub async fn undo(pool: &SqlitePool, word: &str, now: DateTime<Utc>) -> Result<(), Refused> {
    let mut tx = pool.begin().await.context("failed to open a transaction")?;
    let given: Option<(bool, bool)> = sqlx::query_as("SELECT known, made_up FROM inventory WHERE word_id = ?")
        .bind(word)
        .fetch_optional(&mut *tx)
        .await
        .context("failed to read an answer of the inventory")?;
    let Some((known, made_up)) = given else { return Ok(()) };

    if known && !made_up && !study::take_back(&mut tx, word, now).await? {
        return Err(Refused::Asked(word.to_string()));
    }

    sqlx::query("DELETE FROM inventory WHERE word_id = ?")
        .bind(word)
        .execute(&mut *tx)
        .await
        .context("failed to take an answer of the inventory back")?;
    tx.commit().await.context("failed to commit taking an answer back")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduling::Rating;
    use crate::study::{self, Answer as Said, Asked, Subject, Turn};

    /// A pack with one formula whose two sentences teach "doctor" and "home".
    const PACK: &str = r#"
id = "t"
version = 1
native = "ru"
target = "en"

[[word]]
lemma = "doctor"
gloss = "d"

[[word]]
lemma = "home"
gloss = "h"

[[formula]]
id = "be"
name = "n"
pattern = "x"
explanation = "e"
order = 1

  [[formula.sample]]
  native = "a"
  target = "He is a doctor."
  words = ["doctor"]

  [[formula.sample]]
  native = "b"
  target = "I am at home."
  words = ["home"]
"#;

    async fn pool() -> SqlitePool {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        pack::load(&pool, &toml::from_str(PACK).unwrap()).await.unwrap();
        pool
    }

    fn at(day: i64) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-09-01T18:00:00Z").unwrap().with_timezone(&Utc) + chrono::Duration::days(day)
    }

    fn said(word: &str, known: bool) -> Answer {
        Answer { word: word.to_string(), known }
    }

    async fn stitch(pool: &SqlitePool, word: &str) -> Option<String> {
        sqlx::query_scalar("SELECT state FROM card WHERE kind = 'word' AND subject_id = ?")
            .bind(word)
            .fetch_optional(pool)
            .await
            .unwrap()
    }

    /// Drills the formula once, both sentences typed right.
    async fn drill(pool: &SqlitePool, now: DateTime<Utc>) {
        let formula = study::formula(pool, "be").await.unwrap();
        let turns = formula
            .samples
            .iter()
            .map(|sample| Turn {
                asked: Asked::Sample(sample.sentence),
                typed: sample.target.clone(),
            })
            .collect();
        study::review(
            pool,
            "be",
            study::arriving(Said::Produce {
                turns,
                easy: false,
                duration_ms: Some(4000),
            }),
            now,
        )
        .await
        .unwrap();
    }

    fn words_in(today: &study::Today) -> Vec<&str> {
        today
            .queue
            .iter()
            .filter_map(|due| match &due.subject {
                Subject::Word { word } => Some(word.id.as_str()),
                Subject::Formula { .. } | Subject::Pair { .. } => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn the_run_starts_with_the_commonest_words() {
        let pool = pool().await;
        let run = run(&pool, 5).await.unwrap();
        assert_eq!(run.language.as_deref(), Some("en"));
        let ranks: Vec<u32> = run.next.iter().map(|item| item.rank).collect();
        assert_eq!(ranks, vec![1, 2, 3, 4, 5]);
        assert_eq!(run.levels.iter().map(|level| level.left).collect::<Vec<_>>(), vec![1000, 2000, 5000]);
    }

    /// The first made-up word of English and the place it is asked at.
    fn first_made_up() -> (String, u32) {
        let one = &lexicon::of("en").unwrap().made_up()[0];
        (word_id("en", &one.word), one.place)
    }

    #[tokio::test]
    async fn a_made_up_word_is_asked_at_its_place_and_looks_like_the_rest() {
        let pool = pool().await;
        let asked = run(&pool, 200).await.unwrap().next;
        let made_up: Vec<&Item> = asked.iter().filter(|item| item.made_up).collect();
        assert!((10..=15).contains(&made_up.len()), "{} made-up words among two hundred", made_up.len());
        assert!(asked.is_sorted_by_key(|item| item.rank), "each in its place");
        assert!(
            made_up.iter().all(|item| item.ipa.is_some() && item.gloss.is_none()),
            "nothing but its answer tells it from a word"
        );
        assert_eq!((made_up[0].word.clone(), made_up[0].rank), first_made_up());
    }

    #[tokio::test]
    async fn an_answer_to_a_made_up_word_is_kept_and_declares_nothing() {
        let pool = pool().await;
        let (word, _) = first_made_up();
        answer(&pool, &[said(&word, true), said("en:house", true)], at(0)).await.unwrap();

        let after = run(&pool, 200).await.unwrap();
        assert_eq!((after.answered, after.known), (1, 1), "a made-up word is no word answered");
        assert_eq!((after.trust.asked, after.trust.claimed), (1, 1));
        assert_eq!(after.trust.guessed, None, "one is no measure");
        assert!(after.next.iter().all(|item| item.word != word), "asked once, as any other");
        assert_eq!(stitch(&pool, &word).await, None, "nothing to hold");

        undo(&pool, &word, at(0)).await.expect("it is taken back as any other");
        let after = run(&pool, 200).await.unwrap();
        assert_eq!(after.trust.asked, 0);
        assert!(after.next.iter().any(|item| item.word == word));
    }

    #[tokio::test]
    async fn a_place_left_behind_asks_its_made_up_word_no_more() {
        let pool = pool().await;
        // Every real word of the first hundred answered before there were
        // made-up ones: what a stand brings to this version.
        let real: Vec<Answer> = run(&pool, 110)
            .await
            .unwrap()
            .next
            .iter()
            .filter(|item| !item.made_up && item.rank <= 100)
            .map(|item| said(&item.word, true))
            .collect();
        answer(&pool, &real, at(0)).await.unwrap();
        let next = run(&pool, 50).await.unwrap().next;
        assert!(next.iter().all(|item| item.rank + NEAR > 100), "nothing from far behind: {next:?}");
        assert!(next.iter().take(3).any(|item| !item.made_up), "and the run opens on words: {next:?}");
    }

    #[test]
    fn a_yes_is_worth_what_the_made_up_words_say_it_is() {
        assert_eq!(Trust::of(900, 700, 9, 9).guessed, None, "too few to say anything by");
        assert_eq!(Trust::of(900, 700, 60, 0).guessed, Some(0.0), "never known, never guessed");
        assert_eq!(Trust::of(0, 0, 20, 5).guessed, Some(0.0), "no yes, no guess");
        assert_eq!(
            Trust::of(100, 20, 50, 25).guessed,
            Some(1.0),
            "said of half the words nobody has, and of a fifth of the rest"
        );

        // Half the words held, and one in five of the others guessed: 0.6
        // said known, of which 0.1 are guesses.
        let trust = Trust::of(1000, 600, 50, 10);
        let guessed = trust.guessed.unwrap();
        assert!((guessed - 1.0 / 6.0).abs() < 1e-9, "{guessed}");
        assert_eq!(trust.doubtful(600), 100);
        assert_eq!(Trust::default().doubtful(600), 0, "nothing said, nothing doubted");
    }

    #[tokio::test]
    async fn the_words_held_on_a_guesser_s_word_are_told_apart() {
        let pool = pool().await;
        let batch: Vec<Answer> = run(&pool, 300)
            .await
            .unwrap()
            .next
            .iter()
            .enumerate()
            // Yes to every other word, and to every other made-up one.
            .map(|(index, item)| said(&item.word, index % 2 == 0))
            .collect();
        answer(&pool, &batch, at(1)).await.unwrap();
        let trust = trust(&pool, None).await.unwrap();
        assert!(trust.asked >= ENOUGH && trust.guessed.unwrap() > 0.0, "{trust:?}");
        let standing = crate::words::standing(&pool).await.unwrap();
        assert_eq!(standing.doubtful, trust.doubtful(standing.declared));
        assert!(standing.doubtful > 0 && standing.doubtful <= standing.declared, "{standing:?}");
        assert_eq!(
            super::trust(&pool, Some(at(0))).await.unwrap(),
            Trust::default(),
            "the day before, nothing was asked"
        );
    }

    #[tokio::test]
    async fn a_word_carries_its_meaning_for_after_the_answer() {
        let pool = crate::reading::tests::tutor().await;
        let run = run(&pool, 200).await.unwrap();
        let gloss = |word: &str| run.next.iter().find(|item| item.word == word).map(|item| item.gloss.clone());
        assert_eq!(gloss("en:go"), Some(Some("идти".to_string())), "the glossary's meaning");
        assert_eq!(gloss("en:the"), Some(None), "a word the glossary has no line for");
    }

    #[tokio::test]
    async fn a_yes_sews_the_word_and_neither_answer_is_asked_again() {
        let pool = pool().await;
        let first = run(&pool, 2).await.unwrap().next;
        answer(&pool, &[said(&first[0].word, true), said(&first[1].word, false)], at(0)).await.unwrap();

        let after = run(&pool, 2).await.unwrap();
        assert!(
            after.next.iter().all(|item| item.rank > 2),
            "answered words should not be asked again: {:?}",
            after.next
        );
        assert_eq!((after.answered, after.known), (2, 1));
        assert_eq!(
            after.levels[0],
            Reach {
                size: 1000,
                left: 998,
                known: 1
            }
        );

        assert_eq!(
            stitch(&pool, &first[0].word).await.as_deref(),
            Some("sewn"),
            "a yes should sew the word at once"
        );
        assert_eq!(stitch(&pool, &first[1].word).await, None, "a no should leave no card behind");
        let source: String = sqlx::query_scalar("SELECT r.source FROM review r JOIN card c ON c.id = r.card_id WHERE c.subject_id = ?")
            .bind(&first[0].word)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(source, "declared");

        let standing = crate::words::standing(&pool).await.unwrap();
        assert_eq!(standing.levels[0].sewn, 1, "a declared word should count toward its level");
        assert_eq!(standing.declared, 1);
        assert_eq!(standing.counts.sewn, 0, "a word no pack teaches is not one of the pack's words");
    }

    #[tokio::test]
    async fn declaring_is_not_answering() {
        // An evening of the inventory is not an evening of answers: the
        // day's tally stays at what was asked, and the day's room for new
        // words stays open for the words the drill opens.
        let pool = pool().await;
        let words: Vec<Answer> = run(&pool, 40).await.unwrap().next.iter().map(|item| said(&item.word, true)).collect();
        answer(&pool, &words, at(0)).await.unwrap();

        let today = study::today(&pool, at(0)).await.unwrap();
        assert_eq!(today.reviewed_today, 0, "declarations should not count as answers");
        drill(&pool, at(0)).await;
        let today = study::today(&pool, at(0)).await.unwrap();
        assert_eq!(today.reviewed_today, 1);
        assert!(
            words_in(&today).contains(&"en:home"),
            "the day's room for new words should not be spent by declarations: {:?}",
            words_in(&today)
        );
    }

    #[tokio::test]
    async fn a_declared_word_of_the_pack_waits_for_its_sentence() {
        let pool = pool().await;
        answer(&pool, &[said("en:doctor", true)], at(0)).await.unwrap();
        assert_eq!(stitch(&pool, "en:doctor").await.as_deref(), Some("sewn"));

        // A month on the word is due, but no sentence holding it has been met.
        let today = study::today(&pool, at(30)).await.unwrap();
        assert!(!words_in(&today).contains(&"en:doctor"), "a word should not be asked in a sentence never met");

        drill(&pool, at(30)).await;
        let today = study::today(&pool, at(30)).await.unwrap();
        let words = words_in(&today);
        assert!(words.contains(&"en:doctor"), "once its sentence is met, a due word comes back: {words:?}");
        let opened: Vec<bool> = today
            .queue
            .iter()
            .filter(|due| matches!(&due.subject, Subject::Word { word } if word.id == "en:doctor"))
            .map(|due| due.is_new)
            .collect();
        assert_eq!(opened, vec![false], "a declared word comes back as a review, not as a new word");
    }

    #[tokio::test]
    async fn an_answer_taken_back_is_asked_again_and_leaves_the_card_as_it_was() {
        let pool = pool().await;
        answer(&pool, &[said("en:doctor", true), said("en:house", true)], at(0)).await.unwrap();

        undo(&pool, "en:doctor", at(0)).await.unwrap();
        undo(&pool, "en:house", at(0)).await.unwrap();
        assert_eq!(stitch(&pool, "en:doctor").await.as_deref(), Some("new"), "a pack's word goes back to new");
        assert_eq!(stitch(&pool, "en:house").await, None, "a card only the declaration made goes with it");
        let reviews: i64 = sqlx::query_scalar("SELECT count(*) FROM review").fetch_one(&pool).await.unwrap();
        assert_eq!(reviews, 0);
        let run = run(&pool, 5000).await.unwrap();
        assert!(run.next.iter().any(|item| item.word == "en:house"), "a word taken back should be asked again");
        assert_eq!(run.answered, 0);

        undo(&pool, "en:house", at(0)).await.expect("taking back what is not there is fine");
    }

    #[tokio::test]
    async fn a_yes_answered_in_the_drill_since_cannot_be_taken_back() {
        let pool = pool().await;
        answer(&pool, &[said("en:doctor", true)], at(0)).await.unwrap();
        drill(&pool, at(30)).await;
        study::review_word(
            &pool,
            "en:doctor",
            study::arriving(study::Graded {
                rating: Rating::Good,
                duration_ms: None,
            }),
            at(30),
        )
        .await
        .unwrap();
        assert!(matches!(undo(&pool, "en:doctor", at(30)).await, Err(Refused::Asked(_))));
    }

    #[tokio::test]
    async fn only_words_of_the_language_are_taken_and_twice_is_once() {
        let pool = pool().await;
        for word in ["en:qwzx", "es:casa", "house", "en:House"] {
            assert!(matches!(answer(&pool, &[said(word, true)], at(0)).await, Err(Refused::NotAWord(_))), "{word}");
        }
        answer(&pool, &[said("en:house", true)], at(0)).await.unwrap();
        answer(&pool, &[said("en:house", false)], at(1)).await.unwrap();
        let known: bool = sqlx::query_scalar("SELECT known FROM inventory WHERE word_id = 'en:house'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(known, "a second answer to the same word should change nothing");
        let reviews: i64 = sqlx::query_scalar("SELECT count(*) FROM review").fetch_one(&pool).await.unwrap();
        assert_eq!(reviews, 1);

        // A no, then a yes sent again by a screen that lost its connection:
        // the first answer stands, and no card is made behind it.
        answer(&pool, &[said("en:ship", false)], at(0)).await.unwrap();
        answer(&pool, &[said("en:ship", true)], at(1)).await.unwrap();
        let known: bool = sqlx::query_scalar("SELECT known FROM inventory WHERE word_id = 'en:ship'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!known, "a no should not be turned into a yes by a second answer");
        assert_eq!(stitch(&pool, "en:ship").await, None);
    }

    #[tokio::test]
    async fn a_word_already_being_learnt_is_not_asked() {
        let pool = pool().await;
        drill(&pool, at(0)).await;
        let words: Vec<String> = words_in(&study::today(&pool, at(0)).await.unwrap()).into_iter().map(str::to_string).collect();
        for word in &words {
            study::review_word(
                &pool,
                word,
                study::arriving(study::Graded {
                    rating: Rating::Good,
                    duration_ms: None,
                }),
                at(0),
            )
            .await
            .unwrap();
        }
        let run = run(&pool, 5000).await.unwrap();
        assert!(
            !run.next.iter().any(|item| item.word == "en:home"),
            "a word started in the drill is the drill's"
        );
        answer(&pool, &[said("en:home", true)], at(0)).await.unwrap();
        let inventoried: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory").fetch_one(&pool).await.unwrap();
        assert_eq!(inventoried, 0, "an answer about a word being learnt should change nothing");
    }
}
