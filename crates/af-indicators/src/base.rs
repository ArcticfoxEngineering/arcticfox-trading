pub use af_sdk::sys::{AF_DECL_BARS, AF_DECL_MAIN_PRICE, AF_DECL_SEPARATE_PANE, AF_DECL_UNDERNEATH};
pub use af_sdk::{rgb, ta, Bars, Ctx, Draw};

pub const MAXL: i32 = 5000;
pub const MA_TYPES: &std::ffi::CStr = c"Exponential;Linear Regression;Simple;Weighted;Wilders;Simple - Skip Zeros;Smoothed";
pub const ORANGE: u32 = rgb(255, 170, 0);
pub const BLUE: u32 = rgb(80, 180, 255);
pub const PURPLE: u32 = rgb(200, 100, 230);
pub const GREEN: u32 = rgb(40, 180, 110);
pub const RED: u32 = rgb(220, 70, 80);
pub const YELLOW: u32 = rgb(230, 210, 80);
pub const GRAY: u32 = rgb(140, 145, 155);
pub const WHITE: u32 = rgb(230, 232, 236);

pub fn px(b: &Bars, s: i32, i: usize) -> f64 {
    match s {
        0 => b.o[i],
        1 => b.h[i],
        2 => b.l[i],
        3 => b.c[i],
        4 => b.v[i],
        5 => (b.h[i] + b.l[i]) / 2.0,
        6 => (b.h[i] + b.l[i] + b.c[i]) / 3.0,
        _ => (b.o[i] + b.h[i] + b.l[i] + b.c[i]) / 4.0,
    }
}
pub fn feed(sc: &Ctx, s: i32) -> &'static [f64] {
    let (b, i) = (sc.bars(), sc.index());
    let a = sc.ex(0, 3);
    a[i] = px(&b, s, i);
    a
}
pub fn src_in(sc: &mut Ctx, slot: usize, def: i32) -> i32 {
    sc.input_list(slot, "Input Data", def, c"Open;High;Low;Last;Volume;HL Avg;HLC Avg;OHLC Avg")
}
pub fn len_in(sc: &mut Ctx, slot: usize, name: &str, def: i32) -> usize {
    sc.input_int(slot, name, def, 1..=MAXL) as usize
}
pub fn ma_in(sc: &mut Ctx, slot: usize, def: i32) -> i32 {
    sc.input_list(slot, "Moving Average Type", def, MA_TYPES)
}
pub fn line(sc: &mut Ctx, slot: usize, name: &str, color: u32) {
    sc.subgraph(slot, name, Draw::Line, color, 1);
}
pub fn bars_sg(sc: &mut Ctx, slot: usize, name: &str, color: u32) {
    sc.subgraph(slot, name, Draw::Histogram, color, 1);
}
pub fn hidden(sc: &mut Ctx, slot: usize) {
    sc.subgraph(slot, "", Draw::Hidden, 0, 1);
}
pub fn pane(sc: &mut Ctx) {
    sc.declare(AF_DECL_SEPARATE_PANE);
}
pub fn level(sc: &Ctx, slot: usize, v: f64) {
    sc.out(slot)[sc.index()] = v;
}
pub fn nan(sc: &Ctx, slot: usize) {
    sc.out(slot)[sc.index()] = f64::NAN;
}
