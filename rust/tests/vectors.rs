//! Asserts the Rust implementation against the Python one, case by case.
//!
//! The cases come from `testdata/vectors.json`, written by
//! `scripts/generate_vectors.py`. If a test here fails, the two
//! implementations have diverged and one of them is wrong.

mod common;

use common::{arg, assert_close, cases, expected};
use eetc_utils::finance::{
    DcfInputs, beta_to_discount_rate, compound_interest, garch_annualized_volatility,
    intrinsic_value_using_dcf, position_size_kelly,
};
use eetc_utils::options::{
    BlackScholesInputs, OptionRight, black_scholes_price, cumulative_normal, d1, d2,
    find_strikes_in_range, gex, normal_pdf, underlying_iv_from_option_iv,
};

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
