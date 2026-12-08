//! The desk: the learner's own computer writing the stand's material with
//! their Claude Code.
//!
//! `hilvan compile --stand <address>` signs in to the stand with the
//! learner's password, takes the requests waiting there one by one, writes
//! each with `claude -p` - no tools, no settings, no session kept, the reply
//! held to the material's schema - and hands the reply back. The stand
//! checks it as it checks the API's; a refused one comes back as the next
//! request, with the reasons, until it passes or fails. Nothing is written on
//! the computer and nothing of the learner model stays on it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use reqwest::StatusCode;
use reqwest::header::{COOKIE, SET_COOKIE};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt as _;
use tokio::process::Command;

use super::provider::{EFFORT, Failure, Kind, Provider, Reply, Request, Usage};
use super::{Given, Order, State};
use crate::auth;

/// How long a reply may take before it is given up: a careful story is a
/// few minutes at most.
const WRITING: Duration = Duration::from_secs(600);

/// Claude Code, run as a command.
#[derive(Debug, Clone)]
pub struct ClaudeCode {
    /// The command: `claude`, or a path to it.
    pub program: PathBuf,
}

impl ClaudeCode {
    /// Claude Code as `--claude` names it.
    ///
    /// On Windows a bare name is looked up on the path first. npm installs
    /// `claude` there as a `claude.cmd` shim, and a program is started
    /// without a shell, so it finds no `claude.exe`; nor could the shim be
    /// run through `cmd.exe` with a system prompt of several lines on the
    /// command line. The executable the shim runs is run instead.
    #[must_use]
    pub fn new(program: &str) -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        Self {
            program: locate(program, std::env::split_paths(&path), cfg!(windows)).unwrap_or_else(|| PathBuf::from(program)),
        }
    }
}

/// Where a bare command name runs from on Windows: `<name>.exe` on the
/// path, or the one an npm shim `<name>.cmd` runs. `None` for a path, a
/// name with an extension, a name not found, and anywhere but Windows,
/// where the system finds the command itself.
fn locate(program: &str, path: impl IntoIterator<Item = PathBuf>, windows: bool) -> Option<PathBuf> {
    if !windows || program.contains(['/', '\\']) || Path::new(program).extension().is_some() {
        return None;
    }
    for directory in path {
        let executable = directory.join(format!("{program}.exe"));
        if executable.is_file() {
            return Some(executable);
        }
        let behind = directory.join("node_modules/@anthropic-ai/claude-code/bin").join(format!("{program}.exe"));
        if directory.join(format!("{program}.cmd")).is_file() && behind.is_file() {
            return Some(behind);
        }
    }
    None
}

/// What `claude -p --output-format json` prints, as far as hilvan reads it.
#[derive(Deserialize)]
struct Printed {
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    subtype: Option<String>,
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    structured_output: Option<Value>,
    #[serde(default)]
    usage: Option<Counted>,
    #[serde(default, rename = "modelUsage")]
    model_usage: HashMap<String, Value>,
}

// Claude Code's own names.
#[allow(clippy::struct_field_names)]
#[derive(Deserialize)]
struct Counted {
    #[serde(default)]
    input_tokens: i64,
    #[serde(default)]
    output_tokens: i64,
    #[serde(default)]
    cache_creation_input_tokens: i64,
    #[serde(default)]
    cache_read_input_tokens: i64,
}

impl ClaudeCode {
    /// The arguments a request is written with: print mode with no tools, no
    /// settings, no MCP servers and no session kept - a compiler run, not an
    /// assistant with the computer to hand.
    fn arguments(request: &Request) -> Result<Vec<String>> {
        Ok(vec![
            "-p".into(),
            "--output-format".into(),
            "json".into(),
            "--model".into(),
            request.model.clone(),
            "--effort".into(),
            EFFORT.into(),
            "--tools".into(),
            String::new(),
            "--no-session-persistence".into(),
            "--strict-mcp-config".into(),
            "--disable-slash-commands".into(),
            "--setting-sources".into(),
            String::new(),
            "--system-prompt".into(),
            request.system.clone(),
            "--json-schema".into(),
            serde_json::to_string(&request.schema).context("failed to write the schema")?,
        ])
    }
}

/// Reads what Claude Code printed into a reply.
fn reply_of(printed: &str, asked: &str) -> Result<Reply, Failure> {
    let printed: Printed =
        serde_json::from_str(printed.trim()).map_err(|error| Failure::Unreachable(format!("Claude Code printed something other than its result: {error}")))?;
    if printed.is_error {
        let said = printed.result.or(printed.subtype).unwrap_or_else(|| "no reason given".to_string());
        return Err(Failure::Declined(format!("Claude Code could not write it: {said}")));
    }
    let usage = printed.usage.map_or_else(Usage::default, |counted| Usage {
        input: counted.input_tokens,
        output: counted.output_tokens,
        cache_write: counted.cache_creation_input_tokens,
        cache_read: counted.cache_read_input_tokens,
    });
    // The model that wrote the most of it: a reply is one model's, but the
    // count is kept per model.
    let model = printed
        .model_usage
        .iter()
        .max_by_key(|(_, counted)| counted.get("outputTokens").and_then(Value::as_i64).unwrap_or(0))
        .map_or_else(|| asked.to_string(), |(model, _)| model.clone());
    let (output, note) = match printed.structured_output {
        Some(output) if !output.is_null() => (output, None),
        _ => (Value::Null, Some("Claude Code returned no material in the shape asked".to_string())),
    };
    Ok(Reply {
        output,
        note,
        model,
        usage,
        cost_micros: None,
    })
}

