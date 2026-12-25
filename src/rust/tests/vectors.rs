//! Asserts the Rust implementation against the Python one, case by case.
//!
//! The cases come from `testdata/vectors.json`, written by
//! `scripts/generate_vectors.py`. If a test here fails, the two
//! implementations have diverged and one of them is wrong.

mod common;

use common::{arg, assert_close, cases, epoch_days, expected, float_list, parse_epoch_day};
use eetc_utils::finance::{
    DcfInputs, KellyConfig, PositionType, beta_to_discount_rate, compound_interest,
    daily_ohlc_to_weekly, garch_annualized_volatility, intrinsic_value_using_dcf,
    optimal_leverage_kelly, performance_over_time, position_size_kelly,
};
use eetc_utils::options::{
    BlackScholesInputs, OptionRight, black_scholes_price, cumulative_normal, d1, d2,
    find_strikes_in_range, gex, normal_pdf, underlying_iv_from_option_iv,
};
use polars::prelude::*;

#[test]
fn black_scholes_price_matches_python() {
    for case in cases("black_scholes_price") {
        let right = match case["args"]["right"].as_str() {
            Some("C") => OptionRight::Call,
            Some("P") => OptionRight::Put,
            other => panic!("unexpected right {other:?}"),
        };

        let actual = black_scholes_price(&BlackScholesInputs {
            right,
            und_price: arg(case, "und_price"),
            strike: arg(case, "strike"),
            rate: arg(case, "rate"),
            tte: arg(case, "tte"),
            implied_vol: arg(case, "implied_vol"),
            pv_dividend: arg(case, "pv_dividend"),
        });

        assert_close(actual, expected(case), case);
    }
}

#[test]
fn find_strikes_in_range_matches_python() {
    for case in cases("find_strikes_in_range") {
        let actual = find_strikes_in_range(arg(case, "range_length_perc"), arg(case, "price"));
        let want: Vec<i64> = case["expected"]
            .as_array()
            .expect("expected is an array of strikes")
            .iter()
            .map(|v| v.as_i64().expect("strikes are integers"))
            .collect();

        assert_eq!(actual, want, "case: {case}");
    }
}

#[test]
fn underlying_iv_from_option_iv_matches_python() {
    for case in cases("underlying_iv_from_option_iv") {
        let actual = underlying_iv_from_option_iv(arg(case, "option_implied_vol"), arg(case, "t"));

        assert_close(actual, expected(case), case);
    }
}

#[test]
fn gex_matches_python() {
    for case in cases("gex") {
        assert_close(
            gex(arg(case, "oi"), arg(case, "gamma")),
            expected(case),
            case,
        );
    }
}

#[test]
fn normal_pdf_matches_python() {
    for case in cases("normal_pdf") {
        assert_close(normal_pdf(arg(case, "x")), expected(case), case);
    }
}

#[test]
fn cumulative_normal_matches_python() {
    for case in cases("cumulative_normal") {
        assert_close(cumulative_normal(arg(case, "x")), expected(case), case);
    }
}

/// Abramowitz & Stegun 26.2.17's documented error bound.
const AS_ERROR_BOUND: f64 = 7.5e-8;

/// Tight bound at `x = 0`.
///
/// There the true CDF is exactly 0.5 and the approximation's own error is only
/// 5e-10, so an error in the `b1` constant shows up undiluted. Everywhere else
/// the intrinsic error nearly fills the bound above and would mask it.
const CND_AT_ZERO_BOUND: f64 = 1e-9;

#[test]
fn cumulative_normal_is_accurate_against_the_true_normal_cdf() {
    for case in cases("cumulative_normal_accuracy") {
        let x = arg(case, "x");

        let actual = cumulative_normal(x);

        let error = (actual - expected(case)).abs();
        let bound = if x == 0.0 {
            CND_AT_ZERO_BOUND
        } else {
            AS_ERROR_BOUND
        };
        assert!(
            error < bound,
            "x = {x}: got {actual}, exact is {} (error {error:e} exceeds {bound:e})",
            expected(case)
        );
    }
}

#[test]
fn d1_matches_python() {
    for case in cases("d1") {
        let actual = d1(
            arg(case, "x"),
            arg(case, "iv"),
            arg(case, "t"),
            arg(case, "f"),
        );

        assert_close(actual, expected(case), case);
    }
}

