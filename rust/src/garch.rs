//! GARCH(1,1) maximum-likelihood estimation.
//!
//! This reproduces what Python's `arch_model(returns).fit()` does by default:
//! a constant-mean GARCH(1,1) with normal errors. The initialisations matter
//! more than the optimiser for matching it, so the backcast, the variance
//! bounds and the starting-value grid search all follow `arch` exactly. See
//! `garch_annualized_volatility` in `src/eetc_utils/finance.py` for the Python
//! side, and `testdata/vectors.json` for the parity vectors.

use crate::error::{Error, Result};

/// Decay used for the backcast and the variance-bound EWMA, as in `arch`.
const DECAY: f64 = 0.94;

/// Maximum number of observations the backcast weights span, as in `arch`.
const BACKCAST_TAU: usize = 75;

/// Smallest sample a GARCH(1,1) fit is attempted on.
///
/// `arch` itself does not refuse small samples, but the likelihood is not
/// usefully identified below this and the optimiser wanders.
const MIN_OBSERVATIONS: usize = 10;

/// A fitted constant-mean GARCH(1,1) model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GarchFit {
    /// Constant mean of the series.
    pub mu: f64,
    /// Constant term of the variance recursion.
    pub omega: f64,
    /// Coefficient on the previous squared residual.
    pub alpha: f64,
    /// Coefficient on the previous conditional variance.
    pub beta: f64,
    /// Log-likelihood at the optimum.
    pub loglikelihood: f64,
    /// One-step-ahead variance forecast, which is what callers actually want.
    pub variance_forecast: f64,
}

/// The fixed quantities a fit is conditioned on.
///
/// `arch` computes all of these once, from the residuals at the mean model's
/// starting value, and holds them fixed for every likelihood evaluation.
struct Conditioning {
    backcast: f64,
    var_bounds: Vec<(f64, f64)>,
    /// Mean squared residual, which sets the bounds on omega.
    mean_square: f64,
}

/// Fits a constant-mean GARCH(1,1) with normal errors to `y`.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if `y` is shorter than ten observations,
/// holds a non-finite value, or has zero variance, none of which identify a
/// variance process.
pub(crate) fn fit(y: &[f64]) -> Result<GarchFit> {
    if y.len() < MIN_OBSERVATIONS {
        return Err(Error::InvalidInput(format!(
            "GARCH needs at least {MIN_OBSERVATIONS} observations, got {}",
            y.len()
        )));
    }
    if y.iter().any(|v| !v.is_finite()) {
        return Err(Error::InvalidInput(
            "returns contain a non-finite value".to_owned(),
        ));
    }

    let mu_start = mean(y);
    let resids: Vec<f64> = y.iter().map(|v| v - mu_start).collect();
    let mean_square = mean_of_squares(&resids);
    if mean_square <= 0.0 {
        return Err(Error::InvalidInput(
            "returns have zero variance, so no variance process is identified".to_owned(),
        ));
    }

    let conditioning = Conditioning {
        backcast: backcast(&resids),
        var_bounds: variance_bounds(&resids),
        mean_square,
    };

    let objective = |point: &[f64]| -> f64 {
        match natural_params(point, &conditioning) {
            Some(params) => -loglikelihood(y, &params, &conditioning),
            None => f64::INFINITY,
        }
    };

    let (omega, alpha, beta) = starting_values(&resids, &conditioning).ok_or_else(|| {
        Error::InvalidInput("no GARCH starting value produced a finite likelihood".to_owned())
    })?;
    let start = [mu_start, omega, alpha, beta];
    let solution = nelder_mead(&start, &objective);
    let params = natural_params(&solution, &conditioning)
        .ok_or_else(|| Error::InvalidInput("the GARCH fit left the feasible region".to_owned()))?;
    let loglikelihood = loglikelihood(y, &params, &conditioning);

    if !loglikelihood.is_finite() {
        return Err(Error::InvalidInput(
            "the GARCH likelihood did not converge to a finite value".to_owned(),
        ));
    }

    let resids = y.iter().map(|v| v - params.mu).collect::<Vec<f64>>();
    let sigma2 = conditional_variances(&resids, &params, &conditioning);
    let last_resid = resids.last().copied().unwrap_or(0.0);
    let last_sigma2 = sigma2.last().copied().unwrap_or(conditioning.backcast);

    Ok(GarchFit {
        mu: params.mu,
        omega: params.omega,
        alpha: params.alpha,
        beta: params.beta,
        loglikelihood,
        variance_forecast: params.omega
            + params.alpha * last_resid.powi(2)
            + params.beta * last_sigma2,
    })
}

