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

`eetc-utils` is a library of quantitative-finance utilities, published twice
from this one repository: to PyPI as `eetc-utils` (pure Python, no compiler
needed) and to crates.io as `eetc-utils` (pure Rust). Both are imported by East
Empire Trading Company's trading services.

The two are **independent implementations** of the same formulas, not bindings:
there is no PyO3 and nothing is compiled into the Python wheel. They are held in
step by `testdata/vectors.json`, written from the Python implementation by
`scripts/generate_vectors.py` and asserted by both test suites. A change to a
formula on one side must be made on the other, and the vectors regenerated.

Neither half has an entry point of its own: callers import functions for
quantitative finance and options math, HTTP clients for the EETC Data Hub, EETC
Notifications Manager and the Anthropic API, a logging setup call for Cloud
Logging JSON output, and the contracts plus two engines for running a strategy
live or over historical bars. Everything runs in the caller's process; the only
state on disk is the JSON and CSV result files a backtest writes.

## Using this overview

- Find the file in the File Index and open it directly, without a search to
  confirm. Search only for what the index doesn't name, such as call sites.
- If an entry disagrees with the code, the code is right: fix the entry.

## File Index

### Root

- `CLAUDE.md` — the workflow rules, commands, testing rules and review checklist for this repo
- `pyproject.toml` — package metadata, deps and the `uv_build` backend (`module-root = "src/python"`); version lives here, always equal to `Cargo.toml`'s
- `uv.lock` — resolved dependency lockfile (do not edit by hand)
- `Cargo.toml` — crate metadata (version always equal to `pyproject.toml`'s), the `src/rust/` lib and test paths, the `include` list that keeps Python out of the `.crate`, pinned dependency features and the clippy lint table
- `Makefile` — the everyday targets for both halves: sync, upgrade, reformat, lint, test, build, publish
- `ruff.toml` — lint and format rule selection, pinned to `py314` and an 88-column line length
- `README.md` — public API documentation with usage examples per module
- `LICENSE` — MIT
- `.gitignore` — also hides `.pypirc`, `.crates-io-token`, `dist/` and `.venv/`
- `.github/dependabot.yml` — daily uv dependency updates
- `.github/workflows/ci.yml` — on pull requests and pushes to `master`: a Python job (ruff format, ruff check, mypy, pytest) and a Rust job (fmt, clippy, then test inside a loopback-only network namespace)

### `src/python/eetc_utils/` — finance and platform utilities

- `src/python/eetc_utils/finance.py` — Kelly sizing, GARCH volatility, DCF valuation, OHLC resampling; `calculate_optimal_leverage_kelly`
- `src/python/eetc_utils/options.py` — Black-Scholes pricing, GEX, IV conversion, strike ranges; `calculate_option_price_black_scholes`
- `src/python/eetc_utils/logging.py` — Cloud Logging JSON formatter and trace-ID parsing; `configure_logging`, `JSONFormatter`

### `src/python/eetc_utils/clients/` — external API clients

- `src/python/eetc_utils/clients/eetc_data.py` — EETC Data Hub reads and writes (prices, fundamentals, indicators, orders, RogueTrader signals, bars, GEX); `EETCDataClient`
- `src/python/eetc_utils/clients/eetc_notifications.py` — Telegram, X and email sends; `EETCNotificationsClient`
- `src/python/eetc_utils/clients/claude.py` — `anthropic` SDK wrapper for single- and multi-turn completions; `ClaudeClient`

### `src/python/eetc_utils/strategy/` — live strategy framework

- `src/python/eetc_utils/strategy/strategy.py` — abstract live strategy contract: `on_start`, `on_data`, `on_stop`, `run`; `Strategy` (ABC)
- `src/python/eetc_utils/strategy/engine.py` — bar loop over Data Hub prices, writes trades/equity/perf to `output_dir`; `Engine`

### `src/python/eetc_utils/strategy/backtesting/` — backtest framework

- `src/python/eetc_utils/strategy/backtesting/strategy.py` — context-passing strategy base, non-abstract; `Strategy`
- `src/python/eetc_utils/strategy/backtesting/engine.py` — near-duplicate of `strategy/engine.py`, differing only in how the client is built; `BacktestEngine`
- `src/python/eetc_utils/strategy/backtesting/broker_sim.py` — market-order fills with slippage and commission, positions, equity curve; `BrokerSim`, `Trade`
- `src/python/eetc_utils/strategy/backtesting/metrics.py` — NAV series from trades, annualised return/vol/Sharpe/max drawdown; `compute_perf_stats`

### `src/rust/` — the Rust crate
- `src/rust/README.md` — the crate's public documentation, including every deliberate difference from the Python API
- `src/rust/lib.rs` — crate docs and the module tree
- `src/rust/error.rs` — the one `Error` enum and `Result` alias; conversions from polars, reqwest and serde_json
- `src/rust/options.rs` — Black-Scholes, GEX, IV conversion, strike ranges; `black_scholes_price`, `OptionRight`
- `src/rust/finance.rs` — Kelly sizing, GARCH forecast, DCF, OHLC resampling; `optimal_leverage_kelly`
- `src/rust/garch.rs` — GARCH(1,1) maximum likelihood, fitted with SLSQP to match `arch`; private to `finance`
- `src/rust/frames.rs` — shared polars column readers, epoch-day conversion and week bucketing; private
- `src/rust/stats.rs` — mean, sample and population variance, matching what pandas reports including for degenerate input; private
- `src/rust/logging.rs` — the Cloud Logging JSON event formatter; `configure_logging`, `extract_trace_id`
- `src/rust/clients/mod.rs` — the clients module tree
- `src/rust/clients/request.rs` — `RequestSpec`, optional-parameter filtering, status interpretation and JSON-to-DataFrame shaping, shared by all six client forms
- `src/rust/clients/eetc_data/mod.rs` — the async `EetcDataClient`, every Data Hub read and write
- `src/rust/clients/eetc_data/blocking.rs` — the blocking `EetcDataClient`, same API without `await`
- `src/rust/clients/eetc_data/spec.rs` — one pure request builder per endpoint, plus the query-filter structs
- `src/rust/clients/eetc_notifications/mod.rs` — the async notifications client: Telegram, X, email
- `src/rust/clients/eetc_notifications/blocking.rs` — the blocking notifications client
- `src/rust/clients/claude/mod.rs` — the async Claude client, calling `POST /v1/messages` directly
- `src/rust/clients/claude/blocking.rs` — the blocking Claude client
- `src/rust/strategy/mod.rs` — `Bar`, the live `Strategy` contract, and `bars_from_frame`
- `src/rust/strategy/engine.rs` — `Engine` and `AsyncEngine`: fetch bars, then run the strategy
- `src/rust/strategy/backtesting/mod.rs` — `Context`, the backtest `Strategy` contract, and `run_backtest`, the one bar loop
- `src/rust/strategy/backtesting/engine.rs` — `BacktestEngine` and `AsyncBacktestEngine`, aliases for the engines above
- `src/rust/strategy/backtesting/broker_sim.rs` — `BrokerSim`, `Trade`, `Side`, `EquityPoint`
- `src/rust/strategy/backtesting/metrics.rs` — `compute_perf_stats`, `trades_to_pnl_series`
- `src/rust/tests/common/mod.rs` — loads `testdata/vectors.json` and the float comparison the parity tests share
- `src/rust/tests/vectors.rs` — asserts every ported function against the Python implementation's recorded output
- `src/rust/tests/clients_eetc_data.rs` — Data Hub client against a local mock server: URL, query params, key header, batching, non-200
- `src/rust/tests/clients_notifications_and_claude.rs` — the other two clients against a local mock server
- `src/rust/tests/strategy.rs` — end-to-end backtest runs and the result files they write

### `scripts/` and `testdata/` — shared between both implementations

- `scripts/generate_vectors.py` — writes `testdata/vectors.json` from the Python implementation; run it after changing a formula
- `testdata/vectors.json` — the cross-language test vectors both suites assert against (generated; do not edit by hand)

### `docs/`

- `docs/logging.md` — the EETC logging standard this library implements: field names, severities, trace IDs

### `src/python/tests/`

- `src/python/tests/conftest.py` — every fixture: the three clients with a dummy key, mock API payloads, OHLC frames, `restore_root_logger`, and the autouse `block_network` guard that fails any real socket connect

- `src/python/tests/test_finance.py` — finance math, with `arch_model` patched
- `src/python/tests/test_options.py` — options math against known values
- `src/python/tests/test_logging.py` — JSON and text output, severities, trace fields
- `src/python/tests/clients/test_eetc_data.py` — every Data Hub method, with `requests.get` / `requests.post` patched
- `src/python/tests/clients/test_eetc_notifications.py` — the three send methods, with `requests.post` patched
- `src/python/tests/clients/test_claude.py` — message building and text extraction, with the SDK patched
- `src/python/tests/test_versions.py` — asserts `pyproject.toml` and `Cargo.toml` carry the same version
- `src/python/tests/test_vectors.py` — asserts the Python implementation against `testdata/vectors.json`, the same file the Rust suite uses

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

### The Rust crate

Same layers, with every client and engine in two always-compiled forms — async
at the module root, blocking under `blocking`. There is no cargo feature to
choose between them.

```
caller's service (Rust trading bot, Cloud Run job)
  │
  ├── options / finance ─────────────── pure math on slices and polars frames
  │     └── garch.rs ──── slsqp crate ──→ the same Kraft algorithm SciPy drives
  │
  ├── logging ──────── tracing-subscriber ── stdout JSON ──→ Google Cloud Logging
  │
  ├── clients/
  │     request.rs ──── RequestSpec + response shaping, shared by both forms
  │       ├── eetc_data{,::blocking} ──── HTTPS ──→ EETC Data Hub
  │       ├── eetc_notifications{,::blocking} ─ HTTPS ──→ Notifications Manager
  │       └── claude{,::blocking} ──── HTTPS ──→ api.anthropic.com/v1/messages
  │
  └── strategy/
        Strategy impl
          └── Engine / AsyncEngine / BacktestEngine / AsyncBacktestEngine
                └── backtesting::run_backtest   (the one bar loop)
                      ├── BrokerSim             (fills, NAV)
                      └── output_dir/*.json, *.csv
```

Two shapes keep the duplication down, and both matter when editing:

- **One request description per endpoint.** `clients/request.rs` and each
  client's `spec.rs` hold the URL, the optional-parameter filtering, the
  500-symbol batching and the response shaping. The async and blocking clients
  differ only in the line that sends. Change an endpoint there, not twice.
- **One bar loop.** `strategy/backtesting/mod.rs` holds `run_backtest`; all four
  engines call it. This is deliberately unlike the Python side, where `Engine`
  and `BacktestEngine` are near-identical copies.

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

In Rust the environment is only read where a constructor says so:
`ClaudeClient::from_env()`, `Engine::from_env()` and
`AsyncEngine::from_env()`. `Engine::new` uses the key it is given, where the
Python reads `os.getenv("EETC_API_KEY", eetc_api_key)` and so lets the
environment override an explicit argument.

### Logging behaviour

`configure_logging()` replaces the root logger's handlers with one stdout
handler, chosen by `LOG_FORMAT` (`json` by default, `text` for local runs) at
`LOG_LEVEL` (`info`). In JSON mode `JSONFormatter` emits `severity`, `message`,
any `extra` fields flattened to top-level keys, single-line tracebacks, and a
`logging.googleapis.com/trace` field built from `GOOGLE_CLOUD_PROJECT` plus the
record's `trace_id` or the `trace_id_getter` callback. `extract_trace_id()`
reads `traceparent` first, then `X-Cloud-Trace-Context`, and accepts only 32 hex
characters.

### Keeping the two implementations in step

`scripts/generate_vectors.py` records what the Python implementation returns for
a fixed set of inputs into `testdata/vectors.json`. `src/python/tests/test_vectors.py` and
`src/rust/tests/vectors.rs` both assert against that file, so a formula that changes
on one side and not the other fails a test rather than drifting silently.

After changing any ported formula: change both implementations, run
`make generate-test-vectors`, and check the diff to `testdata/vectors.json` is
only what was intended.

Two things the vectors pin beyond the numbers: GARCH parity is asserted at 1e-3
relative, because both sides run an iterative optimiser (the likelihood itself
matches `arch` exactly, and `src/rust/garch.rs` has a unit test proving it at
`arch`'s own fitted parameters); and the logging vectors hold both
implementations to the same JSON line, including the order of the keys.

### Repository layout

The root holds everything shared: both manifests and lockfiles, tool config,
the Makefile, CI, docs, `scripts/` and `testdata/`. Each half keeps only its
code and tests under `src/<language>/`. Python tests import `eetc_utils`, the
same path callers use; `uv sync` installs it editable from `src/python/`.
Cargo only discovers `tests/` beside its manifest, so every Rust integration
test is listed in `Cargo.toml` as a `[[test]]`. A new test file needs an entry
there.
