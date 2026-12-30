//! The measures of progress end to end: the demo learner's weeks through the
//! router.

use std::path::PathBuf;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use chrono::{DateTime, Duration, NaiveDate, SecondsFormat, Utc};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use hilvan::pack::{self, Pack};
use hilvan::voice::Voices;

/// The demo learner, up to this moment.
async fn app() -> (Router, tempfile::TempDir) {
    let data = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}?mode=rwc", data.path().join("hilvan.db").display());
    let pool = hilvan::db::connect(&url).await.unwrap();
    let pack = Pack::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("packs/en-from-ru/pack.toml")).unwrap();
    pack::load(&pool, &pack).await.unwrap();
    hilvan::model::load_demo(&pool, Utc::now()).await.unwrap();
    (hilvan::app::router(pool, None, data.path(), Voices::none()), data)
}

async fn get(app: &Router, uri: &str) -> (StatusCode, Value) {
    let response = app.clone().oneshot(Request::get(uri).body(Body::empty()).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[tokio::test]
async fn progress_is_a_level_a_date_and_a_page() {
    let (app, _data) = app().await;
    let (status, progress) = get(&app, "/api/progress").await;
    assert_eq!(status, StatusCode::OK, "{progress}");

    let words = &progress["estimate"]["words"];
    assert!(words["held"].as_u64().unwrap() > 300 && words["of"] == 5000, "{words}");
    assert_eq!(words["level"], "A1", "{words}");
    // Three weeks in, the first formulas are not four in five sewn, and the
    // words alone do not make a level.
    let formulas = progress["estimate"]["formulas"].as_array().unwrap();
    assert_eq!(formulas.len(), 2, "the pack has formulas of A1 and A2");
    let (sewn, all) = (formulas[0]["sewn"].as_u64().unwrap(), formulas[0]["formulas"].as_u64().unwrap());
    assert!(sewn > 0 && sewn * 5 < all * 4, "{formulas:?}");
    assert_eq!(progress["estimate"]["level"], Value::Null);
    assert!(
        progress["forecast"].is_object(),
        "a learner short of the last goal is told of the next: {progress}"
    );

    // The page is counted whole at every point: only the learner moves.
    let points = progress["reference"].as_array().unwrap();
    assert!(points.last().is_some_and(|now| now["at"] == progress["as_of"]), "the curve ends now");
    let whole = |point: &Value| -> u64 {
        let coverage = point["coverage"].as_object().unwrap();
        let words = coverage["words"].as_u64().unwrap();
        let parts: u64 = coverage
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "words" | "names"))
            .map(|(_, count)| count.as_u64().unwrap())
            .sum();
        assert_eq!(parts, words, "every word of the page is counted once: {point}");
        words
    };
    assert!(points.iter().all(|point| whole(point) == whole(&points[0])));
    let percents: Vec<u64> = points.iter().map(|point| point["percent"].as_u64().unwrap()).collect();
    assert!(percents.last().unwrap() >= percents.first().unwrap(), "{percents:?}");
}

#[tokio::test]
async fn a_week_adds_up_and_reads_the_same_as_its_note() {
    let (app, _data) = app().await;
    let (status, week) = get(&app, "/api/week").await;
    assert_eq!(status, StatusCode::OK, "{week}");
    assert_eq!(week["so_far"], false, "left to itself, it is the last whole week");
    let days = week["days"].as_array().unwrap();
    assert_eq!(days.len(), 7);
    assert_eq!(
        days.iter().map(|day| day["answers"].as_u64().unwrap()).sum::<u64>(),
        week["answers"].as_u64().unwrap()
    );
    assert_eq!(days.iter().map(|day| day["ms"].as_u64().unwrap()).sum::<u64>(), week["ms"].as_u64().unwrap());
    assert!(week["answers"].as_u64().unwrap() > 0, "the demo learner studied last week");

    // Asked for by any of its days, it is the same week.
    let sunday = week["ends_on"].as_str().unwrap();
    assert_eq!(get(&app, &format!("/api/week?of={sunday}")).await.1, week);

    let response = app.clone().oneshot(Request::get("/api/week/note").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "text/markdown; charset=utf-8");
    let name = response.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().to_string();
    assert!(name.starts_with("inline; filename=\"hilvan-") && name.ends_with(".md\""), "{name}");
    let note = String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(note.starts_with("# ") && note.contains(&week["answers"].to_string()), "{note}");

    // A week to come has nothing to tell; the one going on is told so far.
    let today = Utc::now().date_naive();
    let next = today + Duration::days(7);
    assert_eq!(get(&app, &format!("/api/week?of={next}")).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(get(&app, &format!("/api/week/note?of={next}")).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, going) = get(&app, &format!("/api/week?of={today}")).await;
    assert_eq!(going["so_far"], true);
    assert!(NaiveDate::parse_from_str(going["starts_on"].as_str().unwrap(), "%Y-%m-%d").unwrap() <= today);
}

#[tokio::test]
async fn what_changed_is_the_difference_of_the_two_ends() {
    let (app, _data) = app().await;
    let now = Utc::now();
    let (status, changes) = get(&app, "/api/model/changes").await;
    assert_eq!(status, StatusCode::OK, "{changes}");
    let started = changes["words"]["started"].as_array().unwrap();
    assert!(!started.is_empty(), "the demo learner began within four weeks");
    assert!(
        started
            .iter()
            .all(|word| word["id"].as_str().unwrap().starts_with("en:") && word["name"].is_string())
    );

    // From a moment to itself nothing moves.
    let at = stamp(now - Duration::days(2));
    let (_, still) = get(&app, &format!("/api/model/changes?from={at}&to={at}")).await;
    for kind in ["words", "formulas"] {
        for moved in ["started", "sewn", "loosened"] {
            assert_eq!(still[kind][moved].as_array().map(Vec::len), Some(0), "{kind} {moved}: {still}");
        }
    }
    assert_eq!(still["estimate"]["from"], still["estimate"]["to"]);

    let (from, to) = (stamp(now), stamp(now - Duration::days(1)));
    let (status, refused) = get(&app, &format!("/api/model/changes?from={from}&to={to}")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
}
