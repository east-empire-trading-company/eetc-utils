---
name: codebase-overview
description: >
  Maps eetc-utils: which file holds what, plus architecture and data flows.
  Covers the finance and options math, the EETC Data Hub / Notifications /
  Claude API clients, structured logging, and the live and backtest strategy
  engines. Use when the file to open isn't already known: planning a feature,
  tracing a bug, onboarding to a module, or finding where something lives.
  Read it instead of a first Glob or Grep.
---

# EETC Utils: Codebase Overview

`eetc-utils` is a pure Python library, published to PyPI as `eetc-utils` and
imported by East Empire Trading Company's trading services. It has no entry
point of its own: callers import functions for quantitative finance and options
math, HTTP clients for the EETC Data Hub, EETC Notifications Manager and the
Anthropic API, a `configure_logging()` call for Cloud Logging JSON output, and
abstract base classes plus two engines for running a strategy live or over
historical bars. Everything runs in the caller's process; the only state on disk
is the JSON and CSV result files a backtest writes.

## Using this overview

- Find the file in the File Index and open it directly, without a search to
  confirm. Search only for what the index doesn't name, such as call sites.
- If an entry disagrees with the code, the code is right: fix the entry.

## File Index

### Root

- `CLAUDE.md` — the workflow rules, commands, testing rules and review checklist for this repo
- `pyproject.toml` — package metadata, deps and the `uv_build` backend; version lives here
- `uv.lock` — resolved dependency lockfile (do not edit by hand)
- `Makefile` — the everyday targets: sync, upgrade, reformat, publish
- `ruff.toml` — lint rule selection, pinned to `py314` and black's line length
- `README.md` — public API documentation with usage examples per module
- `LICENSE` — MIT
- `.gitignore` — also hides `.pypirc`, `dist/` and `.venv/`
- `.github/dependabot.yml` — daily uv dependency updates
- `.github/workflows/ci.yml` — on pull requests and pushes to `master`: black, ruff, mypy, pytest

### `src/eetc_utils/` — finance and platform utilities

- `src/eetc_utils/finance.py` — Kelly sizing, GARCH volatility, DCF valuation, OHLC resampling; `calculate_optimal_leverage_kelly`
- `src/eetc_utils/options.py` — Black-Scholes pricing, GEX, IV conversion, strike ranges; `calculate_option_price_black_scholes`
- `src/eetc_utils/logging.py` — Cloud Logging JSON formatter and trace-ID parsing; `configure_logging`, `JSONFormatter`

### `src/eetc_utils/clients/` — external API clients

- `src/eetc_utils/clients/eetc_data.py` — EETC Data Hub reads and writes (prices, fundamentals, indicators, orders, RogueTrader signals, bars, GEX); `EETCDataClient`
- `src/eetc_utils/clients/eetc_notifications.py` — Telegram, X and email sends; `EETCNotificationsClient`
- `src/eetc_utils/clients/claude.py` — `anthropic` SDK wrapper for single- and multi-turn completions; `ClaudeClient`

### `src/eetc_utils/strategy/` — live strategy framework

- `src/eetc_utils/strategy/strategy.py` — abstract live strategy contract: `on_start`, `on_data`, `on_stop`, `run`; `Strategy` (ABC)
- `src/eetc_utils/strategy/engine.py` — bar loop over Data Hub prices, writes trades/equity/perf to `output_dir`; `Engine`

### `src/eetc_utils/strategy/backtesting/` — backtest framework

- `src/eetc_utils/strategy/backtesting/strategy.py` — context-passing strategy base, non-abstract; `Strategy`
- `src/eetc_utils/strategy/backtesting/engine.py` — near-duplicate of `strategy/engine.py`, differing only in how the client is built; `BacktestEngine`
- `src/eetc_utils/strategy/backtesting/broker_sim.py` — market-order fills with slippage and commission, positions, equity curve; `BrokerSim`, `Trade`
- `src/eetc_utils/strategy/backtesting/metrics.py` — NAV series from trades, annualised return/vol/Sharpe/max drawdown; `compute_perf_stats`

