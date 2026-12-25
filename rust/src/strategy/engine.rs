//! Engines that fetch bars from the EETC Data Hub and run a strategy over them.
//!
//! [`Engine`] is blocking; [`AsyncEngine`] is the same API with `await` on
//! `run`. Both read their bars through the Data Hub client and then hand off to
//! [`run_backtest`](crate::strategy::backtesting::run_backtest), so the bar
//! loop and the result files live in one place.
//!
//! # Examples
//!
//! ```no_run
//! use eetc_utils::strategy::engine::Engine;
//! # use eetc_utils::strategy::Bar;
//! # use eetc_utils::strategy::backtesting::{Context, Strategy};
//! # struct Hold;
//! # impl Strategy for Hold {
//! #     fn name(&self) -> &str { "hold" }
//! #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
//! # }
//!
//! # fn example() -> Result<(), eetc_utils::Error> {
//! let mut engine = Engine::new("your-api-key");
//! let output = engine.run(&mut Hold, "SPY", Some("2024-01-01"), Some("2024-06-30"))?;
//! println!("{:?}", output.perf);
//! # Ok(())
//! # }
//! ```

use std::path::{Path, PathBuf};

use crate::clients::eetc_data::{EetcDataClient, PriceQuery, blocking};
use crate::error::{Error, Result};
use crate::strategy::backtesting::{BacktestOutput, BrokerSim, Strategy, run_backtest};
use crate::strategy::{Bar, bars_from_frame};

/// The environment variable the Data Hub key falls back to.
pub const API_KEY_ENV: &str = "EETC_API_KEY";

/// Where results are written when no directory is given.
pub const DEFAULT_OUTPUT_DIR: &str = "results";

/// Reads the API key from the environment.
fn api_key_from_env() -> Result<String> {
    let api_key = std::env::var(API_KEY_ENV).unwrap_or_default();
    if api_key.is_empty() {
        return Err(Error::InvalidInput(format!("{API_KEY_ENV} is not set")));
    }

    Ok(api_key)
}

/// A blocking engine: fetches bars, then runs the strategy over them.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::engine::Engine;
///
/// let engine = Engine::new("key").with_output_dir("backtests");
/// assert_eq!(engine.output_dir(), std::path::Path::new("backtests"));
/// ```
#[derive(Debug)]
pub struct Engine {
    client: blocking::EetcDataClient,
    output_dir: PathBuf,
    broker: BrokerSim,
}

impl Engine {
    /// Creates an engine with the given Data Hub key.
    ///
    /// Unlike the Python implementation, an explicit key is used as given: it
    /// reads `os.getenv("EETC_API_KEY", eetc_api_key)`, so the environment
    /// silently wins over the argument. Use [`from_env`](Engine::from_env) to
    /// read the environment on purpose.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::Engine;
    ///
    /// let engine = Engine::new("your-api-key");
    /// # let _ = engine;
    /// ```
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            client: blocking::EetcDataClient::new(api_key),
            output_dir: PathBuf::from(DEFAULT_OUTPUT_DIR),
            broker: BrokerSim::default(),
        }
    }

    /// Creates an engine with the key from `EETC_API_KEY`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] if the variable is unset or empty.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::strategy::engine::Engine;
    ///
    /// let engine = Engine::from_env()?;
    /// # let _ = engine;
    /// # Ok::<(), eetc_utils::Error>(())
    /// ```
    pub fn from_env() -> Result<Self> {
        Ok(Self::new(api_key_from_env()?))
    }

    /// Writes results into `output_dir` instead of `results`.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::Engine;
    ///
    /// let engine = Engine::new("key").with_output_dir("/tmp/backtests");
    /// assert_eq!(engine.output_dir(), std::path::Path::new("/tmp/backtests"));
    /// ```
    #[must_use]
    pub fn with_output_dir(mut self, output_dir: impl Into<PathBuf>) -> Self {
        self.output_dir = output_dir.into();
        self
    }

    /// Uses `broker` instead of the default simulated broker.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    /// use eetc_utils::strategy::engine::Engine;
    ///
    /// let engine = Engine::new("key").with_broker(BrokerSim::new(0.0, 0.0, 1_000_000.0));
    /// assert_eq!(engine.broker().initial_cash(), 1_000_000.0);
    /// ```
    #[must_use]
    pub fn with_broker(mut self, broker: BrokerSim) -> Self {
        self.broker = broker;
        self
    }

    /// Returns where results are written.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::{DEFAULT_OUTPUT_DIR, Engine};
    ///
    /// assert_eq!(Engine::new("key").output_dir(), std::path::Path::new(DEFAULT_OUTPUT_DIR));
    /// ```
    pub fn output_dir(&self) -> &Path {
        &self.output_dir
    }

    /// Returns the simulated broker.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::Engine;
    ///
    /// assert_eq!(Engine::new("key").broker().cash(), 10_000.0);
    /// ```
    pub fn broker(&self) -> &BrokerSim {
        &self.broker
    }

    /// Fetches the symbol's bars and runs `strategy` over them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub rejects the request, or
    /// [`Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::engine::Engine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let mut engine = Engine::new("your-api-key");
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
        let frame = self.client.get_price_data(
            &[symbol],
            &PriceQuery {
                from_date: start,
                to_date: end,
                ..PriceQuery::default()
            },
        )?;

        self.run_over_bars(strategy, symbol, &bars_from_frame(&frame)?)
    }

    /// Runs `strategy` over bars already in hand, without any network call.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::engine::Engine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// let dir = std::env::temp_dir().join("eetc-utils-doc-engine");
    /// let mut engine = Engine::new("key").with_output_dir(&dir);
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
        run_backtest(strategy, symbol, bars, &mut self.broker, &self.output_dir)
    }
}