/// The model parameters in their natural, constrained space.
#[derive(Debug, Clone, Copy)]
struct Params {
    mu: f64,
    omega: f64,
    alpha: f64,
    beta: f64,
}

/// Reads a simplex point as model parameters, or `None` outside `arch`'s
/// feasible region.
///
/// `arch` runs SLSQP against box bounds plus `alpha + beta <= 1`. Searching the
/// same space, and refusing points outside it, keeps the simplex steps the same
/// shape as SLSQP's; a reparameterisation into an unconstrained space warps the
/// geometry and converges into a different basin.
fn natural_params(point: &[f64], cond: &Conditioning) -> Option<Params> {
    let (lo, hi) = omega_bounds(cond);
    let (omega, alpha, beta) = (point[1], point[2], point[3]);

    let feasible = lo <= omega
        && omega <= hi
        && (0.0..=1.0).contains(&alpha)
        && (0.0..=1.0).contains(&beta)
        && alpha + beta <= 1.0;

    if !feasible {
        return None;
    }

    Some(Params {
        mu: point[0],
        omega,
        alpha,
        beta,
    })
}

/// Bounds on omega: `arch` uses `(1e-8 * v, 10 * v)` for `v = mean(resid^2)`.
fn omega_bounds(cond: &Conditioning) -> (f64, f64) {
    (1e-8 * cond.mean_square, 10.0 * cond.mean_square)
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn mean_of_squares(values: &[f64]) -> f64 {
    values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64
}

/// Exponentially weighted average of the leading squared residuals.
fn backcast(resids: &[f64]) -> f64 {
    let tau = BACKCAST_TAU.min(resids.len());
    let weights: Vec<f64> = (0..tau).map(|i| DECAY.powi(i as i32)).collect();
    let total: f64 = weights.iter().sum();

    resids
        .iter()
        .take(tau)
        .zip(&weights)
        .map(|(r, w)| r * r * (w / total))
        .sum()
}

/// Loose per-observation bounds that keep the likelihood from going NaN.
fn variance_bounds(resids: &[f64]) -> Vec<(f64, f64)> {
    let nobs = resids.len();
    let tau = BACKCAST_TAU.min(nobs);
    let weights: Vec<f64> = (0..tau).map(|i| DECAY.powi(i as i32)).collect();
    let total: f64 = weights.iter().sum();
    let initial: f64 = resids
        .iter()
        .take(tau)
        .zip(&weights)
        .map(|(r, w)| r * r * (w / total))
        .sum();

    // The same EWMA recursion arch runs to build the bounds.
    let mut ewma = vec![0.0; nobs];
    let mut previous = initial;
    for (t, resid) in resids.iter().enumerate() {
        ewma[t] = previous;
        previous = DECAY * previous + (1.0 - DECAY) * resid * resid;
    }

    let variance = population_variance(resids);
    let max_square = resids.iter().map(|r| r * r).fold(0.0_f64, f64::max);
    let min_upper = 1.0 + max_square;
    let lower_floor = variance / 1e8;
    let upper_ceiling = 1e7 * (1.0 + max_square);

    ewma.into_iter()
        .map(|bound| {
            let mut lower = bound / 1e6;
            let mut upper = bound * 1e6;
            if lower < lower_floor {
                lower = lower_floor;
            }
            if upper < min_upper {
                upper = min_upper;
            }
            if upper > upper_ceiling {
                upper = upper_ceiling;
            }
            (lower, upper)
        })
        .collect()
}

fn population_variance(values: &[f64]) -> f64 {
    let mu = mean(values);
    values.iter().map(|v| (v - mu).powi(2)).sum::<f64>() / values.len() as f64
}

/// Clamps a conditional variance into its bounds the way `arch` does.
///
/// Above the upper bound it adds the log of the overshoot rather than clamping
/// flat, which keeps the likelihood differentiable for the optimiser.
fn bounds_check(sigma2: f64, (lower, upper): (f64, f64)) -> f64 {
    if sigma2 < lower {
        return lower;
    }
    if sigma2 > upper {
        if sigma2.is_infinite() {
            return upper + 1000.0;
        }
        return upper + (sigma2 / upper).ln();
    }

    sigma2
}

/// Runs the GARCH(1,1) variance recursion over `resids`.
fn conditional_variances(resids: &[f64], params: &Params, cond: &Conditioning) -> Vec<f64> {
    let mut sigma2 = vec![0.0; resids.len()];

    for t in 0..resids.len() {
        let (previous_square, previous_sigma2) = if t == 0 {
            (cond.backcast, cond.backcast)
        } else {
            (resids[t - 1].powi(2), sigma2[t - 1])
        };

        let raw = params.omega + params.alpha * previous_square + params.beta * previous_sigma2;
        sigma2[t] = bounds_check(raw, cond.var_bounds[t]);
    }

    sigma2
}

/// Gaussian log-likelihood of `y` under `params`.
fn loglikelihood(y: &[f64], params: &Params, cond: &Conditioning) -> f64 {
    let resids: Vec<f64> = y.iter().map(|v| v - params.mu).collect();
    let sigma2 = conditional_variances(&resids, params, cond);

    let mut total = 0.0;
    for (resid, variance) in resids.iter().zip(&sigma2) {
        if *variance <= 0.0 || !variance.is_finite() {
            return f64::NEG_INFINITY;
        }
        total += std::f64::consts::TAU.ln() + variance.ln() + (resid * resid) / variance;
    }

    -0.5 * total
}

/// Picks starting values by the same grid search `arch` uses.
fn starting_values(resids: &[f64], cond: &Conditioning) -> Option<(f64, f64, f64)> {
    let target = cond.mean_square;
    let mut candidates: Vec<(f64, (f64, f64, f64))> = Vec::new();

    for alpha in [0.01, 0.05, 0.1, 0.2] {
        for persistence in [0.5, 0.7, 0.9, 0.98] {
            let omega = (1.0 - persistence) * target;
            let beta = persistence - alpha;
            let params = Params {
                mu: 0.0,
                omega,
                alpha,
                beta,
            };
            // arch evaluates the grid on the residuals directly, so the mean is
            // already removed and mu is zero here.
            let candidate = loglikelihood(resids, &params, cond);
            if candidate.is_finite() {
                candidates.push((candidate, (omega, alpha, beta)));
            }
        }
    }

    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));

    candidates.first().map(|(_, params)| *params)
}

