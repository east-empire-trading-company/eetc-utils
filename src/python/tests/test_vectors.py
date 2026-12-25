import logging

import pandas as pd
import pytest

from eetc_utils import finance, options
from eetc_utils.logging import JSONFormatter

# Both sides evaluate the same formulas in IEEE 754 doubles, so anything beyond
# rounding noise means the implementations have genuinely diverged.
TOLERANCE = 1e-12
# The GARCH fit is an iterative optimiser whose stopping point depends on the
# machine's SciPy/BLAS build and CPU: CI runners differ from the macOS-generated
# vectors by up to ~4e-5. Same bound as GARCH_TOLERANCE in src/rust/tests/vectors.rs.
GARCH_TOLERANCE = 1e-3



def _assert_close(actual, expected, case):
    assert actual == pytest.approx(expected, rel=TOLERANCE, abs=TOLERANCE), case


def test_black_scholes_price_matches_vectors(test_vectors):
    # given
    cases = test_vectors["black_scholes_price"]

    # when / then
    assert len(cases) == 5
    for case in cases:
        actual = options.calculate_option_price_black_scholes(**case["args"])
        _assert_close(actual, case["expected"], case)


def test_find_strikes_in_range_matches_vectors(test_vectors):
    # given
    cases = test_vectors["find_strikes_in_range"]

    # when / then
    assert len(cases) == 3
    for case in cases:
        assert options.find_strikes_in_range(**case["args"]) == case["expected"], case


def test_underlying_iv_from_option_iv_matches_vectors(test_vectors):
    # given
    cases = test_vectors["underlying_iv_from_option_iv"]

    # when / then
    assert len(cases) == 3
    for case in cases:
        actual = options.calculate_underlying_iv_from_option_iv(**case["args"])
        _assert_close(actual, case["expected"], case)


def test_gex_matches_vectors(test_vectors):
    # given
    cases = test_vectors["gex"]

    # when / then
    assert len(cases) == 3
    for case in cases:
        _assert_close(options.GEX(**case["args"]), case["expected"], case)


def test_normal_pdf_matches_vectors(test_vectors):
    # given
    cases = test_vectors["normal_pdf"]

    # when / then
    assert len(cases) == 6
    for case in cases:
        _assert_close(options.PDF(**case["args"]), case["expected"], case)


def test_cumulative_normal_matches_vectors(test_vectors):
    # given
    cases = test_vectors["cumulative_normal"]

    # when / then
    assert len(cases) == 6
    for case in cases:
        x = case["args"]["x"]
        _assert_close(options.CND(x, options.PDF(x)), case["expected"], case)


def test_d1_matches_vectors(test_vectors):
    # given
    cases = test_vectors["d1"]

    # when / then
    assert len(cases) == 2
    for case in cases:
        _assert_close(options.D1(**case["args"]), case["expected"], case)


def test_d2_matches_vectors(test_vectors):
    # given
    cases = test_vectors["d2"]

    # when / then
    assert len(cases) == 2
    for case in cases:
        _assert_close(options.D2(**case["args"]), case["expected"], case)


def test_position_size_kelly_matches_vectors(test_vectors):
    # given
    cases = test_vectors["position_size_kelly"]

    # when / then
    assert len(cases) == 3
    for case in cases:
        actual = finance.calculate_position_size_kelly(**case["args"])
        _assert_close(actual, case["expected"], case)


def test_compound_interest_matches_vectors(test_vectors):
    # given
    cases = test_vectors["compound_interest"]

    # when / then
    assert len(cases) == 3
    for case in cases:
        _assert_close(finance.compound_interest(**case["args"]), case["expected"], case)


def test_beta_to_discount_rate_matches_vectors(test_vectors):
    # given
    cases = test_vectors["beta_to_discount_rate"]

    # when / then
    assert len(cases) == 12
    for case in cases:
        actual = finance.beta_to_discount_rate(**case["args"])
        _assert_close(actual, case["expected"], case)


def test_intrinsic_value_using_dcf_matches_vectors(test_vectors):
    # given
    cases = test_vectors["intrinsic_value_using_dcf"]

    # when / then
    assert len(cases) == 3
    for case in cases:
        actual = finance.intrinsic_value_using_dcf(**case["args"])
        _assert_close(actual, case["expected"], case)


