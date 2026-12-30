use crate::chart::Chart;
use crate::draw::{font, Geo};
use crate::model::{big, show, Drawing, LevelLook, Settings, Style};
use crate::prof::Cols;
use af_chart::profile::{Method, VolProfile};
use af_core::Nanos;
use af_ui::gfx::{lerp, Font};
use af_ui::gl::Gl;
use af_ui::{rect, Align, Canvas, Rect, Rgb, THEME};

pub trait Paint {
    fn clip(&mut self, r: Rect) -> Rect;
    fn set_clip(&mut self, r: Rect);
    fn fill_a(&mut self, r: Rect, c: Rgb, a: f32);
    fn poly(&mut self, p: &[(f32, f32)], c: Rgb, a: f32);
    #[allow(clippy::too_many_arguments)]
    fn styled(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, style: u32, c: Rgb, a: f32);
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb, a: f32);
    fn circle(&mut self, x: f32, y: f32, r: f32, ring: f32, c: Rgb, a: f32);
    fn round(&mut self, r: Rect, rad: i32, fill: Option<Rgb>, line: Option<Rgb>);
    fn text(&mut self, x: i32, y: i32, s: &str, f: Font, c: Rgb) -> i32;
    fn text_w(&mut self, s: &str, f: Font) -> i32;
    fn text_h(&mut self, f: Font) -> i32;
    fn text_in(&mut self, r: Rect, s: &str, f: Font, c: Rgb, al: Align);
}
impl Paint for Canvas {
    fn clip(&mut self, r: Rect) -> Rect { Canvas::clip(self, r) }
    fn set_clip(&mut self, r: Rect) { Canvas::set_clip(self, r) }
    fn fill_a(&mut self, r: Rect, c: Rgb, a: f32) { Canvas::fill_a(self, r, c, a) }
    fn poly(&mut self, p: &[(f32, f32)], c: Rgb, a: f32) { Canvas::poly(self, p, c, a) }
    fn styled(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, style: u32, c: Rgb, a: f32) { Canvas::styled(self, x0, y0, x1, y1, w, style, c, a) }
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb, a: f32) { Canvas::line(self, x0, y0, x1, y1, w, c, a) }
    fn circle(&mut self, x: f32, y: f32, r: f32, ring: f32, c: Rgb, a: f32) { Canvas::circle(self, x, y, r, ring, c, a) }
    fn round(&mut self, r: Rect, rad: i32, fill: Option<Rgb>, line: Option<Rgb>) { Canvas::round(self, r, rad, fill, line) }
    fn text(&mut self, x: i32, y: i32, s: &str, f: Font, c: Rgb) -> i32 { Canvas::text(self, x, y, s, f, c) }
    fn text_w(&mut self, s: &str, f: Font) -> i32 { Canvas::text_w(self, s, f) }
    fn text_h(&mut self, f: Font) -> i32 { Canvas::text_h(self, f) }
    fn text_in(&mut self, r: Rect, s: &str, f: Font, c: Rgb, al: Align) { Canvas::text_in(self, r, s, f, c, al) }
}
impl Paint for Gl {
    fn clip(&mut self, r: Rect) -> Rect { Gl::clip(self, r) }
    fn set_clip(&mut self, r: Rect) { Gl::clip(self, r); }
    fn fill_a(&mut self, r: Rect, c: Rgb, a: f32) { Gl::fill(self, r, c, a) }
    fn poly(&mut self, p: &[(f32, f32)], c: Rgb, a: f32) { if p.len() <= 4 { Gl::poly(self, p, c, a) } else { Gl::fan(self, p, c, a) } }
    fn styled(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, style: u32, c: Rgb, a: f32) {
        let pat: &[f32] = match style { 1 => &[6.0, 4.0], 2 => &[1.5, 3.0], 3 => &[6.0, 3.0, 1.5, 3.0], 4 => &[6.0, 3.0, 1.5, 3.0, 1.5, 3.0], _ => return Gl::line(self, x0, y0, x1, y1, w, c, a) };
        let (dx, dy, u) = (x1 - x0, y1 - y0, w.max(1.0));
        let l = (dx * dx + dy * dy).sqrt();
        let (mut at, mut k) = (0.0f32, 0usize);
        while at < l && k < 3000 {
            let n = pat[k % pat.len()] * u;
            if k % 2 == 0 { let e = (at + n).min(l); Gl::line(self, x0 + dx * at / l, y0 + dy * at / l, x0 + dx * e / l, y0 + dy * e / l, w, c, a); }
            (at, k) = (at + n, k + 1);
        }
    }
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb, a: f32) { Gl::line(self, x0, y0, x1, y1, w, c, a) }
    fn circle(&mut self, x: f32, y: f32, r: f32, ring: f32, c: Rgb, a: f32) { Gl::disc(self, x, y, r, ring, c, a) }
    fn round(&mut self, r: Rect, _: i32, fill: Option<Rgb>, line: Option<Rgb>) { if let Some(c) = fill { Gl::fill(self, r, c, 1.0); } if let Some(c) = line { Gl::frame(self, r, c, 1.0); } }
    fn text(&mut self, x: i32, y: i32, s: &str, f: Font, c: Rgb) -> i32 { Gl::text(self, x, y, s, f, c) }
    fn text_w(&mut self, s: &str, f: Font) -> i32 { Gl::text_w(self, s, f) }
    fn text_h(&mut self, f: Font) -> i32 { Gl::text_h(self, f) }
    fn text_in(&mut self, r: Rect, s: &str, f: Font, c: Rgb, al: Align) { Gl::text_in(self, r, s, f, c, al) }
}

pub const TOOLS: [(u32, &str, usize); 37] = [
    (32809, "Line", 2), (32907, "Ray", 2), (33115, "Extended Line", 2), (33932, "Parallel Lines", 3), (33933, "Parallel Rays", 3), (32807, "Chart Calculator", 2), (32916, "Horizontal Line", 1),
    (34075, "Horizontal Ray", 1), (34070, "Horizontal Line Non-Extended", 2), (33166, "Vertical Line", 1), (32932, "Text", 1), (33702, "Stationary Text", 1), (32911, "Price Retracement", 2),
    (33116, "Price Expansion", 2), (33537, "Price Projection", 3), (33837, "Gann Fan", 2), (33838, "Fibonacci Fan", 2), (33113, "Linear Regression", 2), (33114, "Raff Regression Channel", 2), (33184, "Arrow", 2),
    (33607, "Cycle", 2), (33609, "Time Expansion", 2), (33626, "Time Projection", 3), (33520, "Zig-Zag", 0), (33519, "Gann Grid", 2), (33159, "Pitchfork", 3), (33680, "Pitchfork - Schiff", 3),
    (33682, "Pitchfork - Modified Schiff", 3), (33547, "Rectangle", 2), (33770, "Extending Rectangle", 2), (33550, "Ellipse", 2), (33551, "Triangle", 3), (33117, "Draw Volume Profile", 2), (34064, "Marker", 1),
    (34245, "Reward/Risk", 3), (34250, "Swing Marker", 1), (34763, "Date Marker", 1),
];
pub const MORE: [(u32, &str, usize); 4] = [(59044, VWAP, 1), (34765, "OHLC Ray", 1), (36026, "Angled Ellipse", 3), (59003, ANCHORED, 1)];
pub const VWAP: &str = "Draw Anchored VWAP";
pub const ANCHORED: &str = "Anchored Profile";

