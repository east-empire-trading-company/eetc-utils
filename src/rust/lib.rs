//! Reusable quantitative-finance utilities for East Empire Trading Company.
//!
//! This is the Rust half of `eetc-utils`; the Python package of the same name
//! exposes the same functionality to Python callers. The two are independent
//! implementations of the same formulas, kept in step by the shared test
//! vectors in `testdata/vectors.json` at the repository root.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::finance::position_size_kelly;
//! use eetc_utils::options::{BlackScholesInputs, OptionRight, black_scholes_price};
//!
//! let size = position_size_kelly(10_000.0, 0.6, 2.0);
//! assert!((size - 4_000.0).abs() < 1e-9);
//!
//! let call = black_scholes_price(&BlackScholesInputs {
//!     right: OptionRight::Call,
//!     und_price: 100.0,
//!     strike: 105.0,
//!     rate: 0.05,
//!     tte: 0.5,
//!     implied_vol: 0.25,
//!     pv_dividend: 0.0,
//! });
//! assert!(call > 0.0);
//! ```

pub mod clients;
pub mod error;
pub mod finance;
mod frames;
mod garch;
pub mod logging;
pub mod options;
mod stats;
pub mod strategy;

pub use crate::error::{Error, Result};
