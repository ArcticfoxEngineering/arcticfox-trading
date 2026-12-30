use crate::dlg::{foot, strip};
use crate::grid::{head, it, rows, Buf, Item, K};
use crate::model::Gfx;
use crate::App;
use af_ui::gfx::lerp;
use af_ui::{rect, set_theme, sys, Align, Canvas, Font, Rect, Rgb, Theme, Ui, THEME};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const PARTS: [&str; 15] = ["Background", "Panels", "Buttons", "Under The Mouse", "Lines And Borders", "Input Fields", "Selection", "Text", "Dim Text", "Faint Text", "Accent", "Second Accent", "Rising", "Falling", "Warning"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    pub ui: [Rgb; 15],
    pub gfx: Gfx,
}
impl Template {
    pub fn theme(&self) -> Theme {
        Theme::new(self.ui)
    }
}

pub const CANDLES: (Rgb, Rgb) = (0x39ff14, 0xbf5fff);
fn chart(t: &Theme, [bid, ask, buy, sell]: [Rgb; 4]) -> Gfx {
    let (up, down) = CANDLES;
    Gfx { background: t.bg, grid: lerp(t.bg, t.dim, if t.light() { 0.16 } else { 0.13 }), text: lerp(t.dim, t.text, 0.45), up, down, up_fill: up, down_fill: down, line: t.accent, bid, ask, buy, sell, border: t.line, glow: !t.light(), font_size: 11.0, rev: 2, veil: Default::default(), pens: Default::default(), fonts: Default::default(), line_width: 1.6, shape: Default::default() }
}
pub fn built_in() -> &'static [Template] {
    static ALL: std::sync::OnceLock<Vec<Template>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| include_str!("templates.txt").lines().filter(|l| !l.starts_with('#')).map(|l| {
        let p: Vec<&str> = l.split('|').collect();
        let hex = |s: &str| s.split(' ').map(|c| u32::from_str_radix(c, 16).unwrap()).collect::<Vec<Rgb>>();
        let ui: [Rgb; 15] = hex(p[1]).try_into().unwrap();
        let t = Theme::new(ui);
        Template { name: p[0].into(), ui, gfx: chart(&t, hex(p[2]).try_into().unwrap()) }
    }).collect())
}

impl App {
    pub fn templates(&self) -> Vec<Template> {
        built_in().iter().chain(&self.set.templates).cloned().collect()
    }
    pub fn use_template(&mut self, t: &Template) {
        let other = std::mem::replace(&mut self.set.template, t.name.clone()) != t.name;
        let old = std::mem::replace(&mut self.set.gfx, t.gfx.clone());
        self.set.gfx.keep(old, other);
        self.save_settings();
        dress(t);
        self.redraw_all();
    }
}
fn dress(t: &Template) {
    set_theme(t.theme());
    sys::redress();
}
pub fn start(s: &mut crate::model::Settings) {
    let all: Vec<Template> = built_in().iter().chain(&s.templates).cloned().collect();
    let t = all.iter().find(|t| t.name == s.template).unwrap_or(&all[0]);
    if s.template != t.name { (s.template, s.gfx) = (t.name.clone(), t.gfx.clone()); }
    set_theme(t.theme());
}

