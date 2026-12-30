use crate::base::*;

fn di(sc: &mut Ctx, n: usize) -> (f64, f64) {
    let (b, i) = (sc.bars(), sc.index());
    let (pdm, mdm) = if i == 0 { (0.0, 0.0) } else {
        let (up, dn) = (b.h[i] - b.h[i - 1], b.l[i - 1] - b.l[i]);
        (if up > dn && up > 0.0 { up } else { 0.0 }, if dn > up && dn > 0.0 { dn } else { 0.0 })
    };
    sc.ex(1, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    sc.ex(1, 1)[i] = pdm;
    sc.ex(1, 2)[i] = mdm;
    ta::wilder(sc.ex(1, 0), sc.ex(0, 0), i, n);
    ta::wilder(sc.ex(1, 1), sc.ex(0, 1), i, n);
    ta::wilder(sc.ex(1, 2), sc.ex(0, 2), i, n);
    let tr = sc.ex(0, 0)[i];
    if tr.is_nan() || tr == 0.0 { return (f64::NAN, f64::NAN); }
    (100.0 * sc.ex(0, 1)[i] / tr, 100.0 * sc.ex(0, 2)[i] / tr)
}

pub fn dmi(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "DI+", GREEN);
    line(sc, 1, "DI-", RED);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let (p, m) = di(sc, n);
    sc.out(0)[i] = p;
    sc.out(1)[i] = m;
}

fn adx_calc(sc: &mut Ctx, n: usize, m: usize) {
    let i = sc.index();
    let (p, mi) = di(sc, n);
    sc.out(1)[i] = p;
    sc.out(2)[i] = mi;
    let dx = if p.is_nan() || p + mi == 0.0 { f64::NAN } else { 100.0 * (p - mi).abs() / (p + mi) };
    sc.ex(0, 3)[i] = dx;
    let o = sc.out(0);
    let valid = (0..=i).rev().take(m).take_while(|&j| !sc.ex(0, 3)[j].is_nan()).count();
    o[i] = if dx.is_nan() { f64::NAN } else if i > 0 && !o[i - 1].is_nan() { (o[i - 1] * (m as f64 - 1.0) + dx) / m as f64 } else if valid >= m { sc.ex(0, 3)[i + 1 - m..=i].iter().sum::<f64>() / m as f64 } else { f64::NAN };
}

pub fn adx(sc: &mut Ctx) {
    let n = len_in(sc, 0, "DX Length", 14);
    let m = len_in(sc, 1, "DX Mov Avg Length", 14);
    line(sc, 0, "ADX", ORANGE);
    hidden(sc, 1);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    adx_calc(sc, n, m);
}

pub fn adxr(sc: &mut Ctx) {
    let n = len_in(sc, 0, "DX Length", 14);
    let m = len_in(sc, 1, "DX Mov Avg Length", 14);
    let r = len_in(sc, 2, "ADXR Interval", 14);
    line(sc, 0, "ADXR", ORANGE);
    hidden(sc, 1);
    hidden(sc, 2);
    hidden(sc, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    adx_calc_into(sc, n, m);
    let i = sc.index();
    let a = sc.out(1);
    sc.out(0)[i] = if i < r || a[i - r].is_nan() || a[i].is_nan() { f64::NAN } else { (a[i] + a[i - r]) / 2.0 };
}
fn adx_calc_into(sc: &mut Ctx, n: usize, m: usize) {
    let i = sc.index();
    let (p, mi) = di(sc, n);
    let dx = if p.is_nan() || p + mi == 0.0 { f64::NAN } else { 100.0 * (p - mi).abs() / (p + mi) };
    sc.ex(0, 3)[i] = dx;
    let o = sc.out(1);
    let valid = (0..=i).rev().take(m).take_while(|&j| !sc.ex(0, 3)[j].is_nan()).count();
    o[i] = if dx.is_nan() { f64::NAN } else if i > 0 && !o[i - 1].is_nan() { (o[i - 1] * (m as f64 - 1.0) + dx) / m as f64 } else if valid >= m { sc.ex(0, 3)[i + 1 - m..=i].iter().sum::<f64>() / m as f64 } else { f64::NAN };
}

pub fn vortex(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Vortex Length", 21);
    line(sc, 0, "VI+", GREEN);
    line(sc, 1, "VI-", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = if i == 0 { 0.0 } else { (b.h[i] - b.l[i - 1]).abs() };
    sc.ex(0, 1)[i] = if i == 0 { 0.0 } else { (b.l[i] - b.h[i - 1]).abs() };
    sc.ex(0, 2)[i] = ta::true_range(b.h, b.l, b.c, i);
    if i < n { nan(sc, 0); nan(sc, 1); return; }
    let tr = ta::sum(sc.ex(0, 2), i, n);
    sc.out(0)[i] = if tr == 0.0 { f64::NAN } else { ta::sum(sc.ex(0, 0), i, n) / tr };
    sc.out(1)[i] = if tr == 0.0 { f64::NAN } else { ta::sum(sc.ex(0, 1), i, n) / tr };
}
