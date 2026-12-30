//! The level: what the learner's words and formulas add up to, in the
//! letters everybody knows.
//!
//! Two halves, told apart. **Words** are counted the way the tests of
//! vocabulary size count them: how many of the commonest five thousand
//! lemmas the learner holds, the likely guesses taken off
//! ([`crate::inventory::Trust`]), read against the bands Milton and Alexiou
//! found for learners of English at each level (2009; Milton, *Measuring
//! Second Language Vocabulary Acquisition*): A2 from 1500 of them, B1 from
//! 2750, B2 from 3250, C1 from 3750, C2 from 4500. **Formulas** are counted
//! against the pack: a level is reached when four in five of its formulas,
//! and of every level under it, are sewn on the side that is said.
//!
//! The level told is the lower of the two: a learner of three thousand words
//! who cannot ask a question is not at B1. It is an estimate and says so -
//! nobody has heard the learner speak.

use std::collections::{HashMap, HashSet};
use std::fmt;

use anyhow::{Context as _, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::history::{History, Then};
use crate::lexicon::{self, LEVELS};
use crate::pack::word_id;
use crate::scheduling::{Direction, Kind, Stitch};
use crate::study::parse_stamp;
use crate::{inventory, words};

/// A level of the Common European Framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Cefr {
    A1,
    A2,
    B1,
    B2,
    C1,
    C2,
}

impl Cefr {
    /// Every level, the first first.
    pub const ALL: [Self; 6] = [Self::A1, Self::A2, Self::B1, Self::B2, Self::C1, Self::C2];

    /// As it is written, in the database and on the screen.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::A1 => "A1",
            Self::A2 => "A2",
            Self::B1 => "B1",
            Self::B2 => "B2",
            Self::C1 => "C1",
            Self::C2 => "C2",
        }
    }

    /// Reads a level back from a row.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == text)
    }

    /// How many of the commonest five thousand words a learner at this level
    /// holds, at the least. The study gives no floor for A1; three hundred is
    /// where a learner has words to say something with, and it is ours.
    #[must_use]
    pub const fn words(self) -> u32 {
        match self {
            Self::A1 => 300,
            Self::A2 => 1500,
            Self::B1 => 2750,
            Self::B2 => 3250,
            Self::C1 => 3750,
            Self::C2 => 4500,
        }
    }
}

impl fmt::Display for Cefr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// Of how many words the vocabulary is measured: the last level's.
const OF: u32 = LEVELS[LEVELS.len() - 1];

/// The part of a level's formulas that has to be sewn for it, in fifths.
const FIFTHS: usize = 4;

/// The learner's level, and what it is read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Estimate {
    /// The lower of the two halves; `None` while either is short of A1. The
    /// words' alone when no loaded pack says the level of its formulas.
    pub level: Option<Cefr>,
    pub words: WordsHalf,
    /// The levels the pack's formulas are of, each with how many are sewn;
    /// empty when the pack does not say.
    pub formulas: Vec<FormulasOf>,
    /// The level those add up to.
    pub formulas_level: Option<Cefr>,
}

/// The half words make.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WordsHalf {
    pub level: Option<Cefr>,
    /// Words in hand among the commonest `of`, the guesses taken off.
    pub held: u32,
    pub of: u32,
    /// How many in hand are likely guesses, by the inventory's made-up words.
    pub guesses: u32,
    /// Words among them neither asked about nor being learnt: while there
    /// are any, the level is the least it can be.
    pub unasked: u32,
    /// The next level, and how many words more it takes.
    pub next: Option<Step>,
}

/// The way to the next level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Step {
    pub level: Cefr,
    pub words: u32,
}

/// One level's formulas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FormulasOf {
    pub level: Cefr,
    pub formulas: usize,
    /// Those sewn on the side that is said.
    pub sewn: usize,
}

impl FormulasOf {
    const fn reached(&self) -> bool {
        self.sewn * 5 >= self.formulas * FIFTHS
    }
}

