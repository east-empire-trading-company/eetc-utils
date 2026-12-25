//! Running a strategy live or over historical bars.
//!
//! [`Strategy`] is the contract for a live strategy, which owns its own loop.
//! [`backtesting`] holds the backtest contract, the simulated broker and the
//! two engines.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::strategy::backtesting::{BrokerSim, Side};
//! use eetc_utils::strategy::{Bar, backtesting::Context};
//!
//! let mut broker = BrokerSim::default();
//! let mut ctx = Context::new("SPY", &mut broker);
//! let bar = Bar { close: 100.0, ..Bar::default() };
//!
//! ctx.place_order(Side::Buy, 10.0, &bar, bar.date);
//! assert_eq!(broker.positions().get("SPY"), Some(&10.0));
//! ```

pub mod backtesting;
pub mod engine;

use chrono::NaiveDate;
use polars::prelude::*;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::frames;

/// One OHLCV bar.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::Bar;
///
/// let bar = Bar { open: 99.0, close: 101.0, ..Bar::default() };
/// assert!(bar.close > bar.open);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Bar {
    /// The bar's date.
    pub date: NaiveDate,
    /// First price of the bar.
    pub open: f64,
    /// Highest price of the bar.
    pub high: f64,
    /// Lowest price of the bar.
    pub low: f64,
    /// Last price of the bar.
    pub close: f64,
    /// Volume traded during the bar.
    pub volume: f64,
}

/// The contract a live strategy implements.
///
/// A live strategy owns its own loop: [`run`](Strategy::run) calls
/// [`on_start`](Strategy::on_start), feeds each piece of incoming data to
/// [`on_data`](Strategy::on_data), and calls [`on_stop`](Strategy::on_stop)
/// however the run ends.
///
/// # Examples
///
/// ```
/// use eetc_utils::Result;
/// use eetc_utils::strategy::{Bar, Strategy};
///
/// struct LogEveryBar {
///     seen: usize,
/// }
///
/// impl Strategy for LogEveryBar {
///     type Data = Bar;
///
///     fn name(&self) -> &str {
///         "log_every_bar"
///     }
///
///     fn on_start(&mut self) -> Result<()> {
///         self.seen = 0;
///         Ok(())
///     }
///
///     fn on_data(&mut self, _data: &Bar) -> Result<()> {
///         self.seen += 1;
///         Ok(())
///     }
///
///     fn on_stop(&mut self) -> Result<()> {
///         Ok(())
///     }
///
///     fn run(&mut self) -> Result<()> {
///         self.on_start()?;
///         let result = self.on_data(&Bar::default());
///         self.on_stop()?;
///         result
///     }
/// }
///
/// let mut strategy = LogEveryBar { seen: 0 };
/// strategy.run()?;
/// assert_eq!(strategy.seen, 1);
/// # Ok::<(), eetc_utils::Error>(())
/// ```
pub trait Strategy {
    /// What one call to [`on_data`](Strategy::on_data) receives: a bar, a tick,
    /// or whatever the strategy's feed delivers.
    type Data;

    /// Returns the strategy's name, used to name its result files.
    fn name(&self) -> &str;

    /// Fetches data, pre-processes, trains or initialises models.
    ///
    /// # Errors
    ///
    /// Returns whatever setting up the strategy fails with.
    fn on_start(&mut self) -> Result<()>;

    /// Evaluates incoming data, executes trades and manages positions.
    ///
    /// # Errors
    ///
    /// Returns whatever handling the data fails with.
    fn on_data(&mut self, data: &Self::Data) -> Result<()>;

    /// Closes connections and positions, post-processes and saves data.
    ///
    /// # Errors
    ///
    /// Returns whatever tearing down the strategy fails with.
    fn on_stop(&mut self) -> Result<()>;

    /// Calls `on_start`, then `on_data` per item, then `on_stop`.
    ///
    /// `on_stop` runs however the run ends, including on an error.
    ///
    /// # Errors
    ///
    /// Returns whatever the run fails with.
    fn run(&mut self) -> Result<()>;
}

/// Reads OHLCV bars out of a price DataFrame, in date order.
///
/// The frame needs a `date` column of dtype `Date` plus `open`, `high`, `low`,
/// `close` and `volume`, which is what the Data Hub's price endpoint returns.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if a column is missing, mistyped or has
/// nulls.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::bars_from_frame;
/// use polars::prelude::*;
///
/// let df = DataFrame::new_infer_height(vec![
///     Series::new("date".into(), vec![19_723]).cast(&DataType::Date)?.into(),
///     Series::new("open".into(), vec![100.0]).into(),
///     Series::new("high".into(), vec![103.0]).into(),
///     Series::new("low".into(), vec![99.0]).into(),
///     Series::new("close".into(), vec![102.0]).into(),
///     Series::new("volume".into(), vec![1_000.0]).into(),
/// ])?;
///
/// let bars = bars_from_frame(&df)?;
/// assert_eq!(bars.len(), 1);
/// assert_eq!(bars[0].close, 102.0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn bars_from_frame(frame: &DataFrame) -> Result<Vec<Bar>> {
    if frame.height() == 0 {
        return Ok(Vec::new());
    }

    let dates = frames::date_column(frame, "date")?;
    let opens = frames::float_column(frame, "open")?;
    let highs = frames::float_column(frame, "high")?;
    let lows = frames::float_column(frame, "low")?;
    let closes = frames::float_column(frame, "close")?;
    let volumes = frames::float_column(frame, "volume")?;

    frames::order_by_date(&dates)
        .into_iter()
        .map(|index| {
            let date = chrono::DateTime::from_timestamp(i64::from(dates[index]) * 86_400, 0)
                .map(|value| value.date_naive())
                .ok_or_else(|| {
                    Error::InvalidInput(format!("date {} is out of range", dates[index]))
                })?;

            Ok(Bar {
                date,
                open: opens[index],
                high: highs[index],
                low: lows[index],
                close: closes[index],
                volume: volumes[index],
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_from_frame_returns_nothing_for_an_empty_frame() {
        let bars = bars_from_frame(&DataFrame::empty()).expect("an empty frame is fine");

        assert!(bars.is_empty());
    }

    #[test]
    fn bars_from_frame_orders_by_date() {
        let df = DataFrame::new_infer_height(vec![
            Series::new("date".into(), vec![19_724, 19_723])
                .cast(&DataType::Date)
                .expect("cast")
                .into(),
            Series::new("open".into(), vec![2.0, 1.0]).into(),
            Series::new("high".into(), vec![2.0, 1.0]).into(),
            Series::new("low".into(), vec![2.0, 1.0]).into(),
            Series::new("close".into(), vec![2.0, 1.0]).into(),
            Series::new("volume".into(), vec![2.0, 1.0]).into(),
        ])
        .expect("the frame builds");

        let bars = bars_from_frame(&df).expect("bars read");

        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].close, 1.0, "the earlier bar comes first");
        assert_eq!(
            bars[0].date,
            chrono::NaiveDate::from_ymd_opt(2024, 1, 1).expect("a real date")
        );
    }
}