pub const FACES: [&str; 6] = ["Segoe UI", "Arial", "Consolas", "Times New Roman", "Courier New", "Verdana"];
pub const SHOW: [&str; 13] = ["Price Difference", "Ticks", "Percent", "Number Of Bars", "Time Difference", "Angle", "Currency Value", "End Point Price", "End Point Date", "End Point Time", "Volume", "Ask Volume Bid Volume Difference", "Number Of Trades"];
pub const MARKS: [&str; 15] = ["Point", "Dash", "Square", "Star", "Plus", "X", "Arrow Up", "Arrow Down", "Arrow Right", "Arrow Left", "Triangle Up", "Triangle Down", "Triangle Right", "Triangle Left", "Diamond"];
pub const TAGS: [&str; 8] = ["None", "Percent", "Bars", "Percent And Bars", "Bars And Percent", "Date", "Time", "Date And Time"];
pub fn renew(tool: &str, s: &mut Style) {
    let words = matches!(tool, "Text" | "Stationary Text");
    if s.ver < 1 {
        s.text_color = s.color;
        s.ground = s.fill;
        s.ground_color = s.color2;
        if matches!(tool, "Line" | "Ray" | "Extended Line" | "Arrow") { s.labels = false; }
    }
    if s.ver < 2 {
        let d = default_style(tool);
        s.show.resize(6, true);
        s.show.extend(&d.show[6..]);
        (s.multi, s.mark, s.val, s.within) = (d.multi, d.mark, d.val, tool == "Vertical Line");
        if !words { (s.al, s.ground, s.ground_color) = (d.al, d.ground, d.ground_color); }
        if fills(tool) && tool != "Reward/Risk" { s.color2 = s.color; }
        let old = levels(s);
        let both = |v: &[(usize, f64)]| v.iter().map(|q| format!("{};{}", q.1, -q.1)).collect::<Vec<_>>().join(";");
        if tool.starts_with("Pitchfork") { s.levels = both(&old); }
        if tool == "Linear Regression" { s.levels = both(&old[..old.len().min(1)]); }
        if tool == "Swing Marker" { (s.color, s.color2) = (d.color, d.color2); }
        if tool == "Reward/Risk" {
            s.looks = d.looks;
            for (k, c) in [(0, s.color2), (1, s.color), (3, s.color2), (4, s.color)] { s.looks[k].color = c; }
            s.color = d.color;
        }
    }
    s.ver = 2;
}
pub fn renewed(mut d: Drawing) -> Drawing {
    let t = d.tool.clone();
    if d.style.ver < 2 && t == "Reward/Risk" && d.pts.len() > 1 { d.pts.swap(0, 1); }
    renew(&t, &mut d.style);
    d
}
pub fn fills(tool: &str) -> bool {
    matches!(tool, "Rectangle" | "Extending Rectangle" | "Ellipse" | "Angled Ellipse" | "Triangle" | "Parallel Lines" | "Parallel Rays" | "Reward/Risk")
}
pub fn filled(d: &Drawing) -> bool {
    d.style.fill && fills(&d.tool) || d.tool == "Draw Volume Profile"
}
pub fn config_of(tool: &str) -> &str {
    if tool == "Zig-Zag" { "Line" } else { tool }
}
pub fn fit(tool: &str, v: &mut serde_json::Value) -> usize {
    let Ok(mut s) = serde_json::from_value::<Style>(v.clone()) else { return 0 };
    let n = if tool == "Reward/Risk" { 5 } else { numbers(&s).count() };
    if s.looks.len() < n {
        let own = LevelLook { color: s.color, width: s.width, line: s.line, ..Default::default() };
        s.looks.resize(n, own);
        v["looks"] = serde_json::json!(s.looks);
    }
    n
}

pub fn by_id(id: u32) -> Option<(&'static str, usize)> {
    TOOLS.iter().chain(&MORE).find(|t| t.0 == id).map(|t| (t.1, t.2))
}
pub fn clicks(name: &str) -> usize {
    TOOLS.iter().chain(&MORE).find(|t| t.1 == name).map_or(2, |t| t.2)
}

pub fn default_style(tool: &str) -> Style {
    let t = THEME;
    let base = Style::default();
    match tool {
        "Price Retracement" => Style { levels: "0;23.6;38.2;50;61.8;78.6;100".into(), color: t.warn, width: 1.0, ..base },
        "Price Expansion" => Style { levels: "0;61.8;100;127.2;161.8;200;261.8".into(), color: t.warn, width: 1.0, ..base },
        "Price Projection" => Style { levels: "0;61.8;100;161.8;261.8".into(), color: t.warn, width: 1.0, ..base },
        "Fibonacci Fan" => Style { levels: "38.2;50;61.8".into(), color: t.warn, width: 1.0, ..base },
        "Gann Fan" => Style { levels: "12.5;25;33.3;50;100;200;300;400;800".into(), color: 0xc77dff, width: 1.0, ..base },
        "Time Expansion" | "Time Projection" => Style { levels: "0;38.2;61.8;100;161.8;261.8".into(), color: 0xc77dff, width: 1.0, line: 1, ..base },
        "Cycle" => Style { color: 0xc77dff, width: 1.0, line: 2, ..base },
        "Horizontal Line" | "Horizontal Ray" | "Horizontal Line Non-Extended" | "OHLC Ray" => Style { color: t.warn, al: 2, ..base },
        "Line" | "Ray" | "Extended Line" | "Arrow" | "Zig-Zag" => Style { labels: false, ..base },
        "Chart Calculator" => Style { multi: true, show: [vec![true; 7], vec![false; 3], vec![true, false, false]].concat(), ..base },
        "Vertical Line" | "Date Marker" => { let mut s = Style { val: 2, ..base }; (s.show[8], s.show[9]) = (true, true); if tool == "Vertical Line" { (s.color, s.line, s.width) = (t.dim, 1, 1.0); } s }
        "Pitchfork" | "Pitchfork - Schiff" | "Pitchfork - Modified Schiff" => Style { levels: "50;-50;100;-100".into(), color: 0x6fd3ff, ..base },
        "Reward/Risk" => {
            let l = |color, width, line, size| LevelLook { color, width, line, size, hide: false };
            Style { color: t.text, alpha: 20.0, fill: false, multi: true, looks: vec![l(t.down, 1.5, 0, 5.0), l(t.up, 1.5, 0, 5.0), l(t.text, 3.0, 0, 8.0), l(t.down, 3.0, 1, 8.0), l(t.up, 3.0, 3, 8.0)], show: (0..SHOW.len()).map(|k| k < 7).collect(), ..base }
        }
        "Draw Volume Profile" => Style { color: 0x3d6c96, color2: t.warn, alpha: 35.0, ..base },
        VWAP => Style { color: t.warn, width: 2.0, ..base },
        "Marker" => Style { size: 7.0, color: t.warn, mark: 14, ..base },
        "Swing Marker" => Style { color: t.down, color2: t.up, ..base },
        "Linear Regression" => Style { levels: "2;-2".into(), ..base },
        "Text" | "Stationary Text" => Style { color: t.text, size: 13.0, fill: false, val: 2, ..base },
        _ if fills(tool) => Style { color2: base.color, ..base },
        _ => base,
    }
}
pub fn style(s: &Settings, tool: &str) -> Style {
    let tool = config_of(tool);
    let k = s.tool_cfg.get(tool).copied().unwrap_or(0);
    s.tools.get(&format!("{tool}#{k}")).cloned().unwrap_or_else(|| default_style(tool))
}

pub fn point(ch: &Chart, at: Option<(i32, i32)>, snap: bool) -> Option<(Nanos, f64)> {
    let (x, y) = at?;
    let (no, g) = ch.lay.region(y)?;
    let mut v = g.val(y as f32);
    if g.clock.is_some() {
        if ch.set.snap_tick { v = (v / ch.set.tick).round() * ch.set.tick; }
        return Some((g.time(x as f32), v));
    }
    let i = g.bar(x as f32);
    if *no == 1 {
        let t = ch.set.tick;
        if ch.set.snap_tick { v = (v / t).round() * t; }
        if let (true, Some(b)) = (snap, ch.s.bars.get(i.round().max(0.0) as usize)) {
            let near = [b.o, b.h, b.l, b.c].map(|p| p as f64 * t).into_iter().min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap();
            if (g.y(near) - y as f32).abs() < 40.0 * g.s { v = near; }
        }
    }
    Some((ch.time_at(i), v))
}

type Seg = ((f32, f32), (f32, f32));

fn numbers(s: &Style) -> impl Iterator<Item = f64> + '_ {
    s.levels.split([';', ',', ' ']).filter_map(|x| x.trim().parse().ok()).filter(|x: &f64| x.is_finite())
}
fn levels(s: &Style) -> Vec<(usize, f64)> {
    numbers(s).enumerate().filter(|(k, _)| s.looks.get(*k).is_none_or(|l| !l.hide)).collect()
}
fn look(s: &Style, k: usize) -> (Rgb, f64, usize) {
    match s.looks.get(k) { Some(l) if !s.one_look => (l.color, l.width, l.line), _ => (s.color, s.width, s.line) }
}
fn when(ch: &Chart, ts: Nanos) -> [String; 2] {
    if ch.s.len() == 0 { return Default::default(); }
    let i = ch.s.bars.partition_point(|b| b.ts <= ts).saturating_sub(1);
    let t = crate::draw::date_time(ch.s.local(i) + (ts - ch.s.bars[i].ts).div_euclid(1_000_000_000));
    t.split_once("  ").map_or([t.clone(), String::new()], |(a, b)| [a.into(), b.into()])
}
fn bar_x(ch: &Chart, g: &Geo, i: f32) -> f32 {
    if g.clock.is_some() { g.tx(ch.time_at(i as f64)) } else { g.x(i) }
}
fn extend(g: &Geo, reach: f64, a: (f32, f32), b: (f32, f32), back: bool, ahead: bool) -> Seg {
    let (l, r) = (g.r.x as f32 - 5.0, g.r.r() as f32 + 5.0);
    let dx = b.0 - a.0;
    if reach > 0.0 {
        let (u, v) = (dx * reach as f32, (b.1 - a.1) * reach as f32);
        return (if back { (a.0 - u, a.1 - v) } else { a }, if ahead { (b.0 + u, b.1 + v) } else { b });
    }
    if dx.abs() < 0.01 {
        let far = if b.1 < a.1 { (a.0, g.r.y as f32) } else { (a.0, g.r.b() as f32) };
        return (if back { (a.0, if far.1 == g.r.y as f32 { g.r.b() as f32 } else { g.r.y as f32 }) } else { a }, if ahead { far } else { b });
    }
    let k = (b.1 - a.1) / dx;
    let at = |x: f32| (x, a.1 + k * (x - a.0));
    let (fw, bw) = if dx > 0.0 { (r, l) } else { (l, r) };
    (if back { at(bw) } else { a }, if ahead { at(fw) } else { b })
}

