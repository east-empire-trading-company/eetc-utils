//! Running a strategy over historical bars against a simulated broker.
//!
//! [`Strategy`] is the contract a backtest strategy implements, [`BrokerSim`]
//! fills its orders, and [`run_backtest`] drives the bar loop and writes the
//! result files.
//!
//! The bar loop lives here once. [`crate::strategy::engine::Engine`] and
//! [`BacktestEngine`] differ only in how they build their Data Hub client, so
//! both call into it rather than carrying a copy, which is the duplication the
//! Python implementation has between its two engines.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::strategy::Bar;
//! use eetc_utils::strategy::backtesting::{Context, Side, Strategy};
//!
//! struct BuyAndHold;
//!
//! impl Strategy for BuyAndHold {
//!     fn name(&self) -> &str {
//!         "buy_and_hold"
//!     }
//!
//!     fn on_data(&mut self, bar: &Bar, timestamp: chrono::NaiveDate, ctx: &mut Context<'_>) {
//!         if ctx.broker.positions().is_empty() {
//!             ctx.place_order(Side::Buy, 10.0, bar, timestamp);
//!         }
//!     }
//! }
//! # let _ = BuyAndHold;
//! ```

mod broker_sim;
pub mod engine;
mod metrics;

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use polars::prelude::*;

use crate::error::{Error, Result};
use crate::strategy::Bar;

pub use crate::strategy::backtesting::broker_sim::{
    BrokerSim, DEFAULT_COMMISSION_PER_SHARE, DEFAULT_INITIAL_CASH, DEFAULT_SLIPPAGE, EquityPoint,
    Side, Trade,
};
pub use crate::strategy::backtesting::metrics::{
    PerfStats, compute_perf_stats, trades_to_pnl_series,
};

/// What a strategy is handed on every call, to read the book and place orders.
///
/// The Python implementation passes a dict holding the engine itself and a
/// `place_order` closure. A struct replaces it here: a closure that mutates the
/// broker while the engine is also reachable through the same dict cannot pass
/// the borrow checker, and `context["engine"]` has no counterpart.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::Bar;
/// use eetc_utils::strategy::backtesting::{BrokerSim, Context, Side};
///
/// let mut broker = BrokerSim::default();
/// let mut ctx = Context::new("SPY", &mut broker);
/// let bar = Bar { close: 100.0, ..Bar::default() };
///
/// let trade = ctx.place_order(Side::Buy, 10.0, &bar, bar.date);
/// assert_eq!(trade.symbol, "SPY");
/// ```
#[derive(Debug)]
pub struct Context<'a> {
    /// The symbol being traded.
    pub symbol: &'a str,
    /// The simulated broker, for reading cash, positions and fills.
    pub broker: &'a mut BrokerSim,
}

impl<'a> Context<'a> {
    /// Creates a context over `broker` for `symbol`.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::{BrokerSim, Context};
    ///
    /// let mut broker = BrokerSim::default();
    /// let ctx = Context::new("SPY", &mut broker);
    /// assert_eq!(ctx.symbol, "SPY");
    /// ```
    pub fn new(symbol: &'a str, broker: &'a mut BrokerSim) -> Self {
        Self { symbol, broker }
    }

    /// Places a market order for this context's symbol.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::Bar;
    /// use eetc_utils::strategy::backtesting::{BrokerSim, Context, Side};
    ///
    /// let mut broker = BrokerSim::default();
    /// let mut ctx = Context::new("SPY", &mut broker);
    /// let bar = Bar { close: 100.0, ..Bar::default() };
    ///
    /// assert_eq!(ctx.place_order(Side::Sell, 5.0, &bar, bar.date).qty, 5.0);
    /// ```
    pub fn place_order(&mut self, side: Side, qty: f64, bar: &Bar, timestamp: NaiveDate) -> Trade {
        self.broker
            .place_market_order(self.symbol, side, qty, bar, timestamp)
    }
}

/// The contract a backtest strategy implements.
///
/// Only [`on_data`](Strategy::on_data) has to be written; the other two default
/// to doing nothing, as they do in the Python base class.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::Bar;
/// use eetc_utils::strategy::backtesting::{Context, Strategy};
///
/// struct DoNothing;
///
/// impl Strategy for DoNothing {
///     fn name(&self) -> &str {
///         "do_nothing"
///     }
///
///     fn on_data(&mut self, _bar: &Bar, _timestamp: chrono::NaiveDate, _ctx: &mut Context<'_>) {}
/// }
/// # let _ = DoNothing;
/// ```
pub trait Strategy {
    /// Returns the strategy's name, used to name its result files.
    fn name(&self) -> &str;

    /// Runs before the first bar.
    fn on_start(&mut self, ctx: &mut Context<'_>) {
        let _ = ctx;
    }

