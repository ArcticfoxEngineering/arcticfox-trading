use crate::t1::{cci, dmi};
use crate::t2::stoch;
use crate::t3::{avg, cross, grow};
use crate::t5::deal;
use crate::tab::*;
use af_sdk::sys::{AfDraw, AfOrder, AF_LINE, AF_ORDER_FLATTEN, AF_RAY, AF_RECT, AF_TEXT, AF_TRIANGLE};

const YELLOW: u32 = 0xffff00;
const WHITE: u32 = 0xffffff;
const KHAKI: u32 = 0xf0e68c;
const STEEL: u32 = 0xb0c4de;
const GOLDENROD: u32 = 0xdaa520;
const MAGENTA: u32 = 0xff00ff;

struct Pen<'a, 'b, 'c> {
    s: &'a St<'b, 'c>,
    id: std::cell::Cell<i32>,
}
impl Pen<'_, '_, '_> {
    fn put(&self, d: AfDraw, text: &str) {
        self.id.set(self.id.get() + 1);
        self.s.sc.draw(AfDraw { id: self.id.get(), ..d }, text);
    }
    fn back(&self, k: usize) -> usize {
        (self.s.i + 1).saturating_sub(k)
    }
    fn stroke(&self, kind: u32, a: (f64, f64), b: (f64, f64), color: u32, width: u32, align: u32) {
        self.put(AfDraw { kind, bar1: a.0.round() as i32, y1: a.1, bar2: b.0.round() as i32, y2: b.1, color, width, align, ..Default::default() }, "");
    }
    fn line(&self, a: (usize, f64), b: (usize, f64), color: u32, width: u32) {
        self.stroke(AF_LINE, (a.0 as f64, a.1), (b.0 as f64, b.1), color, width, 0);
    }
    fn ray(&self, a: (usize, f64), b: (usize, f64), color: u32, width: u32) {
        self.stroke(AF_RAY, (a.0 as f64, a.1), (b.0 as f64, b.1), color, width, 0);
    }
    fn level(&self, y: f64, color: u32, width: u32, style: u32) {
        self.stroke(AF_RAY, (0.0, y), (1.0, y), color, width, style);
    }
    fn upright(&self, bar: usize, color: u32, width: u32) {
        self.line((bar, -1e12), (bar, 1e12), color, width);
    }
    fn text(&self, bar: usize, y: f64, text: &str, color: u32, size: u32, align: u32) {
        self.put(AfDraw { kind: AF_TEXT, bar1: bar as i32, y1: y, color, width: size, align, ..Default::default() }, text);
    }
}
fn show(s: &St, least: usize, f: impl FnOnce(&Pen)) {
    if s.sc.is_last_bar() && s.i + 1 > least { f(&Pen { s, id: Default::default() }); }
}
fn pitchfork(s: &St, forward: usize, width: u32) {
    show(s, 60, |p| {
        let (a, b, green) = (p.back(50), &s.b, 0x00c800);
        let z = a + forward;
        let (top, low) = (b.h[a], b.l[a]);
        let (mid, half) = ((top + low) / 2.0, (top - low) / 2.0);
        p.ray((a, b.c[a]), (z, mid), green, width);
        p.line((z, top), (z, low), green, width);
        for (q, color) in [(1.0, green), (-1.0, green), (1.5, YELLOW), (-1.5, MAGENTA)] {
            let y = mid + q * half;
            p.ray((z, y), (z + forward, y + mid - b.c[a]), color, width);
        }
    });
}
fn price_levels(s: &St, p: &Pen, begin: f64, end: f64, count: usize, retrace: bool) {
    for k in 0..count {
        let q = k as f64 * 10.0;
        let y = if retrace { end + (begin - end) * q / 100.0 } else { begin + (end - begin) * q / 100.0 };
        p.level(y, MAGENTA, 1, 0);
        p.text(s.i, y, &format!("{q:.1}% {}", s.price(y)), MAGENTA, 9, 0);
    }
}

