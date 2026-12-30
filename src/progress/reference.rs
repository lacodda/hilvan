//! The reference text: one page, read again every month.
//!
//! A number that grows - words, points, days - says that the learner has
//! been busy. How much of the same page is theirs says what it was for. The
//! page is `lexicons/<language>/reference.txt`: written for this, the same
//! for every learner, from the plainest sentences to a newspaper's, and
//! never changed - what it measured in March it has to measure in December.
//!
//! No measurement is kept. The page is counted against the words the learner
//! held at the end of each month, which the review log tells
//! ([`crate::history`]).

use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use hilvan_core::cover::{self, Coverage, Hold, Piece};
use serde::Serialize;

use crate::history::{self, History};
use crate::reading;
use crate::{import, lexicon};

/// How many months back the curve goes.
const MONTHS: u32 = 12;

/// A reference text, read through its lexicon.
#[derive(Debug)]
pub struct Reference {
    lemmas: Vec<String>,
    pieces: Vec<Piece>,
}

/// How much of the page was the learner's at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Point {
    pub at: DateTime<Utc>,
    pub coverage: Coverage,
    /// Running words in hand of a hundred, rounded: what the curve draws.
    pub percent: u32,
}

const ENGLISH_TEXT: &str = include_str!("../../lexicons/en/reference.txt");

static ENGLISH: LazyLock<Reference> = LazyLock::new(|| Reference::read("en", ENGLISH_TEXT));

/// The reference text of a language, when hilvan has one.
#[must_use]
pub fn of(language: &str) -> Option<&'static Reference> {
    match language {
        "en" => Some(&ENGLISH),
        _ => None,
    }
}

impl Reference {
    fn read(language: &str, text: &str) -> Self {
        let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        let text = lines.join("\n");
        let sentences: Vec<String> = text
            .split("\n\n")
            .flat_map(|paragraph| import::sentences(paragraph.trim(), lexicon::of(language)))
            .collect();
        let analysis = reading::analyse(language, &sentences.iter().map(String::as_str).collect::<Vec<_>>());
        let pieces = analysis.pieces().cloned().collect();
        Self {
            lemmas: analysis.lemmas,
            pieces,
        }
    }

    /// How much of it a learner holding `holds` has.
    #[must_use]
    pub fn coverage(&self, holds: &HashMap<String, Hold>) -> Coverage {
        let held: Vec<Option<Hold>> = self.lemmas.iter().map(|id| holds.get(id).copied()).collect();
        cover::cover(&self.pieces, &held).0
    }

    /// The point a moment makes on the curve.
    #[must_use]
    pub fn point(&self, history: &History, at: DateTime<Utc>) -> Point {
        let coverage = self.coverage(&history::holds(&history.at(at)));
        Point {
            at,
            coverage,
            percent: percent(&coverage),
        }
    }

    /// The curve: the end of every month since the learner began, twelve at
    /// most, and now. Empty for a learner who has not begun.
    #[must_use]
    pub fn curve(&self, history: &History, now: DateTime<Utc>) -> Vec<Point> {
        let Some(began) = history.began() else { return Vec::new() };
        ends_of_months(began, now).into_iter().chain([now]).map(|at| self.point(history, at)).collect()
    }
}

/// Running words in hand of a hundred.
#[must_use]
pub fn percent(coverage: &Coverage) -> u32 {
    if coverage.words == 0 {
        return 0;
    }
    // Down, never up: a hundred is said of a page that is the learner's to
    // the last word.
    coverage.yours() * 100 / coverage.words
}

/// The last moment of each month from the one `began` is in up to the one
/// before `now`'s, the latest [`MONTHS`] of them.
fn ends_of_months(began: DateTime<Utc>, now: DateTime<Utc>) -> Vec<DateTime<Utc>> {
    let first_of = |at: DateTime<Utc>| NaiveDate::from_ymd_opt(at.year(), at.month(), 1);
    let (Some(from), Some(this)) = (first_of(began), first_of(now)) else {
        return Vec::new();
    };
    let mut ends = Vec::new();
    for back in 0..MONTHS {
        let Some(first) = this.checked_sub_months(Months::new(back)).filter(|first| *first > from) else {
            break;
        };
        if let Some(midnight) = first.and_hms_opt(0, 0, 0) {
            ends.push(midnight.and_utc() - chrono::Duration::milliseconds(1));
        }
    }
    ends.reverse();
    ends
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn the_page_runs_from_the_commonest_words_to_the_rare_ones() {
        let page = of("en").unwrap();
        // Everything a learner holds with the commonest thousand words, two
        // thousand and five.
        let knowing = |reach: u32| {
            let holds = lexicon::of("en")
                .unwrap()
                .entries()
                .filter(|entry| entry.rank <= reach)
                .map(|entry| (crate::pack::word_id("en", &entry.lemma), Hold::Sewn))
                .collect();
            percent(&page.coverage(&holds))
        };
        let curve = [knowing(100), knowing(500), knowing(1000), knowing(2000), knowing(5000)];
        assert!(curve.is_sorted_by(|a, b| a < b), "each level has something of the page to give: {curve:?}");
        assert!(curve[0] < 60, "a hundred words are not the page: {curve:?}");
        assert!(curve[2] < 90, "a thousand leave a tenth of it to learn: {curve:?}");
        assert!(curve[4] < 100, "and five thousand leave something: {curve:?}");
        assert_eq!(page.coverage(&HashMap::new()).yours(), 0);
    }

    #[test]
    fn the_page_holds_no_spelling_the_lexicon_cannot_read() {
        // A word past the lexicon can never be the learner's, so the curve
        // would have a ceiling nobody could name. A handful is a newspaper;
        // more is a page badly chosen.
        let coverage = of("en").unwrap().coverage(&HashMap::new());
        assert!(coverage.words > 600, "{} running words", coverage.words);
        assert!(
            coverage.beyond * 100 <= coverage.words,
            "{} of {} words are past the lexicon",
            coverage.beyond,
            coverage.words
        );
    }

    #[test]
    fn the_page_is_the_page_it_was() {
        // Not a formality: a word changed in the page measures every past
        // month again with another ruler, and the curve bends for nothing.
        // A page that has to change is a new page with a new curve.
        use sha2::{Digest as _, Sha256};
        let hash = Sha256::digest(ENGLISH_TEXT.replace("\r\n", "\n").as_bytes());
        let hash = u64::from_be_bytes(hash[..8].try_into().unwrap());
        assert_eq!(hash, 0x6005_e79b_68e2_12fa, "lexicons/en/reference.txt has changed");
    }

    #[test]
    fn a_curve_has_the_end_of_every_month_and_today() {
        let ends = ends_of_months(on("2026-09-18T19:00:00Z"), on("2026-12-30T10:00:00Z"));
        let days: Vec<String> = ends.iter().map(|at| at.format("%Y-%m-%d").to_string()).collect();
        assert_eq!(days, ["2026-09-30", "2026-10-31", "2026-11-30"]);
        assert!(
            ends_of_months(on("2026-12-02T19:00:00Z"), on("2026-12-30T10:00:00Z")).is_empty(),
            "the first month has no end yet"
        );
        assert_eq!(ends_of_months(on("2020-01-02T19:00:00Z"), on("2026-12-30T10:00:00Z")).len(), 12, "a year of it");
    }
}