fn sample(c: &mut Canvas, r: Rect, t: &Template, on: bool, hot: bool, s: f32) {
    let (u, g) = (t.theme(), &t.gfx);
    let px = |v: f32| (v * s).round() as i32;
    let now = THEME;
    c.round(r, px(7.0), Some(if on { now.accent } else if hot { now.dim } else { now.line }), None);
    let a = r.inset(px(if on { 2.0 } else { 1.0 }));
    c.round(a, px(6.0), Some(u.panel), None);
    let old = c.clip(a);
    let mut q = a;
    let mut top = q.top(px(24.0));
    top.left(px(9.0));
    for col in [u.accent2, u.accent] { let b = top.right(px(17.0)); c.round(rect(b.x, b.y + px(8.0), px(11.0), px(9.0)), px(3.0), Some(col), None); }
    c.text_in(top, &t.name, Font { face: "Segoe UI Semibold", px: px(12.0), weight: 600 }, u.text, Align::Left);
    let foot = q.bottom(px(9.0));
    c.fill(foot, u.panel);
    c.fill(q, g.background);
    for k in 1..4 { c.hline(q.x, q.r(), q.y + q.h * k / 4, g.grid); c.vline(q.x + q.w * k / 4, q.y, q.b(), g.grid); }
    const BARS: [(i32, i32, i32, i32); 15] = [(30, 38, 24, 35), (35, 47, 33, 45), (45, 49, 36, 39), (39, 55, 37, 52), (52, 66, 50, 63), (63, 67, 55, 58), (58, 61, 44, 47), (47, 53, 40, 51), (51, 70, 49, 68), (68, 82, 65, 79), (79, 84, 70, 73), (73, 77, 62, 65), (65, 73, 60, 71), (71, 88, 69, 85), (85, 90, 77, 80)];
    let w = q.w as f32 / (BARS.len() as f32 + 1.0);
    let y = |v: f32| q.b() as f32 - v / 100.0 * q.h as f32;
    let mut avg: Vec<(f32, f32)> = vec![];
    let mut m = 30.0;
    for (k, (o, h, l, z)) in BARS.iter().enumerate() {
        let x = q.x as f32 + w * (k as f32 + 1.0);
        let col = if z >= o { g.up } else { g.down };
        c.fill(rect((x - s * 0.5) as i32, y(*h as f32) as i32, (s as i32).max(1), (y(*l as f32) - y(*h as f32)) as i32), col);
        c.fill(rect((x - w * 0.33) as i32, y(*o.max(z) as f32) as i32, (w * 0.66) as i32, ((y(*o.min(z) as f32) - y(*o.max(z) as f32)) as i32).max(1)), col);
        c.fill_a(rect((x - w * 0.33) as i32, q.b() - q.h * (z - o).abs() / 90 - px(2.0), (w * 0.66) as i32, q.h), col, 0.35);
        m += (*z as f32 - m) * 0.3;
        avg.push((x, y(m - 6.0)));
    }
    for p in avg.windows(2) { c.line(p[0].0, p[0].1, p[1].0, p[1].1, 1.5 * s, u.accent2, 0.95); }
    c.set_clip(old);
}

