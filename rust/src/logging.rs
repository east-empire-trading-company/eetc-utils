//! Structured logging that Google Cloud Logging parses natively.
//!
//! Writes one JSON object per line on stdout, following the EETC logging
//! standard (see `docs/logging.md`), which this implements for Rust the way
//! `src/eetc_utils/logging.py` implements it for Python. Projects keep using
//! the `tracing` macros; this module only provides the setup, plus a helper for
//! reading trace IDs.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::logging::configure_logging;
//!
//! configure_logging();
//! tracing::info!(result.rows = 42, duration_ms = 17, "Result written.");
//! ```
//!
//! # Differences from the Python implementation
//!
//! Rust has no exception objects, so nothing fills `exception.type`,
//! `exception.message` and `exception.stacktrace` automatically the way
//! `logger.exception(...)` does. Log them as ordinary fields, which the
//! standard's dotted names support directly:
//!
//! ```
//! # let error = "bad input";
//! tracing::error!(
//!     exception.type = "PolarsError",
//!     exception.message = %error,
//!     "Job failed.",
//! );
//! ```
//!
//! Calling [`configure_logging`] twice is a no-op rather than a replacement:
//! `tracing` allows one global subscriber per process, where Python's
//! `logging.basicConfig(force=True)` swaps the root handler out.

use std::fmt;
use std::io;
use std::sync::Arc;

use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::registry::LookupSpan;

/// Returns the current trace ID, or `None` when there is none.
pub type TraceIdGetter = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// The field Cloud Logging reads a trace from.
const CLOUD_TRACE_FIELD: &str = "logging.googleapis.com/trace";

/// Installs a stdout subscriber following the EETC logging standard.
///
/// Reads `LOG_FORMAT` (`json` by default, or `text` for local runs),
/// `LOG_LEVEL` (`info` by default) and `GOOGLE_CLOUD_PROJECT` (the project ID
/// for the trace field). An unknown `LOG_LEVEL` falls back to `info`.
///
/// Returns `true` if this call installed the subscriber, and `false` if one was
/// already installed, since a process can only have one.
///
/// # Examples
///
/// ```
/// use eetc_utils::logging::configure_logging;
///
/// configure_logging();
/// tracing::info!(job.id = "abc", "Job started.");
/// ```
pub fn configure_logging() -> bool {
    install(None)
}

/// Installs the subscriber, taking the trace ID from `trace_id_getter`.
///
/// The getter is called for every event that has no `trace_id` field, so a
/// project can bind the current request's trace however it likes.
///
/// Returns `true` if this call installed the subscriber.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use eetc_utils::logging::configure_logging_with_trace_id;
///
/// configure_logging_with_trace_id(Arc::new(|| {
///     Some("4bf92f3577b34da6a3ce929d0e0e4736".to_owned())
/// }));
/// ```
pub fn configure_logging_with_trace_id(trace_id_getter: TraceIdGetter) -> bool {
    install(Some(trace_id_getter))
}

fn install(trace_id_getter: Option<TraceIdGetter>) -> bool {
    use tracing_subscriber::prelude::*;

    let level = parse_level(&std::env::var("LOG_LEVEL").unwrap_or_default());
    let text_mode = std::env::var("LOG_FORMAT").unwrap_or_default() == "text";
    let project_id = std::env::var("GOOGLE_CLOUD_PROJECT").unwrap_or_default();

    let layer = if text_mode {
        tracing_subscriber::fmt::layer()
            .with_writer(io::stdout)
            .boxed()
    } else {
        tracing_subscriber::fmt::layer()
            .with_writer(io::stdout)
            .event_format(JsonFormatter::new(project_id, trace_id_getter))
            .boxed()
    };

    tracing_subscriber::registry()
        .with(layer)
        .with(level)
        .try_init()
        .is_ok()
}

/// Maps `LOG_LEVEL` onto a filter, defaulting to `info` as Python does.
fn parse_level(value: &str) -> tracing::level_filters::LevelFilter {
    use tracing::level_filters::LevelFilter;

    match value.to_ascii_lowercase().as_str() {
        "trace" => LevelFilter::TRACE,
        "debug" => LevelFilter::DEBUG,
        "warning" | "warn" => LevelFilter::WARN,
        "error" | "critical" => LevelFilter::ERROR,
        _ => LevelFilter::INFO,
    }
}

