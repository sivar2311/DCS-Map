//! Python number semantics the port must reproduce exactly.

/// Python float modulo (result has the sign of the divisor)
pub fn pmod(a: f64, b: f64) -> f64 {
    let m = a % b;
    if m != 0.0 && ((b < 0.0) != (m < 0.0)) {
        m + b
    } else {
        m
    }
}

/// Python round(x): to the nearest integer, halves to even
pub fn round0(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 {
        let f = x.floor();
        if (f as i64) % 2 == 0 {
            f as i64
        } else {
            f as i64 + 1
        }
    } else {
        r as i64
    }
}

/// Python round(x, n) (the exact binary value rounded to n decimals, as float formatting does)
pub fn round_n(x: f64, n: usize) -> f64 {
    format!("{x:.n$}").parse().unwrap_or(x)
}

/// first minimum by key (Python min with key returns the first one)
pub fn min_by_key<T, F: Fn(&T) -> f64>(v: &[T], f: F) -> Option<&T> {
    let mut best: Option<(&T, f64)> = None;
    for x in v {
        let k = f(x);
        if best.as_ref().map_or(true, |b| k < b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// first maximum by key (Python max with key returns the first one)
pub fn max_by_key<T, F: Fn(&T) -> f64>(v: &[T], f: F) -> Option<&T> {
    let mut best: Option<(&T, f64)> = None;
    for x in v {
        let k = f(x);
        if best.as_ref().map_or(true, |b| k > b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}