fn lines(ch: &Chart, g: &Geo, d: &Drawing, p: &[(f32, f32)]) -> Vec<Seg> {
    own_lines(ch, g, d, p).into_iter().chain(level_lines(ch, g, d, p).into_iter().map(|l| l.2)).collect()
}
fn add(q: (f32, f32), dx: f32, dy: f32) -> (f32, f32) {
    (q.0 + dx, q.1 + dy)
}
fn offset(p: &[(f32, f32)]) -> f32 {
    let (a, b, c) = (p[0], p[1], p.get(2).copied().unwrap_or(p[1]));
    c.1 - (a.1 + if (b.0 - a.0).abs() < 0.01 { 0.0 } else { (b.1 - a.1) / (b.0 - a.0) } * (c.0 - a.0))
}
fn fork(tool: &str, p: &[(f32, f32)]) -> ((f32, f32), (f32, f32)) {
    let (a, b, c) = (p[0], p[1], p[2]);
    (match tool { "Pitchfork" => a, "Pitchfork - Schiff" => (a.0, (a.1 + b.1) / 2.0), _ => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0) }, ((b.0 + c.0) / 2.0, (b.1 + c.1) / 2.0))
}
fn oval(tool: &str, p: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let (a, b) = (p[0], p.get(1).copied().unwrap_or(p[0]));
    let (cx, cy) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let (ux, uy, ra, rb) = if tool == "Ellipse" { (1.0, 0.0, (a.0 - b.0).abs() / 2.0, (a.1 - b.1).abs() / 2.0) } else {
        let l = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(1.0);
        let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
        let z = p.get(2).copied().unwrap_or(b);
        (ux, uy, l / 2.0, ((z.0 - a.0) * -uy + (z.1 - a.1) * ux).abs().max(2.0))
    };
    (0..=72).map(|k| { let t = k as f32 / 72.0 * std::f32::consts::TAU; let (x, y) = (ra * t.cos(), rb * t.sin()); (cx + x * ux - y * uy, cy + x * uy + y * ux) }).collect()
}
fn tall(ch: &Chart, g: &Geo, d: &Drawing) -> (i32, i32) {
    let own = (g.r.y, g.r.b());
    if d.tool != "Vertical Line" || d.style.within { return own; }
    ch.lay.geos.iter().fold(own, |s, q| (s.0.min(q.1.r.y), s.1.max(q.1.r.b())))
}
fn time_levels(ch: &Chart, clock: bool, d: &Drawing) -> Vec<(usize, f64, f64, f64, Nanos)> {
    let (Some(a), Some(b), Some(o)) = (d.pts.first(), d.pts.get(1), d.pts.get(if d.tool == "Time Projection" { 2 } else { 0 })) else { return vec![] };
    let (i0, len) = (ch.index_of(o.0), ch.index_of(b.0) - ch.index_of(a.0));
    levels(&d.style).into_iter().map(|(k, q)| {
        if d.style.by_time || clock { let t = o.0 + ((b.0 - a.0) as f64 * q / 100.0) as i64; let i = ch.index_of(t); return (k, q, i - i0, i, t); }
        let n = (len * q / 100.0).round();
        (k, q, n, i0 + n, ch.time_at(i0 + n))
    }).collect()
}
fn tag(ch: &Chart, kind: usize, q: f64, bars: f64, ts: Nanos) -> String {
    let (p, b) = (format!("{q}%"), format!("{bars:.0} bars"));
    match kind { 1 => p, 2 => b, 3 => format!("{p}  {b}"), 4 => format!("{b}  {p}"), 5 => when(ch, ts)[0].clone(), 6 => when(ch, ts)[1].clone(), 7 => when(ch, ts).join("  "), _ => String::new() }
}

