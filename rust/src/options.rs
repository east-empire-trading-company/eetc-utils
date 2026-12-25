//! Black-Scholes pricing, gamma exposure, implied-volatility conversion and
//! strike ranges.
//!
//! # Examples
//!
//! ```
//! use eetc_utils::options::{BlackScholesInputs, OptionRight, black_scholes_price};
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

use std::f64::consts::PI;

/// Whether an option is a call or a put.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::OptionRight;
///
/// assert_eq!(OptionRight::Call.as_str(), "C");
/// assert_eq!(OptionRight::Put.as_str(), "P");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptionRight {
    /// A call option.
    Call,
    /// A put option.
    Put,
}

impl OptionRight {
    /// Returns the single-letter code the EETC Data Hub uses for this right.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::options::OptionRight;
    ///
    /// assert_eq!(OptionRight::Put.as_str(), "P");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Call => "C",
            Self::Put => "P",
        }
    }
}

/// The inputs to [`black_scholes_price`].
///
/// This is a struct rather than seven positional `f64` parameters so that call
/// sites name each value, the way the Python library's keyword arguments do.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::{BlackScholesInputs, OptionRight};
///
/// let inputs = BlackScholesInputs {
///     right: OptionRight::Call,
///     und_price: 100.0,
///     strike: 105.0,
///     rate: 0.05,
///     tte: 0.5,
///     implied_vol: 0.25,
///     pv_dividend: 0.0,
/// };
/// assert_eq!(inputs.strike, 105.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlackScholesInputs {
    /// Whether the option is a call or a put.
    pub right: OptionRight,
    /// Underlying price.
    pub und_price: f64,
    /// Strike price.
    pub strike: f64,
    /// Risk-free rate.
    pub rate: f64,
    /// Time to expiration in years.
    pub tte: f64,
    /// Implied volatility of the option.
    pub implied_vol: f64,
    /// Price dividend.
    pub pv_dividend: f64,
}

/// Calculates the range of strike prices implied by a given percentage move.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::find_strikes_in_range;
///
/// let strikes = find_strikes_in_range(0.1, 100.0);
/// assert_eq!(strikes.first(), Some(&90));
/// assert_eq!(strikes.last(), Some(&111));
/// ```
pub fn find_strikes_in_range(range_length_perc: f64, price: f64) -> Vec<i64> {
    let lower_bound = (price - (range_length_perc * price)) as i64;
    let upper_bound = (price + (range_length_perc * price)) as i64;

    (lower_bound..=upper_bound + 1).collect()
}

/// Calculates the option price using the Black & Scholes model.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::{BlackScholesInputs, OptionRight, black_scholes_price};
///
/// let put = black_scholes_price(&BlackScholesInputs {
///     right: OptionRight::Put,
///     und_price: 100.0,
///     strike: 105.0,
///     rate: 0.05,
///     tte: 0.5,
///     implied_vol: 0.25,
///     pv_dividend: 0.0,
/// });
/// assert!(put > 0.0);
/// ```
pub fn black_scholes_price(inputs: &BlackScholesInputs) -> f64 {
    let BlackScholesInputs {
        right,
        und_price,
        strike,
        rate,
        tte,
        implied_vol,
        pv_dividend,
    } = *inputs;

    let div_yield = pv_dividend / und_price;
    // With no dividends the forward price is just the stock price.
    let f = und_price * ((rate - div_yield) * tte).exp();
    let d1 = d1(strike, implied_vol, tte, f);
    let d2 = d2(d1, implied_vol, tte);

    match right {
        OptionRight::Put => {
            let cd1 = cumulative_normal(-d1);
            let cd2 = cumulative_normal(-d2);
            (strike * (-rate * tte).exp() * cd2) - (und_price * cd1)
        }
        OptionRight::Call => {
            let cd1 = cumulative_normal(d1);
            let cd2 = cumulative_normal(d2);
            ((f * cd1) - (strike * cd2)) * (-rate * tte).exp()
        }
    }
}

