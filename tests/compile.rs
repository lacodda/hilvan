//! The material compiler end to end: a story asked for through the router,
//! written by the Claude API (a stand-in for it) or by the learner's own
//! computer, checked against the learner's words, refused and written again,
//! priced, read, accepted into the reader and the deck, or set aside.
//!
//! The learner is the demo one on the shipped pack, in a real SQLite file:
//! the slice a story is written from is a real learner's.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tower::ServiceExt;

use hilvan::app::AppState;
use hilvan::compile::provider::{Failure, Kind, Provider, Reply, Request as Asked, Usage};
use hilvan::compile::slice::{self, Slice};
use hilvan::compile::{self, Compiler, claude::Api};
use hilvan::pack::{self, Pack};
use hilvan::reading;
use hilvan::voice::Voices;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The demo learner, three weeks into English, in a fresh file.
async fn learner() -> (SqlitePool, tempfile::TempDir) {
    let data = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}?mode=rwc", data.path().join("hilvan.db").display());
    let pool = hilvan::db::connect(&url).await.unwrap();
    let pack = Pack::read(root().join("packs/en-from-ru/pack.toml")).unwrap();
    pack::load(&pool, &pack).await.unwrap();
    hilvan::model::load_demo(&pool, Utc::now()).await.unwrap();
    (pool, data)
}

/// A story the check passes, made from a slice: sentences of the learner's
/// own words - the check reads words, not grammar - with each new word said
/// twice; and with a stray when asked for one.
fn story(slice: &Slice, stray: Option<&str>) -> Value {
    let lexicon = hilvan::lexicon::of("en").unwrap();
    let plain = |word: &str| word.len() >= 2 && word.chars().all(|c| c.is_ascii_lowercase()) && lexicon.lemmas_of(word).len() == 1;
    let known: Vec<&str> = slice.known.iter().map(String::as_str).filter(|word| plain(word)).take(60).collect();
    let new: Vec<&str> = slice.candidates.iter().map(|c| c.lemma.as_str()).filter(|word| plain(word)).take(3).collect();
    assert!(known.len() >= 60 && new.len() == 3, "the demo learner holds too few plain words for a story");
    let capital = |word: &str| word[..1].to_uppercase() + &word[1..];
    let mut sentences = Vec::new();
    for index in 0..12 {
        let mut words: Vec<String> = known[index * 4..index * 4 + 4].iter().map(|word| (*word).to_string()).collect();
        if index < 6 {
            words.push(new[index % 3].to_string());
        }
        if index == 7
            && let Some(stray) = stray
        {
            words.push(stray.to_string());
        }
        words[0] = capital(&words[0]);
        sentences.push(format!("{}.", words.join(" ")));
    }
    let paragraphs: Vec<String> = sentences.chunks(4).map(|chunk| chunk.join(" ")).collect();
    let questions: Vec<Value> = (0..6)
        .map(|index| {
            let at = 48 + index * 2;
            json!({ "question": format!("{} {}?", capital(known[at]), known[at + 1]), "answer": format!("{}.", capital(known[at + 1])) })
        })
        .collect();
    json!({
        "title": format!("{} {}", capital(known[0]), known[1]),
        "paragraphs": paragraphs,
        "new_words": new.iter().map(|word| json!({ "word": word, "meaning": "значение" })).collect::<Vec<_>>(),
        "questions": questions,
        "formulas": slice.formulas.first().map(|formula| vec![formula.id.clone()]).unwrap_or_default()
    })
}