fn level_lines(ch: &Chart, g: &Geo, d: &Drawing, p: &[(f32, f32)]) -> Vec<(usize, f64, Seg)> {
    let (Some(&a), Some(&b)) = (p.first(), p.get(1)) else { return vec![] };
    let (st, r) = (&d.style, g.r);
    let each = |f: &dyn Fn(f32) -> Seg| levels(st).into_iter().map(|(k, q)| (k, q, f(q as f32 / 100.0))).collect::<Vec<_>>();
    match d.tool.as_str() {
        "Parallel Lines" | "Parallel Rays" if p.len() > 2 => { let o = offset(p); each(&|q| extend(g, st.reach, add(a, 0.0, o * q), add(b, 0.0, o * q), st.left, st.right || d.tool == "Parallel Rays")) }
        "Pitchfork" | "Pitchfork - Schiff" | "Pitchfork - Modified Schiff" if p.len() > 2 => {
            let (s, m) = fork(&d.tool, p);
            each(&|q| { let w = if q < 0.0 { p[2] } else { b }; let z = (m.0 + (w.0 - m.0) * q.abs(), m.1 + (w.1 - m.1) * q.abs()); extend(g, st.reach, z, add(z, m.0 - s.0, m.1 - s.1), false, true) })
        }
        "Fibonacci Fan" => each(&|q| extend(g, 0.0, a, (b.0, b.1 + (a.1 - b.1) * q), false, true)),
        "Gann Fan" => each(&|q| extend(g, 0.0, a, (b.0, a.1 + (b.1 - a.1) * q), false, true)),
        "Price Retracement" | "Price Expansion" | "Price Projection" => {
            let (x0, x1) = p.iter().fold((f32::MAX, f32::MIN), |s, q| (s.0.min(q.0), s.1.max(q.0)));
            let from = if st.from_end { p[p.len() - 1].0 } else { x0 };
            let (l, e) = (if st.left { r.x as f32 } else { from }, if st.right { r.r() as f32 } else { x1.max(from + 90.0 * g.s) });
            ratio_lines(ch, d).into_iter().map(|(k, v, q)| (k, q, ((l, g.y(v)), (e, g.y(v))))).collect()
        }
        "Time Expansion" | "Time Projection" => {
            let (lo, hi) = p.iter().fold((f32::MAX, f32::MIN), |s, q| (s.0.min(q.1), s.1.max(q.1)));
            let (m, h) = ((lo + hi) / 2.0, ((hi - lo) / 4.0).max(6.0 * g.s));
            let (y0, y1) = match st.verticals { 1 => (lo, hi), 2 => (m - h, m + h), _ => (r.y as f32, r.b() as f32) };
            time_levels(ch, g.clock.is_some(), d).into_iter().map(|(k, q, _, i, t)| { let x = if g.clock.is_some() { g.tx(t) } else { g.x(i as f32) }; (k, q, ((x, y0), (x, y1))) }).collect()
        }
        "Linear Regression" | "Raff Regression Channel" => {
            let Some((m, n, o, w)) = regression(ch, d) else { return vec![] };
            let v = if d.tool.starts_with("Raff") { vec![(usize::MAX, 1.0), (usize::MAX, -1.0)] } else { levels(st) };
            v.into_iter().map(|(k, q)| (k, q, extend(g, st.reach, (bar_x(ch, g, m.0 as f32), g.y(n + w * q)), (bar_x(ch, g, m.1 as f32), g.y(o + w * q)), st.left, st.right))).collect()
        }
        _ => vec![],
    }
}
fn own_lines(ch: &Chart, g: &Geo, d: &Drawing, p: &[(f32, f32)]) -> Vec<Seg> {
    let r = g.r;
    let (l, e) = (r.x as f32, r.r() as f32);
    let Some(&a) = p.first() else { return vec![] };
    let b = p.get(1).copied().unwrap_or(a);
    let two = p.len() > 1;
    let st = &d.style;
    match d.tool.as_str() {
        "Line" if two => vec![extend(g, st.reach, a, b, st.left, st.right)],
        "Ray" if two => vec![extend(g, st.reach, a, b, st.left, true)],
        "Extended Line" if two => vec![extend(g, st.reach, a, b, true, true)],
        "Horizontal Line" => vec![((l, a.1), (e, a.1))],
        "Horizontal Ray" | "OHLC Ray" => vec![(a, (e, a.1))],
        "Horizontal Line Non-Extended" => vec![(a, (b.0, a.1))],
        VWAP => vwap(ch, g, d),
        "Vertical Line" | "Date Marker" => { let (y0, y1) = tall(ch, g, d); vec![((a.0, y0 as f32), (a.0, y1 as f32))] }
        "Parallel Lines" | "Parallel Rays" if two => [0.0, offset(p)].iter().map(|o| extend(g, st.reach, add(a, 0.0, *o), add(b, 0.0, *o), st.left, st.right || d.tool == "Parallel Rays")).collect(),
        "Pitchfork" | "Pitchfork - Schiff" | "Pitchfork - Modified Schiff" if p.len() > 2 => { let (s, m) = fork(&d.tool, p); vec![extend(g, st.reach, s, m, false, true), (b, p[2])] }
        "Gann Fan" if two => vec![],
        "Ellipse" | "Angled Ellipse" => oval(&d.tool, p).windows(2).map(|w| (w[0], w[1])).collect(),
        "Cycle" if two => {
            let (x0, w) = (a.0.min(b.0), (b.0 - a.0).abs().max(3.0));
            let n = if st.cycles >= 1.0 { st.cycles.min(400.0) as i32 } else { ((e - x0) / w).clamp(0.0, 400.0) as i32 };
            (0..=n).map(|k| { let x = x0 + k as f32 * w; ((x, r.y as f32), (x, r.b() as f32)) }).collect()
        }
        "Gann Grid" if two => {
            let (w, h) = ((b.0 - a.0).abs().max(8.0), (b.1 - a.1).abs().max(8.0));
            let k = h / w;
            let n = ((r.w as f32 / w + r.h as f32 / h) as i32 + 2).min(60);
            (-n..=n).flat_map(|j| { let y = a.1 + j as f32 * 2.0 * h; [extend(g, 0.0, (a.0, y), (a.0 + 10.0, y - 10.0 * k), true, true), extend(g, 0.0, (a.0, y), (a.0 + 10.0, y + 10.0 * k), true, true)] }).collect()
        }
        "Triangle" => { let mut v: Vec<_> = p.windows(2).map(|w| (w[0], w[1])).collect(); if p.len() > 2 { v.push((p[2], a)); } v }
        "Linear Regression" | "Raff Regression Channel" if two => regression(ch, d).map_or(vec![], |(m, n, o, _)| vec![extend(g, st.reach, (bar_x(ch, g, m.0 as f32), g.y(n)), (bar_x(ch, g, m.1 as f32), g.y(o)), st.left, st.right)]),
        "Rectangle" | "Extending Rectangle" | "Draw Volume Profile" if two => {
            let (x0, x) = if d.tool == "Extending Rectangle" { (a.0.min(b.0), e) } else { (a.0, b.0) };
            let mut v = vec![((x0, a.1), (x, a.1)), ((x, b.1), (x0, b.1))];
            if st.sides { v.extend([((x, a.1), (x, b.1)), ((x0, b.1), (x0, a.1))]); }
            if st.mid && d.tool.ends_with("Rectangle") { v.push(((x0, (a.1 + b.1) / 2.0), (x, (a.1 + b.1) / 2.0))); }
            v
        }
        _ => p.windows(2).map(|w| (w[0], w[1])).collect(),
    }
}
fn vwap(ch: &Chart, g: &Geo, d: &Drawing) -> Vec<Seg> {
    let from = (ch.index_of(d.pts[0].0).max(0.0) as usize).min(ch.s.len());
    let prices = averages(ch.s.bars[from..].iter().map(|b| ((b.h + b.l + b.c) as f64 / 3.0, b.vol as f64)));
    let at = |k: usize| (bar_x(ch, g, (from + k) as f32), g.y(prices[k] * ch.set.tick));
    let seen = |x: f32| x > g.r.x as f32 - 60.0 * g.s && x < g.r.r() as f32 + 60.0 * g.s;
    (1..prices.len()).map(|k| (at(k - 1), at(k))).filter(|(a, b)| seen(a.0) || seen(b.0)).collect()
}
fn averages(v: impl Iterator<Item = (f64, f64)>) -> Vec<f64> {
    let (mut sum, mut all) = (0.0, 0.0);
    v.map(|(p, w)| { sum += p * w; all += w; if all > 0.0 { sum / all } else { p } }).collect()
}
fn ratio_lines(ch: &Chart, d: &Drawing) -> Vec<(usize, f64, f64)> {
    let v = |k: usize| d.pts.get(k).map_or(f64::NAN, |p| p.1);
    let tick = ch.set.tick;
    let near = |x: f64| if d.style.round && tick > 0.0 { (x / tick).round() * tick } else { x };
    levels(&d.style).into_iter().map(|(k, q)| (k, near(match d.tool.as_str() { "Price Retracement" => v(1) + (v(0) - v(1)) * q / 100.0, "Price Expansion" => v(0) + (v(1) - v(0)) * q / 100.0, _ => v(2) + (v(1) - v(0)) * q / 100.0 }), q)).filter(|x| x.1.is_finite()).collect()
}
fn regression(ch: &Chart, d: &Drawing) -> Option<((usize, usize), f64, f64, f64)> {
    let (a, b) = (ch.index_of(d.pts[0].0), ch.index_of(d.pts.get(1)?.0));
    let (a, b) = (a.min(b).max(0.0) as usize, (a.max(b) as usize).min(ch.s.len().checked_sub(1)?));
    let n = b.checked_sub(a)? + 1;
    if n < 3 { return None; }
    let y: Vec<f64> = ch.s.bars[a..=b].iter().map(|z| z.c as f64 * ch.set.tick).collect();
    let (mx, my) = ((n - 1) as f64 / 2.0, y.iter().sum::<f64>() / n as f64);
    let (sxy, sxx) = y.iter().enumerate().fold((0.0, 0.0), |s, (i, v)| (s.0 + (i as f64 - mx) * (v - my), s.1 + (i as f64 - mx).powi(2)));
    let k = sxy / sxx;
    let at = |i: usize| my + k * (i as f64 - mx);
    let w = if d.tool == "Raff Regression Channel" {
        ch.s.bars[a..=b].iter().enumerate().map(|(i, z)| (z.h as f64 * ch.set.tick - at(i)).max(at(i) - z.l as f64 * ch.set.tick)).fold(0.0, f64::max)
    } else {
        (y.iter().enumerate().map(|(i, v)| (v - at(i)).powi(2)).sum::<f64>() / n as f64).sqrt()
    };
    Some(((a, b), at(0), at(n - 1), w))
}

pub fn pixels(ch: &Chart, g: &Geo, cols: Option<&Cols>, d: &Drawing) -> Vec<(f32, f32)> {
    if d.tool == "Stationary Text" { return d.pts.iter().map(|p| (g.r.x as f32 + g.r.w as f32 * p.0 as f32 / 1e6, g.r.y as f32 + g.r.h as f32 * p.1 as f32)).collect(); }
    let tpo = ch.is_tpo().then_some(cols).flatten().and_then(|c| Some((c, ch.study(crate::prof::TPO)?))).filter(|(_, k)| !ch.studies[*k].out.tpo.is_empty());
    d.pts.iter().map(|p| {
        let x = match tpo {
            Some((c, k)) => { let t = &ch.studies[k].out.tpo; let j = t.partition_point(|t| t.p.start <= p.0).saturating_sub(1); let end = t.get(j + 1).map_or(p.0.max(t[j].p.start + 1), |n| n.p.start); c.x[j].0 + c.x[j].1 * ((p.0 - t[j].p.start) as f32 / (end - t[j].p.start).max(1) as f32).clamp(0.0, 1.0) }
            None if g.clock.is_some() => g.tx(p.0),
            None => g.x(ch.index_of(p.0) as f32),
        };
        (x, g.y(p.1))
    }).collect()
}

