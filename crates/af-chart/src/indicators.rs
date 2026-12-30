use af_core::Bar;

pub fn volume(bars: &[Bar]) -> Vec<f64> {
    bars.iter().map(|b| b.vol as f64).collect()
}

pub fn sma(x: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; x.len()];
    let mut sum = 0.0;
    for i in 0..x.len() {
        sum += x[i];
        if i >= n {
            sum -= x[i - n];
        }
        if n > 0 && i + 1 >= n {
            out[i] = sum / n as f64;
        }
    }
    out
}

pub fn ema(x: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; x.len()];
    if n == 0 || x.len() < n {
        return out;
    }
    let k = 2.0 / (n as f64 + 1.0);
    let mut e = x[..n].iter().sum::<f64>() / n as f64;
    out[n - 1] = e;
    for i in n..x.len() {
        e = x[i] * k + e * (1.0 - k);
        out[i] = e;
    }
    out
}

pub fn vwap(bars: &[Bar], session_ns: i64, origin: i64) -> Vec<f64> {
    let (mut pv, mut v, mut cur) = (0.0, 0.0, i64::MIN);
    bars.iter().map(|b| {
        let s = (b.ts - origin).div_euclid(session_ns);
        if s != cur {
            (pv, v, cur) = (0.0, 0.0, s);
        }
        let tp = (b.h + b.l + b.c) as f64 / 3.0;
        pv += tp * b.vol as f64;
        v += b.vol as f64;
        if v == 0.0 { f64::NAN } else { pv / v }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &[f64], b: &[f64]) {
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b) {
            assert!((x.is_nan() && y.is_nan()) || (x - y).abs() < 1e-9, "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn sma_hand() {
        close(&sma(&[1.0, 2.0, 3.0, 4.0, 5.0], 3), &[f64::NAN, f64::NAN, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn ema_hand() {
        close(&ema(&[1.0, 2.0, 3.0, 4.0, 5.0], 3), &[f64::NAN, f64::NAN, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn vwap_resets_each_session() {
        let b = |ts, h, l, c, vol| Bar { ts, o: c, h, l, c, vol, bid_vol: 0, ask_vol: 0, trades: 1, near: [0; 2] };
        let bars = [b(0, 10, 10, 10, 1), b(1, 20, 20, 20, 3), b(2, 30, 30, 30, 5)];
        close(&vwap(&bars, 2, 0), &[10.0, 17.5, 30.0]);
    }
}
