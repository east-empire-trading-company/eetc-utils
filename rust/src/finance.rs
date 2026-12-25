//! Kelly sizing, GARCH volatility, compound interest and DCF valuation.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::finance::position_size_kelly;
//!
//! // A 60% win rate at 2:1 stakes 40% of capital.
//! assert!((position_size_kelly(10_000.0, 0.6, 2.0) - 4_000.0).abs() < 1e-9);
//! ```

use crate::error::{Error, Result};
use crate::frames;
use crate::garch;

/// Trading days per year, used to annualise daily figures.
pub const TRADING_DAYS_PER_YEAR: f64 = 252.0;

/// The default discount rate used when no beta is known, as a multiplier.
pub const DEFAULT_DISCOUNT_RATE: f64 = 1.09;

/// The default terminal growth rate, as a multiplier: 2% GDP growth.
pub const DEFAULT_PERPETUAL_GROWTH_RATE: f64 = 1.02;

/// The inputs to [`intrinsic_value_using_dcf`].
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::DcfInputs;
///
/// let inputs = DcfInputs {
///     cash_flow: 100_000_000.0,
///     growth_years: 5,
///     shares: 1_000_000,
///     growth_rate: 1.15,
///     beta: None,
///     perpetual_growth_rate: None,
/// };
/// assert_eq!(inputs.growth_years, 5);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DcfInputs {
    /// Most recent annual cash flow, typically operating or free cash flow.
    pub cash_flow: f64,
    /// Number of years to project high growth.
    pub growth_years: u32,
    /// Total shares outstanding.
    pub shares: u64,
    /// Expected annual growth rate as a multiplier, e.g. `1.15` for 15%.
    pub growth_rate: f64,
    /// Stock beta for the discount rate. `None` uses
    /// [`DEFAULT_DISCOUNT_RATE`].
    pub beta: Option<f64>,
    /// Terminal growth rate as a multiplier. `None` uses
    /// [`DEFAULT_PERPETUAL_GROWTH_RATE`].
    pub perpetual_growth_rate: Option<f64>,
}

/// Uses the Kelly Criterion to calculate the position size.
///
/// Applies the classic formula `f* = p - q/b`, where `f*` is the fraction of
/// capital to bet, `p` the win probability, `q` the loss probability and `b`
/// the profit/loss ratio.
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::position_size_kelly;
///
/// assert!((position_size_kelly(10_000.0, 0.6, 2.0) - 4_000.0).abs() < 1e-9);
/// ```
pub fn position_size_kelly(capital: f64, win_probability: f64, profit_loss_ratio: f64) -> f64 {
    let p = win_probability;
    let q = 1.0 - p;
    let b = profit_loss_ratio;

    let kelly_multiplier = p - (q / b);

    kelly_multiplier * capital
}

/// Calculates compound interest over a specified period.
///
/// Iteratively applies `A = P(1 + r/100)^t`. The result is rounded to two
/// decimal places, with ties going to even as Python's `round` does.
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::compound_interest;
///
/// assert_eq!(compound_interest(1_000.0, 2, 10.0), 1_210.0);
/// ```
pub fn compound_interest(amount: f64, period: u32, interest: f64) -> f64 {
    let mut amount = amount;
    for _ in 0..period {
        amount += amount * (interest / 100.0);
    }

    (amount * 100.0).round_ties_even() / 100.0
}

/// Maps a beta value to a discount rate for DCF analysis, as a multiplier.
///
/// Higher beta means higher systematic risk and a higher discount rate. `None`
/// returns [`DEFAULT_DISCOUNT_RATE`].
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::beta_to_discount_rate;
///
/// assert_eq!(beta_to_discount_rate(Some(0.5)), 1.05);
/// assert_eq!(beta_to_discount_rate(None), 1.09);
/// ```
pub fn beta_to_discount_rate(beta: Option<f64>) -> f64 {
    let Some(beta) = beta else {
        return DEFAULT_DISCOUNT_RATE;
    };

    if beta < 0.8 {
        1.05
    } else if (0.8..1.0).contains(&beta) {
        1.06
    } else if (1.0..1.1).contains(&beta) {
        1.065
    } else if (1.1..1.2).contains(&beta) {
        1.07
    } else if (1.2..1.3).contains(&beta) {
        1.075
    } else if (1.3..1.4).contains(&beta) {
        1.08
    } else if (1.4..1.5).contains(&beta) {
        1.085
    } else {
        DEFAULT_DISCOUNT_RATE
    }
}

