//! Performance statistics for a backtest run.

use polars::prelude::*;
use serde::Serialize;

use crate::error::Result;
use crate::finance::TRADING_DAYS_PER_YEAR;
use crate::strategy::backtesting::{Side, Trade};

/// Annualised performance of an equity curve.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::compute_perf_stats;
///
/// let stats = compute_perf_stats(&[100.0, 101.0, 102.0]).expect("a non-empty curve");
/// assert!(stats.annual_return > 0.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PerfStats {
    /// Annualised return, compounding the mean daily return over a year.
    pub annual_return: f64,
    /// Annualised volatility of the daily returns.
    pub annual_vol: f64,
    /// Annual return divided by annual volatility, or `NaN` when flat.
    pub sharpe: f64,
    /// Most negative peak-to-trough drawdown, as a fraction.
    pub max_drawdown: f64,
}

/// Computes annualised statistics from a NAV series.
///
/// Returns `None` for an empty series, which the Python implementation reports
/// as an empty dict. A series of one point has no returns, so the return,
/// volatility and Sharpe come back as `NaN` with a zero drawdown, as they do in
/// pandas.
///
/// The drawdown is measured against the peak of the compounded returns, which
/// starts at the first return rather than at 1.0. A curve that only falls from
/// its first bar therefore reports a zero drawdown, since it never trades below
/// a peak it set. This matches the Python implementation.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::compute_perf_stats;
///
/// assert!(compute_perf_stats(&[]).is_none());
///
/// // Up to 110, then down to 99: a tenth off the peak.
/// let stats = compute_perf_stats(&[100.0, 110.0, 99.0]).expect("a non-empty curve");
/// assert!((stats.max_drawdown - -0.1).abs() < 1e-9);
///
/// // Straight down from the first bar sets no peak to fall from.
/// let falling = compute_perf_stats(&[100.0, 90.0]).expect("a non-empty curve");
/// assert_eq!(falling.max_drawdown, 0.0);
/// ```
pub fn compute_perf_stats(nav_series: &[f64]) -> Option<PerfStats> {
    if nav_series.is_empty() {
        return None;
    }

    let returns: Vec<f64> = nav_series
        .windows(2)
        .map(|pair| pair[1] / pair[0] - 1.0)
        .collect();

    let mean = mean_of(&returns);
    let annual_return = (1.0 + mean).powf(TRADING_DAYS_PER_YEAR) - 1.0;
    let annual_vol = sample_std(&returns) * TRADING_DAYS_PER_YEAR.sqrt();
    let sharpe = if annual_vol > 0.0 {
        annual_return / annual_vol
    } else {
        f64::NAN
    };

    // Compound the returns, then measure each point against the running peak.
    let mut cumulative = 1.0;
    let mut peak = f64::NEG_INFINITY;
    let mut max_drawdown: f64 = 0.0;
    for value in &returns {
        cumulative *= 1.0 + value;
        peak = peak.max(cumulative);
        max_drawdown = max_drawdown.min((cumulative - peak) / peak);
    }

    Some(PerfStats {
        annual_return,
        annual_vol,
        sharpe,
        max_drawdown,
    })
}

/// Mean of `values`, or `NaN` when there are none, as pandas reports it.
fn mean_of(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }

    values.iter().sum::<f64>() / values.len() as f64
}

/// Standard deviation dividing by `n - 1`, as pandas' `std` does.
fn sample_std(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return f64::NAN;
    }

    let mean = mean_of(values);
    let variance =
        values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (values.len() - 1) as f64;

    variance.sqrt()
}

