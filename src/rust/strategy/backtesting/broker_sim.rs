//! A simulated broker: market-order fills with slippage and commission.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::Serialize;

/// Default slippage applied to every fill, as a fraction of the reference price.
pub const DEFAULT_SLIPPAGE: f64 = 0.0005;

/// Default commission per share.
pub const DEFAULT_COMMISSION_PER_SHARE: f64 = 0.0;

/// Default starting cash.
pub const DEFAULT_INITIAL_CASH: f64 = 10_000.0;

/// Which way an order goes.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::Side;
///
/// assert_eq!(Side::Buy.as_str(), "BUY");
/// assert_eq!(Side::Buy.sign(), 1.0);
/// assert_eq!(Side::Sell.sign(), -1.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    /// Buy, which adds to the position.
    Buy,
    /// Sell, which subtracts from it.
    Sell,
}

impl Side {
    /// Returns the name the EETC Data Hub uses for this side.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::Side;
    ///
    /// assert_eq!(Side::Sell.as_str(), "SELL");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Buy => "BUY",
            Self::Sell => "SELL",
        }
    }

    /// Returns `+1` for a buy and `-1` for a sell.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::Side;
    ///
    /// assert_eq!(Side::Buy.sign(), 1.0);
    /// ```
    pub fn sign(self) -> f64 {
        match self {
            Self::Buy => 1.0,
            Self::Sell => -1.0,
        }
    }
}

/// One simulated fill.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::{BrokerSim, Side};
/// use eetc_utils::strategy::Bar;
///
/// let mut broker = BrokerSim::default();
/// let bar = Bar { close: 100.0, ..Bar::default() };
///
/// let trade = broker.place_market_order("SPY", Side::Buy, 10.0, &bar, bar.date);
/// assert_eq!(trade.side, Side::Buy);
/// assert_eq!(trade.qty, 10.0);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trade {
    /// Unique identifier of the trade.
    pub trade_id: String,
    /// Unique identifier of the order that produced it.
    pub order_id: String,
    /// Ticker symbol.
    pub symbol: String,
    /// Which way the order went.
    pub side: Side,
    /// Absolute quantity filled.
    pub qty: f64,
    /// Price the order filled at, after slippage.
    pub price: f64,
    /// Bar the fill belongs to.
    pub timestamp: NaiveDate,
    /// Commission charged.
    pub commission: f64,
    /// Change in cash the fill caused, before commission.
    pub fill_cost: f64,
}

/// One point of the equity curve.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::BrokerSim;
///
/// let broker = BrokerSim::default();
/// assert!(broker.equity_curve().is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EquityPoint {
    /// Bar this point was marked on.
    pub timestamp: NaiveDate,
    /// Cash held.
    pub cash: f64,
    /// Net asset value: cash plus the marked position.
    pub nav: f64,
    /// Position size per symbol at this point.
    pub positions: BTreeMap<String, f64>,
}

/// Fills market orders against the current bar and tracks cash and positions.
///
/// # Examples
///
/// ```
/// use eetc_utils::strategy::backtesting::{BrokerSim, Side};
/// use eetc_utils::strategy::Bar;
///
/// let mut broker = BrokerSim::new(0.0, 0.0, 10_000.0);
/// let bar = Bar { close: 100.0, ..Bar::default() };
///
/// broker.place_market_order("SPY", Side::Buy, 10.0, &bar, bar.date);
///
/// // 10 shares at 100 with no slippage leaves 9000 in cash.
/// assert!((broker.cash() - 9_000.0).abs() < 1e-9);
/// ```
#[derive(Debug, Clone)]
pub struct BrokerSim {
    slippage: f64,
    commission_per_share: f64,
    initial_cash: f64,
    cash: f64,
    positions: BTreeMap<String, f64>,
    trades: Vec<Trade>,
    equity_curve: Vec<EquityPoint>,
}

impl Default for BrokerSim {
    fn default() -> Self {
        Self::new(
            DEFAULT_SLIPPAGE,
            DEFAULT_COMMISSION_PER_SHARE,
            DEFAULT_INITIAL_CASH,
        )
    }
}

impl BrokerSim {
    /// Creates a broker with the given slippage, commission and starting cash.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    ///
    /// let broker = BrokerSim::new(0.0005, 0.01, 50_000.0);
    /// assert_eq!(broker.initial_cash(), 50_000.0);
    /// ```
    pub fn new(slippage: f64, commission_per_share: f64, initial_cash: f64) -> Self {
        Self {
            slippage,
            commission_per_share,
            initial_cash,
            cash: initial_cash,
            positions: BTreeMap::new(),
            trades: Vec::new(),
            equity_curve: Vec::new(),
        }
    }

    /// Returns the cash the broker started with.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    ///
    /// assert_eq!(BrokerSim::default().initial_cash(), 10_000.0);
    /// ```
    pub fn initial_cash(&self) -> f64 {
        self.initial_cash
    }

    /// Returns the cash held now.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    ///
    /// assert_eq!(BrokerSim::default().cash(), 10_000.0);
    /// ```
    pub fn cash(&self) -> f64 {
        self.cash
    }

    /// Returns the position size per symbol.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    ///
    /// assert!(BrokerSim::default().positions().is_empty());
    /// ```
    pub fn positions(&self) -> &BTreeMap<String, f64> {
        &self.positions
    }

    /// Returns every trade filled so far.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    ///
    /// assert!(BrokerSim::default().trades().is_empty());
    /// ```
    pub fn trades(&self) -> &[Trade] {
        &self.trades
    }

    /// Returns the equity curve marked so far.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    ///
    /// assert!(BrokerSim::default().equity_curve().is_empty());
    /// ```
    pub fn equity_curve(&self) -> &[EquityPoint] {
        &self.equity_curve
    }