/// Formats an event as a JSON line for Google Cloud Logging.
///
/// Each line carries `severity` and `message`, the event's fields as flat keys,
/// and a trace field when there is a trace ID.
///
/// The trace ID comes from the event's `trace_id` field, falling back to the
/// getter. When there is one and `project_id` is set it is written as
/// `logging.googleapis.com/trace`, otherwise as `trace_id`.
///
/// # Examples
///
/// ```
/// use eetc_utils::logging::JsonFormatter;
///
/// let formatter = JsonFormatter::new("east-empire-trading-company".to_owned(), None);
/// # let _ = formatter;
/// ```
#[derive(Clone)]
pub struct JsonFormatter {
    project_id: String,
    trace_id_getter: Option<TraceIdGetter>,
}

impl fmt::Debug for JsonFormatter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JsonFormatter")
            .field("project_id", &self.project_id)
            .field("trace_id_getter", &self.trace_id_getter.is_some())
            .finish()
    }
}

impl JsonFormatter {
    /// Creates the formatter.
    ///
    /// An empty `project_id` leaves the Cloud Logging trace field out.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::logging::JsonFormatter;
    ///
    /// let formatter = JsonFormatter::new(String::new(), None);
    /// # let _ = formatter;
    /// ```
    pub fn new(project_id: String, trace_id_getter: Option<TraceIdGetter>) -> Self {
        Self {
            project_id,
            trace_id_getter,
        }
    }

    /// Returns the JSON line for an event's collected fields and severity.
    ///
    /// Fields keep the order they were recorded in, after `severity` and
    /// `message`, and are moved rather than copied. Note that `Map::remove` is
    /// a swap-remove once serde_json preserves order, which would reorder the
    /// remaining keys, so the reserved keys are filtered out while moving.
    fn line(&self, severity: &str, fields: Map<String, Value>) -> String {
        let mut entry = Map::new();
        entry.insert("severity".to_owned(), Value::String(severity.to_owned()));
        // Reserve message's position; an event without one keeps the empty string.
        entry.insert("message".to_owned(), Value::String(String::new()));

        let mut trace_id = None;
        for (name, value) in fields {
            match name.as_str() {
                // Re-inserting updates in place, so message keeps its position.
                "message" => {
                    entry.insert(name, value);
                }
                "trace_id" => trace_id = value.as_str().map(str::to_owned),
                _ => {
                    entry.insert(name, value);
                }
            }
        }

        let trace_id = trace_id
            .filter(|value| !value.is_empty())
            .or_else(|| self.trace_id_getter.as_ref().and_then(|getter| getter()))
            .filter(|value| !value.is_empty());

        if let Some(trace_id) = trace_id {
            if self.project_id.is_empty() {
                entry.insert("trace_id".to_owned(), Value::String(trace_id));
            } else {
                entry.insert(
                    CLOUD_TRACE_FIELD.to_owned(),
                    Value::String(format!("projects/{}/traces/{trace_id}", self.project_id)),
                );
            }
        }

        Value::Object(entry).to_string()
    }
}

/// Python's level names, which Cloud Logging reads natively.
fn severity_of(level: &Level) -> &'static str {
    match *level {
        Level::TRACE | Level::DEBUG => "DEBUG",
        Level::INFO => "INFO",
        Level::WARN => "WARNING",
        Level::ERROR => "ERROR",
    }
}

impl<S, N> FormatEvent<S, N> for JsonFormatter
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        _ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let mut collector = FieldCollector::default();
        event.record(&mut collector);

        let severity = severity_of(event.metadata().level());
        writeln!(writer, "{}", self.line(severity, collector.fields))
    }
}

/// Collects an event's fields into flat JSON keys.
#[derive(Default)]
struct FieldCollector {
    fields: Map<String, Value>,
}

impl Visit for FieldCollector {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields
            .insert(field.name().to_owned(), Value::String(format!("{value:?}")));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields
            .insert(field.name().to_owned(), Value::String(value.to_owned()));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.fields.insert(field.name().to_owned(), value.into());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.fields.insert(field.name().to_owned(), value.into());
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.fields.insert(field.name().to_owned(), value.into());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.fields.insert(field.name().to_owned(), value.into());
    }
}