fn app(state: AppState) -> Router {
    let web = tempfile::tempdir().unwrap();
    hilvan::app::routes(state, web.path())
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(uri).header("content-type", "application/json");
    let request = request.body(body.map_or_else(Body::empty, |body| Body::from(body.to_string()))).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// A stand-in for the Messages API: hands out the replies it is given, one
/// a request, and keeps what it was asked.
#[derive(Default)]
struct Messages {
    replies: Mutex<VecDeque<(StatusCode, Value)>>,
    asked: Mutex<Vec<(HeaderMap, Value)>>,
}

async fn messages(messages: Arc<Messages>) -> String {
    let shared = messages.clone();
    let router = Router::new().route(
        "/v1/messages",
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let shared = shared.clone();
            async move {
                shared.asked.lock().unwrap().push((headers, body));
                let (status, reply) = shared.replies.lock().unwrap().pop_front().expect("a reply more than the test gave");
                (status, Json(reply))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}")
}

/// A message as the API answers it, the material in its text.
fn message(output: &Value, input: i64, written: i64) -> (StatusCode, Value) {
    (
        StatusCode::OK,
        json!({
            "id": "msg_test",
            "type": "message",
            "role": "assistant",
            "model": "claude-opus-5-5",
            "content": [{ "type": "thinking", "thinking": "", "signature": "x" }, { "type": "text", "text": output.to_string() }],
            "stop_reason": "end_turn",
            "usage": { "input_tokens": input, "output_tokens": written }
        }),
    )
}

/// Waits for a material to leave the making.
async fn settled(app: &Router, id: i64) -> Value {
    for _ in 0..100 {
        let (_, material) = call(app, "GET", &format!("/api/materials/{id}"), None).await;
        if !matches!(material["state"].as_str(), Some("waiting" | "compiling")) {
            return material;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("material {id} was never written");
}

#[tokio::test]
async fn the_api_writes_a_story_a_stray_is_refused_and_written_again_and_both_are_paid_for() {
    let (pool, _data) = learner().await;
    let slice = slice::take(&pool, Utc::now()).await.unwrap();
    let api = Arc::new(Messages::default());
    {
        let mut replies = api.replies.lock().unwrap();
        replies.push_back(message(&story(&slice, Some("zzyzx")), 3_000, 2_000));
        replies.push_back(message(&story(&slice, None), 4_000, 2_000));
    }
    let base = messages(api.clone()).await;
    let mut state = AppState::new(pool.clone(), None, Voices::new(None, None));
    state.compiler = Compiler::new(Some(Api::new("sk-ant-test", &base).unwrap()));
    let app = app(state);

    let (status, asked) = call(&app, "POST", "/api/materials", Some(json!({}))).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{asked}");
    let id = asked["id"].as_i64().unwrap();
    let material = settled(&app, id).await;
    assert_eq!(material["state"], "ready", "{material}");
    assert_eq!(material["attempts"], 2);
    assert_eq!(material["model"], "claude-opus-5-5");
    assert_eq!(material["provider"], "api");
    assert!(material["refused"][0].as_str().unwrap().contains("zzyzx (1)"), "{material}");
    // Both replies were paid for: (3000 + 4000) × $4/M + 4000 × $20/M.
    assert_eq!(material["cost"]["micros"], 108_000);
    assert_eq!(material["cost"]["tokens"]["input"], 7_000);
    assert_eq!(material["cost"]["subscription"], false);
    assert_eq!(material["story"]["new_words"].as_array().unwrap().len(), 3);
    assert!(
        material["story"]["paragraphs"][0][0]["marks"].as_array().is_some_and(|marks| !marks.is_empty()),
        "the new words are marked where they stand"
    );

    // What the API was asked: the model, the version, the key, the schema,
    // and the learner's words in the prompt; the retry carries the reasons.
    {
        let asked = api.asked.lock().unwrap();
        let (headers, body) = &asked[0];
        assert_eq!(headers["x-api-key"], "sk-ant-test");
        assert_eq!(headers["anthropic-version"], "2026-10-21");
        assert_eq!(body["model"], "claude-opus-5-5");
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert_eq!(body["output_config"]["format"]["schema"]["additionalProperties"], false);
        let prompt = body["messages"][0]["content"].as_str().unwrap();
        assert!(prompt.contains(&slice.known[0]) && prompt.contains(&slice.candidates[0].lemma));
        let retry = asked[1].1["messages"][0]["content"].as_str().unwrap();
        assert!(retry.starts_with(prompt) && retry.contains("zzyzx (1)") && retry.contains("Your previous reply was"));
    }

    // Health tells the month: two replies, one material, the money.
    let (_, health) = call(&app, "GET", "/api/health", None).await;
    assert_eq!(health["compiler"]["provider"], "api");
    assert_eq!(health["compiler"]["month"]["replies"], 2);
    assert_eq!(health["compiler"]["month"]["micros"], 108_000);
}

#[tokio::test]
async fn an_api_that_refuses_the_key_fails_the_request_in_words() {
    let (pool, _data) = learner().await;
    let api = Arc::new(Messages::default());
    api.replies.lock().unwrap().push_back((
        StatusCode::UNAUTHORIZED,
        json!({ "type": "error", "error": { "type": "authentication_error", "message": "invalid x-api-key" } }),
    ));
    let base = messages(api).await;
    let mut state = AppState::new(pool, None, Voices::new(None, None));
    state.compiler = Compiler::new(Some(Api::new("sk-ant-wrong", &base).unwrap()));
    let app = app(state);
    let (_, asked) = call(&app, "POST", "/api/materials", Some(json!({ "template": "story" }))).await;
    let material = settled(&app, asked["id"].as_i64().unwrap()).await;
    assert_eq!(material["state"], "failed");
    assert!(material["error"].as_str().unwrap().contains("401"), "{material}");
}

#[tokio::test]
async fn without_a_key_the_desk_takes_writes_and_hands_back_and_its_tokens_cost_no_money() {
    let (pool, _data) = learner().await;
    let app = app(AppState::new(pool.clone(), None, Voices::new(None, None)));
    let slice = slice::take(&pool, Utc::now()).await.unwrap();

    let (status, choice) = call(&app, "PUT", "/api/compiler", Some(json!({ "provider": "api" }))).await;
    assert_eq!(status, StatusCode::CONFLICT, "no key, no API: {choice}");

    let (_, asked) = call(&app, "POST", "/api/materials", Some(json!({}))).await;
    let id = asked["id"].as_i64().unwrap();
    assert_eq!(asked["state"], "waiting");
    // Asked again while it waits, it is the same request.
    let (_, again) = call(&app, "POST", "/api/materials", Some(json!({}))).await;
    assert_eq!(again["id"], id);

    let (status, order) = call(&app, "POST", "/api/desk/take", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(order["id"], id);
    assert_eq!(order["attempt"], 0);
    assert_eq!(order["request"]["model"], "claude-opus-5-5");
    assert!(order["request"]["system"].as_str().is_some_and(|system| !system.is_empty()));
    // Taken, it is not handed to a second desk.
    let (status, _) = call(&app, "POST", "/api/desk/take", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let reply = |output: Value| {
        serde_json::to_value(Reply {
            output,
            note: None,
            model: "claude-opus-5-5".into(),
            usage: Usage {
                input: 2,
                output: 900,
                cache_write: 1_200,
                cache_read: 0,
            },
            cost_micros: Some(5_300),
        })
        .unwrap()
    };
    let (_, given) = call(
        &app,
        "POST",
        &format!("/api/desk/{id}"),
        Some(json!({ "attempt": 0, "reply": reply(story(&slice, Some("qwxzv"))) })),
    )
    .await;
    assert_eq!(given["state"], "waiting", "{given}");
    // A reply written for a place already answered is refused.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/desk/{id}"),
        Some(json!({ "attempt": 0, "reply": reply(story(&slice, None)) })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, order) = call(&app, "POST", "/api/desk/take", None).await;
    assert_eq!(order["attempt"], 1);
    assert!(order["request"]["prompt"].as_str().unwrap().contains("qwxzv (1)"));
    let (_, given) = call(
        &app,
        "POST",
        &format!("/api/desk/{id}"),
        Some(json!({ "attempt": 1, "reply": reply(story(&slice, None)) })),
    )
    .await;
    assert_eq!(given["state"], "ready", "{given}");

    let (_, material) = call(&app, "GET", &format!("/api/materials/{id}"), None).await;
    assert_eq!(material["provider"], "desk");
    assert_eq!(material["cost"]["subscription"], true);
    assert_eq!(
        material["cost"]["micros"], 0,
        "a subscription paid: what the desk says it would cost is not money spent"
    );
    assert_eq!(material["cost"]["tokens"]["output"], 1_800);

    // The next story is told what the last one was, so as not to tell it
    // again from the same deck.
    let title = material["story"]["title"].as_str().unwrap().to_string();
    let (_, next) = call(&app, "POST", "/api/materials", Some(json!({}))).await;
    assert_ne!(next["id"], id);
    let (_, order) = call(&app, "POST", "/api/desk/take", None).await;
    assert!(order["request"]["prompt"].as_str().unwrap().contains(&format!("- {title}")), "{order}");

    // Nor is it offered the words the last one brought, taken or not: they
    // wait for their cards, and would lead the list story after story.
    let brought: Vec<&str> = material["story"]["new_words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|new| new["word"].as_str().unwrap())
        .collect();
    let offered = slice::take(&pool, Utc::now()).await.unwrap().candidates;
    assert_eq!(offered.len(), slice::CANDIDATES);
    for word in brought {
        assert!(slice.candidates.iter().any(|candidate| candidate.lemma == word));
        assert!(!offered.iter().any(|candidate| candidate.lemma == word), "{word} is offered again");
    }
}

#[tokio::test]
async fn a_story_is_offered_words_it_can_be_about() {
    let (pool, _data) = learner().await;
    let english = hilvan::lexicon::of("en").unwrap();
    let slice = slice::take(&pool, Utc::now()).await.unwrap();
    let held: std::collections::HashSet<&str> = slice.known.iter().map(String::as_str).collect();
    let grammar: Vec<&str> = slice
        .candidates
        .iter()
        .map(|candidate| candidate.lemma.as_str())
        .filter(|lemma| english.is_function_word(lemma))
        .collect();
    assert!(grammar.is_empty(), "{grammar:?} is learnt from a formula, not from a plot");
    let left_out = english
        .entries()
        .filter(|entry| english.is_function_word(&entry.lemma) && !held.contains(entry.lemma.as_str()))
        .count();
    assert!(left_out > 0, "the demo learner holds every word of grammar: this test proves nothing");
}

#[tokio::test]
async fn three_refused_replies_fail_the_request() {
    let (pool, _data) = learner().await;
    let compiler = Compiler::default();
    let slice = slice::take(&pool, Utc::now()).await.unwrap();
    let id = compiler.ask(&pool, compile::STORY, Utc::now()).await.unwrap();
    for attempt in 0..compile::ATTEMPTS {
        let order = compile::take(&compiler, &pool, Utc::now()).await.unwrap().unwrap();
        assert_eq!(order.attempt, attempt);
        let reply = Reply {
            output: story(&slice, Some("blorft")),
            note: None,
            model: "claude-opus-5-5".into(),
            usage: Usage::default(),
            cost_micros: None,
        };
        compile::give(&pool, id, attempt, Kind::Desk, &reply, Utc::now()).await.unwrap();
    }
    let material = compile::read(&pool, id).await.unwrap();
    assert_eq!(material.summary.state, compile::State::Failed);
    assert!(material.summary.error.unwrap().contains("blorft"));
    assert!(
        compile::take(&compiler, &pool, Utc::now()).await.unwrap().is_none(),
        "a failed request waits for nobody"
    );
}

#[tokio::test]
async fn an_accepted_story_is_a_text_of_the_reader_and_its_new_words_are_in_the_deck() {
    let (pool, _data) = learner().await;
    let compiler = Compiler::default();
    let slice = slice::take(&pool, Utc::now()).await.unwrap();
    let id = compiler.ask(&pool, compile::STORY, Utc::now()).await.unwrap();
    let written = story(&slice, None);
    let reply = Reply {
        output: written.clone(),
        note: None,
        model: "claude-opus-5-5".into(),
        usage: Usage::default(),
        cost_micros: None,
    };
    compile::take(&compiler, &pool, Utc::now()).await.unwrap().unwrap();
    compile::give(&pool, id, 0, Kind::Desk, &reply, Utc::now()).await.unwrap();

    let mut state = AppState::new(pool.clone(), None, Voices::new(None, None));
    state.compiler = compiler;
    let app = app(state);
    let (status, accepted) = call(&app, "POST", &format!("/api/materials/{id}/accept"), None).await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    assert_eq!(accepted["picked"].as_array().unwrap().len(), 3);
    let text = accepted["text_id"].as_i64().unwrap();
    let (_, texts) = call(&app, "GET", "/api/texts", None).await;
    let kept = texts["texts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == text)
        .expect("the story is a text");
    assert_eq!(kept["title"], written["title"]);
    // The questions follow the story in the text: the reader reads what the
    // check read, so a name it saw asked about is a name there too.
    let question = written["questions"][0]["question"].as_str().unwrap();
    let asked: i64 = sqlx::query_scalar("SELECT count(*) FROM text_sentence ts JOIN sentence s ON s.id = ts.sentence_id WHERE ts.text_id = ? AND s.text = ?")
        .bind(text)
        .bind(question)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(asked, 1, "{question} is a sentence of the text");
    for new in written["new_words"].as_array().unwrap() {
        let id = pack::word_id("en", new["word"].as_str().unwrap());
        assert_eq!(
            reading::hold(&pool, &id).await.unwrap(),
            Some(hilvan_core::cover::Hold::Deck),
            "{id} is in the deck, met in the story"
        );
    }
    let (_, material) = call(&app, "GET", &format!("/api/materials/{id}"), None).await;
    assert_eq!(material["state"], "accepted");
    assert_eq!(material["text_id"], text);

    // Taken once: not again, and not set aside - it is a text now.
    let (status, _) = call(&app, "POST", &format!("/api/materials/{id}/accept"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(&app, "DELETE", &format!("/api/materials/{id}"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_story_set_aside_leaves_the_list_and_a_learner_with_too_few_words_is_told_so() {
    let (pool, _data) = learner().await;
    let app = app(AppState::new(pool.clone(), None, Voices::new(None, None)));
    let (_, asked) = call(&app, "POST", "/api/materials", Some(json!({}))).await;
    let id = asked["id"].as_i64().unwrap();
    let (status, _) = call(&app, "DELETE", &format!("/api/materials/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = call(&app, "GET", "/api/materials", None).await;
    assert_eq!(list["materials"], json!([]));
    assert_eq!(list["compiler"]["provider"], "desk");
    assert_eq!(list["compiler"]["api"], false);

    // A learner who has just begun.
    let data = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}?mode=rwc", data.path().join("hilvan.db").display());
    let fresh = hilvan::db::connect(&url).await.unwrap();
    pack::load(&fresh, &Pack::read(root().join("packs/en-from-ru/pack.toml")).unwrap())
        .await
        .unwrap();
    let app = app_of(fresh);
    let (status, said) = call(&app, "POST", "/api/materials", Some(json!({}))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(said["error"].as_str().unwrap().contains("at least 60"), "{said}");
    let (status, _) = call(&app, "POST", "/api/materials", Some(json!({ "template": "sonnet" }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

fn app_of(pool: SqlitePool) -> Router {
    app(AppState::new(pool, None, Voices::new(None, None)))
}

/// A writer of the test's own: hands out the replies it is given.
struct Canned {
    replies: Mutex<VecDeque<Value>>,
}

impl Provider for Canned {
    fn kind(&self) -> Kind {
        Kind::Desk
    }

    fn write(&self, _request: &Asked) -> impl std::future::Future<Output = Result<Reply, Failure>> + Send {
        std::future::ready(self.next())
    }
}

impl Canned {
    fn next(&self) -> Result<Reply, Failure> {
        let output = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| Failure::Declined("no more replies".into()))?;
        Ok(Reply {
            output,
            note: None,
            model: "claude-opus-5-5".into(),
            usage: Usage {
                input: 10,
                output: 20,
                cache_write: 0,
                cache_read: 0,
            },
            cost_micros: None,
        })
    }
}

#[tokio::test]
async fn hilvan_compile_signs_in_to_a_locked_stand_and_writes_what_waits_there() {
    let (pool, _data) = learner().await;
    let slice = slice::take(&pool, Utc::now()).await.unwrap();
    let hash = hilvan::auth::hash("a long password").unwrap();
    let web = tempfile::tempdir().unwrap();
    let router = hilvan::app::routes(AppState::new(pool.clone(), Some(hash), Voices::new(None, None)), web.path());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let stand = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let id = Compiler::default().ask(&pool, compile::STORY, Utc::now()).await.unwrap();
    let writer = Canned {
        replies: Mutex::new(VecDeque::from([story(&slice, Some("glorpt")), story(&slice, None)])),
    };
    let mut said = Vec::new();
    let done = compile::desk::run(&stand, || Ok("a long password".to_string()), &writer, |line| said.push(line.to_string()))
        .await
        .unwrap();
    assert_eq!(done.ready, 1);
    assert_eq!(done.tokens, 60);
    assert!(
        said.iter().any(|line| line.contains("refused, written again") && line.contains("glorpt")),
        "{said:?}"
    );
    assert_eq!(compile::read(&pool, id).await.unwrap().summary.state, compile::State::Ready);

    // A wrong password is said, and nothing is taken.
    compile::dismiss(&pool, id, Utc::now()).await.unwrap();
    let error = compile::desk::run(&stand, || Ok("not it".to_string()), &writer, |_| {}).await.unwrap_err();
    assert!(error.to_string().contains("refused the password"), "{error:#}");
}
