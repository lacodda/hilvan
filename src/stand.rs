//! A stand, talked to from the learner's own computer: `hilvan compile` and
//! `hilvan week` are ordinary signed-in clients of its API, and nothing on
//! the stand is opened for them.

use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use reqwest::StatusCode;
use reqwest::header::{COOKIE, SET_COOKIE};
use serde::Deserialize;
use serde_json::json;

use crate::auth;

/// A stand, signed in to.
pub struct Stand {
    base: String,
    http: reqwest::Client,
    cookie: Option<String>,
}

#[derive(Deserialize)]
struct Session {
    required: bool,
    signed_in: bool,
}

#[derive(Deserialize)]
struct Said {
    error: String,
}

impl Stand {
    /// A request to read `path`, `/api/today`, as the signed-in learner.
    pub fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.with_cookie(self.http.get(format!("{}{path}", self.base)))
    }

    /// A request to do `path`.
    pub fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.with_cookie(self.http.post(format!("{}{path}", self.base)))
    }

    fn with_cookie(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.cookie {
            Some(cookie) => builder.header(COOKIE, cookie),
            None => builder,
        }
    }

    /// Signs in to the stand at an address, with the password the closure
    /// gives - asked only when the stand is locked.
    ///
    /// # Errors
    ///
    /// Fails when the stand cannot be reached, or refuses the password.
    pub async fn sign_in(address: &str, password: impl FnOnce() -> Result<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("hilvan/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(60))
            .build()
            .context("the HTTP client could not start")?;
        let mut stand = Self {
            base: address.trim_end_matches('/').to_string(),
            http,
            cookie: None,
        };
        let session: Session = stand
            .get("/api/session")
            .send()
            .await
            .with_context(|| format!("the stand at {} could not be reached", stand.base))?
            .error_for_status()
            .context("the stand did not say whether it is locked")?
            .json()
            .await
            .context("the stand's answer about its session is not one")?;
        if !session.required || session.signed_in {
            return Ok(stand);
        }
        let response = stand
            .post("/api/session")
            .json(&json!({ "password": password()? }))
            .send()
            .await
            .context("the stand could not be signed in to")?;
        if response.status() == StatusCode::UNAUTHORIZED {
            bail!("the stand refused the password");
        }
        let response = response.error_for_status().context("the stand could not be signed in to")?;
        let cookie = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find_map(|value| value.split(';').next().filter(|pair| pair.starts_with(&format!("{}=", auth::COOKIE))))
            .context("the stand signed in without handing a session")?;
        stand.cookie = Some(cookie.to_string());
        Ok(stand)
    }

    /// What the stand answers at `path`, as text.
    ///
    /// # Errors
    ///
    /// Fails when the stand cannot be reached, or refuses, with what it
    /// said.
    pub async fn text(&self, path: &str) -> Result<String> {
        let response = self
            .get(path)
            .send()
            .await
            .with_context(|| format!("the stand at {} could not be reached", self.base))?;
        let status = response.status();
        if !status.is_success() {
            bail!("{}", said(status, response).await);
        }
        response.text().await.context("the stand's answer broke off")
    }

    /// Signs out: the session the run opened does not outlive it.
    pub async fn sign_out(&self) {
        if self.cookie.is_some() {
            let _ = self.with_cookie(self.http.delete(format!("{}/api/session", self.base))).send().await;
        }
    }
}

/// What a refusal of the stand says.
pub async fn said(status: StatusCode, response: reqwest::Response) -> String {
    let text = response.text().await.unwrap_or_default();
    serde_json::from_str::<Said>(&text).map_or_else(|_| format!("the stand answered {status}"), |said| said.error)
}