/// Calculates intrinsic value per share using a DCF valuation model.
///
/// Projects cash flows at `growth_rate` for `growth_years`, adds a terminal
/// value at the perpetual growth rate, and discounts everything to present
/// value at the rate implied by `beta`.
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::{DcfInputs, intrinsic_value_using_dcf};
///
/// let value = intrinsic_value_using_dcf(&DcfInputs {
///     cash_flow: 100_000_000.0,
///     growth_years: 5,
///     shares: 1_000_000,
///     growth_rate: 1.15,
///     beta: Some(1.2),
///     perpetual_growth_rate: None,
/// });
/// assert!(value > 0.0);
/// ```
pub fn intrinsic_value_using_dcf(inputs: &DcfInputs) -> f64 {
    let DcfInputs {
        cash_flow,
        growth_years,
        shares,
        growth_rate,
        beta,
        perpetual_growth_rate,
    } = *inputs;

    let discount_rate = beta_to_discount_rate(beta);
    let perpetual_growth_rate = perpetual_growth_rate.unwrap_or(DEFAULT_PERPETUAL_GROWTH_RATE);

    let mut present_value_of_cash_flow_total = 0.0;
    let mut projected_cash_flow = cash_flow;
    let mut discount_rate_total = 1.0;

    let n = growth_years;
    for i in 1..=n + 1 {
        if i == n + 1 {
            // Terminal year.
            projected_cash_flow *= perpetual_growth_rate;
            projected_cash_flow /= discount_rate - perpetual_growth_rate;
        } else {
            projected_cash_flow *= growth_rate;
            discount_rate_total *= discount_rate;
        }

        present_value_of_cash_flow_total += projected_cash_flow / discount_rate_total;
    }

    present_value_of_cash_flow_total / shares as f64
}

/// Calculates an annualized volatility forecast using a GARCH(1,1) model.
///
/// Models volatility clustering with a constant-mean GARCH(1,1), forecasts
/// one-step-ahead variance and annualises it over
/// [`TRADING_DAYS_PER_YEAR`]. `closes` is the close price series in
/// chronological order; percentage returns are taken from it the way the
/// Python library does.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if there are fewer than eleven closes, a
/// close is not strictly positive, or the returns have zero variance. The
/// Python implementation produces `NaN` or raises from inside `arch` in those
/// cases; this reports them instead.
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::garch_annualized_volatility;
///
/// let closes: Vec<f64> = (0..200)
///     .map(|i| 100.0 * (1.0 + 0.01 * ((i as f64) * 0.7).sin()))
///     .collect();
///
/// let volatility = garch_annualized_volatility(&closes)?;
/// assert!(volatility > 0.0);
/// # Ok::<(), eetc_utils::Error>(())
/// ```
pub fn garch_annualized_volatility(closes: &[f64]) -> Result<f64> {
    let returns = percentage_returns(closes)?;
    let model = garch::fit(&returns)?;

    Ok(model.variance_forecast.sqrt() * TRADING_DAYS_PER_YEAR.sqrt() / 100.0)
}

/// Returns percentage changes between consecutive closes, as `arch` is fed.
fn percentage_returns(closes: &[f64]) -> Result<Vec<f64>> {
    if closes.len() < 2 {
        return Err(Error::InvalidInput(
            "need at least two closes to compute a return".to_owned(),
        ));
    }
    if closes.iter().any(|c| !c.is_finite() || *c <= 0.0) {
        return Err(Error::InvalidInput(
            "closes must all be finite and strictly positive".to_owned(),
        ));
    }

    Ok(closes
        .windows(2)
        .map(|pair| 100.0 * (pair[1] / pair[0] - 1.0))
        .collect())
}