#[test]
fn d2_matches_python() {
    for case in cases("d2") {
        let actual = d2(arg(case, "d1"), arg(case, "iv"), arg(case, "t"));

        assert_close(actual, expected(case), case);
    }
}

#[test]
fn position_size_kelly_matches_python() {
    for case in cases("position_size_kelly") {
        let actual = position_size_kelly(
            arg(case, "capital"),
            arg(case, "win_probability"),
            arg(case, "profit_loss_ratio"),
        );

        assert_close(actual, expected(case), case);
    }
}

#[test]
fn compound_interest_matches_python() {
    for case in cases("compound_interest") {
        let period = case["args"]["period"]
            .as_u64()
            .expect("period is an integer");
        let actual = compound_interest(arg(case, "amount"), period as u32, arg(case, "interest"));

        assert_close(actual, expected(case), case);
    }
}

#[test]
fn beta_to_discount_rate_matches_python() {
    for case in cases("beta_to_discount_rate") {
        let beta = case["args"]["beta"].as_f64();

        assert_close(beta_to_discount_rate(beta), expected(case), case);
    }
}

#[test]
fn intrinsic_value_using_dcf_matches_python() {
    for case in cases("intrinsic_value_using_dcf") {
        let args = &case["args"];
        let actual = intrinsic_value_using_dcf(&DcfInputs {
            cash_flow: arg(case, "cash_flow"),
            growth_years: args["growth_years"]
                .as_u64()
                .expect("growth_years is an integer") as u32,
            shares: args["shares"].as_u64().expect("shares is an integer"),
            growth_rate: arg(case, "growth_rate"),
            beta: args["beta"].as_f64(),
            perpetual_growth_rate: args["perpetual_growth_rate"].as_f64(),
        });

        assert_close(actual, expected(case), case);
    }
}

/// Relative tolerance for the GARCH forecast.
///
/// Looser than [`common::TOLERANCE`] because both sides run an iterative
/// optimiser over the same multimodal likelihood. The likelihood itself is
/// exact: evaluated at arch's own fitted parameters this crate reproduces
/// arch's log-likelihood to 0.0 on three of these series and 1e-13 on the rest.
/// What remains is where SLSQP stops, since arch drives SciPy's f2c translation
/// of Kraft's code and this drives NLopt's, and the two terminate slightly
/// differently. Measured spread across the reference series is 9.7e-6 to
/// 4.0e-4, so the bound is set an order of magnitude above the worst of them.
const GARCH_TOLERANCE: f64 = 1e-3;

#[test]
fn garch_annualized_volatility_matches_python() {
    for case in cases("garch_annualized_volatility") {
        let closes: Vec<f64> = case["args"]["closes"]
            .as_array()
            .expect("closes is an array")
            .iter()
            .map(|v| v.as_f64().expect("closes are numbers"))
            .collect();
        let name = case["name"].as_str().unwrap_or("?");

        let actual = garch_annualized_volatility(&closes).expect("the series should fit");

        let want = expected(case);
        let relative = ((actual - want) / want).abs();
        println!("{name:>18}: rel={relative:.3e}");

        assert!(
            relative <= GARCH_TOLERANCE,
            "{name}: got {actual}, expected {want} (relative {relative:e})"
        );
    }
}

#[test]
fn garch_annualized_volatility_rejects_a_flat_series() {
    let flat = vec![100.0; 50];

    let result = garch_annualized_volatility(&flat);

    assert!(
        matches!(result, Err(eetc_utils::Error::InvalidInput(_))),
        "a series with no variance identifies no GARCH process, got {result:?}"
    );
}

#[test]
fn garch_annualized_volatility_rejects_too_few_closes() {
    let result = garch_annualized_volatility(&[100.0, 101.0, 102.0]);

    assert!(
        matches!(result, Err(eetc_utils::Error::InvalidInput(_))),
        "three closes cannot identify a GARCH process, got {result:?}"
    );
}

#[test]
fn performance_over_time_matches_python() {
    for case in cases("performance_over_time") {
        let df = DataFrame::new_infer_height(vec![
            Series::new("date".into(), epoch_days(case, "dates"))
                .cast(&DataType::Date)
                .expect("dates cast")
                .into(),
            Series::new("close".into(), float_list(case, "closes")).into(),
        ])
        .expect("frame builds");
        let start = parse_date(case, "start_date");
        let end = parse_date(case, "end_date");

        let actual = performance_over_time(&df, start, end).expect("the range has rows");

        assert_close(actual, expected(case), case);
    }
}

