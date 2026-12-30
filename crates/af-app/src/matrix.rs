use crate::chart::{Chart, Def, GROUPS};
use crate::focus::{short, Cell};
use crate::funcs::{self, columns};
use crate::model::show;
use crate::{sys, App, THEME};
use af_ui::gfx::lerp;
use af_ui::sys::Mods;
use af_ui::{rect, Align, Canvas, Font, Rect, Rgb, Ui};
use serde_json::Value;

const HEAD: i32 = 46;
const FOOT: i32 = 34;
const NAMES: i32 = 152;
const LIST: i32 = 280;
const TABLE: i32 = 190;
const LEAST: (i32, i32) = (200, 150);
pub const TINTS: [Rgb; 6] = [0xff9a3c, 0xffd84d, 0x6fc3ff, 0xff7e9d, 0x8de07a, 0xb99aff];
const OWN: u32 = (1 << 30) + (1 << 28);
pub const PAGE: u32 = OWN + 10;
const COL: u32 = OWN + 1000;
const ROW: u32 = OWN + 2000;
const QTY: u32 = OWN + 3000;
const ALIKE: u32 = OWN + 4000;
const SAME: u32 = OWN + 5000;

pub fn view(c: &Chart) -> String {
    let period = c.set.period().name();
    let kind = if c.set.flow { return "Heatmap".into() } else if c.is_tpo() { "TPO" } else if c.set.trade_dom { return "Depth".into() } else if c.study(crate::foot::NB).is_some() { "Footprint" } else { "Chart" };
    format!("{period} {kind}")
}
#[derive(Default, Debug, PartialEq)]
struct Table { cols: Vec<String>, rows: Vec<String>, cells: Vec<Vec<Option<u32>>> }
impl Table {
    fn new(v: &[(u32, String, String)]) -> Table {
        let mut t = Table::default();
        for (_, sym, _) in v { if !t.rows.contains(sym) { t.rows.push(sym.clone()); } }
        t.cells = vec![vec![]; t.rows.len()];
        for (k, sym, view) in v {
            let r = t.rows.iter().position(|x| x == sym).unwrap();
            let free = (0..t.cols.len()).find(|c| t.cols[*c] == *view && t.cells[r].get(*c).is_none_or(|x| x.is_none()));
            let c = free.unwrap_or_else(|| { t.cols.push(view.clone()); t.cols.len() - 1 });
            for row in &mut t.cells { row.resize(t.cols.len(), None); }
            t.cells[r][c] = Some(*k);
        }
        t
    }
    fn at(&self, k: u32) -> Option<(usize, usize)> { self.cells.iter().enumerate().find_map(|(r, v)| v.iter().position(|x| *x == Some(k)).map(|c| (r, c))) }
}
pub fn spread(weight: &[f32], on: usize, room: i32, least: i32) -> Vec<(usize, i32, i32)> {
    let n = weight.len();
    if n == 0 { return vec![]; }
    let most = ((room / least.max(1)).max(1) as usize).min(n);
    let from = (on / most * most).min(n - most);
    let sum: f32 = weight[from..from + most].iter().sum();
    let mut acc = 0.0;
    (from..from + most).map(|i| { let a = (acc / sum * room as f32) as i32; acc += weight[i]; (i, a, (acc / sum * room as f32) as i32 - a) }).collect()
}
fn carry(old: &Value, new: &Value, to: &mut Value) {
    if old == new { return; }
    match (old, new, to) {
        (Value::Object(a), Value::Object(b), Value::Object(t)) => for (k, v) in b { if matches!(k.as_str(), "id" | "region" | "based_on" | "marks") { continue; } match (a.get(k), t.get_mut(k)) { (Some(o), Some(t)) => carry(o, v, t), _ => { t.insert(k.clone(), v.clone()); } } },
        (Value::Array(a), Value::Array(b), Value::Array(t)) if a.len() == b.len() && a.len() == t.len() => for ((o, n), t) in a.iter().zip(b).zip(t) { carry(o, n, t); },
        (_, n, t) => *t = n.clone(),
    }
}
pub fn said(d: &Def, i: usize, v: f64) -> String {
    match d.inputs.get(i) {
        Some(q) if !q.choices.is_empty() => q.choices.get(v as usize).cloned().unwrap_or_default(),
        Some(q) if matches!(q.kind, crate::chart::Kind::Bool) => if v != 0.0 { "Yes" } else { "No" }.into(),
        _ => crate::term::big(v),
    }
}