/// The estimate as of a moment: the answers given by then, against the packs
/// loaded now.
///
/// # Errors
///
/// Fails when the database rejects a query or holds a moment that is not
/// one.
pub async fn at(pool: &SqlitePool, history: &History, language: Option<&str>, moment: DateTime<Utc>) -> Result<Estimate> {
    let then = history.at(moment);
    let words = match language {
        Some(language) => {
            let asked = asked_by(pool, moment).await?;
            let trust = inventory::trust(pool, Some(moment)).await?;
            words_half(language, &then, &asked, &trust)
        }
        None => WordsHalf::default(),
    };
    let formulas = formulas_half(&levels_of(pool).await?, &then);
    let formulas_level = reached(&formulas);
    let level = if formulas.is_empty() {
        words.level
    } else {
        // `None` is short of A1 and orders before it: the lower half wins.
        words.level.min(formulas_level)
    };
    Ok(Estimate {
        level,
        words,
        formulas,
        formulas_level,
    })
}

/// The real words the inventory had asked about by then, either way.
async fn asked_by(pool: &SqlitePool, moment: DateTime<Utc>) -> Result<HashSet<String>> {
    let mut asked = HashSet::new();
    for (word, at) in sqlx::query_as::<_, (String, String)>("SELECT word_id, answered_at FROM inventory WHERE made_up = 0")
        .fetch_all(pool)
        .await
        .context("failed to read what the inventory asked")?
    {
        if parse_stamp(&at)? <= moment {
            asked.insert(word);
        }
    }
    Ok(asked)
}