/// Whether a position is long or short.
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::PositionType;
///
/// assert_eq!(PositionType::Long.as_str(), "LONG");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PositionType {
    /// A long position; returns are taken as they are.
    #[default]
    Long,
    /// A short position; returns are inverted.
    Short,
}

impl PositionType {
    /// Returns the name the EETC Data Hub uses for this position type.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::finance::PositionType;
    ///
    /// assert_eq!(PositionType::Short.as_str(), "SHORT");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Long => "LONG",
            Self::Short => "SHORT",
        }
    }
}

/// The settings for [`optimal_leverage_kelly`].
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use eetc_utils::finance::{KellyConfig, PositionType};
///
/// let config = KellyConfig {
///     position_type: PositionType::Long,
///     regime_start_date: NaiveDate::from_ymd_opt(2020, 1, 1).expect("a real date"),
///     fractional_kelly_multiplier: Some(0.5),
///     use_garch: true,
/// };
/// assert_eq!(config.position_type, PositionType::Long);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KellyConfig {
    /// Whether the position is long or short.
    pub position_type: PositionType,
    /// Start of the historical regime to analyse.
    pub regime_start_date: chrono::NaiveDate,
    /// Multiplier for fractional Kelly, e.g. `Some(0.5)` for half-Kelly.
    /// `None` applies full Kelly.
    pub fractional_kelly_multiplier: Option<f64>,
    /// Whether to forecast variance with GARCH(1,1) rather than use the
    /// historical sample variance.
    pub use_garch: bool,
}

/// Observations required before a leverage is calculated, with and without
/// GARCH.
const MIN_OBSERVATIONS_GARCH: usize = 100;
const MIN_OBSERVATIONS_HISTORICAL: usize = 30;

