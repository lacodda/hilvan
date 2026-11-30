//! An audio lesson end to end: made from the queue, said by stand-in
//! engines, spliced by the real ffmpeg, priced before a paid credit is
//! spent, and answered by ear through the router.
//!
//! ffmpeg is `HILVAN_FFMPEG` or the one on the path; CI installs it, and a
//! machine without it fails here rather than passing for nothing.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tower::ServiceExt;

use hilvan::lesson::{self, Kind, Lessons, Origin, State};
use hilvan::study::{self, Answer, Asked, Sent, Turn};
use hilvan::voice::{ElevenLabs, Piper, Voices};

fn ffmpeg() -> PathBuf {
    std::env::var_os("HILVAN_FFMPEG").map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from)
}

/// Half a second of a tone at 16 kHz, as Piper answers: something ffmpeg
/// can decode, and something a lesson can be measured by.
fn wav() -> Vec<u8> {
    let rate: u32 = 16_000;
    let samples: u32 = 8_000;
    let data = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for n in 0..samples {
        #[allow(clippy::cast_possible_truncation)]
        let value = ((f64::from(n) * 0.17).sin() * 6_000.0) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

/// A Piper service with a Russian and an English voice, counting the lines
/// it is asked to say.
async fn piper() -> (String, Arc<AtomicUsize>) {
    piper_speaking(true).await
}

/// A Piper service with a Russian voice, and an English one when asked for.
async fn piper_speaking(english: bool) -> (String, Arc<AtomicUsize>) {
    let said = Arc::new(AtomicUsize::new(0));
    let counter = said.clone();
    let voices = if english {
        json!({
            "ru_RU-irina-medium": { "language": { "code": "ru_RU", "family": "ru" } },
            "en_US-lessac-medium": { "language": { "code": "en_US", "family": "en" } },
        })
    } else {
        json!({ "ru_RU-irina-medium": { "language": { "code": "ru_RU", "family": "ru" } } })
    };
    let app = Router::new()
        .route("/voices", get(move || async move { Json(voices) }))
        .route(
            "/info",
            get(|| async { Json(json!({ "voice": { "name": "ru_RU-irina-medium" }, "last": null })) }),
        )
        .route(
            "/synthesize",
            post(move || {
                let said = counter.clone();
                async move {
                    said.fetch_add(1, Ordering::SeqCst);
                    ([(header::CONTENT_TYPE, "audio/wav")], wav()).into_response()
                }
            }),
        );
    (serve(app).await, said)
}

/// An `ElevenLabs` account with `left` credits of its month, counting the
/// lines it is asked to say.
async fn elevenlabs(left: i64) -> (String, Arc<AtomicUsize>) {
    let said = Arc::new(AtomicUsize::new(0));
    let counter = said.clone();
    let app = Router::new()
        .route(
            "/v1/voices",
            get(|| async { Json(json!({ "voices": [{ "voice_id": "rachel-id", "name": "Rachel" }] })) }),
        )
        .route(
            "/v1/user/subscription",
            get(move || async move {
                Json(json!({
                    "character_count": 30_000 - left,
                    "character_limit": 30_000,
                    "next_character_count_reset_unix": 4_102_444_800_i64,
                }))
            }),
        )
        .route(
            "/v1/text-to-speech/{voice}",
            post(move || {
                let said = counter.clone();
                async move {
                    said.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::PAYMENT_REQUIRED, "nothing should have been said").into_response()
                }
            }),
        );
    (serve(app).await, said)
}

/// A learner a month into a pack of two formulas and a word: the first
/// formula answered long ago and due again, the second never started.
async fn learner() -> SqlitePool {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
    let toml = r#"
id = "t"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "be"
name = "To be"
pattern = "<pronoun> + am/is/are + <rest>"
explanation = "Связка обязательна."
order = 10

  [[formula.sample]]
  native = "Я дома."
  target = "I am at home."
  words = ["home"]

  [[formula.sample]]
  native = "Он устал."
  target = "He is tired."

[[formula]]
id = "lets"
name = "Let's"
pattern = "Let's + verb"
explanation = "Let's - это предложение сделать что-то вместе."
order = 20

  [[formula.sample]]
  native = "Пойдём."
  target = "Let's go."

[[word]]
lemma = "home"
gloss = "дом"
"#;
    hilvan::pack::load(&pool, &toml::from_str(toml).unwrap()).await.unwrap();
    let formula = study::formula(&pool, "be").await.unwrap();
    let sent = Sent {
        answer_id: "long-ago".to_string(),
        answered_at: at("2026-01-01T09:00:00Z"),
        answer: Answer::Produce {
            turns: vec![Turn {
                asked: Asked::Sample(formula.samples[0].sentence),
                typed: "I am at home.".to_string(),
            }],
            easy: false,
            duration_ms: None,
        },
    };
    study::review(&pool, "be", sent, at("2026-01-01T09:00:00Z")).await.unwrap();
    pool
}

fn at(moment: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(moment).unwrap().with_timezone(&Utc)
}

/// A month on: the first formula is long due.
fn now() -> DateTime<Utc> {
    at("2026-02-01T07:00:00Z")
}

#[tokio::test]
async fn a_lesson_is_made_of_the_queue_and_kept_with_its_chapters() {
    let pool = learner().await;
    let (url, said) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let lessons = Lessons::new(ffmpeg());

    let id = lessons.make_now(&pool, &voices, Kind::Recall, 15, now()).await.unwrap();
    let made = lesson::get(&pool, id).await.unwrap().unwrap();
    assert_eq!(made.state, State::Ready, "{:?}", made.error);
    assert_eq!(made.done, made.total, "every line said");
    assert_eq!((made.kind, made.origin, made.day), (Kind::Recall, Origin::Asked, now().date_naive()));
    assert_eq!(made.stand_in, 0, "Piper is the voice here, not a stand-in for one");

    // What is due first: the formula answered a month ago, asked; then the
    // new one, heard first; the word of a sentence met comes too.
    let targets: Vec<&str> = made.phrases.iter().map(|phrase| phrase.target.as_str()).collect();
    assert_eq!(
        made.phrases[0].card,
        study::CardRef::Formula {
            id: "be".to_string(),
            direction: hilvan::scheduling::Direction::Produce
        }
    );
    assert!(targets.contains(&"Let's go."), "the new formula is in it: {targets:?}");
    let new = made.phrases.iter().position(|phrase| phrase.target == "Let's go.").unwrap();
    assert!(made.phrases[new].fresh);
    let first = made.chapters.iter().find(|chapter| chapter.phrase == new).unwrap();
    assert_eq!(first.turn, hilvan_core::lesson::Turn::Heard, "a new phrase is heard before it is asked");

    let length = made.length_ms.unwrap();
    assert!(length > 0 && length <= 15 * 60_000);
    assert_eq!(made.chapters.last().unwrap().end_ms, length);

    let audio = lesson::audio(&pool, id).await.unwrap().unwrap();
    assert_eq!(&audio[..3], b"ID3");
    let chaps = audio.windows(4).filter(|window| *window == b"CHAP").count();
    assert_eq!(chaps, made.chapters.len(), "a chapter of the file for every stretch");

    // A second lesson says nothing new: every line is in the cache.
    let before = said.load(Ordering::SeqCst);
    assert!(before > 0);
    lessons.make_now(&pool, &voices, Kind::Recall, 15, now()).await.unwrap();
    assert_eq!(said.load(Ordering::SeqCst), before, "a line was said twice");
}

#[tokio::test]
async fn what_the_month_cannot_pay_for_is_said_by_the_stand_in_and_the_lesson_says_so() {
    let pool = learner().await;
    let (piper_url, piper_said) = piper().await;
    let (url, said) = elevenlabs(3).await;
    let voices = Voices::new(Some(Piper::new(&piper_url).unwrap()), Some(ElevenLabs::new("sk_test", &url).unwrap()));

    let id = Lessons::new(ffmpeg()).make_now(&pool, &voices, Kind::Recall, 15, now()).await.unwrap();
    let made = lesson::get(&pool, id).await.unwrap().unwrap();
    assert_eq!(made.state, State::Ready, "{:?}", made.error);
    assert_eq!(said.load(Ordering::SeqCst), 0, "a paid line was said that the month could not pay for");
    assert!(piper_said.load(Ordering::SeqCst) > 0);
    assert_eq!(
        made.stand_in,
        i64::try_from(made.phrases.len()).unwrap(),
        "three credits pay for no phrase: every one is the stand-in's, and the lesson says so"
    );
    assert_eq!(made.credits, 0);
}

#[tokio::test]
async fn a_lesson_the_month_cannot_pay_for_and_nothing_can_stand_in_for_is_not_started() {
    let pool = learner().await;
    let (piper_url, _) = piper_speaking(false).await;
    let (url, said) = elevenlabs(3).await;
    let voices = Voices::new(Some(Piper::new(&piper_url).unwrap()), Some(ElevenLabs::new("sk_test", &url).unwrap()));

    let error = Lessons::new(ffmpeg()).make_now(&pool, &voices, Kind::Recall, 15, now()).await.unwrap_err();
    let said_why = format!("{error:#}");
    assert!(said_why.contains("credits") && said_why.contains("3 are left"), "{said_why}");
    assert_eq!(said.load(Ordering::SeqCst), 0, "a paid line was said before the lesson was priced");
    let failed = lesson::list(&pool).await.unwrap();
    assert_eq!(failed[0].state, State::Failed);
    assert!(failed[0].error.as_deref().is_some_and(|error| error.contains("credits")));
}

#[tokio::test]
async fn an_echo_lesson_asks_nothing_and_says_no_meaning() {
    let pool = learner().await;
    let (url, _) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let id = Lessons::new(ffmpeg()).make_now(&pool, &voices, Kind::Echo, 15, now()).await.unwrap();
    let made = lesson::get(&pool, id).await.unwrap().unwrap();
    assert_eq!(made.state, State::Ready, "{:?}", made.error);
    assert_eq!(made.kind, Kind::Echo);
    assert_ne!(made.phrases.len(), 0, "an echo lesson of nothing");
    assert!(
        made.chapters.iter().all(|chapter| chapter.turn == hilvan_core::lesson::Turn::Heard),
        "nothing in an echo lesson is asked, so nothing is graded"
    );
    // Only the language being learnt is said: a line a phrase, slow for the
    // new one - far fewer lines than a recall lesson of the same phrases.
    assert!(
        made.total <= i64::try_from(made.phrases.len() * 2).unwrap(),
        "{} lines for {} phrases",
        made.total,
        made.phrases.len()
    );
}

fn days_after(days: i64) -> chrono::NaiveDate {
    now().date_naive() + chrono::Duration::days(days)
}

#[tokio::test]
async fn a_week_made_from_nothing_hears_a_new_phrase_as_new_once() {
    let pool = learner().await;
    let (url, _) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let made = Lessons::new(ffmpeg()).make_week_now(&pool, &voices, 15, now()).await.unwrap();
    assert_eq!(made.len(), 7);
    let mut kept = lesson::list(&pool).await.unwrap();
    kept.sort_by_key(|lesson| lesson.day);
    assert_eq!(
        kept.iter().map(|lesson| lesson.day).collect::<Vec<_>>(),
        (0..7).map(days_after).collect::<Vec<_>>()
    );
    let new_on: Vec<chrono::NaiveDate> = kept
        .iter()
        .filter(|lesson| lesson.phrases.iter().any(|phrase| phrase.fresh && phrase.target == "Let's go."))
        .map(|lesson| lesson.day)
        .collect();
    assert_eq!(
        new_on,
        [days_after(0)],
        "the new formula is led in on the first day, and taken as heard after it"
    );
}

#[tokio::test]
async fn a_week_is_made_ahead_each_day_from_the_queue_as_it_will_stand_and_the_record_is_left_alone() {
    let pool = learner().await;
    let (url, _) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let lessons = Lessons::new(ffmpeg());
    let answers_before: i64 = sqlx::query_scalar("SELECT count(*) FROM review").fetch_one(&pool).await.unwrap();

    // Today has its lesson already: the week is made around it.
    let today = lessons.make_now(&pool, &voices, Kind::Recall, 15, now()).await.unwrap();
    lessons.make_week_now(&pool, &voices, 15, now()).await.unwrap();

    let kept = lesson::list(&pool).await.unwrap();
    let mut days: Vec<chrono::NaiveDate> = kept.iter().filter(|lesson| lesson.state == State::Ready).map(|lesson| lesson.day).collect();
    days.sort_unstable();
    days.dedup();
    assert_eq!(days, (0..7).map(days_after).collect::<Vec<_>>(), "a lesson for each of the seven days");
    assert!(kept.iter().any(|lesson| lesson.id == today), "today's lesson is kept, not made again");
    let ahead: Vec<&lesson::Lesson> = kept.iter().filter(|lesson| lesson.origin == Origin::Ahead).collect();
    assert_eq!(ahead.len(), 6);
    assert!(
        ahead.iter().all(|lesson| lesson.state == State::Ready),
        "{:?}",
        ahead.iter().map(|lesson| &lesson.error).collect::<Vec<_>>()
    );

    // The new formula was heard today: on the days after, it is no longer
    // new, and is not led in again.
    for lesson in &ahead {
        assert!(
            lesson.phrases.iter().all(|phrase| !phrase.fresh || phrase.target != "Let's go."),
            "{} heard Let's go. as new again",
            lesson.day
        );
    }

    let answers_after: i64 = sqlx::query_scalar("SELECT count(*) FROM review").fetch_one(&pool).await.unwrap();
    assert_eq!(answers_after, answers_before, "foreseeing the week answered on the record itself");

    // Asked again, the week is covered: nothing more is made.
    assert_eq!(lessons.make_week_now(&pool, &voices, 15, now()).await.unwrap(), Vec::<i64>::new());
}

#[tokio::test]
async fn the_days_lesson_is_made_in_the_morning_while_lessons_are_taken() {
    let pool = learner().await;
    let (url, _) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let lessons = Lessons::new(ffmpeg());

    assert_eq!(lessons.morning(&pool, &voices, now()).await.unwrap(), None, "no lesson was ever taken");
    lesson::morning::taken(&pool, now() - chrono::Duration::days(2)).await.unwrap();
    let id = lessons.morning(&pool, &voices, now()).await.unwrap().expect("the day's lesson");
    let made = lesson::get(&pool, id).await.unwrap().unwrap();
    assert_eq!(
        (made.state, made.origin, made.kind),
        (State::Ready, Origin::Morning, Kind::Recall),
        "{:?}",
        made.error
    );
    assert_eq!(made.minutes, lesson::DEFAULT_MINUTES);
    assert_eq!(lessons.morning(&pool, &voices, now()).await.unwrap(), None, "one a day");
}

#[tokio::test]
async fn nothing_due_and_nothing_coming_is_said_so() {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
    let (url, _) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let error = Lessons::new(ffmpeg()).make_now(&pool, &voices, Kind::Recall, 15, now()).await.unwrap_err();
    assert!(error.to_string().contains("Nothing is waiting"), "{error:#}");
}

async fn body(response: axum::response::Response) -> Value {
    serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap()
}

fn post_json(path: &str, value: &Value) -> Request<Body> {
    Request::post(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(value.to_string()))
        .unwrap()
}

#[tokio::test]
async fn the_app_asks_for_a_lesson_follows_it_and_answers_it_by_ear() {
    let pool = learner().await;
    let (url, _) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let web = tempfile::tempdir().unwrap();
    let mut state = hilvan::app::AppState::new(pool.clone(), None, voices);
    state.lessons = Lessons::new(ffmpeg());
    let app = hilvan::app::routes(state, web.path());

    let refused = app.clone().oneshot(post_json("/api/lessons", &json!({ "minutes": 30 }))).await.unwrap();
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY, "30 minutes is not a length offered");

    let asked = app.clone().oneshot(post_json("/api/lessons", &json!({ "minutes": 40 }))).await.unwrap();
    assert_eq!(asked.status(), StatusCode::ACCEPTED);
    let id = body(asked).await["id"].as_i64().unwrap();

    // Followed until it is made.
    let mut made = Value::Null;
    for _ in 0..300 {
        let response = app
            .clone()
            .oneshot(Request::get(format!("/api/lessons/{id}")).body(Body::empty()).unwrap())
            .await
            .unwrap();
        made = body(response).await;
        if made["state"] != "building" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(made["state"], "ready", "{made}");

    let screen = body(app.clone().oneshot(Request::get("/api/lessons").body(Body::empty()).unwrap()).await.unwrap()).await;
    assert_eq!(screen["minutes"], 40, "the length asked for is the one kept");
    assert_eq!(screen["lessons"][0]["id"], id);
    assert_eq!(screen["lessons"][0]["kind"], "recall");
    assert_eq!(screen["mornings"], true, "a lesson asked for starts the mornings");
    assert_eq!(screen["feed"], Value::Null);

    let audio = app
        .clone()
        .oneshot(Request::get(format!("/api/lessons/{id}/audio")).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(audio.status(), StatusCode::OK);
    assert_eq!(audio.headers()[header::CONTENT_TYPE], "audio/mpeg");
    assert!(audio.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));

    let saved = app
        .clone()
        .oneshot(Request::get(format!("/api/lessons/{id}/audio?download=true")).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let disposition = saved.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().to_string();
    assert!(disposition.starts_with("attachment;") && disposition.contains(".mp3"), "{disposition}");

    // The new formula, heard and held, in this lesson.
    let heard = json!({
        "answer_id": "heard-1",
        "answered_at": "2026-02-01T07:30:00Z",
        "card": { "kind": "formula", "id": "lets", "direction": "produce" },
        "rating": "good",
        "lesson": id,
    });
    let first = app.clone().oneshot(post_json("/api/heard", &heard)).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let reply = body(first).await;
    assert_eq!(reply["rating"], "good");
    let again = body(app.clone().oneshot(post_json("/api/heard", &heard)).await.unwrap()).await;
    assert_eq!(again, reply, "a repeated delivery is told the same");
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT r.heard, r.reviewed_at FROM review r JOIN card c ON c.id = r.card_id WHERE c.kind = 'formula' AND c.subject_id = 'lets'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(rows.len(), 1, "taken once");
    assert_eq!(rows[0].0, 1, "marked heard");
    assert!(rows[0].1.starts_with("2026-02-01T07:30:00"), "taken at the moment it was heard");
    let graded = lesson::get(&pool, id).await.unwrap().unwrap().graded_at;
    assert!(graded.is_some(), "the lesson is graded once an answer heard in it arrives");

    let nobody = json!({
        "answer_id": "heard-2",
        "answered_at": "2026-02-01T07:30:00Z",
        "card": { "kind": "word", "id": "en:nobody-teaches-this" },
        "rating": "again",
    });
    let missing = app.oneshot(post_json("/api/heard", &nobody)).await.unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

fn get_request(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn a_podcast_app_reads_the_lessons_by_a_secret_address() {
    let pool = learner().await;
    let (url, _) = piper().await;
    let voices = Voices::new(Some(Piper::new(&url).unwrap()), None);
    let id = Lessons::new(ffmpeg()).make_now(&pool, &voices, Kind::Recall, 15, now()).await.unwrap();
    let web = tempfile::tempdir().unwrap();
    // A stand with a password: the feed answers without a session all the same.
    let hash = hilvan::auth::hash("secret").unwrap();
    let app = hilvan::app::routes(hilvan::app::AppState::new(pool.clone(), Some(hash), voices), web.path());

    let locked = app.clone().oneshot(post_json("/api/feed", &json!({}))).await.unwrap();
    assert_eq!(locked.status(), StatusCode::UNAUTHORIZED, "opening a feed takes a session");
    let path = format!("/api/feed/{}", lesson::feed::open(&pool).await.unwrap());

    let response = app
        .clone()
        .oneshot(
            Request::get(&path)
                .header("x-forwarded-proto", "https")
                .header(header::HOST, "tutor.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers()[header::CONTENT_TYPE].to_str().unwrap().starts_with("application/rss+xml"));
    let xml = String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    let file = format!("https://tutor.example{path}/lessons/{id}/audio.mp3");
    assert!(xml.contains(&format!("<enclosure url=\"{file}\"")), "{xml}");

    // The file comes by ranges, as podcast apps and Safari ask for it.
    let whole = lesson::audio(&pool, id).await.unwrap().unwrap();
    let ranged = app
        .clone()
        .oneshot(
            Request::get(format!("{path}/lessons/{id}/audio.mp3"))
                .header(header::RANGE, "bytes=10-19")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ranged.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(ranged.headers()[header::CONTENT_RANGE], format!("bytes 10-19/{}", whole.len()).as_str());
    let part = ranged.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&part[..], &whole[10..20]);
    let beyond = app
        .clone()
        .oneshot(
            Request::get(format!("{path}/lessons/{id}/audio.mp3"))
                .header(header::RANGE, format!("bytes={}-", whole.len()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(beyond.status(), StatusCode::RANGE_NOT_SATISFIABLE);

    let chapters = body(app.clone().oneshot(get_request(&format!("{path}/lessons/{id}/chapters.json"))).await.unwrap()).await;
    assert_ne!(chapters["chapters"].as_array().unwrap().len(), 0, "an episode without chapters");

    for wrong in [
        "/api/feed/nope",
        &format!("/api/feed/nope/lessons/{id}/audio.mp3"),
        &format!("/api/feed/nope/lessons/{id}/chapters.json"),
    ] {
        assert_eq!(
            app.clone().oneshot(get_request(wrong)).await.unwrap().status(),
            StatusCode::NOT_FOUND,
            "{wrong}"
        );
    }
    lesson::feed::close(&pool).await.unwrap();
    assert_eq!(
        app.oneshot(get_request(&path)).await.unwrap().status(),
        StatusCode::NOT_FOUND,
        "a closed feed answers nothing"
    );
}