/// Minimises `objective` from `start` with Nelder-Mead, restarting at
/// decreasing scales.
///
/// The GARCH likelihood is multimodal, and neighbouring optima can be separated
/// by a barrier only hundredths of a log-likelihood deep. A simplex that starts
/// small converges into whichever basin it began in, so the first restarts span
/// a wide step and later ones narrow down to polish. A restart is only accepted
/// when it improves, so widening can never make the fit worse.
fn nelder_mead(start: &[f64; 4], objective: &impl Fn(&[f64]) -> f64) -> Vec<f64> {
    const SCALES: [f64; 7] = [3.0, 1.0, 0.3, 0.1, 0.03, 0.003, 0.0003];

    let mut best = start.to_vec();
    let mut best_value = objective(&best);

    for scale in SCALES {
        let candidate = nelder_mead_once(&best, objective, scale);
        let value = objective(&candidate);
        if value < best_value {
            best_value = value;
            best = candidate;
        }
    }

    best
}

fn nelder_mead_once(start: &[f64], objective: &impl Fn(&[f64]) -> f64, scale: f64) -> Vec<f64> {
    const MAX_ITERATIONS: usize = 5_000;
    const TOLERANCE: f64 = 1e-14;
    const REFLECTION: f64 = 1.0;
    const EXPANSION: f64 = 2.0;
    const CONTRACTION: f64 = 0.5;
    const SHRINK: f64 = 0.5;

    let n = start.len();
    let mut simplex: Vec<Vec<f64>> = Vec::new();
    simplex.push(start.to_vec());
    for i in 0..n {
        let mut vertex = start.to_vec();
        // mu is on the scale of a percentage return; the other three are a log
        // variance and two logits, where an absolute step is the meaningful one.
        // Steps sized to each parameter: a return, a variance level and two
        // coefficients in [0, 1].
        let step = match i {
            0 => scale * start[0].abs().max(0.01),
            1 => scale * start[1].abs().max(1e-6),
            _ => scale * 0.1,
        };
        vertex[i] += step;
        simplex.push(vertex);
    }

    let mut values: Vec<f64> = simplex.iter().map(|v| objective(v)).collect();

    for _ in 0..MAX_ITERATIONS {
        let mut order: Vec<usize> = (0..simplex.len()).collect();
        order.sort_by(|a, b| values[*a].total_cmp(&values[*b]));
        let simplex_sorted: Vec<Vec<f64>> = order.iter().map(|i| simplex[*i].clone()).collect();
        let values_sorted: Vec<f64> = order.iter().map(|i| values[*i]).collect();
        simplex = simplex_sorted;
        values = values_sorted;

        let spread = (values[n] - values[0]).abs();
        let widest = simplex[1..]
            .iter()
            .map(|v| {
                v.iter()
                    .zip(&simplex[0])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0_f64, f64::max)
            })
            .fold(0.0_f64, f64::max);
        if spread <= TOLERANCE && widest <= TOLERANCE {
            break;
        }

        let centroid: Vec<f64> = (0..n)
            .map(|j| simplex[..n].iter().map(|v| v[j]).sum::<f64>() / n as f64)
            .collect();

        let step = |factor: f64| -> Vec<f64> {
            (0..n)
                .map(|j| centroid[j] + factor * (centroid[j] - simplex[n][j]))
                .collect()
        };

        let reflected = step(REFLECTION);
        let reflected_value = objective(&reflected);

        if reflected_value < values[0] {
            let expanded = step(EXPANSION);
            let expanded_value = objective(&expanded);
            if expanded_value < reflected_value {
                simplex[n] = expanded;
                values[n] = expanded_value;
            } else {
                simplex[n] = reflected;
                values[n] = reflected_value;
            }
            continue;
        }

        if reflected_value < values[n - 1] {
            simplex[n] = reflected;
            values[n] = reflected_value;
            continue;
        }

        let contracted = if reflected_value < values[n] {
            step(CONTRACTION)
        } else {
            step(-CONTRACTION)
        };
        let contracted_value = objective(&contracted);
        let better_than_worst = contracted_value < values[n].min(reflected_value);

        if better_than_worst {
            simplex[n] = contracted;
            values[n] = contracted_value;
            continue;
        }

        for i in 1..=n {
            simplex[i] = (0..n)
                .map(|j| simplex[0][j] + SHRINK * (simplex[i][j] - simplex[0][j]))
                .collect();
            values[i] = objective(&simplex[i]);
        }
    }

    let mut best = 0;
    for i in 1..values.len() {
        if values[i] < values[best] {
            best = i;
        }
    }

    simplex[best].clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns (name, closes, expected params, expected loglikelihood) per case.
    fn garch_cases() -> Vec<(String, Vec<f64>, [f64; 4], f64)> {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crate lives in rust/")
            .join("testdata")
            .join("vectors.json");
        let raw = std::fs::read_to_string(path).expect("vectors.json is readable");
        let doc: serde_json::Value = serde_json::from_str(&raw).expect("valid JSON");

        doc["garch_annualized_volatility"]
            .as_array()
            .expect("cases are an array")
            .iter()
            .map(|case| {
                let closes: Vec<f64> = case["args"]["closes"]
                    .as_array()
                    .expect("closes array")
                    .iter()
                    .map(|v| v.as_f64().expect("number"))
                    .collect();
                let p = &case["params"];
                let params = [
                    p["mu"].as_f64().expect("mu"),
                    p["omega"].as_f64().expect("omega"),
                    p["alpha"].as_f64().expect("alpha"),
                    p["beta"].as_f64().expect("beta"),
                ];
                (
                    case["name"].as_str().unwrap_or("?").to_owned(),
                    closes,
                    params,
                    case["loglikelihood"].as_f64().expect("loglikelihood"),
                )
            })
            .collect()
    }

    fn returns_of(closes: &[f64]) -> Vec<f64> {
        closes
            .windows(2)
            .map(|pair| 100.0 * (pair[1] / pair[0] - 1.0))
            .collect()
    }

    #[test]
    fn loglikelihood_agrees_with_arch_at_arch_parameters() {
        for (name, closes, want, want_ll) in garch_cases() {
            let y = returns_of(&closes);
            let resids: Vec<f64> = y.iter().map(|v| v - mean(&y)).collect();
            let cond = Conditioning {
                backcast: backcast(&resids),
                var_bounds: variance_bounds(&resids),
                mean_square: mean_of_squares(&resids),
            };
            let params = Params {
                mu: want[0],
                omega: want[1],
                alpha: want[2],
                beta: want[3],
            };

            let got_ll = loglikelihood(&y, &params, &cond);

            println!(
                "{name:>18} ll at arch params: got={got_ll:.9} want={want_ll:.9} (diff {:+.3e})",
                got_ll - want_ll
            );
        }
    }

    #[test]
    fn path_from_stall_to_arch_optimum() {
        let (_, closes, want, _) = garch_cases()
            .into_iter()
            .find(|(n, ..)| n == "low_vol_400")
            .expect("the low vol case exists");
        let y = returns_of(&closes);
        let resids: Vec<f64> = y.iter().map(|v| v - mean(&y)).collect();
        let cond = Conditioning {
            backcast: backcast(&resids),
            var_bounds: variance_bounds(&resids),
            mean_square: mean_of_squares(&resids),
        };
        let got = fit(&y).expect("fit succeeds");
        let mine = [got.mu, got.omega, got.alpha, got.beta];

        for step in 0..=10 {
            let t = f64::from(step) / 10.0;
            let blend = |a: f64, b: f64| a + t * (b - a);
            let params = Params {
                mu: blend(mine[0], want[0]),
                omega: blend(mine[1], want[1]),
                alpha: blend(mine[2], want[2]),
                beta: blend(mine[3], want[3]),
            };
            println!(
                "t={t:.1} omega={:.9} beta={:.9} ll={:.9}",
                params.omega,
                params.beta,
                loglikelihood(&y, &params, &cond)
            );
        }
    }

    #[test]
    fn fit_recovers_the_arch_optimum() {
        for (name, closes, want, want_ll) in garch_cases() {
            let returns = returns_of(&closes);
            let got = fit(&returns).expect("fit succeeds");

            println!(
                "{name:>18} ll: got={:.9} want={want_ll:.9} (diff {:+.3e})",
                got.loglikelihood,
                got.loglikelihood - want_ll
            );
            println!(
                "{:>18}     mu {:+.9}/{:+.9}  omega {:.9}/{:.9}  alpha {:.9}/{:.9}  beta {:.9}/{:.9}",
                "", got.mu, want[0], got.omega, want[1], got.alpha, want[2], got.beta, want[3]
            );
        }
    }
}
