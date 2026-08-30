//! Unified interface for brokerage accounts: positions, cash balances, and
//! transaction history, normalized across brokers via the [`Broker`] trait.

use std::future::Future;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

/// Identifies one account at one broker (e.g. an IBKR account id like `U1234567`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccountId(pub String);

/// ISO 4217 currency code (`"USD"`, `"EUR"`, …).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Currency(pub String);

/// Call or put.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptionKind {
    Call,
    Put,
}

/// A tradeable instrument, normalized across brokers.
///
/// Adapters map their native symbology into this enum. Fields a broker does
/// not report are represented as faithfully as possible; adapters must never
/// invent data.
#[derive(Debug, Clone, PartialEq)]
pub enum Instrument {
    Stock {
        symbol: String,
        /// ISO 10383 MIC of the listing exchange, when known.
        exchange: Option<String>,
        currency: Currency,
    },
    Option {
        underlying: String,
        kind: OptionKind,
        strike: Decimal,
        expiry: NaiveDate,
        /// Contract multiplier (typically 100 for US equity options).
        multiplier: u32,
        currency: Currency,
    },
    Future {
        symbol: String,
        expiry: NaiveDate,
        multiplier: u32,
        currency: Currency,
    },
    Fund {
        symbol: String,
        currency: Currency,
    },
    /// Catch-all for instruments the unified model does not yet describe.
    /// Adapters should prefer this over lossy shoehorning.
    Other {
        description: String,
        currency: Currency,
    },
}

/// A holding in one account.
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub instrument: Instrument,
    /// Signed quantity: negative for short positions. For options and
    /// futures this counts contracts, not underlying units.
    pub quantity: Decimal,
    /// Average acquisition price per unit, in the instrument's currency,
    /// when the broker reports it.
    pub cost_basis: Option<Decimal>,
    /// Current market value of the whole position, when the broker reports it.
    pub market_value: Option<Decimal>,
    pub unrealized_pnl: Option<Decimal>,
}

/// Cash held in one currency in one account.
#[derive(Debug, Clone, PartialEq)]
pub struct CashBalance {
    pub currency: Currency,
    pub amount: Decimal,
}

/// What kind of account event a [`Transaction`] records.
#[derive(Debug, Clone, PartialEq)]
pub enum TransactionKind {
    Trade,
    Dividend,
    Interest,
    Deposit,
    Withdrawal,
    Fee,
    Tax,
    /// Option assignment, exercise, or expiry.
    OptionEvent,
    Other,
}

/// One historical account event.
#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    /// Broker-native identifier, unique per account, for idempotent syncs.
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub kind: TransactionKind,
    /// The instrument involved, when the event concerns one.
    pub instrument: Option<Instrument>,
    /// Signed quantity change, for trades and option events.
    pub quantity: Option<Decimal>,
    /// Signed cash effect on the account, in `currency`.
    pub amount: Decimal,
    pub currency: Currency,
    pub description: Option<String>,
}

/// A point-in-time view of one account.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountSnapshot {
    pub account: AccountId,
    pub taken_at: DateTime<Utc>,
    pub positions: Vec<Position>,
    pub balances: Vec<CashBalance>,
}

/// Errors an adapter can surface.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("authentication with the broker failed: {0}")]
    Auth(String),
    #[error("connection to the broker failed: {0}")]
    Connection(String),
    #[error("rate limited by the broker")]
    RateLimited,
    #[error("this adapter does not support {0}")]
    Unsupported(&'static str),
    #[error("broker returned malformed or unexpected data: {0}")]
    Malformed(String),
    #[error("broker error: {0}")]
    Broker(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The unified brokerage-account interface: one implementation per broker.
///
/// Note: this trait uses `impl Future` returns and is therefore not
/// object-safe in its current form. The `1.0` shape may change (e.g. to a
/// boxed-future style) once real adapters have stress-tested the design.
pub trait Broker {
    /// A stable, human-meaningful name for this adapter (e.g. `"ibkr"`).
    fn name(&self) -> &'static str;

    /// The accounts this connection can see.
    fn accounts(&self) -> impl Future<Output = Result<Vec<AccountId>>> + Send;

    /// Current positions and balances for one account.
    fn snapshot(
        &self,
        account: &AccountId,
    ) -> impl Future<Output = Result<AccountSnapshot>> + Send;

    /// Account events since `since` (inclusive), oldest first.
    fn transactions(
        &self,
        account: &AccountId,
        since: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Transaction>>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instrument_models_an_equity_option() {
        let opt = Instrument::Option {
            underlying: "AAPL".to_string(),
            kind: OptionKind::Call,
            strike: Decimal::new(21000, 2), // 210.00
            expiry: NaiveDate::from_ymd_opt(2026, 6, 20).unwrap(),
            multiplier: 100,
            currency: Currency("USD".to_string()),
        };
        match opt {
            Instrument::Option { strike, .. } => {
                assert_eq!(strike, Decimal::new(21000, 2));
            }
            _ => unreachable!(),
        }
    }
}
