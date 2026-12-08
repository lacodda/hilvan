//! The Messages API: the writer the stand calls with a key of its own.
//!
//! One request a reply, `POST /v1/messages`, with the template's prompts and
//! the reply held to the material's JSON Schema (structured outputs). The
//! answer says which model wrote it and how many tokens it took; what that
//! cost is worked out here from the price of that model, and kept with the
//! reply.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use super::provider::{EFFORT, Failure, Kind, Provider, Reply, Request, Usage};

/// Where the API lives. A field rather than a constant so the tests can
/// point the client at a stand-in.
pub const API: &str = "https://api.anthropic.com";

/// The version of the API the request is written for.
const VERSION: &str = "2026-10-21";

/// Lets the API hand a request its classifiers decline to the model it
/// routes such requests to, rather than stop: a story for a learner is
/// nothing to decline, and a false alarm should not cost the learner it.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// The most a reply may be, in tokens, its thinking included: a story and
/// its questions are a few thousand, and room to spare keeps a careful reply
/// from being cut short.
const MAX_TOKENS: u32 = 16_000;

/// A careful reply takes a while; a request still waiting after this is not
/// coming back.
const TIMEOUT: Duration = Duration::from_secs(300);

/// What a model costs, in dollars per million tokens, as Anthropic lists it
/// for the first-party API. A model not here is priced at nothing known: the
/// tokens are kept and the money is left unsaid rather than guessed.
const PRICES: &[(&str, Price)] = &[
    ("claude-opus-5-5", Price::new(4.0, 20.0, 0.20)),
    ("claude-opus-5", Price::new(5.0, 25.0, 0.50)),
    ("claude-opus-4-8", Price::new(5.0, 25.0, 0.50)),
    ("claude-sonnet-5-5", Price::new(2.0, 10.0, 0.10)),
    ("claude-sonnet-5", Price::new(2.0, 10.0, 0.20)),
    ("claude-haiku-5-5", Price::new(0.10, 0.50, 0.01)),
];

/// The price of a model's tokens, in millionths of a dollar per million.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Price {
    input: u64,
    output: u64,
    cache_read: u64,
}

impl Price {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    const fn new(input: f64, output: f64, cache_read: f64) -> Self {
        // Whole millionths: the listed prices are cents at the finest.
        Self {
            input: (input * 1_000_000.0) as u64,
            output: (output * 1_000_000.0) as u64,
            cache_read: (cache_read * 1_000_000.0) as u64,
        }
    }

    /// What a reply's tokens cost, in millionths of a dollar, rounded to the
    /// nearest. A cache write is priced at a quarter over the input, which
    /// is what a five-minute cache costs.
    #[must_use]
    pub fn of(&self, usage: &Usage) -> i64 {
        let tokens = |count: i64| u128::from(u64::try_from(count.max(0)).unwrap_or(0));
        let millionths = tokens(usage.input) * u128::from(self.input)
            + tokens(usage.output) * u128::from(self.output)
            + tokens(usage.cache_read) * u128::from(self.cache_read)
            + tokens(usage.cache_write) * u128::from(self.input) * 5 / 4;
        i64::try_from((millionths + 500_000) / 1_000_000).unwrap_or(i64::MAX)
    }
}

/// The price of a model, when it is listed.
#[must_use]
pub fn price(model: &str) -> Option<Price> {
    PRICES.iter().find(|(name, _)| *name == model).map(|(_, price)| *price)
}

/// A Messages API account.
#[derive(Clone)]
pub struct Api {
    base: String,
    key: String,
    http: reqwest::Client,
}

impl std::fmt::Debug for Api {
    // Written by hand so a debug print never carries the key into a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Api").field("base", &self.base).finish_non_exhaustive()
    }
}

impl Api {
    /// An account at `base`, by its key.
    ///
    /// # Errors
    ///
    /// Fails when the HTTP client cannot be built.
    pub fn new(key: &str, base: &str) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("hilvan/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            base: base.trim_end_matches('/').to_string(),
            key: key.to_string(),
            http,
        })
    }
}

#[derive(Deserialize)]
struct Answer {
    model: String,
    #[serde(default)]
    content: Vec<Block>,
    stop_reason: Option<String>,
    usage: Counted,
}