fn on(s: &Style, k: usize) -> bool {
    s.show.get(k).copied().unwrap_or(false)
}
fn measure(ch: &Chart, st: &Style, a: (Nanos, f64), b: (Nanos, f64)) -> Vec<String> {
    let dv = b.1 - a.1;
    let (i, j) = (ch.index_of(a.0), ch.index_of(b.0));
    let bars = (j - i).abs();
    let secs = (b.0 - a.0).abs() / 1_000_000_000;
    let (lo, hi) = (i.min(j).max(0.0) as usize, (i.max(j).max(-1.0) + 1.0) as usize);
    let sum = |f: fn(&af_core::Bar) -> i64| ch.s.bars.get(lo..hi.min(ch.s.len())).map_or(0, |v| v.iter().map(f).sum::<i64>()) as f64;
    (0..SHOW.len()).filter(|k| on(st, *k)).map(|k| match k {
        0 => show(dv, ch.set.format),
        1 => format!("{:.0} ticks", dv / ch.set.tick),
        2 => format!("{:.2}%", dv / a.1 * 100.0),
        3 => format!("{bars:.0} bars"),
        4 => format!("{}h {:02}m", secs / 3600, secs / 60 % 60),
        5 => format!("{:.1}\u{b0}", (dv / ch.set.tick / ch.set.per_bar.max(1e-9)).atan2(bars.max(1e-9)).to_degrees()),
        6 => format!("{:.2} currency", dv / ch.set.tick * ch.set.tick_value),
        7 => format!("@ {}", show(b.1, ch.set.format)),
        8 | 9 => when(ch, b.0)[k - 8].clone(),
        10 => format!("V {}", big(sum(|z| z.vol as i64))),
        11 => format!("A-B {}", big(sum(|z| z.ask_vol as i64 - z.bid_vol as i64))),
        _ => format!("{} trades", big(sum(|z| z.trades as i64))),
    }).collect()
}
fn reward(p: &[(Nanos, f64)]) -> Option<f64> {
    let (s, e, t) = (p.first()?.1, p.get(1)?.1, p.get(2)?.1);
    (s != e).then(|| (t - e).abs() / (e - s).abs())
}
fn place(at: (f32, f32), w: i32, h: i32, al: usize, val: usize, gap: i32) -> Rect {
    let (x, y) = (at.0 as i32, at.1 as i32);
    rect(match al { 0 => x + gap, 1 => x - w / 2, _ => x - w - gap }, match val { 0 => y - h - gap, 1 => y - h / 2, _ => y + gap }, w, h)
}
fn label(c: &mut impl Paint, st: &Style, f: Font, col: Rgb, at: (f32, f32), al: usize, val: usize, t: Vec<String>) {
    let t: Vec<String> = t.into_iter().filter(|x| !x.is_empty()).collect();
    if t.is_empty() { return; }
    let t: Vec<String> = if st.upright { t.join(" ").chars().map(String::from).collect() } else if st.multi { t } else { vec![t.join(" | ")] };
    let lh = c.text_h(f);
    let w = t.iter().map(|x| c.text_w(x, f)).max().unwrap_or(0);
    let q = place(at, w, lh * t.len() as i32, al, val, 4);
    if st.ground { c.fill_a(rect(q.x - 2, q.y - 1, q.w + 4, q.h + 2), st.ground_color, 1.0); }
    for (k, x) in t.iter().enumerate() { let tw = c.text_w(x, f); c.text(q.x + (w - tw) * if st.upright { 1 } else { al.min(2) as i32 } / 2, q.y + k as i32 * lh, x, f, col); }
}
fn leave(r: Rect, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let cut = |a: f32, b: f32, lo: f32, hi: f32| if b > hi { (hi - a) / (b - a) } else if b < lo { (lo - a) / (b - a) } else { 1.0 };
    let t = cut(a.0, b.0, r.x as f32, r.r() as f32).min(cut(a.1, b.1, r.y as f32, r.b() as f32)).clamp(0.0, 1.0);
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}
fn gann(q: f64) -> String {
    if q >= 100.0 { format!("{:.0}x1", q / 100.0) } else { format!("1x{:.0}", 100.0 / q.max(1e-9)) }
}
fn mark_size(g: &Geo, st: &Style) -> f32 {
    if st.by_bar && g.clock.is_none() { st.size as f32 * g.sp / 2.0 } else { st.size as f32 * g.s * 0.7 }
}
fn mark(c: &mut impl Paint, kind: usize, (x, y): (f32, f32), r: f32, w: f32, col: Rgb) {
    let turn = |v: &[(f32, f32)], n: usize| -> Vec<(f32, f32)> { v.iter().map(|q| { let mut q = *q; for _ in 0..n { q = (-q.1, q.0); } (x + q.0 * r, y + q.1 * r) }).collect() };
    let way = [0, 2, 1, 3];
    match kind {
        0 => c.circle(x, y, r, 0.0, col, 1.0),
        1 => c.line(x - r, y, x + r, y, w, col, 1.0),
        2 => c.poly(&turn(&[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)], 0), col, 1.0),
        3 => {
            let at = |k: i32, l: f32| { let t = k as f32 * std::f32::consts::PI / 5.0; (x + l * r * t.sin(), y - l * r * t.cos()) };
            for k in 0..5 { c.poly(&[(x, y), at(2 * k - 1, 0.45), at(2 * k, 1.2), at(2 * k + 1, 0.45)], col, 1.0); }
        }
        4 => { c.line(x - r, y, x + r, y, w, col, 1.0); c.line(x, y - r, x, y + r, w, col, 1.0); }
        5 => { c.line(x - r, y - r, x + r, y + r, w, col, 1.0); c.line(x - r, y + r, x + r, y - r, w, col, 1.0); }
        6..=9 => { let q = turn(&[(0.0, 0.0), (0.8, 1.0), (-0.8, 1.0), (0.0, 2.2)], way[kind - 6]); c.poly(&q[..3], col, 1.0); c.line(q[0].0, q[0].1, q[3].0, q[3].1, w.max(r * 0.4), col, 1.0); }
        10..=13 => c.poly(&turn(&[(0.0, -1.0), (1.0, 0.8), (-1.0, 0.8)], way[kind - 10]), col, 1.0),
        _ => c.poly(&turn(&[(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)], 0), col, 1.0),
    }
}
fn text_font(g: &Geo, s: &Style) -> Font {
    Font { face: FACES[s.face.min(FACES.len() - 1)], px: (s.size.clamp(6.0, 96.0) as f32 * g.s) as i32, weight: if s.bold { 700 } else { 400 } + if s.italic { 1000 } else { 0 } + if s.underline { 2000 } else { 0 } }
}
fn text_size(c: &mut impl Paint, g: &Geo, d: &Drawing) -> (i32, i32, i32) {
    let f = text_font(g, &d.style);
    let h = c.text_h(f);
    (d.text.lines().map(|l| c.text_w(l, f)).max().unwrap_or(0), h * d.text.lines().count().max(1) as i32, h)
}

