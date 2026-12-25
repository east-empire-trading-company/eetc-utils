//! The request description both the blocking and the async clients send.
//!
//! Everything about a call that does not depend on how it is sent lives here:
//! the URL, which optional parameters are included, how symbols are batched and
//! how a response is shaped. Both clients build the same [`RequestSpec`] and
//! differ only in the line that sends it, so there is one place to change when
//! an endpoint changes.

use polars::prelude::*;
use serde_json::Value;

use crate::error::{Error, Result};

/// Which HTTP verb a spec is sent with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
}

/// A fully described HTTP request, ready for either client to send.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RequestSpec {
    pub method: Method,
    pub url: String,
    pub params: Vec<(String, String)>,
    pub body: Option<Value>,
    /// Statuses the endpoint treats as success. Anything else is an error.
    pub accepted: &'static [u16],
}

/// Statuses a read endpoint accepts.
pub(crate) const READ_OK: &[u16] = &[200];

/// Statuses a write endpoint accepts.
pub(crate) const WRITE_OK: &[u16] = &[200, 201];

impl RequestSpec {
    /// A GET with query parameters.
    pub(crate) fn get(url: String, params: Vec<(String, String)>) -> Self {
        Self {
            method: Method::Get,
            url,
            params,
            body: None,
            accepted: READ_OK,
        }
    }

    /// A POST with a JSON body.
    pub(crate) fn post(url: String, body: Value) -> Self {
        Self {
            method: Method::Post,
            url,
            params: Vec::new(),
            body: Some(body),
            accepted: WRITE_OK,
        }
    }
}

/// Collects the parameters that were supplied, dropping the rest.
///
/// The Python clients build a dict and strip the `None`s before sending, so an
/// absent filter is never sent as an empty value.
pub(crate) fn optional_params(pairs: &[(&str, Option<String>)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .filter_map(|(name, value)| {
            value
                .as_ref()
                .map(|value| ((*name).to_owned(), value.clone()))
        })
        .collect()
}

/// Returns the response body as a JSON array of rows.
pub(crate) fn rows(body: &Value) -> Result<Vec<Value>> {
    match body {
        Value::Array(rows) => Ok(rows.clone()),
        other => Err(Error::Decode(format!(
            "expected a list of records, got {other}"
        ))),
    }
}

/// Builds a DataFrame from JSON records, as `pd.json_normalize` does.
///
/// An empty response gives an empty frame, matching the Python clients, which
/// return `pd.DataFrame()` rather than raising. Nested objects become struct
/// columns here, where `json_normalize` would flatten them to dotted column
/// names.
pub(crate) fn to_dataframe(records: &[Value]) -> Result<DataFrame> {
    if records.is_empty() {
        return Ok(DataFrame::empty());
    }

    let encoded = serde_json::to_vec(records)?;
    let frame = JsonReader::new(std::io::Cursor::new(encoded))
        .with_json_format(JsonFormat::Json)
        .finish()?;

    Ok(frame)
}

/// Sorts a frame by the given columns, leaving an empty frame alone.
pub(crate) fn sorted_by(frame: DataFrame, columns: &[&str]) -> Result<DataFrame> {
    if frame.height() == 0 || frame.width() == 0 {
        return Ok(frame);
    }

    Ok(frame.sort(columns, SortMultipleOptions::default())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_params_keeps_only_what_was_supplied() {
        let params = optional_params(&[
            ("date", None),
            ("from_date", Some("2024-01-01".to_owned())),
            ("to_date", None),
        ]);

        assert_eq!(
            params,
            vec![("from_date".to_owned(), "2024-01-01".to_owned())]
        );
    }

    #[test]
    fn to_dataframe_returns_an_empty_frame_for_no_records() {
        let frame = to_dataframe(&[]).expect("an empty frame");

        assert_eq!(frame.height(), 0);
    }

    #[test]
    fn rows_rejects_a_body_that_is_not_a_list() {
        let result = rows(&serde_json::json!({"detail": "nope"}));

        assert!(matches!(result, Err(Error::Decode(_))), "got {result:?}");
    }
}
