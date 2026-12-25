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
