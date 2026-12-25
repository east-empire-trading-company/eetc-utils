//! EETC Data Hub reads and writes.
//!
//! [`EetcDataClient`] is async; [`blocking::EetcDataClient`] is the same API
//! without `await`. Both build their requests with the same [`spec`] functions,
//! so an endpoint is described in one place.
//!
//! Reads come in pairs: the plain method shapes the response into a
//! [`DataFrame`], and the `_as_json` sibling returns the records untouched, as
//! the Python clients' `as_json=True` does.
//!
//! # Examples
//!
//! ```no_run
//! use eetc_utils::clients::eetc_data::{EetcDataClient, PriceQuery};
//!
//! # async fn example() -> Result<(), eetc_utils::Error> {
//! let client = EetcDataClient::new("your-api-key");
//! let prices = client
//!     .get_price_data(&["AAPL"], &PriceQuery { from_date: Some("2024-01-01"), ..Default::default() })
//!     .await?;
//! println!("{prices}");
//! # Ok(())
//! # }
//! ```

pub mod blocking;
pub mod spec;

use std::collections::BTreeMap;

use polars::prelude::DataFrame;
use serde_json::Value;

use crate::clients::request::{self, Method, RequestSpec};
use crate::error::{Error, Result};

pub use crate::clients::eetc_data::spec::{
    FundamentalsQuery, IndicatorQuery, OrderFilters, PRICE_BATCH_SIZE, PriceQuery,
};

/// The header the Data Hub authenticates with.
pub(crate) const API_KEY_HEADER: &str = "EETC-API-Key";

/// An async client for the EETC Data Hub API.
///
/// # Examples
///
/// ```no_run
/// use eetc_utils::clients::eetc_data::EetcDataClient;
///
/// let client = EetcDataClient::new("your-api-key");
/// assert_eq!(client.base_url(), eetc_utils::clients::eetc_data::default_base_url());
/// ```
#[derive(Debug, Clone)]
pub struct EetcDataClient {
    api_key: String,
    base_url: String,
    http: reqwest::Client,
}

/// Returns the URL of the live EETC Data Hub.
///
/// # Examples
///
/// ```
/// assert!(eetc_utils::clients::eetc_data::default_base_url().ends_with("/api"));
/// ```
pub fn default_base_url() -> &'static str {
    spec::DEFAULT_BASE_URL
}

