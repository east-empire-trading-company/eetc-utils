//! EETC Notifications Manager sends: Telegram, X and email.
//!
//! Sends are fire-and-forget: the API accepts the request, sends in the
//! background and echoes the request body back. A successful call means the
//! send was accepted, not delivered, so do not retry on success.
//!
//! [`EetcNotificationsClient`] is async; [`blocking::EetcNotificationsClient`]
//! is the same API without `await`.
//!
//! # Examples
//!
//! ```no_run
//! use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
//!
//! # async fn example() -> Result<(), eetc_utils::Error> {
//! let client = EetcNotificationsClient::new("your-api-key");
//! client.send_message_to_telegram("<b>Trade executed</b>: BUY 100 AAPL").await?;
//! # Ok(())
//! # }
//! ```

pub mod blocking;

use serde_json::{Value, json};

use crate::error::{Error, Result};

/// The header the Notifications Manager authenticates with.
pub(crate) const API_KEY_HEADER: &str = "X-API-Key";

/// The live EETC Notifications Manager.
pub(crate) const DEFAULT_BASE_URL: &str =
    "https://eetc-notifications-manager-148296566920.us-east1.run.app";

/// Returns the URL of the live EETC Notifications Manager.
///
/// # Examples
///
/// ```
/// assert!(eetc_utils::clients::eetc_notifications::default_base_url().starts_with("https://"));
/// ```
pub fn default_base_url() -> &'static str {
    DEFAULT_BASE_URL
}

/// Builds the path and body for a Telegram send.
pub(crate) fn telegram_request(message: &str) -> (&'static str, Value) {
    ("/api/v1/telegram/send_message", json!({"message": message}))
}

/// Builds the path and body for an X post.
pub(crate) fn x_request(message: &str) -> (&'static str, Value) {
    ("/api/v1/x/post", json!({"message": message}))
}

/// Builds the path and body for an email send.
pub(crate) fn email_request(
    subject: &str,
    body_html: &str,
    recipients: &[&str],
) -> (&'static str, Value) {
    (
        "/api/v1/email/send_email",
        json!({"subject": subject, "body_html": body_html, "recipients": recipients}),
    )
}

/// An async client for the EETC Notifications Manager API.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
///
/// let client = EetcNotificationsClient::with_base_url("key", "http://localhost:8000");
/// assert_eq!(client.base_url(), "http://localhost:8000");
/// ```
#[derive(Debug, Clone)]
pub struct EetcNotificationsClient {
    api_key: String,
    base_url: String,
    http: reqwest::Client,
}

impl EetcNotificationsClient {
    /// Creates a client pointing at the live Notifications Manager.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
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
    /// use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
    ///
    /// let client = EetcNotificationsClient::with_base_url("key", "http://x");
    /// assert_eq!(client.base_url(), "http://x");
    /// ```
    pub fn with_base_url(api_key: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: base_url.into(),
            http: reqwest::Client::new(),
        }
    }

    /// Returns the base URL this client sends to.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
    ///
    /// assert_eq!(EetcNotificationsClient::with_base_url("k", "http://x").base_url(), "http://x");
    /// ```
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Sends one request and returns the echoed body.
    async fn post(&self, path: &str, payload: &Value) -> Result<Value> {
        let url = format!("{}{path}", self.base_url);
        let response = self
            .http
            .post(&url)
            .header(API_KEY_HEADER, &self.api_key)
            .json(payload)
            .send()
            .await?;
        let status = response.status();

        if status.is_client_error() || status.is_server_error() {
            let body = response.text().await.unwrap_or_default();
            return Err(Error::Status {
                status: status.as_u16(),
                url,
                body,
            });
        }

        Ok(serde_json::from_str(&response.text().await?)?)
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
    /// use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcNotificationsClient::new("your-api-key");
    /// client.send_message_to_telegram("<b>Filled</b>: BUY 100 AAPL").await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn send_message_to_telegram(&self, msg: &str) -> Result<Value> {
        let (path, payload) = telegram_request(msg);

        self.post(path, &payload).await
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
    /// use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcNotificationsClient::new("your-api-key");
    /// client.send_post_on_x("Trade executed: BUY 100 AAPL @ $150").await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn send_post_on_x(&self, msg: &str) -> Result<Value> {
        let (path, payload) = x_request(msg);

        self.post(path, &payload).await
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
    /// use eetc_utils::clients::eetc_notifications::EetcNotificationsClient;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcNotificationsClient::new("your-api-key");
    /// client.send_email("Daily report", "<h1>Done</h1>", &["desk@example.com"]).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn send_email(
        &self,
        subject: &str,
        body_html: &str,
        recipients: &[&str],
    ) -> Result<Value> {
        let (path, payload) = email_request(subject, body_html, recipients);

        self.post(path, &payload).await
    }
}