### `docs/`

- `docs/logging.md` — the EETC logging standard this library implements: field names, severities, trace IDs

### `tests/`

- `tests/conftest.py` — every fixture: the three clients with a dummy key, mock API payloads, OHLC frames, `restore_root_logger`
- `tests/test_finance.py` — finance math, with `arch_model` patched
- `tests/test_options.py` — options math against known values
- `tests/test_logging.py` — JSON and text output, severities, trace fields
- `tests/clients/test_eetc_data.py` — every Data Hub method, with `requests.get` / `requests.post` patched
- `tests/clients/test_eetc_notifications.py` — the three send methods, with `requests.post` patched
- `tests/clients/test_claude.py` — message building and text extraction, with the SDK patched

## Architecture

```
caller's service (trading bot, Cloud Run job)
  │
  ├── finance.py / options.py ──────────── pure math on pandas frames
  │
  ├── logging.py ───────────────────────── stdout JSON ──→ Google Cloud Logging
  │
  ├── clients/
  │     eetc_data.py ──── HTTPS ──→ EETC Data Hub (Cloud Run)
  │     eetc_notifications.py ─ HTTPS ──→ EETC Notifications Manager (Cloud Run)
  │     claude.py ─────── anthropic SDK ──→ Anthropic API
  │
  └── strategy/
        Strategy subclass
          └── Engine / BacktestEngine
                ├── EETCDataClient.get_price_data()   (input bars)
                ├── BrokerSim                          (fills, NAV)
                └── output_dir/*.json, *.csv           (trades, equity, perf)
```

## Flows and Concepts

### Backtest run

1. `Engine.__init__` / `BacktestEngine.__init__`: build `EETCDataClient`, create
   `output_dir`, build `BrokerSim`.
2. `run()`: `EETCDataClient.get_price_data(symbol, from_date, to_date)` returns
   the bars as a DataFrame.
3. `run()`: builds a `context` dict holding the engine, symbol and a
   `place_order` closure that appends `BrokerSim.place_market_order()`'s
   `Trade`.
4. `strategy.on_start(context)`, then per bar `strategy.on_data(bar, date,
   context)` followed by `BrokerSim.mark_to_market()`, then
   `strategy.on_stop(context)`.
5. `run()`: writes `<name>__<symbol>__trades.json`, `__equity.csv` and
   `__perf.json` (from `metrics.compute_perf_stats`) into `output_dir`, and
   returns them as a dict.

### Data Hub request

1. `EETCDataClient._send_http_request` is the single exit point for reads: it
   sends `EETC-API-Key: <api_key>` and raises `requests.HTTPError` on any
   non-200.
2. Read methods build the URL from `self.base_url` plus query params and shape
   the JSON into a DataFrame.
3. `save_*` methods POST instead, in `PRICE_BATCH_SIZE` (500) chunks where the
   endpoint takes a list.

### Authentication

Every client takes its key as a constructor argument. `EETC_API_KEY` is read
only in `strategy/engine.py`'s `Engine.__init__`; `ClaudeClient` leaves the
`ANTHROPIC_API_KEY` fallback to the `anthropic` SDK. Nothing else reads the
environment for credentials.

### Logging behaviour

`configure_logging()` replaces the root logger's handlers with one stdout
handler, chosen by `LOG_FORMAT` (`json` by default, `text` for local runs) at
`LOG_LEVEL` (`info`). In JSON mode `JSONFormatter` emits `severity`, `message`,
any `extra` fields flattened to top-level keys, single-line tracebacks, and a
`logging.googleapis.com/trace` field built from `GOOGLE_CLOUD_PROJECT` plus the
record's `trace_id` or the `trace_id_getter` callback. `extract_trace_id()`
reads `traceparent` first, then `X-Cloud-Trace-Context`, and accepts only 32 hex
characters.

### Tests import through `src.`

Test modules and `conftest.py` import `from src.eetc_utils...`, not
`from eetc_utils...`, so pytest must run from the repo root. The installed
package exposes the `eetc_utils` paths the README shows.
