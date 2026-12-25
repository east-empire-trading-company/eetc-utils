//! Helpers shared by the DataFrame-shaped finance functions.

use polars::prelude::*;

use crate::error::{Error, Result};

/// 1970-01-01 was a Thursday, which is weekday 3 counting Monday as 0.
const EPOCH_WEEKDAY: i32 = 3;

/// Returns the named column as `f64` values, erroring if it is missing.
pub(crate) fn float_column(df: &DataFrame, name: &str) -> Result<Vec<f64>> {
    let column = df.column(name)?.cast(&DataType::Float64)?;
    let values = column.f64()?;

    values
        .iter()
        .map(|value| {
            value.ok_or_else(|| Error::InvalidInput(format!("column {name} contains a null value")))
        })
        .collect()
}

/// Returns the named `Date` column as days since the Unix epoch.
pub(crate) fn date_column(df: &DataFrame, name: &str) -> Result<Vec<i32>> {
    let column = df.column(name)?;
    let dates = column.cast(&DataType::Date).map_err(|_| {
        Error::InvalidInput(format!(
            "column {name} must be a Date; cast strings with str().to_date() first"
        ))
    })?;

    dates
        .date()?
        .phys
        .iter()
        .map(|value| {
            value.ok_or_else(|| Error::InvalidInput(format!("column {name} contains a null date")))
        })
        .collect()
}

/// Returns the Monday of the week containing `epoch_day`.
///
/// Weeks run Monday to Sunday, which is what pandas' `resample("W")` followed by
/// subtracting six days produces.
pub(crate) fn week_start(epoch_day: i32) -> i32 {
    epoch_day - (epoch_day + EPOCH_WEEKDAY).rem_euclid(7)
}

/// Returns `date` as days since the Unix epoch.
pub(crate) fn to_epoch_day(date: chrono::NaiveDate) -> i32 {
    const EPOCH: chrono::NaiveDate = match chrono::NaiveDate::from_ymd_opt(1970, 1, 1) {
        Some(date) => date,
        None => unreachable!(),
    };

    (date - EPOCH).num_days() as i32
}

/// Returns the row indices of `dates` in ascending date order.
pub(crate) fn order_by_date(dates: &[i32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..dates.len()).collect();
    order.sort_by_key(|index| dates[*index]);

    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn week_start_returns_the_monday_of_each_week() {
        // 2024-01-01 is a Monday, epoch day 19723.
        let monday = 19_723;

        // Every day of that Monday-to-Sunday week maps back to the Monday.
        for offset in 0..7 {
            assert_eq!(week_start(monday + offset), monday, "offset {offset}");
        }
        assert_eq!(week_start(monday + 7), monday + 7);
        assert_eq!(week_start(monday - 1), monday - 7);
    }

    #[test]
    fn week_start_handles_days_before_the_epoch() {
        // 1969-12-29 is a Monday, epoch day -3.
        assert_eq!(week_start(-3), -3);
        assert_eq!(week_start(-1), -3);
        assert_eq!(week_start(-4), -10);
    }
}
