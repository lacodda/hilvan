//! `ElevenLabs`: the native speaker the language being learnt is heard from.
//!
//! `POST /v1/text-to-speech/{voice}` with `eleven_flash_v2_5` - the cheapest
//! model that takes a language code, at half a credit a character - and an
//! MP3 back. See `Исследования/2026-09-02 — ElevenLabs API` in the project hub
//! for the model table and the budget on the Starter plan.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Engine, Speaker, Speech, Tempo, Voice};

/// Where the API lives. A field rather than a constant so the tests can
/// point the client at a stand-in.
pub const API: &str = "https://api.elevenlabs.io";

/// The model every sentence is made with.
pub const MODEL: &str = "eleven_flash_v2_5";

/// What the flash model charges per character, used when the answer does not
/// say what the sentence cost.
const CREDITS_PER_CHAR: f64 = 0.5;

/// What saying a text is expected to cost, by the plan's rate: what a lesson
/// is priced with before it is made.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn estimate(text: &str) -> i64 {
    let chars = f64::from(u32::try_from(text.chars().count()).unwrap_or(u32::MAX));
    (chars * CREDITS_PER_CHAR).ceil() as i64
}

/// MP3 at 44.1 kHz and 64 kbps: clear speech at half the size of the default.
const OUTPUT_FORMAT: &str = "mp3_44100_64";

/// Bytes per millisecond of a 64 kbps stream - what the length of a sentence
/// is read from, since a constant-rate MP3 carries no length of its own.
const BYTES_PER_MS: i64 = 8;

/// `voice_settings.speed` for each tempo; the API takes 0.7 to 1.2.
const SLOW_SPEED: f64 = 0.8;
const NORMAL_SPEED: f64 = 1.0;

const TIMEOUT: Duration = Duration::from_secs(30);

/// How long an answer that is not a sound may take.
const QUICK: Duration = Duration::from_secs(10);

/// An answer that is not what was asked for.
#[derive(Deserialize)]
struct Unwilling {
    detail: Why,
}

/// Why not: `code` is what the API documents, `status` what it said before
/// and still says.
#[derive(Deserialize)]
struct Why {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    status: Option<String>,
}

/// What a key has to be allowed to do. `ElevenLabs` gives a key each of
/// these apart, and a key made for speech alone can speak and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Making the sound of a sentence.
    TextToSpeech,
    /// The list of voices to choose from.
    VoicesRead,
    /// The credits used and left.
    UserRead,
}

impl std::fmt::Display for Permission {
    // As the page a key is made on names them.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TextToSpeech => "Text to Speech",
            Self::VoicesRead => "Voices (read)",
            Self::UserRead => "User (read)",
        })
    }
}

/// `ElevenLabs` answered, and will not do it for this key: waiting does not
/// help, the key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("ElevenLabs does not know the key: it was mistyped, or deleted since")]
    Key,
    #[error("the ElevenLabs key lacks the permission {0}")]
    Permission(Permission),
}

impl Refused {
    /// Reads a refusal out of an answer, when it is one: a spent month and an
    /// address the account does not let in come with the same statuses, and
    /// are not about the key.
    fn read(status: reqwest::StatusCode, body: &str, asked: Permission) -> Option<Self> {
        if !matches!(status.as_u16(), 401 | 403) {
            return None;
        }
        let detail = serde_json::from_str::<Unwilling>(body).ok()?.detail;
        [detail.code, detail.status].into_iter().flatten().find_map(|why| match why.as_str() {
            "invalid_api_key" => Some(Self::Key),
            "missing_permissions" | "insufficient_permissions" => Some(Self::Permission(asked)),
            _ => None,
        })
    }
}

/// An `ElevenLabs` account.
#[derive(Clone)]
pub struct ElevenLabs {
    base: String,
    key: String,
    http: reqwest::Client,
    /// What the key was refused the last time each thing was asked of it.
    refused: Arc<Mutex<BTreeMap<Permission, Refused>>>,
}

impl std::fmt::Debug for ElevenLabs {
    // Written by hand so a debug print never carries the key into a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElevenLabs").field("base", &self.base).finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct VoiceList {
    voices: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    voice_id: String,
    name: String,
}

/// What `GET /v1/user/subscription` says, as far as hilvan reads it.
#[derive(Debug, Clone, Deserialize)]
pub struct Subscription {
    /// Credits used this period.
    pub character_count: i64,
    /// Credits the period holds.
    pub character_limit: i64,
    /// When the period starts over, as a Unix time.
    pub next_character_count_reset_unix: Option<i64>,
}

impl Subscription {
    /// When the period starts over.
    #[must_use]
    pub fn resets_at(&self) -> Option<DateTime<Utc>> {
        self.next_character_count_reset_unix.and_then(|unix| DateTime::from_timestamp(unix, 0))
    }
}

impl ElevenLabs {
    /// A client for the account the key belongs to.
    ///
    /// # Errors
    ///
    /// Fails when the HTTP client cannot be built.
    pub fn new(key: &str, base: &str) -> Result<Self> {
        Ok(Self {
            base: base.trim_end_matches('/').to_string(),
            key: key.to_string(),
            http: reqwest::Client::builder()
                .timeout(TIMEOUT)
                .build()
                .context("failed to build the ElevenLabs client")?,
            refused: Arc::default(),
        })
    }

