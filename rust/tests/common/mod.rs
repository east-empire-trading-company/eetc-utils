//! Shared access to the cross-language test vectors in `testdata/vectors.json`.

use std::path::PathBuf;
use std::sync::LazyLock;

use serde_json::Value;

/// Relative tolerance for comparing against the Python implementation.
///
/// Both sides evaluate the same formulas in IEEE 754 doubles, so anything
/// beyond rounding noise means the implementations have genuinely diverged.
pub const TOLERANCE: f64 = 1e-12;

static VECTORS: LazyLock<Value> = LazyLock::new(|| {
    let path: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate lives in rust/, so it has a parent")
        .join("testdata")
        .join("vectors.json");
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {}: {e}. Run scripts/generate_vectors.py",
            path.display()
        )
    });

    serde_json::from_str(&raw).expect("vectors.json is valid JSON")
});

/// Returns the cases recorded for `name`, panicking if there are none.
pub fn cases(name: &str) -> &'static [Value] {
    VECTORS
        .get(name)
        .unwrap_or_else(|| panic!("vectors.json has no cases for {name}"))
        .as_array()
        .unwrap_or_else(|| panic!("{name} is not an array of cases"))
        .as_slice()
}

/// Asserts `actual` matches `expected` to within [`TOLERANCE`], relatively.
///
/// `case` identifies the failing row, since these run as tables.
pub fn assert_close(actual: f64, expected: f64, case: &Value) {
    let scale = expected.abs().max(1.0);
    let diff = (actual - expected).abs();

    assert!(
        diff <= TOLERANCE * scale,
        "diverged from the Python implementation by {diff:e}\n  \
         actual:   {actual}\n  expected: {expected}\n  case:     {case}"
    );
}

/// Returns the named argument of `case` as an `f64`.
pub fn arg(case: &Value, name: &str) -> f64 {
    case["args"][name]
        .as_f64()
        .unwrap_or_else(|| panic!("case has no f64 argument {name}: {case}"))
}

/// Returns the `expected` field of `case` as an `f64`.
pub fn expected(case: &Value) -> f64 {
    case["expected"]
        .as_f64()
        .unwrap_or_else(|| panic!("case has no f64 expected value: {case}"))
}
