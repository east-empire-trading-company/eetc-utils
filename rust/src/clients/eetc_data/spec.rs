//! Request building for every EETC Data Hub endpoint.
//!
//! These are pure functions, so each endpoint's URL, parameters and batching
//! are testable without sending anything.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::clients::request::{RequestSpec, optional_params};

/// Max number of symbols the `/price/` endpoint accepts per request.
pub const PRICE_BATCH_SIZE: usize = 500;

/// The live EETC Data Hub.
pub(crate) const DEFAULT_BASE_URL: &str = "https://eetc-data-hub-148296566920.us-east1.run.app/api";

/// Requests for price data, one per batch of [`PRICE_BATCH_SIZE`] symbols.
///
/// Symbols are de-duplicated and sorted, then fetched in batches, since a
/// request costs about the same in BigQuery whether it reads one symbol or
/// hundreds.
pub(crate) fn price_data(base_url: &str, symbols: &[&str], query: &PriceQuery) -> Vec<RequestSpec> {
    let unique: BTreeSet<&str> = symbols.iter().copied().collect();
    let ordered: Vec<&str> = unique.into_iter().collect();
    let shared = optional_params(&[
        ("date", query.date.map(str::to_owned)),
        ("from_date", query.from_date.map(str::to_owned)),
        ("to_date", query.to_date.map(str::to_owned)),
    ]);

    ordered
        .chunks(PRICE_BATCH_SIZE)
        .map(|batch| {
            let mut params = shared.clone();
            params.push(("symbols".to_owned(), batch.join(",")));

            RequestSpec::get(format!("{base_url}/price/"), params)
        })
        .collect()
}

/// Request for fundamentals data.
pub(crate) fn fundamentals_data(
    base_url: &str,
    symbol: &str,
    query: &FundamentalsQuery,
) -> RequestSpec {
    let mut params = vec![
        ("symbol".to_owned(), symbol.to_owned()),
        ("frequency".to_owned(), query.frequency.to_owned()),
    ];
    params.extend(optional_params(&[
        ("name", query.name.map(str::to_owned)),
        ("year", query.year.map(|y| y.to_string())),
    ]));

    RequestSpec::get(format!("{base_url}/fundamentals/"), params)
}

/// Request for macroeconomic indicator data.
pub(crate) fn indicator_data(base_url: &str, name: &str, query: &IndicatorQuery) -> RequestSpec {
    let mut params = vec![("name".to_owned(), name.to_owned())];
    params.extend(optional_params(&[
        ("frequency", query.frequency.map(str::to_owned)),
        ("from_date", query.from_date.map(str::to_owned)),
        ("to_date", query.to_date.map(str::to_owned)),
    ]));

    RequestSpec::get(format!("{base_url}/indicators/"), params)
}

/// Request for the list of supported indicators, grouped by frequency.
pub(crate) fn indicators(base_url: &str) -> RequestSpec {
    RequestSpec::get(format!("{base_url}/indicators/names/"), Vec::new())
}

/// Request for the list of supported companies.
pub(crate) fn companies(base_url: &str, index: Option<&str>) -> RequestSpec {
    RequestSpec::get(
        format!("{base_url}/companies/"),
        optional_params(&[("index", index.map(str::to_owned))]),
    )
}

/// The date filters the price endpoint accepts.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::eetc_data::PriceQuery;
///
/// let query = PriceQuery { from_date: Some("2024-01-01"), ..PriceQuery::default() };
/// assert_eq!(query.date, None);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PriceQuery<'a> {
    /// A single date, `yyyy-mm-dd`.
    pub date: Option<&'a str>,
    /// Earliest date, `yyyy-mm-dd`.
    pub from_date: Option<&'a str>,
    /// Latest date, `yyyy-mm-dd`.
    pub to_date: Option<&'a str>,
}

/// The filters the fundamentals endpoint accepts.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::eetc_data::FundamentalsQuery;
///
/// let query = FundamentalsQuery::default();
/// assert_eq!(query.frequency, "Quarterly");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FundamentalsQuery<'a> {
    /// `Yearly` or `Quarterly`.
    pub frequency: &'a str,
    /// Name of the instrument or company to filter by.
    pub name: Option<&'a str>,
    /// A specific fiscal year to filter by.
    pub year: Option<i64>,
}

impl Default for FundamentalsQuery<'_> {
    fn default() -> Self {
        Self {
            frequency: "Quarterly",
            name: None,
            year: None,
        }
    }
}

/// The filters the indicators endpoint accepts.
///
/// # Examples
///
/// ```
/// use eetc_utils::clients::eetc_data::IndicatorQuery;
///
/// let query = IndicatorQuery { frequency: Some("Monthly"), ..IndicatorQuery::default() };
/// assert_eq!(query.from_date, None);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndicatorQuery<'a> {
    /// `Yearly`, `Quarterly`, `Monthly`, `Weekly` or `Daily`.
    pub frequency: Option<&'a str>,
    /// Earliest date, `yyyy-mm-dd`.
    pub from_date: Option<&'a str>,
    /// Latest date, `yyyy-mm-dd`.
    pub to_date: Option<&'a str>,
}

