//! Technical-analysis primitives, the Arcticfox counterpart of the `sc.SimpleMovAvg(...)` family.
//! Every function computes ONE bar (`i`) from the input array and, where it needs history, from its own earlier output,
//! so a study stays incremental: call it once per bar from the study function. Bars with no result yet hold NaN.
//! `inp` and `out` are full arrays; only `..=i` of `inp` is read.

pub const NAN: f64 = f64::NAN;

/// Moving-average type numbers; same numbering as Sierra Chart's `MOVAVGTYPE_*` so saved settings carry over.
pub const MA_EXP: i32 = 0;
pub const MA_LINREG: i32 = 1;
pub const MA_SIMPLE: i32 = 2;
pub const MA_WEIGHTED: i32 = 3;
pub const MA_WILDERS: i32 = 4;
pub const MA_SIMPLE_SKIP_ZEROS: i32 = 5;
pub const MA_SMOOTHED: i32 = 6;

#[inline]
fn prev(out: &[f64], i: usize) -> Option<f64> {
    (i > 0 && !out[i - 1].is_nan()).then(|| out[i - 1])
}

pub fn sum(inp: &[f64], i: usize, n: usize) -> f64 {
    inp[i + 1 - n.min(i + 1)..=i].iter().sum()
}

pub fn sma(inp: &[f64], out: &mut [f64], i: usize, n: usize) {
    // added up in 32 bits from the oldest value on, as Sierra Chart does
    out[i] = if i + 1 < n { NAN } else { (inp[i + 1 - n..=i].iter().fold(0f32, |t, x| t + *x as f32) / n as f32) as f64 };
}

/// Exponential average; its length grows with the bars until there are `n`, as in Sierra Chart.
pub fn ema(inp: &[f64], out: &mut [f64], i: usize, n: usize) {
    // rounded like the 32 bit numbers of Sierra Chart, so that what is made of small differences between averages is the same
    let k = 2.0 / (n.min(i + 1) as f32 + 1.0);
    out[i] = match prev(out, i) { Some(p) => p + k as f64 * (inp[i] - p), None => inp[i] } as f32 as f64;
}

/// Wilder's smoothing: SMA seed, then prev + (x - prev) / n.
pub fn wilder(inp: &[f64], out: &mut [f64], i: usize, n: usize) {
    out[i] = match prev(out, i) {
        Some(p) => p + (inp[i] - p) / n as f64,
        None if i + 1 >= n => sum(inp, i, n) / n as f64,
        None => NAN,
    };
}

pub fn wma(inp: &[f64], out: &mut [f64], i: usize, n: usize) {
    if i + 1 < n {
        out[i] = NAN;
        return;
    }
    let (mut s, mut w) = (0.0, 0.0);
    for k in 0..n {
        let wt = (n - k) as f64;
        s += inp[i - k] * wt;
        w += wt;
    }
    out[i] = s / w;
}

/// Least-squares line over the last `n` bars, value at bar `i`.
pub fn linreg(inp: &[f64], i: usize, n: usize) -> f64 {
    linreg_at(inp, i, n, 0.0)
}
/// Same, projected `ahead` bars past `i` (time series forecast).
pub fn linreg_at(inp: &[f64], i: usize, n: usize, ahead: f64) -> f64 {
    if i + 1 < n || n < 2 {
        return NAN;
    }
    let nf = n as f64;
    let (mut sy, mut sxy) = (0.0, 0.0);
    for k in 0..n {
        let y = inp[i + 1 - n + k];
        sy += y;
        sxy += k as f64 * y;
    }
    let sx = nf * (nf - 1.0) / 2.0;
    let sxx = (nf - 1.0) * nf * (2.0 * nf - 1.0) / 6.0;
    let slope = (nf * sxy - sx * sy) / (nf * sxx - sx * sx);
    let icpt = (sy - slope * sx) / nf;
    icpt + slope * (nf - 1.0 + ahead)
}
pub fn slope(inp: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n || n < 2 {
        return NAN;
    }
    let nf = n as f64;
    let (mut sy, mut sxy) = (0.0, 0.0);
    for k in 0..n {
        let y = inp[i + 1 - n + k];
        sy += y;
        sxy += k as f64 * y;
    }
    let sx = nf * (nf - 1.0) / 2.0;
    let sxx = (nf - 1.0) * nf * (2.0 * nf - 1.0) / 6.0;
    (nf * sxy - sx * sy) / (nf * sxx - sx * sx)
}