/// An async engine: the same as [`Engine`] with `await` on `run`.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::engine::AsyncEngine;
///
/// let engine = AsyncEngine::new("key").with_output_dir("backtests");
/// assert_eq!(engine.output_dir(), std::path::Path::new("backtests"));
/// ```
#[derive(Debug)]
pub struct AsyncEngine {
    client: EetcDataClient,
    output_dir: PathBuf,
    broker: BrokerSim,
}

impl AsyncEngine {
    /// Creates an engine with the given Data Hub key.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::AsyncEngine;
    ///
    /// let engine = AsyncEngine::new("your-api-key");
    /// # let _ = engine;
    /// ```
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            client: EetcDataClient::new(api_key),
            output_dir: PathBuf::from(DEFAULT_OUTPUT_DIR),
            broker: BrokerSim::default(),
        }
    }

    /// Creates an engine with the key from `EETC_API_KEY`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] if the variable is unset or empty.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::strategy::engine::AsyncEngine;
    ///
    /// let engine = AsyncEngine::from_env()?;
    /// # let _ = engine;
    /// # Ok::<(), eetc_utils::Error>(())
    /// ```
    pub fn from_env() -> Result<Self> {
        Ok(Self::new(api_key_from_env()?))
    }

    /// Writes results into `output_dir` instead of `results`.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::AsyncEngine;
    ///
    /// let engine = AsyncEngine::new("key").with_output_dir("/tmp/x");
    /// assert_eq!(engine.output_dir(), std::path::Path::new("/tmp/x"));
    /// ```
    #[must_use]
    pub fn with_output_dir(mut self, output_dir: impl Into<PathBuf>) -> Self {
        self.output_dir = output_dir.into();
        self
    }

    /// Uses `broker` instead of the default simulated broker.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    /// use eetc_utils::strategy::engine::AsyncEngine;
    ///
    /// let engine = AsyncEngine::new("key").with_broker(BrokerSim::new(0.0, 0.0, 500.0));
    /// assert_eq!(engine.broker().initial_cash(), 500.0);
    /// ```
    #[must_use]
    pub fn with_broker(mut self, broker: BrokerSim) -> Self {
        self.broker = broker;
        self
    }

    /// Returns where results are written.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::{AsyncEngine, DEFAULT_OUTPUT_DIR};
    ///
    /// assert_eq!(
    ///     AsyncEngine::new("key").output_dir(),
    ///     std::path::Path::new(DEFAULT_OUTPUT_DIR),
    /// );
    /// ```
    pub fn output_dir(&self) -> &Path {
        &self.output_dir
    }

    /// Returns the simulated broker.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::engine::AsyncEngine;
    ///
    /// assert_eq!(AsyncEngine::new("key").broker().cash(), 10_000.0);
    /// ```
    pub fn broker(&self) -> &BrokerSim {
        &self.broker
    }

    /// Fetches the symbol's bars and runs `strategy` over them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub rejects the request, or
    /// [`Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::engine::AsyncEngine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let mut engine = AsyncEngine::new("your-api-key");
    /// let output = engine.run(&mut Hold, "SPY", Some("2024-01-01"), None).await?;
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
        let frame = self
            .client
            .get_price_data(
                &[symbol],
                &PriceQuery {
                    from_date: start,
                    to_date: end,
                    ..PriceQuery::default()
                },
            )
            .await?;

        self.run_over_bars(strategy, symbol, &bars_from_frame(&frame)?)
    }

    /// Runs `strategy` over bars already in hand, without any network call.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Frame`] if a result file cannot be written.
    ///
    /// # Examples
    ///
    /// ```
    /// # use eetc_utils::strategy::Bar;
    /// # use eetc_utils::strategy::backtesting::{Context, Strategy};
    /// # use eetc_utils::strategy::engine::AsyncEngine;
    /// # struct Hold;
    /// # impl Strategy for Hold {
    /// #     fn name(&self) -> &str { "hold" }
    /// #     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
    /// # }
    /// let dir = std::env::temp_dir().join("eetc-utils-doc-async-engine");
    /// let mut engine = AsyncEngine::new("key").with_output_dir(&dir);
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
        run_backtest(strategy, symbol, bars, &mut self.broker, &self.output_dir)
    }
}
