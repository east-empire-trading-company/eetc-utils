//! A small client for the Claude Messages API.
//!
//! There is no official Anthropic SDK for Rust, so this calls
//! `POST /v1/messages` directly with the same `reqwest` and `serde` the other
//! clients use, rather than depending on a third-party SDK with an API key in
//! its path.
//!
//! [`ClaudeClient`] is async; [`blocking::ClaudeClient`] is the same API
//! without `await`.
//!
//! # Examples
//!
//! ```no_run
//! use eetc_utils::clients::claude::{ClaudeClient, MessageOptions};
//!
//! # async fn example() -> Result<(), eetc_utils::Error> {
//! let client = ClaudeClient::new("your-api-key");
//! let reply = client
//!     .send_message("What is the capital of France?", &MessageOptions::default())
//!     .await?;
//! println!("{reply}");
//! # Ok(())
//! # }
//! ```

pub mod blocking;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::error::{Error, Result};

/// The default model, matching the Python library's `DEFAULT_MODEL`.
///
/// Both halves of `eetc-utils` must call the same model to stay comparable, so
/// this tracks `src/eetc_utils/clients/claude.py` rather than the newest model.
pub const DEFAULT_MODEL: &str = "claude-sonnet-5";

/// The default output cap, matching the Python library.
pub const DEFAULT_MAX_TOKENS: u32 = 4096;

/// The Messages API endpoint.
pub(crate) const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// The API version header every request sends.
pub(crate) const ANTHROPIC_VERSION: &str = "2023-06-01";

/// The environment variable the API key falls back to.
pub(crate) const API_KEY_ENV: &str = "ANTHROPIC_API_KEY";

/// One conversation turn.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::claude::Turn;
///
/// let turn = Turn::user("What is 2 + 2?");
/// assert_eq!(turn.role, "user");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    /// `user` or `assistant`.
    pub role: String,
    /// The text of the turn.
    pub content: String,
}

impl Turn {
    /// Builds a user turn.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::Turn;
    ///
    /// assert_eq!(Turn::user("hi").content, "hi");
    /// ```
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_owned(),
            content: content.into(),
        }
    }

    /// Builds an assistant turn.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::Turn;
    ///
    /// assert_eq!(Turn::assistant("hello").role, "assistant");
    /// ```
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_owned(),
            content: content.into(),
        }
    }
}

/// The optional settings for one request.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::claude::MessageOptions;
///
/// let options = MessageOptions { system: Some("Be terse."), ..MessageOptions::default() };
/// assert_eq!(options.max_tokens, eetc_utils::clients::claude::DEFAULT_MAX_TOKENS);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct MessageOptions<'a> {
    /// System prompt steering Claude's behaviour for this request.
    pub system: Option<&'a str>,
    /// Prior conversation turns, sent before the prompt.
    pub messages: &'a [Turn],
    /// Model for this request. `None` uses the client's model.
    pub model: Option<&'a str>,
    /// Maximum number of tokens to generate.
    pub max_tokens: u32,
}

impl Default for MessageOptions<'_> {
    fn default() -> Self {
        Self {
            system: None,
            messages: &[],
            model: None,
            max_tokens: DEFAULT_MAX_TOKENS,
        }
    }
}

/// Builds the request body for a message, appending `prompt` as the final user
/// turn after any prior `messages`.
pub(crate) fn message_body(prompt: &str, model: &str, options: &MessageOptions) -> Value {
    let mut conversation: Vec<Turn> = options.messages.to_vec();
    conversation.push(Turn::user(prompt));

    let mut body = Map::new();
    body.insert("model".to_owned(), json!(options.model.unwrap_or(model)));
    body.insert("max_tokens".to_owned(), json!(options.max_tokens));
    body.insert("messages".to_owned(), json!(conversation));
    if let Some(system) = options.system {
        body.insert("system".to_owned(), json!(system));
    }

    Value::Object(body)
}

/// Concatenates every text block of a Claude response.
///
/// Non-text blocks, such as thinking or tool use, are skipped, as the Python
/// library's `_extract_text` skips them.
pub(crate) fn extract_text(message: &Value) -> String {
    let Some(blocks) = message.get("content").and_then(Value::as_array) else {
        return String::new();
    };

    blocks
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect()
}

/// An async client for the Claude Messages API.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::claude::ClaudeClient;
///
/// let client = ClaudeClient::with_base_url("key", "http://localhost:8000");
/// assert_eq!(client.model(), eetc_utils::clients::claude::DEFAULT_MODEL);
/// ```
#[derive(Debug, Clone)]
pub struct ClaudeClient {
    api_key: String,
    base_url: String,
    model: String,
    http: reqwest::Client,
}

