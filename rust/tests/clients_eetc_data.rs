//! EETC Data Hub client tests, against a local mock server.
//!
//! These assert the request as well as the parsed result: the URL, the query
//! parameters and the `EETC-API-Key` header. No test reaches the real hub.

use eetc_utils::clients::eetc_data::spec::PRICE_BATCH_SIZE;
use eetc_utils::clients::eetc_data::{
    EetcDataClient, FundamentalsQuery, OrderFilters, PriceQuery, blocking,
};
use httpmock::prelude::*;
use serde_json::json;

const API_KEY: &str = "test-api-key-123";

/// The two price rows the Python test fixtures use.
fn price_rows() -> serde_json::Value {
    json!([
        {"symbol": "AAPL", "date": "2024-01-02", "open": 183.0, "high": 188.0,
         "low": 182.0, "close": 186.0, "volume": 52000000},
        {"symbol": "AAPL", "date": "2024-01-01", "open": 180.0, "high": 185.0,
         "low": 179.0, "close": 183.0, "volume": 50000000},
    ])
}

fn client_for(server: &MockServer) -> blocking::EetcDataClient {
    blocking::EetcDataClient::with_base_url(API_KEY, format!("{}/api", server.base_url()))
}

#[test]
fn get_price_data_sends_the_key_and_filters_and_sorts_the_result() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/api/price/")
            .header("EETC-API-Key", API_KEY)
            .query_param("symbols", "AAPL")
            .query_param("from_date", "2024-01-01")
            .query_param("to_date", "2024-01-31");
        then.status(200).json_body(price_rows());
    });

    let frame = client_for(&server)
        .get_price_data(
            &["AAPL"],
            &PriceQuery {
                from_date: Some("2024-01-01"),
                to_date: Some("2024-01-31"),
                ..PriceQuery::default()
            },
        )
        .expect("the request succeeds");

    mock.assert();
    assert_eq!(frame.height(), 2);
    let dates: Vec<Option<&str>> = frame
        .column("date")
        .expect("date column")
        .str()
        .expect("string dtype")
        .iter()
        .collect();
    // Sorted by symbol then date, as the Python client sorts.
    assert_eq!(dates, vec![Some("2024-01-01"), Some("2024-01-02")]);
}

#[test]
fn get_price_data_omits_filters_that_were_not_set() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/api/price/")
            .query_param_exists("symbols")
            .is_true(|req| {
                // Only `symbols` is sent when no date filter is supplied.
                req.query_params().len() == 1
            });
        then.status(200).json_body(json!([]));
    });

    let frame = client_for(&server)
        .get_price_data(&["AAPL"], &PriceQuery::default())
        .expect("the request succeeds");

    mock.assert();
    assert_eq!(frame.height(), 0, "an empty response gives an empty frame");
}

#[test]
fn get_price_data_batches_symbols_over_the_limit() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET).path("/api/price/");
        then.status(200).json_body(json!([]));
    });
    let symbols: Vec<String> = (0..PRICE_BATCH_SIZE + 1)
        .map(|i| format!("S{i:04}"))
        .collect();
    let borrowed: Vec<&str> = symbols.iter().map(String::as_str).collect();

    client_for(&server)
        .get_price_data(&borrowed, &PriceQuery::default())
        .expect("the request succeeds");

    assert_eq!(
        mock.calls(),
        2,
        "501 symbols is two requests of at most 500"
    );
}

#[test]
fn get_price_data_errors_rather_than_returning_an_empty_frame() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/api/price/");
        then.status(500).body("upstream exploded");
    });

    let result = client_for(&server).get_price_data(&["AAPL"], &PriceQuery::default());

    match result {
        Err(eetc_utils::Error::Status { status, body, .. }) => {
            assert_eq!(status, 500);
            assert!(body.contains("upstream exploded"), "body was {body}");
        }
        other => panic!("a non-200 must be an error, got {other:?}"),
    }
}