/// Calculates the implied volatility of the underlying over a time period.
///
/// Use this as a replacement for VIX, as VIX might be broken or manipulated.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::underlying_iv_from_option_iv;
///
/// let iv = underlying_iv_from_option_iv(0.20, 30.0 / 365.0);
/// assert!(iv > 0.0);
/// ```
pub fn underlying_iv_from_option_iv(option_implied_vol: f64, t: f64) -> f64 {
    option_implied_vol * t.sqrt() * (2.0 / PI).sqrt()
}

/// Calculates GEX, in shares, for a specific option contract.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::gex;
///
/// assert_eq!(gex(1000.0, 0.05), 5000.0);
/// ```
pub fn gex(oi: f64, gamma: f64) -> f64 {
    gamma * oi * 100.0
}

/// Standard normal probability density function.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::normal_pdf;
///
/// assert!((normal_pdf(0.0) - 0.398_942_280_401_432_7).abs() < 1e-12);
/// ```
pub fn normal_pdf(x: f64) -> f64 {
    (-0.5 * x.powi(2)).exp() / (2.0 * PI).sqrt()
}

/// Cumulative normal distribution of `x`.
///
/// Uses the Abramowitz & Stegun (1964) numerical approximation with six
/// constants, accounting for negative values of `x`. Instead of `powi` for the
/// t-values it uses multiplication, which is roughly 20 times more efficient.
///
/// Unlike the Python library's `CND(x, sdx)`, this takes only `x` and computes
/// the density itself; passing a density that does not match `x` could only
/// ever be a bug.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::cumulative_normal;
///
/// assert!((cumulative_normal(0.0) - 0.5).abs() < 1e-7);
/// ```
pub fn cumulative_normal(x: f64) -> f64 {
    const P: f64 = 0.231_641_9;
    // NOTE: Abramowitz & Stegun 26.2.17 gives b1 = 0.319381530. The Python
    // implementation uses 0.319381350, which looks like a transposition, and
    // this crate matches it deliberately so both libraries price identically.
    // Fixing it would move every option price the Python library has produced.
    const B1: f64 = 0.319_381_350;
    const B2: f64 = -0.356_563_782;
    const B3: f64 = 1.781_477_937;
    const B4: f64 = -1.821_255_978;
    const B5: f64 = 1.330_274_429;

    let sdx = normal_pdf(x);

    let t = 1.0 / (1.0 + P * x.abs());
    let t1 = t;
    let t2 = t1 * t;
    let t3 = t2 * t;
    let t4 = t3 * t;
    let t5 = t4 * t;
    // SUM = B1 + B2 + B3 + B4 + B5 where (Bn = bn * tn).
    let sum = (B1 * t1) + (B2 * t2) + (B3 * t3) + (B4 * t4) + (B5 * t5);
    let cd = 1.0 - (sdx * sum);

    if x < 0.0 { 1.0 - cd } else { cd }
}

/// Calculates d1 of Black-Scholes, where `x` is the strike and `f` the forward.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::d1;
///
/// let value = d1(105.0, 0.25, 0.5, 102.5);
/// assert!(value.is_finite());
/// ```
pub fn d1(x: f64, iv: f64, t: f64, f: f64) -> f64 {
    ((f / x).ln() + ((iv.powi(2) * t) / 2.0)) / (t.powf(0.5) * iv)
}

/// Calculates d2 of Black-Scholes from `d1`.
///
/// # Examples
///
/// ```
/// use eetc_utils::options::{d1, d2};
///
/// let one = d1(105.0, 0.25, 0.5, 102.5);
/// assert!(d2(one, 0.25, 0.5) < one);
/// ```
pub fn d2(d1: f64, iv: f64, t: f64) -> f64 {
    d1 - (iv * t.powf(0.5))
}