    fn refusals(&self) -> MutexGuard<'_, BTreeMap<Permission, Refused>> {
        // Nothing panics holding it, and a map of refusals is whole at any
        // moment.
        self.refused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Why the key was refused something the last time it was asked, or
    /// `None` when it was not.
    #[must_use]
    pub fn refused(&self, what: Permission) -> Option<Refused> {
        self.refusals().get(&what).copied()
    }

    /// The permissions the key is known to lack.
    #[must_use]
    pub fn missing(&self) -> Vec<Permission> {
        self.refusals()
            .values()
            .filter_map(|refused| match refused {
                Refused::Permission(permission) => Some(*permission),
                Refused::Key => None,
            })
            .collect()
    }

    /// Sends a request that needs a permission, and reads the answer as far
    /// as whether it was given.
    async fn ask(&self, needs: Permission, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let response = request.header("xi-api-key", &self.key).send().await.context("ElevenLabs did not answer")?;
        let status = response.status();
        if status.is_success() {
            self.refusals().remove(&needs);
            return Ok(response);
        }
        // The body says why - an exhausted quota, a voice that is gone - and
        // it is short; the key is never in it.
        let why = response.text().await.unwrap_or_default();
        if let Some(refused) = Refused::read(status, &why, needs) {
            self.refusals().insert(needs, refused);
            return Err(refused.into());
        }
        bail!("ElevenLabs answered {status}: {}", why.chars().take(300).collect::<String>());
    }

    /// Credits used and left this period.
    ///
    /// # Errors
    ///
    /// Fails when the API does not answer or refuses the key.
    pub async fn subscription(&self) -> Result<Subscription> {
        let question = self.http.get(format!("{}/v1/user/subscription", self.base)).timeout(QUICK);
        self.ask(Permission::UserRead, question)
            .await?
            .json()
            .await
            .context("ElevenLabs described the subscription in a shape hilvan does not read")
    }
}

impl Speaker for ElevenLabs {
    fn engine(&self) -> Engine {
        Engine::ElevenLabs
    }

    fn model(&self) -> &'static str {
        MODEL
    }

    fn settings(&self, tempo: Tempo) -> serde_json::Value {
        json!({ "speed": match tempo {
            Tempo::Slow => SLOW_SPEED,
            Tempo::Normal => NORMAL_SPEED,
        } })
    }

    async fn voices(&self) -> Result<Vec<Voice>> {
        let question = self.http.get(format!("{}/v1/voices", self.base)).timeout(QUICK);
        let answer = self.ask(Permission::VoicesRead, question).await?;
        let list: VoiceList = answer.json().await.context("ElevenLabs listed its voices in a shape hilvan does not read")?;
        Ok(list
            .voices
            .into_iter()
            .map(|listed| Voice {
                engine: Engine::ElevenLabs,
                id: listed.voice_id,
                name: listed.name,
                // Every voice speaks every language of a multilingual model.
                languages: Vec::new(),
                preferred: false,
            })
            .collect())
    }

    async fn speak(&self, voice: &str, text: &str, language: &str, tempo: Tempo) -> Result<Speech> {
        let line = self
            .http
            .post(format!("{}/v1/text-to-speech/{voice}", self.base))
            .query(&[("output_format", OUTPUT_FORMAT)])
            .json(&json!({
                "text": text,
                "model_id": MODEL,
                "language_code": language,
                "voice_settings": self.settings(tempo),
            }));
        let response = self.ask(Permission::TextToSpeech, line).await?;
        // The answer says what the sentence cost when it can; the rate is the
        // fallback, and it is what the plan charges.
        let charged = response
            .headers()
            .get("character-cost")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<i64>().ok());
        let bytes = response.bytes().await.context("ElevenLabs' answer broke off")?.to_vec();
        let estimated = estimate(text);
        Ok(Speech {
            duration_ms: i64::try_from(bytes.len()).unwrap_or(i64::MAX) / BYTES_PER_MS,
            bytes,
            mime: "audio/mpeg".into(),
            credits: charged.unwrap_or(estimated),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::StatusCode;

    #[test]
    fn a_refusal_is_read_in_the_words_the_api_has_now_and_had_before() {
        let said = |status: StatusCode, body: &str| Refused::read(status, body, Permission::VoicesRead);
        let lacks = Some(Refused::Permission(Permission::VoicesRead));
        assert_eq!(
            said(
                StatusCode::UNAUTHORIZED,
                r#"{"detail":{"status":"missing_permissions","message":"The API key you used is missing the permission voices_read to execute this operation."}}"#
            ),
            lacks
        );
        assert_eq!(
            said(
                StatusCode::FORBIDDEN,
                r#"{"detail":{"type":"authorization_error","code":"insufficient_permissions","message":"You do not have the required permissions for this action."}}"#
            ),
            lacks
        );
        assert_eq!(
            said(
                StatusCode::UNAUTHORIZED,
                r#"{"detail":{"type":"authentication_error","code":"unauthorized","message":"Invalid API key","status":"invalid_api_key"}}"#
            ),
            Some(Refused::Key)
        );
        // The same status, and nothing wrong with the key.
        assert_eq!(
            said(StatusCode::UNAUTHORIZED, r#"{"detail":{"status":"quota_exceeded","message":"..."}}"#),
            None
        );
        assert_eq!(said(StatusCode::FORBIDDEN, "<html>a proxy's page</html>"), None);
        assert_eq!(said(StatusCode::BAD_GATEWAY, r#"{"detail":{"status":"missing_permissions"}}"#), None);
    }
}