/// Returns the trace ID from request headers, or `""` if there is no valid one.
///
/// Reads `traceparent` (`00-<trace>-<span>-<flags>`) and falls back to
/// `X-Cloud-Trace-Context` (`<trace>/<span>;o=1`). Only 32 hex characters are
/// accepted.
///
/// `header` looks a name up and returns its value; the names are passed exactly
/// as written above, so a case-sensitive map must use that casing. Taking a
/// lookup closure rather than a concrete map keeps this usable with any
/// framework's header type without depending on it.
///
/// # Examples
///
/// ```
/// use std::collections::HashMap;
///
/// use eetc_utils::logging::extract_trace_id;
///
/// let headers = HashMap::from([(
///     "traceparent",
///     "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
/// )]);
///
/// let trace_id = extract_trace_id(|name| headers.get(name).copied());
/// assert_eq!(trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
/// ```
pub fn extract_trace_id(header: impl Fn(&str) -> Option<&str>) -> String {
    let traceparent = header("traceparent").unwrap_or_default();
    let parts: Vec<&str> = traceparent.split('-').collect();
    if parts.len() == 4 && is_trace_id(parts[1]) {
        return parts[1].to_owned();
    }

    let cloud_context = header("X-Cloud-Trace-Context").unwrap_or_default();
    let parts: Vec<&str> = cloud_context.split('/').collect();
    if parts.len() == 2 && is_trace_id(parts[0]) {
        return parts[0].to_owned();
    }

    String::new()
}

