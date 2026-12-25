//! The blocking EETC Notifications Manager client.
//!
//! Identical to [`super::EetcNotificationsClient`] without `await`. Calling it
//! from inside an async runtime panics, as any blocking reqwest client does.
//!
//! # Examples
//!
//! ```no_run
//! use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
//!
//! # fn example() -> Result<(), eetc_utils::Error> {
//! let client = EetcNotificationsClient::new("your-api-key");
//! client.send_post_on_x("Trade executed")?;
//! # Ok(())
//! # }
//! ```

use serde_json::Value;

use crate::clients::eetc_notifications::{
    API_KEY_HEADER, DEFAULT_BASE_URL, email_request, telegram_request, x_request,
};
use crate::error::{Error, Result};

/// A blocking client for the EETC Notifications Manager API.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
///
/// let client = EetcNotificationsClient::with_base_url("key", "http://x");
/// assert_eq!(client.base_url(), "http://x");
/// ```
#[derive(Debug, Clone)]
pub struct EetcNotificationsClient {
    api_key: String,
    base_url: String,
    http: reqwest::blocking::Client,
}

impl EetcNotificationsClient {
    /// Creates a client pointing at the live Notifications Manager.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
    ///
    /// let client = EetcNotificationsClient::new("your-api-key");
    /// # let _ = client;
    /// ```
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::with_base_url(api_key, DEFAULT_BASE_URL)
    }

    /// Creates a client pointing at `base_url`, for tests and staging.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
    ///
    /// let client = EetcNotificationsClient::with_base_url("key", "http://x");
    /// assert_eq!(client.base_url(), "http://x");
    /// ```
    pub fn with_base_url(api_key: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: base_url.into(),
            http: reqwest::blocking::Client::new(),
        }
    }

    /// Returns the base URL this client sends to.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
    ///
    /// assert_eq!(EetcNotificationsClient::with_base_url("k", "http://x").base_url(), "http://x");
    /// ```
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Sends one request and returns the echoed body.
    fn post(&self, path: &str, payload: &Value) -> Result<Value> {
        let url = format!("{}{path}", self.base_url);
        let response = self
            .http
            .post(&url)
            .header(API_KEY_HEADER, &self.api_key)
            .json(payload)
            .send()?;
        let status = response.status();

        if status.is_client_error() || status.is_server_error() {
            let body = response.text().unwrap_or_default();
            return Err(Error::Status {
                status: status.as_u16(),
                url,
                body,
            });
        }

        Ok(serde_json::from_str(&response.text()?)?)
    }

    /// Sends a message to the EETC Telegram channel.
    ///
    /// `msg` is at most 4096 characters and is parsed as Telegram HTML
    /// (`<b>`, `<i>`, `<a href>`, `<code>`, ...), so literal `<`, `>` and `&`
    /// must be escaped as `&lt;`, `&gt;` and `&amp;`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the API answers 4xx or 5xx.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcNotificationsClient::new("your-api-key");
    /// client.send_message_to_telegram("<b>Filled</b>: BUY 100 AAPL")?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn send_message_to_telegram(&self, msg: &str) -> Result<Value> {
        let (path, payload) = telegram_request(msg);

        self.post(path, &payload)
    }

    /// Posts a message as plain text on the EETC X profile.
    ///
    /// X silently rejects posts over 280 characters and duplicates of recent
    /// posts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the API answers 4xx or 5xx.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcNotificationsClient::new("your-api-key");
    /// client.send_post_on_x("Trade executed: BUY 100 AAPL @ $150")?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn send_post_on_x(&self, msg: &str) -> Result<Value> {
        let (path, payload) = x_request(msg);

        self.post(path, &payload)
    }

    /// Sends one HTML email from the EETC sender address.
    ///
    /// Every recipient goes in the To field, so each one sees the others; call
    /// once per recipient if that matters.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the API answers 4xx or 5xx.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_notifications::blocking::EetcNotificationsClient;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcNotificationsClient::new("your-api-key");
    /// client.send_email("Daily report", "<h1>Done</h1>", &["desk@example.com"])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn send_email(&self, subject: &str, body_html: &str, recipients: &[&str]) -> Result<Value> {
        let (path, payload) = email_request(subject, body_html, recipients);

        self.post(path, &payload)
    }
}
