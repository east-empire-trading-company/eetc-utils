"""Generate the cross-language test vectors in testdata/vectors.json.

The Rust crate and the Python package are independent implementations of the
same formulas. This script records what the Python implementation returns, and
both test suites assert against the result, so the two cannot drift apart
unnoticed.

Run from the repository root:

    uv run python scripts/generate_vectors.py
"""

import contextlib
import io
import json
import logging
import math
import pathlib
from typing import Any

import numpy as np
import pandas as pd
from arch import arch_model

from eetc_utils import finance, options
from eetc_utils.logging import JSONFormatter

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
        "cumulative_normal_accuracy": _cumulative_normal_accuracy(),
        "d2": [
            {
                "args": {"d1": d1, "iv": iv, "t": t},
                "expected": options.D2(d1, iv, t),
            }
            for d1, iv, t in [(0.1, 0.25, 0.5), (-1.2, 0.13, 1.0 / 365.0)]
        ],
    }


def _cumulative_normal_accuracy() -> list[dict[str, Any]]:
    """Return CND against the true normal CDF, as an accuracy guard.

    The Abramowitz & Stegun approximation is documented to within 7.5e-8, but a
    constant with a transposed digit still met that bound, so the test holds it
    an order of magnitude tighter than the error the correct constants produce.
    """
    grid = [-4.0, -2.0, -1.96, -1.0, -0.5, 0.0, 0.5, 1.0, 1.96, 2.0, 4.0]

    return [
        {
            "args": {"x": x},
            # The exact standard normal CDF.
            "expected": 0.5 * (1.0 + math.erf(x / math.sqrt(2.0))),
        }
        for x in grid
    ]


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


def _price_series(seed: int, count: int, drift: float, vol: float) -> list[float]:
    """Return a deterministic synthetic close series.

    Args:
        seed: Seed for the generator, so the series is reproducible.
        count: Number of closes.
        drift: Mean daily log return.
        vol: Daily log return standard deviation.

    Returns:
        The close prices, in chronological order.
    """
    rng = np.random.default_rng(seed)
    log_returns = rng.normal(drift, vol, count)

    return [round(c, 6) for c in 100.0 * np.exp(np.cumsum(log_returns))]


