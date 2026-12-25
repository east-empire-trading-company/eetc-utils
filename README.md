# EETC Utils

[![PyPI version](https://badge.fury.io/py/eetc-utils.svg)](https://badge.fury.io/py/eetc-utils)
[![Python 3.14+](https://img.shields.io/badge/python-3.14+-blue.svg)](https://www.python.org/downloads/)
[![crates.io](https://img.shields.io/crates/v/eetc-utils.svg)](https://crates.io/crates/eetc-utils)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

A library of reusable utilities for financial analysis and algorithmic trading, available for **Python and Rust**. Built by [East Empire Trading Company](https://github.com/east-empire-trading-company) for quantitative finance and trading strategy development.

The two are independent implementations of the same formulas, living in one
repository and published separately: `pip install eetc-utils` stays pure Python
with no compiler needed, and `cargo add eetc-utils` is pure Rust. Shared test
vectors in `testdata/vectors.json` are asserted by both test suites, so the two
cannot drift apart unnoticed. Rust specifics, including every place the two APIs
differ on purpose, are in [`src/rust/README.md`](src/rust/README.md).

## Features

### Finance Utilities
- **Quantitative Finance Functions**: Kelly Criterion position sizing, DCF valuation, compound interest
- **GARCH Models**: Advanced volatility forecasting using ARCH library integration
- **OHLC Data Manipulation**: Convert daily data to weekly timeframes, performance calculations

### Options Trading
- **Black-Scholes Pricing**: Calculate option prices for calls and puts
- **Greeks Calculations**: Gamma exposure (GEX) and other option Greeks
- **Volatility Analysis**: Convert option IV to underlying IV, standard distribution functions
- **Strike Range Tools**: Find strike prices within percentage ranges

### API Clients
- **EETC Data Hub Client**: Fetch price data, fundamentals, macroeconomic indicators, and order history
- **EETC Notifications Client**: Send notifications to Telegram, X and email
- **Claude Client**: Simple wrapper around the Anthropic SDK for single- and multi-turn text completions

### Strategy Framework
- **Live Trading**: Abstract base classes for implementing live/paper trading strategies
- **Execution Engine**: Production-ready engine for running trading strategies
- **Backtesting Framework**: Complete backtesting suite with broker simulation, performance metrics, and result persistence

### Structured Logging
- **Cloud Logging JSON**: One JSON line per log record on stdout, with correct severity, `extra` fields and single-line tracebacks
- **Trace IDs**: Optional trace field per call, bound per request or from a custom getter, plus `traceparent` / `X-Cloud-Trace-Context` parsing

## Installation

### Python

```bash
pip install eetc-utils
```

### Rust

```bash
cargo add eetc-utils
```

```toml
[dependencies]
eetc-utils = "0.1"
```

## Quick Start

### Finance Utilities

```python
from eetc_utils.finance import (
    calculate_optimal_leverage_kelly,
    intrinsic_value_using_dcf,
    garch_annualized_volatility,
    convert_daily_ohlc_data_to_weekly,
)
import pandas as pd

# Calculate optimal leverage using Kelly Criterion
price_df = pd.DataFrame(
    {
        "date": pd.date_range("2020-01-01", periods=200),
        "close": [100 + i * 0.5 for i in range(200)],
    }
)

leverage = calculate_optimal_leverage_kelly(
    df=price_df,
    position_type="LONG",
    regime_start_date="2020-01-01",
    fractional_kelly_multiplier=0.5,
    use_garch=False,
)

# DCF valuation
intrinsic_value = intrinsic_value_using_dcf(
    cash_flow=1000000000, growth_years=10, shares=100000000, growth_rate=1.15, beta=1.2
)

# Forecast volatility using GARCH
volatility = garch_annualized_volatility(price_df)

# Convert daily OHLC to weekly
weekly_df = convert_daily_ohlc_data_to_weekly(price_df)
```

### Options Trading

```python
from eetc_utils.options import (
    calculate_option_price_black_scholes,
    find_strikes_in_range,
    GEX,
    calculate_underlying_iv_from_option_iv,
)

# Calculate Black-Scholes option price
call_price = calculate_option_price_black_scholes(
    right="C",
    und_price=100.0,
    strike=105.0,
    rate=0.05,
    tte=0.5,
    implied_vol=0.25,
    pv_dividend=0.0,
)

# Find strike prices within a range
strikes = find_strikes_in_range(range_length_perc=0.1, price=100.0)

# Calculate Gamma Exposure
gex = GEX(oi=1000, gamma=0.05)

# Convert option IV to underlying IV
underlying_iv = calculate_underlying_iv_from_option_iv(
    option_implied_vol=0.20, t=30 / 365
)
```

### EETC Data Hub Client

```python
from eetc_utils.clients.eetc_data import EETCDataClient
import os

# Initialize client (requires EETC_API_KEY environment variable)
client = EETCDataClient(api_key=os.getenv("EETC_API_KEY"))

# Fetch price data (one symbol or a list, batched into few requests)
price_data = client.get_price_data(["AAPL", "MSFT"], from_date="2024-01-01")

# Get fundamentals
fundamentals = client.get_fundamentals(symbol="AAPL")

# Fetch macroeconomic indicators
macro_data = client.get_macro_indicators(indicator="GDP", country="US")
```

### EETC Notifications Manager Client

```python
from eetc_utils.clients.eetc_notifications import EETCNotificationsClient
import os

# Initialize client (requires EETC_API_KEY environment variable)
client = EETCNotificationsClient(api_key=os.getenv("EETC_API_KEY"))

# Send a Telegram HTML message (escape literal <, > and &)
client.send_message_to_telegram(msg="<b>Shorted</b> TSLA x100 at 1312.69.")

# Post plain text on X (max 280 characters)
client.send_post_on_x(msg="Shorted TSLA x100 at 1312.69.")

# Send an HTML email (all recipients see each other)
client.send_email(
    subject="Weekly report",
    body_html="<h1>Report</h1>",
    recipients=["someone@example.com"],
)
```

### Claude Client

```python
from eetc_utils.clients.claude import ClaudeClient
import os

# Initialize client (requires ANTHROPIC_API_KEY environment variable)
client = ClaudeClient(api_key=os.getenv("ANTHROPIC_API_KEY"))

# Send a single-turn prompt
response = client.send_message("What is the capital of France?")

# Send a multi-turn prompt with a system prompt and prior history
response = client.send_message(
    "What's my name?",
    system="You are a helpful assistant.",
    messages=[
        {"role": "user", "content": "My name is Alice."},
        {"role": "assistant", "content": "Nice to meet you, Alice."},
    ],
)
```


### Backtesting Framework

```python
from eetc_utils.strategy.backtesting.strategy import Strategy
from eetc_utils.strategy.backtesting.engine import BacktestEngine
import pandas as pd


class MyStrategy(Strategy):
    def on_start(self, context):
        self.position = 0

    def on_data(self, bar, context):
        # Simple moving average crossover
        if len(self.data) < 20:
            return

        sma_short = self.data["close"].tail(5).mean()
        sma_long = self.data["close"].tail(20).mean()

        if sma_short > sma_long and self.position == 0:
            context["place_order"]("buy", quantity=100)
            self.position = 100
        elif sma_short < sma_long and self.position > 0:
            context["place_order"]("sell", quantity=100)
            self.position = 0

    def on_stop(self, context):
        pass


# Load historical data
data = pd.read_csv("AAPL_historical.csv")

# Run backtest
engine = BacktestEngine(
    strategy=MyStrategy(),
    data=data,
    symbol="AAPL",
    initial_capital=100000,
    commission=0.001,
)

results = engine.run()
print(f"Total Return: {results['total_return']:.2%}")
print(f"Sharpe Ratio: {results['sharpe_ratio']:.2f}")
print(f"Max Drawdown: {results['max_drawdown']:.2%}")
```

### Structured Logging

```python
import logging

from eetc_utils.logging import configure_logging

# Reads LOG_FORMAT (json/text), LOG_LEVEL and GOOGLE_CLOUD_PROJECT
configure_logging()

logger = logging.getLogger(__name__)

# Constant message, variable data in extra fields
logger.info("Result written.", extra={"result.rows": 42, "duration_ms": 120})
```

See [docs/logging.md](docs/logging.md) for the full logging standard, including
trace IDs.

## Documentation

### Module Structure

```
src/python/eetc_utils/
├── finance.py              # Quantitative finance utilities
├── options.py              # Options pricing and Greeks
├── logging.py              # Structured logging for Google Cloud Logging
├── clients/
│   ├── eetc_data.py       # EETC Data Hub API client
│   ├── eetc_notifications.py  # Notifications client
│   └── claude.py          # Claude API client
└── strategy/
    ├── strategy.py         # Live trading strategy base class
    ├── engine.py          # Live trading execution engine
    └── backtesting/
        ├── strategy.py    # Backtesting strategy base class
        ├── engine.py      # Backtesting engine
        ├── broker_sim.py  # Broker simulator
        └── metrics.py     # Performance metrics
```

### Key Functions & Classes

#### Finance Module (`finance.py`)
- `calculate_optimal_leverage_kelly()`: Calculate optimal leverage using Kelly Criterion
- `calculate_position_size_kelly()`: Calculate position size based on Kelly Criterion
- `intrinsic_value_using_dcf()`: Discounted cash flow valuation
- `garch_annualized_volatility()`: GARCH-based volatility forecasting
- `convert_daily_ohlc_data_to_weekly()`: Convert daily OHLC data to weekly timeframes
- `performance_over_time()`: Calculate percentage performance between dates
- `compound_interest()`: Calculate compound interest
- `beta_to_discount_rate()`: Map beta to discount rate for DCF

#### Options Module (`options.py`)
- `calculate_option_price_black_scholes()`: Black-Scholes option pricing for calls and puts
- `find_strikes_in_range()`: Find strike prices within a percentage range
- `GEX()`: Calculate Gamma Exposure for option contracts
- `calculate_underlying_iv_from_option_iv()`: Convert option IV to underlying IV
- `PDF()`: Standard normal probability density function
- `CND()`: Cumulative normal distribution
- `D1()`, `D2()`: Black-Scholes d1 and d2 calculations

#### Logging Module (`logging.py`)
- `configure_logging()`: Install the JSON (or text) stdout handler on the root logger
- `JSONFormatter`: Formatter writing Cloud Logging JSON lines, for custom logging setups
- `extract_trace_id()`: Read the trace ID from `traceparent` / `X-Cloud-Trace-Context` headers

#### API Clients
- **EETCDataClient**: HTTP client for fetching market data and fundamentals
  - `get_price_data()`: Fetch historical price data
  - `get_fundamentals()`: Get company fundamentals
  - `get_macro_indicators()`: Fetch macroeconomic indicators
  - `get_order_history()`: Retrieve order history
- **EETCNotificationsClient**: Send notifications via Telegram, X and email
  - `send_message_to_telegram()`: Send a Telegram HTML message
  - `send_post_on_x()`: Post plain text on X
  - `send_email()`: Send an HTML email
- **ClaudeClient**: Simple wrapper around the Anthropic SDK
  - `send_message()`: Send a single- or multi-turn text prompt to Claude

#### Strategy Framework
- **Live Trading**: `Strategy` (ABC) for implementing live strategies
- **Backtesting**: Simplified `Strategy` class with `on_start()`, `on_data()`, `on_stop()` lifecycle
- **Engines**: Orchestrate strategy execution (live or backtest)
- **BrokerSim**: Simulate order execution with configurable slippage and commission
- **Metrics**: Calculate Sharpe ratio, max drawdown, and other performance statistics

## Development

### Prerequisites
- Python 3.12+
- uv (for dependency management, packaging, and publishing)

### Setup

```bash
# Install system dependencies
sudo apt-get install build-essential

# Install Python dependencies
make install-python-requirements
```

### Code Formatting

```bash
make reformat-python  # Uses ruff format for consistent code style
```

### Testing

```bash
# Run all tests, with coverage
make test-python

# Run specific test file
uv run pytest src/python/tests/test_finance.py
```

### Publishing to PyPI

#### Prerequisites

Create a `.pypirc` file in the project root with your PyPI API tokens:

```ini
[distutils]
index-servers =
  pypi
  testpypi

[testpypi]
repository = https://test.pypi.org/legacy/
username = __token__
password = pypi-YOUR_TEST_PYPI_TOKEN_HERE

[pypi]
repository = https://upload.pypi.org/legacy/
username = __token__
password = pypi-YOUR_PRODUCTION_PYPI_TOKEN_HERE
```

**Note**: The `.pypirc` file is already in `.gitignore` and will not be committed to version control.

To generate API tokens:
- **TestPyPI**: https://test.pypi.org/manage/account/token/
- **Production PyPI**: https://pypi.org/manage/account/token/

#### Publishing Steps

1. Update version in `pyproject.toml`:
   - Increment `version` field in the `[project]` section
   - Update dependencies in `[project.dependencies]` (or
     `[dependency-groups]` for dev tools) if needed

2. Build the package:
   ```bash
   make build-python
   ```

3. Test on PyPI Test:
   ```bash
   make publish-package-on-pypi-test
   ```

4. Publish to production PyPI:
   ```bash
   make publish-package-on-pypi
   ```

The Makefile commands automatically read credentials from `.pypirc` and pass them to `uv publish` via the `UV_PUBLISH_TOKEN` environment variable.

### Publishing to crates.io

The crate is released together with the Python package, under the same version.
Put your crates.io API token (from https://crates.io/settings/tokens, with the
`publish-new` and `publish-update` scopes) alone in a `.crates-io-token` file in the
project root; it is git-ignored like `.pypirc`. Then:

```bash
make publish-crate-on-crates-io-test   # cargo publish --dry-run, no token needed
make publish-crate-on-crates-io        # passes the token as CARGO_REGISTRY_TOKEN
```

## Rust

The Rust crate lives in [`src/rust/`](src/rust/) and covers every module the Python
package does. See [`src/rust/README.md`](src/rust/README.md) for the full module list
and the differences table.

```rust
use eetc_utils::finance::{garch_annualized_volatility, position_size_kelly};
use eetc_utils::options::{BlackScholesInputs, OptionRight, black_scholes_price};

// Kelly position sizing.
let size = position_size_kelly(10_000.0, 0.6, 2.0);

// Black-Scholes, with the inputs named at the call site.
let call = black_scholes_price(&BlackScholesInputs {
    right: OptionRight::Call,
    und_price: 100.0,
    strike: 105.0,
    rate: 0.05,
    tte: 0.5,
    implied_vol: 0.25,
    pv_dividend: 0.0,
});

// GARCH(1,1) annualized volatility forecast.
let volatility = garch_annualized_volatility(&closes)?;
```

Every client and engine ships in two always-compiled forms — async at the module
root, blocking under `blocking`:

```rust
use eetc_utils::clients::eetc_data::{EetcDataClient, PriceQuery, blocking};

// Async.
let prices = EetcDataClient::new(api_key)
    .get_price_data(&["AAPL"], &PriceQuery { from_date: Some("2024-01-01"), ..Default::default() })
    .await?;

// Blocking.
let prices = blocking::EetcDataClient::new(api_key)
    .get_price_data(&["AAPL"], &PriceQuery::default())?;
```

Running the Rust test suite, from the repository root:

```bash
make test-rust      # cargo test
make lint-rust      # clippy, warnings denied
make reformat-rust  # cargo fmt
```

## Configuration

### Environment Variables

Both the Python package and the Rust crate read the same variables.

- `EETC_API_KEY`: API key for EETC Data Hub client (required for data access)
- `ANTHROPIC_API_KEY`: API key for Claude client (required for Claude API access)
- `LOG_FORMAT`: `json` (default) or `text` for readable local output, read by `configure_logging()`
- `LOG_LEVEL`: `debug`, `info` (default), `warning` or `error`, read by `configure_logging()`
- `GOOGLE_CLOUD_PROJECT`: Project ID for the Cloud Logging trace field (optional)

In Rust these are read by `ClaudeClient::from_env()`, `Engine::from_env()` and
`logging::configure_logging()`; the clients otherwise take their key as an
argument, as they do in Python.

## Contributing

Contributions are welcome! Please ensure:
- Code follows the project's style guide (enforced by `ruff format`)
- All tests pass before submitting PR
- New features include appropriate tests
- Documentation is updated for API changes

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

## Authors

- **East Empire Trading Company** - [eastempiretradingcompany2019@gmail.com](mailto:eastempiretradingcompany2019@gmail.com)
- **Stefan Delic** - [einfach.jung1@gmail.com](mailto:einfach.jung1@gmail.com)
- **Milos Dovedan** - [dovedanmilosh@gmail.com](mailto:dovedanmilosh@gmail.com)

## Links

- **Homepage**: [https://github.com/east-empire-trading-company/eetc-utils](https://github.com/east-empire-trading-company/eetc-utils)
- **PyPI**: [https://pypi.org/project/eetc-utils/](https://pypi.org/project/eetc-utils/)
- **crates.io**: [https://crates.io/crates/eetc-utils](https://crates.io/crates/eetc-utils)
- **Bug Tracker**: [https://github.com/east-empire-trading-company/eetc-utils/issues](https://github.com/east-empire-trading-company/eetc-utils/issues)

## Support

For questions, issues, or feature requests, please [open an issue](https://github.com/east-empire-trading-company/eetc-utils/issues) on GitHub.