fn closed(s: &St) -> Option<usize> {
    let (i, x) = (s.i, s.x(5));
    if i < 2 || x[i - 1] != 0.0 { return None; }
    x[i - 1] = 1.0;
    (!s.sc.is_full_recalc()).then_some(i - 1)
}
fn enter(s: &St, a: &[f64], b: &[f64], marks: (usize, usize), parts: &[(f64, f64, f64)], reversing: bool, why: &str) {
    s.sets(&[(marks.0, 0.0), (marks.1, 0.0)]);
    if !s.yes(0) { return; }
    let Some(m) = closed(s) else { return };
    let side = cross(a, b, m) as f64;
    if side == 0.0 { return; }
    let p = s.sc.position().unwrap_or_default();
    if p.qty * side > 0.0 || !reversing && (p.qty != 0.0 || p.working > 0) { return; }
    let mut sent = false;
    for (qty, target, stop) in parts {
        let o = AfOrder { qty: side * (qty + if reversing { p.qty.abs() } else { 0.0 }), target: target * s.tick(), stop: stop * s.tick(), ..Default::default() };
        sent |= s.sc.order(if reversing { AfOrder { kind: 1, price: s.sc.quote().map_or(s.b.c[s.i], |q| if side > 0.0 { q.ask } else { q.bid }), ..o } } else { o });
    }
    if !sent { return; }
    s.sc.log(&format!("{why}: {} at the market (simulated)", if side > 0.0 { "buy" } else { "sell" }));
    if side > 0.0 { s.o(marks.0)[m] = s.b.l[m]; } else { s.o(marks.1)[m] = s.b.h[m]; }
}
fn enter_average(s: &St, parts: &[(f64, f64, f64)], why: &str) {
    s.ma(2, s.b.c, s.o(4), 10);
    enter(s, s.b.c, s.o(4), (0, 2), parts, false, why);
}
fn bid_below(s: &St, qty: f64, below: f64, target: f64, stop: f64, why: &str) {
    s.sets(&[(0, 0.0), (1, 0.0), (2, 0.0), (3, 0.0)]);
    if !s.yes(0) || !s.sc.is_last_bar() || s.sc.is_full_recalc() { return; }
    let p = s.sc.position().unwrap_or_default();
    if p.qty != 0.0 || p.working > 0 { return; }
    let t = s.tick();
    let price = s.b.c[s.i] - below * t;
    if s.sc.order(AfOrder { kind: 1, qty, price, target: target * t, stop: stop * t, ..Default::default() }) { s.sc.log(&format!("{why}: buy limit {} (simulated)", s.price(price))); }
}
fn say(s: &St, t: impl FnOnce() -> String) {
    if s.sc.is_last_bar() && s.sc.is_full_recalc() { s.sc.log(&t()); }
}

