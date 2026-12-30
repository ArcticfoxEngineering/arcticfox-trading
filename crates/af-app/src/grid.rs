use crate::chart::{Def, Kind, Study};
use crate::model::*;
use crate::{multi, secret, tools, App};
use af_core::store::{civil, days_from_civil};
use af_ui::gfx::lerp;
use af_ui::ui::num_text;
use af_ui::{col, hash, rect, Align, Rect, Ui};
use serde_json::{json, Value};
use std::rc::Rc;

#[derive(Clone, PartialEq, Debug)]
pub enum Target {
    Service,
    General,
    Trade,
    Gfx,
    Header,
    Symbols,
    Tool(String),
    Chart(u32),
    ChartGfx(u32),
}

pub enum K {
    Head,
    Info(String),
    Bool,
    Num(f64, f64, f64),
    Text,
    Pass,
    Words,
    List(Vec<String>),
    Map(Vec<(f64, String)>),
    Pick(Vec<String>),
    Color,
    Veil,
    Pen(&'static str, bool),
    Time,
    Date,
    Sound,
    Do(&'static [&'static str]),
}
pub struct Item {
    pub name: String,
    pub key: String,
    pub k: K,
}
pub fn it(name: &str, key: impl Into<String>, k: K) -> Item {
    Item { name: name.into(), key: key.into(), k }
}
pub fn head(name: &str) -> Item {
    it(name, "", K::Head)
}
fn fit_gateway(svc: &mut Value) {
    let g = af_rithmic::rapi_gateways(svc["rithmic_system"].as_str().unwrap_or(""));
    if !g.iter().any(|x| svc["rithmic_gateway"] == *x) { svc["rithmic_gateway"] = json!(g.first().unwrap_or(&"")); }
}
fn list(v: &[&str]) -> K {
    K::List(v.iter().map(|s| s.to_string()).collect())
}
fn num(step: f64, lo: f64, hi: f64) -> K {
    K::Num(step, lo, hi)
}