    /// Fills a market order at the bar's close, adjusted for slippage.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::{BrokerSim, Side};
    /// use eetc_utils::strategy::Bar;
    ///
    /// let mut broker = BrokerSim::default();
    /// let bar = Bar { close: 100.0, ..Bar::default() };
    ///
    /// let trade = broker.place_market_order("SPY", Side::Buy, 10.0, &bar, bar.date);
    ///
    /// // A buy pays up by the slippage.
    /// assert!(trade.price > 100.0);
    /// ```
    pub fn place_market_order(
        &mut self,
        symbol: &str,
        side: Side,
        qty: f64,
        bar: &crate::strategy::Bar,
        timestamp: NaiveDate,
    ) -> Trade {
        let sign = side.sign();
        let fill_price = bar.close * (1.0 + sign * self.slippage);
        let commission = qty.abs() * self.commission_per_share;
        // Cash moves the opposite way to the position.
        let fill_value = -(fill_price * qty * sign);

        self.cash += fill_value - commission;
        *self.positions.entry(symbol.to_owned()).or_insert(0.0) += sign * qty;

        let trade = Trade {
            trade_id: uuid::Uuid::new_v4().to_string(),
            order_id: uuid::Uuid::new_v4().to_string(),
            symbol: symbol.to_owned(),
            side,
            qty: qty.abs(),
            price: fill_price,
            timestamp,
            commission,
            fill_cost: fill_value,
        };
        self.trades.push(trade.clone());

        trade
    }

    /// Marks the book to the bar's close and appends an equity point.
    ///
    /// Every position is marked at this bar's close, as the Python
    /// implementation marks them, so a multi-symbol book would be marked at one
    /// symbol's price. The engines are single-symbol, where that is correct.
    ///
    /// # Examples
    ///
    /// ```
    /// use eetc_utils::strategy::backtesting::BrokerSim;
    /// use eetc_utils::strategy::Bar;
    ///
    /// let mut broker = BrokerSim::default();
    /// let bar = Bar { close: 100.0, ..Bar::default() };
    ///
    /// // With no position, NAV is just the cash.
    /// assert_eq!(broker.mark_to_market(&bar, bar.date), 10_000.0);
    /// ```
    pub fn mark_to_market(&mut self, bar: &crate::strategy::Bar, timestamp: NaiveDate) -> f64 {
        let mut nav = self.cash;
        for qty in self.positions.values() {
            nav += qty * bar.close;
        }

        self.equity_curve.push(EquityPoint {
            timestamp,
            cash: self.cash,
            nav,
            positions: self.positions.clone(),
        });

        nav
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::Bar;

    fn bar_at(close: f64) -> Bar {
        Bar {
            close,
            ..Bar::default()
        }
    }

    #[test]
    fn place_market_order_pays_up_on_a_buy_and_down_on_a_sell() {
        let mut broker = BrokerSim::new(0.001, 0.0, 10_000.0);
        let bar = bar_at(100.0);

        let buy = broker.place_market_order("SPY", Side::Buy, 1.0, &bar, bar.date);
        let sell = broker.place_market_order("SPY", Side::Sell, 1.0, &bar, bar.date);

        assert!((buy.price - 100.1).abs() < 1e-9, "buy at {}", buy.price);
        assert!((sell.price - 99.9).abs() < 1e-9, "sell at {}", sell.price);
    }

    #[test]
    fn place_market_order_moves_cash_and_position_in_opposite_directions() {
        let mut broker = BrokerSim::new(0.0, 0.0, 10_000.0);
        let bar = bar_at(100.0);

        broker.place_market_order("SPY", Side::Buy, 10.0, &bar, bar.date);

        assert!((broker.cash() - 9_000.0).abs() < 1e-9, "{}", broker.cash());
        assert_eq!(broker.positions().get("SPY"), Some(&10.0));
    }

    #[test]
    fn place_market_order_charges_commission_per_share() {
        let mut broker = BrokerSim::new(0.0, 0.01, 10_000.0);
        let bar = bar_at(100.0);

        let trade = broker.place_market_order("SPY", Side::Buy, 10.0, &bar, bar.date);

        assert!((trade.commission - 0.1).abs() < 1e-9);
        assert!((broker.cash() - 8_999.9).abs() < 1e-9, "{}", broker.cash());
    }

    #[test]
    fn mark_to_market_values_the_position_at_the_close() {
        let mut broker = BrokerSim::new(0.0, 0.0, 10_000.0);
        broker.place_market_order("SPY", Side::Buy, 10.0, &bar_at(100.0), NaiveDate::default());

        let nav = broker.mark_to_market(&bar_at(110.0), NaiveDate::default());

        // 9000 cash plus 10 shares at 110.
        assert!((nav - 10_100.0).abs() < 1e-9, "{nav}");
        assert_eq!(broker.equity_curve().len(), 1);
        assert_eq!(broker.equity_curve()[0].positions.get("SPY"), Some(&10.0));
    }

    #[test]
    fn a_round_trip_at_the_same_price_loses_only_slippage_and_commission() {
        let mut broker = BrokerSim::new(0.0005, 0.0, 10_000.0);
        let bar = bar_at(100.0);

        broker.place_market_order("SPY", Side::Buy, 10.0, &bar, bar.date);
        broker.place_market_order("SPY", Side::Sell, 10.0, &bar, bar.date);

        // Bought at 100.05, sold at 99.95: ten shares, ten cents of spread.
        assert!((broker.cash() - 9_999.0).abs() < 1e-9, "{}", broker.cash());
        assert_eq!(broker.positions().get("SPY"), Some(&0.0));
    }
}