impl EetcDataClient {
    /// Creates a client pointing at the live Data Hub.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    ///
    /// let client = EetcDataClient::new("your-api-key");
    /// # let _ = client;
    /// ```
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::with_base_url(api_key, spec::DEFAULT_BASE_URL)
    }

    /// Creates a client pointing at `base_url`, for tests and staging.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    ///
    /// let client = EetcDataClient::with_base_url("key", "http://localhost:8000/api");
    /// assert_eq!(client.base_url(), "http://localhost:8000/api");
    /// ```
    pub fn with_base_url(api_key: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: base_url.into(),
            http: reqwest::Client::new(),
        }
    }

    /// Returns the base URL this client sends to.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    ///
    /// assert_eq!(
    ///     EetcDataClient::with_base_url("k", "http://x/api").base_url(),
    ///     "http://x/api",
    /// );
    /// ```
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Sends one request and returns its JSON body.
    async fn send(&self, spec: &RequestSpec) -> Result<Value> {
        let builder = match spec.method {
            Method::Get => self.http.get(&spec.url).query(&spec.params),
            Method::Post => {
                let builder = self.http.post(&spec.url).header(
                    reqwest::header::CONTENT_TYPE,
                    reqwest::header::HeaderValue::from_static("application/json"),
                );
                match &spec.body {
                    Some(body) => builder.json(body),
                    None => builder,
                }
            }
        };

        let response = builder.header(API_KEY_HEADER, &self.api_key).send().await?;
        let status = response.status().as_u16();

        if !spec.accepted.contains(&status) {
            let body = response.text().await.unwrap_or_default();
            return Err(Error::Status {
                status,
                url: spec.url.clone(),
                body,
            });
        }

        if response.content_length() == Some(0) {
            return Ok(Value::Null);
        }

        let text = response.text().await?;
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }

        Ok(serde_json::from_str(&text)?)
    }

    /// Collects the records of every batched request in `specs`.
    async fn collect_rows(&self, specs: &[RequestSpec]) -> Result<Vec<Value>> {
        let mut records = Vec::new();
        for spec in specs {
            records.extend(request::rows(&self.send(spec).await?)?);
        }

        Ok(records)
    }

    /// Gets historical price data for one or more symbols, as a DataFrame
    /// sorted by symbol and date.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, PriceQuery};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let prices = client.get_price_data(&["AAPL", "MSFT"], &PriceQuery::default()).await?;
    /// # let _ = prices;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_price_data(
        &self,
        symbols: &[&str],
        query: &PriceQuery<'_>,
    ) -> Result<DataFrame> {
        let records = self.get_price_data_as_json(symbols, query).await?;

        request::sorted_by(request::to_dataframe(&records)?, &["symbol", "date"])
    }

    /// Gets historical price data as the raw JSON records.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, PriceQuery};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_price_data_as_json(&["AAPL"], &PriceQuery::default()).await?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_price_data_as_json(
        &self,
        symbols: &[&str],
        query: &PriceQuery<'_>,
    ) -> Result<Vec<Value>> {
        self.collect_rows(&spec::price_data(&self.base_url, symbols, query))
            .await
    }

    /// Gets historical fundamentals data as a DataFrame.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, FundamentalsQuery};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let data = client.get_fundamentals_data("AAPL", &FundamentalsQuery::default()).await?;
    /// # let _ = data;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_fundamentals_data(
        &self,
        symbol: &str,
        query: &FundamentalsQuery<'_>,
    ) -> Result<DataFrame> {
        let records = self.get_fundamentals_data_as_json(symbol, query).await?;

        request::to_dataframe(&records)
    }

    /// Gets historical fundamentals data as the raw JSON records.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, FundamentalsQuery};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_fundamentals_data_as_json("AAPL", &FundamentalsQuery::default()).await?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_fundamentals_data_as_json(
        &self,
        symbol: &str,
        query: &FundamentalsQuery<'_>,
    ) -> Result<Vec<Value>> {
        let spec = spec::fundamentals_data(&self.base_url, symbol, query);

        request::rows(&self.send(&spec).await?)
    }

    /// Gets macroeconomic indicator data as a DataFrame sorted by date.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, IndicatorQuery};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let gdp = client.get_indicator_data("GDP", &IndicatorQuery::default()).await?;
    /// # let _ = gdp;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_indicator_data(
        &self,
        name: &str,
        query: &IndicatorQuery<'_>,
    ) -> Result<DataFrame> {
        let records = self.get_indicator_data_as_json(name, query).await?;

        request::sorted_by(request::to_dataframe(&records)?, &["date"])
    }

    /// Gets macroeconomic indicator data as the raw JSON records.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, IndicatorQuery};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_indicator_data_as_json("CPI", &IndicatorQuery::default()).await?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_indicator_data_as_json(
        &self,
        name: &str,
        query: &IndicatorQuery<'_>,
    ) -> Result<Vec<Value>> {
        let spec = spec::indicator_data(&self.base_url, name, query);

        request::rows(&self.send(&spec).await?)
    }

    /// Gets the supported macroeconomic indicators, grouped by frequency.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let names = client.get_indicators().await?;
    /// # let _ = names;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_indicators(&self) -> Result<BTreeMap<String, Vec<String>>> {
        let body = self.send(&spec::indicators(&self.base_url)).await?;

        Ok(serde_json::from_value(body)?)
    }

    /// Gets the supported companies, optionally filtered by index.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let companies = client.get_companies(Some("SP500")).await?;
    /// # let _ = companies;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_companies(&self, index: Option<&str>) -> Result<Value> {
        self.send(&spec::companies(&self.base_url, index)).await
    }

    /// Gets order records as a DataFrame.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, OrderFilters};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let orders = client
    ///     .get_orders(&OrderFilters { symbol: Some("AAPL"), ..Default::default() })
    ///     .await?;
    /// # let _ = orders;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_orders(&self, filters: &OrderFilters<'_>) -> Result<DataFrame> {
        let records = self.get_orders_as_json(filters).await?;

        request::to_dataframe(&records)
    }

    /// Gets order records as the raw JSON records.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::{EetcDataClient, OrderFilters};
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_orders_as_json(&OrderFilters::default()).await?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_orders_as_json(&self, filters: &OrderFilters<'_>) -> Result<Vec<Value>> {
        let spec = spec::orders(&self.base_url, filters);

        request::rows(&self.send(&spec).await?)
    }

    /// Gets RogueTrader signals as a DataFrame.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let signals = client.get_roguetrader_signals(None, Some("SPY")).await?;
    /// # let _ = signals;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_roguetrader_signals(
        &self,
        date: Option<&str>,
        symbol: Option<&str>,
    ) -> Result<DataFrame> {
        let records = self.get_roguetrader_signals_as_json(date, symbol).await?;

        request::to_dataframe(&records)
    }

    /// Gets RogueTrader signals as the raw JSON records.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] if the Data Hub answers with anything but 200.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_roguetrader_signals_as_json(Some("2024-01-15"), None).await?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_roguetrader_signals_as_json(
        &self,
        date: Option<&str>,
        symbol: Option<&str>,
    ) -> Result<Vec<Value>> {
        let spec = spec::roguetrader_signals(&self.base_url, date, symbol);

        request::rows(&self.send(&spec).await?)
    }

    /// Saves one or more orders.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] unless the Data Hub answers 200 or 201.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_orders(&[json!({"order_id": "123", "symbol": "AAPL"})]).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn save_orders(&self, orders: &[Value]) -> Result<()> {
        self.write("orders", orders).await
    }

    /// Saves one or more RogueTrader signals.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] unless the Data Hub answers 200 or 201.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_roguetrader_signals(&[json!({"date": "2024-01-15", "symbol": "SPY"})]).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn save_roguetrader_signals(&self, signals: &[Value]) -> Result<()> {
        self.write("roguetrader-signals", signals).await
    }

    /// Saves one or more real-time bars.
    ///
    /// Bars are stored as they are sent: the hub neither fills an interval that
    /// has no bar nor removes a bar it was sent twice.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] unless the Data Hub answers 200 or 201.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_realtime_bars(&[json!({"symbol": "SPY", "time": 1_700_000_000})]).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn save_realtime_bars(&self, bars: &[Value]) -> Result<()> {
        self.write("realtime-bars", bars).await
    }

    /// Saves one or more RogueTrader touch events.
    ///
    /// The hub appends every event it is sent: an event sent again with a
    /// higher version is a new row, and the latest version per `touch_id` is
    /// the one to read.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] unless the Data Hub answers 200 or 201.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_touch_events(&[json!({"touch_id": "t1", "version": 1})]).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn save_touch_events(&self, events: &[Value]) -> Result<()> {
        self.write("touch-events", events).await
    }

    /// Saves one or more RogueTrader GEX snapshots.
    ///
    /// The hub appends every snapshot it is sent, so a session's series is its
    /// rows in time order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Status`] unless the Data Hub answers 200 or 201.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use eetc_utils::clients::eetc_data::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # async fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_gex_snapshots(&[json!({"session_date": "2024-01-15", "symbol": "SPY"})]).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn save_gex_snapshots(&self, snapshots: &[Value]) -> Result<()> {
        self.write("gex-snapshots", snapshots).await
    }

    /// POSTs `records` to `path`, discarding the echoed body.
    async fn write(&self, path: &str, records: &[Value]) -> Result<()> {
        self.send(&spec::save(&self.base_url, path, records))
            .await?;

        Ok(())
    }
}
