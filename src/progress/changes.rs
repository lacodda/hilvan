//! What changed between two moments: the learner model then against the
//! learner model later, card by card.
//!
//! The counts on the "then" screen say the learner held 412 words in March
//! and 640 in April. This says which.

use std::collections::HashMap;

use anyhow::{Context as _, Result};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{Row, SqlitePool};

use super::estimate::{self, Estimate};
use super::reference::{self, Point};
use crate::history::History;
use crate::lexicon;
use crate::pack;
use crate::scheduling::{Direction, Kind, Stitch};

/// Something the learner studies, by what they call it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    /// A formula's id, or a word's: `en:house`.
    pub id: String,
    /// The formula's name, the word's lemma.
    pub name: String,
    /// What a word means; `None` for a formula, and for a word nothing has
    /// a meaning for.
    pub gloss: Option<String>,
}

/// Words, or formulas, whose card moved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Moved {
    /// First asked in between, whatever became of them. Not a word the
    /// learner came with: that one is checked, not started.
    pub started: Vec<Named>,
    /// Sewn at the end and not at the beginning, on the tutor's asking.
    pub sewn: Vec<Named>,
    /// Sewn at the beginning and not at the end.
    pub loosened: Vec<Named>,
}

/// What changed from one moment to another.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Changes {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub words: Moved,
    /// Formulas, on the side that is said.
    pub formulas: Moved,
    /// Words declared known in between and not asked by the end.
    pub declared: usize,
    /// Words declared known, in between or before, and first asked in
    /// between: what the tutor now knows by its own asking.
    pub checked: Vec<Named>,
    pub estimate: Between<Estimate>,
    /// The reference text; `None` for a language hilvan has no page of.
    pub reference: Option<Between<Point>>,
}

/// One measure at both ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Between<T> {
    pub from: T,
    pub to: T,
}

