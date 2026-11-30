//! Lessons as a podcast: a private feed a podcast app subscribes to.
//!
//! A phone's podcast app already does what a walk needs - it fetches new
//! episodes on its own, keeps them offline, plays with the screen locked,
//! skips by chapter - and does it better than a web page can. So the stand
//! publishes its lessons as an RSS feed, each lesson an episode with its
//! chapters, at an address with a secret in it: a podcast app cannot sign
//! in, and the address is the key. A new address retires the old one.
//!
//! What was heard is still graded in the tutor: a podcast app does not say
//! which phrases came in the pause.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::BuildHasher;

use anyhow::{Context, Result};
use serde_json::json;
use sqlx::SqlitePool;
use subtle::ConstantTimeEq;

use super::{Kind, Lesson, State};

/// Where the feed's secret is kept.
const SETTING: &str = "feed.token";

/// The secret in the feed's address, when there is a feed.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn token(pool: &SqlitePool) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(SETTING)
        .fetch_optional(pool)
        .await
        .context("failed to read the feed's address")
}

/// Opens the feed at a new address, retiring the one before.
///
/// # Errors
///
/// Fails when the database rejects the write.
pub async fn open(pool: &SqlitePool) -> Result<String> {
    let token = crate::auth::new_token();
    sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
        .bind(SETTING)
        .bind(&token)
        .execute(pool)
        .await
        .context("failed to open the feed")?;
    Ok(token)
}

/// Closes the feed: its address answers nothing any more.
///
/// # Errors
///
/// Fails when the database rejects the write.
pub async fn close(pool: &SqlitePool) -> Result<()> {
    sqlx::query("DELETE FROM settings WHERE key = ?")
        .bind(SETTING)
        .execute(pool)
        .await
        .context("failed to close the feed")?;
    Ok(())
}

/// Whether `given` is the feed's secret, compared in constant time.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn admits(pool: &SqlitePool, given: &str) -> Result<bool> {
    Ok(token(pool)
        .await?
        .is_some_and(|token| token.len() == given.len() && bool::from(token.as_bytes().ct_eq(given.as_bytes()))))
}

/// The feed's address on the stand, without the scheme and host.
#[must_use]
pub fn path(token: &str) -> String {
    format!("/api/feed/{token}")
}

/// How many bytes each ready lesson's file is, by id: what an episode's
/// enclosure has to say.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn sizes(pool: &SqlitePool) -> Result<HashMap<i64, i64>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as("SELECT id, length(bytes) FROM lesson WHERE state = 'ready' AND bytes IS NOT NULL")
        .fetch_all(pool)
        .await
        .context("failed to read the size of the lessons")?;
    Ok(rows.into_iter().collect())
}

/// The feed itself: every ready lesson an episode, the latest first, with
/// its file and its chapters at addresses under `base` - the stand as the
/// podcast app reached it.
#[must_use]
pub fn rss<S: BuildHasher>(lessons: &[Lesson], sizes: &HashMap<i64, i64, S>, base: &str, token: &str) -> String {
    let at = format!("{base}{}", path(token));
    let mut out = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<rss version=\"2.0\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\" ",
        "xmlns:podcast=\"https://podcastindex.org/namespace/1.0\">\n<channel>\n",
    ));
    let _ = write!(
        out,
        concat!(
            "<title>hilvan lessons</title>\n",
            "<link>{base}/</link>\n",
            "<description>Today's cards as audio lessons, from your hilvan tutor.</description>\n",
            "<language>en</language>\n",
            "<itunes:author>hilvan</itunes:author>\n",
            "<itunes:image href=\"{base}/icon-512.png\"/>\n",
            "<itunes:explicit>false</itunes:explicit>\n",
            // A private feed: no directory lists it, and no service may take
            // it over.
            "<itunes:block>Yes</itunes:block>\n",
            "<podcast:locked>yes</podcast:locked>\n",
        ),
        base = escape(base)
    );
    let mut ready: Vec<&Lesson> = lessons.iter().filter(|lesson| lesson.state == State::Ready).collect();
    ready.sort_by_key(|lesson| std::cmp::Reverse((lesson.built_at, lesson.id)));
    for lesson in ready {
        let Some(size) = sizes.get(&lesson.id) else { continue };
        let length_ms = lesson.length_ms.unwrap_or(0);
        let published = lesson.built_at.unwrap_or(lesson.asked_at).to_rfc2822();
        let mut description = match lesson.kind {
            Kind::Recall => String::from("Answer aloud in the pause, then grade what you heard in hilvan."),
            Kind::Echo => String::from("Say each phrase after the voice. Nothing to grade."),
        };
        match lesson.stand_in {
            0 => {}
            1 => description.push_str(" One phrase is in the stand-in voice."),
            many => {
                let _ = write!(description, " {many} phrases are in the stand-in voice.");
            }
        }
        for phrase in &lesson.phrases {
            let _ = write!(description, "\n{} - {}", phrase.target, phrase.native);
        }
        let _ = write!(
            out,
            concat!(
                "<item>\n",
                "<title>{title}</title>\n",
                "<description>{description}</description>\n",
                "<guid isPermaLink=\"false\">hilvan-lesson-{id}</guid>\n",
                "<pubDate>{published}</pubDate>\n",
                "<enclosure url=\"{at}/lessons/{id}/audio.mp3\" length=\"{size}\" type=\"audio/mpeg\"/>\n",
                "<itunes:duration>{seconds}</itunes:duration>\n",
                "<itunes:episodeType>full</itunes:episodeType>\n",
                "<podcast:chapters url=\"{at}/lessons/{id}/chapters.json\" type=\"application/json+chapters\"/>\n",
                "</item>\n",
            ),
            title = escape(&lesson.title()),
            description = escape(&description),
            id = lesson.id,
            published = published,
            at = escape(&at),
            size = size,
            seconds = (length_ms + 500) / 1_000,
        );
    }
    out.push_str("</channel>\n</rss>\n");
    out
}

