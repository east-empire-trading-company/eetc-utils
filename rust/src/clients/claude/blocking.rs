//! The blocking Claude Messages API client.
//!
//! Identical to [`super::ClaudeClient`] without `await`. Calling it from inside
//! an async runtime panics, as any blocking reqwest client does.
//!
//! # Examples
//!
//! ```no_run
//! use eetc_utils::clients::claude::MessageOptions;
//! use eetc_utils::clients::claude::blocking::ClaudeClient;
//!
//! # fn example() -> Result<(), eetc_utils::Error> {
//! let client = ClaudeClient::new("your-api-key");
//! let reply = client.send_message("Hello", &MessageOptions::default())?;
//! println!("{reply}");
//! # Ok(())
//! # }
//! ```

use serde_json::Value;

use crate::clients::claude::{
    ANTHROPIC_VERSION, API_KEY_ENV, DEFAULT_BASE_URL, DEFAULT_MODEL, MessageOptions, extract_text,
    message_body,
};
use crate::error::{Error, Result};

/// A blocking client for the Claude Messages API.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::claude::blocking::ClaudeClient;
///
/// let client = ClaudeClient::with_base_url("key", "http://x");
/// assert_eq!(client.base_url(), "http://x");
/// ```
#[derive(Debug, Clone)]
pub struct ClaudeClient {
    api_key: String,
    base_url: String,
    model: String,
    http: reqwest::blocking::Client,
}

impl ClaudeClient {
    /// Creates a client with the given API key and the default model.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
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
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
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
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
    ///
    /// let client = ClaudeClient::with_base_url("key", "http://x");
    /// assert_eq!(client.base_url(), "http://x");
    /// ```
    pub fn with_base_url(api_key: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: base_url.into(),
            model: DEFAULT_MODEL.to_owned(),
            http: reqwest::blocking::Client::new(),
        }
    }

    /// Returns a client that uses `model` by default.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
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
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
    /// use eetc_utils::clients::claude::DEFAULT_MODEL;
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
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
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
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
    /// use eetc_utils::clients::claude::MessageOptions;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = ClaudeClient::new("your-api-key");
    /// let reply = client.send_message("Hello", &MessageOptions::default())?;
    /// # let _ = reply;
    /// # Ok(())
    /// # }
    /// ```
    pub fn send_message(&self, prompt: &str, options: &MessageOptions<'_>) -> Result<String> {
        let message = self.send_message_raw(prompt, options)?;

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
    /// use eetc_utils::clients::claude::blocking::ClaudeClient;
    /// use eetc_utils::clients::claude::MessageOptions;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = ClaudeClient::new("your-api-key");
    /// let message = client.send_message_raw("Hello", &MessageOptions::default())?;
    /// let stop_reason = message.get("stop_reason").and_then(|v| v.as_str());
    /// # let _ = stop_reason;
    /// # Ok(())
    /// # }
    /// ```
    pub fn send_message_raw(&self, prompt: &str, options: &MessageOptions<'_>) -> Result<Value> {
        let url = format!("{}/v1/messages", self.base_url);
        let body = message_body(prompt, &self.model, options);

        let response = self
            .http
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&body)
            .send()?;
        let status = response.status();

        if !status.is_success() {
            let body = response.text().unwrap_or_default();
            return Err(Error::Status {
                status: status.as_u16(),
                url,
                body,
            });
        }

        Ok(serde_json::from_str(&response.text()?)?)
    }
}