/// The filters [`orders`] accepts, all optional and combinable.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OrderFilters<'a> {
    /// Unique identifier of the order.
    pub order_id: Option<&'a str>,
    /// Type of asset, such as `EQUITY` or `OPTION`.
    pub asset_type: Option<&'a str>,
    /// Order action, `BUY` or `SELL`.
    pub action: Option<&'a str>,
    /// Ticker symbol of the instrument.
    pub symbol: Option<&'a str>,
    /// Strike price, for options.
    pub strike: Option<f64>,
    /// Option right, `CALL` or `PUT`.
    pub right: Option<&'a str>,
    /// Currency of the trade.
    pub currency: Option<&'a str>,
    /// Exchange the order was placed on.
    pub exchange: Option<&'a str>,
    /// Strategy name associated with the order.
    pub strategy: Option<&'a str>,
    /// Broker handling the order.
    pub broker: Option<&'a str>,
    /// Identifier of the related position.
    pub position_id: Option<&'a str>,
}

/// Request for order records.
pub(crate) fn orders(base_url: &str, filters: &OrderFilters) -> RequestSpec {
    let params = optional_params(&[
        ("order_id", filters.order_id.map(str::to_owned)),
        ("asset_type", filters.asset_type.map(str::to_owned)),
        ("action", filters.action.map(str::to_owned)),
        ("symbol", filters.symbol.map(str::to_owned)),
        ("strike", filters.strike.map(|v| v.to_string())),
        ("right", filters.right.map(str::to_owned)),
        ("currency", filters.currency.map(str::to_owned)),
        ("exchange", filters.exchange.map(str::to_owned)),
        ("strategy", filters.strategy.map(str::to_owned)),
        ("broker", filters.broker.map(str::to_owned)),
        ("position_id", filters.position_id.map(str::to_owned)),
    ]);

    RequestSpec::get(format!("{base_url}/orders/"), params)
}

/// Request for RogueTrader signals.
pub(crate) fn roguetrader_signals(
    base_url: &str,
    date: Option<&str>,
    symbol: Option<&str>,
) -> RequestSpec {
    let params = optional_params(&[
        ("date", date.map(str::to_owned)),
        ("symbol", symbol.map(str::to_owned)),
    ]);

    RequestSpec::get(format!("{base_url}/roguetrader-signals/"), params)
}

/// Request that writes `records` to `path`.
pub(crate) fn save(base_url: &str, path: &str, records: &[Value]) -> RequestSpec {
    RequestSpec::post(
        format!("{base_url}/{path}/"),
        Value::Array(records.to_vec()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://hub.example/api";

    #[test]
    fn price_data_sorts_and_deduplicates_symbols() {
        let specs = price_data(BASE, &["MSFT", "AAPL", "MSFT"], &PriceQuery::default());

        assert_eq!(specs.len(), 1);
        assert_eq!(
            specs[0].params,
            vec![("symbols".to_owned(), "AAPL,MSFT".to_owned())]
        );
    }

    #[test]
    fn price_data_batches_above_the_limit() {
        let symbols: Vec<String> = (0..PRICE_BATCH_SIZE + 1)
            .map(|i| format!("S{i:04}"))
            .collect();
        let borrowed: Vec<&str> = symbols.iter().map(String::as_str).collect();

        let specs = price_data(
            BASE,
            &borrowed,
            &PriceQuery {
                from_date: Some("2024-01-01"),
                ..PriceQuery::default()
            },
        );

        assert_eq!(specs.len(), 2);
        assert_eq!(
            specs[0].params[1].1.split(',').count(),
            PRICE_BATCH_SIZE,
            "first batch is full"
        );
        assert_eq!(specs[1].params[1].1.split(',').count(), 1, "remainder");
        // The shared filters ride along on every batch.
        for spec in &specs {
            assert_eq!(
                spec.params[0],
                ("from_date".to_owned(), "2024-01-01".to_owned())
            );
        }
    }

    #[test]
    fn price_data_returns_no_requests_for_no_symbols() {
        let specs = price_data(BASE, &[], &PriceQuery::default());

        assert!(specs.is_empty(), "got {specs:?}");
    }

    #[test]
    fn orders_sends_only_the_filters_that_were_set() {
        let filters = OrderFilters {
            symbol: Some("AAPL"),
            strike: Some(150.0),
            ..OrderFilters::default()
        };

        let spec = orders(BASE, &filters);

        assert_eq!(spec.url, "https://hub.example/api/orders/");
        assert_eq!(
            spec.params,
            vec![
                ("symbol".to_owned(), "AAPL".to_owned()),
                ("strike".to_owned(), "150".to_owned()),
            ]
        );
    }
}
