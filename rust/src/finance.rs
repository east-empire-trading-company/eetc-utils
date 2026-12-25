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