pub fn draw(c: &mut impl Paint, ch: &Chart, g: &Geo, cols: Option<&Cols>, d: &Drawing, sel: bool) {
    if d.pts.is_empty() || ch.is_tpo() && ch.study(crate::prof::TPO).is_none_or(|k| ch.studies[k].out.tpo.is_empty()) { return; }
    let p = pixels(ch, g, cols, d);
    let st = &d.style;
    let (w, col, al) = ((st.width as f32 * g.s).max(1.0), st.color, st.alpha as f32 / 100.0);
    let f = if matches!(d.tool.as_str(), "Marker" | "Swing Marker") { font(g, 11) } else { text_font(g, st) };
    let fm = ch.set.format;
    let a = p[0];
    let b = p.get(1).copied().unwrap_or(a);
    let bx = rect(a.0.min(b.0) as i32, a.1.min(b.1) as i32, (a.0 - b.0).abs() as i32, (a.1 - b.1).abs() as i32);
    let (y0, y1) = tall(ch, g, d);
    let old = c.clip(rect(g.r.x, y0, g.r.w, y1 - y0));
    match d.tool.as_str() {
        "Rectangle" | "Extending Rectangle" => {
            let q = if d.tool == "Extending Rectangle" { rect(bx.x, bx.y, g.r.r() - bx.x, bx.h) } else { bx };
            if st.fill { c.fill_a(q, st.color2, al); }
        }
        "Triangle" if p.len() > 2 && st.fill => c.poly(&p, st.color2, al),
        "Parallel Lines" | "Parallel Rays" if p.len() > 2 && st.fill => { let l = own_lines(ch, g, d, &p); if l.len() == 2 { c.poly(&[l[0].0, l[0].1, l[1].1, l[1].0], st.color2, al); } }
        "Ellipse" | "Angled Ellipse" if st.fill => c.poly(&oval(&d.tool, &p), st.color2, al),
        "Reward/Risk" => {
            let l = |k: usize| st.looks.get(k).cloned().unwrap_or_default();
            if st.fill {
                let (x0, x1) = p.iter().fold((f32::MAX, f32::MIN), |s, q| (s.0.min(q.0), s.1.max(q.0)));
                for (k, q) in p.windows(2).enumerate() { c.fill_a(rect(x0 as i32, q[0].1.min(q[1].1) as i32, (x1 - x0).max(60.0 * g.s) as i32, (q[0].1 - q[1].1).abs() as i32), l(k).color, al); }
            }
            for (k, q) in p.windows(2).enumerate() { let s = l(k); if !s.hide { c.styled(q[0].0, q[0].1, q[1].0, q[1].1, (s.width as f32 * g.s).max(1.0), s.line as u32, s.color, 1.0); } }
            for (q, k) in p.iter().zip([3, 2, 4]) { let s = l(k); if !s.hide { mark(c, s.line, *q, s.size as f32 * g.s / 2.0, (s.width as f32 * g.s).max(1.0), s.color); } }
            if st.labels {
                for (k, (q, name)) in p.iter().zip(["Stop", "Entry", "Target"]).enumerate() {
                    let v = d.pts[k].1;
                    let far = d.pts.get(1).filter(|_| k != 1).map(|e| (v - e.1) / ch.set.tick);
                    let t = [Some(name.to_string()), on(st, 0).then(|| show(v, fm)), far.filter(|_| on(st, 1)).map(|n| format!("{n:.0} ticks")), far.filter(|_| on(st, 6)).map(|n| format!("{:.2} currency", n * ch.set.tick_value)), reward(&d.pts).filter(|_| k == 2).map(|r| format!("R/R {r:.2}"))];
                    label(c, st, f, col, *q, st.al, st.val, t.into_iter().flatten().collect());
                }
            }
        }
        "Draw Volume Profile" => {
            let (i, j) = (ch.index_of(d.pts[0].0), ch.index_of(d.pts.get(1).map_or(d.pts[0].0, |q| q.0)));
            let (i, j) = (i.min(j).max(0.0) as usize, (i.max(j) as usize + 1).min(ch.s.len()));
            if i < j { if let Some(v) = VolProfile::build(ch.levels(i..j).iter(), ch.s.vap_step.max(1), 0.7, Method::Total, true) {
                let max = v.rows.iter().map(|r| r.vol()).max().unwrap_or(1).max(1) as f32;
                let (x0, x1) = (bar_x(ch, g, i as f32) - g.sp / 2.0, bar_x(ch, g, j as f32) - g.sp / 2.0);
                for (k, r) in v.rows.iter().enumerate() {
                    let (y0, y1) = (g.y((v.px(k) as f64 + 0.5) * ch.set.tick), g.y((v.px(k) as f64 - 0.5) * ch.set.tick));
                    let q = if k == v.poc { st.color2 } else if k >= v.val && k <= v.vah { lerp(col, 0xffffff, 0.25) } else { col };
                    c.fill_a(rect(x0 as i32, y0.round() as i32, ((x1 - x0) * r.vol() as f32 / max) as i32, ((y1.round() - y0.round()) as i32).max(1)), q, 0.25 + al);
                }
                if st.labels { for (n, r) in [("POC", v.poc), ("VAH", v.vah), ("VAL", v.val)] { let pr = v.px(r) as f64 * ch.set.tick; c.text(x1 as i32 + 4, g.y(pr) as i32 - f.px / 2 - 1, &format!("{n} {}", show(pr, fm)), f, if n == "POC" { st.color2 } else { THEME.dim }); } c.text(x0 as i32 + 3, g.y(v.hi_px as f64 * ch.set.tick) as i32 - f.px - 6, &format!("V {}", big(v.total() as f64)), f, THEME.dim); }
            } }
        }
        "Text" | "Stationary Text" => {
            let (tw, th, lh) = text_size(c, g, d);
            let q = place(a, tw, th, st.al, st.val, 0);
            if st.ground { c.round(rect(q.x - 4, q.y - 2, tw + 8, th + 4), 4, Some(st.ground_color), None); }
            for (k, l) in d.text.lines().enumerate() { let lw = c.text_w(l, f); c.text(q.x + (tw - lw) * st.al.min(2) as i32 / 2, q.y + k as i32 * lh, l, f, st.text_color); }
        }
        "Marker" | "Swing Marker" => {
            let r = mark_size(g, st);
            let i = (ch.index_of(d.pts[0].0) as usize).min(ch.s.len().saturating_sub(1));
            let low = d.tool == "Swing Marker" && ch.s.bars.get(i).is_some_and(|z| d.pts[0].1 <= (z.h + z.l) as f64 / 2.0 * ch.set.tick);
            if d.tool == "Marker" { mark(c, st.mark, a, r, w, col); } else if let Some(z) = ch.s.bars.get(i) {
                let y = g.y(if low { z.l } else { z.h } as f64 * ch.set.tick) + if low { r } else { -r };
                let k = if low { 1.0 } else { -1.0 };
                let own = if low { st.color2 } else { col };
                c.poly(&[(a.0, y), (a.0 - r, y + k * 1.7 * r), (a.0 + r, y + k * 1.7 * r)], own, 1.0);
                if st.labels { let t = show(if low { z.l } else { z.h } as f64 * ch.set.tick, fm); label(c, st, f, own, (a.0, y + k * 1.8 * r), 1, if low { 2 } else { 0 }, vec![t]); }
            }
        }
        _ => {}
    }
    let marks = level_lines(ch, g, d, &p);
    if !matches!(d.tool.as_str(), "Draw Volume Profile" | "Reward/Risk") {
        for (q, z) in own_lines(ch, g, d, &p) { c.styled(q.0, q.1, z.0, z.1, w, st.line as u32, col, 1.0); }
        for (k, _, (q, z)) in &marks { let (lc, lw, ll) = look(st, *k); c.styled(q.0, q.1, z.0, z.1, (lw as f32 * g.s).max(1.0), ll as u32, lc, 1.0); }
    }
    if matches!(d.tool.as_str(), "Line" | "Ray" | "Extended Line" | "Zig-Zag") {
        let mut sq = |q: (f32, f32)| c.fill_a(rect((q.0 - 3.0 * g.s) as i32, (q.1 - 3.0 * g.s) as i32, (6.0 * g.s) as i32, (6.0 * g.s) as i32), col, 1.0);
        if st.begin { sq(a); }
        if st.end && p.len() > 1 { sq(p[p.len() - 1]); }
    }
    if matches!(d.tool.as_str(), "Line" | "Ray" | "Extended Line" | "Arrow" | "Zig-Zag") {
        for k in 1..p.len() {
            let mut t: Vec<String> = if k + 1 == p.len() { d.text.lines().map(String::from).collect() } else { vec![] };
            if st.labels { t.extend(measure(ch, st, d.pts[k - 1], d.pts[k])); }
            label(c, st, f, col, p[k], st.al, st.val, t);
        }
    }
    match d.tool.as_str() {
        "Arrow" if p.len() > 1 => {
            let l = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(1.0);
            let (ux, uy, r) = ((b.0 - a.0) / l, (b.1 - a.1) / l, if st.head_fixed { st.head as f32 * g.s + w * 1.5 } else { l * st.head as f32 / 100.0 });
            c.poly(&[b, (b.0 - ux * r * 1.8 - uy * r, b.1 - uy * r * 1.8 + ux * r), (b.0 - ux * r * 1.8 + uy * r, b.1 - uy * r * 1.8 - ux * r)], col, 1.0);
        }
        "Chart Calculator" if p.len() > 1 => {
            let mut t = measure(ch, st, d.pts[0], d.pts[1]);
            if !st.multi { t = t.chunks(3).map(|v| v.join(" | ")).collect(); }
            let tw = t.iter().map(|x| c.text_w(x, f)).max().unwrap_or(0);
            let lh = f.px + 5;
            let q = rect((b.0 as i32 + 10).min(g.r.r() - tw - 16), (b.1 as i32 + 8).min(g.r.b() - lh * t.len() as i32 - 8), tw + 12, lh * t.len() as i32 + 6);
            if !t.is_empty() { c.round(q, 5, Some(THEME.raised), Some(col)); }
            for (k, x) in t.iter().enumerate() { c.text(q.x + 6, q.y + 3 + k as i32 * lh, x, f, THEME.text); }
        }
        "Price Retracement" | "Price Expansion" | "Price Projection" if st.labels => {
            for ((k, q, l), (_, v, _)) in marks.iter().zip(ratio_lines(ch, d)) {
                let s = [on(st, 2).then(|| format!("{q}%")), on(st, 0).then(|| show(v, fm)), on(st, 1).then(|| format!("{:.0} ticks", (v - d.pts[0].1) / ch.set.tick))];
                let at = if st.label_end { (l.1 .0.min(g.r.r() as f32), l.1 .1) } else { (l.0 .0.max(g.r.x as f32), l.0 .1) };
                label(c, st, f, look(st, *k).0, at, if st.label_end { 2 } else { 0 }, 0, vec![s.into_iter().flatten().collect::<Vec<_>>().join("   ")]);
            }
        }
        "Horizontal Line" | "Horizontal Ray" | "OHLC Ray" | "Horizontal Line Non-Extended" if st.labels => {
            let l = own_lines(ch, g, d, &p)[0];
            let (x0, x1) = (l.0 .0.min(l.1 .0), l.0 .0.max(l.1 .0));
            let mut t: Vec<String> = d.text.lines().map(String::from).collect();
            if on(st, 0) { t.push(show(d.pts[0].1, fm)); }
            label(c, st, f, col, (match st.al { 0 => x0, 1 => (x0 + x1) / 2.0, _ => x1 }, a.1), st.al, st.val, t);
        }
        "Vertical Line" | "Date Marker" if st.labels => {
            let [day, time] = when(ch, d.pts[0].0);
            let mut t: Vec<String> = [(day, 8), (time, 9)].into_iter().filter(|x| on(st, x.1)).map(|x| x.0).collect();
            t.extend(d.text.lines().map(String::from));
            let (y, val) = match st.val { 0 => (g.r.y, 2), 1 => (g.r.y + g.r.h / 2, 1), _ => (g.r.b(), 0) };
            label(c, st, f, col, (a.0, y as f32), st.al, val, t);
        }
        "Gann Fan" | "Fibonacci Fan" if st.labels && p.len() > 1 => {
            for (k, q, l) in &marks {
                let t = if d.tool == "Gann Fan" { gann(*q) } else { format!("{q}%") };
                let y = if d.tool == "Gann Fan" { a.1 + (b.1 - a.1) * *q as f32 / 100.0 } else { b.1 + (a.1 - b.1) * *q as f32 / 100.0 };
                let (at, al, val) = if st.label_end { (leave(g.r, l.0, l.1), 2, 0) } else { ((b.0, y), 0, 1) };
                label(c, st, f, look(st, *k).0, at, al, val, vec![t]);
            }
        }
        "Time Expansion" | "Time Projection" if st.labels => {
            for ((k, q, l), (_, _, n, _, t)) in marks.iter().zip(time_levels(ch, g.clock.is_some(), d)) {
                for (tags, y, val) in [(&st.tags[..2], l.0 .1, 2), (&st.tags[2..], l.1 .1, 0)] { label(c, st, f, look(st, *k).0, (l.0 .0, y), 0, val, tags.iter().map(|x| tag(ch, *x, *q, n, t)).collect()); }
            }
        }
        _ => {}
    }
    if d.alert { c.text(a.0 as i32 + 6, a.1 as i32 + 4, "\u{1F514}", f, THEME.warn); }
    if sel { for q in &p { c.circle(q.0, q.1, 4.0 * g.s, 0.0, THEME.bg, 1.0); c.circle(q.0, q.1, 4.0 * g.s, 1.4 * g.s, THEME.accent, 1.0); } }
    c.set_clip(old);
}