    /// Runs once per bar.
    fn on_data(&mut self, bar: &Bar, timestamp: NaiveDate, ctx: &mut Context<'_>);

    /// Runs after the last bar.
    fn on_stop(&mut self, ctx: &mut Context<'_>) {
        let _ = ctx;
    }
}

/// What a backtest produced, and where it was written.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::BacktestOutput;
///
/// # fn show(output: &BacktestOutput) {
/// println!("{} trades", output.trades.len());
/// # }
/// ```
#[derive(Debug)]
pub struct BacktestOutput {
    /// Every trade the strategy filled.
    pub trades: Vec<Trade>,
    /// The equity curve, one row per bar.
    pub equity: DataFrame,
    /// Annualised statistics, or `None` when no bar was marked.
    pub perf: Option<PerfStats>,
    /// The three files written, in the order trades, equity, perf.
    pub files: [PathBuf; 3],
}

/// Runs `strategy` over `bars` and writes the result files into `output_dir`.
///
/// Per bar it calls `on_data` and then marks the book to that bar's close, as
/// the Python engines do. Writes `<name>__<symbol>__trades.json`,
/// `__equity.csv` and `__perf.json`.
///
/// # Errors
///
/// Returns [`Error::Frame`] if a result file cannot be written.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::Bar;
/// use eetc_utils::strategy::backtesting::{BrokerSim, Context, Strategy, run_backtest};
///
/// struct Hold;
/// impl Strategy for Hold {
///     fn name(&self) -> &str { "hold" }
///     fn on_data(&mut self, _: &Bar, _: chrono::NaiveDate, _: &mut Context<'_>) {}
/// }
///
/// let dir = std::env::temp_dir().join("eetc-utils-doc-run-backtest");
/// let bars = vec![Bar { close: 100.0, ..Bar::default() }];
///
/// let output = run_backtest(&mut Hold, "SPY", &bars, &mut BrokerSim::default(), &dir)?;
/// assert_eq!(output.equity.height(), 1);
/// # std::fs::remove_dir_all(&dir).ok();
/// # Ok::<(), eetc_utils::Error>(())
/// ```
pub fn run_backtest(
    strategy: &mut dyn Strategy,
    symbol: &str,
    bars: &[Bar],
    broker: &mut BrokerSim,
    output_dir: &Path,
) -> Result<BacktestOutput> {
    std::fs::create_dir_all(output_dir)
        .map_err(|e| Error::Frame(format!("cannot create {}: {e}", output_dir.display())))?;

    let name = strategy.name().to_owned();
    {
        let mut ctx = Context::new(symbol, broker);
        strategy.on_start(&mut ctx);
    }

    for bar in bars {
        {
            let mut ctx = Context::new(symbol, broker);
            strategy.on_data(bar, bar.date, &mut ctx);
        }
        broker.mark_to_market(bar, bar.date);
    }

    {
        let mut ctx = Context::new(symbol, broker);
        strategy.on_stop(&mut ctx);
    }

    let trades = broker.trades().to_vec();
    let equity = equity_frame(broker.equity_curve())?;
    let navs: Vec<f64> = broker
        .equity_curve()
        .iter()
        .map(|point| point.nav)
        .collect();
    let perf = compute_perf_stats(&navs);

    let trades_path = output_dir.join(format!("{name}__{symbol}__trades.json"));
    write_json(&trades_path, &serde_json::to_value(&trades)?)?;

    let equity_path = output_dir.join(format!("{name}__{symbol}__equity.csv"));
    write_csv(&equity_path, equity.clone())?;

    let perf_path = output_dir.join(format!("{name}__{symbol}__perf.json"));
    // An empty object, not null, so the file matches the Python one when there
    // is nothing to report.
    let perf_value = match &perf {
        Some(stats) => serde_json::to_value(stats)?,
        None => serde_json::Value::Object(serde_json::Map::new()),
    };
    write_json(&perf_path, &perf_value)?;

    Ok(BacktestOutput {
        trades,
        equity,
        perf,
        files: [trades_path, equity_path, perf_path],
    })
}

/// Builds the equity curve frame.
///
/// `positions` is written as a JSON object, where the Python implementation
/// leaves pandas to write a Python dict repr.
fn equity_frame(points: &[EquityPoint]) -> Result<DataFrame> {
    if points.is_empty() {
        return Ok(DataFrame::empty());
    }

    let timestamps: Vec<i32> = points
        .iter()
        .map(|point| crate::frames::to_epoch_day(point.timestamp))
        .collect();
    let cash: Vec<f64> = points.iter().map(|point| point.cash).collect();
    let nav: Vec<f64> = points.iter().map(|point| point.nav).collect();
    let positions: Vec<String> = points
        .iter()
        .map(|point| serde_json::to_string(&point.positions).unwrap_or_else(|_| "{}".to_owned()))
        .collect();

    Ok(DataFrame::new_infer_height(vec![
        Series::new("timestamp".into(), timestamps)
            .cast(&DataType::Date)?
            .into(),
        Series::new("cash".into(), cash).into(),
        Series::new("nav".into(), nav).into(),
        Series::new("positions".into(), positions).into(),
    ])?)
}

fn write_json(path: &Path, value: &serde_json::Value) -> Result<()> {
    let text = serde_json::to_string_pretty(value)?;

    std::fs::write(path, text)
        .map_err(|e| Error::Frame(format!("cannot write {}: {e}", path.display())))
}

fn write_csv(path: &Path, mut frame: DataFrame) -> Result<()> {
    if frame.width() == 0 {
        return std::fs::write(path, "")
            .map_err(|e| Error::Frame(format!("cannot write {}: {e}", path.display())));
    }

    let mut file = std::fs::File::create(path)
        .map_err(|e| Error::Frame(format!("cannot write {}: {e}", path.display())))?;

    Ok(CsvWriter::new(&mut file).finish(&mut frame)?)
}