def test_garch_annualized_volatility_matches_vectors(test_vectors):
    # given
    cases = test_vectors["garch_annualized_volatility"]

    # when / then
    assert len(cases) == 5
    for case in cases:
        df = pd.DataFrame({"close": case["args"]["closes"]})
        actual = finance.garch_annualized_volatility(df)
        assert actual == pytest.approx(case["expected"], rel=GARCH_TOLERANCE), case[
            "name"
        ]


def test_optimal_leverage_kelly_matches_vectors(test_vectors):
    # given
    cases = test_vectors["optimal_leverage_kelly"]

    # when / then
    assert len(cases) == 8
    for case in cases:
        args = case["args"]
        df = pd.DataFrame({"date": args["dates"], "close": args["closes"]})
        actual = finance.calculate_optimal_leverage_kelly(
            df,
            position_type=args["position_type"],
            regime_start_date=args["regime_start_date"],
            fractional_kelly_multiplier=args["fractional_kelly_multiplier"],
            use_garch=args["use_garch"],
        )
        rel = GARCH_TOLERANCE if args["use_garch"] else TOLERANCE
        assert actual == pytest.approx(case["expected"], rel=rel, abs=TOLERANCE), args


def test_performance_over_time_matches_vectors(test_vectors):
    # given
    cases = test_vectors["performance_over_time"]

    # when / then
    assert len(cases) == 3
    for case in cases:
        args = case["args"]
        df = pd.DataFrame({"close": args["closes"]})
        df.index = pd.to_datetime(args["dates"])
        actual = finance.performance_over_time(df, args["start_date"], args["end_date"])
        assert actual == pytest.approx(
            case["expected"], rel=TOLERANCE, abs=TOLERANCE
        ), args


def test_daily_ohlc_to_weekly_matches_vectors(test_vectors):
    # given
    case = test_vectors["daily_ohlc_to_weekly"][0]
    expected = case["expected"]

    # when
    weekly = finance.convert_daily_ohlc_data_to_weekly(
        pd.DataFrame(case["args"]["bars"])
    )

    # then
    assert len(weekly) == len(expected["date"])
    assert [d.strftime("%Y-%m-%d") for d in weekly.index] == expected["date"]
    for column in ["open", "high", "low", "close", "volume"]:
        assert list(weekly[column]) == pytest.approx(expected[column], rel=TOLERANCE), (
            column
        )


def test_json_log_line_matches_vectors(test_vectors, restore_root_logger):
    # given
    cases = test_vectors["json_log_line"]
    del (
        restore_root_logger
    )  # Unused; requested because JSONFormatter is global state adjacent.

    # when / then
    assert len(cases) == 5
    for case in cases:
        args = case["args"]
        formatter = JSONFormatter(args["project_id"])
        record = logging.LogRecord(
            name="eetc",
            level=logging.getLevelName(args["severity"]),
            pathname=__file__,
            lineno=1,
            msg=args["message"],
            args=None,
            exc_info=None,
        )
        for key, value in args["fields"].items():
            setattr(record, key, value)
        if args["trace_id"] is not None:
            record.trace_id = args["trace_id"]

        assert formatter.format(record) == case["expected"], case["name"]


# Abramowitz & Stegun 26.2.17's documented error bound.
AS_ERROR_BOUND = 7.5e-8

# At x = 0 the true CDF is exactly 0.5 and the approximation's own error is only
# 5e-10, so an error in the b1 constant shows up there undiluted. Elsewhere the
# intrinsic error nearly fills the bound above and would mask it.
CND_AT_ZERO_BOUND = 1e-9


def test_cumulative_normal_is_accurate_against_the_true_normal_cdf(test_vectors):
    # given
    cases = test_vectors["cumulative_normal_accuracy"]

    # when / then
    assert len(cases) == 11
    for case in cases:
        x = case["args"]["x"]
        actual = options.CND(x, options.PDF(x))
        error = abs(actual - case["expected"])

        bound = CND_AT_ZERO_BOUND if x == 0.0 else AS_ERROR_BOUND
        assert error < bound, f"x={x}: error {error:e} exceeds {bound:e}"
