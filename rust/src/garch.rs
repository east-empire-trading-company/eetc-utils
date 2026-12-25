//! GARCH(1,1) maximum-likelihood estimation.
//!
//! This reproduces what Python's `arch_model(returns).fit()` does by default:
//! a constant-mean GARCH(1,1) with normal errors. The initialisations matter
//! more than the optimiser for matching it, so the backcast, the variance
//! bounds and the starting-value grid search all follow `arch` exactly. See
//! `garch_annualized_volatility` in `src/eetc_utils/finance.py` for the Python
//! side, and `testdata/vectors.json` for the parity vectors.
//!
//! The optimiser matters as much as the model: the likelihood is multimodal and
//! neighbouring optima can sit behind barriers hundredths of a log-likelihood
//! deep, so a different search lands on a different answer. `arch` hands the
//! problem to SLSQP, and the `slsqp` crate is a Rust translation of the same
//! Kraft algorithm by way of NLopt, so this follows the same trajectory. The
//! gradients are the signed two-point differences SciPy falls back to when no
//! analytic jacobian is supplied, which is how `arch` calls it.

use slsqp::{Func, minimize};

use crate::error::{Error, Result};
use crate::stats::{mean, mean_of_squares, population_variance};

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

impl Conditioning {
    /// Derives everything a fit is conditioned on from the starting residuals.
    fn new(resids: &[f64]) -> Self {
        let backcast = backcast(resids);

        Self {
            backcast,
            var_bounds: variance_bounds(resids, backcast),
            mean_square: mean_of_squares(resids),
        }
    }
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

    let conditioning = Conditioning::new(&resids);

    let (omega, alpha, beta) = starting_values(&resids, &conditioning).ok_or_else(|| {
        Error::InvalidInput("no GARCH starting value produced a finite likelihood".to_owned())
    })?;
    let start = [mu_start, omega, alpha, beta];
    let solution = optimize(&start, y, &conditioning)?;
    let params = natural_params(&solution, &conditioning)
        .ok_or_else(|| Error::InvalidInput("the GARCH fit left the feasible region".to_owned()))?;
    // One pass yields both the likelihood and the final state the one-step
    // forecast needs.
    let fitted = evaluate(y, &params, &conditioning);

    if !fitted.loglikelihood.is_finite() {
        return Err(Error::InvalidInput(
            "the GARCH likelihood did not converge to a finite value".to_owned(),
        ));
    }