/// A lesson's chapters in the podcast namespace's JSON: a chapter for every
/// time a phrase is heard or asked, titled by the phrase.
#[must_use]
pub fn chapters(lesson: &Lesson) -> serde_json::Value {
    #[allow(clippy::cast_precision_loss)]
    let seconds = |ms: i64| ms as f64 / 1_000.0;
    let chapters: Vec<serde_json::Value> = lesson
        .chapters
        .iter()
        .filter_map(|stretch| {
            let phrase = lesson.phrases.get(stretch.phrase)?;
            Some(json!({
                "startTime": seconds(stretch.start_ms),
                "endTime": seconds(stretch.end_ms),
                "title": phrase.target,
            }))
        })
        .collect();
    json!({ "version": "1.2.0", "title": lesson.title(), "chapters": chapters })
}

/// Text as XML takes it between tags and in attributes.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Characters XML 1.0 cannot carry at all.
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\r' | '\t') => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lesson::{Origin, Phrase, Stretch};
    use crate::study::CardRef;
    use chrono::{DateTime, NaiveDate, Utc};
    use hilvan_core::lesson::{Asks, Turn};

    fn lesson(id: i64, state: State) -> Lesson {
        let at = DateTime::parse_from_rfc3339("2026-11-30T00:05:00Z").unwrap().with_timezone(&Utc);
        Lesson {
            id,
            asked_at: at,
            day: NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
            kind: Kind::Recall,
            origin: Origin::Morning,
            minutes: 15,
            state,
            error: None,
            done: 0,
            total: 0,
            built_at: Some(at + chrono::Duration::seconds(id)),
            length_ms: Some(61_400),
            credits: 0,
            stand_in: 1,
            graded_at: None,
            phrases: vec![Phrase {
                card: CardRef::Word { id: "en:home".to_string() },
                native: "Я <дома> & \"тут\"".to_string(),
                target: "I'm at home.".to_string(),
                asks: Asks::Recognise,
                fresh: false,
            }],
            chapters: vec![Stretch {
                phrase: 0,
                turn: Turn::Asked,
                start_ms: 0,
                end_ms: 4_500,
            }],
        }
    }

    #[test]
    fn the_feed_lists_the_ready_lessons_latest_first_with_their_files_and_chapters() {
        let lessons = [lesson(1, State::Ready), lesson(2, State::Building), lesson(3, State::Ready)];
        let sizes = HashMap::from([(1, 1_000), (3, 3_000)]);
        let xml = rss(&lessons, &sizes, "https://tutor.example", "abc");
        assert!(xml.starts_with("<?xml"));
        assert_eq!(xml.matches("<item>").count(), 2, "a lesson being made is not an episode yet");
        let first = xml.find("hilvan-lesson-3").unwrap();
        let second = xml.find("hilvan-lesson-1").unwrap();
        assert!(first < second, "the latest first");
        assert!(xml.contains("<enclosure url=\"https://tutor.example/api/feed/abc/lessons/3/audio.mp3\" length=\"3000\" type=\"audio/mpeg\"/>"));
        assert!(xml.contains("<podcast:chapters url=\"https://tutor.example/api/feed/abc/lessons/1/chapters.json\""));
        assert!(xml.contains("<itunes:duration>61</itunes:duration>"));
        assert!(xml.contains("<itunes:block>Yes</itunes:block>"), "no directory lists a private feed");
        assert!(xml.contains("Я &lt;дома&gt; &amp; &quot;тут&quot;"), "text is escaped: {xml}");
        assert!(xml.contains("One phrase is in the stand-in voice."), "{xml}");
    }

    #[test]
    fn chapters_are_titled_by_their_phrase_in_seconds() {
        let chapters = chapters(&lesson(1, State::Ready));
        assert_eq!(chapters["version"], "1.2.0");
        assert_eq!(chapters["chapters"][0]["title"], "I'm at home.");
        assert_eq!(chapters["chapters"][0]["endTime"], 4.5);
    }

    #[tokio::test]
    async fn the_feed_admits_its_secret_and_nothing_else_and_a_new_one_retires_the_old() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        assert!(!admits(&pool, "").await.unwrap(), "no feed: nothing is admitted");
        let first = open(&pool).await.unwrap();
        assert!(admits(&pool, &first).await.unwrap());
        assert!(!admits(&pool, &first[..10]).await.unwrap());
        let second = open(&pool).await.unwrap();
        assert!(!admits(&pool, &first).await.unwrap(), "the old address is retired");
        assert!(admits(&pool, &second).await.unwrap());
        close(&pool).await.unwrap();
        assert!(!admits(&pool, &second).await.unwrap());
    }
}
