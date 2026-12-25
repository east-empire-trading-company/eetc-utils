//! The blocking EETC Data Hub client.
//!
//! Identical to [`super::EetcDataClient`] without `await`. Both are always
//! compiled and build their requests with the same [`super::spec`] functions.
//!
//! Like any blocking reqwest client, calling these from inside an async runtime
//! panics; an async caller wants [`super::EetcDataClient`] instead.
//!
//! # Examples
//!
//! ```no_run
//! use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
//! use eetc_utils::clients::eetc_data::PriceQuery;
//!
//! # fn example() -> Result<(), eetc_utils::Error> {
//! let client = EetcDataClient::new("your-api-key");
//! let prices = client.get_price_data(&["AAPL"], &PriceQuery::default())?;
//! println!("{prices}");
//! # Ok(())
//! # }
//! ```

use std::collections::BTreeMap;

use polars::prelude::DataFrame;
use serde_json::Value;

use crate::clients::eetc_data::{API_KEY_HEADER, spec};
use crate::clients::request::{self, Method, RequestSpec};
use crate::error::{Error, Result};

pub use crate::clients::eetc_data::spec::{
    FundamentalsQuery, IndicatorQuery, OrderFilters, PriceQuery,
};

/// A blocking client for the EETC Data Hub API.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
///
/// let client = EetcDataClient::with_base_url("key", "http://localhost:8000/api");
/// assert_eq!(client.base_url(), "http://localhost:8000/api");
/// ```
#[derive(Debug, Clone)]
pub struct EetcDataClient {
    api_key: String,
    base_url: String,
    http: reqwest::blocking::Client,
}