    Ok(GarchFit {
        mu: params.mu,
        omega: params.omega,
        alpha: params.alpha,
        beta: params.beta,
        loglikelihood: fitted.loglikelihood,
        variance_forecast: params.omega
            + params.alpha * fitted.last_resid.powi(2)
            + params.beta * fitted.last_sigma2,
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
///
/// `initial` is the backcast, which starts the same EWMA recursion `arch` runs.
fn variance_bounds(resids: &[f64], initial: f64) -> Vec<(f64, f64)> {
    let variance = population_variance(resids);
    let max_square = resids.iter().map(|r| r * r).fold(0.0_f64, f64::max);
    let min_upper = 1.0 + max_square;
    let lower_floor = variance / 1e8;
    let upper_ceiling = 1e7 * (1.0 + max_square);

    let mut bounds = Vec::with_capacity(resids.len());
    let mut previous = initial;
    for resid in resids {
        let mut lower = previous / 1e6;
        let mut upper = previous * 1e6;
        if lower < lower_floor {
            lower = lower_floor;
        }
        if upper < min_upper {
            upper = min_upper;
        }
        if upper > upper_ceiling {
            upper = upper_ceiling;
        }
        bounds.push((lower, upper));

        previous = DECAY * previous + (1.0 - DECAY) * resid * resid;
    }

    bounds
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

/// What one pass of the variance recursion produced.
struct Evaluation {
    /// Gaussian log-likelihood, or negative infinity off the surface.
    loglikelihood: f64,
    /// Residual of the final observation, for the one-step forecast.
    last_resid: f64,
    /// Conditional variance of the final observation, for the one-step forecast.
    last_sigma2: f64,
}

/// Runs the GARCH(1,1) recursion and accumulates the Gaussian log-likelihood.
///
/// The recursion carries only the previous squared residual and the previous
/// variance, so this keeps them as scalars rather than building a residual and
/// a variance vector per call. The optimiser evaluates this on the order of
/// thousands of times per fit, five times over for each finite-difference
/// gradient, so those two allocations dominated the fit.
fn evaluate(y: &[f64], params: &Params, cond: &Conditioning) -> Evaluation {
    let ln_tau = std::f64::consts::TAU.ln();
    let mut total = 0.0;
    let mut resid = 0.0;
    let mut previous_square = cond.backcast;
    let mut previous_sigma2 = cond.backcast;

    for (t, value) in y.iter().enumerate() {
        resid = value - params.mu;

        let raw = params.omega + params.alpha * previous_square + params.beta * previous_sigma2;
        let sigma2 = bounds_check(raw, cond.var_bounds[t]);
        if sigma2 <= 0.0 || !sigma2.is_finite() {
            return Evaluation {
                loglikelihood: f64::NEG_INFINITY,
                last_resid: resid,
                last_sigma2: sigma2,
            };
        }

        total += ln_tau + sigma2.ln() + (resid * resid) / sigma2;
        previous_square = resid * resid;
        previous_sigma2 = sigma2;
    }

    Evaluation {
        loglikelihood: -0.5 * total,
        last_resid: resid,
        last_sigma2: previous_sigma2,
    }
}

/// Gaussian log-likelihood of `y` under `params`.
fn loglikelihood(y: &[f64], params: &Params, cond: &Conditioning) -> f64 {
    evaluate(y, params, cond).loglikelihood
}

/// Picks starting values by the same grid search `arch` uses.
fn starting_values(resids: &[f64], cond: &Conditioning) -> Option<(f64, f64, f64)> {
    let target = cond.mean_square;
    let mut best: Option<(f64, (f64, f64, f64))> = None;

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

            // A strict comparison keeps the first of equal candidates, which is
            // what argmax picks in arch.
            if candidate.is_finite() && best.is_none_or(|(best, _)| candidate > best) {
                best = Some((candidate, (omega, alpha, beta)));
            }
        }
    }

    best.map(|(_, params)| params)
}

/// SciPy's relative finite-difference step: `sqrt(machine epsilon)`.
///
/// A wider central difference was measurably worse on these series: at this
/// curvature the added truncation error outweighs the gradient noise it
/// removes, so the step SciPy actually uses is also the one that agrees best.
const FD_REL_STEP: f64 = 1.490_116_119_384_765_6e-8;

/// Maximum objective evaluations before the fit is abandoned.
const MAX_EVALUATIONS: usize = 20_000;

/// How many times to restart SLSQP from its own answer.
const RESTARTS: usize = 8;

/// What the objective and constraint callbacks need to evaluate a point.
#[derive(Clone, Copy)]
struct Problem<'a> {
    y: &'a [f64],
    cond: &'a Conditioning,
}

/// Writes SciPy's two-point forward-difference gradient of `f` at `x` into `out`.
///
/// The step is `sqrt(eps) * sign(x) * max(1, |x|)`, signed as SciPy signs it,
/// and the probe is clipped into `bounds` the way SciPy clips points for SLSQP.
/// `value` is `f(x)`, the near side of the difference.
fn finite_difference_gradient(
    f: &impl Fn(&[f64]) -> f64,
    x: &[f64],
    value: f64,
    bounds: &[(f64, f64)],
    out: &mut [f64],
) {
    let mut probe = x.to_vec();

    for i in 0..x.len() {
        let sign = if x[i] >= 0.0 { 1.0 } else { -1.0 };
        let step = FD_REL_STEP * sign * x[i].abs().max(1.0);
        let (lower, upper) = bounds[i];

        probe[i] = (x[i] + step).clamp(lower, upper);
        let actual_step = probe[i] - x[i];
        out[i] = if actual_step == 0.0 {
            0.0
        } else {
            (f(&probe) - value) / actual_step
        };
        probe[i] = x[i];
    }
}

/// Fits the model with SLSQP, returning the optimal parameter vector.
fn optimize(start: &[f64; 4], y: &[f64], cond: &Conditioning) -> Result<Vec<f64>> {
    let (omega_lower, omega_upper) = omega_bounds(cond);
    let bounds = [
        (f64::NEG_INFINITY, f64::INFINITY),
        (omega_lower, omega_upper),
        (0.0, 1.0),
        (0.0, 1.0),
    ];

    let objective = |x: &[f64], gradient: Option<&mut [f64]>, problem: &mut Problem| -> f64 {
        let negative = |point: &[f64]| match natural_params(point, problem.cond) {
            Some(params) => -loglikelihood(problem.y, &params, problem.cond),
            None => f64::INFINITY,
        };
        let value = negative(x);

        if let Some(out) = gradient {
            finite_difference_gradient(&negative, x, value, &bounds, out);
        }

        value
    };

    // arch's constraint rows are `a . x - b >= 0` over (omega, alpha, beta);
    // SLSQP here wants them non-positive, so each is negated. The first three
    // repeat the box bounds, as they do in arch, because dropping them would
    // change the quadratic subproblem and so the path taken.
    let non_negative = |index: usize| {
        move |x: &[f64], gradient: Option<&mut [f64]>, _: &mut Problem| -> f64 {
            if let Some(g) = gradient {
                g.fill(0.0);
                g[index] = -1.0;
            }
            -x[index]
        }
    };
    let omega_non_negative = non_negative(1);
    let alpha_non_negative = non_negative(2);
    let beta_non_negative = non_negative(3);
    let persistence_below_one = |x: &[f64], gradient: Option<&mut [f64]>, _: &mut Problem| -> f64 {
        if let Some(g) = gradient {
            g.fill(0.0);
            g[2] = 1.0;
            g[3] = 1.0;
        }
        x[2] + x[3] - 1.0
    };
    let constraints: Vec<&dyn Func<Problem>> = vec![
        &omega_non_negative,
        &alpha_non_negative,
        &beta_non_negative,
        &persistence_below_one,
    ];

    let problem = Problem { y, cond };
    let mut best = start.to_vec();
    let mut best_value = f64::INFINITY;

    // SLSQP terminates on its own internal accuracy test, which can stop a
    // little short. Re-running from its own answer resets the approximated
    // Hessian and recovers the remainder; only an improvement is kept, so this
    // cannot move the fit into a different basin.
    for _ in 0..RESTARTS {
        let outcome = minimize(
            objective,
            &best,
            &bounds,
            &constraints,
            problem,
            MAX_EVALUATIONS,
            None,
        );
        // A failed search still carries its best point, which is the fit arch
        // would also report with a convergence warning rather than an error.
        let (point, value) = match outcome {
            Ok((_, point, value)) | Err((_, point, value)) => (point, value),
        };

        // A non-finite value must be rejected explicitly: `value >= best_value`
        // is false for NaN, which would otherwise accept it as an improvement
        // and restart the next round from a point off the likelihood surface.
        if !value.is_finite() || value >= best_value {
            break;
        }
        best_value = value;
        best = point;
    }

    if best_value.is_finite() {
        return Ok(best);
    }

    Err(Error::InvalidInput(
        "the GARCH search found no feasible point".to_owned(),
    ))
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
            let cond = Conditioning::new(&resids);
            let params = Params {
                mu: want[0],
                omega: want[1],
                alpha: want[2],
                beta: want[3],
            };

            let got_ll = loglikelihood(&y, &params, &cond);

            // The model, as distinct from the optimiser: at arch's own
            // parameters the two likelihoods must be the same number.
            assert!(
                (got_ll - want_ll).abs() < 1e-9,
                "{name}: got {got_ll}, arch reports {want_ll}"
            );
        }
    }

    #[test]
    fn fit_recovers_the_arch_optimum() {
        for (name, closes, want, want_ll) in garch_cases() {
            let returns = returns_of(&closes);
            let got = fit(&returns).expect("fit succeeds");

            // The fit must reach arch's optimum, give or take where SLSQP
            // stops. Being below arch by more than this means a different
            // optimum, which is the failure that matters here.
            assert!(
                got.loglikelihood - want_ll > -1e-2,
                "{name}: fitted log-likelihood {} is worse than arch's {want_ll}; \
                 got mu={} omega={} alpha={} beta={}, arch has {want:?}",
                got.loglikelihood,
                got.mu,
                got.omega,
                got.alpha,
                got.beta
            );
        }
    }
}
