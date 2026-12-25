# eetc-utils (Rust)

Reusable quantitative-finance utilities for East Empire Trading Company:
Kelly sizing, GARCH volatility, Black-Scholes and GEX, clients for the EETC
Data Hub, the EETC Notifications Manager and the Claude API, Cloud Logging
JSON output, and a strategy/backtesting framework.

This is the Rust half of `eetc-utils`. The [Python
package](https://pypi.org/project/eetc-utils/) of the same name offers the same
functionality to Python callers. The two are **independent implementations** of
the same formulas, held in step by the shared test vectors in
`testdata/vectors.json` at the repository root, which both test suites assert
against.

```toml
[dependencies]
eetc-utils = "0.1"
```

## What's here

| Module | Contents |
|---|---|
| `options` | Black-Scholes pricing, GEX, IV conversion, strike ranges |
| `finance` | Kelly sizing, GARCH(1,1) volatility, DCF, OHLC resampling |
| `logging` | Cloud Logging JSON output and trace-ID parsing |
| `clients::eetc_data` | EETC Data Hub reads and writes |
| `clients::eetc_notifications` | Telegram, X and email sends |
| `clients::claude` | Claude Messages API |
| `strategy` | The live strategy contract |
| `strategy::backtesting` | Broker simulation, metrics, and both engines |

## Blocking and async

Every client and engine ships in two always-compiled forms — there is no cargo
feature to pick between them:

```rust
use eetc_utils::clients::eetc_data::{EetcDataClient, PriceQuery, blocking};

// Async, at the module root.
let client = EetcDataClient::new(api_key);
let prices = client.get_price_data(&["AAPL"], &PriceQuery::default()).await?;

// Blocking, under `blocking`.
let client = blocking::EetcDataClient::new(api_key);
let prices = client.get_price_data(&["AAPL"], &PriceQuery::default())?;
```

The request building, the 500-symbol batching and the response shaping are
shared, so the two cannot drift. As with any blocking `reqwest` client, calling
a blocking method from inside an async runtime panics.

## Differences from the Python package

The two libraries compute the same numbers; these are the places the API or the
behaviour differs, and why.

| Area | Difference |
|---|---|
| Naming | Functions are `snake_case`: `GEX` is `gex`, `PDF` is `normal_pdf`, `CND` is `cumulative_normal`, `D1`/`D2` are `d1`/`d2`. |
| `cumulative_normal` | Takes only `x` and computes the density itself, where Python's `CND(x, sdx)` takes both. Passing a density that doesn't match `x` could only be a bug. |
| Option right | `OptionRight::Call` / `OptionRight::Put` instead of the strings `"C"` / `"P"`. Python treats any non-`"P"` value as a call. |
| Many-argument functions | Black-Scholes, DCF and Kelly take a struct, so call sites name each value the way Python's keyword arguments do. |
| Reads | Each read has an `_as_json` sibling returning the records untouched, in place of Python's `as_json=True` flag. |
| Nested JSON | Nested objects become struct columns, where `pd.json_normalize` flattens them to dotted column names. |
| Weekly bars | A week with no bars gets no row; pandas' `resample` emits one filled with nulls. |
| GARCH | Fitted with the `slsqp` crate, a Rust translation of the same Kraft algorithm SciPy drives. Annualized volatility agrees with `arch` to between 1e-5 and 4e-4 relative on the reference series; the remainder is where the two SLSQP ports stop. |
| Errors | A single [`Error`] enum instead of `ValueError` and `requests.HTTPError`. A non-success status is always an error, never an empty frame. |
| `exception.*` log fields | Rust has no exception objects, so nothing fills them automatically the way `logger.exception` does. Log them as ordinary fields. |
| `configure_logging` | A second call is a no-op; `tracing` allows one global subscriber per process, where `basicConfig(force=True)` swaps the handler. |
| Backtest context | A `Context` struct replaces the context dict, and `context["engine"]` has no counterpart: a closure that mutates the broker while the engine is reachable through the same dict cannot pass the borrow checker. |
| Engine API key | `Engine::new` uses the key it is given; `from_env` reads `EETC_API_KEY`. Python's `os.getenv("EETC_API_KEY", eetc_api_key)` lets the environment override an explicit argument. |
| Claude model | Tracks the Python library's `claude-sonnet-5` default, so both halves call the same model. |

## Development

From the repository root, where `Cargo.toml` lives:

```bash
make test-rust      # cargo test
make lint-rust      # cargo clippy --all-targets -- -D warnings
make reformat-rust  # cargo fmt
make build-rust     # cargo package, without uploading
```

The Python package lives in `src/python/`; see the root `README.md` and
`CLAUDE.md`.

## License

MIT. See `../../LICENSE`.