/// Builds a running position, cash and NAV series from a list of trades.
///
/// Trades are taken in timestamp order. Unlike the Python implementation, which
/// returns a frame indexed by timestamp, this keeps `timestamp` as a column,
/// since polars frames have no index.
///
/// # Errors
///
/// Returns an error if the frame cannot be built.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::trades_to_pnl_series;
///
/// let frame = trades_to_pnl_series(&[])?;
/// assert_eq!(frame.height(), 0);
/// # Ok::<(), eetc_utils::Error>(())
/// ```
pub fn trades_to_pnl_series(trades: &[Trade]) -> Result<DataFrame> {
    if trades.is_empty() {
        return Ok(DataFrame::empty());
    }

    let mut ordered: Vec<&Trade> = trades.iter().collect();
    ordered.sort_by_key(|trade| trade.timestamp);

    let mut timestamps: Vec<i32> = Vec::with_capacity(ordered.len());
    let mut positions: Vec<f64> = Vec::with_capacity(ordered.len());
    let mut cash_series: Vec<f64> = Vec::with_capacity(ordered.len());
    let mut navs: Vec<f64> = Vec::with_capacity(ordered.len());

    let mut position = 0.0;
    let mut cash = 0.0;
    for trade in ordered {
        let signed_qty = match trade.side {
            Side::Buy => trade.qty,
            Side::Sell => -trade.qty,
        };
        position += signed_qty;
        cash += -trade.price * signed_qty - trade.commission;

        timestamps.push(crate::frames::to_epoch_day(trade.timestamp));
        positions.push(position);
        cash_series.push(cash);
        navs.push(cash + position * trade.price);
    }

    Ok(DataFrame::new_infer_height(vec![
        Series::new("timestamp".into(), timestamps)
            .cast(&DataType::Date)?
            .into(),
        Series::new("position".into(), positions).into(),
        Series::new("cash".into(), cash_series).into(),
        Series::new("nav".into(), navs).into(),
    ])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_perf_stats_returns_none_for_an_empty_curve() {
        assert!(compute_perf_stats(&[]).is_none());
    }

    #[test]
    fn compute_perf_stats_reports_nan_for_a_single_point() {
        let stats = compute_perf_stats(&[100.0]).expect("a non-empty curve");

        assert!(stats.annual_return.is_nan(), "{}", stats.annual_return);
        assert!(stats.annual_vol.is_nan(), "{}", stats.annual_vol);
        assert!(stats.sharpe.is_nan(), "{}", stats.sharpe);
        assert_eq!(stats.max_drawdown, 0.0);
    }

    #[test]
    fn compute_perf_stats_measures_drawdown_from_the_running_peak() {
        // Up 10%, then down to 99: the peak is 1.10, the trough 0.99.
        let stats = compute_perf_stats(&[100.0, 110.0, 99.0]).expect("a non-empty curve");

        assert!(
            (stats.max_drawdown - -0.1).abs() < 1e-9,
            "{}",
            stats.max_drawdown
        );
    }

    #[test]
    fn compute_perf_stats_reports_nan_sharpe_for_a_flat_curve() {
        let stats = compute_perf_stats(&[100.0, 100.0, 100.0]).expect("a non-empty curve");

        assert_eq!(stats.annual_vol, 0.0);
        assert!(stats.sharpe.is_nan());
        assert_eq!(stats.max_drawdown, 0.0);
    }

    #[test]
    fn trades_to_pnl_series_accumulates_position_and_cash() {
        let trade = |side: Side, qty: f64, price: f64| Trade {
            trade_id: "t".to_owned(),
            order_id: "o".to_owned(),
            symbol: "SPY".to_owned(),
            side,
            qty,
            price,
            timestamp: chrono::NaiveDate::default(),
            commission: 0.0,
            fill_cost: 0.0,
        };

        let frame =
            trades_to_pnl_series(&[trade(Side::Buy, 10.0, 100.0), trade(Side::Sell, 4.0, 110.0)])
                .expect("the frame builds");

        let column = |name: &str| -> Vec<f64> {
            frame
                .column(name)
                .expect("column")
                .f64()
                .expect("f64")
                .iter()
                .map(|v| v.expect("no nulls"))
                .collect()
        };
        assert_eq!(column("position"), vec![10.0, 6.0]);
        assert_eq!(column("cash"), vec![-1_000.0, -560.0]);
        assert_eq!(column("nav"), vec![0.0, 100.0]);
    }
}