impl Provider for ClaudeCode {
    fn kind(&self) -> Kind {
        Kind::Desk
    }

    async fn write(&self, request: &Request) -> Result<Reply, Failure> {
        let arguments = Self::arguments(request).map_err(|error| Failure::Declined(format!("{error:#}")))?;
        let mut child = Command::new(&self.program)
            .args(&arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| {
                Failure::Declined(format!(
                    "{} could not be started: {error}; is Claude Code installed? Pass --claude with its path",
                    self.program.display()
                ))
            })?;
        // The prompt goes in on standard input: it holds every word the
        // learner knows, and a command line has a length limit.
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(request.prompt.as_bytes())
                .await
                .map_err(|error| Failure::Unreachable(format!("the prompt could not be handed to Claude Code: {error}")))?;
        }
        let output = tokio::time::timeout(WRITING, child.wait_with_output())
            .await
            .map_err(|_| Failure::Unreachable(format!("Claude Code wrote nothing in {} minutes", WRITING.as_secs() / 60)))?
            .map_err(|error| Failure::Unreachable(format!("Claude Code stopped: {error}")))?;
        let printed = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() && printed.trim().is_empty() {
            let said = String::from_utf8_lossy(&output.stderr);
            return Err(Failure::Declined(format!("Claude Code failed: {}", said.trim())));
        }
        reply_of(&printed, &request.model)
    }
}

/// The stand, as the desk talks to it.
struct Stand {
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
    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.with_cookie(self.http.get(format!("{}{path}", self.base)))
    }

    fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.with_cookie(self.http.post(format!("{}{path}", self.base)))
    }

    fn with_cookie(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.cookie {
            Some(cookie) => builder.header(COOKIE, cookie),
            None => builder,
        }
    }

    /// Signs in when the stand asks for it, with the password the closure
    /// gives.
    async fn sign_in(&mut self, password: impl FnOnce() -> Result<String>) -> Result<()> {
        let session: Session = self
            .get("/api/session")
            .send()
            .await
            .with_context(|| format!("the stand at {} could not be reached", self.base))?
            .error_for_status()
            .context("the stand did not say whether it is locked")?
            .json()
            .await
            .context("the stand's answer about its session is not one")?;
        if !session.required || session.signed_in {
            return Ok(());
        }
        let response = self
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
        self.cookie = Some(cookie.to_string());
        Ok(())
    }

    async fn sign_out(&self) {
        if self.cookie.is_some() {
            let _ = self.with_cookie(self.http.delete(format!("{}/api/session", self.base))).send().await;
        }
    }

    async fn take(&self) -> Result<Option<Order>> {
        let response = self.post("/api/desk/take").send().await.context("the stand could not be asked for a request")?;
        match response.status() {
            StatusCode::NO_CONTENT => Ok(None),
            status if status.is_success() => Ok(Some(response.json().await.context("the stand's request is not one")?)),
            status => bail!("{}", said(status, response).await),
        }
    }

    async fn give(&self, order: &Order, reply: &Reply) -> Result<Given> {
        let response = self
            .post(&format!("/api/desk/{}", order.id))
            .json(&json!({ "attempt": order.attempt, "reply": reply }))
            .send()
            .await
            .context("the reply could not be handed to the stand")?;
        let status = response.status();
        if status.is_success() {
            return response.json().await.context("the stand's answer to a reply is not one");
        }
        bail!("{}", said(status, response).await)
    }

    async fn release(&self, order: &Order) {
        let _ = self.post(&format!("/api/desk/{}/release", order.id)).send().await;
    }
}

/// What a refusal of the stand says.
async fn said(status: StatusCode, response: reqwest::Response) -> String {
    let text = response.text().await.unwrap_or_default();
    serde_json::from_str::<Said>(&text).map_or_else(|_| format!("the stand answered {status}"), |said| said.error)
}

/// What a desk run did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Done {
    pub ready: usize,
    pub failed: usize,
    pub tokens: i64,
}