/// Calculates optimal leverage for a position using the Kelly Criterion.
///
/// Uses history from `regime_start_date` up to (but not including) the last
/// date in `df` to estimate expected return and variance, then applies
/// `f* = mu / sigma^2`.
///
/// `df` needs a `date` column of dtype `Date` and a `close` column. Returns
/// `0.0` when there is too little data, when the variance is zero or not
/// finite, or when Kelly comes out negative, each of which is logged at warn
/// level, matching the Python implementation.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if `df` is empty, the multiplier is not
/// positive, or a required column is missing or has nulls.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use eetc_utils::finance::{KellyConfig, PositionType, optimal_leverage_kelly};
/// use polars::prelude::*;
///
/// let dates: Vec<i32> = (0..200).map(|i| 18_262 + i).collect();
/// let closes: Vec<f64> = (0..200).map(|i| 100.0 + f64::from(i) * 0.1).collect();
/// let df = DataFrame::new_infer_height(vec![
///     Series::new("date".into(), dates).cast(&DataType::Date)?.into(),
///     Series::new("close".into(), closes).into(),
/// ])?;
///
/// let leverage = optimal_leverage_kelly(&df, &KellyConfig {
///     position_type: PositionType::Long,
///     regime_start_date: NaiveDate::from_ymd_opt(2020, 1, 1).expect("a real date"),
///     fractional_kelly_multiplier: Some(0.5),
///     use_garch: false,
/// })?;
/// assert!(leverage >= 0.0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn optimal_leverage_kelly(
    df: &polars::prelude::DataFrame,
    config: &KellyConfig,
) -> Result<f64> {
    if df.height() == 0 {
        return Err(Error::InvalidInput("df cannot be empty.".to_owned()));
    }
    if let Some(multiplier) = config.fractional_kelly_multiplier
        && multiplier <= 0.0
    {
        return Err(Error::InvalidInput(
            "fractional_kelly_multiplier cannot be negative or zero.".to_owned(),
        ));
    }

    let dates = frames::date_column(df, "date")?;
    let closes = frames::float_column(df, "close")?;
    let regime_start = frames::to_epoch_day(config.regime_start_date);
    let last_date = dates.iter().copied().max().unwrap_or(regime_start);

    // The window is the regime up to, but not including, the latest date.
    let mut window: Vec<f64> = frames::order_by_date(&dates)
        .into_iter()
        .filter(|index| regime_start <= dates[*index] && dates[*index] < last_date)
        .map(|index| closes[index])
        .collect();

    let minimum = if config.use_garch {
        MIN_OBSERVATIONS_GARCH
    } else {
        MIN_OBSERVATIONS_HISTORICAL
    };
    if window.len() < minimum {
        tracing::warn!(
            observations = window.len(),
            min_observations = minimum,
            "Not enough observations for Kelly."
        );
        return Ok(0.0);
    }

    // Daily log returns, inverted for a short, with the leading NaN dropped.
    let mut log_returns: Vec<f64> = window
        .windows(2)
        .map(|pair| (pair[1] / pair[0]).ln())
        .collect();
    if config.position_type == PositionType::Short {
        for value in &mut log_returns {
            *value = -*value;
        }
    }

    let daily_mean_return = log_returns.iter().sum::<f64>() / log_returns.len() as f64;
    let annualized_return = daily_mean_return * TRADING_DAYS_PER_YEAR;

    let annualized_variance = if config.use_garch {
        // Python drops the row whose log return is NaN before forecasting, so
        // the GARCH fit never sees the first close of the window.
        window.remove(0);
        garch_annualized_volatility(&window)?.powi(2)
    } else {
        sample_variance(&log_returns) * TRADING_DAYS_PER_YEAR
    };

    if annualized_variance == 0.0 || !annualized_variance.is_finite() {
        tracing::warn!(
            annualized_variance,
            "Zero or invalid variance, cannot calculate Kelly."
        );
        return Ok(0.0);
    }

    let optimal_leverage = annualized_return / annualized_variance;
    if optimal_leverage < 0.0 {
        tracing::warn!(
            optimal_leverage,
            "Negative Kelly, expected return is negative."
        );
        return Ok(0.0);
    }

    Ok(optimal_leverage * config.fractional_kelly_multiplier.unwrap_or(1.0))
}

/// Sample variance, dividing by `n - 1` as pandas' `var` does.
fn sample_variance(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return f64::NAN;
    }

    let mean = values.iter().sum::<f64>() / values.len() as f64;

    values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (values.len() - 1) as f64
}

/// Calculates the performance of an asset over a time period, as a percentage.
///
/// Takes the percentage change from the first to the last close in the
/// inclusive date range. `df` needs a `date` column of dtype `Date` and a
/// `close` column.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if no row falls in the range, or a required
/// column is missing or has nulls.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDate;
/// use eetc_utils::finance::performance_over_time;
/// use polars::prelude::*;
///
/// let df = DataFrame::new_infer_height(vec![
///     Series::new("date".into(), vec![19_723, 19_724, 19_725])
///         .cast(&DataType::Date)?
///         .into(),
///     Series::new("close".into(), vec![100.0, 110.0, 125.0]).into(),
/// ])?;
///
/// let performance = performance_over_time(
///     &df,
///     NaiveDate::from_ymd_opt(2024, 1, 1).expect("a real date"),
///     NaiveDate::from_ymd_opt(2024, 1, 3).expect("a real date"),
/// )?;
/// assert!((performance - 25.0).abs() < 1e-9);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn performance_over_time(
    df: &polars::prelude::DataFrame,
    start_date: chrono::NaiveDate,
    end_date: chrono::NaiveDate,
) -> Result<f64> {
    let dates = frames::date_column(df, "date")?;
    let closes = frames::float_column(df, "close")?;
    let (start, end) = (
        frames::to_epoch_day(start_date),
        frames::to_epoch_day(end_date),
    );

    let in_range: Vec<f64> = frames::order_by_date(&dates)
        .into_iter()
        .filter(|index| start <= dates[*index] && dates[*index] <= end)
        .map(|index| closes[index])
        .collect();

    let (Some(first), Some(last)) = (in_range.first(), in_range.last()) else {
        return Err(Error::InvalidInput(format!(
            "no rows between {start_date} and {end_date}"
        )));
    };

    Ok((last / first) * 100.0 - 100.0)
}

