//! Number text in the same form as Python (repr, %g, %f) and exact sums.

/// Split Rust exponent text such as "1.2003e1" into the digits "12003" and the exponent 1.
fn sci_parts(text: &str) -> (String, i32) {
    let mut parts = text.split('e');
    let mant = parts.next().unwrap_or("0");
    let exp: i32 = parts.next().unwrap_or("0").parse().unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    (digits, exp)
}

/// Exponent text in the Python form: sign and at least two digits ("e-05", "e+16").
fn exp_text(exp: i32) -> String {
    let sign = if exp < 0 { '-' } else { '+' };
    format!("{}{:02}", sign, exp.abs())
}

/// The shortest text that gives the same float, in the form of Python repr().
pub fn py_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".to_string() } else { "0.0".to_string() };
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let (digits, exp) = sci_parts(&format!("{:e}", x.abs()));
    let body = if (-4..16).contains(&exp) {
        if exp >= 0 {
            let int_len = (exp + 1) as usize;
            if digits.len() <= int_len {
                format!("{}{}.0", digits, "0".repeat(int_len - digits.len()))
            } else {
                format!("{}.{}", &digits[..int_len], &digits[int_len..])
            }
        } else {
            format!("0.{}{}", "0".repeat((-exp - 1) as usize), digits)
        }
    } else {
        let mant = if digits.len() > 1 {
            format!("{}.{}", &digits[..1], &digits[1..])
        } else {
            digits.clone()
        };
        format!("{}e{}", mant, exp_text(exp))
    };
    format!("{}{}", sign, body)
}

/// Remove trailing zeros (and a trailing point) from text that has a decimal point.
fn strip_zeros(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text.to_string()
    }
}

/// Python format(x, ".{prec}g").
pub fn fmt_g(x: f64, prec: usize) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".to_string() } else { "0".to_string() };
    }
    let p = if prec == 0 { 1 } else { prec };
    let sci = format!("{:.*e}", p - 1, x);
    let epos = match sci.find('e') {
        Some(k) => k,
        None => return sci,
    };
    let exp: i32 = sci[epos + 1..].parse().unwrap_or(0);
    if exp >= -4 && exp < p as i32 {
        let decimals = (p as i32 - 1 - exp) as usize;
        strip_zeros(&format!("{:.*}", decimals, x))
    } else {
        format!("{}e{}", strip_zeros(&sci[..epos]), exp_text(exp))
    }
}

/// Python format(x, ".{dec}f").
pub fn fmt_f(x: f64, dec: usize) -> String {
    format!("{:.*}", dec, x)
}

/// Correctly rounded sum (the algorithm of Python math.fsum).
pub fn fsum(values: &[f64]) -> f64 {
    let mut partials: Vec<f64> = Vec::new();
    for v in values.iter() {
        let mut x = *v;
        let mut i = 0;
        for j in 0..partials.len() {
            let mut y = partials[j];
            if x.abs() < y.abs() {
                let t = x;
                x = y;
                y = t;
            }
            let hi = x + y;
            let lo = y - (hi - x);
            if lo != 0.0 {
                partials[i] = lo;
                i += 1;
            }
            x = hi;
        }
        partials.truncate(i);
        partials.push(x);
    }
    let mut n = partials.len();
    if n == 0 {
        return 0.0;
    }
    n -= 1;
    let mut hi = partials[n];
    let mut lo = 0.0;
    while n > 0 {
        let x = hi;
        n -= 1;
        let y = partials[n];
        hi = x + y;
        let yr = hi - x;
        lo = y - yr;
        if lo != 0.0 {
            break;
        }
    }
    // Make half-even rounding work across more than one partial.
    if n > 0 && ((lo < 0.0 && partials[n - 1] < 0.0) || (lo > 0.0 && partials[n - 1] > 0.0)) {
        let y = lo * 2.0;
        let x = hi + y;
        let yr = x - hi;
        if y == yr {
            hi = x;
        }
    }
    hi
}

/// Compensated sum, the same as the built-in sum() of floats in Python 3.12 and later.
pub fn neumaier_sum(values: &[f64]) -> f64 {
    let mut f = 0.0;
    let mut c = 0.0;
    for v in values.iter() {
        let x = *v;
        let t = f + x;
        if f.abs() >= x.abs() {
            c += (f - t) + x;
        } else {
            c += (x - t) + f;
        }
        f = t;
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    f
}

/// Mean with a correctly rounded sum (Python statistics.fmean).
pub fn mean(values: &[f64]) -> f64 {
    fsum(values) / values.len() as f64
}

/// Sample standard deviation (n - 1), the same as Python statistics.stdev to about 1e-15.
pub fn stdev(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 2 {
        return 0.0;
    }
    let first = values[0];
    if values.iter().all(|v| *v == first) {
        return 0.0;
    }
    let nf = n as f64;
    let c = fsum(values) / nf;
    let dev: Vec<f64> = values.iter().map(|v| *v - c).collect();
    let sq: Vec<f64> = dev.iter().map(|d| *d * *d).collect();
    let s1 = fsum(&dev);
    let ss = fsum(&sq) - s1 * s1 / nf;
    if ss <= 0.0 {
        return 0.0;
    }
    (ss / (nf - 1.0)).sqrt()
}

/// erf(x) for 0 <= x < 1.5, from a series with positive terms only.
fn erf_series(x: f64) -> f64 {
    let mut term = x;
    let mut sum = x;
    let mut n = 0;
    while n < 300 {
        n += 1;
        term *= 2.0 * x * x / (2 * n + 1) as f64;
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    2.0 / std::f64::consts::PI.sqrt() * (-x * x).exp() * sum
}

/// Complementary error function (relative error about 1e-12 or better).
pub fn erfc(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x < 0.0 {
        return 2.0 - erfc(-x);
    }
    if x < 1.5 {
        return 1.0 - erf_series(x);
    }
    if x > 27.0 {
        return 0.0;
    }
    // Continued fraction, evaluated from the tail.
    let mut t = x;
    let mut k = 80;
    while k >= 1 {
        t = x + (k as f64 / 2.0) / t;
        k -= 1;
    }
    (-x * x).exp() / std::f64::consts::PI.sqrt() / t
}

/// Standard normal CDF, the same formula as Python NormalDist().cdf.
pub fn normal_cdf(z: f64) -> f64 {
    0.5 * erfc((0.0 - z) / 2.0f64.sqrt())
}