#[test]
fn daily_ohlc_to_weekly_matches_python() {
    for case in cases("daily_ohlc_to_weekly") {
        let bars = &case["args"]["bars"];
        let column = |name: &str| -> Vec<f64> {
            bars[name]
                .as_array()
                .expect("a column")
                .iter()
                .map(|v| v.as_f64().expect("numbers"))
                .collect()
        };
        let dates: Vec<i32> = bars["date"]
            .as_array()
            .expect("dates")
            .iter()
            .map(|v| parse_epoch_day(v.as_str().expect("ISO dates")))
            .collect();

        let df = DataFrame::new_infer_height(vec![
            Series::new("date".into(), dates)
                .cast(&DataType::Date)
                .expect("dates cast")
                .into(),
            Series::new("open".into(), column("open")).into(),
            Series::new("high".into(), column("high")).into(),
            Series::new("low".into(), column("low")).into(),
            Series::new("close".into(), column("close")).into(),
            Series::new("volume".into(), column("volume")).into(),
        ])
        .expect("frame builds");

        let weekly = daily_ohlc_to_weekly(&df).expect("conversion succeeds");

        let want = &case["expected"];
        let want_dates: Vec<i32> = want["date"]
            .as_array()
            .expect("dates")
            .iter()
            .map(|v| parse_epoch_day(v.as_str().expect("ISO dates")))
            .collect();
        let got_dates: Vec<i32> = weekly
            .column("date")
            .expect("date column")
            .date()
            .expect("date dtype")
            .phys
            .iter()
            .map(|v| v.expect("no null dates"))
            .collect();

        assert_eq!(got_dates, want_dates, "week start dates");

        for name in ["open", "high", "low", "close", "volume"] {
            let got: Vec<f64> = weekly
                .column(name)
                .expect("column")
                .f64()
                .expect("f64 dtype")
                .iter()
                .map(|v| v.expect("no nulls"))
                .collect();
            let want_values: Vec<f64> = want[name]
                .as_array()
                .expect("a column")
                .iter()
                .map(|v| v.as_f64().expect("numbers"))
                .collect();

            assert_eq!(got.len(), want_values.len(), "{name} length");
            for (index, (got_value, want_value)) in got.iter().zip(&want_values).enumerate() {
                assert!(
                    (got_value - want_value).abs() <= 1e-9 * want_value.abs().max(1.0),
                    "{name}[{index}]: got {got_value}, expected {want_value}"
                );
            }
        }
    }
}

#[test]
fn optimal_leverage_kelly_matches_python() {
    for case in cases("optimal_leverage_kelly") {
        let df = DataFrame::new_infer_height(vec![
            Series::new("date".into(), epoch_days(case, "dates"))
                .cast(&DataType::Date)
                .expect("dates cast")
                .into(),
            Series::new("close".into(), float_list(case, "closes")).into(),
        ])
        .expect("frame builds");

        let config = KellyConfig {
            position_type: match case["args"]["position_type"].as_str() {
                Some("LONG") => PositionType::Long,
                Some("SHORT") => PositionType::Short,
                other => panic!("unexpected position type {other:?}"),
            },
            regime_start_date: parse_date(case, "regime_start_date"),
            fractional_kelly_multiplier: case["args"]["fractional_kelly_multiplier"].as_f64(),
            use_garch: case["args"]["use_garch"]
                .as_bool()
                .expect("use_garch is a bool"),
        };

        let actual = optimal_leverage_kelly(&df, &config).expect("the series is long enough");
        let want = expected(case);
        let relative = if want == 0.0 {
            actual.abs()
        } else {
            ((actual - want) / want).abs()
        };
        // Only the GARCH path runs an optimiser; the historical-variance path is
        // deterministic arithmetic and must agree to the tight bound.
        let tolerance = if config.use_garch {
            GARCH_TOLERANCE
        } else {
            common::TOLERANCE
        };

        assert!(
            relative <= tolerance,
            "{:?} use_garch={}: got {actual}, expected {want} (relative {relative:e})",
            config.position_type,
            config.use_garch
        );
    }
}

/// Parses a named ISO-date argument of `case`.
fn parse_date(case: &serde_json::Value, name: &str) -> chrono::NaiveDate {
    let text = case["args"][name]
        .as_str()
        .unwrap_or_else(|| panic!("case has no date argument {name}: {case}"));

    chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("an ISO date")
}