pub fn hms(v: f64) -> String {
    let s = v as i64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
pub fn parse_hms(s: &str) -> Option<f64> {
    let mut p = s.trim().split(':').map(|x| x.parse::<f64>().ok());
    let v = p.next()?? * 3600.0 + p.next().unwrap_or(Some(0.0))? * 60.0 + p.next().unwrap_or(Some(0.0))?;
    (0.0..86_400.0).contains(&v).then_some(v)
}
pub fn ymd(v: f64) -> String {
    if v == 0.0 { return String::new(); }
    let (y, m, d) = civil(v as i64);
    format!("{y:04}-{m:02}-{d:02}")
}
pub fn parse_ymd(s: &str) -> Option<f64> {
    if s.trim().is_empty() { return Some(0.0); }
    let p: Vec<i64> = s.trim().split(['-', '/']).map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = p[..] else { return None };
    ((1970..2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days_from_civil(y, m as u32, d as u32) as f64)
}
pub fn in_text(st: &Study, k: usize) -> String {
    let d = &st.def.inputs[k];
    let v = st.set.inputs.get(k).copied().unwrap_or(d.def);
    match d.kind {
        Kind::Bool => if v != 0.0 { "Yes" } else { "No" }.into(),
        Kind::List => d.choices.get(v as usize).cloned().unwrap_or_default(),
        Kind::Time => hms(v),
        Kind::Date => if v == 0.0 { "0".into() } else { ymd(v) },
        Kind::Color => format!("#{:06X}", v as u32),
        Kind::Text => st.set.texts.get(&k).cloned().unwrap_or_default(),
        Kind::Study => format!("ID{v}"),
        Kind::Subgraph => format!("SG{v}"),
        Kind::Chart => format!("#{v}"),
        Kind::Num | Kind::Int => num_text(v),
    }
}
const ORDER: [(&str, &[u32]); 16] = [
    ("Trade Management by Study", &[0, 1, 2, 3, 4, 16, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15]),
    ("Double Stochastic - Bressert", &[0, 1, 5, 2, 3]),
    ("Senkou Span A & B", &[0, 4, 1, 2, 3]),
    ("Volume Weighted Average Price", &[0, 2, 9, 3, 4, 11, 7, 1, 12, 13, 14, 15]),
    ("Volume Weighted Average Price - Rolling", &[0, 17, 9, 3, 4, 7, 16, 2, 1, 12, 13, 14, 15]),
    ("Moving Average - Rolling High Accuracy", &[0, 3, 4, 7, 13, 2, 1, 9, 10, 11, 12]),
    ("Numeric Information Reference", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 33, 20]),
    ("Period OHLC-Variable Period", &[0, 1, 2, 8, 3, 6, 4, 7, 9, 5]),
    ("Trading the Nines", &[1, 0]),
    ("Zig Zag", &[15, 16, 17, 18, 19, 20, 0, 34, 27, 24, 22, 21, 26, 29, 2, 25, 37, 30, 33, 35, 31, 32, 1, 23, 3, 36, 38, 39, 40]),
    ("Moving Average Envelope", &[0, 1, 3, 7, 4, 5]),
    ("Horizontal Lines at Increment", &[5, 6, 7, 0, 1, 4, 3, 2, 8]),
    ("Narrow Range Bar", &[2, 0, 3, 1, 4, 5, 6]),
    ("Wide Range Bar", &[3, 0, 1, 2, 4, 5, 6]),
    ("Percent Change Since Open", &[0, 5, 6, 4, 1, 3]),
    ("Volume At Price Threshold Alert V2", &[0, 1, 2, 3, 4, 5, 13, 6, 7, 8, 9, 10, 11]),
];
pub fn input_items(d: &Def, set: &StudySet, others: &[(u32, String, Rc<Def>)], charts: &[(f64, String)]) -> Vec<Item> {
    let mut prev = 0.0;
    let order = ORDER.iter().find(|o| o.0 == d.name).map_or(&[][..], |o| o.1);
    let mut v: Vec<(usize, Item)> = d.inputs.iter().enumerate().map(|(n, i)| {
        let v = set.inputs.get(n).copied().unwrap_or(i.def);
        let lim = |v: f64, big: f64| if i.max > i.min { v } else { big };
        let k = match i.kind {
            Kind::Num => num(if i.def.fract() != 0.0 { 0.1 } else { 1.0 }, lim(i.min, -1e12), lim(i.max, 1e12)),
            Kind::Int => num(1.0, lim(i.min, -1e9), lim(i.max, 1e9)),
            Kind::Bool => K::Bool,
            Kind::Color => K::Color,
            Kind::List if i.choices.len() == 11 && i.choices[0] == "Open" => others.iter().find(|o| set.based_on > 0 && o.0 == set.based_on).map_or(K::List(i.choices.clone()), |o| K::Map(o.2.subs.iter().map(|s| (s.0 as f64 - 1.0, s.1.clone())).collect())),
            Kind::List => K::List(i.choices.clone()),
            Kind::Time => K::Time,
            Kind::Date => K::Date,
            Kind::Text => K::Text,
            Kind::Study => K::Map(std::iter::once((0.0, "Price Graph (ID:0)".to_string())).chain(others.iter().filter(|o| o.0 != set.id).map(|o| (o.0 as f64, format!("ID:{}  {}", o.0, o.1)))).collect()),
            Kind::Subgraph if prev == 0.0 => K::Map(crate::chart::PRICE.iter().enumerate().map(|(k, s)| (k as f64 + 1.0, format!("{s} (SG{})", k + 1))).collect()),
            Kind::Subgraph => K::Map(others.iter().find(|o| o.0 as f64 == prev).map_or(vec![(v, format!("SG{v}"))], |o| o.2.subs.iter().map(|s| (s.0 as f64, format!("{} (SG{})", s.1, s.0))).collect())),
            Kind::Chart => K::Map(std::iter::once((0.0, "This chart".to_string())).chain(charts.iter().cloned()).collect()),
        };
        prev = v;
        let x = it(&if i.no == 0 { i.name.clone() } else { format!("{}   (In:{})", i.name, i.no) }, if i.kind == Kind::Text { format!("/texts/{n}") } else { format!("/inputs/{n}") }, k);
        (order.iter().position(|o| o + 1 == i.no).unwrap_or(order.len()), x)
    }).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}


fn number(v: &Value) -> f64 {
    v.as_f64().or(v.as_bool().map(|b| b as u8 as f64)).unwrap_or(0.0)
}
fn put(p: &mut Value, n: f64) {
    *p = match p { Value::Bool(_) => json!(n != 0.0), Value::Number(x) if !x.is_f64() => json!(n as i64), _ => json!(n) };
}
pub type Buf = Option<(u64, String)>;

pub fn rows(u: &mut Ui, r: Rect, items: &[Item], v: &mut Value, buf: &mut Buf, split: f32) -> Option<(usize, usize)> {
    let t = u.t;
    let rh = u.px(27);
    u.c.round(r, u.px(5), Some(t.field), Some(t.line));
    let r = r.inset(1);
    let y0 = u.scroll(u.id("rows"), r, items.len() as i32 * rh + u.px(6));
    let old = u.c.clip(r);
    let mut out = None;
    for (n, i) in items.iter().enumerate() {
        let q = rect(r.x, r.y + u.px(2) + n as i32 * rh - y0, r.w - u.px(12), rh);
        let id = u.id(&i.key) ^ hash(&i.name);
        if (q.b() < r.y || q.y > r.b()) && ![id, !id, id ^ 1].contains(&u.m.focus) { continue; }
        if let K::Head = i.k {
            let f = u.small();
            let w = u.c.text_w(&i.name.to_uppercase(), f);
            u.c.text_in(rect(q.x + u.px(10), q.y + u.px(4), q.w, q.h - u.px(4)), &i.name.to_uppercase(), f, t.accent, Align::Left);
            u.c.hline(q.x + w + u.px(20), q.r(), q.y + q.h / 2 + u.px(2), t.line);
            continue;
        }
        if u.over(q) { u.fill(q, lerp(t.field, t.hover, 0.35)); }
        let w = if matches!(i.k, K::Info(_)) && i.name.is_empty() { u.px(14) } else { (q.w as f32 * split) as i32 };
        let (f, c) = (u.font(), if matches!(i.k, K::Info(_)) { t.dim } else { t.text });
        u.c.text_in(rect(q.x + u.px(14), q.y, w - u.px(18), q.h), &i.name, f, c, Align::Left);
        let mut z = rect(q.x + w, q.y + u.px(2), q.w - w, q.h - u.px(4));
        if let K::Info(s) = &i.k { u.dim(z, s); continue; }
        if let K::Do(b) = &i.k {
            for (k, s) in b.iter().enumerate() {
                let f = u.font();
                let w = u.c.text_w(s, f) + u.px(22);
                if u.scope(n as u64, |u| u.button(z.left(w), s)) { out = Some((n, k)); }
                z.left(u.px(6));
            }
            continue;
        }
        let Some(p) = v.pointer_mut(&i.key) else { continue };
        let mut done = false;
        let mut typed = |u: &mut Ui, text: String, set: &mut dyn FnMut(&str) -> bool| {
            let mut s = match buf { Some((k, s)) if *k == id && u.m.focus == id => s.clone(), _ => text };
            if !u.edit(id, z, &mut s) { return false; }
            let ok = set(&s);
            *buf = Some((id, s));
            ok
        };
        match &i.k {
            K::Bool => { let mut b = number(p) != 0.0; done = u.scope(id, |u| u.check(z, if b { "Yes" } else { "No" }, &mut b)); if done { put(p, b as u8 as f64); } }
            K::Num(step, lo, hi) => { let mut x = number(p); done = u.num(id, z, &mut x, *step, *lo, *hi); if done { put(p, x); } }
            K::List(c) => { let mut k = number(p) as usize; done = u.combo(id, z, &mut k, c); if done { put(p, k as f64); } }
            K::Map(c) => {
                let x = number(p);
                let mut k = c.iter().position(|c| c.0 == x).unwrap_or(usize::MAX);
                let names: Vec<String> = c.iter().map(|c| c.1.clone()).collect();
                done = u.combo(id, z, &mut k, &names);
                if done { put(p, c[k].0); }
            }
            K::Pick(c) => { let mut k = c.iter().position(|c| p == c).unwrap_or(usize::MAX); done = u.combo(id, z, &mut k, c); if done { *p = json!(c[k]); } }
            K::Color => { let mut x = number(p) as u32; let s = format!("#{x:06X}"); done = u.color(id, z.left(u.px(90)), &mut x); if done { put(p, x as f64); } z.left(u.px(10)); u.dim(z, &s); }
            K::Veil => {
                let mut x = number(p) as u32;
                done = u.color(id, z.left(u.px(90)), &mut x);
                if done { put(p, x as f64); }
                z.left(u.px(10));
                u.dim(z.left(u.px(70)), &format!("#{x:06X}"));
                let (g, k) = i.key.rsplit_once('/').unwrap();
                let Some(Value::Object(veil)) = v.pointer_mut(&format!("{g}/veil")) else { continue };
                let mut a: crate::model::Veil = veil.get(k).and_then(|a| serde_json::from_value(a.clone()).ok()).unwrap_or_default();
                let (b, n) = (z.left(u.px(62)), z.left(u.px(64)));
                let hit = u.scope(id, |u| u.check(b, "Hide", &mut a.hide));
                z.left(u.px(6));
                if u.num(!id, n, &mut a.pct, 5.0, 0.0, 100.0) || hit { veil.insert(k.into(), to(&a)); done = true; }
                u.dim(z, "% transparent");
            }
            K::Pen(key, lined) => {
                let Ok(g) = serde_json::from_value::<Gfx>(v["gfx"].clone()) else { continue };
                let (mut p, mut a) = (g.pens.get(*key).cloned().unwrap_or_default(), g.veil.get(*key).cloned().unwrap_or_default());
                let mut x = p.color.unwrap_or_else(|| g.usual(key));
                if u.color(id, z.left(u.px(60)), &mut x) { p.color = Some(x); }
                z.left(u.px(8));
                let q = z.left(u.px(54));
                if p.color.is_none() { u.dim(q, "Usual"); } else if u.scope(id, |u| u.button(q, "Reset")) { p.color = None; }
                z.left(u.px(8));
                let q = z.left(u.px(60));
                u.scope(id, |u| u.check(q, "Hide", &mut a.hide));
                u.num(!id, z.left(u.px(60)), &mut a.pct, 5.0, 0.0, 100.0);
                z.left(u.px(5));
                u.dim(z.left(u.px(92)), "% transparent");
                if *lined {
                    u.dim(z.left(u.px(40)), "Width");
                    u.num(id ^ 1, z.left(u.px(58)), &mut p.width, 0.5, 0.0, 30.0);
                    z.left(u.px(6));
                    u.combo(id ^ 2, z, &mut p.line, &std::iter::once("Usual").chain(LINES).map(String::from).collect::<Vec<_>>());
                }
                for (m, new, none) in [("/gfx/pens", to(&p), p == crate::model::Pen::default()), ("/gfx/veil", to(&a), a == crate::model::Veil::default())] {
                    let Some(Value::Object(m)) = v.pointer_mut(m) else { continue };
                    if none { done |= m.remove(*key).is_some(); } else if m.get(*key) != Some(&new) { m.insert(key.to_string(), new); done = true; }
                }
            }
            K::Text | K::Pass => { let mut s = p.as_str().unwrap_or("").to_string(); done = if matches!(i.k, K::Pass) { u.password(id, z, &mut s) } else { u.edit(id, z, &mut s) }; if done { *p = json!(s); } }
            K::Words => { let s = p.as_array().map_or(String::new(), |a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; ")); done = typed(u, s, &mut |s| { *p = json!(s.split(';').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>()); true }); }
            K::Time => { let s = hms(number(p)); done = typed(u, s, &mut |s| parse_hms(s).map(|x| put(p, x)).is_some()); }
            K::Date => { let s = ymd(number(p)); done = typed(u, s, &mut |s| parse_ymd(s).map(|x| put(p, x)).is_some()); }
            K::Sound => {
                let (b, a) = (z.right(u.px(52)), z.right(u.px(62)));
                let mut s = p.as_str().unwrap_or("").to_string();
                done = u.edit(id, rect(z.x, z.y, z.w - u.px(6), z.h), &mut s);
                if done { *p = json!(s); }
                if u.scope(id, |u| u.button(rect(a.x, a.y, a.w - u.px(4), a.h), "Select")) { af_ui::sys::file_dialog(u.w, n as u64, false, "Select Sound File", "Wave Files|*.wav|All Files|*.*", std::path::Path::new("."), "", false); }
                if u.scope(id, |u| u.button(b, "Test")) { af_ui::sys::sound(&s); }
            }
            K::Head | K::Info(_) | K::Do(_) => {}
        }
        if done { out = Some((n, usize::MAX)); }
    }
    u.c.set_clip(old);
    out
}

pub fn merge(base: &Value, new: &Value, cur: &mut Value) {
    match (base, new, cur) {
        (Value::Object(b), Value::Object(n), Value::Object(c)) => {
            for (k, v) in n {
                match (b.get(k), c.get_mut(k)) {
                    (Some(o), _) if o == v => {}
                    (Some(o), Some(x)) => merge(o, v, x),
                    _ => { c.insert(k.clone(), v.clone()); }
                }
            }
            for k in b.keys().filter(|k| !n.contains_key(*k)) { c.remove(k); }
        }
        (Value::Array(b), Value::Array(n), Value::Array(c)) if b.len() == n.len() && c.len() == n.len() => for k in 0..n.len() { if b[k] != n[k] { merge(&b[k], &n[k], &mut c[k]); } },
        (_, n, c) => *c = n.clone(),
    }
}


pub struct Grid {
    pub target: Target,
    base: Value,
    draft: Value,
    page: usize,
    sel: Option<usize>,
    buf: Buf,
    items: Vec<Item>,
    find: String,
}

fn to<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_default()
}
const LINES: [&str; 5] = ["Solid", "Dash", "Dot", "Dash-Dot", "Dash-Dot-Dot"];
pub const PL: [&str; 10] = [
    "Do Not Display", "Currency Value (C)", "Points (P)", "Points - Ignore Quantity (p)", "Ticks (T)", "Ticks - Ignore Quantity (t)", "Currency Value (C) & Points (P)", "Currency Value (C) & Points - Ignore Quantity (p)",
    "Currency Value (C) & Ticks (T)", "Currency Value (C) & Ticks - Ignore Quantity (t)",
];
pub fn formats() -> Vec<String> {
    FORMATS.iter().map(|f| f.0.to_string()).collect()
}
pub fn sounds() -> Vec<String> {
    std::iter::once("No Alert Sound".to_string()).chain((1..=10).map(|n| format!("Alert {n}"))).collect()
}
fn gfx_items(page: usize) -> Vec<Item> {
    let c = |n: &str, k: &str| it(n, format!("/gfx/{k}"), K::Veil);
    if page > 0 {
        let mut v = vec![head("Other"), it("Chart Text Size", "/gfx/font_size", num(1.0, 7.0, 30.0)), it("Line on Close / Line on Open / Mountain Width", "/gfx/line_width", num(0.5, 0.5, 30.0)), it("Glow On Lines", "/gfx/glow", K::Bool),
            head("Bars (Width In Percent Of The Bar Spacing, 0 = The Bar Width Of The Chart)"), it("Candlestick Width %", "/gfx/shape/candle", num(5.0, 0.0, 100.0)), it("OHLC Width %", "/gfx/shape/ohlc", num(5.0, 0.0, 100.0)), it("Price Volume Bars Width %", "/gfx/shape/volume", num(5.0, 0.0, 200.0)),
            it("Color Candlestick High-Low Using The Fill Colors", "/gfx/shape/wick_fill", K::Bool), it("Up/Down Coloring for OHLC Bars Based on Previous and Current Close", "/gfx/shape/ohlc_prev", K::Bool), it("Draw Bid and Ask Lines at Last Bar When Enabled (Chart >> Show Bid and Ask Lines)", "/gfx/shape/quotes_end", K::Bool), it("Underline Chart Header Field Names", "/gfx/shape/underline", K::Bool),
            head("Fonts (Size 0 = As Usual)")];
        for (n, k) in FONTS {
            v.extend([it(n, format!("/gfx/fonts/{k}/face"), K::List(std::iter::once("Usual").chain(tools::FACES).map(String::from).collect())), it(&format!("{n} - Size"), format!("/gfx/fonts/{k}/size"), num(1.0, 0.0, 40.0)), it(&format!("{n} - Bold"), format!("/gfx/fonts/{k}/bold"), K::Bool)]);
        }
        return v;
    }
    let mut v = vec![
        head("Colors"), it("Chart Background", "/gfx/background", K::Color), c("Chart Grid", "grid"), c("Chart Text", "text"), c("Chart Scale Border", "border"), c("Candlestick Up Outline", "up"), c("Candlestick Up Fill", "up_fill"),
        c("Candlestick Down Outline", "down"), c("Candlestick Down Fill", "down_fill"), c("Line on Close / Line on Open / Mountain", "line"), c("Bid Line and Bid Depth", "bid"), c("Ask Line and Ask Depth", "ask"), c("Buy Orders and Fills", "buy"), c("Sell Orders and Fills", "sell"),
    ];
    v.extend(PENS.iter().map(|p| if p.0.is_empty() { head(p.1) } else { it(p.1, "/gfx/pens", K::Pen(p.0, p.3)) }));
    v
}
const FONTS: [(&str, &str); 10] = [("Chart Header", "header"), ("Indicator Names", "names"), ("Price and Time Scale", "scale"), ("DOM Quantities/Sizes", "dom"), ("Order and Position Lines", "orders"), ("Chart Values and Quote Windows", "values"), ("Tool Values Windows", "tool"), ("Time and Sales Window", "tns"), ("Market Depth Window", "depth"), ("Indicator Summary", "summary")];
const VOLUMES: [&str; 9] = ["1", "0.1", "0.01", "0.001", "0.0001", "0.00001", "0.000001", "0.0000001", "0.00000001"];
fn symbol_items(p: usize) -> Vec<Item> {
    let s = |k: &str| format!("/symbols/{p}/{k}");
    vec![
        head("Symbol"), it("Symbol Pattern", s("pattern"), K::Text), it("", "", K::Info("? is one letter, # one or two digits: ES?#-CME fits ESH7-CME".into())), it("Description", s("desc"), K::Text), head("Prices"), it("Tick Size", s("tick"), num(0.01, 1e-8, 1e6)),
        it("Currency Value Per Tick", s("tick_value"), num(0.5, 0.0, 1e9)), it("Price Display Format", s("format"), K::List(formats())),
        head("Data (0 = As The Chart Has It)"), it("Historical Price Multiplier", s("hist_mult"), num(1.0, 0.0, 1e6)), it("Real-Time Price Multiplier", s("price_mult"), num(1.0, 0.0, 1e6)), it("Volume Multiplier", s("vol_mult"), num(1.0, 0.0, 1e6)), it("Volume Display Format", s("vol_digits"), list(&VOLUMES)), it("Volume at Price Multiplier", s("vap_mult"), num(1.0, 0.0, 1e6)), it("Allow Zero Value", s("zero"), K::Bool), it("Dates To Exclude From Chart (yyyy-mm-dd, ...)", s("exclude"), K::Text),
        head("Session"), it("Time Zone", s("zone"), K::List(std::iter::once("As The Chart Has It").chain(af_chart::time::zone_names()).map(String::from).collect())), it("Apply Intraday Session Times To Intraday Chart", s("own_times"), K::Bool), it("Session Start Time", s("start"), K::Time), it("Session End Time", s("end"), K::Time), it("Use Evening Session Times", s("evening"), K::Bool), it("Evening Start Time", s("eve_start"), K::Time), it("Evening End Time", s("eve_end"), K::Time), it("Start New Bar At Session Start", s("new_bar"), K::Bool),
        head("Trading"), it("Trade/Quote Symbol (Empty = The Chart's Own)", s("trade_symbol"), K::Text), it("Default Order Quantity (0 = As The Chart Has It)", s("qty"), num(1.0, 0.0, 10_000.0)), it("Maximum Order Quantity (0 = As In General Trade Settings)", s("max_qty"), num(1.0, 0.0, 10_000.0)), it("Maximum Position Allowed (0 = As In General Trade Settings)", s("max_pos"), num(1.0, 0.0, 100_000.0)), it("Commission Per Contract And Side", s("commission"), num(0.1, 0.0, 1e6)),
    ]
}
pub fn alert_rows() -> Vec<Item> {
    let b = |n: &str, k: &str| it(n, format!("/alert/{k}"), K::Bool);
    vec![
        head("Alert Condition"), it("Alert Condition", "/alert/formula", K::Text), it("", "", K::Info("Example: =AND(C > ID2.SG1, C[-1] <= ID2.SG1[-1])".into())), b("Enabled", "enabled"), it("Alert Name", "/alert/name", K::Text), b("Alert Only Once Per Bar", "once"), it("Repeat Every N Seconds While True (0 = Off)", "/alert/every_s", num(1.0, 0.0, 86_400.0)), b("Run The Alert Program", "run"), it("Send Telegram Message", "", K::Info("Not active yet".into())), b("Evaluate On Bar Close", "on_close"),
        b("Reset Alert Condition On New Bar", "reset"), it("Alert Sound", "/alert/sound", K::List(sounds())), b("Log Evaluated Formula at Each Evaluation", "log"), b("Disable Simple Alert After Trigger", "stop_after"),
    ]
}

pub const TRADING: usize = 6;
pub const LINKING: usize = 7;
pub const DEPTH: usize = 10;
pub const SHEETS: usize = 4;
const PAGES: &str = include_str!("pages.txt");
fn table(window: &str) -> impl Iterator<Item = &'static str> {
    let mark = format!("@{window}");
    PAGES.lines().skip_while(move |l| *l != mark).skip(1).take_while(|l| !l.starts_with('@'))
}
fn names(window: &str) -> Vec<String> {
    table(window).filter_map(|l| l.strip_prefix('#')).map(String::from).collect()
}
fn place(window: &str, page: usize, all: Vec<Item>, draft: &Value) -> Vec<Item> {
    let mut all: Vec<Option<Item>> = all.into_iter().map(Some).collect();
    let (mut at, mut v) = (0, vec![]);
    for l in table(window) {
        if l.starts_with('#') { at += 1; continue; }
        if at != page + 1 { continue; }
        if let Some(h) = l.strip_prefix('-') { v.push(head(h)); continue; }
        if let Some(s) = l.strip_prefix('*') { v.extend(if s == "alert" { alert_rows() } else { sound_items(draft) }); continue; }
        let (key, name) = l.split_once('|').unwrap_or((l, ""));
        let fits = |i: &Item| match (key.strip_prefix("Do:"), key.strip_prefix('=')) {
            (Some(b), _) => matches!(&i.k, K::Do(v) if v[0] == b),
            (_, Some(n)) => i.key.is_empty() && i.name == n,
            _ => key.strip_suffix('*').map_or(i.key == key, |k| i.key.starts_with(k)),
        };
        for n in 0..all.len() {
            if !all[n].as_ref().is_some_and(fits) { continue; }
            let mut i = all[n].take().unwrap();
            if !name.is_empty() { i.name = name.into(); }
            v.push(i);
            if all.get(n + 1).and_then(Option::as_ref).is_some_and(|i| i.name.is_empty() && matches!(i.k, K::Info(_))) { v.extend(all[n + 1].take()); }
        }
    }
    v
}
fn chart_items(draft: &Value, cover: String, speed: String) -> Vec<Item> {
    let b = |n: &str, k: &str| it(n, k, K::Bool);
    let zones = || af_chart::time::zone_names().map(String::from).collect::<Vec<_>>();
    let mut v = vec![

                it("Symbol", "/symbol", K::Text), it("Trade and Current Quote Symbol", "/trade_symbol", K::Text), b("Use As Trade Only Symbol", "/trade_only"), it("Chart Data Type", "/kind", list(&["Historical Chart", "Intraday Chart", "Intraday Chart Only"])), it("Date Range In File", "", K::Info(cover)),
                it("Bar Period Type", "/bar_type", list(&af_chart::bars::TYPES)), it("Setting", "/bar_set", K::Text), it("", "", K::Info(af_chart::bars::parts(draft["bar_type"].as_u64().unwrap_or(0) as usize).into())), it("Gap Fill", "/gap", list(&af_chart::bars::GAPS)), it("New Renko Bars", "/brick", list(&af_chart::bars::BRICKS)), it("Bar Period", "/hist", list(&["Days", "Weekly", "Monthly", "Quarterly", "Yearly"])),
                it("Days", "/hist_days", num(1.0, 1.0, 1000.0)), it("Graph Draw Type", "/draw", list(&DRAW_TYPES)), b("Footprint When Zoomed In", "/zoom_foot"), it("Footprint From Bar Spacing", "/zoom_foot_px", num(5.0, 1.0, 200.0)), b("Use Number Of Days To Load", "/use_days"), it("Days To Load", "/days", num(1.0, 1.0, 20_000.0)), b("Adjust Proportional With Bar Period", "/days_fit"),
                it("Date Range From (yyyy-mm-dd)", "/from", K::Date), it("Date Range To (yyyy-mm-dd)", "/to", K::Date), it("Weekend Data", "/weekend", list(&["Do Not Load Weekend Data", "Load All Weekend Data", "Load Saturday Data", "Load Sunday Data"])),
                it("Volume At Price Multiplier (Ticks Per Level, 0 = Automatic)", "/vap_mult", num(1.0, 0.0, 1e6)), it("Price Display Format", "/format", K::List(formats())), it("Tick Size", "/tick", num(0.01, 0.0, 1e6)), it("Currency Value Per Tick", "/tick_value", num(0.5, 0.0, 1e9)), b("Auto-Set From Data Feed", "/auto_tick"),
                it("Start Time", "/start", K::Time), it("End Time", "/end", K::Time), b("Use Evening Session", "/evening"), it("Evening Start Time", "/eve_start", K::Time), it("Evening End Time", "/eve_end", K::Time), b("New Bar At Session Start", "/new_bar"),
                b("Automatically Rollover Futures Symbol", "/rollover"), it("", "", K::Do(&["Apply Global Symbol Settings", "Edit Global Symbol Settings"])), it("", "", K::Do(&["Scale"])), it("Days to Load, Bar Period and Draw Type", "", K::Do(&["Save as Default for New Charts"])),

                b("Display Region Dividing Lines", "/region_lines"), b("Use Left Side Scale", "/left_scale"), b("Display Main Price Graph Values in Values Windows", "/values_price"), b("Draw Non-Highlight Drawings Underneath Main Graph and Indicators", "/under_plain"), b("Draw Highlight Drawings Underneath Main Graph and Indicators", "/under_fill"), b("Draw Advanced Custom Indicator Drawings Above Other Drawings", "/study_top"), b("Draw Horizontal/Vertical Grid Above Graphs", "/grid_above"), b("Highlight Timescale Dates, Months and Years", "/highlight_dates"), b("Lock Fill Space", "/lock_fill"), b("Hide Values Scale", "/hide_scale"),
                b("Hide Time Scale", "/hide_time"), b("Logarithmic Scale", "/log"), b("Adjust Tool Values to Tick Size", "/snap_tick"), it("Chart Region", "/region", K::List((1..=12).map(|n| n.to_string()).collect())), it("Number Of Forward Columns", "/forward", num(10.0, 0.0, 2000.0)), it("Historical Pullback Data", "/pull", list(&af_chart::bars::PULLS)), it("Continuous Contract", "/cont", list(&CONT)), b("Split Data Records (Applies to NumberOfTrades, Volume and Range Bars)", "/split"), b("Disable Data File Updating", "/no_update"), b("Allow Real-Time Updating of Historical Chart", "/live_hist"), b("Allow Zero Values", "/zero"), b("Combine Sun-Mon Daily Bars", "/sundays"), b("Include Sat-Sun Bars For Daily Charts", "/weekend_days"), b("Include Columns With No Data", "/empty"), b("Do Not Draw Columns With No Data", "/empty_hide"), b("Include Weekend Columns Before First Trade", "/empty_weekend"), it("Dates To Exclude (yyyy-mm-dd, ...)", "/exclude", K::Text),
                it("Time Zone", "/zone", K::List(std::iter::once("Use Global Time Zone".to_string()).chain(zones()).collect())), it("Chart Update Interval In Milliseconds (0=Use Global)", "/update_ms", num(10.0, 0.0, 10_000.0)), b("Load Order Fills for Current Day Only", "/today_fills"), it("Order Fills Start Date (Empty For All)", "/fills_day", K::Date), it("Order Fills Start Time", "/fills_time", K::Time), it("Open Position Average Price", "/average", list(&AVERAGES)), it("Trade Drawings Left Align %", "/order_left", num(5.0, 0.0, 100.0)), b("Align Order Cancel (X) Button to Right", "/order_cross"), b("Align Trade Drawings Text to Right", "/order_right"), b("Transparent Trade Drawings", "/order_clear"), it("Profit/Loss Format", "/pl_format", list(&PL)), b("Show Order Fills", "/show_fills"), b("Show Orders And Position", "/show_orders"), b("Chart Trade Mode On", "/trade_mode"), b("Trading Chart DOM On", "/trade_dom"), b("Show Market Data Columns", "/dom_columns"), it("", "", K::Do(&["Customize Chart/Trade DOM Columns"])), it("Recent Bid/Ask Volume: Seconds (0 = All)", "/dom_recent", num(5.0, 0.0, 86_400.0)),

                    it("Title Bar Name", "/title", K::Text), b("Use Title Bar Name as Tab Label", "/title_as_tab"), it("Real-Time Price Multiplier", "/price_mult", num(1.0, 1e-6, 1e6)), it("Historical Price Multiplier", "/hist_mult", num(1.0, 1e-6, 1e6)), it("Volume/Open Int. Multiplier", "/vol_mult", num(1.0, 1e-6, 1e6)), it("Volume Value Format", "/vol_digits", list(&VOLUMES)), it("Value Increment Per Bar in Ticks", "/per_bar", num(1.0, 0.01, 1e6)), b("Invert Prices", "/invert"), it("Volume Filter: Exclude >=", "/vol_max", num(1.0, 0.0, 1e9)),
                    it("Volume Filter: Exclude <=", "/vol_min", num(1.0, 0.0, 1e9)), b("Volume Filter: Filter Trade Completely", "/vol_whole"), b("Draw DOM Graph on Chart", "/dom_graph"), b("Show Volume Numbers", "/dom_numbers"), it("Width", "/dom_width", num(10.0, 40.0, 400.0)), it("Width in Bars (0 = The Width Above)", "/dom_bars", num(1.0, 0.0, 200.0)), b("Only Bid/Ask Levels with Greatest Volume", "/dom_most"), b("Only Single Level with Greatest Volume", "/dom_single"), b("Show Volume Totals And Percentages", "/dom_totals"), b("Show Spread", "/dom_spread"), b("Show Bid & Ask Prices", "/dom_prices"), b("Show The Market Heatmap Instead Of Bars", "/flow"), b("Market Heatmap Behind The Bars", "/heat"),
                    it("Colors", "/view/scheme", list(&crate::flow::SCHEMES)), it("Hours Of Market Depth And Trades To Load", "/heat_hours", num(1.0, 0.1, 120.0)), b("Trades As Balls", "/view/dots"), it("Size Of The Balls", "/view/dot_size", num(0.1, 0.25, 4.0)), it("Smallest Volume Of A Ball", "/view/dot_min", num(1.0, 0.0, 1e9)), b("Price Line", "/view/price"), b("Name The Largest Sizes Of The Book", "/view/walls"),
                    b("Volume Bars", "/view/volume"), b("Cumulative Delta", "/view/cvd"), b("Traded Volume At Price", "/view/profile"), b("Order Book Column", "/view/book"), it("Order Book Column: Ticks Per Row (0 = Automatic, 1 = Off)", "/view/book_ticks", num(1.0, 0.0, 1e6)), b("Best Bid And Ask Lines", "/view/quotes"), it("Copy Chart Drawings From Chart #'s", "/copy_drawings", K::Text), b("Show Chart Drawings for Different Symbols", "/copy_other"), b("Show Hidden Drawings", "/show_hidden"), b("Master Mode", "/master"), it("Link Number", "/link", K::List((0..=100).map(|n| if n == 0 { "None".into() } else { n.to_string() }).collect())),

                b("Display Day Of Week With Dates On Intraday Chart Time Scale", "/weekday"), b("Include Seconds on Intraday Chart Timescale", "/seconds"), b("Display Months as Names on Intraday Time Scale", "/month_names"), b("Reset Scales on Symbol Change in Chart", "/reset_scale"),
                b("Clear Trade and Current Quote Symbol on Symbol Change", "/clear_trade_sym"), b("Do Not Change Symbol Settings for Chart on Symbol Change (Not Recommended)", "/keep_look"), b("Autowrap Chart Header", "/wrap_header"), b("Allow Modification of Chart Drawings from Other Charts", "/copy_edit"), b("Combine Trades Into Original Summary Trade", "/one_trade"), b("Load Empty Bars for Date Range", "/empty_range"), it("Trade and Current Quote Symbol Price Multiplier (0 = 1)", "/trade_mult", num(1.0, 0.0, 1e6)), it("Maximum Market Depth Levels (0 = All)", "/max_levels", num(1.0, 0.0, 2000.0)), it("Number of Levels for Bid/Ask Depth Calculations (0 = All)", "/depth_calc", num(1.0, 0.0, 2000.0)), it("Market Depth Combine Increment in Ticks", "/dom_join", num(1.0, 0.0, 10_000.0)), b("Use Large Number Display Formatting for Market Depth", "/dom_large"), it("Limit Price Displayed to N Right Characters (0 = All)", "/right_chars", num(1.0, 0.0, 12.0)), it("Constant Range: Re-Center When The Last Bar Is More Ticks Away Than", "/recenter", num(1.0, 1.0, 100_000.0)), it("Drawing And Calculation Time", "", K::Info(speed)),
        it("", "", K::Do(&["Apply to Linked Charts"])), b("Show Vertical Grid", "/grid_v"), it("Vertical Grid Interval Type", "/grid_unit", list(&GRIDS)), it("Vertical Grid Interval Value", "/grid_n", num(1.0, 1.0, 10_000.0)),
    ];
    v.extend(LINKS.iter().enumerate().map(|(k, n)| b(n, &format!("/link_what/{k}"))));
    v.extend((0..12).map(|k| b(&format!("Region {} Horizontal Grid Lines", k + 1), &format!("/grid_h/{k}"))));
    v.extend((0..12).map(|k| it(&format!("Region {} Data Line", k + 1), format!("/data_line/{k}"), list(&["Visible", "Hidden", "Overlapped"]))));
    v
}
fn general_items() -> Vec<Item> {
    let b = |n: &str, k: &str| it(n, k, K::Bool);
    let zones = || af_chart::time::zone_names().map(String::from).collect::<Vec<_>>();
    vec![

                it("Data Files Folder", "/data_dir", K::Text), it("Chart Image Folder", "/image_dir", K::Text), it("Daily Data Editor", "/editor", K::Text), it("Chart Update Interval in Milliseconds", "/update_ms", num(10.0, 20.0, 10_000.0)), it("Save Open Chartbooks Every N Minutes (0 = Off)", "/autosave_min", num(1.0, 0.0, 1440.0)), b("Write Message Log To MessageLog.txt", "/log_file"),
                b("Enabled", "/open_on_start"), it("Files", "/start_files", K::Words), it("", "", K::Do(&["Use Open Chartbooks"])), it("Use Default Indicator Collection for New Charts", "/default_collection", K::Pick(std::iter::once(String::new()).chain(collections()).collect())), it("Default Chart Bar Spacing (0 = That Of The Last Chart Used)", "/new_spacing", num(1.0, 0.0, 200.0)), it("Default Right Side Fill Space", "/new_fill", num(1.0, 0.0, 500.0)), it("Global Time Zone", "/zone", K::List(zones())), b("Use Monday as Start of Week instead of Sunday", "/week_monday"),

                it("Program Name In The Title Bar", "/title_name", K::Text), b("Chartbook Tabs At The Bottom", "/tabs_bottom"), b("Type A Symbol In A Chart To Change It", "/type_symbol"), b("Display Chart Timeframe On Tabs When Title Bar Name Is Used On Chart Tab", "/tab_period"),
                it("Order Of The Charts In The CW Menu", "/cw_sort", list(&["As Opened", "By Name", "By Chart Number"])), it("Order Of The Commands In The Chart Shortcut Menu", "/menu_sort", list(&["As Arranged", "By Name", "By Command Number"])),
                b("Auto Hide Charts Title Bar And Scrollbar", "/auto_hide"), b("Print Only In Black And White", "/print_bw"), b("Hide Indicator Inputs On Charts", "/hide_inputs"), it("Display", "/look", list(&crate::lead::LOOKS)), b("Glass Effect On Windows And The Command Line", "/glass_ui"), b("Glass Effect On Charts", "/glass_charts"), it("Terminal Display", "/term_look", list(&crate::term::LOOKS)), b("Show On-Chart Status Messages", "/chart_messages"), b("Reset Bar Size/Spacing/Scale On Symbol Change", "/reset_symbol"), b("Reset Bar Size/Spacing/Scale On Timeframe Change", "/reset_period"),
                b("Minimize / Restore Detached Windows With Main Window", "/min_detached"), b("Bring Detached Windows to Top on Main Window Focus", "/front_detached"), b("Color Chart Tabs with Chart Link Number Color", "/link_tabs"), b("Ignore Minimized Windows When Tiling", "/tile_open"), b("Close Existing Chartbooks When Open Chartbook Group", "/group_closes"),
                it("Sound When The Connection Is Made Or Lost", "/conn_sound", K::List(sounds())), b("Message Window When The Connection Is Made Or Lost", "/conn_popup"),
                it("Scroll Multiplier (Bars Per Wheel Step)", "/scroll_bars", num(1.0, 1.0, 100.0)), it("Scroll Wheel", "/wheel_zoom", list(&["Scroll Wheel Scrolls Chart. With 'Ctrl' Changes Spacing", "Scroll Wheel Changes Spacing. With 'Ctrl' Scrolls Chart"])), b("No Scroll Wheel Support", "/no_wheel"),
                it("Global Cursor", "/cursor_mode", list(&["Off", "All Charts", "Charts With The Same Symbol"])), b("Auto Snap On Creation", "/snap_new"), b("Auto Snap On Adjust", "/snap_adjust"),
b("Show Headings", "/sheet_heads"), b("Show Grid Lines", "/sheet_grid"), b("Show Scroll Bars", "/sheet_bars"), b("Auto-Calculate", "/sheet_auto"), it("Font Size", "/sheet_px", num(1.0, 8.0, 32.0)),
                it("Sending", "", K::Info(String::new())), it("", "", K::Info("Automatic, with a random number of this install; stored without your account".into())), it("Sent", "", K::Info(String::new())), it("", "", K::Info("Version, country, hours of use, functions, indicators, chart types, symbols, kind of feed, rating".into())), it("Sent To", "", K::Info(String::new())), it("", "", K::Info("The Arcticfox server, with a random token of this install, and your own server if its address is set".into())), it("Never Sent", "", K::Info(String::new())), it("", "", K::Info("Names, logins, passwords, accounts, orders, file paths, text of scripts".into())), it("Your Rating Of The Program", "/usage_rating", list(&["None", "1", "2", "3", "4", "5"])), it("Your Own Server Address (Empty = None)", "/usage_server", K::Text), it("SHA-256 Fingerprint Of The Server Certificate", "/usage_pin", K::Text),
    ]
}
fn sound_items(draft: &Value) -> Vec<Item> {
    let b = |n: &str, k: &str| it(n, k, K::Bool);
    (0..draft["sounds"].as_array().map_or(0, Vec::len)).map(|k| it(&format!("Alert {}", k + 1), format!("/sounds/{k}"), K::Sound)).chain([head("Number Of Times To Play")]).chain((0..10).map(|k| it(&format!("Alert {}", k + 1), format!("/sound_times/{k}"), num(1.0, 1.0, 100.0)))).chain([head("User Defined Names")]).chain((0..10).map(|k| it(&format!("Alert {}", k + 1), format!("/sound_names/{k}"), K::Text))).chain([head("Program To Start (Full Path, Started Without A Shell With The Alert Text)")]).chain((0..10).map(|k| it(&format!("Alert {}", k + 1), format!("/alert_programs/{k}"), K::Text))).chain([
                b("Use User Defined Name Only In Alert Message", "/name_only"),
                head("Other"), b("Mute All Alert Sounds", "/mute"), it("Alert Program (Started Without A Shell With The Alert Text)", "/alert_program", K::Text), it("Send Alerts To Telegram", "", K::Info("Not active yet".into())), b("Show Alert Pop-up Window", "/alert_popup"), b("Show Alerts Log On Alert", "/alert_log"), b("Save Alerts Log To AlertsLog.txt", "/alert_file"), b("Play Alert 2 On Order Fills", "/fill_sound"),
            ]).collect()
}
fn trade_items() -> Vec<Item> {
    let b = |n: &str, k: &str| it(n, k, K::Bool);
    vec![

                it("Trade Mode", "", K::Info("Orders are simulated. Nothing is sent to a broker.".into())), b("Trading Locked", "/locked"), b("Confirm Orders", "/confirm"), b("Confirm Order Changes", "/confirm_change"), b("Confirm Order Cancellations", "/confirm_cancel"), b("Display Trade Account Below Trade Mode Box", "/trade_account"), b("Attach Trade Window to Right Side", "/trade_side"), b("Trading Keyboard Shortcuts Enabled", "/trade_keys"), it("Maximum Order Quantity", "/max_qty", num(1.0, 1.0, 10_000.0)), it("Maximum Position Allowed (0 = No Limit)", "/max_pos", num(1.0, 0.0, 100_000.0)), b("Require Stop Loss", "/need_stop"), b("Do Not Allow Adding to a Losing Position", "/no_add_loss"), it("Daily Loss Limit in Currency (0 = No Limit)", "/loss_limit", num(50.0, 0.0, 1e9)), b("Flatten Positions At The Daily Loss Limit", "/loss_flatten"), it("Flatten Positions At Time, Local (00:00:00 = Off)", "/flat_time", K::Time),
                b("Auto Trading Enabled - Global", "/auto_trade"), b("Disable Auto Trading On Startup", "/auto_off_on_start"), b("Play Alert 2 On Order Fills", "/fill_sound"),
                b("Use Symbol Commission Setting in Trade List and Statistics Calculations", "/list_fees"), b("Use Last In First Out Fill Matching", "/list_lifo"), b("Filter Initial Fills Which Are Part Of Existing Position", "/list_filter"),
                it("Start Date for Trades List, UTC (Empty For All)", "/list_day", K::Date), it("Start Time for Trades List, UTC", "/list_time", K::Time),
    ]
}

impl Grid {
    pub fn new(a: &App, target: Target, page: usize) -> Grid {
        let mut g = Grid { base: Grid::read(a, &target), draft: Value::Null, page, sel: None, buf: None, items: vec![], find: String::new(), target };
        g.draft = g.base.clone();
        if let Target::Tool(n) = &g.target { g.page = tool_names().position(|x| x == n).unwrap_or(0); }
        g
    }
    pub fn title_key(&self) -> &Target {
        &self.target
    }
    pub fn chart(&self) -> Option<u32> {
        match self.target { Target::Chart(k) | Target::ChartGfx(k) => Some(k), _ => None }
    }
    fn read(a: &App, t: &Target) -> Value {
        match t {
            Target::Chart(k) | Target::ChartGfx(k) => a.charts.get(k).map_or(Value::Null, |c| to(&c.set)),
            _ => {
                let mut s = a.set.clone();
                if *t == Target::Service { (s.svc.rithmic_pass, s.svc.dtc_pass) = (secret::open(&s.svc.rithmic_pass), secret::open(&s.svc.dtc_pass)); }
                let mut v = to(&s);
                v["_name"] = json!("");
                if *t == Target::Service { v["_adapter"] = json!(crate::nic::named(&s.rithmic_adapter)); }
                v
            }
        }
    }
    pub fn title(&self, a: &App) -> String {
        let c = |k: &u32| a.charts.get(k).map_or(String::new(), |c| c.title());
        match &self.target {
            Target::Service => "Data/Trade Service Settings".into(),
            Target::General => "General Settings".into(),
            Target::Trade => "General Trade Settings".into(),
            Target::Gfx => "Graphics Settings - Global".into(),
            Target::Header => "Customize Chart Header".into(),
            Target::Symbols => "Symbol Settings".into(),
            Target::Tool(_) => "Tool Settings".into(),
            Target::Chart(k) => format!("Chart Settings - {}", c(k)),
            Target::ChartGfx(k) => format!("Graphics Settings - {}", c(k)),
        }
    }
    pub fn size(&self) -> (i32, i32) {
        match self.target { Target::Chart(_) | Target::Symbols | Target::Tool(_) => (860, 640), Target::Service => (760, 560), Target::Gfx | Target::ChartGfx(_) => (1010, 640), _ => (720, 560) }
    }
    fn pages(&self) -> Vec<String> {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect();
        match &self.target {
            Target::Service => v(&["Main Settings", "Common Settings", crate::nic::NAME]),
            Target::General => names("general"),
            Target::Trade => names("trade"),
            Target::Header => v(&["Standard", "Trade DOM"]),
            Target::Gfx | Target::ChartGfx(_) => v(&["Colors and Widths", "Fonts and Other"]),
            Target::Chart(_) => names("chart"),
            Target::Symbols => self.draft["symbols"].as_array().map_or(vec![], |a| a.iter().map(|s| s["pattern"].as_str().unwrap_or("").to_string()).collect()),
            Target::Tool(_) => tool_names().map(String::from).collect(),
        }
    }
    fn rows(&mut self, a: &App) -> Vec<Item> {
        let b = |n: &str, k: &str| it(n, k, K::Bool);
        match (&self.target, self.page) {
            (Target::Service, 0) => {
                let s = |k: &str| format!("/svc/{k}");
                fit_gateway(&mut self.draft["svc"]);
                let mut v = vec![head("Service"), it("Current Selected Service", "/svc/service", list(&SERVICES)), head("Service Settings")];
                match self.draft["svc"]["service"].as_u64() {
                    Some(1) => {
                        let system = self.draft["svc"]["rithmic_system"].as_str().unwrap_or("");
                        v.extend([it("Server", s("rithmic_system"), K::Pick(af_rithmic::rapi_systems().iter().map(|x| x.0.to_string()).collect())), it("Target Server", s("rithmic_gateway"), K::Pick(af_rithmic::rapi_gateways(system).iter().map(|x| x.to_string()).collect()))]);
                        v.extend([it("Username", s("rithmic_user"), K::Text), it("Password", s("rithmic_pass"), K::Pass), it("", "", K::Info(crate::nic::FIRST.into())), it("", "", K::Info("Your Rithmic login is kept on this PC only and never sent to the Arcticfox server. That server only gives past market depth and options, free".into())), head("Copyright and Trademark Notices")]);
                        v.extend(crate::dlg::NOTICES.lines().map(|l| it("", "", K::Info(l.into()))));
                    }
                    Some(2) => v.extend([it("Server Address", s("dtc_host"), K::Text), it("Port", s("dtc_port"), num(1.0, 1.0, 65535.0)), it("Username", s("dtc_user"), K::Text), it("Password", s("dtc_pass"), K::Pass)]),
                    Some(3) => v.push(it("Prices", "", K::Info("made up by the program, to try it without a service".into()))),
                    Some(4) => v.push(it("Exchanges", "", K::Info(af_free::exchanges().map(|e| e.1).collect::<Vec<_>>().join(", ")))),
                    _ => v.push(it("Data", "", K::Info("only what is in the data files".into()))),
                }
                if self.draft["svc"]["service"].as_u64() != Some(4) { v.extend([head("Free Exchanges"), it("Also Use The Free Exchanges (No Account Needed)", s("free"), K::Bool)]); }
                v.extend([head("ICE Futures"), it("Use My Account At Interactive Brokers", s("ice"), K::Bool), it("", "", K::Info("TWS or IB Gateway has to run on this computer, logged in, with its API allowed. DXH7-ICEUS, COILH7-ICEEU".into())), it("", "", K::Info("Live with the market data of ICE in that account, else 15 to 20 minutes old. No orders are sent".into()))]);
                v.extend([head("Saved DTS Configuration"), it("Saved Configurations", "/_name", K::Pick(a.set.configs.keys().cloned().collect())), it("DTS Config", "/_name", K::Text), it("", "", K::Do(&["Load", "Save", "Delete"]))]);
                v
            }
            (Target::Service, crate::nic::PAGE) => crate::nic::rows(a),
            (Target::Service, _) => vec![
                head("Connection"), b("Connect on Program Startup", "/connect_on_start"), b("Reconnect on Failure", "/reconnect"), head("Data Storage"), it("Intraday Data Storage Time Unit", "/store_unit", list(&STORE_UNITS)),
                it("Maximum Historical Intraday Days to Download (Non-Tick, 0 = What The Charts Show)", "/max_days", num(1.0, 0.0, 20_000.0)), it("Maximum Historical Intraday Days to Download (1-Tick)", "/days_ticks", num(0.5, 0.0, 30.0)),
                it("Number Of Stored Time And Sales Records", "/tns_records", num(500.0, 10.0, 100_000.0)), it("Maximum Time & Sales Depth Levels", "/depth_levels", num(5.0, 1.0, 2000.0)), b("Record Market Depth Data", "/record_depth"),
            ],
            (Target::General, p) => place("general", p, general_items(), &self.draft),
            (Target::Trade, p) => place("trade", p, trade_items(), &self.draft),
            (Target::Gfx, p) => gfx_items(p),
            (Target::Header, p) => std::iter::once(head("Show In The Chart Header")).chain(HEADER.iter().enumerate().map(|(k, n)| b(n, &format!("/{}/{k}", if p == 0 { "header" } else { "header_dom" })))).collect(),
            (Target::Symbols, p) => symbol_items(p),
            (Target::Tool(_), p) => {
                let name = tool_names().nth(p).unwrap_or("Line");
                let cfg = self.draft["tool_cfg"][name].as_u64().unwrap_or(0);
                if self.draft["tool_cfg"][name].is_null() { for v in [&mut self.base, &mut self.draft] { v["tool_cfg"][name] = json!(0); } }
                let key = format!("{name}#{cfg}");
                if self.draft["tools"][&key].is_null() { let d = to(&tools::default_style(name)); self.base["tools"][&key] = d.clone(); self.draft["tools"][&key] = d; }
                let n = tools::fit(name, &mut self.draft["tools"][&key]);
                tools::fit(name, &mut self.base["tools"][&key]);
                let esc = |s: &str| s.replace('~', "~0").replace('/', "~1");
                let s = |k: &str| format!("/tools/{}/{k}", esc(&key));
                let mut v = vec![head(name), it("Config", format!("/tool_cfg/{}", esc(name)), K::List((1..=24).map(|n| format!("Config {n}")).collect()))];
                v.extend(style_items(name, n, &s));
                v
            }
            (Target::ChartGfx(_), p) => std::iter::once(it("Use These Settings Instead of the Global Graphics Settings", "/own_gfx", K::Bool)).chain(gfx_items(p)).collect(),
            (Target::Chart(k), p) => {
                let c = a.charts.get(k);
                let day = |t: i64| ymd(t.div_euclid(af_core::store::DAY) as f64);
                let cover = c.and_then(|c| c.cover).map_or("no data".into(), |(x, y)| format!("{} to {}", day(x), day(y)));
                let speed = c.map_or(String::new(), |c| format!("{:.1} ms, {:.1} ms", c.paint_ms, c.calc_ms));
                place("chart", p, chart_items(&self.draft, cover, speed), &self.draft)
            }
        }
    }
    fn found(&mut self, a: &App) -> Vec<Item> {
        let (page, find) = (self.page, self.find.to_lowercase());
        let mut v = vec![];
        for (p, name) in self.pages().into_iter().enumerate() {
            self.page = p;
            let mut q: Vec<Item> = self.rows(a);
            q.retain(|i| !i.key.is_empty() && find.split_whitespace().all(|w| i.name.to_lowercase().contains(w)));
            if !q.is_empty() { v.push(head(&name)); v.append(&mut q); }
        }
        self.page = page;
        v
    }
    pub fn file(&mut self, n: usize, p: &std::path::Path) {
        if let Some(v) = self.items.get(n).and_then(|i| self.draft.pointer_mut(&i.key)) { *v = json!(p.to_string_lossy()); }
    }

    fn apply(&mut self, a: &mut App) {
        if self.base == self.draft { return; }
        let mut cur = Grid::read(a, &self.target);
        merge(&self.base, &self.draft, &mut cur);
        if let Some(k) = self.chart() {
            if let (Ok(n), true) = (serde_json::from_value::<ChartSet>(cur), a.charts.contains_key(&k)) { a.take_chart_set(k, n); }
        } else if let Ok(mut n) = serde_json::from_value::<Settings>(cur) {
            if self.target == Target::Service { (n.svc.rithmic_pass, n.svc.dtc_pass) = (secret::seal(&n.svc.rithmic_pass), secret::seal(&n.svc.dtc_pass)); }
            a.take_settings(n);
        }
        self.base = Grid::read(a, &self.target);
        self.draft = self.base.clone();
    }
    fn action(&mut self, a: &mut App, b: usize) {
        match (&self.target, self.page) {
            (Target::Service, crate::nic::PAGE) => {
                crate::nic::action(a, b, self.draft["_adapter"].as_str().unwrap_or(""));
            }
            (Target::Service, _) => {
                let name = self.draft["_name"].as_str().unwrap_or("").trim().to_string();
                if name.is_empty() { return a.say("Enter a name in DTS Config first"); }
                match b {
                    0 => if let Some(s) = a.set.configs.get(&name) { let mut s = s.clone(); (s.rithmic_pass, s.dtc_pass) = (secret::open(&s.rithmic_pass), secret::open(&s.dtc_pass)); self.draft["svc"] = to(&s); },
                    1 => if let Ok(mut s) = serde_json::from_value::<Service>(self.draft["svc"].clone()) { (s.rithmic_pass, s.dtc_pass) = (secret::seal(&s.rithmic_pass), secret::seal(&s.dtc_pass)); a.set.configs.insert(name.clone(), s); a.say(format!("Saved DTS configuration {name}")); },
                    _ => { a.set.configs.remove(&name); self.draft["_name"] = json!(""); a.say(format!("Deleted DTS configuration {name}")); }
                }
                a.save_settings();
                for v in [&mut self.base, &mut self.draft] { v["configs"] = to(&a.set.configs); }
            }
            (Target::General, 0) => self.draft["start_files"] = json!(a.books.iter().filter_map(|b| b.path.as_ref()).map(|p| std::path::absolute(p).unwrap_or(p.clone()).to_string_lossy().into_owned()).collect::<Vec<_>>()),
            (Target::Chart(_), 0) if b == 1 => a.open_grid(Target::Symbols, 0),
            (Target::Chart(k), LINKING) => { let k = *k; self.apply(a); a.link_settings(k); }
            (Target::Chart(_), 0) => {
                let s = self.draft["symbol"].as_str().unwrap_or("").to_string();
                match a.set.symbol(&s) { Some(x) => { self.draft["tick"] = json!(x.tick); self.draft["tick_value"] = json!(x.tick_value); self.draft["format"] = json!(x.format); self.draft["desc"] = json!(x.desc); if let Ok(mut c) = serde_json::from_value::<ChartSet>(self.draft.clone()) { x.dress(&mut c, None); self.draft = to(&c); } } None => a.say(format!("There are no Symbol Settings for {s}")) }
            }
            _ => {}
        }
    }
    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = u.c.bounds().inset(u.px(12));
        let pages = self.pages();
        let mut bar = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let side = matches!(self.target, Target::Symbols | Target::Tool(_));
        if side {
            let mut l = r.left(u.px(230));
            r.left(u.px(10));
            if self.target == Target::Symbols {
                let mut b = l.bottom(u.px(28));
                l.bottom(u.px(6));
                let w = b.w / 3;
                if u.button(rect(b.x, b.y, w - u.px(3), b.h), "Add") { if let Some(v) = self.draft["symbols"].as_array_mut() { v.push(to(&SymSet { pattern: "NEW?#-CME".into(), tick: 0.01, tick_value: 1.0, format: 13, end: 86_399.0, eve_end: 86_399.0, new_bar: true, ..Default::default() })); self.page = v.len() - 1; self.sel = Some(self.page); } }
                b.left(w + u.px(3));
                if u.button_on(rect(b.x, b.y, w - u.px(3), b.h), "Duplicate", self.page < pages.len()) { if let Some(v) = self.draft["symbols"].as_array_mut() { let s = v[self.page].clone(); self.page += 1; v.insert(self.page, s); } u.again(); return true; }
                b.left(w);
                if u.button_on(b, "Remove", pages.len() > 1) { if let Some(v) = self.draft["symbols"].as_array_mut() { if self.page < v.len() { v.remove(self.page); self.page = self.page.min(v.len().saturating_sub(1)); } } u.again(); return true; }
            }
            self.sel = Some(self.page);
            let id = u.id("pages");
            u.table(id, l, &[col(if self.target == Target::Symbols { "Symbol" } else { "Tool" }, 200, Align::Left)], pages.len(), &mut self.sel, &mut |i| af_ui::Row { cells: vec![pages[i].clone()], ..Default::default() });
            if let Some(n) = self.sel.filter(|n| *n != self.page) { self.page = n; u.again(); }
        } else if pages.len() > 1 {
            let names: Vec<&str> = pages.iter().map(String::as_str).collect();
            let mut none = usize::MAX;
            let (old, find) = (self.page, !self.find.trim().is_empty());
            let h = u.tab_rows(r, if find { &mut none } else { &mut self.page }, &names);
            if find && none != usize::MAX { self.page = none; self.find.clear(); }
            if self.page != old || find && none != usize::MAX { u.again(); }
            r.top(h + u.px(8));
            let mut q = r.top(u.px(28));
            r.top(u.px(8));
            u.dim(q.left(u.px(56)), "Search");
            let id = u.id("find");
            if u.edit(id, q, &mut self.find) { self.buf = None; u.again(); }
        }
        self.items = if self.find.trim().is_empty() || side { self.rows(a) } else { self.found(a) };
        let split = if matches!(self.target, Target::Gfx | Target::ChartGfx(_)) { 0.4 } else if self.target == Target::Service { 0.48 } else { 0.55 };
        let ty = self.draft["bar_type"].as_u64();
        let hit = u.scope(if self.find.is_empty() { self.page as u64 } else { 1000 }, |u| rows(u, r, &self.items, &mut self.draft, &mut self.buf, split));
        if let (Some(t), true) = (self.draft["bar_type"].as_u64().filter(|t| Some(*t) != ty), self.chart().is_some()) {
            (self.draft["bar_set"], self.buf) = (json!(af_chart::bars::STARTS.get(t as usize).unwrap_or(&"0-1-0")), None);
            u.again();
        }
        if let Some((n, b)) = hit {
            let name = match self.items.get(n).map(|i| &i.k) { Some(K::Do(v)) => v.get(b).copied().unwrap_or(""), _ => "" };
            match (name, self.chart()) {
                ("Customize Chart/Trade DOM Columns", Some(k)) => { let v = crate::dlg::dom_rows(&a.charts[&k].set.dom_cols); a.open_dlg(crate::dlg::Dlg::Cols(k, v)) }
                ("Scale", Some(k)) => a.open_dlg(crate::dlg::Dlg::Scale(k)),
                ("Save as Default for New Charts", Some(_)) => if let Ok(c) = serde_json::from_value::<ChartSet>(self.draft.clone()) {
                    (a.set.new_days, a.set.new_type, a.set.new_bars, a.set.new_draw) = (c.days, c.bar_type, c.bar_set, c.draw);
                    a.save_settings();
                    a.say("New intraday charts begin with these days, bars and draw type");
                },
                _ => if b != usize::MAX { self.action(a, b); }
            }
            u.again();
        }
        let w = (bar.w - u.px(24)) / 4;
        let (ok, cancel) = (u.button_main(bar.left(w), "OK"), { bar.left(u.px(8)); u.button(bar.left(w), "Cancel") });
        bar.left(u.px(8));
        if u.button(bar.left(w), "Revert All") { self.draft = self.base.clone(); self.buf = None; u.again(); }
        bar.left(u.px(8));
        let (all, ok) = (u.button(bar.left(w), "Apply All"), ok || u.key(13));
        let bars = |v: &Value| (v["bar_type"].as_u64().unwrap_or(0) as usize, v["bar_set"].as_str().unwrap_or("").to_string());
        let (ty, set) = bars(&self.draft);
        if (all || ok) && self.chart().is_some() && bars(&self.base) != (ty, set.clone()) && af_chart::bars::Period::parse(ty, &set).is_none() {
            a.open_dlg(crate::dlg::Dlg::Message("Bar Period".into(), format!("The Setting \"{set}\" is not valid for this Bar Period Type. {}", af_chart::bars::parts(ty))));
            return true;
        }
        if all { self.apply(a); u.again(); }
        if ok { self.apply(a); return false; }
        !cancel
    }
}
fn tool_names() -> impl Iterator<Item = &'static str> {
    tools::TOOLS.iter().chain(&tools::MORE).map(|t| t.1).filter(|t| tools::config_of(t) == *t && *t != tools::ANCHORED)
}
pub fn style_items(tool: &str, n: usize, s: &dyn Fn(&str) -> String) -> Vec<Item> {
    let b = |n: &str, k: &str| it(n, s(k), K::Bool);
    let shows = |v: &[usize]| v.iter().map(|k| b(&format!("Show {}", tools::SHOW[*k]), &format!("show/{k}"))).collect::<Vec<_>>();
    let named = |v: &[(usize, &str)]| v.iter().map(|q| b(q.1, &format!("show/{}", q.0))).collect::<Vec<_>>();
    let reach = || it("Extend Multiplier (0 = To The Edge)", s("reach"), num(1.0, 0.0, 1000.0));
    let words = matches!(tool, "Text" | "Stationary Text");
    let line = matches!(tool, "Line" | "Ray" | "Extended Line" | "Arrow");
    let flat = matches!(tool, "Horizontal Line" | "Horizontal Ray" | "OHLC Ray" | "Horizontal Line Non-Extended");
    let up = matches!(tool, "Vertical Line" | "Date Marker");
    let ratio = matches!(tool, "Price Retracement" | "Price Expansion" | "Price Projection");
    let time = matches!(tool, "Time Expansion" | "Time Projection");
    let fan = matches!(tool, "Gann Fan" | "Fibonacci Fan");
    let mut v = match tool {
        "Text" | "Stationary Text" => vec![head("Text"), it("Text Color", s("text_color"), K::Color)],
        "Marker" => vec![head("Marker"), it("Marker Type", s("mark"), list(&tools::MARKS)), it("Color", s("color"), K::Color), it("Marker Size", s("size"), num(1.0, 1.0, 200.0)), b("Marker Size In Bars", "by_bar"), it("Line Width", s("width"), num(0.5, 0.5, 30.0))],
        "Swing Marker" => vec![head("Marker"), it("Color At Highs", s("color"), K::Color), it("Color At Lows", s("color2"), K::Color), it("Marker Size", s("size"), num(1.0, 1.0, 200.0)), b("Marker Size In Bars", "by_bar"), b("Show Price", "labels")],
        "Reward/Risk" => vec![head("Lines"), it("Text Color", s("color"), K::Color)],
        "Draw Volume Profile" => vec![head("Volume Profile"), it("Color", s("color"), K::Color), it("Point Of Control Color", s("color2"), K::Color), it("Opacity %", s("alpha"), num(5.0, 0.0, 100.0))],
        _ => vec![head("Line"), it("Color", s("color"), K::Color), it("Line Width", s("width"), num(0.5, 0.5, 30.0)), it("Line Style", s("line"), list(&LINES))],
    };
    match tool {
        "Line" => v.extend([b("Extend Left", "left"), b("Extend Right", "right"), reach()]),
        "Ray" => v.extend([b("Extend Back", "left"), reach()]),
        "Linear Regression" | "Raff Regression Channel" | "Parallel Lines" => v.extend([b("Extend Left", "left"), b("Extend Right", "right"), reach()]),
        "Parallel Rays" => v.extend([b("Extend Back", "left"), reach()]),
        "Extended Line" | "Pitchfork" | "Pitchfork - Schiff" | "Pitchfork - Modified Schiff" => v.push(reach()),
        "Vertical Line" => v.push(b("Draw Within Region", "within")),
        "Cycle" => v.push(it("Number Of Cycles (0 = To The Edge)", s("cycles"), num(1.0, 0.0, 400.0))),
        "Rectangle" | "Extending Rectangle" => v.extend([b("Midline", "mid"), b("Draw Vertical Outline", "sides")]),
        "Arrow" => v.extend([b("Fixed Size Arrow Head", "head_fixed"), it("Arrow Head Size (Not Fixed: % Of The Length)", s("head"), num(1.0, 1.0, 100.0))]),
        _ if time => v.extend([it("Verticals", s("verticals"), list(&["Extended", "Standard", "Compressed"])), b("Based On Time", "by_time")]),
        _ if ratio => v.extend([b("Extend Left", "left"), b("Extend Right", "right"), b("Draw From End Point", "from_end"), b("Round To Tick Size", "round")]),
        _ => {}
    }
    if line { v.extend([b("Square At The First Point", "begin"), b("Square At The Last Point", "end")]); }
    if tools::fills(tool) { v.extend([head("Fill"), b("Fill", "fill")]); if tool != "Reward/Risk" { v.push(it("Fill Color", s("color2"), K::Color)); } v.push(it("Fill Opacity %", s("alpha"), num(5.0, 0.0, 100.0))); }
    if tool == "Reward/Risk" {
        for (k, name) in ["Stop To Entry Line", "Entry To Target Line", "Entry Marker", "Stop Marker", "Target Marker"].iter().enumerate() {
            let f = |f: &str| s(&format!("looks/{k}/{f}"));
            v.extend([head(name), it("Color", f("color"), K::Color), it("Width", f("width"), num(0.5, 0.5, 30.0))]);
            if k < 2 { v.push(it("Line Style", f("line"), list(&LINES))); } else { v.extend([it("Marker Type", f("line"), list(&tools::MARKS)), it("Marker Size", f("size"), num(1.0, 1.0, 100.0))]); }
            v.push(it("Hide", f("hide"), K::Bool));
        }
    }
    let labels = line || flat || up || ratio || time || fan || tool == "Reward/Risk";
    if labels {
        v.extend([head("Labels"), b("Show Labels", "labels")]);
        match tool {
            _ if line => v.extend(shows(&(0..tools::SHOW.len()).collect::<Vec<_>>())),
            _ if flat => v.extend(named(&[(0, "Show Price")])),
            _ if up => v.extend(named(&[(8, "Show Date"), (9, "Show Time")])),
            _ if ratio => v.extend(named(&[(2, "Show Percent"), (0, "Show Price"), (1, "Show Ticks")])),
            _ if time => v.extend((0..4).map(|k| it(["Top Label 1", "Top Label 2", "Bottom Label 1", "Bottom Label 2"][k], s(&format!("tags/{k}")), list(&tools::TAGS)))),
            "Reward/Risk" => v.extend(named(&[(0, "Show Price"), (1, "Show Ticks"), (6, "Show Currency Value")])),
            _ => {}
        }
        if ratio || fan { v.push(b("Labels At End Of Line", "label_end")); }
        if up { v.push(b("Vertical Text", "upright")); }
    }
    if tool == "Chart Calculator" { v.push(head("Labels")); v.extend(shows(&(0..tools::SHOW.len()).collect::<Vec<_>>())); }
    if labels || words || tool == "Chart Calculator" {
        if !words && !ratio && !fan { v.push(b("Labels On Separate Lines", "multi")); }
        v.extend([it("Font Size", s("size"), num(1.0, 6.0, 96.0)), it("Font", s("face"), list(&tools::FACES)), b("Bold", "bold"), b("Italic", "italic"), b("Underline", "underline")]);
        if tool != "Chart Calculator" { v.extend([b("Background", "ground"), it("Background Color", s("ground_color"), K::Color)]); }
        if flat { v.push(it("Alignment", s("al"), list(&["Left", "Center", "Right"]))); } else if line || up || words || tool == "Reward/Risk" { v.push(it("Alignment", s("al"), list(&["Right Of The Point", "Centered", "Left Of The Point"]))); }
        if up { v.push(it("Vertical Alignment", s("val"), list(&["Top", "Middle", "Bottom"]))); } else if line || flat || words || tool == "Reward/Risk" { v.push(it("Vertical Alignment", s("val"), list(&["Above", "Middle", "Below"]))); }
    }
    let what = match tool { "Linear Regression" => "Lines in Standard Deviations, separated by ;", "Parallel Lines" | "Parallel Rays" => "More Lines in % of the Distance, separated by ;", _ if ratio || time || fan || tool.starts_with("Pitchfork") => "Levels in %, separated by ;", _ => "" };
    if !what.is_empty() {
        v.extend([head("Levels"), it(what, s("levels"), K::Text), b("All Levels Use The Same Color And Style", "one_look")]);
        for k in 0..n {
            let f = |f: &str| s(&format!("looks/{k}/{f}"));
            v.extend([it(&format!("Level {} Color", k + 1), f("color"), K::Color), it(&format!("Level {} Width", k + 1), f("width"), num(0.5, 0.5, 30.0)), it(&format!("Level {} Line Style", k + 1), f("line"), list(&LINES)), it(&format!("Level {} Hide", k + 1), f("hide"), K::Bool)]);
        }
    }
    v.extend([head("Drawing"), b("Draw Underneath Main Graph", "under"), b("Allow Copy To Other Charts", "copy")]);
    v
}

