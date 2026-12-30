//! The week as a note: Markdown to read with the Monday coffee, to keep in a
//! notebook, or to put in a letter.
//!
//! Plain Markdown, no front matter: whatever takes text takes it. It says
//! what happened and where things stand, in that order, and does not cheer.

use std::fmt::Write as _;

use chrono::NaiveDate;

use super::changes::{Changes, Named};
use super::estimate::{Cefr, Estimate};
use super::forecast::{Forecast, WhyNot};
use super::week::Week;
use crate::drift::Slip;

/// How many of a list the note names; the rest are a number.
const NAMED: usize = 24;

/// The name the note of a day's week is kept under: `hilvan-2026-W52.md`.
#[must_use]
pub fn file_name(day: NaiveDate) -> String {
    format!("hilvan-{}.md", day.format("%G-W%V"))
}

/// The note.
#[must_use]
pub fn text(week: &Week) -> String {
    let mut out = format!("# Week of {}\n\n", long(week.starts_on));
    if week.so_far {
        let _ = writeln!(out, "So far, as of {}.\n", week.changes.to.format("%-d %B, %H:%M UTC"));
    }
    done(&mut out, week);
    learnt(&mut out, "## Learnt", &week.changes);
    loose(&mut out, &week.slips);
    stand(&mut out, week);
    if let Some(month) = &week.month {
        month_behind(&mut out, month);
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

/// What was done: the days, the answers, the minutes.
fn done(out: &mut String, week: &Week) {
    // A day the learner came back on is a day of study, not of the break.
    let away = week.days.iter().filter(|day| day.away && day.answers == 0).count();
    if week.studied == 0 {
        out.push_str(if away == week.days.len() {
            "A week off: nothing was asked and nothing is owed for it.\n\n"
        } else {
            "No answers this week.\n\n"
        });
        return;
    }
    let _ = write!(
        out,
        "**{} of {}**, {}, {}",
        week.studied,
        count(week.days.len(), "day"),
        count(usize::try_from(week.answers).unwrap_or(usize::MAX), "answer"),
        time(week.ms)
    );
    if week.lessons_ms > 0 {
        let _ = write!(out, " - {} of it in lessons", time(week.lessons_ms));
    }
    if away > 0 {
        let _ = write!(out, "; {} on a break", count(away, "day"));
    }
    out.push_str(".\n\n");
    let row = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    out.push_str(&row(week.days.iter().map(|day| day.on.format("%a").to_string()).collect()));
    out.push_str(&row(week.days.iter().map(|_| "---".to_string()).collect()));
    out.push_str(&row(week
        .days
        .iter()
        .map(|day| match (day.answers, day.away) {
            (0, true) => "off".to_string(),
            (0, false) => "-".to_string(),
            _ => time(day.ms),
        })
        .collect()));
    out.push('\n');
}

/// What was started and what took hold.
fn learnt(out: &mut String, heading: &str, changes: &Changes) {
    let mut lines = Vec::new();
    let mut line = |list: &[Named], one: &str, rest: &str| {
        if !list.is_empty() {
            lines.push(format!("- **{}** {rest}: {}\n", count(list.len(), one), names(list.iter().map(name))));
        }
    };
    line(&changes.words.started, "word", "first asked");
    line(&changes.words.sewn, "word", "sewn");
    line(&changes.formulas.started, "formula", "begun");
    line(&changes.formulas.sewn, "formula", "sewn");
    if !changes.checked.is_empty() {
        lines.push(format!(
            "- **{}** you said you knew, asked for the first time\n",
            count(changes.checked.len(), "word")
        ));
    }
    if changes.declared > 0 {
        lines.push(format!("- **{}** declared known in the word check\n", count(changes.declared, "word")));
    }
    if !lines.is_empty() {
        let _ = write!(out, "{heading}\n\n{}\n", lines.concat());
    }
}

/// What slipped.
fn loose(out: &mut String, slips: &[Slip]) {
    if slips.is_empty() {
        return;
    }
    let each = slips.iter().map(|slip| {
        let gloss = slip.gloss.as_ref().map(|gloss| format!(" ({gloss})")).unwrap_or_default();
        format!("{}{gloss}", slip.name)
    });
    let _ = writeln!(out, "## Came loose\n\n**{}** did not come back when asked: {}\n", slips.len(), names(each));
}

/// Where the learner stands.
fn stand(out: &mut String, week: &Week) {
    let (was, is) = (&week.changes.estimate.from, &week.changes.estimate.to);
    let mut lines = vec![level(was, is)];
    if let Some(forecast) = &week.forecast {
        lines.push(ahead(forecast));
    }
    if let Some(page) = &week.changes.reference {
        lines.push(format!(
            "**{} of every 100 words** of the reference text are yours{}.",
            page.to.percent,
            moved(page.from.percent, page.to.percent, "a week ago")
        ));
    }
    let _ = writeln!(out, "## Where you stand\n\n- {}\n", lines.join("\n- "));
}

fn moved(was: u32, is: u32, when: &str) -> String {
    if was == is {
        ", as they were ".to_string() + when
    } else {
        format!(", {was} {when}")
    }
}

/// The level, the two halves it is read from, and what the next one takes.
fn level(was: &Estimate, is: &Estimate) -> String {
    let named = |level: Option<Cefr>| level.map_or_else(|| "short of A1".to_string(), |level| level.to_string());
    let mut text = match is.level {
        Some(level) => format!("About **{level}**"),
        None => "Short of **A1** so far".to_string(),
    };
    if was.level != is.level {
        let _ = write!(text, ", {} a week ago", named(was.level));
    }
    let words = &is.words;
    let _ = write!(text, ". Words: {}, {} of the commonest {}", named(words.level), words.held, words.of);
    if words.unasked > 0 {
        let _ = write!(text, " at least - the word check has {} still to ask", words.unasked);
    }
    if let Some(next) = words.next {
        let _ = write!(text, "; {} takes {} more", next.level, next.words);
    }
    if !is.formulas.is_empty() {
        let of = is
            .formulas
            .iter()
            .map(|of| format!("{} of {} at {}", of.sewn, of.formulas, of.level))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = write!(text, ". Formulas: {}, sewn {of}", named(is.formulas_level));
    }
    text + "."
}

/// The forecast in a sentence.
fn ahead(forecast: &Forecast) -> String {
    let goal = forecast.goal;
    match (forecast.why_not, forecast.on) {
        (Some(WhyNot::TooSoon), _) => format!("**{goal} words** is next; the date comes after two weeks of study."),
        (Some(WhyNot::NotStudying), _) => format!("**{goal} words** is next, and nothing has been asked for four weeks."),
        (Some(WhyNot::StandingStill), _) => {
            format!("**{goal} words** is next, and the words in hand are no more than four weeks ago.")
        }
        (None, Some(on)) => {
            let pace = match (forecast.per_week, forecast.days_a_week) {
                (Some(words), Some(days)) => format!(", at the pace of the last four weeks: {words:.0} words and {} a week", tenths(days)),
                _ => String::new(),
            };
            let sooner = forecast
                .on_with_one_more_day
                .map(|on| format!(". One more day a week makes it {}", long(on)))
                .unwrap_or_default();
            format!("**{goal} words around {}**{pace}{sooner}.", long(on))
        }
        (_, None) | (Some(WhyNot::TooFar), _) => format!("**{goal} words** is more than three years away at the pace of the last four weeks."),
    }
}

/// The month that ended, against the one before.
fn month_behind(out: &mut String, month: &Changes) {
    let _ = writeln!(out, "## {}\n", month.to.format("%B %Y"));
    let mut lines = Vec::new();
    let mut line = |many: usize, one: &str, rest: &str| {
        if many > 0 {
            lines.push(format!("{} {rest}", count(many, one)));
        }
    };
    line(month.words.started.len(), "word", "first asked");
    line(month.words.sewn.len(), "word", "sewn");
    line(month.words.loosened.len(), "word", "come loose");
    line(month.formulas.sewn.len(), "formula", "sewn");
    if lines.is_empty() {
        out.push_str("Nothing moved.\n");
    } else {
        let _ = writeln!(out, "{}.", lines.join(", "));
    }
    let (was, is) = (&month.estimate.from, &month.estimate.to);
    let _ = write!(
        out,
        "\nWords in hand among the commonest {}: {}, {} a month before.",
        is.words.of, is.words.held, was.words.held
    );
    if let Some(page) = &month.reference {
        let _ = write!(
            out,
            " Of the reference text, {} of every 100 words{}.",
            page.to.percent,
            moved(page.from.percent, page.to.percent, "a month before")
        );
    }
    out.push('\n');
}

fn name(named: &Named) -> String {
    named
        .gloss
        .as_ref()
        .map_or_else(|| named.name.clone(), |gloss| format!("{} ({gloss})", named.name))
}

/// The first of a list, and how many more there are.
fn names(all: impl ExactSizeIterator<Item = String>) -> String {
    // One more is named rather than counted: "and 1 more" is as long as it.
    let many = all.len();
    let shown = if many <= NAMED + 1 { many } else { NAMED };
    let mut text = all.take(shown).collect::<Vec<_>>().join(", ");
    if many > shown {
        let _ = write!(text, " and {} more", many - shown);
    }
    text
}

fn count(many: usize, one: &str) -> String {
    format!("{many} {one}{}", if many == 1 { "" } else { "s" })
}

/// A length of time as it is said: `40 min`, `2 h 5 min`.
fn time(ms: i64) -> String {
    // To the nearest, so that the days add up to the week.
    let minutes = (ms + 30_000) / 60_000;
    match (minutes / 60, minutes % 60) {
        // Nobody who answered reads "0 min".
        (0, minutes) => format!("{} min", minutes.max(1)),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// `4 days`, `4.5 days`.
fn tenths(days: f64) -> String {
    let text = format!("{days:.1}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    format!("{text} day{}", if text == "1" { "" } else { "s" })
}

fn long(day: NaiveDate) -> String {
    day.format("%-d %B %Y").to_string()
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Duration, Utc};

    use super::*;
    use crate::progress::changes::{Between, Moved};
    use crate::progress::estimate::{FormulasOf, Step, WordsHalf};
    use crate::progress::reference::Point;
    use crate::progress::week::Day;

    fn on(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    fn named(name: &str, gloss: Option<&str>) -> Named {
        Named {
            id: format!("en:{name}"),
            name: name.to_string(),
            gloss: gloss.map(str::to_string),
        }
    }

    fn estimate(held: u32, level: Cefr) -> Estimate {
        Estimate {
            level: Some(level),
            words: WordsHalf {
                level: Some(level),
                held,
                of: 5000,
                guesses: 0,
                unasked: 0,
                next: Some(Step {
                    level: Cefr::B1,
                    words: 2750 - held,
                }),
            },
            formulas: vec![
                FormulasOf {
                    level: Cefr::A1,
                    formulas: 18,
                    sewn: 17,
                },
                FormulasOf {
                    level: Cefr::A2,
                    formulas: 16,
                    sewn: 4,
                },
            ],
            formulas_level: Some(Cefr::A1),
        }
    }

    fn point(percent: u32) -> Point {
        Point {
            at: on("2026-12-27T00:00:00Z"),
            coverage: hilvan_core::cover::Coverage::default(),
            percent,
        }
    }

    fn week() -> Week {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let day = |n: i64, answers, minutes: i64, away| Day {
            on: monday + Duration::days(n),
            answers,
            ms: minutes * 60_000,
            away,
        };
        Week {
            starts_on: monday,
            ends_on: monday + Duration::days(6),
            so_far: false,
            days: vec![
                day(0, 60, 12, false),
                day(1, 0, 0, false),
                day(2, 80, 38, false),
                day(3, 1, 1, false),
                day(4, 0, 0, true),
                day(5, 0, 0, true),
                day(6, 40, 9, false),
            ],
            studied: 4,
            answers: 181,
            ms: 60 * 60_000,
            lessons_ms: 25 * 60_000,
            changes: Changes {
                from: on("2026-12-20T23:59:59.999Z"),
                to: on("2026-12-27T23:59:59.999Z"),
                words: Moved {
                    started: vec![named("house", Some("дом")), named("glove", None)],
                    sewn: vec![named("tired", Some("усталый"))],
                    loosened: Vec::new(),
                },
                formulas: Moved {
                    sewn: vec![named("to be", None)],
                    ..Moved::default()
                },
                declared: 3,
                checked: vec![named("late", None), named("early", None)],
                estimate: Between {
                    from: estimate(1490, Cefr::A1),
                    to: estimate(1512, Cefr::A2),
                },
                reference: Some(Between {
                    from: point(69),
                    to: point(71),
                }),
            },
            slips: Vec::new(),
            forecast: Some(Forecast {
                goal: 2000,
                held: 1530,
                per_week: Some(21.4),
                days_a_week: Some(4.5),
                on: NaiveDate::from_ymd_opt(2027, 6, 1),
                on_with_one_more_day: NaiveDate::from_ymd_opt(2027, 5, 4),
                why_not: None,
            }),
            month: None,
        }
    }

    #[test]
    fn a_week_reads_from_what_was_done_to_where_it_leaves_you() {
        assert_eq!(
            text(&week()),
            "# Week of 21 December 2026

**4 of 7 days**, 181 answers, 1 h - 25 min of it in lessons; 2 days on a break.

| Mon | Tue | Wed | Thu | Fri | Sat | Sun |
| --- | --- | --- | --- | --- | --- | --- |
| 12 min | - | 38 min | 1 min | off | off | 9 min |

## Learnt

- **2 words** first asked: house (дом), glove
- **1 word** sewn: tired (усталый)
- **1 formula** sewn: to be
- **2 words** you said you knew, asked for the first time
- **3 words** declared known in the word check

## Where you stand

- About **A2**, A1 a week ago. Words: A2, 1512 of the commonest 5000; B1 takes 1238 more. Formulas: A1, sewn 17 of 18 at A1, 4 of 16 at A2.
- **2000 words around 1 June 2027**, at the pace of the last four weeks: 21 words and 4.5 days a week. One more day a week makes it 4 May 2027.
- **71 of every 100 words** of the reference text are yours, 69 a week ago.
"
        );
        assert_eq!(file_name(week().starts_on), "hilvan-2026-W52.md");
        assert_eq!(
            file_name(NaiveDate::from_ymd_opt(2027, 1, 3).unwrap()),
            "hilvan-2026-W53.md",
            "a Sunday of the old year's last week"
        );
    }

    #[test]
    fn a_week_with_nothing_in_it_does_not_scold() {
        let mut quiet = week();
        quiet.studied = 0;
        quiet.changes.words = Moved::default();
        quiet.changes.formulas = Moved::default();
        quiet.changes.checked.clear();
        quiet.changes.declared = 0;
        assert!(text(&quiet).contains("No answers this week.\n\n## Where you stand"), "{}", text(&quiet));
        for day in &mut quiet.days {
            day.answers = 0;
            day.away = true;
        }
        assert!(text(&quiet).contains("A week off: nothing was asked and nothing is owed for it."));
    }

    #[test]
    fn a_long_list_names_the_first_and_counts_the_rest() {
        let many = |count: usize| names((0..count).map(|n| format!("w{n}")));
        assert!(many(25).ends_with("w23, w24"), "one more is named: {}", many(25));
        assert!(many(26).ends_with("w23 and 2 more"), "{}", many(26));
    }

    #[test]
    fn the_month_that_ended_is_told_under_its_own_heading() {
        let mut last = week();
        let mut month = last.changes.clone();
        month.words.loosened = vec![named("late", None)];
        last.month = Some(month);
        let text = text(&last);
        assert!(
            text.ends_with(
                "## December 2026\n\n2 words first asked, 1 word sewn, 1 word come loose, 1 formula sewn.\n\nWords in hand among the commonest 5000: 1512, 1490 a month before. Of the reference text, 71 of every 100 words, 69 a month before.\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_time_is_said_as_people_say_it() {
        let said: Vec<String> = [1, 80_000, 100_000, 3_600_000, 7_500_000].into_iter().map(time).collect();
        assert_eq!(said, ["1 min", "1 min", "2 min", "1 h", "2 h 5 min"]);
        assert_eq!(
            (tenths(1.0), tenths(4.46), tenths(5.0)),
            ("1 day".to_string(), "4.5 days".to_string(), "5 days".to_string())
        );
    }
}