#[test]
fn get_fundamentals_data_sends_symbol_and_frequency() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/api/fundamentals/")
            .header("EETC-API-Key", API_KEY)
            .query_param("symbol", "AAPL")
            .query_param("frequency", "Yearly")
            .query_param("year", "2023");
        then.status(200).json_body(json!([
            {"symbol": "AAPL", "name": "Apple Inc.", "fiscal_year": 2023, "revenue": 89_498_000_000_i64}
        ]));
    });

    let frame = client_for(&server)
        .get_fundamentals_data(
            "AAPL",
            &FundamentalsQuery {
                frequency: "Yearly",
                year: Some(2023),
                ..FundamentalsQuery::default()
            },
        )
        .expect("the request succeeds");

    mock.assert();
    assert_eq!(frame.height(), 1);
}

#[test]
fn get_indicators_parses_the_frequency_map() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/api/indicators/names/")
            .header("EETC-API-Key", API_KEY);
        then.status(200).json_body(json!({
            "Quarterly": ["GDP", "Unemployment Rate"],
            "Monthly": ["CPI", "Inflation Rate"],
        }));
    });

    let names = client_for(&server)
        .get_indicators()
        .expect("the request succeeds");

    mock.assert();
    assert_eq!(
        names.get("Quarterly").map(Vec::as_slice),
        Some(["GDP".to_owned(), "Unemployment Rate".to_owned()].as_slice())
    );
    assert_eq!(names.len(), 2);
}

#[test]
fn get_orders_sends_only_the_filters_that_were_set() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/api/orders/")
            .query_param("symbol", "AAPL")
            .is_true(|req| req.query_params().len() == 1);
        then.status(200)
            .json_body(json!([{"order_id": "order_123", "symbol": "AAPL"}]));
    });

    let frame = client_for(&server)
        .get_orders(&OrderFilters {
            symbol: Some("AAPL"),
            ..OrderFilters::default()
        })
        .expect("the request succeeds");

    mock.assert();
    assert_eq!(frame.height(), 1);
}

#[test]
fn save_orders_posts_the_records_and_accepts_201() {
    let server = MockServer::start();
    let order = json!({
        "order_id": "123", "asset_type": "OPTION", "action": "BUY", "symbol": "AAPL",
        "size": 10, "price": 120.5,
    });
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/api/orders/")
            .header("EETC-API-Key", API_KEY)
            .header("content-type", "application/json")
            .json_body(json!([order]));
        then.status(201);
    });

    client_for(&server)
        .save_orders(std::slice::from_ref(&order))
        .expect("the write succeeds");

    mock.assert();
}

#[test]
fn save_realtime_bars_errors_on_a_rejected_status() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(POST).path("/api/realtime-bars/");
        then.status(422).body("bad bar");
    });

    let result = client_for(&server).save_realtime_bars(&[json!({"symbol": "SPY"})]);

    assert!(
        matches!(result, Err(eetc_utils::Error::Status { status: 422, .. })),
        "got {result:?}"
    );
}

#[tokio::test]
async fn the_async_client_sends_the_same_request_as_the_blocking_one() {
    let server = MockServer::start_async().await;
    let mock = server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/api/price/")
                .header("EETC-API-Key", API_KEY)
                .query_param("symbols", "AAPL")
                .query_param("from_date", "2024-01-01");
            then.status(200).json_body(price_rows());
        })
        .await;
    let client = EetcDataClient::with_base_url(API_KEY, format!("{}/api", server.base_url()));

    let frame = client
        .get_price_data(
            &["AAPL"],
            &PriceQuery {
                from_date: Some("2024-01-01"),
                ..PriceQuery::default()
            },
        )
        .await
        .expect("the request succeeds");

    mock.assert_async().await;
    assert_eq!(frame.height(), 2);
}

#[tokio::test]
async fn the_async_client_reports_a_non_200() {
    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/api/orders/");
            then.status(403).body("forbidden");
        })
        .await;
    let client = EetcDataClient::with_base_url(API_KEY, format!("{}/api", server.base_url()));

    let result = client.get_orders(&OrderFilters::default()).await;

    assert!(
        matches!(result, Err(eetc_utils::Error::Status { status: 403, .. })),
        "got {result:?}"
    );
}