/// Whether `value` is exactly 32 hex characters.
fn is_trace_id(value: &str) -> bool {
    value.len() == 32 && value.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACE_ID: &str = "4bf92f3577b34da6a3ce929d0e0e4736";

    fn fields(pairs: &[(&str, Value)]) -> Map<String, Value> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect()
    }

    #[test]
    fn line_puts_severity_and_message_first_and_flattens_fields() {
        let formatter = JsonFormatter::new(String::new(), None);

        let line = formatter.line(
            "INFO",
            fields(&[
                ("message", Value::String("Result written.".to_owned())),
                ("result.rows", 42.into()),
            ]),
        );

        assert_eq!(
            line,
            r#"{"severity":"INFO","message":"Result written.","result.rows":42}"#
        );
    }

    #[test]
    fn line_writes_the_cloud_trace_field_when_a_project_is_set() {
        let formatter = JsonFormatter::new("east-empire".to_owned(), None);

        let line = formatter.line(
            "ERROR",
            fields(&[
                ("message", Value::String("Job failed.".to_owned())),
                ("trace_id", Value::String(TRACE_ID.to_owned())),
            ]),
        );

        let parsed: Value = serde_json::from_str(&line).expect("valid JSON");
        assert_eq!(
            parsed[CLOUD_TRACE_FIELD],
            Value::String(format!("projects/east-empire/traces/{TRACE_ID}"))
        );
        assert_eq!(parsed.get("trace_id"), None);
    }

    #[test]
    fn line_writes_a_bare_trace_id_without_a_project() {
        let formatter = JsonFormatter::new(String::new(), None);

        let line = formatter.line(
            "INFO",
            fields(&[("trace_id", Value::String(TRACE_ID.to_owned()))]),
        );

        let parsed: Value = serde_json::from_str(&line).expect("valid JSON");
        assert_eq!(parsed["trace_id"], Value::String(TRACE_ID.to_owned()));
        assert_eq!(parsed.get(CLOUD_TRACE_FIELD), None);
    }

    #[test]
    fn line_falls_back_to_the_getter_when_the_event_has_no_trace_id() {
        let formatter = JsonFormatter::new(
            "east-empire".to_owned(),
            Some(Arc::new(|| Some(TRACE_ID.to_owned()))),
        );

        let line = formatter.line("INFO", fields(&[]));

        let parsed: Value = serde_json::from_str(&line).expect("valid JSON");
        assert_eq!(
            parsed[CLOUD_TRACE_FIELD],
            Value::String(format!("projects/east-empire/traces/{TRACE_ID}"))
        );
    }

    #[test]
    fn line_leaves_the_trace_out_when_the_getter_returns_none() {
        let formatter = JsonFormatter::new("east-empire".to_owned(), Some(Arc::new(|| None)));

        let line = formatter.line("INFO", fields(&[]));

        let parsed: Value = serde_json::from_str(&line).expect("valid JSON");
        assert_eq!(parsed.get(CLOUD_TRACE_FIELD), None);
        assert_eq!(parsed.get("trace_id"), None);
    }

    #[test]
    fn severity_matches_the_python_level_names() {
        let cases = [
            (Level::TRACE, "DEBUG"),
            (Level::DEBUG, "DEBUG"),
            (Level::INFO, "INFO"),
            (Level::WARN, "WARNING"),
            (Level::ERROR, "ERROR"),
        ];

        for (level, expected) in cases {
            assert_eq!(severity_of(&level), expected, "level {level}");
        }
    }

    #[test]
    fn json_log_lines_match_the_python_implementation() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crate lives in rust/")
            .join("testdata")
            .join("vectors.json");
        let raw = std::fs::read_to_string(path).expect("vectors.json is readable");
        let doc: Value = serde_json::from_str(&raw).expect("valid JSON");
        let cases = doc["json_log_line"]
            .as_array()
            .expect("json_log_line cases");

        assert_eq!(cases.len(), 5, "all logging scenarios are covered");

        for case in cases {
            let args = &case["args"];
            let getter: Option<TraceIdGetter> = None;
            let formatter = JsonFormatter::new(
                args["project_id"].as_str().unwrap_or_default().to_owned(),
                getter,
            );

            let mut collected = Map::new();
            collected.insert("message".to_owned(), args["message"].clone());
            if let Some(extra) = args["fields"].as_object() {
                collected.extend(extra.clone());
            }
            if let Some(trace_id) = args["trace_id"].as_str() {
                collected.insert("trace_id".to_owned(), Value::String(trace_id.to_owned()));
            }

            let got = formatter.line(args["severity"].as_str().expect("a severity"), collected);

            // Python separates with ", " where this emits compact JSON, which
            // the standard does not specify. Re-serialising its line compares
            // the keys, their order and their values, and only whitespace is
            // left out.
            let want: Value =
                serde_json::from_str(case["expected"].as_str().expect("the expected line"))
                    .expect("the Python line is valid JSON");

            assert_eq!(
                got,
                want.to_string(),
                "{}",
                case["name"].as_str().unwrap_or("?")
            );
        }
    }

    #[test]
    fn extract_trace_id_reads_traceparent_first() {
        let trace_id = extract_trace_id(|name| match name {
            "traceparent" => Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"),
            "X-Cloud-Trace-Context" => Some("0af7651916cd43dd8448eb211c80319c/1;o=1"),
            _ => None,
        });

        assert_eq!(trace_id, TRACE_ID);
    }

    #[test]
    fn extract_trace_id_falls_back_to_cloud_trace_context() {
        let trace_id = extract_trace_id(|name| match name {
            "X-Cloud-Trace-Context" => Some("0af7651916cd43dd8448eb211c80319c/1;o=1"),
            _ => None,
        });

        assert_eq!(trace_id, "0af7651916cd43dd8448eb211c80319c");
    }

    #[test]
    fn extract_trace_id_rejects_anything_but_32_hex_characters() {
        let cases = [
            ("traceparent", "00-short-00f067aa0ba902b7-01"),
            ("traceparent", "00-4bf92f3577b34da6a3ce929d0e0e473g-x-01"),
            ("traceparent", "00-4bf92f3577b34da6a3ce929d0e0e4736-01"),
            ("X-Cloud-Trace-Context", "short/1"),
            ("X-Cloud-Trace-Context", "0af7651916cd43dd8448eb211c80319c"),
        ];

        for (name, value) in cases {
            let trace_id = extract_trace_id(|lookup| (lookup == name).then_some(value));
            assert_eq!(trace_id, "", "{name}: {value}");
        }
    }

    #[test]
    fn extract_trace_id_returns_empty_without_headers() {
        assert_eq!(extract_trace_id(|_| None), "");
    }
}