#[derive(Default)]
pub struct LookUi {
    edit: Option<(usize, Value)>,
    buf: Buf,
    name: String,
}
impl LookUi {
    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = u.c.bounds().inset(u.px(12));
        let bar = r.bottom(u.px(32));
        r.bottom(u.px(10));
        if self.edit.is_some() { return self.colors(u, a, r, bar); }
        let all = a.templates();
        let gap = u.px(10);
        let cols = (r.w / u.px(230)).max(1);
        let (w, h) = ((r.w - gap * cols) / cols, u.px(138));
        let id = u.id("cards");
        let y0 = u.scroll(id, r, (all.len() as i32 + cols - 1) / cols * (h + gap));
        let old = u.c.clip(r);
        for (k, t) in all.iter().enumerate() {
            let k = k as i32;
            let q = rect(r.x + k % cols * (w + gap), r.y + k / cols * (h + gap) - y0, w, h);
            if q.b() < r.y || q.y > r.b() { continue; }
            let hot = u.over(q);
            let s = u.s;
            sample(u.c, q, t, t.name == a.set.template, hot, s);
            if u.clicked(q) { a.use_template(t); u.again(); }
        }
        u.c.set_clip(old);
        let at = all.iter().position(|t| t.name == a.set.template).unwrap_or(0);
        let own = at.checked_sub(built_in().len());
        let mut b = bar;
        let hit = strip(u, b.left(b.w / 2 + u.px(40)), &[("Edit Colors", true), ("Save Chart Colors", own.is_some()), ("Delete", own.is_some())]);
        match hit {
            Some(0) => {
                let n = own.unwrap_or_else(|| {
                    let mut t = all[at].clone();
                    t.name = (1..).map(|n| if n == 1 { format!("My {}", all[at].name) } else { format!("My {} {n}", all[at].name) }).find(|n| all.iter().all(|t| t.name != *n)).unwrap();
                    a.set.templates.push(t.clone());
                    a.use_template(&t);
                    a.set.templates.len() - 1
                });
                self.name = a.set.templates[n].name.clone();
                self.edit = Some((n, serde_json::to_value(&a.set.templates[n]).unwrap_or_default()));
                u.again();
            }
            Some(1) => { let g = a.set.gfx.clone(); a.set.templates[own.unwrap()].gfx = g; a.save_settings(); a.say("The colours of the charts are part of the template now"); }
            Some(_) => { a.doomed = a.set.templates[own.unwrap()].name.clone(); sys::ask(a.main, 8, "Arcticfox Trading", &format!("Delete the template {}?", a.doomed)); }
            None => {}
        }
        !(u.button_main(b.right(u.px(110)), "Close") || u.key(13))
    }
    fn colors(&mut self, u: &mut Ui, a: &mut App, mut r: Rect, bar: Rect) -> bool {
        let Some((n, v)) = &mut self.edit else { return true };
        if *n >= a.set.templates.len() { self.edit = None; return true; }
        let mut q = r.top(u.px(28));
        r.top(u.px(8));
        u.dim(q.left(u.px(60)), "Name");
        let id = u.id("name");
        u.edit(id, q.left(u.px(260)), &mut self.name);
        let mut side = r.right(u.px(270));
        side.left(u.px(12));
        let g = |n: &str, k: &str| it(n, format!("/gfx/{k}"), K::Color);
        let list: Vec<Item> = std::iter::once(head("Program")).chain(PARTS.iter().enumerate().map(|(k, p)| it(p, format!("/ui/{k}"), K::Color))).chain([
            head("Charts"), g("Chart Background", "background"), g("Chart Grid", "grid"), g("Chart Text", "text"), g("Scale Border", "border"), g("Rising Bar Outline", "up"), g("Rising Bar Fill", "up_fill"), g("Falling Bar Outline", "down"), g("Falling Bar Fill", "down_fill"),
            g("Line Charts", "line"), g("Bid", "bid"), g("Ask", "ask"), g("Buy Orders", "buy"), g("Sell Orders", "sell"), it("Glow On Lines", "/gfx/glow", K::Bool),
        ]).collect();
        let changed = rows(u, r, &list, v, &mut self.buf, 0.55).is_some();
        let t: Option<Template> = serde_json::from_value(v.clone()).ok();
        if let Some(t) = &t { let s = u.s; let h = u.px(170); sample(u.c, side.top(h), t, true, false, s); }
        let n = *n;
        if let (true, Some(t)) = (changed, t) { a.set.templates[n] = t.clone(); a.use_template(&t); u.again(); }
        if foot(u, bar, &["Done"]).is_some() || u.key(13) {
            let name = self.name.trim().to_string();
            let free = !name.is_empty() && a.templates().iter().enumerate().all(|(k, t)| t.name != name || k == built_in().len() + n);
            if free { a.set.templates[n].name = name.clone(); a.set.template = name; } else { a.say("This name is taken or empty: the template keeps its old one"); }
            a.save_settings();
            self.edit = None;
            u.again();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_ui::luma;

    fn contrast(a: Rgb, b: Rgb) -> f32 {
        let lum = |c: Rgb| [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|(s, w)| { let v = (c >> s & 255) as f32 / 255.0; w * if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum::<f32>();
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }
    #[test]
    fn every_template_can_be_read() {
        let all = built_in();
        assert!(all.len() >= 12);
        for (k, t) in all.iter().enumerate() {
            assert!(all[..k].iter().all(|o| o.name != t.name && o.ui != t.ui));
            let u = t.theme();
            for (what, a, b, least) in [
                ("text", u.text, u.bg, 7.0), ("text on panel", u.text, u.panel, 7.0), ("text on button", u.text, u.raised, 7.0), ("text on selection", u.text, u.sel, 4.5), ("text under the mouse", u.text, u.hover, 4.5), ("dim", u.dim, u.panel, 4.5), ("dim on button", u.dim, u.raised, 4.0),
                ("faint", u.faint, u.panel, 1.9), ("accent", u.accent, u.panel, 4.0), ("button text", u.bg, u.accent, 4.0), ("second accent", u.accent2, u.bg, 3.0), ("rising", u.up, u.bg, 3.0), ("falling", u.down, u.bg, 3.0), ("falling bars", t.gfx.down, t.gfx.background, 3.0), ("fill of falling bars", t.gfx.down_fill, t.gfx.background, 3.0), ("warning", u.warn, u.panel, 3.0), ("chart text", t.gfx.text, t.gfx.background, 4.5), ("bid", t.gfx.bid, u.bg, 3.0), ("ask", t.gfx.ask, u.bg, 3.0),
            ] { assert!(contrast(a, b) >= least, "{}: {what} {:.2} ({a:06x} on {b:06x})", t.name, contrast(a, b)); }
            assert!((1.05..1.8).contains(&contrast(t.gfx.grid, t.gfx.background)), "{}: grid {}", t.name, contrast(t.gfx.grid, t.gfx.background));
        }
        assert!(all.iter().any(|t| luma(t.ui[0]) > 0.8) && *THEME == all[0].theme());
    }
    #[test]
    fn a_template_keeps_its_colours_in_the_settings() {
        let mut s = crate::model::Settings { template: "My Colours".into(), ..Default::default() };
        let t = Template { name: "My Colours".into(), ..built_in()[2].clone() };
        s.templates.push(t.clone());
        let s: crate::model::Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(s.templates, [t]);
        let mut old: crate::model::Settings = serde_json::from_str("{\"gfx\":{\"background\":1}}").unwrap();
        start(&mut old);
        assert_eq!((old.template.as_str(), &old.gfx), ("Neon Violet", &built_in()[0].gfx));
        old.template = "Gone".into();
        start(&mut old);
        assert_eq!(old.template, "Neon Violet");
    }
}