pub fn anchors(ch: &Chart, g: &Geo) -> Vec<(usize, f32, f32)> {
    if ch.is_tpo() || ch.set.hide_studies { return vec![]; }
    let on = ch.studies.iter().enumerate().filter(|(_, s)| s.def.id == crate::prof::ANCHOR && !s.set.hide && ch.reg(s.set.region) == 1);
    on.filter_map(|(k, s)| {
        let b = s.out.vbp.first()?.bars.start;
        let x = g.x(b as f32);
        let low = g.y(if g.inv { ch.s.bars[b].h } else { ch.s.bars[b].l } as f64 * ch.set.tick) + 13.0 * g.s;
        (x >= g.r.x as f32 && x < g.r.r() as f32).then(|| (k, x, low.clamp(g.r.y as f32 + 10.0 * g.s, g.r.b() as f32 - 7.0 * g.s)))
    }).collect()
}
pub fn anchor_at(ch: &Chart, x: i32, y: i32, s: f32) -> Option<usize> {
    let g = &ch.lay.geos.first()?.1;
    anchors(ch, g).into_iter().find(|a| (a.1 - x as f32).abs() < 9.0 * s && (a.2 - y as f32).abs() < 9.0 * s).map(|a| a.0)
}

fn dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    ((p.0 - a.0 - dx * t).powi(2) + (p.1 - a.1 - dy * t).powi(2)).sqrt()
}

pub fn hit(ch: &Chart, x: i32, y: i32, s: f32) -> Option<(u32, Option<usize>)> {
    hit_in(ch, &ch.drawings, x, y, s).map(|h| (ch.drawings[h.0].id, h.1))
}
pub fn hit_in(ch: &Chart, list: &[Drawing], x: i32, y: i32, s: f32) -> Option<(usize, Option<usize>)> {
    if ch.set.hide_drawings { return None; }
    let (no, g) = ch.lay.region(y)?;
    let m = (x as f32, y as f32);
    let here = |d: &Drawing| d.region.max(1) == *no || d.tool == "Vertical Line" && !d.style.within;
    list.iter().enumerate().rev().filter(|(_, d)| (!d.hidden || ch.set.show_hidden) && here(d) && !d.pts.is_empty()).find_map(|(n, d)| {
        let p = pixels(ch, g, ch.lay.cols.as_ref(), d);
        if let Some(k) = p.iter().position(|q| (q.0 - m.0).abs() < 7.0 * s && (q.1 - m.1).abs() < 7.0 * s) { return Some((n, Some(k))); }
        let near = lines(ch, g, d, &p).iter().any(|l| dist(m, l.0, l.1) < 5.0 * s);
        let b = p.get(1).copied().unwrap_or(p[0]);
        let inside = match d.tool.as_str() {
            "Text" | "Stationary Text" => { let n = d.text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f32; let z = d.style.size as f32 * s; place(p[0], (n * z * 0.6) as i32, (z * 1.4 * d.text.lines().count().max(1) as f32) as i32, d.style.al, d.style.val, 0).has(x, y) }
            "Ellipse" => m.0 >= p[0].0.min(b.0) && m.0 <= p[0].0.max(b.0) && m.1 >= p[0].1.min(b.1) && m.1 <= p[0].1.max(b.1),
            "Marker" | "Swing Marker" => { let r = mark_size(g, &d.style) * 2.2; (p[0].0 - m.0).abs() < r.max(12.0 * s) && (p[0].1 - m.1).abs() < r.max(16.0 * s) }
            _ => false,
        };
        (near || inside).then_some((n, None))
    })
}

pub fn value_at(ch: &Chart, d: &Drawing, ts: Nanos) -> Vec<f64> {
    let (Some(a), b) = (d.pts.first(), d.pts.get(1)) else { return vec![] };
    let i = ch.index_of(ts);
    let sloped = |from: f64, to: f64| -> Vec<f64> { let Some(b) = b else { return vec![] }; let (x0, x1) = (ch.index_of(a.0), ch.index_of(b.0)); if x0 == x1 || i < x0.min(x1) + from || i > x0.max(x1) + to { return vec![]; } vec![a.1 + (b.1 - a.1) * (i - x0) / (x1 - x0)] };
    let far = if d.style.reach > 0.0 { b.map_or(0.0, |b| (ch.index_of(b.0) - ch.index_of(a.0)).abs()) * d.style.reach } else { 1e12 };
    match d.tool.as_str() {
        "Horizontal Line" => vec![a.1],
        "Horizontal Ray" | "OHLC Ray" => if ts >= a.0 { vec![a.1] } else { vec![] },
        "Line" => sloped(if d.style.left { -far } else { 0.0 }, if d.style.right { far } else { 0.0 }),
        "Arrow" => sloped(0.0, 0.0),
        "Ray" => {
            let ahead = b.is_none_or(|b| b.0 >= a.0);
            sloped(if d.style.left || !ahead { -far } else { 0.0 }, if d.style.left || ahead { far } else { 0.0 })
        }
        "Extended Line" => sloped(-far, far),
        "Price Retracement" | "Price Expansion" | "Price Projection" => ratio_lines(ch, d).into_iter().map(|x| x.1).collect(),
        "Rectangle" | "Extending Rectangle" => b.map_or(vec![], |b| if d.tool != "Rectangle" || ts <= b.0.max(a.0) { vec![a.1, b.1] } else { vec![] }),
        "Reward/Risk" => d.pts.iter().map(|p| p.1).collect(),
        "Text" | "Stationary Text" | "Marker" | "Swing Marker" | "Vertical Line" | "Date Marker" | "Cycle" | "Chart Calculator" | "Draw Volume Profile" => vec![],
        _ => {
            let (n, t) = (4000, ch.set.tick.max(1e-9));
            let mid = ch.s.bars.last().map_or(a.1, |b| b.c as f64 * ch.set.tick);
            let first = (i - n as f64 / 2.0).max(0.0) as usize;
            let g = Geo { r: rect(0, 0, n, 20_000), lo: mid - 10_000.0 * t, hi: mid + 10_000.0 * t, log: false, inv: false, first, end: first + n as usize, x0: 0.0, sp: 1.0, s: 1.0, back: 0, clock: None };
            let x = g.x(i as f32);
            lines(ch, &g, d, &pixels(ch, &g, None, d)).into_iter().filter(|(a, b)| (a.0 - b.0).abs() > 0.01 && x >= a.0.min(b.0) && x <= a.0.max(b.0)).map(|(a, b)| g.val(a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))).collect()
        }
    }
}

