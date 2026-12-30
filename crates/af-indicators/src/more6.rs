use crate::base::*;

fn pat(sc: &mut Ctx, name: &str, f: fn(&Bars, usize) -> f64) {
    bars_sg(sc, 0, name, GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if i < 2 { 0.0 } else { f(&b, i) };
}
fn body(b: &Bars, i: usize) -> f64 { (b.c[i] - b.o[i]).abs() }
fn rng(b: &Bars, i: usize) -> f64 { b.h[i] - b.l[i] }
fn bull(b: &Bars, i: usize) -> bool { b.c[i] > b.o[i] }
fn bear(b: &Bars, i: usize) -> bool { b.c[i] < b.o[i] }

pub fn doji(sc: &mut Ctx) { pat(sc, "Doji", |b, i| if rng(b, i) > 0.0 && body(b, i) <= 0.1 * rng(b, i) { 1.0 } else { 0.0 }) }
pub fn hammer(sc: &mut Ctx) {
    pat(sc, "Hammer (+1) / Hanging Man (-1)", |b, i| {
        let (bd, lo) = (body(b, i), b.o[i].min(b.c[i]) - b.l[i]);
        let up = b.h[i] - b.o[i].max(b.c[i]);
        if bd > 0.0 && lo >= 2.0 * bd && up <= 0.3 * bd { if b.c[i - 1] < b.c[i - 2] { 1.0 } else { -1.0 } } else { 0.0 }
    })
}
pub fn shooting_star(sc: &mut Ctx) {
    pat(sc, "Shooting Star (-1) / Inverted Hammer (+1)", |b, i| {
        let (bd, up) = (body(b, i), b.h[i] - b.o[i].max(b.c[i]));
        let lo = b.o[i].min(b.c[i]) - b.l[i];
        if bd > 0.0 && up >= 2.0 * bd && lo <= 0.3 * bd { if b.c[i - 1] > b.c[i - 2] { -1.0 } else { 1.0 } } else { 0.0 }
    })
}
pub fn engulfing(sc: &mut Ctx) {
    pat(sc, "Engulfing", |b, i| {
        if bear(b, i - 1) && bull(b, i) && b.c[i] >= b.o[i - 1] && b.o[i] <= b.c[i - 1] { 1.0 }
        else if bull(b, i - 1) && bear(b, i) && b.o[i] >= b.c[i - 1] && b.c[i] <= b.o[i - 1] { -1.0 } else { 0.0 }
    })
}
pub fn harami(sc: &mut Ctx) {
    pat(sc, "Harami", |b, i| {
        let (hi, lo) = (b.o[i - 1].max(b.c[i - 1]), b.o[i - 1].min(b.c[i - 1]));
        let inside = b.o[i].max(b.c[i]) < hi && b.o[i].min(b.c[i]) > lo;
        if !inside { 0.0 } else if bear(b, i - 1) && bull(b, i) { 1.0 } else if bull(b, i - 1) && bear(b, i) { -1.0 } else { 0.0 }
    })
}
pub fn morning_evening_star(sc: &mut Ctx) {
    pat(sc, "Morning (+1) / Evening (-1) Star", |b, i| {
        let small = body(b, i - 1) <= 0.3 * body(b, i - 2).max(1e-12);
        let mid2 = (b.o[i - 2] + b.c[i - 2]) / 2.0;
        if small && bear(b, i - 2) && bull(b, i) && b.c[i] > mid2 { 1.0 }
        else if small && bull(b, i - 2) && bear(b, i) && b.c[i] < mid2 { -1.0 } else { 0.0 }
    })
}
pub fn three_soldiers_crows(sc: &mut Ctx) {
    pat(sc, "Three White Soldiers (+1) / Black Crows (-1)", |b, i| {
        if (i - 2..=i).all(|j| bull(b, j)) && b.c[i] > b.c[i - 1] && b.c[i - 1] > b.c[i - 2] { 1.0 }
        else if (i - 2..=i).all(|j| bear(b, j)) && b.c[i] < b.c[i - 1] && b.c[i - 1] < b.c[i - 2] { -1.0 } else { 0.0 }
    })
}
pub fn piercing_dark_cloud(sc: &mut Ctx) {
    pat(sc, "Piercing Line (+1) / Dark Cloud Cover (-1)", |b, i| {
        let mid = (b.o[i - 1] + b.c[i - 1]) / 2.0;
        if bear(b, i - 1) && bull(b, i) && b.o[i] < b.c[i - 1] && b.c[i] > mid && b.c[i] < b.o[i - 1] { 1.0 }
        else if bull(b, i - 1) && bear(b, i) && b.o[i] > b.c[i - 1] && b.c[i] < mid && b.c[i] > b.o[i - 1] { -1.0 } else { 0.0 }
    })
}
pub fn marubozu(sc: &mut Ctx) {
    pat(sc, "Marubozu", |b, i| if rng(b, i) > 0.0 && body(b, i) >= 0.95 * rng(b, i) { if bull(b, i) { 1.0 } else { -1.0 } } else { 0.0 })
}
pub fn island_reversal(sc: &mut Ctx) {
    pat(sc, "Island Reversal", |b, i| {
        if b.l[i - 1] > b.h[i - 2] && b.h[i] < b.l[i - 1] { -1.0 }
        else if b.h[i - 1] < b.l[i - 2] && b.l[i] > b.h[i - 1] { 1.0 } else { 0.0 }
    })
}
pub fn gap(sc: &mut Ctx) {
    pat(sc, "Gap Up (+1) / Gap Down (-1)", |b, i| if b.l[i] > b.h[i - 1] { 1.0 } else if b.h[i] < b.l[i - 1] { -1.0 } else { 0.0 })
}
