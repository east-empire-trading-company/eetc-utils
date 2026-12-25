//! End-to-end backtest runs: the bar loop, the broker and the result files.

use chrono::NaiveDate;
use eetc_utils::strategy::backtesting::engine::BacktestEngine;
use eetc_utils::strategy::backtesting::{BrokerSim, Context, Side, Strategy};
use eetc_utils::strategy::engine::Engine;
use eetc_utils::strategy::{Bar, bars_from_frame};
use polars::prelude::*;

/// Buys once on the first bar and holds.
struct BuyAndHold {
    bought: bool,
}

impl Strategy for BuyAndHold {
    fn name(&self) -> &str {
        "buy_and_hold"
    }

    fn on_data(&mut self, bar: &Bar, timestamp: NaiveDate, ctx: &mut Context<'_>) {
        if !self.bought {
            ctx.place_order(Side::Buy, 10.0, bar, timestamp);
            self.bought = true;
        }
    }
}

/// Records which lifecycle hooks ran, in order.
struct RecordHooks {
    calls: Vec<&'static str>,
}

impl Strategy for RecordHooks {
    fn name(&self) -> &str {
        "record_hooks"
    }

    fn on_start(&mut self, _ctx: &mut Context<'_>) {
        self.calls.push("on_start");
    }

    fn on_data(&mut self, _bar: &Bar, _timestamp: NaiveDate, _ctx: &mut Context<'_>) {
        self.calls.push("on_data");
    }

    fn on_stop(&mut self, _ctx: &mut Context<'_>) {
        self.calls.push("on_stop");
    }
}

fn rising_bars(count: usize) -> Vec<Bar> {
    (0..count)
        .map(|i| {
            let close = 100.0 + i as f64;
            Bar {
                date: NaiveDate::from_ymd_opt(2024, 1, 1)
                    .expect("a real date")
                    .checked_add_days(chrono::Days::new(i as u64))
                    .expect("in range"),
                open: close,
                high: close,
                low: close,
                close,
                volume: 1_000.0,
            }
        })
        .collect()
}

#[test]
fn run_calls_the_hooks_once_per_bar_in_order() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut engine = Engine::new("key").with_output_dir(dir.path());
    let mut strategy = RecordHooks { calls: Vec::new() };

    engine
        .run_over_bars(&mut strategy, "SPY", &rising_bars(3))
        .expect("the run succeeds");

    assert_eq!(
        strategy.calls,
        vec!["on_start", "on_data", "on_data", "on_data", "on_stop"]
    );
}

#[test]
fn run_writes_the_three_result_files_named_for_the_strategy_and_symbol() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut engine = Engine::new("key").with_output_dir(dir.path());

    let output = engine
        .run_over_bars(&mut BuyAndHold { bought: false }, "SPY", &rising_bars(5))
        .expect("the run succeeds");

    for (path, name) in output.files.iter().zip([
        "buy_and_hold__SPY__trades.json",
        "buy_and_hold__SPY__equity.csv",
        "buy_and_hold__SPY__perf.json",
    ]) {
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some(name),
            "{path:?}"
        );
        assert!(path.exists(), "{path:?} was not written");
    }
}

#[test]
fn run_records_the_fill_and_marks_every_bar() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut engine = Engine::new("key")
        .with_output_dir(dir.path())
        .with_broker(BrokerSim::new(0.0, 0.0, 10_000.0));

    let output = engine
        .run_over_bars(&mut BuyAndHold { bought: false }, "SPY", &rising_bars(5))
        .expect("the run succeeds");

    assert_eq!(output.trades.len(), 1, "it buys once");
    assert_eq!(output.trades[0].side, Side::Buy);
    assert_eq!(output.trades[0].qty, 10.0);
    assert_eq!(output.equity.height(), 5, "one equity point per bar");

    // Bought 10 at 100 on the first bar; the last bar closes at 104.
    let navs: Vec<f64> = output
        .equity
        .column("nav")
        .expect("nav column")
        .f64()
        .expect("f64")
        .iter()
        .map(|v| v.expect("no nulls"))
        .collect();
    assert_eq!(navs, vec![10_000.0, 10_010.0, 10_020.0, 10_030.0, 10_040.0]);
}

#[test]
fn run_writes_trades_json_a_caller_can_parse() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut engine = Engine::new("key").with_output_dir(dir.path());

    let output = engine
        .run_over_bars(&mut BuyAndHold { bought: false }, "SPY", &rising_bars(2))
        .expect("the run succeeds");

    let text = std::fs::read_to_string(&output.files[0]).expect("trades.json is readable");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");

    let trades = parsed.as_array().expect("an array of trades");
    assert_eq!(trades.len(), 1);
    assert_eq!(trades[0]["symbol"], serde_json::json!("SPY"));
    assert_eq!(trades[0]["side"], serde_json::json!("BUY"));
    assert_eq!(trades[0]["qty"], serde_json::json!(10.0));
}

#[test]
fn run_writes_an_empty_perf_object_when_there_are_no_bars() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut engine = Engine::new("key").with_output_dir(dir.path());

    let output = engine
        .run_over_bars(&mut BuyAndHold { bought: false }, "SPY", &[])
        .expect("the run succeeds");

    assert!(output.perf.is_none());
    let text = std::fs::read_to_string(&output.files[2]).expect("perf.json is readable");
    // An empty object, as the Python implementation writes, not null.
    assert_eq!(text.trim(), "{}");
}

#[test]
fn the_backtest_engine_behaves_like_the_engine() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut engine = BacktestEngine::new("key").with_output_dir(dir.path());

    let output = engine
        .run_over_bars(&mut BuyAndHold { bought: false }, "SPY", &rising_bars(5))
        .expect("the run succeeds");

    assert_eq!(output.trades.len(), 1);
    assert_eq!(output.equity.height(), 5);
}

#[test]
fn bars_from_frame_reads_a_price_frame_from_the_data_hub() {
    let frame = DataFrame::new_infer_height(vec![
        Series::new("symbol".into(), vec!["AAPL", "AAPL"]).into(),
        Series::new("date".into(), vec![19_723, 19_724])
            .cast(&DataType::Date)
            .expect("cast")
            .into(),
        Series::new("open".into(), vec![180.0, 183.0]).into(),
        Series::new("high".into(), vec![185.0, 188.0]).into(),
        Series::new("low".into(), vec![179.0, 182.0]).into(),
        Series::new("close".into(), vec![183.0, 186.0]).into(),
        Series::new("volume".into(), vec![50_000_000.0, 52_000_000.0]).into(),
    ])
    .expect("the frame builds");

    let bars = bars_from_frame(&frame).expect("bars read");

    assert_eq!(bars.len(), 2);
    assert_eq!(
        bars[0],
        Bar {
            date: NaiveDate::from_ymd_opt(2024, 1, 1).expect("a real date"),
            open: 180.0,
            high: 185.0,
            low: 179.0,
            close: 183.0,
            volume: 50_000_000.0,
        }
    );
    assert_eq!(bars[1].close, 186.0);
}