#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: Option<String>,
}

// The API's own names.
#[allow(clippy::struct_field_names)]
#[derive(Deserialize)]
struct Counted {
    input_tokens: i64,
    output_tokens: i64,
    #[serde(default)]
    cache_creation_input_tokens: Option<i64>,
    #[serde(default)]
    cache_read_input_tokens: Option<i64>,
}

#[derive(Deserialize)]
struct Refusal {
    error: Detail,
}

#[derive(Deserialize)]
struct Detail {
    message: String,
}

impl Provider for Api {
    fn kind(&self) -> Kind {
        Kind::Api
    }

    async fn write(&self, request: &Request) -> Result<Reply, Failure> {
        let body = json!({
            "model": request.model,
            "max_tokens": MAX_TOKENS,
            "system": request.system,
            "messages": [{ "role": "user", "content": request.prompt }],
            "output_config": {
                "effort": EFFORT,
                "format": { "type": "json_schema", "schema": request.schema }
            },
            "fallbacks": "default"
        });
        let response = self
            .http
            .post(format!("{}/v1/messages", self.base))
            .header("x-api-key", &self.key)
            .header("anthropic-version", VERSION)
            .header("anthropic-beta", FALLBACK_BETA)
            .json(&body)
            .send()
            .await
            .map_err(|error| Failure::Unreachable(format!("the Claude API could not be reached: {error}")))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| Failure::Unreachable(format!("the Claude API's answer broke off: {error}")))?;
        if !status.is_success() {
            let message = serde_json::from_str::<Refusal>(&text).map_or_else(|_| text.chars().take(300).collect(), |refusal| refusal.error.message);
            let said = format!("the Claude API answered {}: {message}", status.as_u16());
            // Overloaded, rate-limited or down is worth asking again; a key
            // refused or a request the API will not take is not.
            return Err(if status.is_server_error() || status.as_u16() == 429 || status.as_u16() == 529 {
                Failure::Unreachable(said)
            } else {
                Failure::Declined(said)
            });
        }
        let answer: Answer = serde_json::from_str(&text).map_err(|error| Failure::Unreachable(format!("the Claude API's answer is not a message: {error}")))?;
        let usage = Usage {
            input: answer.usage.input_tokens,
            output: answer.usage.output_tokens,
            cache_write: answer.usage.cache_creation_input_tokens.unwrap_or(0),
            cache_read: answer.usage.cache_read_input_tokens.unwrap_or(0),
        };
        let written: String = answer
            .content
            .iter()
            .filter(|block| block.kind == "text")
            .filter_map(|block| block.text.as_deref())
            .collect();
        let (output, note) = match answer.stop_reason.as_deref() {
            Some("end_turn") | None => match serde_json::from_str::<Value>(&written) {
                Ok(output) => (output, None),
                Err(error) => (Value::Null, Some(format!("the reply is not JSON: {error}"))),
            },
            Some("max_tokens") => (Value::Null, Some("the reply was cut short at its length limit".to_string())),
            Some("refusal") => (Value::Null, Some("the model declined to write it".to_string())),
            Some(other) => (Value::Null, Some(format!("the reply stopped: {other}"))),
        };
        Ok(Reply {
            output,
            note,
            cost_micros: price(&answer.model).map(|price| price.of(&usage)),
            model: answer.model,
            usage,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_priced_by_its_model() {
        let usage = Usage {
            input: 3_000,
            output: 2_000,
            cache_write: 0,
            cache_read: 0,
        };
        // 3000 × $4/M + 2000 × $20/M = $0.012 + $0.040.
        assert_eq!(price("claude-opus-5-5").unwrap().of(&usage), 52_000);
        let cached = Usage {
            input: 0,
            output: 0,
            cache_write: 1_000,
            cache_read: 10_000,
        };
        // 1000 × $5/M + 10000 × $0.20/M.
        assert_eq!(price("claude-opus-5-5").unwrap().of(&cached), 7_000);
        assert!(
            price("claude-unheard-of").is_none(),
            "an unlisted model is priced at nothing known, not at zero"
        );
    }
}