/// Population standard deviation over the last `n` bars (Sierra's StdDeviation).
pub fn stddev(inp: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n {
        return NAN;
    }
    let m = sum(inp, i, n) / n as f64;
    (inp[i + 1 - n..=i].iter().map(|v| (v - m) * (v - m)).sum::<f64>() / n as f64).sqrt()
}

pub fn highest(inp: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n { NAN } else { inp[i + 1 - n..=i].iter().cloned().fold(f64::MIN, f64::max) }
}
pub fn lowest(inp: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n { NAN } else { inp[i + 1 - n..=i].iter().cloned().fold(f64::MAX, f64::min) }
}
/// Bars since the highest / lowest value in the window (0 = this bar).
pub fn bars_since_highest(inp: &[f64], i: usize, n: usize) -> usize {
    let lo = i + 1 - n.min(i + 1);
    (lo..=i).rev().fold((0usize, f64::MIN), |(b, m), j| if inp[j] > m { (i - j, inp[j]) } else { (b, m) }).0
}
pub fn bars_since_lowest(inp: &[f64], i: usize, n: usize) -> usize {
    let lo = i + 1 - n.min(i + 1);
    (lo..=i).rev().fold((0usize, f64::MAX), |(b, m), j| if inp[j] < m { (i - j, inp[j]) } else { (b, m) }).0
}

pub fn true_range(h: &[f64], l: &[f64], c: &[f64], i: usize) -> f64 {
    if i == 0 { h[0] - l[0] } else { (h[i] - l[i]).max((h[i] - c[i - 1]).abs()).max((l[i] - c[i - 1]).abs()) }
}

/// Moving average chosen by `MA_*` number. `out` doubles as the recursive state, so one array per average.
pub fn movavg(kind: i32, inp: &[f64], out: &mut [f64], i: usize, n: usize) {
    match kind {
        MA_EXP => ema(inp, out, i, n),
        MA_LINREG => out[i] = linreg(inp, i, n),
        MA_WEIGHTED => wma(inp, out, i, n),
        MA_WILDERS | MA_SMOOTHED => wilder(inp, out, i, n),
        MA_SIMPLE_SKIP_ZEROS => {
            let w = &inp[i + 1 - n.min(i + 1)..=i];
            let nz: Vec<f64> = w.iter().cloned().filter(|v| *v != 0.0 && !v.is_nan()).collect();
            out[i] = if nz.is_empty() { NAN } else { nz.iter().sum::<f64>() / nz.len() as f64 };
        }
        _ => sma(inp, out, i, n),
    }
    // Sierra keeps averages in 32 bits: two that should be equal are, which decides what counts as a crossing
    out[i] = out[i] as f32 as f64;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sma_ema_wilder_wma() {
        let x = [1.0, 2.0, 3.0, 4.0, 5.0];
        let mut o = [0.0; 5];
        for i in 0..5 { sma(&x, &mut o, i, 3) }
        assert!(o[1].is_nan() && o[2] == 2.0 && o[4] == 4.0);
        for i in 0..5 { ema(&x, &mut o, i, 3) }
        assert_eq!(o[0], 1.0);
        assert!((o[1] - 5.0 / 3.0).abs() < 1e-6 && (o[2] - 7.0 / 3.0).abs() < 1e-6 && (o[3] - 19.0 / 6.0).abs() < 1e-6); // k = 2/3, then 0.5
        for i in 0..5 { wilder(&x, &mut o, i, 3) }
        assert!(o[1].is_nan() && o[2] == 2.0 && (o[3] - (2.0 + (4.0 - 2.0) / 3.0)).abs() < 1e-12);
        for i in 0..5 { wma(&x, &mut o, i, 3) }
        assert!((o[2] - (3.0 * 3.0 + 2.0 * 2.0 + 1.0) / 6.0).abs() < 1e-12);
    }
    #[test]
    fn regression_and_dev() {
        let x = [2.0, 4.0, 6.0, 8.0];
        assert!((linreg(&x, 3, 4) - 8.0).abs() < 1e-12);
        assert!((linreg_at(&x, 3, 4, 1.0) - 10.0).abs() < 1e-12);
        assert!((slope(&x, 3, 4) - 2.0).abs() < 1e-12);
        assert!((stddev(&[1.0, 3.0], 1, 2) - 1.0).abs() < 1e-12);
        assert_eq!(highest(&x, 3, 2), 8.0);
        assert_eq!(bars_since_lowest(&x, 3, 4), 3);
    }
}
