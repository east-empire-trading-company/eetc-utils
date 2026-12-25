//! Asserts the Rust implementation against the Python one, case by case.
//!
//! The cases come from `testdata/vectors.json`, written by
//! `scripts/generate_vectors.py`. If a test here fails, the two
//! implementations have diverged and one of them is wrong.

mod common;

use common::{arg, assert_close, cases, expected};
use eetc_utils::finance::{
    DcfInputs, beta_to_discount_rate, compound_interest, intrinsic_value_using_dcf,
    position_size_kelly,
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