impl ClaudeClient {
    /// Creates a client with the given API key and the default model.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::ClaudeClient;
    ///
    /// let client = ClaudeClient::new("your-api-key");
    /// # let _ = client;
    /// ```
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::with_base_url(api_key, DEFAULT_BASE_URL)
    }

    /// Creates a client with the API key from `ANTHROPIC_API_KEY`.
    ///
    /// This is the Rust counterpart of leaving `api_key` unset in Python, where
    /// the `anthropic` SDK reads the same variable.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] if the variable is unset or empty.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::claude::ClaudeClient;
    ///
    /// let client = ClaudeClient::from_env()?;
    /// # let _ = client;
    /// # Ok::<(), eetc_utils::Error>(())
    /// ```
    pub fn from_env() -> Result<Self> {
        let api_key = std::env::var(API_KEY_ENV).unwrap_or_default();
        if api_key.is_empty() {
            return Err(Error::InvalidInput(format!("{API_KEY_ENV} is not set")));
        }

        Ok(Self::new(api_key))
    }

    /// Creates a client pointing at `base_url`, for tests and proxies.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::ClaudeClient;
    ///
    /// let client = ClaudeClient::with_base_url("key", "http://x");
    /// assert_eq!(client.base_url(), "http://x");
    /// ```
    pub fn with_base_url(api_key: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: base_url.into(),
            model: DEFAULT_MODEL.to_owned(),
            http: reqwest::Client::new(),
        }
    }

    /// Returns a client that uses `model` by default.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::ClaudeClient;
    ///
    /// let client = ClaudeClient::new("key").with_model("claude-opus-5-5");
    /// assert_eq!(client.model(), "claude-opus-5-5");
    /// ```
    #[must_use]
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    /// Returns the model used when a request does not name one.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::{ClaudeClient, DEFAULT_MODEL};
    ///
    /// assert_eq!(ClaudeClient::new("key").model(), DEFAULT_MODEL);
    /// ```
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Returns the base URL this client sends to.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::ClaudeClient;
    ///
    /// assert!(ClaudeClient::new("key").base_url().contains("anthropic.com"));
    /// ```
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Sends a prompt to Claude and returns its reply as text.
    ///
    /// Appends `prompt` as the final user turn after any prior
    /// `options.messages`, so the same method covers single- and multi-turn
    /// conversations.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the API answers with an error status.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::claude::{ClaudeClient, MessageOptions};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = ClaudeClient::new("your-api-key");
    /// let reply = client.send_message("Hello", &MessageOptions::default()).await?;
    /// # let _ = reply;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn send_message(&self, prompt: &str, options: &MessageOptions<'_>) -> Result<String> {
        let message = self.send_message_raw(prompt, options).await?;

        Ok(extract_text(&message))
    }

    /// Sends a prompt and returns the raw API response.
    ///
    /// This is the counterpart of the Python library's `as_text=False`, for
    /// callers that need `stop_reason`, `usage` or non-text blocks.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the API answers with an error status.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::claude::{ClaudeClient, MessageOptions};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = ClaudeClient::new("your-api-key");
    /// let message = client.send_message_raw("Hello", &MessageOptions::default()).await?;
    /// let stop_reason = message.get("stop_reason").and_then(|v| v.as_str());
    /// # let _ = stop_reason;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn send_message_raw(
        &self,
        prompt: &str,
        options: &MessageOptions<'_>,
    ) -> Result<Value> {
        let url = format!("{}/v1/messages", self.base_url);
        let body = message_body(prompt, &self.model, options);

        let response = self
            .http
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&body)
            .send()
            .await?;
        let status = response.status();

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(Error::Status {
                status: status.as_u16(),
                url,
                body,
            });
        }

        Ok(serde_json::from_str(&response.text().await?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_body_appends_the_prompt_after_prior_turns() {
        let history = [Turn::user("first"), Turn::assistant("second")];

        let body = message_body(
            "third",
            DEFAULT_MODEL,
            &MessageOptions {
                messages: &history,
                ..MessageOptions::default()
            },
        );

        assert_eq!(
            body,
            json!({
                "model": DEFAULT_MODEL,
                "max_tokens": DEFAULT_MAX_TOKENS,
                "messages": [
                    {"role": "user", "content": "first"},
                    {"role": "assistant", "content": "second"},
                    {"role": "user", "content": "third"},
                ],
            })
        );
    }

    #[test]
    fn message_body_omits_system_when_unset_and_prefers_the_request_model() {
        let body = message_body(
            "hi",
            DEFAULT_MODEL,
            &MessageOptions {
                model: Some("claude-opus-5-5"),
                max_tokens: 100,
                ..MessageOptions::default()
            },
        );

        assert_eq!(
            body,
            json!({
                "model": "claude-opus-5-5",
                "max_tokens": 100,
                "messages": [{"role": "user", "content": "hi"}],
            })
        );
    }

    #[test]
    fn message_body_includes_system_when_set() {
        let body = message_body(
            "hi",
            DEFAULT_MODEL,
            &MessageOptions {
                system: Some("Be terse."),
                ..MessageOptions::default()
            },
        );

        assert_eq!(body["system"], json!("Be terse."));
    }

    #[test]
    fn extract_text_joins_text_blocks_and_skips_the_rest() {
        let message = json!({"content": [
            {"type": "text", "text": "Hello "},
            {"type": "thinking", "thinking": "ignored"},
            {"type": "text", "text": "world"},
        ]});

        assert_eq!(extract_text(&message), "Hello world");
    }

    #[test]
    fn extract_text_returns_empty_for_a_response_with_no_content() {
        assert_eq!(extract_text(&json!({"stop_reason": "refusal"})), "");
    }
}
