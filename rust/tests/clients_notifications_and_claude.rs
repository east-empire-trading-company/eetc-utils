//! Notifications Manager and Claude client tests, against a local mock server.
//!
//! These assert the request as well as the result: the path, the auth header
//! and the JSON body. No test reaches a real API.

use eetc_utils::clients::claude::{MessageOptions, Turn, blocking as claude_blocking};
use eetc_utils::clients::eetc_notifications::blocking as notifications_blocking;
use httpmock::prelude::*;
use serde_json::json;

const API_KEY: &str = "test-api-key-123";

#[test]
fn send_message_to_telegram_posts_the_message_with_the_key() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/api/v1/telegram/send_message")
            .header("X-API-Key", API_KEY)
            .json_body(json!({"message": "<b>Filled</b>: BUY 100 AAPL"}));
        then.status(200)
            .json_body(json!({"message": "<b>Filled</b>: BUY 100 AAPL"}));
    });
    let client =
        notifications_blocking::EetcNotificationsClient::with_base_url(API_KEY, server.base_url());

    let echoed = client
        .send_message_to_telegram("<b>Filled</b>: BUY 100 AAPL")
        .expect("the send is accepted");

    mock.assert();
    assert_eq!(echoed["message"], json!("<b>Filled</b>: BUY 100 AAPL"));
}

#[test]
fn send_post_on_x_posts_to_the_x_path() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/api/v1/x/post")
            .header("X-API-Key", API_KEY)
            .json_body(json!({"message": "Trade executed"}));
        then.status(200)
            .json_body(json!({"message": "Trade executed"}));
    });
    let client =
        notifications_blocking::EetcNotificationsClient::with_base_url(API_KEY, server.base_url());

    client
        .send_post_on_x("Trade executed")
        .expect("the send is accepted");

    mock.assert();
}

#[test]
fn send_email_posts_subject_body_and_every_recipient() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/api/v1/email/send_email")
            .header("X-API-Key", API_KEY)
            .json_body(json!({
                "subject": "Daily report",
                "body_html": "<h1>Done</h1>",
                "recipients": ["desk@example.com", "risk@example.com"],
            }));
        then.status(200)
            .json_body(json!({"subject": "Daily report"}));
    });
    let client =
        notifications_blocking::EetcNotificationsClient::with_base_url(API_KEY, server.base_url());

    client
        .send_email(
            "Daily report",
            "<h1>Done</h1>",
            &["desk@example.com", "risk@example.com"],
        )
        .expect("the send is accepted");

    mock.assert();
}

#[test]
fn a_notifications_error_status_is_reported() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(POST).path("/api/v1/x/post");
        then.status(401).body("bad key");
    });
    let client =
        notifications_blocking::EetcNotificationsClient::with_base_url(API_KEY, server.base_url());

    let result = client.send_post_on_x("nope");

    assert!(
        matches!(result, Err(eetc_utils::Error::Status { status: 401, .. })),
        "got {result:?}"
    );
}

#[test]
fn send_message_sends_the_anthropic_headers_and_returns_the_text() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/v1/messages")
            .header("x-api-key", API_KEY)
            .header("anthropic-version", "2023-06-01")
            .json_body(json!({
                "model": eetc_utils::clients::claude::DEFAULT_MODEL,
                "max_tokens": eetc_utils::clients::claude::DEFAULT_MAX_TOKENS,
                "messages": [{"role": "user", "content": "What is the capital of France?"}],
            }));
        then.status(200).json_body(json!({
            "content": [{"type": "text", "text": "The capital of France is Paris."}],
            "stop_reason": "end_turn",
        }));
    });
    let client = claude_blocking::ClaudeClient::with_base_url(API_KEY, server.base_url());

    let reply = client
        .send_message("What is the capital of France?", &MessageOptions::default())
        .expect("the request succeeds");

    mock.assert();
    assert_eq!(reply, "The capital of France is Paris.");
}

#[test]
fn send_message_sends_the_system_prompt_and_prior_turns() {
    let server = MockServer::start();
    let history = [Turn::user("first"), Turn::assistant("second")];
    let mock = server.mock(|when, then| {
        when.method(POST).path("/v1/messages").json_body(json!({
            "model": "claude-opus-5-5",
            "max_tokens": 256,
            "messages": [
                {"role": "user", "content": "first"},
                {"role": "assistant", "content": "second"},
                {"role": "user", "content": "third"},
            ],
            "system": "Be terse.",
        }));
        then.status(200)
            .json_body(json!({"content": [{"type": "text", "text": "ok"}]}));
    });
    let client = claude_blocking::ClaudeClient::with_base_url(API_KEY, server.base_url());

    let reply = client
        .send_message(
            "third",
            &MessageOptions {
                system: Some("Be terse."),
                messages: &history,
                model: Some("claude-opus-5-5"),
                max_tokens: 256,
            },
        )
        .expect("the request succeeds");

    mock.assert();
    assert_eq!(reply, "ok");
}

#[test]
fn send_message_raw_exposes_stop_reason_for_a_refusal() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(POST).path("/v1/messages");
        then.status(200).json_body(json!({
            "content": [],
            "stop_reason": "refusal",
            "stop_details": {"type": "refusal", "category": "cyber"},
        }));
    });
    let client = claude_blocking::ClaudeClient::with_base_url(API_KEY, server.base_url());

    let message = client
        .send_message_raw("something", &MessageOptions::default())
        .expect("the request succeeds");

    // A refusal is a 200 with no text, so a caller that needs to tell a refusal
    // from an empty answer has to read stop_reason.
    assert_eq!(message["stop_reason"], json!("refusal"));
    assert_eq!(
        client
            .send_message("something", &MessageOptions::default())
            .expect("the request succeeds"),
        ""
    );
}

#[test]
fn a_claude_error_status_is_reported() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(POST).path("/v1/messages");
        then.status(429).body("rate limited");
    });
    let client = claude_blocking::ClaudeClient::with_base_url(API_KEY, server.base_url());

    let result = client.send_message("hi", &MessageOptions::default());

    assert!(
        matches!(result, Err(eetc_utils::Error::Status { status: 429, .. })),
        "got {result:?}"
    );
}