fn words_half(language: &str, then: &[Then<'_>], asked: &HashSet<String>, trust: &inventory::Trust) -> WordsHalf {
    let Some(lexicon) = lexicon::of(language) else {
        return WordsHalf::default();
    };
    let in_hand: HashMap<&str, bool> = then
        .iter()
        .filter(|card| card.kind == Kind::Word && card.stitch != Stitch::New && words::rank(card.subject).is_some_and(|rank| rank <= OF))
        .map(|card| (card.subject, card.declared))
        .collect();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let declared = in_hand.values().filter(|declared| **declared).count();
    let guesses = u32::try_from(trust.doubtful(i64::try_from(declared).unwrap_or(i64::MAX))).unwrap_or(0);
    let held = count(in_hand.len()).saturating_sub(guesses);
    let unasked = lexicon
        .entries()
        .take_while(|entry| entry.rank <= OF)
        .map(|entry| word_id(language, &entry.lemma))
        .filter(|id| !asked.contains(id) && !in_hand.contains_key(id.as_str()))
        .count();
    WordsHalf {
        level: Cefr::ALL.into_iter().rfind(|level| held >= level.words()),
        held,
        of: OF,
        guesses,
        unasked: count(unasked),
        next: Cefr::ALL.into_iter().find(|level| held < level.words()).map(|level| Step {
            level,
            words: level.words() - held,
        }),
    }
}

/// The formulas the loaded packs give a level to.
async fn levels_of(pool: &SqlitePool) -> Result<Vec<(String, Cefr)>> {
    Ok(
        sqlx::query_as::<_, (String, String)>("SELECT id, level FROM formula WHERE level IS NOT NULL ORDER BY position, id")
            .fetch_all(pool)
            .await
            .context("failed to read the levels of the formulas")?
            .into_iter()
            .filter_map(|(id, level)| Some((id, Cefr::parse(&level)?)))
            .collect(),
    )
}

fn formulas_half(levels: &[(String, Cefr)], then: &[Then<'_>]) -> Vec<FormulasOf> {
    let sewn: HashSet<&str> = then
        .iter()
        .filter(|card| card.kind == Kind::Formula(Direction::Produce) && card.stitch == Stitch::Sewn)
        .map(|card| card.subject)
        .collect();
    Cefr::ALL
        .into_iter()
        .filter_map(|level| {
            let ids: Vec<&str> = levels.iter().filter(|(_, of)| *of == level).map(|(id, _)| id.as_str()).collect();
            (!ids.is_empty()).then(|| FormulasOf {
                level,
                formulas: ids.len(),
                sewn: ids.iter().filter(|id| sewn.contains(*id)).count(),
            })
        })
        .collect()
}

/// The highest level reached with every one under it.
fn reached(formulas: &[FormulasOf]) -> Option<Cefr> {
    formulas.iter().take_while(|of| of.reached()).last().map(|of| of.level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Trust;

    fn word(id: &str, declared: bool) -> Then<'_> {
        Then {
            kind: Kind::Word,
            subject: id,
            stitch: Stitch::Sewn,
            declared,
            came_with: declared,
        }
    }

    fn ids(count: usize) -> Vec<String> {
        lexicon::of("en")
            .unwrap()
            .entries()
            .take(count)
            .map(|entry| word_id("en", &entry.lemma))
            .collect()
    }

    #[test]
    fn words_are_read_against_the_bands() {
        let half = |held: usize| {
            let ids = ids(held);
            let then: Vec<Then<'_>> = ids.iter().map(|id| word(id, false)).collect();
            words_half("en", &then, &HashSet::new(), &Trust::default())
        };
        assert_eq!(half(0).level, None);
        assert_eq!(half(299).next, Some(Step { level: Cefr::A1, words: 1 }));
        assert_eq!(half(1499).level, Some(Cefr::A1));
        let a2 = half(1500);
        assert_eq!((a2.level, a2.held, a2.unasked), (Some(Cefr::A2), 1500, 3500));
        assert_eq!(a2.next, Some(Step { level: Cefr::B1, words: 1250 }));
        assert_eq!((half(5000).level, half(5000).next), (Some(Cefr::C2), None));
    }

    #[test]
    fn a_guess_is_not_a_word_in_hand() {
        let ids = ids(1600);
        // A third asked in the drill, the rest on the learner's word.
        let then: Vec<Then<'_>> = ids.iter().enumerate().map(|(index, id)| word(id, index % 3 != 0)).collect();
        let asked: HashSet<String> = ids.iter().cloned().collect();
        let trust = Trust {
            asked: 100,
            claimed: 20,
            guessed: Some(0.1),
        };
        let half = words_half("en", &then, &asked, &trust);
        assert_eq!(half.guesses, 107, "a tenth of the 1066 declared, and none of those asked");
        assert_eq!((half.held, half.level), (1493, Some(Cefr::A1)), "sixteen hundred said, A2 not reached");
        assert_eq!(half.unasked, 3400);
    }

    #[test]
    fn a_rare_word_and_a_phrase_do_not_measure_a_level() {
        let rare = lexicon::of("en").unwrap().entries().find(|entry| entry.rank > OF).unwrap();
        let rare = word_id("en", &rare.lemma);
        let then = [word(&rare, false), word("en:turn off", false)];
        assert_eq!(words_half("en", &then, &HashSet::new(), &Trust::default()).held, 0);
    }

    #[test]
    fn a_level_of_formulas_needs_every_level_under_it() {
        let of = |level, formulas, sewn| FormulasOf { level, formulas, sewn };
        assert_eq!(
            reached(&[of(Cefr::A1, 10, 7), of(Cefr::A2, 10, 10)]),
            None,
            "A2 does not stand on seven tenths of A1"
        );
        assert_eq!(reached(&[of(Cefr::A1, 10, 8), of(Cefr::A2, 10, 7)]), Some(Cefr::A1), "four in five is enough");
        assert_eq!(reached(&[of(Cefr::A1, 10, 10), of(Cefr::A2, 5, 4)]), Some(Cefr::A2));
        assert_eq!(reached(&[]), None);
    }

    #[test]
    fn a_formula_counts_once_it_is_sewn_on_the_side_that_is_said() {
        let levels = [("be".to_string(), Cefr::A1), ("can".to_string(), Cefr::A1), ("used-to".to_string(), Cefr::B1)];
        let card = |subject, direction, stitch| Then {
            kind: Kind::Formula(direction),
            subject,
            stitch,
            declared: false,
            came_with: false,
        };
        let then = [
            card("be", Direction::Produce, Stitch::Sewn),
            card("can", Direction::Produce, Stitch::Basted),
            card("can", Direction::Recognise, Stitch::Sewn),
        ];
        let half = formulas_half(&levels, &then);
        assert_eq!(
            half,
            [
                FormulasOf {
                    level: Cefr::A1,
                    formulas: 2,
                    sewn: 1
                },
                FormulasOf {
                    level: Cefr::B1,
                    formulas: 1,
                    sewn: 0
                }
            ]
        );
    }

    #[test]
    fn a_level_is_written_as_everybody_writes_it() {
        assert_eq!(Cefr::parse("B2"), Some(Cefr::B2));
        assert_eq!(Cefr::parse("b2"), None);
        assert!(Cefr::A2 < Cefr::B1);
        assert_eq!(format!("{:>4}", Cefr::C1), "  C1");
        assert_eq!(serde_json::to_string(&Cefr::A1).unwrap(), "\"A1\"");
    }
}
