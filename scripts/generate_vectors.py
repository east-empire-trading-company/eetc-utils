"""Generate the cross-language test vectors in testdata/vectors.json.

The Rust crate and the Python package are independent implementations of the
same formulas. This script records what the Python implementation returns, and
both test suites assert against the result, so the two cannot drift apart
unnoticed.

Run from the repository root:

    uv run python scripts/generate_vectors.py
"""

import json
import pathlib
from typing import Any

from eetc_utils import finance, options

VECTORS_PATH = (
    pathlib.Path(__file__).resolve().parent.parent / "testdata" / "vectors.json"
)

# Inputs chosen to cover calls and puts, in and out of the money, a dividend
# paying underlying, and the short and long ends of the time to expiry.
_BLACK_SCHOLES_ARGS: list[dict[str, Any]] = [
    {
        "right": "C",
        "und_price": 100.0,
        "strike": 105.0,
        "rate": 0.05,
        "tte": 0.5,
        "implied_vol": 0.25,
        "pv_dividend": 0.0,
    },
    {
        "right": "P",
        "und_price": 100.0,
        "strike": 105.0,
        "rate": 0.05,
        "tte": 0.5,
        "implied_vol": 0.25,
        "pv_dividend": 0.0,
    },
    {
        "right": "C",
        "und_price": 450.0,
        "strike": 450.0,
        "rate": 0.042,
        "tte": 1.0 / 365.0,
        "implied_vol": 0.13,
        "pv_dividend": 0.0,
    },
    {
        "right": "P",
        "und_price": 450.0,
        "strike": 440.0,
        "rate": 0.042,
        "tte": 30.0 / 365.0,
        "implied_vol": 0.19,
        "pv_dividend": 2.5,
    },
    {
        "right": "C",
        "und_price": 80.0,
        "strike": 120.0,
        "rate": 0.01,
        "tte": 2.0,
        "implied_vol": 0.55,
        "pv_dividend": 1.25,
    },
]

_DCF_ARGS: list[dict[str, Any]] = [
    {
        "cash_flow": 100_000_000.0,
        "growth_years": 5,
        "shares": 1_000_000,
        "growth_rate": 1.15,
        "beta": None,
        "perpetual_growth_rate": None,
    },
    {
        "cash_flow": 99_584_000_000.0,
        "growth_years": 10,
        "shares": 15_204_137_000,
        "growth_rate": 1.08,
        "beta": 1.29,
        "perpetual_growth_rate": 1.025,
    },
    {
        "cash_flow": 5_000_000.0,
        "growth_years": 3,
        "shares": 250_000,
        "growth_rate": 1.02,
        "beta": 0.45,
        "perpetual_growth_rate": None,
    },
]


def _options_vectors() -> dict[str, list[dict[str, Any]]]:
    """Return the test vectors for the options module."""
    return {
        "black_scholes_price": [
            {
                "args": args,
                "expected": options.calculate_option_price_black_scholes(**args),
            }
            for args in _BLACK_SCHOLES_ARGS
        ],
        "find_strikes_in_range": [
            {
                "args": {"range_length_perc": perc, "price": price},
                "expected": options.find_strikes_in_range(perc, price),
            }
            for perc, price in [(0.1, 100.0), (0.02, 450.0), (0.5, 7.5)]
        ],
        "underlying_iv_from_option_iv": [
            {
                "args": {"option_implied_vol": iv, "t": t},
                "expected": options.calculate_underlying_iv_from_option_iv(iv, t),
            }
            for iv, t in [(0.20, 30.0 / 365.0), (0.13, 1.0 / 365.0), (0.65, 2.0)]
        ],
        "gex": [
            {
                "args": {"oi": oi, "gamma": gamma},
                "expected": options.GEX(oi, gamma),
            }
            for oi, gamma in [(1000.0, 0.05), (28_430.0, 0.0123), (0.0, 0.5)]
        ],
        "normal_pdf": [
            {"args": {"x": x}, "expected": options.PDF(x)}
            for x in [0.0, 0.5, -0.5, 1.96, -1.96, 4.0]
        ],
        "cumulative_normal": [
            {"args": {"x": x}, "expected": options.CND(x, options.PDF(x))}
            for x in [0.0, 0.5, -0.5, 1.96, -1.96, 4.0]
        ],
        "d1": [
            {
                "args": {"x": x, "iv": iv, "t": t, "f": f},
                "expected": options.D1(x, iv, t, f),
            }
            for x, iv, t, f in [
                (105.0, 0.25, 0.5, 102.5),
                (450.0, 0.13, 1.0 / 365.0, 450.05),
            ]
        ],
        "d2": [
            {
                "args": {"d1": d1, "iv": iv, "t": t},
                "expected": options.D2(d1, iv, t),
            }
            for d1, iv, t in [(0.1, 0.25, 0.5), (-1.2, 0.13, 1.0 / 365.0)]
        ],
    }


def _finance_vectors() -> dict[str, list[dict[str, Any]]]:
    """Return the test vectors for the scalar half of the finance module."""
    return {
        "position_size_kelly": [
            {
                "args": {
                    "capital": capital,
                    "win_probability": p,
                    "profit_loss_ratio": b,
                },
                "expected": finance.calculate_position_size_kelly(capital, p, b),
            }
            for capital, p, b in [
                (10_000.0, 0.6, 2.0),
                (250_000.0, 0.55, 1.5),
                (10_000.0, 0.4, 1.0),
            ]
        ],
        "compound_interest": [
            {
                "args": {"amount": amount, "period": period, "interest": interest},
                "expected": finance.compound_interest(amount, period, interest),
            }
            for amount, period, interest in [
                (1_000.0, 2, 10.0),
                (10_000.0, 30, 7.0),
                (1_234.56, 0, 5.0),
            ]
        ],
        "beta_to_discount_rate": [
            {"args": {"beta": beta}, "expected": finance.beta_to_discount_rate(beta)}
            for beta in [
                None,
                0.5,
                0.8,
                0.95,
                1.0,
                1.05,
                1.15,
                1.25,
                1.35,
                1.45,
                1.5,
                2.3,
            ]
        ],
        "intrinsic_value_using_dcf": [
            {"args": args, "expected": finance.intrinsic_value_using_dcf(**args)}
            for args in _DCF_ARGS
        ],
    }


def main() -> None:
    """Write testdata/vectors.json."""
    vectors: dict[str, Any] = {
        "_comment": (
            "Generated by scripts/generate_vectors.py from the Python "
            "implementation. Both test suites assert against this file; do not "
            "edit it by hand."
        ),
        **_options_vectors(),
        **_finance_vectors(),
    }

    VECTORS_PATH.parent.mkdir(exist_ok=True)
    with open(VECTORS_PATH, "w") as f:
        json.dump(vectors, f, indent=2)
        f.write("\n")

    cases = sum(len(v) for v in vectors.values() if isinstance(v, list))
    print(f"Wrote {cases} cases to {VECTORS_PATH}")


if __name__ == "__main__":
    main()