/// What changed from `from` to `to`.
///
/// # Errors
///
/// Fails when the database rejects a query or holds what the product did not
/// write.
pub async fn between(pool: &SqlitePool, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Changes> {
    let history = History::read(pool).await?;
    let names = Names::read(pool).await?;
    let language = pack::language_being_learnt(pool).await?;
    let Movement {
        words,
        formulas,
        declared,
        checked,
    } = moved(&history, &names, from, to);
    let page = language.as_deref().and_then(reference::of);
    Ok(Changes {
        from,
        to,
        words,
        formulas,
        declared,
        checked,
        estimate: Between {
            from: estimate::at(pool, &history, language.as_deref(), from).await?,
            to: estimate::at(pool, &history, language.as_deref(), to).await?,
        },
        reference: page.map(|page| Between {
            from: page.point(&history, from),
            to: page.point(&history, to),
        }),
    })
}

/// What the cards themselves say of the time between two moments.
#[derive(Debug, Default, PartialEq, Eq)]
struct Movement {
    words: Moved,
    formulas: Moved,
    declared: usize,
    checked: Vec<Named>,
}

/// Which words and formulas moved, and what became of the declared.
fn moved(history: &History, names: &Names, from: DateTime<Utc>, to: DateTime<Utc>) -> Movement {
    let before: HashMap<(&str, Kind), (Stitch, bool)> = history
        .at(from)
        .into_iter()
        .map(|card| ((card.subject, card.kind), (card.stitch, card.declared)))
        .collect();
    let Movement {
        mut words,
        mut formulas,
        mut declared,
        mut checked,
    } = Movement::default();
    for card in history.at(to) {
        let moved = match card.kind {
            Kind::Word => &mut words,
            Kind::Formula(Direction::Produce) => &mut formulas,
            Kind::Formula(Direction::Recognise) | Kind::Pair => continue,
        };
        let was = before.get(&(card.subject, card.kind));
        let was_sewn = was.is_some_and(|(stitch, _)| *stitch == Stitch::Sewn);
        if card.declared {
            declared += usize::from(was.is_none());
            continue;
        }
        let called = || names.of(card.kind, card.subject);
        if was.is_none_or(|(_, declared)| *declared) {
            if card.came_with { &mut checked } else { &mut moved.started }.push(called());
        }
        match card.stitch {
            Stitch::Sewn if !was_sewn => moved.sewn.push(called()),
            Stitch::Basted | Stitch::New if was_sewn => moved.loosened.push(called()),
            _ => {}
        }
    }
    // By name, whatever order the cards came in: a list is read, and looked
    // up in.
    let lists = [&mut words, &mut formulas]
        .into_iter()
        .flat_map(|moved| [&mut moved.started, &mut moved.sewn, &mut moved.loosened]);
    for list in lists.chain([&mut checked]) {
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    }
    Movement {
        words,
        formulas,
        declared,
        checked,
    }
}

/// What everything is called.
#[derive(Debug, Default)]
pub struct Names {
    formulas: HashMap<String, String>,
    glosses: HashMap<String, String>,
}

impl Names {
    /// Reads the names of the loaded packs' formulas and the meanings of
    /// the words.
    ///
    /// # Errors
    ///
    /// Fails when the database rejects a query.
    pub async fn read(pool: &SqlitePool) -> Result<Self> {
        let formulas = sqlx::query_as::<_, (String, String)>("SELECT id, name FROM formula")
            .fetch_all(pool)
            .await
            .context("failed to read the names of the formulas")?
            .into_iter()
            .collect();
        // The pack's own gloss of a word it teaches over the glossary's, and
        // the first pack loaded over the rest: later rows overwrite.
        let glosses = sqlx::query(
            "SELECT word_id, text FROM (
                 SELECT g.word_id, g.text, 0 AS own, p.loaded_at, p.id FROM gloss g JOIN pack p ON p.id = g.pack_id
                 UNION ALL
                 SELECT id, gloss, 1, '', '' FROM word WHERE gloss IS NOT NULL
             ) ORDER BY own, loaded_at DESC, id DESC",
        )
        .fetch_all(pool)
        .await
        .context("failed to read the meanings of the words")?
        .into_iter()
        .map(|row| (row.get("word_id"), row.get("text")))
        .collect();
        Ok(Self { formulas, glosses })
    }

    fn of(&self, kind: Kind, id: &str) -> Named {
        let (name, gloss) = match kind {
            Kind::Word => (lexicon::lemma_of(id), self.glosses.get(id).cloned()),
            Kind::Formula(_) | Kind::Pair => (self.formulas.get(id).cloned().unwrap_or_else(|| id.to_string()), None),
        };
        Named {
            id: id.to_string(),
            name,
            gloss,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Answered, Past};
    use crate::scheduling::{Rating, Source};
    use chrono::Duration;

    fn day(n: i64) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-09-07T09:00:00Z").unwrap().with_timezone(&Utc) + Duration::days(n)
    }

    fn card(kind: Kind, subject: &str, answers: &[(i64, Rating, Source)]) -> Past {
        Past {
            kind,
            subject: subject.to_string(),
            answers: answers
                .iter()
                .map(|&(on, rating, source)| Answered {
                    at: day(on),
                    rating,
                    source,
                    duration_ms: None,
                })
                .collect(),
        }
    }

    fn named(list: &[Named]) -> Vec<&str> {
        list.iter().map(|named| named.name.as_str()).collect()
    }

    #[test]
    fn a_card_is_told_by_where_it_stood_at_both_ends() {
        use Rating::{Again, Easy, Good};
        use Source::{Asked, Declared};
        let history = History {
            cards: vec![
                card(Kind::Word, "en:house", &[(1, Easy, Asked), (20, Easy, Asked)]),
                card(Kind::Word, "en:dog", &[(12, Easy, Asked)]),
                card(Kind::Word, "en:cat", &[(12, Again, Asked)]),
                card(Kind::Word, "en:late", &[(1, Easy, Declared), (13, Again, Asked)]),
                card(Kind::Word, "en:tired", &[(1, Easy, Declared)]),
                card(Kind::Word, "en:hungry", &[(12, Easy, Declared)]),
                card(Kind::Word, "en:tomorrow", &[(30, Good, Asked)]),
                card(Kind::Formula(Direction::Produce), "be", &[(12, Easy, Asked)]),
                card(Kind::Formula(Direction::Recognise), "be", &[(12, Easy, Asked)]),
            ],
        };
        let names = Names {
            formulas: HashMap::from([("be".to_string(), "to be".to_string())]),
            glosses: HashMap::from([("en:dog".to_string(), "собака".to_string())]),
        };
        let Movement {
            words,
            formulas,
            declared,
            checked,
        } = moved(&history, &names, day(10), day(25));
        assert_eq!(named(&words.started), ["cat", "dog"]);
        assert_eq!(named(&checked), ["late"], "a word the learner came with is checked, not started");
        assert_eq!(named(&words.sewn), ["dog"]);
        assert_eq!(named(&words.loosened), ["late"]);
        assert_eq!(words.started[1].gloss.as_deref(), Some("собака"));
        assert_eq!(named(&formulas.sewn), ["to be"], "one formula, not its two sides");
        assert_eq!(declared, 1, "hungry; tired was declared before");
        assert_eq!(moved(&history, &names, day(26), day(28)), Movement::default());
    }
}