studies! {
    draw_add, "UseTool Example: Add Line Drawing at Every Update", 1, |s, i| {
        if !s.sc.is_last_bar() || i < 20 { return; }
        let k = s.sc.keep();
        if s.sc.is_full_recalc() || k[1] == 0.0 { (k[0], k[1]) = (0.0, s.b.c[i]); }
        let y = k[1] + k[0] * s.tick();
        s.sc.line(k[0] as i32 % 500 + 1, (i - 20, y), (i, y), YELLOW, 5, false);
        k[0] += 1.0;
    }
    draw_arrow, "UseTool Example: Arrow", 0, |s, i| { show(&s, 40, |p| {
        let (a, z) = ((p.back(30), s.b.l[p.back(20)]), (p.back(11), s.b.h[i]));
        p.line(a, z, YELLOW, 1);
        let (bar, y, half) = (z.0 as f64 - 0.15 * (z.0 - a.0) as f64, z.1 - 0.15 * (z.1 - a.1), 0.08 * (z.1 - a.1).abs() + s.tick());
        p.put(AfDraw { kind: AF_TRIANGLE, bar1: z.0 as i32, y1: z.1, bar2: bar.round() as i32, y2: y + half, bar3: bar.round() as i32, y3: y - half, color: YELLOW, background: 0, ..Default::default() }, "");
    }); }
    draw_calc, "UseTool Example: Calculator", 0, |s, i| { show(&s, 20, |p| {
        let (a, z) = ((p.back(20), s.b.l[p.back(20)]), (i, s.b.h[i]));
        p.line(a, z, WHITE, 4);
        let (d, bars, sec) = (z.1 - a.1, z.0 - a.0, s.local(z.0) - s.local(a.0));
        p.text(z.0, z.1, &format!("{}\n{:.1}°\n{}\n{bars} Bars\n{}:{:02}:{:02}", s.price(z.1), (d / s.tick() / bars as f64).atan().to_degrees(), s.price(d), sec / 3600, sec / 60 % 60, sec % 60), WHITE, 10, 0);
    }); }
    draw_back, "UseTool Example: Change Font Back Color", 0, |_s, _i| {  }
    draw_clear, "UseTool Example: Change Font Color Back To Transparent", 0, |_s, _i| {  }
    draw_change, "UseTool Example: Change Rectangle Highlight", 0, |_s, _i| {  }
    draw_minus, "UseTool Example: Minus 1", 0, |_s, _i| {  }
    draw_project, "UseTool Example: Custom Projection Levels", 0, |s, i| { show(&s, 60, |p| {
        let (a, b, c) = (p.back(60), p.back(50), p.back(40));
        let (ya, yb, yc) = (s.b.h[a], s.b.l[b], s.b.h[c]);
        p.line((a, ya), (b, yb), STEEL, 1);
        p.line((b, yb), (c, yc), STEEL, 1);
        for k in 0..16 { let y = yc + (yb - ya) * k as f64 / 10.0; p.line((c, y), (i, y), STEEL, 1); p.text(i, y, &format!("{}.0% {}", k * 10, s.price(y)), STEEL, 9, 0); }
    }); }
    draw_cycle, "UseTool Example: Cycle", 0, |s, _i| { show(&s, 100, |p| for k in 0..6 { p.upright(p.back(100) + 10 * k, YELLOW, 5); }); }
    draw_fan, "UseTool Example: Fibonacci Fan", 0, |s, _i| { show(&s, 75, |p| {
        let (a, b) = (p.back(75), p.back(70));
        let (ya, yb) = (s.b.h[a], s.b.l[b]);
        p.line((a, ya), (b, yb), 0xff0000, 1);
        for (q, c) in [(50.0, 0x008000), (61.8, 0x90ee90), (100.0, 0xadd8e6), (127.2, STEEL), (161.8, 0x008b8b), (200.0, 0xffd700)] {
            let at = |bar: usize| ya + (yb - ya) * q / 100.0 * (bar - a) as f64 / (b - a) as f64;
            p.ray((a, ya), (b, at(b)), c, 1);
            p.text(b, at(b), &format!("{q:.1}%"), c, 9, 0);
        }
    }); }
    draw_grid, "UseTool Example: GannGrid", 0, |s, _i| { show(&s, 101, |p| {
        let (a, b) = (p.back(22), p.back(12));
        let (y, d, w) = (s.b.l[a], s.b.h[b] - s.b.l[a], 10i64);
        for k in -4..=4i64 { for up in [1.0, -1.0] {
            let bar = a as i64 + 2 * k * w;
            if bar >= 0 { p.stroke(AF_RAY, (bar as f64, y), ((bar + w) as f64, y + up * d), YELLOW, 2, 0); }
        } }
    }); }
    draw_level, "UseTool Example: Horizontal Line", 0, |s, _i| { show(&s, 0, |p| p.level(s.b.c[p.back(20)], 0xff0000, 10, 0)); }
    draw_low30, "UseTool Example: Horizontal Line At Low Of Last 30 Bars", 0, |s, i| { show(&s, 0, |p| p.level(s.b.l[p.back(30)..=i].iter().copied().fold(f64::MAX, f64::min), 0x7f00ff, 1, 2)); }
    draw_last, "UseTool Example: Horizontal Line Last Price", 0, |s, i| { show(&s, 0, |p| { p.level(s.b.c[i], MAGENTA, 4, 0); p.text(i, s.b.c[i], &s.price(s.b.c[i]), MAGENTA, 10, 8); }); }
    draw_level2, "UseTool Example: Horizontal Line V2", 0, |s, i| { show(&s, 0, |p| { p.level(s.b.c[i], MAGENTA, 4, 0); p.text(i, s.b.c[i], &s.price(s.b.c[i]), MAGENTA, 10, 8); }); }
    draw_short, "UseTool Example: Horizontal Line Non-Extended", 0, |s, _i| { show(&s, 3, |p| { let (a, z) = (p.back(50), p.back(3)); p.line((a, s.b.c[a]), (z, s.b.c[a]), 0xff0000, 10); }); }
    draw_line, "UseTool Example: Line", 1, |s, i| {
        if !s.sc.is_last_bar() || i < 31 { return; }
        let k = s.sc.keep();
        if s.sc.is_full_recalc() || k[0] == 0.0 {
            s.sc.line(1, (i - 20, s.b.l[i - 20]), (i, s.b.h[i]), YELLOW, 5, false);
            s.sc.text(2, i, s.b.h[i], "Label 1", YELLOW, 10, 2 + 4);
        } else if k[0] as usize != i {
            s.sc.line(i as i32 + 2, (i - 30, s.b.l[i - 30]), (i, s.b.h[i]), 0xff0000, 20, false);
        }
        k[0] = i as f64;
    }
    draw_regression, "UseTool Example: Linear Regression", 0, |s, _i| { show(&s, 90, |p| {
        let (a, z) = (p.back(90), p.back(60));
        let (c, n) = (&s.b.c[a..=z], (z - a + 1) as f64);
        let (mx, my) = ((n - 1.0) / 2.0, c.iter().sum::<f64>() / n);
        let m = c.iter().enumerate().map(|(k, v)| (k as f64 - mx) * (v - my)).sum::<f64>() / c.iter().enumerate().map(|(k, _)| (k as f64 - mx).powi(2)).sum::<f64>();
        let at = |k: f64| my + m * (k - mx);
        let dev = (c.iter().enumerate().map(|(k, v)| (v - at(k as f64)).powi(2)).sum::<f64>() / n).sqrt();
        for (q, color) in [(0.0, 0x008000), (2.0, GOLDENROD), (-2.0, GOLDENROD), (3.0, 0x008000), (-3.0, 0x008000)] { p.ray((a, at(0.0) + q * dev), (z, at(n - 1.0) + q * dev), color, 3); }
    }); }
    draw_marks, "UseTool Example: Marker", 0, |s, i| {
        if i == 0 || (i - 1) % 5 != 0 { return; }
        let (k, up) = (i - 1, (i - 1) % 10 == 0);
        s.sc.text(k as i32 + 1, k, if up { s.b.l[k] } else { s.b.h[k] }, if up { "▲" } else { "▼" }, YELLOW, 12, if up { 1 + 4 } else { 1 + 8 });
    }
    draw_x, "UseTool Example: Marker V2", 0, |s, _i| { show(&s, 0, |p| { let a = p.back(35); p.text(a, s.b.h[a], "✕", 0x00c8c8, 12, 1); }); }
    draw_lines, "UseTool Example: Multiline Text", 0, |s, _i| { show(&s, 20, |p| { let a = p.back(20); p.text(a, s.b.c[a], "Text Example\nSecond Line\nThird Line\nForth Line", YELLOW, 14, 16); }); }
    draw_two, "UseTool Example: Multiple Drawings At Same Index", 0, |s, i| { show(&s, 0, |p| { p.text(i, s.b.l[i], "►", YELLOW, 12, 1); p.text(i, s.b.h[i], "►", 0x80ff00, 12, 1); }); }
    draw_parallel, "UseTool Example: Parallel Lines", 0, |s, _i| { show(&s, 90, |p| {
        let (a, b, c) = (p.back(90), p.back(70), p.back(80));
        let (ya, yb) = (s.b.h[a], s.b.h[b]);
        let away = s.b.l[c] - (ya + yb) / 2.0;
        for (q, color) in [(0.0, MAGENTA), (1.0, MAGENTA), (2.0, GOLDENROD), (-2.0, GOLDENROD)] { p.line((a, ya + q * away), (b, yb + q * away), color, 3); }
    }); }
    draw_fork, "UseTool Example: Pitchfork", 0, |s, _i| { pitchfork(&s, 10, 2); }
    draw_fork2, "UseTool Example: Pitchfork V2", 0, |s, _i| { pitchfork(&s, 0, 5); }
    draw_expand, "UseTool Example: Price Expansion", 0, |s, _i| { show(&s, 0, |p| { let a = p.back(100); price_levels(&s, p, s.b.h[a], s.b.l[a], 8, false); }); }
    draw_retrace, "UseTool Example: Price Retracement", 0, |s, i| { show(&s, 0, |p| price_levels(&s, p, s.b.h[i], s.b.l[p.back(100)], 16, true)); }
    draw_ray, "UseTool Example: Ray", 0, |s, i| { show(&s, 1, |p| { let a = p.back(10); p.ray((a, s.b.l[a]), (i, s.b.h[i]), 0x0000ff, 1); }); }
    draw_rect, "UseTool Example: Rectangle Highlight", 0, |s, _i| { show(&s, 25, |p| {
        let (a, z) = (p.back(25), p.back(15));
        let w = &s.b.l[(z + 1).saturating_sub(10)..=z];
        let (hi, lo) = (w.iter().copied().fold(f64::MIN, f64::max), w.iter().copied().fold(f64::MAX, f64::min));
        p.put(AfDraw { kind: AF_RECT, bar1: a as i32, bar2: z as i32, y1: hi, y2: lo, color: 0x00ff00, background: 50, ..Default::default() }, "");
        for (f, t) in [((a, hi), (z, hi)), ((z, hi), (z, lo)), ((z, lo), (a, lo)), ((a, lo), (a, hi))] { p.line(f, t, 0xff0000, 1); }
    }); }
    draw_reward, "UseTool Example: Reward/Risk", 0, |s, i| { show(&s, 20, |p| {
        let (t, e) = (s.tick(), s.b.c[i - 1]);
        for (ticks, color, name) in [(-10.0, 0x8b0000, "Risk"), (20.0, 0x006400, "Reward")] {
            let y = e + ticks * t;
            p.line((i - 2, y), (i, y), color, 2);
            p.line((i - 1, e), (i - 1, y), color, 2);
            p.text(i, y, &format!("{name} {ticks:.0}T {}", s.price(ticks * t)), YELLOW, 14, 16);
        }
        p.line((i - 2, e), (i, e), WHITE, 3);
    }); }
    draw_fixed, "UseTool Example: Stationary Text", 0, |s, _i| { if s.sc.is_last_bar() { s.sc.text_fixed(1, 33, 50.0, "Stationary Text Example", KHAKI, 18); } }
    draw_text, "UseTool Example: Text", 0, |s, i| { show(&s, 0, |p| { let a = p.back(30); p.text(i + 2, s.b.h[a], &format!("Text On Index: {a}"), WHITE, 10, 2); }); }
    draw_text30, "UseTool Example: Text 30 Bars Back", 0, |s, _i| { show(&s, 0, |p| { let a = p.back(30); p.text(a, s.b.l[a], "Text Example", YELLOW, 16, 0); }); }
    draw_text40, "UseTool Example: Text 40 Bars Back", 0, |s, _i| { show(&s, 0, |p| { let a = p.back(40); p.text(a, s.b.h[a], &format!("High Value: {:.3}", s.b.h[a]), YELLOW, 10, 0); }); }
    draw_text75, "UseTool Example: Text 75 Bars Back", 0, |s, _i| { show(&s, 0, |p| { let a = p.back(75); p.text(a, s.b.h[a], "User Drawn Text Example, Move Me", KHAKI, 18, 0); }); }
    draw_text_end, "UseTool Example: Text At The End Of The Chart", 0, |s, i| { show(&s, 0, |p| p.put(AfDraw { kind: AF_TEXT, bar1: i as i32 + 2, y1: s.b.l[p.back(20)], color: 0, background: WHITE, width: 10, ..Default::default() }, "Minus 2")); }
    draw_text_fill, "UseTool Example: Text Fill Space", 0, |s, i| { show(&s, 0, |p| p.text(i + 1, s.b.l[i], "Example Text", WHITE, 10, 0)); }
    draw_text_user, "UseTool Example: User Drawn Text", 0, |s, _i| { show(&s, 20, |p| { let a = p.back(20); p.text(a, s.b.h[a], "Movable User Drawn Text Example", KHAKI, 18, 0); }); }
    draw_time, "UseTool Example: Time Expansion", 0, |s, _i| { show(&s, 90, |p| {
        let (a, b) = (p.back(90), p.back(80));
        p.line((a, s.b.c[a]), (b, s.b.c[b]), 0xffb6c1, 1);
        for q in [100, 200, 300, 1000] {
            let bar = a + (b - a) * q / 100;
            p.upright(bar, 0xffb6c1, 1);
            p.put(AfDraw { kind: af_sdk::sys::AF_TEXT_BAR, bar1: bar as i32, y1: 98.0, color: 0xffb6c1, width: 9, ..Default::default() }, &format!("{q}%"));
        }
    }); }
    draw_triangle, "UseTool Example: Triangle", 0, |s, _i| { show(&s, 101, |p| {
        let q = [(32, false), (22, true)].map(|(k, high)| (p.back(k), if high { s.b.h[p.back(k)] } else { s.b.l[p.back(k)] }));
        let q = [q[0], q[1], (p.back(12), s.b.c[p.back(12)])];
        p.put(AfDraw { kind: AF_TRIANGLE, bar1: q[0].0 as i32, y1: q[0].1, bar2: q[1].0 as i32, y2: q[1].1, bar3: q[2].0 as i32, y3: q[2].1, color: 0x0000ff, background: 70, ..Default::default() }, "");
        for k in 0..3 { p.line(q[k], q[(k + 1) % 3], 0x00008b, 2); }
    }); }
    draw_upright, "UseTool Example: Vertical Line", 0, |s, _i| { show(&s, 0, |p| p.upright(p.back(20), 0xff0000, 1)); }
    draw_upright_text, "UseTool Example: Vertical Line / Text", 0, |s, _i| { show(&s, 82, |p| {
        for (k, (name, top, right)) in [("Vertical Text Top/Left Aligned", true, false), ("Vertical Text Top/Right Aligned", true, true), ("Vertical Text Bottom/Left Aligned", false, false), ("Vertical Text Bottom/Right Aligned", false, true),
            ("Horiz Text Top/Left Aligned", true, false), ("Horiz Text Bottom/Left Aligned", false, false), ("Horiz Text Top/Right Aligned", true, true), ("Horiz Text Bottom/Right Aligned", false, true)].into_iter().enumerate() {
            let bar = p.back(82) + 10 * k;
            p.upright(bar, 0x8b008b, 2);
            let text: String = if k < 4 { name.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("\n") } else { name.into() };
            p.put(AfDraw { kind: af_sdk::sys::AF_TEXT_BAR, bar1: bar as i32, y1: if top { 98.0 } else if k < 4 { 45.0 } else { 4.0 }, color: 0xffa500, width: 7, align: if right { 2 } else { 0 }, ..Default::default() }, &text);
        }
    }); }
    draw_delete, "Delete ACS Chart Drawing Example", 0, |s, i| { show(&s, 0, |p| p.text(i, s.b.l[i], "▲", 0x00ff00, 12, 1 + 4)); }
    draw_get, "GetChartDrawing Example", 0, |s, _i| { show(&s, 0, |p| { let a = p.back(5); p.text(a, s.b.h[a], "✕", 0x00c8c8, 12, 1); }); }

    nth, "Array Value At Nth Occurrence Sample", 1, |s, i| {
        let k = stoch(&s, s.src(8), s.src(9), s.src(10), s.n(3));
        s.set(0, k);
        s.set(2, s.f(5));
        s.x(0)[i] = (k > s.f(5)) as i32 as f64;
        let v = (0..=i).rev().filter(|j| s.x(0)[*j] != 0.0).nth(s.n(11).max(1) - 1).map_or(0.0, |j| s.o(0)[j]);
        s.set(1, v);
        if i < s.n(3) + 3 { s.sets(&[(1, f64::NAN), (2, f64::NAN)]); }
    }
    auto_loop, "Auto Loop Example", 0, |s, i| {
        s.ma(2, s.b.c, s.o(0), 10);
        s.sets(&[(1, was(s.b.c, i)), (2, f64::NAN)]);
        if i > 0 { s.o(2)[i - 1] = s.b.h[i]; }
    }
    shorthand, "AutoLoop / Shorthand SubGraph Example", 0, |s, i| { s.set(0, s.b.c[i]); }
    back_style, "Background DrawStyle Example", 0, |s, i| {
        let m = s.b.time[i] / 60 % 60;
        s.sets(&[(0, match m { 15..=29 => 1.0, 30..=44 => -1.0, _ => 0.0 }), (1, (m >= 45) as i32 as f64)]);
        if m >= 45 { s.color(1, (17 * (60 - m)) as u32); }
    }
    bar_params, "Bar Period Parameters Test", 0, |s, _i| { let t = s.sc.bar_type(); say(&s, || format!("Bar Period type={}, parameters={{{}, {}, {}, {}}}.", t.0, t.1[0], t.1[1], t.1[2], t.1[3])); }
    time_span, "CalculateTimeSpanAcrossChartBars Example", 0, |s, i| { s.set(0, (s.sc.bar_end(i) - s.b.t[i]) as f64 / 86400e9); }
    graphics, "Chart Graphics Settings Example", 0, |s, _i| { s.ma(2, s.b.c, s.o(0), 10); }
    flavors, "Custom Strings Input Example", 0, |s, _i| { say(&s, || format!("You selected {} with {}.", ["Vanilla", "Chocolate", "Strawberry"][s.int(0).clamp(0, 2) as usize], ["None", "Cherry", "Sprinkles", "Hot Fudge Sauce"][s.int(1).clamp(0, 3) as usize])); }
    date_time, "Date and Time Example", 0, |s, i| {
        let (d, t) = (s.date(i) + 25569, s.b.time[i]);
        say(&s, || format!("LastDate: {d} (days since 1899-12-30), LastTime: {t} (seconds since 0:00). Hour: {}, Minute: {}, Second: {}", t / 3600, t / 60 % 60, t % 60));
    }
    forward, "Extended Array Example", 8, |s, i| {
        const BARS: usize = 10;
        let a = dmi(&s, s.n(3), s.n(4)).2;
        s.set(0, a);
        let v = if i >= BARS { s.o(0)[i - BARS] } else { f64::NAN };
        s.sets(&[(1, v), (2, v + 10.0)]);
        if s.sc.is_last_bar() && i + 1 > BARS { for (no, add) in [(1, 0.0), (2, 10.0)] { for (k, y) in s.sc.ahead(no, BARS).iter_mut().enumerate() { *y = s.o(0)[i + 1 + k - BARS] + add; } } }
    }
    extra, "Extra Arrays Example", 1, |s, i| { s.set(0, cci(s.b.c, i, 10)); s.set(1, s.ma(2, s.o(0), s.x(0), 10) + 300.0); }
    day_ohlc, "Get OHLC Test", 5, |s, _i| { let q = s.track(0, s.new_day(), true); say(&s, || format!("O: {:.6}, H: {:.6}, L: {:.6} , C: {:.6}", q[0], q[1], q[2], q[3])); }
    chart_array, "GetChartArrayExample", 0, |s, i| { if let (Some(p), Some(t)) = (s.sc.chart(1, 3), s.sc.chart(1, 18)) { s.sets(&[(0, p[i]), (1, t[i] / 86400.0 + 25569.0)]); } }
    last_fill, "GetOrderFillEntry Example", 1, |s, _i| {
        if !s.yes(0) || !s.sc.is_last_bar() { return; }
        let (f, k) = (s.sc.fills(), s.sc.keep());
        if f.len() as f64 != k[0] { k[0] = f.len() as f64; if let Some(q) = f.last() { s.sc.log(&format!("New order fill: FillPrice = {}, Quantity = {}", s.price(q.price), q.qty.abs())); } }
    }
    study_array, "GetStudyArrayExample", 0, |s, i| { if let Some(a) = s.sc.study(1, 1) { s.set(0, a[i]); } }
    study_arrays, "GetStudyArraysFromChart Example", 0, |s, i| { if let Some(a) = s.sc.chart_study(1, 1, 1001) { s.set(0, a[i]); } }
    fixed_line, "Horizontal Line", 0, |s, _i| { s.set(0, s.f(0)); }
    between, "Intermediate Study Calculations Using Arrays", 1, |s, i| { s.x(0)[i] = s.b.c[i] + 10.0; s.ma(2, s.x(0), s.o(0), s.n(0)); }
    is_closed, "IsLastBarClosedBasedOnElapsedTime Example", 0, |s, i| { say(&s, || format!("The last bar is closed by the time that has passed: {}", (s.sc.now() >= s.sc.bar_end(i)) as i32)); }
    log_alert, "Log and Alert Example", 1, |s, _i| { if closed(&s).is_some() { s.sc.log("Non-Popped up Message"); s.sc.alert("Alert Message", 2); } }
    set_alert, "Set Alert Example", 1, |s, _i| { if let Some(m) = closed(&s) { s.sc.alert(&format!("Alert at index {m}"), 5); } }
    manual, "Manual Loop Example", 0, |s, i| {
        s.set(0, s.b.h[i] - s.b.l[i]);
        s.ma(2, s.o(0), s.o(1), 10);
        s.sets(&[(2, was(s.b.c, i)), (3, f64::NAN)]);
        if i > 0 { s.o(3)[i - 1] = s.b.c[i]; }
    }
    pulling, "Market Depth Pulling/Stacking Values Example", 0, |s, _i| {
        s.sets(&[(0, f64::NAN), (1, f64::NAN)]);
        if s.sc.is_last_bar() { for (k, asks) in [(0, false), (1, true)] { if let Some(l) = s.sc.depth(asks).first() { s.set(k, l.change); } } }
    }
    plain_average, "Moving Average", 0, |s, i| { let n = s.n(0); if i + 1 >= n { s.set(0, s.b.c[i + 1 - n..=i].iter().sum::<f64>() / n as f64); } else { s.set(0, f64::NAN); } }
    average_1, "Moving Average Example 1", 0, |s, i| {
        let n = s.f(0).max(1.0) as usize;
        if s.yes(1) { s.ma(2, s.src(3), s.o(0), n); } else { s.set(0, f64::NAN); }
        if s.yes(2) { avg(0, s.src(3), s.o(1), i, n); } else { s.set(1, f64::NAN); }
    }
    average_2, "Moving Average Example 2", 0, |s, i| { for (no, kind) in [(0, 1), (1, 3), (2, 4)] { avg(kind, s.b.c, s.o(no), i, 10); } }
    new_study, "New Study", 0, |s, _i| { s.set(0, s.f(0)); }
    pass_array, "Passing Extra Array", 0, |s, i| { grow(s.o(0), i, s.b.c[i]); }
    file_volume, "Read Chart Bar Records from Underlying Intraday File Example", 0, |s, i| { s.set(0, if i + 1000 >= s.sc.len() { s.b.v[i] } else { f64::NAN }); }
    arithmetic, "Simple Arithmetic Example", 0, |s, i| { s.set(0, (s.b.c[i] - was(s.b.c, i)) * 10.0); }
    arithmetic_2, "SimpleArithmeticExample", 0, |s, i| { s.set(0, (s.b.h[i] - s.b.l[i]) * 10.0); }
    strings, "String Examples", 0, |s, _i| { say(&s, || { let m = "This here is a Test"; let t = format!("Left: {}, Right: {}", &m[..4], &m[m.len() - 4..]); format!("{t}, Length: {}", t.len()) }); }
    one, "Template Function 1", 0, |s, _i| { s.set(0, 1.0); }
    vap_sum, "Volume At Price Array Test", 0, |s, i| { s.sets(&[(0, s.b.v[i]), (1, s.sc.vap(i).iter().map(|l| (l.bid + l.ask) as f64).sum())]); }

    trade_steps, "Trading Example: 1 With Advanced Attached Orders", 1, |s, _i| { enter_average(&s, &[(1.0, 10.0, 8.0), (1.0, 16.0, 8.0)], "Example 1 with advanced attached orders"); }
    trade_steps_2, "Trading Example: 2 With Advanced Attached Orders", 1, |s, _i| { enter_average(&s, &[(1.0, 4.0, 8.0), (1.0, 12.0, 8.0)], "Example 2 with advanced attached orders"); }
    trade_exact, "Trading Example: With Attached Orders Using Actual Prices", 1, |s, _i| { enter_average(&s, &[(1.0, 8.0, 8.0)], "Example with attached orders at prices"); }
    trade_fixed, "Trading Example: With Hardcoded Attached Orders", 1, |s, _i| { enter_average(&s, &[(1.0, 12.0, 12.0)], "Example with attached orders"); }
    trade_stop_all, "Trading Example: With Hardcoded Attached Orders (uses Stop All)", 1, |s, _i| { enter_average(&s, &[(1.0, 8.0, 5.0), (1.0, 12.0, 5.0)], "Example with one stop for all"); }
    trade_window, "Trading Example: With Trade Window Attached Orders", 1, |s, _i| { enter_average(&s, &[(1.0, 0.0, 0.0)], "Example with the orders of the trade window"); }
    trade_two, "Trading Example: Moving Average Crossover with Attached Orders", 1, |s, _i| {
        s.ma(2, s.b.c, s.o(4), 10);
        s.ma(2, s.b.c, s.o(5), 20);
        enter(&s, s.o(4), s.o(5), (0, 1), &[(1.0, 8.0, 8.0)], false, "Example with two averages");
    }
    trade_reverse, "Trading Example: Using Reversals", 1, |s, _i| { s.ma(2, s.b.c, s.o(4), 3); enter(&s, s.b.c, s.o(4), (0, 2), &[(1.0, 0.0, 0.0)], true, "Example with reversals"); }
    trade_target, "Trading Example: Using Moving Average and Target and Stop", 1, |s, i| {
        s.ma(2, s.b.c, s.o(4), 10);
        s.sets(&[(1, 0.0), (3, 0.0)]);
        let p = s.sc.position().unwrap_or_default();
        if s.yes(0) && p.qty != 0.0 && s.sc.is_last_bar() && !s.sc.is_full_recalc() {
            let gain = (s.b.c[i] - p.price) * p.qty.signum();
            if (gain <= -s.f(2) || gain >= s.f(1)) && s.sc.order(AfOrder { action: AF_ORDER_FLATTEN, ..Default::default() }) { if p.qty > 0.0 { s.set(1, s.b.h[i]); } else { s.set(3, s.b.l[i]); } }
        }
        enter(&s, s.b.c, s.o(4), (0, 2), &[(1.0, 0.0, 0.0)], false, "Example with target and stop");
    }
    trade_scale, "Trading Example: Scale In", 0, |s, i| {
        s.sets(&[(0, 0.0), (1, 0.0), (2, 0.0), (3, 0.0)]);
        if !s.yes(0) || !s.sc.is_last_bar() || s.sc.is_full_recalc() { return; }
        let (p, t) = (s.sc.position().unwrap_or_default(), s.tick());
        let sent = if p.qty == 0.0 && p.working == 0 { s.sc.order(AfOrder { qty: 1.0, target: s.f(1) * t, stop: s.f(2) * t, ..Default::default() }) } else if p.qty == 1.0 { deal(&s, 1.0, "Example Scale In"); true } else { false };
        if sent { s.set(0, s.b.l[i]); }
    }
    trade_test, "Trading Test", 0, |s, _i| { bid_below(&s, 1.0, 5.0, 15.0, 10.0, "Trading Test"); }
    trade_test_2, "Trading Test 2", 0, |s, _i| { bid_below(&s, 4.0, 20.0, 8.0, 8.0, "Trading Test 2"); }
    trade_position, "Trading Example: Get Position Data", 1, |s, _i| { if closed(&s).is_some() { let p = s.sc.position().unwrap_or_default(); s.sc.log(&format!("Position: {}, open profit or loss: {:.2}", p.qty, p.open_pl)); } }
}
