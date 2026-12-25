//! Small statistics helpers shared by the finance, GARCH and metrics modules.
//!
//! These match what pandas reports, including for degenerate inputs, since both
//! halves of the library have to agree on those too.

/// Arithmetic mean, or `NaN` for an empty slice as pandas' `mean` reports.
pub(crate) fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }

    values.iter().sum::<f64>() / values.len() as f64
}

/// Mean of the squares, which is the variance of already mean-removed values.
pub(crate) fn mean_of_squares(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }

    values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64
}

/// Variance dividing by `n - 1`, as pandas' `var` does, or `NaN` below two.
pub(crate) fn sample_variance(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return f64::NAN;
    }

    let mean = mean(values);

    values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (values.len() - 1) as f64
}

/// Standard deviation dividing by `n - 1`, as pandas' `std` does.
pub(crate) fn sample_std(values: &[f64]) -> f64 {
    sample_variance(values).sqrt()
}

/// Variance dividing by `n`, which is what `numpy.var` computes by default.
pub(crate) fn population_variance(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }

    let mean = mean(values);

    values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_gives_nan_as_pandas_reports() {
        assert!(mean(&[]).is_nan());
        assert!(mean_of_squares(&[]).is_nan());
        assert!(sample_variance(&[]).is_nan());
        assert!(population_variance(&[]).is_nan());
    }

    #[test]
    fn sample_variance_needs_two_points() {
        assert!(sample_variance(&[1.0]).is_nan());
        assert!((sample_variance(&[1.0, 3.0]) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn population_variance_divides_by_n_where_sample_divides_by_n_minus_one() {
        let values = [1.0, 3.0];

        assert!((population_variance(&values) - 1.0).abs() < 1e-12);
        assert!((sample_variance(&values) - 2.0).abs() < 1e-12);
    }
}