impl App {
    pub fn on_matrix(&self) -> bool { self.set.look == 5 }
    fn table(&self) -> Table {
        let v: Vec<(u32, String, String)> = self.tiles().iter().filter_map(|t| self.charts.get(&t.0)).map(|c| (c.key, c.set.symbol.clone(), view(c))).collect();
        Table::new(&v)
    }
    pub fn matrix_margins(&self) -> [i32; 4] {
        let ((w, h), s) = (self.room(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        let page = self.watch.page;
        let left = px(NAMES) + if page == 2 { px(LIST).min(w / 5) } else { 0 };
        let right = if self.stage.study != 0 { px(500).min(w * 2 / 5) } else { 0 };
        [left, px(HEAD), right, px(FOOT) + if page == 1 { h * 3 / 5 } else if self.stage.study != 0 { px(TABLE).min(h / 4) } else { 0 }]
    }
    pub fn matrix_docks(&self) -> [Rect; 2] {
        let ((w, h), [_, t, r, _], s) = (self.room(), self.matrix_margins(), sys::scale(self.main));
        let foot = (FOOT as f32 * s) as i32;
        [rect(w - r, t, r.max(10), (h - t - foot).max(10)), rect(0, t, w, (h - t - foot).max(10))]
    }
    fn matrix_lines(&self, t: &Table) -> [Vec<(usize, i32, i32)>; 2] {
        let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        let (row, col) = self.active().and_then(|k| t.at(k)).unwrap_or((0, 0));
        let wc: Vec<f32> = t.cols.iter().map(|c| if c.ends_with("TPO") || c == "Heatmap" || c == "Depth" { 0.75 } else if c.ends_with("Footprint") { 1.2 } else { 1.4 }).collect();
        let wr: Vec<f32> = (0..t.rows.len()).map(|r| if r == row && !self.solo { 2.4 } else { 1.0 }).collect();
        [spread(&wc, col, w, px(LEAST.0)), spread(&wr, row, h, px(LEAST.1))]
    }
    pub fn matrix_rects(&self) -> Vec<(u32, Rect)> {
        let t = self.table();
        let [cols, rows] = self.matrix_lines(&t);
        let mut v = vec![];
        for (r, y, h) in &rows { for (c, x, w) in &cols { if let Some(k) = t.cells[*r][*c] { v.push((k, rect(*x, *y, (w - 1).max(1), (h - 1).max(1)))); } } }
        v
    }
    fn holes(&self, t: &Table) -> Vec<(usize, usize, Rect)> {
        let [cols, rows] = self.matrix_lines(t);
        let cols = &cols;
        rows.iter().flat_map(|&(r, y, h)| cols.iter().map(move |&(c, x, w)| (r, c, rect(x, y, w - 1, h - 1)))).filter(|q| t.cells[q.0][q.1].is_none()).collect()
    }
    pub fn paint_holes(&self, c: &mut Canvas) {
        let (t, s) = (self.table(), sys::scale(self.main));
        let f = |v: f32| Font { face: "Segoe UI", px: (v * s) as i32, weight: 400 };
        for (r, k, q) in self.holes(&t) {
            c.fill(q, THEME.panel);
            let mid = q.y + q.h / 2;
            c.text_in(rect(q.x, mid - (26.0 * s) as i32, q.w, (28.0 * s) as i32), "+", f(24.0), THEME.accent, Align::Center);
            c.text_in(rect(q.x, mid + (4.0 * s) as i32, q.w, (20.0 * s) as i32), &format!("{} {}", short(&t.rows[r]), t.cols[k]), f(12.0), THEME.dim, Align::Center);
        }
    }
    pub fn fill_hole(&mut self, x: i32, y: i32) {
        let t = self.table();
        let Some((r, c, _)) = self.holes(&t).into_iter().find(|q| q.2.has(x, y)) else { return };
        let Some(from) = t.cells.iter().find_map(|v| v[c]).and_then(|k| self.charts.get(&k)) else { return };
        let mut f = from.file();
        (f.num, f.detached, f.max, f.set.link) = (0, false, false, 0);
        f.drawings.clear();
        let k = self.add_chart(f);
        let of = t.cells[r].iter().flatten().next().and_then(|k| self.charts.get(k)).map(|c| (c.set.desc.clone(), c.set.tick));
        let (desc, tick) = of.unwrap_or_default();
        self.set_symbol(k, &t.rows[r], &desc, tick);
        self.activate(k);
        self.layout();
    }
    pub fn column_of(&self, k: u32) -> Vec<u32> {
        if !self.on_matrix() { return vec![k]; }
        let t = self.table();
        t.at(k).map_or(vec![k], |(_, c)| t.cells.iter().filter_map(|r| r[c]).collect())
    }
    pub fn share_study(&mut self, k: u32, id: u32, old: &Value, new: &Value) {
        if !self.on_matrix() || self.lone { return; }
        let Some((def, nth)) = self.charts.get(&k).and_then(|c| { let i = c.studies.iter().position(|s| s.set.id == id)?; let d = c.studies[i].set.def.clone(); Some((d.clone(), c.studies[..i].iter().filter(|s| s.set.def == d).count())) }) else { return };
        for k in self.column_of(k).into_iter().filter(|q| *q != k) {
            let Some(s) = self.charts.get_mut(&k).and_then(|c| c.studies.iter_mut().filter(|s| s.set.def == def).nth(nth)) else { continue };
            let Ok(mut v) = serde_json::to_value(&s.set) else { continue };
            carry(old, new, &mut v);
            let Ok(n) = serde_json::from_value(v) else { continue };
            s.set = n;
            self.after_studies(k);
        }
    }
    pub fn matrix_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if !self.tool.is_empty() { return None; }
        if m == (Mods { shift: true, ..Default::default() }) && (0x25..=0x28).contains(&vk) {
            let t = self.table();
            let Some((mut r, mut c)) = self.active().and_then(|k| t.at(k)) else { return Some(true) };
            loop {
                match vk { 0x25 if c > 0 => c -= 1, 0x27 if c + 1 < t.cols.len() => c += 1, 0x26 if r > 0 => r -= 1, 0x28 if r + 1 < t.rows.len() => r += 1, _ => return Some(true) }
                if let Some(k) = t.cells[r][c] { self.bring(k); self.layout(); return Some(true); }
            }
        }
        if m != Mods::default() { return None; }
        match vk {
            0x1b if self.watch.page != 0 => self.watch_page(0),
            13 => { self.solo ^= true; self.layout(); }
            _ => return None,
        }
        Some(true)
    }
    fn go_matrix(&mut self, run: u32, t: &Table) {
        match run {
            SAME.. => {
                let (Some(k), Some(id)) = (self.active(), self.stage_study()) else { return };
                let i = (run - SAME) as usize;
                let Some(s) = self.charts.get(&k).and_then(|c| c.studies.iter().find(|s| s.set.id == id)) else { return };
                let Ok(new) = serde_json::to_value(&s.set) else { return };
                let mut old = new.clone();
                if let Some(v) = old.get_mut("inputs").and_then(|v| v.get_mut(i)) { *v = Value::Null; }
                let was = std::mem::take(&mut self.lone);
                self.share_study(k, id, &old, &new);
                self.lone = was;
            }
            ALIKE => self.lone ^= true,
            QTY.. => {
                let q = [1.0, 2.0, 5.0, 10.0][(run - QTY).min(3) as usize];
                let row = self.active().and_then(|k| t.at(k)).map_or(vec![], |(r, _)| t.cells[r].clone());
                for k in row.into_iter().flatten() { if let Some(c) = self.charts.get_mut(&k) { c.ticket.qty = q; } }
            }
            ROW.. | COL.. => {
                let on = self.active().and_then(|k| t.at(k)).unwrap_or((0, 0));
                let (r, c) = if run >= ROW { ((run - ROW) as usize, on.1) } else { (on.0, (run - COL) as usize) };
                let k = t.cells[r][c].or_else(|| if run >= ROW { t.cells[r].iter().flatten().next().copied() } else { t.cells.iter().find_map(|v| v[c]) });
                if let Some(k) = k { self.bring(k); self.layout(); }
                if run < ROW && self.watch.page != 2 && on.1 == c { self.watch_page(2); }
            }
            _ => { let n = (run - PAGE) as usize; self.watch_page(if n == self.watch.page { 0 } else { n }); }
        }
        sys::redraw(self.main);
    }

    pub fn paint_matrix(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let tab = self.table();
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let (t, all, m) = (u.t, u.c.bounds(), self.matrix_margins());
        u.fill(all, t.panel);
        let foot = rect(0, all.h - u.px(FOOT), all.w, u.px(FOOT));
        let term = self.stage.term != 0;
        let mut run = u.scope(1, |u| self.paint_heads(u, &tab, rect(0, 0, all.w, u.px(HEAD)), m));
        if !term {
            let names = rect(m[0] - u.px(NAMES), m[1], u.px(NAMES), all.h - m[1] - m[3]);
            run = u.scope(2, |u| self.paint_rows(u, &tab, names)).max(run);
            if self.watch.page == 2 { let q = rect(0, m[1], names.x, foot.y - m[1]); run = u.scope(3, |u| self.paint_list(u, q, "In this column")).max(run); }
            let low = rect(names.x, all.h - m[3], all.w - m[2] - names.x, foot.y - (all.h - m[3]));
            if self.watch.page == 1 { run = u.scope(4, |u| self.paint_reach(u, rect(0, low.y, all.w, low.h))).max(run); } else if low.h > 0 { run = u.scope(5, |u| self.paint_values(u, &tab, low)).max(run); }
        }
        run = u.scope(6, |u| self.paint_foot_line(u, foot, &[("Enter", if self.solo { "Enlarge the row" } else { "Rows alike" }, 0), ("Shift+Arrows", "Next chart", 0), ("Space", "Find a function", funcs::LINE), ("", "New symbol", 32929)])).max(run);
        u.finish();
        self.mem = mem;
        if run >= OWN { self.go_matrix(run, &tab); } else if run >= crate::watch::OWN { self.go_watch(run); } else if run > 0 { self.go_lead(run); }
    }
    fn paint_heads(&self, u: &mut Ui, tab: &Table, r: Rect, m: [i32; 4]) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        u.fill(r, t.raised);
        let corner = rect(0, 0, u.px(NAMES), r.h);
        let ink = crate::lead::over(t.accent);
        u.fill(corner, t.accent);
        u.c.text_in(rect(u.px(12), u.px(5), corner.w - u.px(14), u.px(20)), if self.watch.page == 0 { "All functions" } else { "Back to the charts" }, b, ink, Align::Left);
        u.c.text_in(rect(u.px(12), u.px(25), corner.w - u.px(14), u.px(17)), &self.books.get(self.cur).map_or(String::new(), |b| b.name.clone()), small, ink, Align::Left);
        if u.clicked(corner) { run = PAGE + if self.watch.page == 0 { 1 } else { self.watch.page as u32 }; }
        if self.stage.term != 0 {
            let v: Vec<Cell> = self.term_pages().into_iter().enumerate().map(|(i, name)| Cell { name, run: funcs::TERM + i as u32, ..Default::default() }).collect();
            let w = (r.w - corner.w) / v.len().max(1) as i32;
            for (i, c) in v.iter().enumerate() {
                let q = rect(corner.r() + i as i32 * w, 0, w - 1, r.h);
                if u.over(q) { u.fill(q, t.hover); }
                u.c.vline(q.r(), q.y, q.b(), t.bg);
                u.c.text_in(q, &c.name, b, t.text, Align::Center);
                if u.clicked(q) { run = c.run; }
            }
            return run;
        }
        let on = self.active().and_then(|k| tab.at(k)).map(|x| x.1);
        let [cols, _] = self.matrix_lines(tab);
        for (c, x, w) in cols {
            let q = rect(m[0] + x, 0, w - 1, r.h);
            let sel = on == Some(c);
            let edit = sel && self.watch.page == 2;
            if edit { u.fill(q, t.accent); } else if u.over(q) { u.fill(q, t.hover); } else if sel { u.fill(rect(q.x, r.h - u.px(3), q.w, u.px(3)), t.accent); }
            u.c.vline(q.r(), q.y, q.b(), t.bg);
            let (ink, dim) = if edit { (crate::lead::over(t.accent), crate::lead::over(t.accent)) } else { (t.text, t.dim) };
            let names = tab.cells.iter().find_map(|v| v[c]).and_then(|k| self.charts.get(&k)).map_or(String::new(), |c| c.studies.iter().filter(|s| !s.set.hide).map(|s| s.name()).collect::<Vec<_>>().join(", "));
            let note = if edit { if self.lone { "Settings for one symbol only".into() } else { "Settings for every symbol".into() } } else if names.is_empty() { "No indicators".into() } else { names };
            u.c.text_in(rect(q.x + u.px(10), u.px(5), q.w - u.px(14), u.px(20)), &tab.cols[c], b, ink, Align::Left);
            u.c.text_in(rect(q.x + u.px(10), u.px(25), q.w - u.px(14), u.px(17)), &note, small, dim, Align::Left);
            if u.clicked(q) { run = COL + c as u32; }
        }
        let more = tab.cols.len() - self.matrix_lines(tab)[0].len();
        if more > 0 { u.c.text_in(rect(r.r() - u.px(90), 0, u.px(84), u.px(18)), &format!("{more} more"), small, t.accent, Align::Right); }
        run
    }
    fn paint_rows(&self, u: &mut Ui, tab: &Table, r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        let on = self.active().and_then(|k| tab.at(k)).map_or(0, |x| x.0);
        let [_, rows] = self.matrix_lines(tab);
        let old = u.c.clip(r);
        for (i, y, h) in rows {
            let q = rect(r.x, r.y + y, r.w - 1, h - 1);
            let Some(c) = tab.cells[i].iter().flatten().next().and_then(|k| self.charts.get(k)) else { continue };
            u.fill(q, if i == on { t.raised } else if u.over(q) { t.hover } else { t.panel });
            u.c.hline(q.x, q.r(), q.b(), t.bg);
            u.fill(rect(q.x, q.y, u.px(6), q.h), TINTS[i % TINTS.len()]);
            let mut z = rect(q.x + u.px(16), q.y + u.px(6), q.w - u.px(22), q.h - u.px(10));
            let hub = self.data.hubs.get(&c.set.symbol).filter(|_| c.replay.is_none());
            let last = hub.and_then(|h| h.last.as_ref()).map(|x| x.px).or(c.s.bars.last().map(|b| b.c));
            u.c.text_in(z.top(u.px(24)), &short(&c.set.symbol), Font { px: u.px(18), ..b }, t.text, Align::Left);
            u.c.text_in(z.top(u.px(17)), &c.set.desc, small, t.dim, Align::Left);
            if let Some(l) = last { u.c.text_in(z.top(u.px(32)), &show(l as f64 * c.set.tick, c.set.format), Font { px: u.px(23), weight: 600, ..u.num_font() }, t.text, Align::Left); }
            let prev = hub.and_then(|h| h.prev).or_else(|| { let d = *c.s.day.last()?; let n = c.s.day.partition_point(|x| *x < d); c.s.bars.get(n.checked_sub(1)?).map(|b| b.c) });
            if let (Some(l), Some(p)) = (last, prev.filter(|p| *p != 0)) {
                let d = l - p;
                u.c.text_in(z.top(u.px(20)), &format!("{:+.2}%   {}{}", d as f64 * 100.0 / p as f64, if d > 0 { "+" } else { "" }, show(d as f64 * c.set.tick, c.set.format)), b, if d > 0 { t.up } else if d < 0 { t.down } else { t.dim }, Align::Left);
            }
            let mut hit = u.clicked(q);
            let sym = c.trade_symbol();
            let pos = self.trade.position(&sym).filter(|p| p.net_qty != 0);
            let mut button = |u: &mut Ui, z: Rect, name: &str, col: Rgb, id: u32| {
                u.fill(z, if u.over(z) { lerp(col, t.text, 0.15) } else { col });
                u.c.text_in(z, name, b, crate::lead::over(col), Align::Center);
                if u.clicked(z) { run = id; hit = false; }
            };
            let half = (z.w - u.px(4)) / 2;
            if i == on && z.h > u.px(66) {
                z.top(u.px(4));
                let l = z.top(u.px(28));
                button(u, rect(l.x, l.y, half, l.h), "Buy", t.up, crate::orders::KEYS);
                button(u, rect(l.r() - half, l.y, half, l.h), "Sell", t.down, crate::orders::KEYS + 1);
                z.top(u.px(5));
                let l = z.top(u.px(24));
                let now = self.active().and_then(|k| self.charts.get(&k)).map_or(1.0, |c| c.ticket.qty);
                for (n, v) in [1.0, 2.0, 5.0, 10.0].into_iter().enumerate() { let w = l.w / 4; button(u, rect(l.x + n as i32 * w, l.y, w - u.px(3), l.h), &format!("{v}"), if now == v { t.text } else { t.field }, QTY + n as u32); }
                z.top(u.px(4));
            }
            let text = pos.map_or("No position".into(), |p| format!("{} {} at {}", if p.net_qty > 0 { "Long" } else { "Short" }, p.net_qty.abs(), show(p.avg_px * self.data.hubs.get(&sym).map_or(c.set.tick, |h| h.tick), c.set.format)));
            if z.h > u.px(18) { u.c.text_in(z.top(u.px(19)), &text, small, if pos.is_some() { t.text } else { t.faint }, Align::Left); }
            let n = self.trade.working(&sym).count();
            if n > 0 && z.h > u.px(18) { u.c.text_in(z.top(u.px(19)), &format!("{n} waiting order{}", if n == 1 { "" } else { "s" }), small, t.dim, Align::Left); }
            if i == on && z.h > u.px(58) {
                z.top(u.px(4));
                let l = z.top(u.px(26));
                button(u, rect(l.x, l.y, half, l.h), "Flatten", t.field, crate::orders::KEYS + 6);
                button(u, rect(l.r() - half, l.y, half, l.h), "Cancel", t.field, crate::orders::KEYS + 12);
            }
            if i == on && z.h > u.px(20) { u.c.text_in(z.bottom(u.px(18)), "SIM", small, t.faint, Align::Left); }
            if hit { run = ROW + i as u32; }
        }
        u.c.set_clip(old);
        run
    }
    pub fn paint_list(&self, u: &mut Ui, mut r: Rect, own: &str) -> u32 {
        let (t, b) = (u.t, u.bold());
        u.c.vline(r.r() - 1, r.y, r.b(), t.line);
        r.right(1);
        let mut run = 0;
        let mut q = r.top(u.px(34)).inset(u.px(3));
        let names: Vec<String> = std::iter::once(own).chain(GROUPS).map(String::from).collect();
        let w = q.w * 2 / 5;
        u.c.text_in(q.left(w), "Indicators", b, t.text, Align::Left);
        if let Some(i) = u.menu(q, &format!("{}  \u{25be}", names[self.watch.group[2].min(names.len() - 1)]), &names) { run = crate::watch::OWN + 10 + i as u32; }
        self.paint_studies(u, r).max(run)
    }
    fn paint_reach(&self, u: &mut Ui, r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        u.fill(r, t.panel);
        u.fill(rect(r.x, r.y, r.w, u.px(3)), t.accent);
        let parts: [(&str, &str, &[usize], i32); 4] = [("The whole program", "Files and windows", &[4, 5], 2), ("One symbol", "The row in use", &[2, 6], 4), ("One view", "New indicators and their settings go to the column", &[1, 3], 3), ("One chart", "Drawings", &[0], 3)];
        let sum: i32 = parts.iter().map(|p| p.3).sum();
        let mut x = r.x;
        for (i, (name, note, groups, weight)) in parts.into_iter().enumerate() {
            let w = r.w * weight / sum;
            let q = rect(x + u.px(14), r.y + u.px(12), w - u.px(18), u.px(34));
            for a in 0..3 { for c in 0..4 {
                let on = match i { 0 => a == 0 && c == 0, 1 => a == 1, 2 => c == 2, _ => a == 1 && c == 2 };
                u.fill(rect(q.x + c * u.px(9), q.y + u.px(3) + a * u.px(9), u.px(8), u.px(8)), if on { t.accent } else { t.line });
            } }
            u.c.text_in(rect(q.x + u.px(44), q.y - u.px(2), q.w, u.px(19)), name, b, t.text, Align::Left);
            u.c.text_in(rect(q.x + u.px(44), q.y + u.px(16), q.w - u.px(46), u.px(17)), note, small, t.dim, Align::Left);
            if i > 0 { u.c.vline(x + u.px(4), r.y + u.px(14), r.b() - u.px(10), t.line); }
            run = u.scope(i as u64, |u| columns(u, self, rect(q.x, r.y + u.px(54), q.w, r.h - u.px(60)), groups, 180)).max(run);
            x += w;
        }
        run
    }
    fn paint_values(&self, u: &mut Ui, tab: &Table, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small, f) = (u.bold(), u.small(), u.font());
        u.fill(rect(r.x, r.y, r.w, u.px(2)), t.accent);
        let (Some(k), Some(id)) = (self.active(), self.stage_study()) else { return 0 };
        let Some(s) = self.charts.get(&k).and_then(|c| c.studies.iter().find(|s| s.set.id == id)) else { return 0 };
        let Some((_, col)) = tab.at(k) else { return 0 };
        r.top(u.px(4));
        let mut q = r.top(u.px(28));
        q.left(u.px(10));
        for (one, name) in [(true, "This symbol only"), (false, "Every symbol")] {
            let z = q.right(u.c.text_w(name, b) + u.px(20)).inset(u.px(1));
            let on = self.lone == one;
            u.fill(z, if on { t.accent } else if u.over(z) { t.hover } else { t.raised });
            u.c.text_in(z, name, b, if on { crate::lead::over(t.accent) } else { t.text }, Align::Center);
            if u.clicked(z) && !on { run = ALIKE; }
        }
        u.c.text_in(q, &format!("{}: values that differ", s.name()), b, t.text, Align::Left);
        let peers: Vec<(String, u32, Option<&crate::chart::Study>)> = tab.cells.iter().zip(&tab.rows).filter_map(|(v, n)| v[col].map(|q| (short(n), q))).map(|(n, q)| (n, q, self.charts.get(&q).and_then(|c| c.studies.iter().find(|x| x.set.def == s.set.def)))).collect();
        let first = (r.w * 2 / 5).min(u.px(330));
        let w = ((r.w - first) / peers.len().max(1) as i32).clamp(u.px(60), u.px(150));
        let x0 = r.x + first;
        let at = |i: usize| x0 + i as i32 * w;
        let mut h = r.top(u.px(24));
        for (i, p) in peers.iter().enumerate() { if at(i) + w <= r.r() { u.c.text_in(rect(at(i), h.y, w, h.h), &p.0, b, if p.1 == k { t.accent } else { t.text }, Align::Left); } }
        h.left(u.px(10));
        u.c.text_in(h, "Input", small, t.dim, Align::Left);
        let rows: Vec<usize> = (0..s.set.inputs.len()).filter(|i| peers.iter().any(|p| p.2.is_some_and(|x| x.set.inputs.get(*i) != s.set.inputs.get(*i)))).collect();
        if rows.is_empty() { u.c.text_in(rect(r.x + u.px(10), r.y, r.w, u.px(24)), "The same for every symbol", f, t.dim, Align::Left); return run; }
        for i in rows {
            let q = r.top(u.px(24));
            if q.h < u.px(24) { break; }
            u.c.hline(q.x, q.r(), q.b() - 1, lerp(t.panel, t.line, 0.6));
            let name = s.def.inputs.get(i).map_or(String::new(), |d| d.name.clone());
            let set = rect(q.x + first - u.px(76), q.y, u.px(70), q.h);
            u.c.text_in(rect(q.x + u.px(10), q.y, first - u.px(90), q.h), &name, f, t.text, Align::Left);
            u.c.text_in(set, "Same for all", small, if u.over(set) { t.text } else { t.accent }, Align::Left);
            if u.clicked(set) { run = SAME + i as u32; }
            for (n, p) in peers.iter().enumerate() {
                let z = rect(at(n), q.y, w - u.px(4), q.h - 1);
                if z.r() > q.r() { break; }
                let Some(v) = p.2.and_then(|x| x.set.inputs.get(i)) else { u.c.text_in(z, "-", f, t.faint, Align::Left); continue };
                if Some(v) != s.set.inputs.get(i) { u.fill(z, lerp(t.panel, t.accent, 0.25)); }
                u.c.text_in(z, &said(&s.def, i, *v), f, t.text, Align::Left);
            }
        }
        run
    }
    pub fn paint_foot_line(&self, u: &mut Ui, mut r: Rect, keys: &[(&str, &str, u32)]) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small, f) = (u.bold(), u.small(), u.font());
        u.fill(r, t.field);
        u.c.hline(r.x, r.r(), r.y, t.line);
        let page = if self.stage.term != 0 { 3 } else { self.watch.page };
        for (n, name) in [(3, "Terminal"), (2, "Indicators"), (1, "All functions")] {
            let q = r.right(u.c.text_w(name, b) + u.px(24));
            if page == n { u.fill(q, t.accent); } else if u.over(q) { u.fill(q, t.hover); }
            u.c.text_in(q, name, b, if page == n { crate::lead::over(t.accent) } else { t.text }, Align::Center);
            if u.clicked(q) { run = PAGE + n as u32; }
        }
        if self.credit.0 { let w = crate::dlg::logos(u, r.r() - u.px(8), r.y + u.px(9), u.px(16)); r.right(w + u.px(16)); }
        r.left(u.px(12));
        let (col, text) = self.link_state();
        let w = u.c.text_w(&text, small) + u.px(18);
        u.c.text_in(r.left(w), &text, small, col, Align::Left);
        let pl = self.trade.today(&self.set) + 0.0;
        let s = format!("{pl:+.2} today, SIM");
        let w = u.c.text_w(&s, b) + u.px(20);
        u.c.text_in(r.left(w), &s, b, if pl > 0.0 { t.up } else if pl < 0.0 { t.down } else { t.dim }, Align::Left);
        if !self.tool.is_empty() || self.news().is_some() {
            let s = if self.tool.is_empty() { self.news().unwrap_or_default().to_string() } else { format!("{}: click on the chart. Esc ends it.", self.tool) };
            u.c.text_in(r, &s, f, if self.tool.is_empty() { t.text } else { t.accent }, Align::Left);
            return run;
        }
        for &(key, name, id) in keys {
            let w = u.c.text_w(key, small) + u.c.text_w(name, f) + u.px(24);
            if w > r.w { break; }
            let q = r.left(w);
            u.c.text_in(q, key, small, t.accent, Align::Left);
            let z = rect(q.x + if key.is_empty() { 0 } else { u.c.text_w(key, small) + u.px(6) }, q.y, q.w, q.h);
            u.c.text_in(z, name, f, if id > 0 && u.over(q) { t.accent } else { t.dim }, Align::Left);
            if id > 0 && u.clicked(q) { run = id; }
        }
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn charts_stand_where_symbol_and_view_meet() {
        let c = |k, s: &str, v: &str| (k, s.to_string(), v.to_string());
        let t = Table::new(&[c(1, "ES", "1 Min Chart"), c(2, "ES", "TPO"), c(3, "NQ", "TPO"), c(4, "ES", "1 Min Chart"), c(5, "NQ", "1 Min Chart")]);
        assert_eq!(t.cols, ["1 Min Chart", "TPO", "1 Min Chart"]);
        assert_eq!(t.cells, [[Some(1), Some(2), Some(4)], [Some(5), Some(3), None]]);
        assert_eq!(t.at(3), Some((1, 1)));
    }
    #[test]
    fn the_line_in_use_is_always_in_view() {
        for n in [1, 3, 40, 101] { for on in [0, n / 2, n - 1] {
            let mut w = vec![1.0; n];
            w[on] = 2.4;
            let v = spread(&w, on, 900, 150);
            assert!(v.iter().any(|x| x.0 == on) && v.len() <= 6);
            assert_eq!((v[0].1, v.last().map(|x| x.1 + x.2)), (0, Some(900)));
            assert!(v.windows(2).all(|p| p[0].1 + p[0].2 == p[1].1 && p[0].0 + 1 == p[1].0));
        } }
    }
    #[test]
    fn only_what_was_changed_goes_to_the_other_symbols() {
        let old = json!({"id": 1, "region": 1, "inputs": [70.0, 2.0, 0.0], "hide": false});
        let new = json!({"id": 1, "region": 1, "inputs": [70.0, 4.0, 0.0], "hide": false});
        let mut to = json!({"id": 7, "region": 3, "inputs": [68.0, 2.0, 1.0], "hide": true});
        carry(&old, &new, &mut to);
        assert_eq!(to, json!({"id": 7, "region": 3, "inputs": [68.0, 4.0, 1.0], "hide": true}));
    }
}
