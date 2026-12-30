pub use crate::base::*;
pub use std::f64::consts::PI;

pub struct In<'a, 'b> {
    sc: &'a mut Ctx<'b>,
    k: usize,
}
impl<'a, 'b> In<'a, 'b> {
    pub fn new(sc: &'a mut Ctx<'b>) -> Self {
        In { sc, k: 0 }
    }
    fn slot(&mut self) -> usize {
        self.k += 1;
        self.k - 1
    }
    pub fn n(&mut self, name: &str, def: i32) -> usize {
        self.int(name, def, 1, MAXL) as usize
    }
    pub fn int(&mut self, name: &str, def: i32, lo: i32, hi: i32) -> i32 {
        let k = self.slot();
        self.sc.input_int(k, name, def, lo..=hi)
    }
    pub fn f(&mut self, name: &str, def: f64) -> f64 {
        let k = self.slot();
        self.sc.input_float(k, name, def, -1e9..=1e9)
    }
    pub fn src(&mut self, def: i32) -> i32 {
        let k = self.slot();
        src_in(self.sc, k, def)
    }
    pub fn ma(&mut self, def: i32) -> i32 {
        let k = self.slot();
        ma_in(self.sc, k, def)
    }
    pub fn list(&mut self, name: &str, def: i32, c: &'static std::ffi::CStr) -> i32 {
        let k = self.slot();
        self.sc.input_list(k, name, def, c)
    }
    pub fn study(&mut self, name: &str) -> (i32, i32) {
        let k = self.slot();
        self.slot();
        self.sc.input_study(k, name)
    }
}

macro_rules! go {
    ($sc:ident, $pane:expr, $($n:expr => $c:expr),+ $(,)?) => {{
        if $pane { pane($sc); }
        let mut k = 0;
        $( line($sc, k, $n, $c); k += 1; )+
        let _ = k;
        if $sc.set_defaults() { return; }
        ($sc.bars(), $sc.index())
    }};
}
pub(crate) use go;

pub fn styled(sc: &mut Ctx, slot: usize, name: &str, d: Draw, color: u32, w: u32) {
    sc.subgraph(slot, name, d, color, w);
}
pub fn new_day(b: &Bars, i: usize) -> bool {
    i == 0 || b.day[i] != b.day[i - 1]
}
pub fn prev(a: &[f64], i: usize) -> f64 {
    if i > 0 { a[i - 1] } else { f64::NAN }
}
pub fn div(a: f64, b: f64) -> f64 {
    if b == 0.0 || !b.is_finite() { 0.0 } else { a / b }
}
pub fn mean(a: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n { f64::NAN } else { ta::sum(a, i, n) / n as f64 }
}
pub fn tint(sc: &Ctx, slot: usize, up: bool) {
    sc.color(slot, sc.index(), if up { GREEN } else { RED });
}
pub fn cci(a: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n { return f64::NAN; }
    let m = ta::sum(a, i, n) / n as f64;
    let d = a[i + 1 - n..=i].iter().map(|x| (x - m).abs()).sum::<f64>() / n as f64;
    div(a[i] - m, 0.015 * d)
}
pub fn stoch(b: &Bars, i: usize, n: usize) -> f64 {
    let n = n.min(i + 1);
    let (h, l) = (ta::highest(b.h, i, n), ta::lowest(b.l, i, n));
    if h > l { (b.c[i] - l) / (h - l) * 100.0 } else { 50.0 }
}
pub fn atr(b: &Bars, i: usize, n: usize, tr: &mut [f64], out: &mut [f64]) -> f64 {
    tr[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::wilder(tr, out, i, n);
    out[i]
}
