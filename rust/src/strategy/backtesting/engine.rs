//! The backtest engine.
//!
//! [`BacktestEngine`] is blocking and [`AsyncBacktestEngine`] is its async
//! counterpart. Both delegate to [`Engine`](crate::strategy::engine::Engine)
//! and [`AsyncEngine`](crate::strategy::engine::AsyncEngine): in the Python
//! library the two engines are near-identical copies, differing only in how the
//! Data Hub client is built, so here the behaviour lives in one place and these
//! are the names that behaviour is also reachable under.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::strategy::backtesting::engine::BacktestEngine;
//!
//! let engine = BacktestEngine::new("key").with_output_dir("backtests");
//! assert_eq!(engine.output_dir(), std::path::Path::new("backtests"));
//! ```

use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::strategy::Bar;
use crate::strategy::backtesting::{BacktestOutput, Strategy};
use crate::strategy::engine::{AsyncEngine, Engine};

/// A blocking backtest engine.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::engine::BacktestEngine;
///
/// let engine = BacktestEngine::new("your-api-key");
/// # let _ = engine;
/// ```
#[derive(Debug)]
pub struct BacktestEngine(Engine);

impl BacktestEngine {
    /// Creates an engine with the given Data Hub key.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::engine::BacktestEngine;
    ///
    /// let engine = BacktestEngine::new("key");
    /// assert_eq!(engine.output_dir(), std::path::Path::new("results"));
    /// ```
    pub fn new(api_key: impl Into<String>) -> Self {
        Self(Engine::new(api_key))
    }

    /// Creates an engine with the key from `EETC_API_KEY`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidInput`] if the variable is unset.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::strategy::backtesting::engine::BacktestEngine;
    ///
    /// let engine = BacktestEngine::from_env()?;
    /// # let _ = engine;
    /// # Ok::<(), eetc_utils::Error>(())
    /// ```
    pub fn from_env() -> Result<Self> {
        Ok(Self(Engine::from_env()?))
    }

    /// Writes results into `output_dir` instead of `results`.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::engine::BacktestEngine;
    ///
    /// let engine = BacktestEngine::new("key").with_output_dir("/tmp/x");
    /// assert_eq!(engine.output_dir(), std::path::Path::new("/tmp/x"));
    /// ```
    #[must_use]
    pub fn with_output_dir(self, output_dir: impl Into<PathBuf>) -> Self {
        Self(self.0.with_output_dir(output_dir))
    }

    /// Returns where results are written.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::engine::BacktestEngine;
    ///
    /// assert_eq!(BacktestEngine::new("k").output_dir(), std::path::Path::new("results"));
    /// ```
    pub fn output_dir(&self) -> &Path {
        self.0.output_dir()
    }

    /// Fetches the symbol's bars and runs `strategy` over them.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Status`] if the Data Hub rejects the request, or
    /// [`crate::Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::backtesting::engine::BacktestEngine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let mut engine = BacktestEngine::new("your-api-key");
    /// let output = engine.run(&mut Hold, "SPY", Some("2024-01-01"), None)?;
    /// # let _ = output;
    /// # Ok(())
    /// # }
    /// ```
    pub fn run(
        &mut self,
        strategy: &mut dyn Strategy,
        symbol: &str,
        start: Option<&str>,
        end: Option<&str>,
    ) -> Result<BacktestOutput> {
        self.0.run(strategy, symbol, start, end)
    }

    /// Runs `strategy` over bars already in hand, without any network call.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::backtesting::engine::BacktestEngine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// let dir = std::env::temp_dir().join("eetc-utils-doc-backtest-engine");
    /// let mut engine = BacktestEngine::new("key").with_output_dir(&dir);
    ///
    /// let output = engine.run_over_bars(&mut Hold, "SPY", &[Bar::default()])?;
    /// assert_eq!(output.equity.height(), 1);
    /// # std::fs::remove_dir_all(&dir).ok();
    /// # Ok::<(), eetc_utils::Error>(())
    /// ```
    pub fn run_over_bars(
        &mut self,
        strategy: &mut dyn Strategy,
        symbol: &str,
        bars: &[Bar],
    ) -> Result<BacktestOutput> {
        self.0.run_over_bars(strategy, symbol, bars)
    }
}

/// An async backtest engine.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::engine::AsyncBacktestEngine;
///
/// let engine = AsyncBacktestEngine::new("key");
/// assert_eq!(engine.output_dir(), std::path::Path::new("results"));
/// ```
#[derive(Debug)]
pub struct AsyncBacktestEngine(AsyncEngine);

impl AsyncBacktestEngine {
    /// Creates an engine with the given Data Hub key.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::engine::AsyncBacktestEngine;
    ///
    /// let engine = AsyncBacktestEngine::new("key");
    /// # let _ = engine;
    /// ```
    pub fn new(api_key: impl Into<String>) -> Self {
        Self(AsyncEngine::new(api_key))
    }

    /// Creates an engine with the key from `EETC_API_KEY`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidInput`] if the variable is unset.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::strategy::backtesting::engine::AsyncBacktestEngine;
    ///
    /// let engine = AsyncBacktestEngine::from_env()?;
    /// # let _ = engine;
    /// # Ok::<(), eetc_utils::Error>(())
    /// ```
    pub fn from_env() -> Result<Self> {
        Ok(Self(AsyncEngine::from_env()?))
    }

    /// Writes results into `output_dir` instead of `results`.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::engine::AsyncBacktestEngine;
    ///
    /// let engine = AsyncBacktestEngine::new("key").with_output_dir("/tmp/x");
    /// assert_eq!(engine.output_dir(), std::path::Path::new("/tmp/x"));
    /// ```
    #[must_use]
    pub fn with_output_dir(self, output_dir: impl Into<PathBuf>) -> Self {
        Self(self.0.with_output_dir(output_dir))
    }

    /// Returns where results are written.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::engine::AsyncBacktestEngine;
    ///
    /// assert_eq!(
    ///     AsyncBacktestEngine::new("k").output_dir(),
    ///     std::path::Path::new("results"),
    /// );
    /// ```
    pub fn output_dir(&self) -> &Path {
        self.0.output_dir()
    }

    /// Fetches the symbol's bars and runs `strategy` over them.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Status`] if the Data Hub rejects the request, or
    /// [`crate::Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::backtesting::engine::AsyncBacktestEngine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let mut engine = AsyncBacktestEngine::new("your-api-key");
    /// let output = engine.run(&mut Hold, "SPY", None, None).await?;
    /// # let _ = output;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn run(
        &mut self,
        strategy: &mut dyn Strategy,
        symbol: &str,
        start: Option<&str>,
        end: Option<&str>,
    ) -> Result<BacktestOutput> {
        self.0.run(strategy, symbol, start, end).await
    }

    /// Runs `strategy` over bars already in hand, without any network call.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::backtesting::engine::AsyncBacktestEngine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// let dir = std::env::temp_dir().join("eetc-utils-doc-async-backtest-engine");
    /// let mut engine = AsyncBacktestEngine::new("key").with_output_dir(&dir);
    ///
    /// let output = engine.run_over_bars(&mut Hold, "SPY", &[Bar::default()])?;
    /// assert_eq!(output.equity.height(), 1);
    /// # std::fs::remove_dir_all(&dir).ok();
    /// # Ok::<(), eetc_utils::Error>(())
    /// ```
    pub fn run_over_bars(
        &mut self,
        strategy: &mut dyn Strategy,
        symbol: &str,
        bars: &[Bar],
    ) -> Result<BacktestOutput> {
        self.0.run_over_bars(strategy, symbol, bars)
    }
}