impl EetcDataClient {
    /// Creates a client pointing at the live Data Hub.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    ///
    /// let client = EetcDataClient::with_base_url("key", "http://localhost:8000/api");
    /// assert_eq!(client.base_url(), "http://localhost:8000/api");
    /// ```
    pub fn with_base_url(api_key: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: base_url.into(),
            http: reqwest::blocking::Client::new(),
        }
    }

    /// Returns the base URL this client sends to.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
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
    fn send(&self, spec: &RequestSpec) -> Result<Value> {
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

        let response = builder.header(API_KEY_HEADER, &self.api_key).send()?;
        let status = response.status().as_u16();

        if !spec.accepted.contains(&status) {
            let body = response.text().unwrap_or_default();
            return Err(Error::Status {
                status,
                url: spec.url.clone(),
                body,
            });
        }

        if response.content_length() == Some(0) {
            return Ok(Value::Null);
        }

        let text = response.text()?;
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }

        Ok(serde_json::from_str(&text)?)
    }

    /// Collects the records of every batched request in `specs`.
    fn collect_rows(&self, specs: &[RequestSpec]) -> Result<Vec<Value>> {
        let mut records = Vec::new();
        for spec in specs {
            records.extend(request::rows(&self.send(spec)?)?);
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::PriceQuery;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let prices = client.get_price_data(&["AAPL", "MSFT"], &PriceQuery::default())?;
    /// # let _ = prices;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_price_data(&self, symbols: &[&str], query: &PriceQuery<'_>) -> Result<DataFrame> {
        let records = self.get_price_data_as_json(symbols, query)?;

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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::PriceQuery;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_price_data_as_json(&["AAPL"], &PriceQuery::default())?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_price_data_as_json(
        &self,
        symbols: &[&str],
        query: &PriceQuery<'_>,
    ) -> Result<Vec<Value>> {
        self.collect_rows(&spec::price_data(&self.base_url, symbols, query))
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::FundamentalsQuery;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let data = client.get_fundamentals_data("AAPL", &FundamentalsQuery::default())?;
    /// # let _ = data;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_fundamentals_data(
        &self,
        symbol: &str,
        query: &FundamentalsQuery<'_>,
    ) -> Result<DataFrame> {
        let records = self.get_fundamentals_data_as_json(symbol, query)?;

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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::FundamentalsQuery;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_fundamentals_data_as_json("AAPL", &FundamentalsQuery::default())?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_fundamentals_data_as_json(
        &self,
        symbol: &str,
        query: &FundamentalsQuery<'_>,
    ) -> Result<Vec<Value>> {
        let spec = spec::fundamentals_data(&self.base_url, symbol, query);

        request::rows(&self.send(&spec)?)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::IndicatorQuery;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let gdp = client.get_indicator_data("GDP", &IndicatorQuery::default())?;
    /// # let _ = gdp;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_indicator_data(&self, name: &str, query: &IndicatorQuery<'_>) -> Result<DataFrame> {
        let records = self.get_indicator_data_as_json(name, query)?;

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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::IndicatorQuery;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_indicator_data_as_json("CPI", &IndicatorQuery::default())?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_indicator_data_as_json(
        &self,
        name: &str,
        query: &IndicatorQuery<'_>,
    ) -> Result<Vec<Value>> {
        let spec = spec::indicator_data(&self.base_url, name, query);

        request::rows(&self.send(&spec)?)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let names = client.get_indicators()?;
    /// # let _ = names;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_indicators(&self) -> Result<BTreeMap<String, Vec<String>>> {
        let body = self.send(&spec::indicators(&self.base_url))?;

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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let companies = client.get_companies(Some("SP500"))?;
    /// # let _ = companies;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_companies(&self, index: Option<&str>) -> Result<Value> {
        self.send(&spec::companies(&self.base_url, index))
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::OrderFilters;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let orders = client
    ///     .get_orders(&OrderFilters { symbol: Some("AAPL"), ..Default::default() })
    ///     ?;
    /// # let _ = orders;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_orders(&self, filters: &OrderFilters<'_>) -> Result<DataFrame> {
        let records = self.get_orders_as_json(filters)?;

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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use eetc_utils::clients::eetc_data::OrderFilters;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_orders_as_json(&OrderFilters::default())?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_orders_as_json(&self, filters: &OrderFilters<'_>) -> Result<Vec<Value>> {
        let spec = spec::orders(&self.base_url, filters);

        request::rows(&self.send(&spec)?)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let signals = client.get_roguetrader_signals(None, Some("SPY"))?;
    /// # let _ = signals;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_roguetrader_signals(
        &self,
        date: Option<&str>,
        symbol: Option<&str>,
    ) -> Result<DataFrame> {
        let records = self.get_roguetrader_signals_as_json(date, symbol)?;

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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// let rows = client.get_roguetrader_signals_as_json(Some("2024-01-15"), None)?;
    /// # let _ = rows;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_roguetrader_signals_as_json(
        &self,
        date: Option<&str>,
        symbol: Option<&str>,
    ) -> Result<Vec<Value>> {
        let spec = spec::roguetrader_signals(&self.base_url, date, symbol);

        request::rows(&self.send(&spec)?)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_orders(&[json!({"order_id": "123", "symbol": "AAPL"})])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn save_orders(&self, orders: &[Value]) -> Result<()> {
        self.write("orders", orders)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_roguetrader_signals(&[json!({"date": "2024-01-15", "symbol": "SPY"})])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn save_roguetrader_signals(&self, signals: &[Value]) -> Result<()> {
        self.write("roguetrader-signals", signals)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_realtime_bars(&[json!({"symbol": "SPY", "time": 1_700_000_000})])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn save_realtime_bars(&self, bars: &[Value]) -> Result<()> {
        self.write("realtime-bars", bars)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_touch_events(&[json!({"touch_id": "t1", "version": 1})])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn save_touch_events(&self, events: &[Value]) -> Result<()> {
        self.write("touch-events", events)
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
    /// use eetc_utils::clients::eetc_data::blocking::EetcDataClient;
    /// use serde_json::json;
    ///
    /// # fn example() -> Result<(), eetc_utils::Error> {
    /// let client = EetcDataClient::new("your-api-key");
    /// client.save_gex_snapshots(&[json!({"session_date": "2024-01-15", "symbol": "SPY"})])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn save_gex_snapshots(&self, snapshots: &[Value]) -> Result<()> {
        self.write("gex-snapshots", snapshots)
    }

    /// POSTs `records` to `path`, discarding the echoed body.
    fn write(&self, path: &str, records: &[Value]) -> Result<()> {
        self.send(&spec::save(&self.base_url, path, records))?;

        Ok(())
    }
}