def _clustered_series(seed: int, count: int) -> list[float]:
    """Return a series with a volatility shock, which is what GARCH is for."""
    rng = np.random.default_rng(seed)
    vols = np.where(np.arange(count) < count // 2, 0.008, 0.028)
    log_returns = rng.normal(0.0002, 1.0, count) * vols

    return [round(c, 6) for c in 100.0 * np.exp(np.cumsum(log_returns))]


def _garch_vectors() -> dict[str, list[dict[str, Any]]]:
    """Return the test vectors for the GARCH volatility forecast.

    Records the fitted parameters alongside the annualized volatility so that a
    divergence points at the stage that caused it rather than only the result.
    """
    series: list[tuple[str, list[float]]] = [
        ("moderate_vol_300", _price_series(7, 300, 0.0004, 0.012)),
        ("high_vol_250", _price_series(11, 250, -0.0002, 0.031)),
        ("low_vol_400", _price_series(23, 400, 0.0003, 0.004)),
        ("clustered_320", _clustered_series(42, 320)),
        ("short_120", _price_series(99, 120, 0.0001, 0.017)),
    ]

    cases: list[dict[str, Any]] = []
    for name, closes in series:
        df = pd.DataFrame({"close": closes})

        # arch reports convergence on stdout; the value is what matters here.
        with contextlib.redirect_stdout(io.StringIO()):
            expected = finance.garch_annualized_volatility(df)

            returns = 100 * pd.Series(closes).pct_change().dropna()
            fitted = arch_model(returns).fit(disp="off", show_warning=False)

        cases.append(
            {
                "name": name,
                "args": {"closes": closes},
                "expected": float(expected),
                "params": {
                    "mu": float(fitted.params["mu"]),
                    "omega": float(fitted.params["omega"]),
                    "alpha": float(fitted.params["alpha[1]"]),
                    "beta": float(fitted.params["beta[1]"]),
                },
                "loglikelihood": float(fitted.loglikelihood),
            }
        )

    return {"garch_annualized_volatility": cases}


def _trading_days(start: str, count: int) -> list[str]:
    """Return `count` consecutive weekday dates as ISO strings."""
    days = pd.bdate_range(start=start, periods=count)

    return [d.strftime("%Y-%m-%d") for d in days]


def _frame_vectors() -> dict[str, list[dict[str, Any]]]:
    """Return the test vectors for the DataFrame-shaped finance functions."""
    weekly_dates = _trading_days("2024-01-01", 30)
    weekly_closes = _price_series(5, 30, 0.0005, 0.010)
    weekly_df = pd.DataFrame(
        {
            "date": weekly_dates,
            "open": [round(c * 0.998, 6) for c in weekly_closes],
            "high": [round(c * 1.012, 6) for c in weekly_closes],
            "low": [round(c * 0.985, 6) for c in weekly_closes],
            "close": weekly_closes,
            "volume": [1_000_000.0 + 10_000 * i for i in range(30)],
        }
    )
    weekly = finance.convert_daily_ohlc_data_to_weekly(weekly_df.copy())

    performance_dates = _trading_days("2024-01-01", 60)
    performance_closes = _price_series(13, 60, 0.0006, 0.009)
    indexed = pd.DataFrame({"close": performance_closes})
    indexed.index = pd.to_datetime(performance_dates)

    kelly_dates = _trading_days("2019-06-03", 400)
    kelly_closes = _price_series(31, 400, 0.0005, 0.011)
    kelly_df = pd.DataFrame({"date": kelly_dates, "close": kelly_closes})

    kelly_cases: list[dict[str, Any]] = []
    for position_type in ["LONG", "SHORT"]:
        for use_garch in [False, True]:
            for multiplier in [0.5, None]:
                with contextlib.redirect_stdout(io.StringIO()):
                    value = finance.calculate_optimal_leverage_kelly(
                        kelly_df.copy(),
                        position_type=position_type,
                        regime_start_date="2020-01-01",
                        fractional_kelly_multiplier=multiplier,
                        use_garch=use_garch,
                    )
                kelly_cases.append(
                    {
                        "args": {
                            "position_type": position_type,
                            "regime_start_date": "2020-01-01",
                            "fractional_kelly_multiplier": multiplier,
                            "use_garch": use_garch,
                        },
                        "expected": float(value),
                    }
                )

    return {
        "daily_ohlc_to_weekly": [
            {
                "args": {"bars": weekly_df.to_dict(orient="list")},
                "expected": {
                    "date": [d.strftime("%Y-%m-%d") for d in weekly.index],
                    "open": [float(v) for v in weekly["open"]],
                    "high": [float(v) for v in weekly["high"]],
                    "low": [float(v) for v in weekly["low"]],
                    "close": [float(v) for v in weekly["close"]],
                    "volume": [float(v) for v in weekly["volume"]],
                },
            }
        ],
        "performance_over_time": [
            {
                "args": {
                    "dates": performance_dates,
                    "closes": performance_closes,
                    "start_date": start,
                    "end_date": end,
                },
                "expected": float(finance.performance_over_time(indexed, start, end)),
            }
            for start, end in [
                ("2024-01-01", "2024-03-22"),
                ("2024-01-15", "2024-02-15"),
                ("2024-02-01", "2024-02-01"),
            ]
        ],
        "optimal_leverage_kelly": [
            {
                "args": {"dates": kelly_dates, "closes": kelly_closes, **c["args"]},
                "expected": c["expected"],
            }
            for c in kelly_cases
        ],
    }


def _logging_vectors() -> dict[str, list[dict[str, Any]]]:
    """Return the test vectors for the Cloud Logging JSON format.

    Records the exact line JSONFormatter emits, so both implementations are
    held to the same bytes rather than merely the same field names.
    """
    cases: list[dict[str, Any]] = []
    scenarios: list[dict[str, Any]] = [
        {
            "name": "info_with_fields",
            "severity": "INFO",
            "level": logging.INFO,
            "message": "Result written.",
            "fields": {"result.rows": 42, "duration_ms": 17},
            "project_id": "",
            "trace_id": None,
        },
        {
            "name": "error_with_cloud_trace",
            "severity": "ERROR",
            "level": logging.ERROR,
            "message": "Job failed.",
            "fields": {"job.id": "abc"},
            "project_id": "east-empire-trading-company",
            "trace_id": "4bf92f3577b34da6a3ce929d0e0e4736",
        },
        {
            "name": "warning_trace_without_project",
            "severity": "WARNING",
            "level": logging.WARNING,
            "message": "Retrying.",
            "fields": {},
            "project_id": "",
            "trace_id": "0af7651916cd43dd8448eb211c80319c",
        },
        {
            "name": "debug_no_fields",
            "severity": "DEBUG",
            "level": logging.DEBUG,
            "message": "Cache miss.",
            "fields": {},
            "project_id": "east-empire-trading-company",
            "trace_id": None,
        },
        {
            "name": "exception_fields_as_plain_fields",
            "severity": "ERROR",
            "level": logging.ERROR,
            "message": "Job failed.",
            "fields": {
                "exception.type": "ValueError",
                "exception.message": "bad input",
            },
            "project_id": "east-empire-trading-company",
            "trace_id": "4bf92f3577b34da6a3ce929d0e0e4736",
        },
    ]

    for scenario in scenarios:
        formatter = JSONFormatter(scenario["project_id"])
        record = logging.LogRecord(
            name="eetc",
            level=scenario["level"],
            pathname=__file__,
            lineno=1,
            msg=scenario["message"],
            args=None,
            exc_info=None,
        )
        for key, value in scenario["fields"].items():
            setattr(record, key, value)
        if scenario["trace_id"] is not None:
            record.trace_id = scenario["trace_id"]

        cases.append(
            {
                "name": scenario["name"],
                "args": {
                    "severity": scenario["severity"],
                    "message": scenario["message"],
                    "fields": scenario["fields"],
                    "project_id": scenario["project_id"],
                    "trace_id": scenario["trace_id"],
                },
                "expected": formatter.format(record),
            }
        )

    return {"json_log_line": cases}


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
        **_garch_vectors(),
        **_frame_vectors(),
        **_logging_vectors(),
    }

    VECTORS_PATH.parent.mkdir(exist_ok=True)
    with open(VECTORS_PATH, "w") as f:
        json.dump(vectors, f, indent=2)
        f.write("\n")

    cases = sum(len(v) for v in vectors.values() if isinstance(v, list))
    print(f"Wrote {cases} cases to {VECTORS_PATH}")


if __name__ == "__main__":
    main()