pub fn all_settings(a: &App) -> Vec<(String, String, Target, String)> {
    let mut v = vec![];
    for t in [Target::General, Target::Gfx, Target::Trade].into_iter().chain(a.active().map(Target::Chart)) {
        let mut g = Grid::new(a, t.clone(), 0);
        for (p, name) in g.pages().into_iter().enumerate() {
            g.page = p;
            let window = match t { Target::General => "General Settings", Target::Gfx => "Graphics Settings", Target::Trade => "General Trade Settings", _ => "Chart Settings" };
            for i in g.rows(a) {
                if i.key.is_empty() || i.name.is_empty() { continue; }
                let x = g.draft.pointer(&i.key);
                let value = match (&i.k, x) {
                    (K::Bool, Some(x)) => if x.as_bool().unwrap_or(false) { "Yes" } else { "No" }.into(),
                    (K::List(c), Some(x)) => x.as_u64().and_then(|n| c.get(n as usize)).cloned().unwrap_or_default(),
                    (K::Num(..), Some(x)) => x.to_string().trim_end_matches(".0").to_string(),
                    (K::Text | K::Pick(_), Some(x)) => x.as_str().unwrap_or("").into(),
                    _ => String::new(),
                };
                v.push((i.name, format!("{window} > {name}"), t.clone(), value));
            }
        }
    }
    v
}
impl App {
    pub fn open_setting(&mut self, t: Target, name: &str) {
        let mut g = Grid::new(self, t, 0);
        g.find = name.into();
        self.open_dlg(crate::dlg::Dlg::Grid(Box::new(g)));
    }
    pub fn open_helper(&mut self) {
        for (w, (d, _)) in &mut self.dlgs {
            if let crate::dlg::Dlg::Grid(g) = d { if g.target == Target::Service { (g.page, g.buf) = (crate::nic::PAGE, None); g.find.clear(); af_ui::sys::redraw(*w); return af_ui::sys::front(*w); } }
        }
        self.open_grid(Target::Service, crate::nic::PAGE);
    }
    pub fn open_grid(&mut self, t: Target, page: usize) {
        let g = Grid::new(self, t, page);
        self.open_dlg(crate::dlg::Dlg::Grid(Box::new(g)));
    }
    pub fn take_settings(&mut self, n: Settings) {
        let old = std::mem::replace(&mut self.set, n);
        self.save_settings();
        if (old.glass_ui, old.glass_charts) != (self.set.glass_ui, self.set.glass_charts) { self.haze = Default::default(); af_ui::glass::drop(!self.set.glass_charts, !self.set.glass_ui); self.redraw_dlg(|_| true); }
        if old.look != self.set.look { self.solo = false; self.leave_stage(); self.use_menu(); }
        if old.data_dir != self.set.data_dir { self.data.credit.clear(); self.data.job(crate::data::Job::Dir(self.set.data_dir.clone().into())); crate::account::folder(std::path::Path::new(&self.set.data_dir)); }
        af_chart::time::weeks_from_sunday(!self.set.week_monday);
        if old.data_dir != self.set.data_dir || old.week_monday != self.set.week_monday || old.zone != self.set.zone { for k in self.charts.keys().copied().collect::<Vec<_>>() { self.load(k); } }
        let v: Vec<(u32, String)> = self.charts.values().filter(|c| { let h = multi::home(&c.set.symbol); old.symbol(&h) != self.set.symbol(&h) }).map(|c| (c.key, c.set.symbol.clone())).collect();
        for (k, s) in v {
            let c = self.charts.get_mut(&k).unwrap();
            let clear = std::mem::take(&mut c.set.clear_trade_sym);
            self.set_symbol(k, &s, "", 0.0);
            if let Some(c) = self.charts.get_mut(&k) { c.set.clear_trade_sym = clear; }
        }
        self.layout();
        self.title();
        self.redraw_all();
    }
    pub fn take_chart_set(&mut self, k: u32, n: ChartSet) {
        let c = self.charts.get_mut(&k).unwrap();
        let zone = self.set.zone;
        let old = std::mem::replace(&mut c.set, n);
        if old.bars() != c.set.bars() && old.draw == c.set.draw { c.set.draw = af_chart::bars::fit_draw(c.set.bars(), c.set.draw); }
        if old.draw != c.set.draw { self.set.used_draw(c.set.draw); }
        if old.days == c.set.days { c.set.fit_days(old.period()); }
        let key =|s: &ChartSet| (s.kind, s.period(), s.opts(zone), s.use_days, (s.days, s.from, s.to), (s.tick, s.price_mult, s.hist_mult, s.vol_mult), (s.no_update, s.cont, s.sundays, s.weekend_days, s.empty_range), s.exclude.clone(), s.trade_symbol.clone());
        if c.set.auto_tick && !old.auto_tick && c.set.symbol == old.symbol { if let Some(t) = self.data.own_tick(&multi::home(&old.symbol), &self.set) { c.set.tick = t; } }
        let (symbol, tick) = (old.symbol.clone(), c.set.tick);
        let auto = c.set.auto_tick;
        let retick = tick != old.tick && c.set.symbol == old.symbol;
        if retick && c.set.tick_value == old.tick_value && old.tick > 0.0 { c.set.tick_value *= tick / old.tick; }
        let value = c.set.tick_value;
        let (sym, reload) = (std::mem::replace(&mut c.set.symbol, old.symbol.clone()), key(&old) != key(&c.set));
        c.watch = Default::default();
        if self.set.reset_period && old.period() != c.set.period() { c.look.plain(&self.set); }
        let (heat, flow) = (c.set.heat && !old.heat || c.set.heat_hours != old.heat_hours, (c.set.flow != old.flow).then_some(c.set.flow));
        if sym.trim() != old.symbol && !sym.trim().is_empty() {
            let clear = c.set.clear_trade_sym;
            c.set.clear_trade_sym &= c.set.trade_symbol == old.trade_symbol;
            self.set_symbol(k, &sym.trim().to_uppercase(), "", 0.0);
            if let Some(c) = self.charts.get_mut(&k) { c.set.clear_trade_sym = clear; }
        } else if reload { self.load(k); } else { self.calc(k, true); }
        if retick { for q in self.charts.values().filter(|q| q.key != k && q.set.symbol == symbol && q.set.tick != tick).map(|q| q.key).collect::<Vec<_>>() { let o = &mut self.charts.get_mut(&q).unwrap().set; (o.tick, o.auto_tick, o.tick_value) = (tick, auto, value); self.load(q); } }
        if heat { self.load_heat(&old.symbol); }
        if let Some(on) = flow { self.show_flow(k, on); }
        self.layout();
        self.redraw_all();
    }
    pub fn link_settings(&mut self, k: u32) {
        let s = self.charts[&k].set.clone();
        if s.link == 0 { return self.say("Choose a Link Number first"); }
        if !self.leads(k) { return self.say("Another chart with this link number is the master: change it there"); }
        let v: Vec<u32> = self.charts.values().filter(|c| c.key != k && c.set.link == s.link).map(|c| c.key).collect();
        for q in &v {
            let o = &mut self.charts.get_mut(q).unwrap().set;
            if s.link_what[1] { (o.kind, o.bar_type, o.bar_set, o.hist, o.hist_days) = (s.kind, s.bar_type, s.bar_set.clone(), s.hist, s.hist_days); }
            if s.link_what[3] { (o.start, o.end, o.evening, o.eve_start, o.eve_end, o.zone, o.weekend) = (s.start, s.end, s.evening, s.eve_start, s.eve_end, s.zone, s.weekend); }
            if s.link_what[5] { (o.use_days, o.days, o.from, o.to) = (s.use_days, s.days, s.from, s.to); }
            if s.link_what[9] { o.trade_symbol = s.trade_symbol.clone(); }
            if s.link_what[0] && o.symbol != s.symbol { (o.symbol, o.desc, o.tick, o.format, o.tick_value) = (s.symbol.clone(), s.desc.clone(), s.tick, s.format, s.tick_value); }
            self.load(*q);
        }
        self.link_view(k);
        self.say(format!("Applied to {} linked charts", v.len()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_dates_read_back() {
        assert_eq!((parse_hms("09:30:15"), hms(34_215.0), parse_hms("9:30"), parse_hms("24:00"), parse_hms("x")), (Some(34_215.0), "09:30:15".into(), Some(34_200.0), None, None));
        let d = parse_ymd("2026-12-22").unwrap();
        assert_eq!((ymd(d).as_str(), parse_ymd("2026/12/22"), parse_ymd(""), parse_ymd("2026-13-01"), ymd(0.0)), ("2026-12-22", Some(d), Some(0.0), None, String::new()));
    }
    #[test]
    fn another_server_brings_its_own_targets() {
        let mut v = to(&Service::default());
        let mut pick = |s: &str, g: Option<&str>| { v["rithmic_system"] = json!(s); if let Some(g) = g { v["rithmic_gateway"] = json!(g); } fit_gateway(&mut v); v["rithmic_gateway"].as_str().unwrap().to_string() };
        let mut now = String::new();
        for (s, g) in af_rithmic::rapi_systems() {
            let next = pick(s, None);
            assert_eq!(next, if g.contains(&now.as_str()) { now } else { g[0].to_string() }, "a target both have stays");
            now = pick(s, g.last().copied());
            assert_eq!(Some(&now.as_str()), g.last());
        }
    }
    #[test]
    fn every_row_of_a_drawing_tool_has_its_field() {
        for t in tools::TOOLS.iter().chain(&tools::MORE).map(|t| t.1) {
            let mut v = json!({"style": to(&tools::default_style(t))});
            let n = tools::fit(t, &mut v["style"]);
            let rows = style_items(t, n, &|k| format!("/style/{k}"));
            for i in rows.iter().filter(|i| !i.key.is_empty()) { assert!(v.pointer(&i.key).is_some(), "{t}: {}", i.key); }
        }
        let mut v = to(&tools::default_style("Fibonacci Fan"));
        assert_eq!((tools::fit("Fibonacci Fan", &mut v), v["looks"].as_array().unwrap().len()), (3, 3), "38.2, 50 and 61.8");
    }
    #[test]
    fn only_edited_settings_are_taken_over() {
        let base = json!({"a": 1, "b": {"c": 2, "d": 3}, "e": [1, 2], "gone": 1});
        let new = json!({"a": 1, "b": {"c": 9, "d": 3}, "e": [1, 5], "made": 7});
        let mut cur = json!({"a": 8, "b": {"c": 2, "d": 4}, "e": [6, 2], "gone": 1});
        merge(&base, &new, &mut cur);
        assert_eq!(cur, json!({"a": 8, "b": {"c": 9, "d": 4}, "e": [6, 5], "made": 7}));
    }
    #[test]
    fn numbers_keep_the_type_of_their_field() {
        let mut v = to(&ChartSet::default());
        put(v.pointer_mut("/draw").unwrap(), 5.0);
        put(v.pointer_mut("/days").unwrap(), 5.0);
        put(v.pointer_mut("/grid_v").unwrap(), 0.0);
        let s: ChartSet = serde_json::from_value(v).unwrap();
        assert_eq!((s.draw, s.days, s.grid_v), (5, 5.0, false));
    }
    #[test]
    fn every_row_belongs_to_a_setting() {
        let (set, chart) = (to(&Settings::default()), to(&ChartSet::default()));
        let mut g = Grid { target: Target::General, base: set.clone(), draft: set, page: 0, sel: None, buf: None, items: vec![], find: String::new() };
        for i in (0..2).flat_map(gfx_items).chain(symbol_items(0)) { assert!(i.key.is_empty() || g.draft.pointer(&i.key).is_some(), "{}", i.key); }
        g.draft = chart;
        for i in (0..2).flat_map(gfx_items).chain(alert_rows()) { assert!(i.key.is_empty() || g.draft.pointer(&i.key).is_some(), "{}", i.key); }
    }
    #[test]
    fn every_setting_stands_on_one_page() {
        let (set, chart) = (to(&Settings::default()), to(&ChartSet::default()));
        for (w, draft, make) in [("chart", &chart, (&|| chart_items(&chart, "x".into(), "y".into())) as &dyn Fn() -> Vec<Item>), ("general", &set, &general_items), ("trade", &set, &trade_items)] {
            let name = |i: &Item| match &i.k { K::Do(v) => v.concat(), K::Info(s) if i.name.is_empty() => s.clone(), _ => if i.key.is_empty() { i.name.clone() } else { i.key.clone() } };
            let mut on: Vec<String> = (0..names(w).len()).flat_map(|p| place(w, p, make(), draft)).filter(|i| !matches!(i.k, K::Head) && !i.key.starts_with("/alert/")).map(|i| name(&i)).collect();
            for i in make() { let n = name(&i); let at = on.iter().position(|x| *x == n); assert!(at.is_some(), "{w}: {n} stands on no page"); on.swap_remove(at.unwrap()); assert!(i.key.is_empty() || draft.pointer(&i.key).is_some(), "{n}"); }
            for l in table(w).filter(|l| l.starts_with('/')) { let k = l.split(['|', '*']).next().unwrap(); assert!(make().iter().any(|i| i.key.starts_with(k)), "{w}: there is no {l}"); }
        }
        assert_eq!((names("chart")[TRADING].as_str(), names("chart")[LINKING].as_str(), names("chart")[DEPTH].as_str(), names("general")[SHEETS].as_str()), ("Trading", "Linking", "Market Depth", "Spreadsheets"));
    }
}