pub const LINE_STYLES: [&str; 5] = ["Solid", "Dash", "Dot", "Dash-Dot", "Dash-Dot-Dot"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_average_price_weighs_the_volume() {
        assert_eq!(averages([(10.0, 0.0), (10.0, 1.0), (20.0, 3.0)].into_iter()), [10.0, 10.0, 17.5]);
    }
    use crate::chart::Library;
    use crate::model::{ChartFile, ChartSet};
    use af_core::Bar;

    fn chart() -> (Chart, Geo) {
        let mut c = Chart::new(1, ChartFile { num: 1, set: ChartSet { symbol: "ESH7-CME".into(), tick: 0.25, ..Default::default() }, ..Default::default() }, &Library::default(), &mut vec![]);
        for i in 0..100i64 { c.s.push(&Bar::tick(i * 60_000_000_000, 400 + i, 1, false)); }
        let g = Geo { r: rect(0, 0, 1000, 500), lo: 90.0, hi: 140.0, log: false, inv: false, first: 0, end: 100, x0: 5.0, sp: 10.0, s: 1.0, back: 0, clock: None };
        c.lay.geos = vec![(1, g)];
        (c, g)
    }
    fn min(i: i64) -> i64 {
        i * 60_000_000_000
    }

    #[test]
    fn every_tool_draws_with_any_number_of_points() {
        let (c, g) = chart();
        let mut cv = Canvas::new(1000, 500);
        for t in TOOLS.iter().chain(&MORE) {
            for n in 1..=t.2.max(3) {
                let pts = (0..n as i64).map(|k| (min(10 + k * 20), 110.0 + k as f64 * 5.0)).collect();
                let d = Drawing { id: 1, tool: t.1.into(), region: 1, pts, text: "x\ny".into(), style: default_style(t.1), ..Default::default() };
                draw(&mut cv, &c, &g, None, &d, true);
                assert!(lines(&c, &g, &d, &pixels(&c, &g, None, &d)).iter().all(|l| l.0 .0.is_finite() && l.1 .1.is_finite()), "{}", t.1);
            }
        }
    }
    #[test]
    fn heatmap_time_and_price_map_to_pixels_and_back() {
        let (mut c, g) = chart();
        let h = Geo { clock: Some((min(50), 1e7)), ..g };
        c.lay.geos = vec![(1, h)];
        let (x, y) = (h.tx(min(50) - 3_000_000_000), h.y(110.0) as i32);
        assert_eq!((x, h.time(x) - (min(50) - 3_000_000_000)), (700.0, 0));
        let (t, v) = point(&c, Some((700, y)), true).unwrap();
        assert!((t - (min(50) - 3_000_000_000)).abs() < 1_000_000_00 && (v - 110.0).abs() < 0.3);
        c.add_drawing(Drawing { tool: "Line".into(), region: 1, pts: vec![(min(50) - 5_000_000_000, 100.0), (min(50) - 1_000_000_000, 120.0)], ..Default::default() });
        let (mx, my) = (h.tx(min(50) - 3_000_000_000) as i32, h.y(110.0) as i32);
        assert_eq!((hit(&c, mx, my, 1.0), hit(&c, mx, my + 60, 1.0)), (Some((1, None)), None));
        assert_eq!(hit(&c, h.tx(min(50) - 1_000_000_000) as i32, h.y(120.0) as i32, 1.0), Some((1, Some(1))));
        let mut cv = Canvas::new(1000, 500);
        draw(&mut cv, &c, &h, None, &c.drawings[0], true);
    }
    #[test]
    fn retracement_levels_and_line_values() {
        let (c, _) = chart();
        let d = Drawing { tool: "Price Retracement".into(), pts: vec![(min(0), 100.0), (min(10), 120.0)], style: Style { levels: "0;50;100".into(), ..Default::default() }, ..Default::default() };
        assert_eq!(ratio_lines(&c, &d).iter().map(|x| x.1).collect::<Vec<_>>(), [120.0, 110.0, 100.0]);
        let mut l = Drawing { tool: "Line".into(), pts: vec![(min(0), 100.0), (min(10), 120.0)], ..Default::default() };
        assert_eq!((value_at(&c, &l, min(5)), value_at(&c, &l, min(20)).len()), (vec![110.0], 0));
        l.tool = "Ray".into();
        assert_eq!(value_at(&c, &l, min(20)), [140.0]);
    }
    #[test]
    fn drawings_are_found_under_the_mouse() {
        let (mut c, g) = chart();
        c.add_drawing(Drawing { tool: "Line".into(), region: 1, pts: vec![(min(10), 100.0), (min(50), 120.0)], ..Default::default() });
        let (x, y) = (g.x(30.0) as i32, g.y(110.0) as i32);
        assert_eq!((hit(&c, x, y, 1.0), hit(&c, x, y + 40, 1.0)), (Some((1, None)), None));
        assert_eq!(hit(&c, g.x(10.0) as i32, g.y(100.0) as i32, 1.0), Some((1, Some(0))));
    }
    #[test]
    fn measures_and_extensions() {
        let (c, _) = chart();
        let mut d = Drawing { tool: "Line".into(), pts: vec![(min(10), 100.0), (min(20), 102.5)], ..Default::default() };
        let show6 = |d: &Drawing| measure(&c, &d.style, d.pts[0], d.pts[1]);
        assert_eq!(show6(&d)[1..], ["10 ticks", "2.50%", "10 bars", "0h 10m", "45.0\u{b0}"]);
        assert!(value_at(&c, &d, min(30)).is_empty());
        d.style.right = true;
        assert_eq!(value_at(&c, &d, min(30)), [105.0]);
        d.style.show[1] = false;
        assert_eq!(show6(&d)[1..], ["2.50%", "10 bars", "0h 10m", "45.0\u{b0}"]);
        let r = Drawing { tool: "Price Retracement".into(), pts: vec![(min(0), 100.0), (min(10), 120.1)], style: Style { levels: "50".into(), round: true, ..Default::default() }, ..Default::default() };
        assert_eq!(ratio_lines(&c, &r)[0].1, 110.0);
    }
    #[test]
    fn regression_follows_the_closes() {
        let (c, _) = chart();
        let d = Drawing { tool: "Raff Regression Channel".into(), pts: vec![(min(10), 0.0), (min(19), 0.0)], style: Style::default(), ..Default::default() };
        let (r, a, b, w) = regression(&c, &d).unwrap();
        assert!(r == (10, 19) && (a - 102.5).abs() < 1e-9 && (b - 104.75).abs() < 1e-9 && w < 1e-9);
    }
    fn drawing(tool: &str, pts: &[(i64, f64)]) -> Drawing {
        Drawing { tool: tool.into(), region: 1, pts: pts.iter().map(|p| (min(p.0), p.1)).collect(), style: default_style(tool), ..Default::default() }
    }
    #[test]
    fn time_tools_and_cycles_count_bars() {
        let (c, g) = chart();
        let mut d = drawing("Time Expansion", &[(10, 100.0), (20, 110.0)]);
        d.style.levels = "0;38.2;161.8".into();
        let v = time_levels(&c, false, &d);
        assert_eq!(v.iter().map(|l| (l.0, l.2, l.3)).collect::<Vec<_>>(), [(0, 0.0, 10.0), (1, 4.0, 14.0), (2, 16.0, 26.0)]);
        assert_eq!((tag(&c, 3, 161.8, 16.0, v[2].4), tag(&c, 0, 1.0, 1.0, 0)), ("161.8%  16 bars".into(), String::new()));
        d.tool = "Time Projection".into();
        d.pts.push((min(40), 105.0));
        assert_eq!(time_levels(&c, false, &d)[2].3, 56.0);
        let mut y = drawing("Cycle", &[(10, 100.0), (20, 110.0)]);
        y.style.cycles = 3.0;
        let l = lines(&c, &g, &y, &pixels(&c, &g, None, &y));
        assert_eq!((l.len(), l[3].0 .0 - l[0].0 .0), (4, 300.0), "three cycles of 10 bars lie between four lines");
    }
    #[test]
    fn pitchfork_and_parallels_have_lines_on_both_sides() {
        let (c, _) = chart();
        let d = drawing("Pitchfork", &[(10, 110.0), (20, 120.0), (20, 100.0)]);
        let v = value_at(&c, &d, min(30));
        assert_eq!(v.len(), 5);
        for (a, b) in v.iter().zip([110.0, 115.0, 105.0, 120.0, 100.0]) { assert!((a - b).abs() < 0.01, "{v:?}"); }
        let p = drawing("Parallel Lines", &[(10, 100.0), (20, 110.0), (10, 104.0)]);
        let v = value_at(&c, &p, min(15));
        assert!(v.len() == 2 && (v[0] - 105.0).abs() < 0.01 && (v[1] - 109.0).abs() < 0.01, "{v:?}");
        assert!(value_at(&c, &p, min(30)).is_empty(), "it ends at its second point");
    }
    #[test]
    fn older_drawings_keep_their_look() {
        let mut d = drawing("Pitchfork", &[(10, 110.0), (20, 120.0), (20, 100.0)]);
        (d.style.ver, d.style.levels) = (1, "50;100".into());
        assert_eq!(renewed(d).style.levels, "50;-50;100;-100");
        let mut r = drawing("Reward/Risk", &[(10, 100.0), (20, 98.0), (30, 104.0)]);
        (r.style.ver, r.style.looks) = (1, vec![]);
        let r = renewed(r);
        assert_eq!((r.pts.iter().map(|p| p.1).collect::<Vec<_>>(), reward(&r.pts), r.style.looks.len()), (vec![98.0, 100.0, 104.0], Some(2.0), 5));
        assert_eq!(renewed(r.clone()), r, "only once");
    }
    #[test]
    fn labels_and_line_ends() {
        let (_, g) = chart();
        assert_eq!((place((100.0, 50.0), 40, 10, 0, 0, 4), place((100.0, 50.0), 40, 10, 1, 1, 4), place((100.0, 50.0), 40, 10, 2, 2, 4)), (rect(104, 36, 40, 10), rect(80, 45, 40, 10), rect(56, 54, 40, 10)));
        assert_eq!(extend(&g, 2.0, (100.0, 100.0), (110.0, 95.0), true, true), ((80.0, 110.0), (130.0, 85.0)));
        assert_eq!(extend(&g, 0.0, (100.0, 100.0), (110.0, 100.0), false, true), ((100.0, 100.0), (1005.0, 100.0)));
        assert_eq!(leave(g.r, (500.0, 250.0), (1500.0, 250.0)), (1000.0, 250.0));
        assert_eq!((gann(12.5), gann(33.3), gann(100.0), gann(800.0)), ("1x8".into(), "1x3".into(), "1x1".into(), "8x1".into()));
    }
}
