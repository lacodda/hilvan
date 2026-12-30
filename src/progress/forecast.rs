//! The forecast: when a round number of words comes, at the pace the
//! learner really keeps.
//!
//! The pace is what was held four weeks ago against what is held now,
//! leaving out the words the learner came with: declaring four hundred in an
//! evening is an inventory, not a pace, and neither is the tutor getting
//! round to asking them. A break is not held against it - the
//! weeks are of days the learner was not away. Two such spans of a fortnight
//! would tell more than one of four weeks; nobody keeps the one steadily
//! enough for it to matter.
//!
//! It answers what the learner can do something about: beside the date is
//! the date with one more evening a week, because an evening is what there
//! is to give.

use std::collections::HashSet;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use crate::history::History;
use crate::scheduling::{Break, Kind, Source, Stitch};

/// The numbers of words a learner aims at: the levels, and the two on the
/// way to them.
const GOALS: [u32; 5] = [500, 1000, 2000, 3000, 5000];

/// How many days back the pace is taken over.
const WINDOW: i64 = 28;

/// Days of study there have to be before there is a pace: a fortnight, so
/// that no single good week is taken for a habit.
const ENOUGH: i64 = 14;

/// Past this many days a date is a way of saying never.
const FAR: f64 = 3.0 * 365.0;

/// When the next round number of words comes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Forecast {
    /// The number of words.
    pub goal: u32,
    /// Words in hand now, the likely guesses taken off.
    pub held: u32,
    /// Words a week, over the four weeks behind - fewer for a learner newer
    /// than that. Negative when more came loose than took hold.
    pub per_week: Option<f64>,
    /// Days a week with an answer, over the same time.
    pub days_a_week: Option<f64>,
    /// When, at that pace; `None` with the reason in `why_not`.
    pub on: Option<NaiveDate>,
    /// When, with one more such day a week; `None` for a learner who already
    /// studies all seven.
    pub on_with_one_more_day: Option<NaiveDate>,
    pub why_not: Option<WhyNot>,
}

/// Why there is no date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WhyNot {
    /// Less than a fortnight of study: no pace yet.
    TooSoon,
    /// No answer in the last four weeks.
    NotStudying,
    /// As many words came loose as took hold.
    StandingStill,
    /// More than three years away at this pace.
    TooFar,
}

/// The forecast as of `now`; `None` for a learner who has not begun, or who
/// holds the last goal already.
#[must_use]
pub fn of(history: &History, breaks: &[Break], guesses: u32, now: DateTime<Utc>) -> Option<Forecast> {
    let began = history.began().filter(|began| *began <= now)?;
    let held = in_hand(history, now, false).saturating_sub(guesses);
    let goal = GOALS.into_iter().find(|goal| held < *goal)?;
    let none = Forecast {
        goal,
        held,
        per_week: None,
        days_a_week: None,
        on: None,
        on_with_one_more_day: None,
        why_not: None,
    };

    let from = began.max(now - Duration::days(WINDOW));
    let days = days_at_home(from, now, breaks);
    if days < ENOUGH && from == began {
        return Some(Forecast {
            why_not: Some(WhyNot::TooSoon),
            ..none
        });
    }
    let studied = studied_days(history, from, now).len();
    if days == 0 || studied == 0 {
        return Some(Forecast {
            why_not: Some(WhyNot::NotStudying),
            ..none
        });
    }
    // Whole days and whole words, small numbers all.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
    let (gained, days, studied) = (
        i64::from(in_hand(history, now, true)) as f64 - i64::from(in_hand(history, from, true)) as f64,
        days as f64,
        studied as f64,
    );
    let per_week = gained / days * 7.0;
    let days_a_week = (studied / days * 7.0).min(7.0);
    let left = f64::from(goal - held);
    let when = |per_week: f64| {
        let days = (left / per_week * 7.0).ceil();
        // Under three years, checked: it fits.
        #[allow(clippy::cast_possible_truncation)]
        (days <= FAR).then(|| now.date_naive() + Duration::days(days as i64))
    };
    if per_week <= 0.0 {
        return Some(Forecast {
            per_week: Some(per_week),
            days_a_week: Some(days_a_week),
            why_not: Some(WhyNot::StandingStill),
            ..none
        });
    }
    let on = when(per_week);
    Some(Forecast {
        per_week: Some(per_week),
        days_a_week: Some(days_a_week),
        on,
        on_with_one_more_day: (days_a_week <= 6.0).then(|| when(per_week * (days_a_week + 1.0) / days_a_week)).flatten(),
        why_not: on.is_none().then_some(WhyNot::TooFar),
        ..none
    })
}

