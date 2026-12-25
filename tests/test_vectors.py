import pytest

from src.eetc_utils import finance, options

# Both sides evaluate the same formulas in IEEE 754 doubles, so anything beyond
# rounding noise means the implementations have genuinely diverged.
TOLERANCE = 1e-12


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