/// Converts daily OHLC price data to a weekly timeframe.
///
/// Resamples daily bars into Monday-to-Sunday weeks, taking the first open, the
/// highest high, the lowest low, the last close and the summed volume. Each row
/// is dated by the Monday that starts its week. `df` needs a `date` column of
/// dtype `Date` plus `open`, `high`, `low`, `close` and `volume`.
///
/// Unlike the Python implementation this does not emit a row for a week with no
/// bars: pandas' `resample` inserts one filled with nulls, which is an artefact
/// of resampling rather than something a caller wants in OHLC data.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if a required column is missing or has
/// nulls.
///
/// # Examples
///
/// ```
/// use eetc_utils::finance::daily_ohlc_to_weekly;
/// use polars::prelude::*;
///
/// // 2024-01-01 is a Monday; these five days are one week.
/// let df = DataFrame::new_infer_height(vec![
///     Series::new("date".into(), vec![19_723, 19_724, 19_725, 19_726, 19_727])
///         .cast(&DataType::Date)?
///         .into(),
///     Series::new("open".into(), vec![100.0, 102.0, 101.0, 103.0, 105.0]).into(),
///     Series::new("high".into(), vec![103.0, 104.0, 103.0, 106.0, 108.0]).into(),
///     Series::new("low".into(), vec![99.0, 101.0, 100.0, 102.0, 104.0]).into(),
///     Series::new("close".into(), vec![102.0, 101.0, 103.0, 105.0, 104.0]).into(),
///     Series::new("volume".into(), vec![1.0, 2.0, 3.0, 4.0, 5.0]).into(),
/// ])?;
///
/// let weekly = daily_ohlc_to_weekly(&df)?;
/// assert_eq!(weekly.height(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn daily_ohlc_to_weekly(df: &polars::prelude::DataFrame) -> Result<polars::prelude::DataFrame> {
    use polars::prelude::*;

    let dates = frames::date_column(df, "date")?;
    let opens = frames::float_column(df, "open")?;
    let highs = frames::float_column(df, "high")?;
    let lows = frames::float_column(df, "low")?;
    let closes = frames::float_column(df, "close")?;
    let volumes = frames::float_column(df, "volume")?;

    let mut weeks: Vec<i32> = Vec::new();
    let mut week_open: Vec<f64> = Vec::new();
    let mut week_high: Vec<f64> = Vec::new();
    let mut week_low: Vec<f64> = Vec::new();
    let mut week_close: Vec<f64> = Vec::new();
    let mut week_volume: Vec<f64> = Vec::new();

    // Rows are visited in date order, so the first and last of a run are the
    // week's open and close.
    for index in frames::order_by_date(&dates) {
        let monday = frames::week_start(dates[index]);

        if weeks.last() == Some(&monday) {
            if let (Some(high), Some(low), Some(close), Some(volume)) = (
                week_high.last_mut(),
                week_low.last_mut(),
                week_close.last_mut(),
                week_volume.last_mut(),
            ) {
                *high = high.max(highs[index]);
                *low = low.min(lows[index]);
                *close = closes[index];
                *volume += volumes[index];
            }
            continue;
        }

        weeks.push(monday);
        week_open.push(opens[index]);
        week_high.push(highs[index]);
        week_low.push(lows[index]);
        week_close.push(closes[index]);
        week_volume.push(volumes[index]);
    }

    Ok(DataFrame::new_infer_height(vec![
        Series::new("date".into(), weeks)
            .cast(&DataType::Date)?
            .into(),
        Series::new("open".into(), week_open).into(),
        Series::new("high".into(), week_high).into(),
        Series::new("low".into(), week_low).into(),
        Series::new("close".into(), week_close).into(),
        Series::new("volume".into(), week_volume).into(),
    ])?)
}