/// Writes every request waiting on a stand with a writer, saying each step
/// on `say`, and signs out.
///
/// # Errors
///
/// Fails when the stand cannot be reached or signed in to, or the writer
/// cannot write at all; a request it was writing is put back to wait.
pub async fn run(stand: &str, password: impl FnOnce() -> Result<String>, writer: &impl Provider, mut say: impl FnMut(&str)) -> Result<Done> {
    let http = reqwest::Client::builder()
        .user_agent(concat!("hilvan/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(60))
        .build()
        .context("the HTTP client could not start")?;
    let mut stand = Stand {
        base: stand.trim_end_matches('/').to_string(),
        http,
        cookie: None,
    };
    stand.sign_in(password).await?;
    let result = work(&stand, writer, &mut say).await;
    stand.sign_out().await;
    result
}

async fn work(stand: &Stand, writer: &impl Provider, say: &mut impl FnMut(&str)) -> Result<Done> {
    let mut done = Done::default();
    while let Some(order) = stand.take().await? {
        say(&format!("{} {}: writing reply {}…", order.template, order.id, order.attempt + 1));
        let reply = match writer.write(&order.request).await {
            Ok(reply) => reply,
            Err(failure) => {
                stand.release(&order).await;
                return Err(anyhow::anyhow!(failure)).context(format!("{} {} was put back to wait", order.template, order.id));
            }
        };
        done.tokens += reply.usage.total();
        let given = stand.give(&order, &reply).await?;
        match given.state {
            State::Ready => {
                done.ready += 1;
                say(&format!("{} {}: ready, {} tokens", order.template, order.id, reply.usage.total()));
            }
            State::Failed => {
                done.failed += 1;
                say(&format!("{} {}: refused and given up: {}", order.template, order.id, given.reasons.join("; ")));
            }
            _ => say(&format!(
                "{} {}: refused, written again: {}",
                order.template,
                order.id,
                given.reasons.join("; ")
            )),
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_code_is_found_behind_an_npm_shim_on_windows() {
        let npm = tempfile::tempdir().unwrap();
        let native = tempfile::tempdir().unwrap();
        let behind = npm.path().join("node_modules/@anthropic-ai/claude-code/bin");
        std::fs::create_dir_all(&behind).unwrap();
        std::fs::write(behind.join("claude.exe"), "").unwrap();
        std::fs::write(npm.path().join("claude.cmd"), "").unwrap();
        let path = || vec![PathBuf::from("/nowhere"), npm.path().to_path_buf(), native.path().to_path_buf()];
        assert_eq!(locate("claude", path(), true), Some(behind.join("claude.exe")));
        // An executable of its own earlier on the path comes first.
        std::fs::write(native.path().join("claude.exe"), "").unwrap();
        let first = vec![native.path().to_path_buf(), npm.path().to_path_buf()];
        assert_eq!(locate("claude", first, true), Some(native.path().join("claude.exe")));
        // A path, a name with an extension, another system: as given.
        assert_eq!(locate("C:/tools/claude.exe", path(), true), None);
        assert_eq!(locate("claude.cmd", path(), true), None);
        assert_eq!(locate("claude", path(), false), None);
        assert_eq!(locate("nothing-here", path(), true), None);
    }

    #[test]
    fn what_claude_code_prints_is_read_into_a_reply_without_money() {
        let printed = r#"{"type":"result","subtype":"success","is_error":false,"result":"{}",
            "structured_output":{"title":"T"},
            "usage":{"input_tokens":2,"cache_creation_input_tokens":1186,"cache_read_input_tokens":40,"output_tokens":58},
            "modelUsage":{"claude-opus-5-5":{"outputTokens":58},"claude-haiku-5-5":{"outputTokens":3}},
            "total_cost_usd":0.0053}"#;
        let reply = reply_of(printed, "claude-opus-5-5").unwrap();
        assert_eq!(reply.output, json!({ "title": "T" }));
        assert_eq!(reply.model, "claude-opus-5-5");
        assert_eq!(reply.usage.total(), 2 + 1186 + 40 + 58);
        assert_eq!(reply.cost_micros, None, "a subscription pays for the desk: tokens, no money");
    }

    #[test]
    fn an_error_or_a_missing_shape_is_said() {
        let refused = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"Not logged in"}"#;
        assert!(matches!(reply_of(refused, "m"), Err(Failure::Declined(said)) if said.contains("Not logged in")));
        let shapeless = r#"{"type":"result","subtype":"success","is_error":false,"result":"hello"}"#;
        let reply = reply_of(shapeless, "m").unwrap();
        assert!(reply.output.is_null() && reply.note.is_some());
    }

    #[test]
    fn claude_code_is_run_with_nothing_to_hand() {
        let request = Request {
            model: "claude-opus-5-5".into(),
            system: "S".into(),
            prompt: "P".into(),
            schema: json!({ "type": "object" }),
        };
        let arguments = ClaudeCode::arguments(&request).unwrap();
        let after = |flag: &str| arguments[arguments.iter().position(|a| a == flag).unwrap() + 1].clone();
        assert_eq!(after("--tools"), "", "no tools: a compiler run, not an assistant");
        assert_eq!(after("--setting-sources"), "");
        assert_eq!(after("--model"), "claude-opus-5-5");
        assert_eq!(after("--system-prompt"), "S");
        assert!(arguments.contains(&"--no-session-persistence".to_string()));
        assert!(!arguments.contains(&"P".to_string()), "the prompt goes in on standard input");
    }
}
