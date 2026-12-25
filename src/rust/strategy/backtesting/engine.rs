//! The backtest engine, under the names the Python library uses.
//!
//! In the Python library `Engine` and `BacktestEngine` are near-identical
//! copies that differ only in how the Data Hub client is built, which the
//! review checklist calls out. Here the behaviour lives once in
//! [`crate::strategy::engine`], and these are aliases for it rather than
//! forwarding wrappers: a wrapper would add a layer with no behaviour and
//! would quietly hide `with_broker` and `broker`.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::strategy::backtesting::engine::BacktestEngine;
//!
//! let engine = BacktestEngine::new("key").with_output_dir("backtests");
//! assert_eq!(engine.output_dir(), std::path::Path::new("backtests"));
//! ```

/// A blocking backtest engine. An alias for
/// [`Engine`](crate::strategy::engine::Engine).
pub type BacktestEngine = crate::strategy::engine::Engine;

/// An async backtest engine. An alias for
/// [`AsyncEngine`](crate::strategy::engine::AsyncEngine).
pub type AsyncBacktestEngine = crate::strategy::engine::AsyncEngine;