/// Words sewn or basted at a moment; with `learnt`, without those the
/// learner came with.
fn in_hand(history: &History, at: DateTime<Utc>, learnt: bool) -> u32 {
    let count = history
        .at(at)
        .iter()
        .filter(|card| card.kind == Kind::Word && card.stitch != Stitch::New && !(learnt && card.came_with))
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The UTC days in `[from, to]` with an answer the tutor asked for.
#[must_use]
pub fn studied_days(history: &History, from: DateTime<Utc>, to: DateTime<Utc>) -> HashSet<NaiveDate> {
    history
        .cards
        .iter()
        .flat_map(|card| &card.answers)
        .filter(|answer| answer.source == Source::Asked && answer.at >= from && answer.at <= to)
        .map(|answer| answer.at.date_naive())
        .collect()
}

/// The days from `from` to `to`, both counted, that no break holds the noon
/// of.
fn days_at_home(from: DateTime<Utc>, to: DateTime<Utc>, breaks: &[Break]) -> i64 {
    let count = from
        .date_naive()
        .iter_days()
        .take_while(|day| *day <= to.date_naive())
        .filter(|day| {
            day.and_hms_opt(12, 0, 0)
                .is_none_or(|noon| !breaks.iter().any(|taken| taken.holds(noon.and_utc())))
        })
        .count();
    i64::try_from(count).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Answered, Past};
    use crate::scheduling::Rating;

    fn day(n: i64) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-09-07T09:00:00Z").unwrap().with_timezone(&Utc) + Duration::days(n)
    }

    fn word(n: usize, at: DateTime<Utc>, source: Source) -> Past {
        Past {
            kind: Kind::Word,
            subject: format!("en:w{n}"),
            answers: vec![Answered {
                at,
                rating: Rating::Good,
                source,
                duration_ms: None,
            }],
        }
    }

    /// Three words every other day for `days`, and six hundred declared on
    /// the first evening.
    fn steady(days: i64) -> History {
        let mut cards: Vec<Past> = (0..600).map(|n| word(n, day(0), Source::Declared)).collect();
        for on in (0..days).step_by(2) {
            for _ in 0..3 {
                cards.push(word(cards.len(), day(on), Source::Asked));
            }
        }
        History { cards }
    }

    #[test]
    fn a_date_is_the_pace_run_on() {
        // Sixty days: three words every other day, 90 asked in all.
        let told = of(&steady(60), &[], 0, day(59)).unwrap();
        assert_eq!((told.goal, told.held), (1000, 690));
        // Four weeks back to today, both ends counted, hold 14 evenings of
        // 29 days: 42 words.
        assert!((told.per_week.unwrap() - 42.0 / 29.0 * 7.0).abs() < 1e-9, "{told:?}");
        assert!((told.days_a_week.unwrap() - 14.0 / 29.0 * 7.0).abs() < 1e-9, "{told:?}");
        assert_eq!(told.on, Some(day(59).date_naive() + Duration::days(215)), "310 words at 1.448 a day");
        let sooner = told.on_with_one_more_day.unwrap();
        assert!(sooner < told.on.unwrap() && sooner > day(59).date_naive() + Duration::days(150), "{sooner}");
        assert_eq!(told.why_not, None);
    }

    #[test]
    fn declaring_is_not_a_pace() {
        let mut history = steady(60);
        let before = of(&history, &[], 0, day(59)).unwrap();
        // Two hundred more words of the inventory gone through last night.
        for n in 5000..5200 {
            history.cards.push(word(n, day(58), Source::Declared));
        }
        let after = of(&history, &[], 0, day(59)).unwrap();
        assert_eq!(after.per_week, before.per_week);
        assert_eq!(after.held, 890, "they are words in hand all the same");
        assert_eq!(of(&history, &[], 40, day(59)).unwrap().held, 850, "less the guesses");
        // Nor is the first sentence to bring a word declared long ago.
        for card in history.cards.iter_mut().take(100) {
            card.answers.push(Answered {
                at: day(58),
                rating: Rating::Good,
                source: Source::Asked,
                duration_ms: None,
            });
        }
        let checked = of(&history, &[], 0, day(59)).unwrap();
        assert_eq!((checked.per_week, checked.held), (before.per_week, 890));
    }

    #[test]
    fn a_break_is_not_held_against_the_pace() {
        // Studied up to day 40, away for a fortnight, back on day 54.
        let mut history = steady(40);
        for on in [54, 56, 58] {
            for _ in 0..3 {
                let n = history.cards.len();
                history.cards.push(word(n, day(on), Source::Asked));
            }
        }
        let away = [Break {
            starts_at: day(40),
            ends_at: Some(day(54)),
        }];
        let counted = of(&history, &away, 0, day(59)).unwrap();
        let held_against = of(&history, &[], 0, day(59)).unwrap();
        assert!(counted.per_week.unwrap() > held_against.per_week.unwrap() * 1.8, "{counted:?} {held_against:?}");
    }

    #[test]
    fn no_date_comes_with_its_reason() {
        assert_eq!(of(&History::default(), &[], 0, day(3)), None, "nothing to tell of");
        assert_eq!(of(&steady(10), &[], 0, day(9)).unwrap().why_not, Some(WhyNot::TooSoon));
        assert_eq!(of(&steady(60), &[], 0, day(120)).unwrap().why_not, Some(WhyNot::NotStudying));

        // The same words asked over and over: studied, and no more held.
        let mut same = steady(1);
        for on in 1..60 {
            let answers = &mut same.cards.last_mut().unwrap().answers;
            answers.push(Answered {
                at: day(on),
                rating: Rating::Good,
                source: Source::Asked,
                duration_ms: None,
            });
        }
        assert_eq!(of(&same, &[], 0, day(59)).unwrap().why_not, Some(WhyNot::StandingStill));

        // One word a fortnight.
        let mut slow = steady(1);
        for on in [40, 54] {
            let n = slow.cards.len();
            slow.cards.push(word(n, day(on), Source::Asked));
        }
        let slow = of(&slow, &[], 0, day(59)).unwrap();
        assert_eq!((slow.on, slow.why_not), (None, Some(WhyNot::TooFar)));
    }

    #[test]
    fn past_the_last_goal_there_is_nothing_to_forecast() {
        let cards = (0..5000).map(|n| word(n, day(0), Source::Asked)).collect();
        assert_eq!(of(&History { cards }, &[], 0, day(59)), None);
    }

    #[test]
    fn a_learner_of_every_day_is_not_told_to_find_an_eighth() {
        let mut cards = Vec::new();
        for on in 0..60 {
            cards.push(word(cards.len(), day(on), Source::Asked));
        }
        let told = of(&History { cards }, &[], 0, day(59)).unwrap();
        assert!((told.days_a_week.unwrap() - 7.0).abs() < 1e-9);
        assert_eq!(told.on_with_one_more_day, None);
        assert!(told.on.is_some());
    }
}
