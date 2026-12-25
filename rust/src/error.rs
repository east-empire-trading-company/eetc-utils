//! The crate's error type.

/// An error returned by this crate.
///
/// # Examples
///
/// ```
/// use eetc_utils::Error;
///
/// let err = Error::InvalidInput("price data cannot be empty".to_owned());
/// assert_eq!(err.to_string(), "invalid input: price data cannot be empty");
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// An argument did not satisfy a documented precondition.
    ///
    /// This is the counterpart of the Python library's `ValueError`.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// A DataFrame operation failed, such as a missing or mistyped column.
    #[error("dataframe error: {0}")]
    Frame(String),

    /// The request could not be sent, or the response could not be read.
    #[error("request failed: {0}")]
    Request(String),

    /// The API answered with a status the endpoint does not accept.
    ///
    /// This is the counterpart of `requests.HTTPError`: a non-success status is
    /// always an error, never an empty result.
    #[error("{url} returned HTTP {status}: {body}")]
    Status {
        /// The status code returned.
        status: u16,
        /// The URL that was requested.
        url: String,
        /// The response body, which usually says what was wrong.
        body: String,
    },

    /// A response body was not the JSON the endpoint is documented to return.
    #[error("could not parse the response: {0}")]
    Decode(String),

    /// Reading or writing a file failed.
    #[error("io error: {0}")]
    Io(String),
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Self::Request(error.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Decode(error.to_string())
    }
}

/// A `Result` whose error type is this crate's [`Error`].
///
/// # Examples
///
/// ```
/// use eetc_utils::{Error, Result};
///
/// fn checked(leverage: f64) -> Result<f64> {
///     if leverage <= 0.0 {
///         return Err(Error::InvalidInput("leverage must be positive".to_owned()));
///     }
///     Ok(leverage)
/// }
///
/// assert_eq!(checked(2.0)?, 2.0);
/// assert!(checked(0.0).is_err());
/// # Ok::<(), Error>(())
/// ```
pub type Result<T> = std::result::Result<T, Error>;

impl From<polars::prelude::PolarsError> for Error {
    fn from(error: polars::prelude::PolarsError) -> Self {
        Self::Frame(error.to_string())
    }
}
