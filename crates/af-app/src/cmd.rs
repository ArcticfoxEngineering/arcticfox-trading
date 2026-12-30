use crate::chart::{Chart, InDef, Kind as InKind, Replay};
use crate::data::{now, Job, MIN};
use crate::dlg::{BarsUi, Dlg, DrawingsUi, KeysUi, ListUi, Prompt, ReplayUi, StudiesUi};
use crate::grid::Target;
use crate::model::*;
use crate::panel::TradeUi;
use crate::trade::Attach;
use crate::{prof, tools, App, Mode};
use af_core::store::{self, DAY};
use af_core::*;
use af_ui::gfx::lerp;
use af_ui::sys::{self, Hmenu, Show};
use af_ui::{Align, Mods, Rect, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Item {
    pub depth: usize,
    pub label: &'static str,
    pub key: &'static str,
    pub id: u32,
}
pub fn items() -> impl Iterator<Item = Item> {
    include_str!("menu.txt").lines().map(|l| {
        let mut p = l.splitn(4, '|');
        Item { depth: p.next().unwrap().parse().unwrap(), label: p.next().unwrap(), key: p.next().unwrap(), id: p.next().unwrap().parse().unwrap() }
    })
}
pub fn label(id: u32) -> String {
    if let Some(n) = crate::orders::name(id) { return n.into(); }
    items().find(|i| i.id == id && id > 0).map_or(format!("{id}"), |i| i.label.replace('&', ""))
}
pub fn short(id: u32) -> String {
    const S: [(u32, &str); 35] = [
        (33142, "Find\nSymbol"), (32817, "Open\nBook"), (32869, "Save\nBook"), (32784, "Close\nBook"), (32793, "Service\nSettings"), (32785, "Con"), (32786, "Dis"), (32796, "Bars\n\u{25B8}\u{25C2}"), (32797, "Bars\n\u{25C2}\u{25B8}"),
        (34073, "Width\n\u{2212}"), (34072, "Width\n+"), (32794, "Chart\nSettings"), (32804, "Indi-\ncators"), (32806, "Pointer"), (32808, "Cross-\nhair"), (32895, "Adjust\nRegions"), (32809, "Line"), (32907, "Ray"), (32932, "Text"),
        (32983, "Replay\nChart"), (32973, "Values\nWindow"), (32978, "Tool\nValues"), (32821, "Message\nLog"), (35766, "Posi-\ntions"), (32874, "Daily"), (32875, "Weekly"), (33898, "1M"), (33899, "5M"), (33900, "10M"), (33901, "15M"), (33908, "30M"),
        (33903, "1H"), (33907, "4H"), (33564, "Trade\nWindow"), (59006, "Tem-\nplates"),
    ];
    if let Some(s) = S.iter().find(|s| s.0 == id) { return s.1.into(); }
    let l = label(id);
    let w: Vec<&str> = l.split(' ').take(4).collect();
    if w.len() < 2 { l } else { let k = w.len().div_ceil(2); format!("{}\n{}", w[..k].join(" "), w[k..].join(" ")) }
}

pub fn key_code(s: &str) -> Option<(Mods, u16)> {
    let (mut m, mut r) = (Mods::default(), s);
    loop {
        if let Some(x) = r.strip_prefix("Ctrl-") { m.ctrl = true; r = x; } else if let Some(x) = r.strip_prefix("Alt-") { m.alt = true; r = x; } else if let Some(x) = r.strip_prefix("Shift-") { m.shift = true; r = x; } else { break; }
    }
    let k = match r {
        "Insert" => 0x2d, "Delete" => 0x2e, "Home" => 0x24, "End" => 0x23, "Page Up" => 0x21, "Page Down" => 0x22, "Up Arrow" => 0x26, "Down Arrow" => 0x28, "+" => 0x6b, "-" => 0x6d,
        _ if r.len() == 1 => r.as_bytes()[0].to_ascii_uppercase() as u16,
        _ => 0x6f + r.strip_prefix('F')?.parse::<u16>().ok().filter(|n| (1..=24).contains(n))?,
    };
    Some((m, k))
}
pub fn shortcuts(s: &Settings) -> HashMap<(Mods, u16), u32> {
    let mut m = HashMap::new();
    for i in items().filter(|i| !i.key.is_empty() && i.id > 0) { if let Some(k) = key_code(s.keys.get(&i.id).map_or(i.key, String::as_str)) { m.entry(k).or_insert(i.id); } }
    for (id, _, key) in crate::orders::keys() { if let Some(k) = key_code(s.keys.get(&id).map_or(key, String::as_str)) { m.entry(k).or_insert(id); } }
    for (id, k) in &s.keys { if let Some(k) = key_code(k) { m.insert(k, *id); } }
    m
}

pub fn tool_button(u: &mut Ui, r: Rect, s: &str, on: bool, chk: bool) -> bool {
    let t = u.t;
    let hot = u.over(r) && on;
    let q = r.inset(u.px(2));
    if chk || hot { u.c.round(q, u.px(5), Some(if chk { t.sel } else { t.hover }), None); }
    let f = u.small();
    let c = if !on { t.faint } else if chk { t.accent } else { lerp(t.dim, t.text, 0.6) };
    let n = s.lines().count() as i32;
    let h = f.px + u.px(3);
    for (k, l) in s.lines().enumerate() { u.c.text_in(af_ui::rect(r.x, r.y + (r.h - n * h) / 2 + k as i32 * h, r.w, h), l, f, c, Align::Center); }
    u.clicked(r)
}

fn heat_of(id: u32) -> Option<String> {
    let want = format!("Heatmap: {}", label(id)).replace('&', "");
    crate::heat::ids().find(|d| crate::heat::text(d).is_some_and(|t| t.1.replace('&', "") == want)).map(str::to_string)
}

pub fn paths() -> Vec<(u32, String, &'static str)> {
    let mut st: Vec<&str> = vec![];
    let mut v: Vec<(u32, String, &str)> = vec![];
    for i in items().filter(|i| i.label != "---") {
        st.truncate(i.depth);
        st.push(i.label);
        if i.id > 0 && !v.iter().any(|x| x.0 == i.id) { v.push((i.id, st.join(" > ").replace('&', ""), i.key)); }
    }
    v.retain(|x| !(crate::orders::KEYS..=60_199).contains(&x.0));
    v.extend(crate::orders::keys());
    v
}

pub const CHART_NAME: u32 = 1 << 30;
pub const SYMBOL_ENTRY: u32 = 1 << 29;
fn needs_chart(id: u32) -> bool {
    matches!(id, 59_037..=59_043 | 60_147 | 60_154..=60_164 | 35573 | 32999 | 33538 | 33810 | 32814 | 32914 | 33495 | 33836 | 33606 | 33788 | 32815 | 35176 | 33767 | 33492 | 33050 | 33051 | 34962 | 35011 | 35022 | 35793 | 32893 | 34004 | 57607 | 34005 | 32939 | 32905 | 34232 | 34290)
        || matches!(id, 32794 | 33816..=33830 | 34236 | 34239 | 33885 | 33496 | 33189 | 34360..=34368 | 32903 | 32908 | 33769 | 33773 | 34507 | 32983 | 35108 | 35109 | 35701 | 35702 | 33057 | 33705 | 32801 | 32800 | 32909 | 35582 | 32672..=32692 | 34228..=34231 | 34963..=34965 | 59001 | 59002 | 59100..=59299 | 34982 | 35572 | 35780 | 34297 | 34298)
        || matches!(id, 32874..=32876 | 33805 | 33806 | 33898..=33910 | 33560 | 33807 | 34252 | 34771 | 33529 | 33701 | 32773 | 33658 | 33753 | 33186 | 33784 | 33785 | 33787 | 35564 | 33748 | 35692..=35697 | 33484 | 33487 | 33489 | 34074 | 33895 | 34006 | 35012 | 33593 | 33717 | 33718 | 32796 | 32797 | 32891 | 32892 | 34073 | 34072 | 33046 | 33047)
        || matches!(id, 32804 | 35019 | 35020 | 32947 | 32988 | 33110 | 33552 | 32810 | 32811 | 32912 | 33111 | 32933 | 34049 | 34357 | 34977..=34980 | 33564 | 33758 | 33576 | 33574 | 33745 | 33869 | 33944 | 33959 | 33708 | 34256 | 33954 | 33955 | 33956 | 35576 | 35786 | 35787 | 34003 | 35621 | 33811 | 34269 | 32973 | 32978 | 33802 | 32977 | 33590 | 34271 | 33588 | 34991)
        || tools::by_id(id).is_some()
}

#[derive(Default)]
pub struct Scan {
    pub key: u32,
    pub at: usize,
    pub hits: Vec<String>,
    pub again: bool,
    pub test: Option<String>,
    pub busy: Nanos,
}

fn black_white(px: &mut [u32], back: af_ui::Rgb) {
    let light = |c: u32| (c >> 16 & 255) as i32 * 30 + (c >> 8 & 255) as i32 * 59 + (c & 255) as i32 * 11;
    let ground = light(back);
    for p in px { *p = if (light(*p) - ground).abs() > 5000 { 0 } else { 0xffffff }; }
}
const STUDY_MENU: u32 = 25_000;

impl App {
    pub fn build_menu(&self, only: &[&str]) -> Hmenu {
        let mut skip = false;
        let bar = sys::menu_bar();
        let mut st: Vec<Hmenu> = vec![bar];
        let v: Vec<Item> = items().filter(|i| { if i.depth == 0 { skip = !only.is_empty() && !only.contains(&i.label.replace('&', "").as_str()); } !skip && (i.id == 0 || !self.set.hidden.contains(&i.id)) }).collect();
        for (k, i) in v.iter().enumerate() {
            st.truncate(i.depth + 1);
            let parent = *st.last().unwrap();
            let sub = i.id == 0 && i.label != "---";
            if sub {
                let m = sys::menu_popup();
                sys::menu_sub(parent, m, i.label);
                st.push(m);
            } else {
                if i.label == "---" && (k == 0 || v[k - 1].depth < i.depth || v.get(k + 1).is_none_or(|n| n.depth < i.depth || n.label == "---")) { continue; }
                let key = self.set.keys.get(&i.id).map_or(i.key, String::as_str);
                sys::menu_add(parent, i.id, &if key.is_empty() { i.label.to_string() } else { format!("{}\t{key}", i.label) }, true, false);
            }
        }
        if self.max_menu && only.is_empty() { for (id, l) in [(34271, "Minimize"), (33588, "Restore"), (32999, "Close")] { sys::menu_add(bar, id, l, true, false); } }
        bar
    }
    pub fn menu_init(&mut self, m: Hmenu) {
        let ids = sys::menu_ids(m);
        let has = |id: u32| ids.contains(&id);
        if has(32779) {
            sys::menu_cut(m, ids.iter().position(|i| (21210..21230).contains(i) || *i == 32900).unwrap_or(ids.len()) as i32);
            for (k, f) in self.set.recent.iter().enumerate() { sys::menu_add(m, 21210 + k as u32, &format!("&{} {}", k + 1, Path::new(f).file_name().map_or(f.clone(), |x| x.to_string_lossy().into_owned())), true, false); }
            for (id, l) in [(32900, "Open All"), (0, "---"), (32937, "Clear Recent File List"), (0, "---"), (32787, "E&xit")] { sys::menu_add(m, id, l, true, false); }
        }
        if let Some(at) = ids.iter().position(|i| *i == 35020).filter(|_| has(32804) && has(35019)) {
            sys::menu_cut(m, at as i32 + 1);
            let v = collections();
            if !v.is_empty() { sys::menu_add(m, 0, "---", true, false); }
            for (k, c) in v.iter().enumerate().take(200) { sys::menu_add(m, 24_000 + k as u32, &c.replace('&', "&&"), self.active().is_some(), false); }
        }
        let first = ids.first().copied().unwrap_or(u32::MAX);
        if ids.is_empty() || (20200..20400).contains(&first) || (22100..22500).contains(&first) || first == 0 && ids.len() == 1 {
            let cw = self.cw_menu(m);
            sys::menu_cut(m, 0);
            if cw {
                let mut v: Vec<(u32, String, usize, usize)> = self.books.get(self.cur).map_or(vec![], |b| b.charts.iter().filter_map(|k| self.charts.get(k)).enumerate().map(|(n, c)| (c.key, format!("{} | {}", c.title(), c.set.desc), n, c.num as usize)).collect());
                match self.set.cw_sort { 1 => v.sort_by_key(|x| x.1.to_lowercase()), 2 => v.sort_by_key(|x| x.3), _ => {} }
                if v.is_empty() { sys::menu_add(m, 22100, "No Child Windows Open", false, false); }
                for (i, (k, t, n, _)) in v.iter().enumerate() { sys::menu_add(m, 22101 + *n as u32, &format!("{} {}", i + 1, t.replace('&', "&&")), true, self.active() == Some(*k)); }
            } else {
                if self.books.is_empty() { sys::menu_add(m, 20200, "No Chartbooks Open", false, false); }
                for (n, b) in self.books.iter().enumerate() { sys::menu_add(m, 20201 + n as u32, &format!("{} {}", n + 1, b.name), true, n == self.cur); }
            }
            return;
        }
        for id in ids.into_iter().filter(|i| *i > 0) {
            let (on, chk) = self.state(id);
            sys::menu_state(m, id, on, chk);
        }
    }

    pub fn state(&self, id: u32) -> (bool, bool) {
        if let Some(s) = self.sheet_state(id) { return s; }
        let c = self.active().and_then(|k| self.charts.get(&k));
        let on = match id {
            32785 => self.data.conn.is_none() && !self.data.busy(),
            32786 => self.data.conn.is_some() || self.data.busy() || self.data.has_free() || self.retry > 0,
            32784 | 33595 | 32869 | 32782 | 32870 | 33562 => !self.books.is_empty(),
            33693 => c.is_some_and(|c| !c.redo.is_empty()),
            33692 => c.is_some_and(|c| !c.undo.is_empty()),
            32910 => self.scan.is_some(),
            59032..=59034 => self.data.queued(None) > 0,
            59035 => c.is_some_and(|c| c.view.sel.is_some()),
            59036 => c.is_some() && self.held.is_some(),
            59054 | 59056 => self.dlgs.values().any(|d| matches!(d.0, Dlg::Tns(..))),
            59059 => self.charts.values().any(|c| c.detached),
            33723 => self.mode == Mode::Zoom || c.is_some_and(|c| c.view.unzoom.is_some()),
            _ => !needs_chart(id) || c.is_some(),
        };
        let g = &self.set;
        let t = |x: &str| self.tool == x;
        let chk = match (id, c) {
            (32806, _) => self.tool.is_empty() && self.mode == Mode::Pointer,
            (32808, _) => self.mode == Mode::Cross,
            (32895, _) => self.mode == Mode::Regions,
            (59001, Some(c)) => c.set.flow,
            (59002, Some(c)) => c.set.heat,
            (59100..=59299, Some(c)) => heat_of(id).is_some_and(|d| c.studies.iter().any(|s| s.def.id == d)),
            (33749, _) => self.mode == Mode::Hand,
            (33720, _) => self.mode == Mode::Zoom,
            (32988, _) => self.mode == Mode::Move,
            (32947, _) => self.mode == Mode::Adjust,
            (33110, _) => self.mode == Mode::CopyMove,
            (33552, _) => self.mode == Mode::CopyAdjust,
            (32810, _) => self.mode == Mode::Erase,
            (33975, _) => g.snap_new,
            (33976, _) => g.snap_adjust,
            (33499, _) => g.sync_linked,
            (33088, _) => g.cursor_mode == 1,
            (33089, _) => g.cursor_mode == 2,
            (34953, _) => g.mute,
            (33602, _) => true,
            (34976, _) => g.locked,
            (34276, _) => g.trade_keys,
            (33758, _) => g.trade_side,
            (crate::orders::KEYS..=60_199, c) => crate::orders::is_on(id - crate::orders::KEYS, &c.map_or_else(Default::default, |c| c.ticket), g),
            (33941, _) => g.auto_trade,
            (33942, _) => g.auto_off_on_start,
            (33301..=33308, _) => g.bars_on[id as usize - 33301],
            (59007, _) => g.tool_bar,
            (59080..=59099, _) => g.look == id as usize - 59080,
            (59070..=59079, _) => g.term_look == id as usize - 59070,
            (59100..=59399, _) => self.templates().get(id as usize - 59100).is_some_and(|x| x.name == g.template),
            (32821, _) => self.dlgs.values().any(|d| matches!(d.0, Dlg::Log(..))),
            (35003, _) => !self.log_on,
            (59051, _) => self.sheet_win().is_some_and(|w| self.on_top.contains(&w)),
            (59056, _) => self.dlgs.iter().any(|d| matches!(d.1 .0, Dlg::Tns(..)) && self.on_top.contains(d.0)),
            (33981..=33988, _) => self.config() == id as usize - 33981,
            (35076..=35091, _) => self.config() == id as usize - 35068,
            (_, Some(c)) => {
                let (s, l) = (&c.set, &c.look);
                match id {
                    33816..=33830 | 34236 | 34239 => DRAW_IDS.iter().find(|d| d.0 == id).is_some_and(|d| d.1 == s.draw),
                    33496 => s.evening,
                    33189 => s.lock_fill,
                    34360 => s.grid_h.iter().all(|g| *g),
                    34361..=34368 => s.grid_h[id as usize - 34361],
                    32903 => s.grid_v,
                    32908 => s.log,
                    33769 => s.bid_ask && !s.ba_avg,
                    33773 => s.bid_ask && s.ba_avg,
                    33057 => s.watch_only,
                    35582 => self.scan.as_ref().is_some_and(|x| x.again),
                    32672..=32692 => s.link == id as usize - 32672,
                    34297 => s.title_bar,
                    34298 => s.scroll_bar,
                    34771 => s.show_rollover,
                    59038 => s.master,
                    59040 => !s.hide_time,
                    59041 => !s.hide_scale,
                    33784 => l.range == 0,
                    33785 => l.range == 1,
                    33787 => l.range == 2,
                    35564 => l.range == 3,
                    35693 => l.follow == 0,
                    35696 => l.follow == 1,
                    35694 => l.follow == 2,
                    35695 => l.follow == 3,
                    35697 => l.follow == 4,
                    34006 => s.hide_drawings,
                    35012 => s.hide_others,
                    33576 => s.trade_mode,
                    33574 => s.trade_dom,
                    33745 => s.show_fills,
                    33869 => s.show_orders,
                    33944 => s.own_orders,
                    33564 => g.trade_side && s.trade_open && !self.side_off,
                    33753 => l.ratio > 0.0 && l.range == 2,
                    33959 => s.dom_columns,
                    33708 => s.dom_graph,
                    35576 => s.auto_trade,
                    35108 => c.replay.as_ref().is_some_and(|r| r.run),
                    33658 => c.detached,
                    33590 => c.max,
                    _ => LINK_IDS.iter().position(|x| *x == id).is_some_and(|k| s.link_what[k]) || PERIODS.iter().any(|p| p.0 == id && p.1 == s.kind.min(1) && if s.kind == 0 { p.2 == s.hist } else { s.bar_type == 0 && s.bar_set == p.3 }) || tools::by_id(id).is_some_and(|x| t(x.0)),
                }
            }
            _ => false,
        };
        (on, chk)
    }
    fn config(&self) -> usize {
        let t = if self.tool.is_empty() { "Line" } else { tools::config_of(&self.tool) };
        self.set.tool_cfg.get(t).copied().unwrap_or(0)
    }

    fn study_menu(&mut self, id: u32) {
        let Some((k, _, y)) = self.ctx_at else { return };
        let Some(c) = self.charts.get_mut(&k) else { return };
        let (n, j) = ((id - STUDY_MENU) as usize / 16, (id - STUDY_MENU) as usize % 16);
        let Some(px) = c.lay.geos.first().map(|g| (g.1.val(y as f32) / c.set.tick).round() * c.set.tick) else { return };
        let Some(z) = c.studies.get_mut(n).and_then(|s| s.inst.as_mut()) else { return };
        let Some(e) = z.menu().get(j).map(|e| e.0) else { return };
        z.choose(e, px);
        self.calc(k, false);
        self.study_orders(k);
    }
    pub fn chart_menu(&mut self, k: u32, x: i32, y: i32) {
        let c = &self.charts[&k];
        let m = sys::menu_popup();
        let on = tools::hit(c, x, y, sys::scale(c.win)).is_some();
        if let (true, false, Some(px)) = (c.set.trade_mode, on, self.price_at(k, y)) {
            let t = c.ticket;
            sys::menu_add(m, 0, &format!("{} at {}{}", t.qty, show(px as f64 * c.set.tick, c.set.format), if t.attach { ", with attached orders" } else { "" }), false, false);
            sys::menu_add(m, 0, "---", true, false);
        }
        let name = |id: u32| match id {
            33836 => "Edit/Download Data - Intraday Chart".to_string(),
            33606 => "Delete and Download Data".into(),
            _ => crate::orders::name(id).filter(|_| id < crate::orders::KEYS).map_or_else(|| label(id), |n| n.replace('&', "&&")),
        };
        let mut ids = if on { &self.set.draw_menu } else if c.set.trade_mode { &self.set.trade_menu } else { &self.set.shortcut_menu }.clone();
        if self.set.menu_sort > 0 { ids.retain(|i| *i > 0); }
        match self.set.menu_sort { 1 => ids.sort_by_key(|i| name(*i).replace('&', "").to_lowercase()), 2 => ids.sort_unstable(), _ => {} }
        for id in &ids {
            if *id == 0 { sys::menu_add(m, 0, "---", true, false); continue; }
            let (on, chk) = if *id < crate::orders::KEYS && crate::orders::name(*id).is_some() { (true, false) } else { self.state(*id) };
            sys::menu_add(m, *id, &name(*id), on, chk);
        }
        if c.set.flow {
            let top = sys::menu_popup();
            let mut group = top;
            for i in items().skip_while(|i| i.label != "Heatmap Indicators").skip(1).take_while(|i| i.depth > 1) {
                if i.id == 0 { group = sys::menu_popup(); sys::menu_sub(top, group, i.label); } else { sys::menu_add(group, i.id, i.label, true, self.state(i.id).1); }
            }
            sys::menu_sub(m, top, "Heatmap Indicators");
        }
        if !c.studies.is_empty() {
            let s = sys::menu_popup();
            for (n, st) in c.studies.iter().enumerate() { sys::menu_add(s, 20_000 + n as u32, &format!("{} (ID:{})", st.name().replace('&', "&&"), st.set.id), true, false); }
            sys::menu_sub(m, s, "Indicator Settings");
            let own: Vec<(u32, &String)> = c.studies.iter().enumerate().flat_map(|(n, st)| st.inst.iter().flat_map(|z| z.menu()).enumerate().map(move |(j, e)| (STUDY_MENU + n as u32 * 16 + j as u32, &e.1))).collect();
            if !own.is_empty() { sys::menu_add(m, 0, "---", true, false); }
            for (id, l) in own { sys::menu_add(m, id, l, true, false); }
        }
        if !c.is_tpo() && c.flow.is_none() && !c.s.is_empty() && c.lay.plot.has(x, y) {
            sys::menu_add(m, 0, "---", true, false);
            sys::menu_add(m, 59004, "Add Anchored Profile Here", true, false);
            if tools::anchor_at(c, x, y, sys::scale(c.win)).is_some() { sys::menu_add(m, 59005, "Remove Anchored Profile", true, false); }
        }
        if let Some((id, _)) = tools::hit(c, x, y, sys::scale(c.win)) {
            sys::menu_add(m, 0, "---", true, false);
            let d = c.drawings.iter().find(|d| d.id == id).unwrap();
            for (n, l, on) in [(23_000, "Drawing Properties", false), (23_001, "Delete Drawing", false), (23_002, "Lock Drawing", d.locked), (23_003, "Alert on Drawing", d.alert), (23_004, "Duplicate Drawing", false)] { sys::menu_add(m, n, l, true, on); }
        }
        if let Some(p) = c.lay.cols.as_ref().and_then(|q| prof::tpo_at(q, x as f32)).filter(|_| c.is_tpo()) {
            sys::menu_add(m, 0, "---", true, false);
            let st = &c.studies[c.study(prof::TPO).unwrap()];
            let marks = &st.set.marks;
            let start = st.out.tpo[p].p.start;
            let own = |f: &dyn Fn(&Mark) -> bool| marks.iter().any(f);
            for (id, l, on) in [
                (33894, "Letters/Blocks In Own Column", true), (34762, "Letters/Blocks In Own Column - All Profiles", true), (35997, "Letters/Blocks In Own Column And Standard Profile", true),
                (35998, "Letters/Blocks In Own Column And Standard Profile - All Profiles", true), (35999, "Reset All Profiles To Default Display Style", own(&|m| matches!(m, Mark::Style(..)))), (33886, "Split Profile Here (<>)", st.out.tpo[p].style > 0),
                (33887, "Merge With Prior Profile (<<)", p > 0), (33888, "Merge With Next Profile (>>)", p + 1 < st.out.tpo.len()), (35627, "Merge Profile Begin", true), (35628, "Merge Profile End", self.merge_from.is_some()),
                (33889, "Undo This Profile Split", own(&|m| *m == Mark::Split(start))), (33890, "Undo All Merges In This Profile", self.merges_in(c, p).len() > 0), (34241, "Remove Leftmost Merge In Profile", self.merges_in(c, p).len() > 0),
                (34242, "Remove Rightmost Merge In Profile", self.merges_in(c, p).len() > 0), (33891, "Undo All Splits For This Chart", own(&|m| matches!(m, Mark::Split(_)))), (33892, "Undo All Merges For This Chart", own(&|m| matches!(m, Mark::Merge(_)))),
                (33895, "Reset TPO Chart", true), (35570, "Exclude Evening Session Profiles", true), (35784, "Sub Period Style - Block/Letters", true), (35785, "Chart Values On/Off", true),
            ] { sys::menu_add(m, id, l, on, false); }
        }
        let (sx, sy) = sys::to_screen(c.win, x, y);
        sys::track(c.win, m, sx, sy);
    }
    fn merges_in(&self, c: &Chart, p: usize) -> Vec<Nanos> {
        let st = &c.studies[c.study(prof::TPO).unwrap()];
        let r = &st.out.tpo[p].p.bars;
        let (a, b) = (c.s.bars[r.start].ts, c.s.bars[r.end - 1].ts);
        let mut v: Vec<Nanos> = st.set.marks.iter().filter_map(|m| match m { Mark::Merge(t) if *t > a && *t <= b => Some(*t), _ => None }).collect();
        v.sort_unstable();
        v
    }
    fn tpo_cmd(&mut self, id: u32) {
        let Some((k, x, _)) = self.ctx_at else { return };
        let Some(c) = self.charts.get(&k) else { return };
        let Some(si) = c.study(prof::TPO) else { return };
        let Some(p) = c.lay.cols.as_ref().and_then(|q| prof::tpo_at(q, x as f32)) else { return };
        let tp = &c.studies[si].out.tpo;
        let start = tp[p].p.start;
        let next = tp.get(p + 1).map(|t| t.p.start);
        let inside = self.merges_in(c, p);
        let cols = c.lay.cols.as_ref().unwrap();
        let sub = ((x as f32 - cols.x[p].0) / cols.letter).floor().max(0.0) as usize;
        let split = tp[p].p.subs.get(sub).map(|s| s.letter).and_then(|l| { let i = c.studies[si].ins(); let secs = (i.v(5) * if i.pick(110) == 1 { 1.0 } else { 60.0 }) as i64; Some(start + l as i64 * secs * 1_000_000_000) });
        let from = self.merge_from;
        let between: Vec<Nanos> = from.map_or(vec![], |f| tp.iter().map(|t| t.p.start).filter(|t| *t > f.min(start) && *t <= f.max(start)).collect());
        let c = self.charts.get_mut(&k).unwrap();
        let no = |n: u32| c.studies[si].def.inputs.iter().position(|i| i.no == n).unwrap();
        let (i127, i109, i19, i113) = (no(127), no(109), no(19), no(113));
        let set = &mut c.studies[si].set;
        let style = |set: &mut StudySet, v: u8| { set.marks.retain(|m| !matches!(m, Mark::Style(t, _) if *t == start)); set.marks.push(Mark::Style(start, v)); };
        match id {
            33894 => style(set, 1),
            35997 => style(set, 2),
            34762 | 35998 => { set.marks.retain(|m| !matches!(m, Mark::Style(..))); set.inputs[i127] = if id == 34762 { 1.0 } else { 2.0 }; }
            35999 => { set.marks.retain(|m| !matches!(m, Mark::Style(..))); set.inputs[i127] = 0.0; }
            33886 => set.marks.extend(split.filter(|t| *t > start).map(Mark::Split)),
            33887 => set.marks.push(Mark::Merge(start)),
            33888 => set.marks.extend(next.map(Mark::Merge)),
            35627 => { self.merge_from = Some(start); return; }
            35628 => { set.marks.extend(between.into_iter().map(Mark::Merge)); self.merge_from = None; }
            33889 => set.marks.retain(|m| *m != Mark::Split(start)),
            33890 => set.marks.retain(|m| !matches!(m, Mark::Merge(t) if inside.contains(t))),
            34241 => { let t = inside.first().copied(); set.marks.retain(|m| Some(*m) != t.map(Mark::Merge)); }
            34242 => { let t = inside.last().copied(); set.marks.retain(|m| Some(*m) != t.map(Mark::Merge)); }
            33891 => set.marks.retain(|m| !matches!(m, Mark::Split(_))),
            33892 => set.marks.retain(|m| !matches!(m, Mark::Merge(_))),
            33895 => { set.marks.clear(); set.inputs[i127] = 0.0; }
            35570 => set.inputs[i109] = 1.0 - set.inputs[i109],
            35784 => set.inputs[i19] = if set.inputs[i19] == 1.0 { 0.0 } else { 1.0 },
            35785 => set.inputs[i113] = if set.inputs[i113] == 0.0 { 2.0 } else { 0.0 },
            _ => {}
        }
        self.calc(k, true);
    }

    pub fn set_period(&mut self, k: u32, kind: usize, ty: usize, set: &str, hist: usize) {
        let l = self.charts[&k].set.link;
        let lead = self.leads(k);
        let v: Vec<u32> = self.charts.values().filter(|c| c.key == k || lead && l > 0 && c.set.link == l && c.set.link_what[1]).map(|c| c.key).collect();
        for k in v {
            let c = self.charts.get_mut(&k).unwrap();
            let old = c.set.period();
            if c.set.kind == 2 && kind == 0 && hist < 4 {
                (c.set.bar_type, c.set.bar_set) = (if hist < 2 { 0 } else { 16 }, ["1-0-0", "7-0-0", "1", "3"][hist].into());
            } else { (c.set.kind, c.set.bar_type, c.set.bar_set, c.set.hist, c.set.hist_days) = (if c.set.kind == 2 { 2 } else { kind }, ty, set.into(), hist, 1.0); }
            c.set.draw = af_chart::bars::fit_draw(c.set.bars(), c.set.draw);
            c.set.fit_days(old);
            if self.set.reset_period { c.look.plain(&self.set); }
            c.look.off = 0;
            self.load(k);
        }
    }
    pub fn set_symbol(&mut self, k: u32, sym: &str, desc: &str, tick: f64) {
        let own = self.data.resolve(sym);
        let sym = own.as_deref().unwrap_or(sym);
        let l = self.charts[&k].set.link;
        let lead = self.leads(k);
        let v: Vec<u32> = self.charts.values().filter(|c| c.key == k || lead && l > 0 && c.set.link == l && c.set.link_what[0]).map(|c| c.key).collect();
        for k in v {
            let home = crate::multi::home(sym);
            let (s, i, unit) = (self.set.symbol(&home).cloned(), self.data.info(sym), self.unit(sym));
            let (tick, desc) = (if tick > 0.0 { tick } else { i.as_ref().map_or(0.0, |i| i.tick_size) }, if desc.is_empty() { i.as_ref().map_or(desc, |i| &i.description) } else { desc });
            let was = self.set.symbol(&crate::multi::home(&self.charts[&k].set.symbol)).cloned();
            let c = self.charts.get_mut(&k).unwrap();
            c.set.vol_unit = unit;
            let coin = af_free::is_coin(&home);
            if coin != (c.set.vap_mult == 0.0) { (c.set.vap_mult, c.set.weekend) = if coin { (0.0, 1) } else { (1.0, 0) }; }
            c.set.symbol = sym.into();
            c.set.desc = crate::futures::dated(&home, if desc.is_empty() { s.as_ref().map_or("", |s| s.desc.as_str()) } else { desc }, now().div_euclid(DAY));
            if c.set.clear_trade_sym { c.set.trade_symbol.clear(); }
            if (c.set.auto_tick || c.set.tick <= 0.0) && !c.set.keep_look {
                c.set.tick = if tick > 0.0 { tick } else { s.as_ref().map_or(0.01, |s| s.tick) };
                c.set.format = s.as_ref().map_or(format_for(c.set.tick), |s| s.format);
                c.set.tick_value = s.as_ref().map_or(if coin { c.set.tick } else { i.as_ref().map_or(1.0, |i| i.tick_size * i.point_value) }, |s| s.tick_value);
            }
            if !c.set.keep_look {
                let s = s.unwrap_or_default();
                s.dress(&mut c.set, was.as_ref());
                if s.qty > 0.0 { c.ticket.qty = s.qty; }
            }
            (c.flow, c.reach) = (None, 0.0);
            if c.set.reset_scale { c.look.range = 0; }
            if self.set.reset_symbol { c.look.plain(&self.set); }
            c.look.off = 0;
            self.load(k);
        }
        self.release();
        self.redraw_all();
    }
    fn unit(&self, sym: &str) -> f64 {
        if crate::calc::is(sym) { return 1.0; }
        if let Some(i) = self.data.info(sym) { return i.unit; }
        let worth = |s: &str| self.set.symbol(s).filter(|x| x.tick > 0.0).map(|x| x.tick_value / x.tick);
        let v = crate::multi::parts(sym).unwrap_or_default();
        let all: Vec<f64> = v.iter().filter_map(|s| worth(s)).collect();
        match v.first().and_then(|s| worth(s)) { Some(w) if w > 0.0 => all.iter().map(|x| x / w).fold(1.0, f64::min).max(1e-3), _ => 1.0 }
    }
    pub fn open_chart(&mut self, sym: &str, desc: &str, tick: f64, kind: usize) -> u32 {
        let own = self.data.resolve(sym);
        let sym = own.as_deref().unwrap_or(sym);
        let mut f = ChartFile::default();
        self.keep_last();
        let mut look = self.set.last_look.clone();
        look.remove("view");
        wear(&look, &mut f.set, &mut f.look);
        if self.set.new_spacing > 0.0 { f.look.spacing = self.set.new_spacing as f32; }
        f.look.fill = self.set.new_fill as i32;
        let home = crate::multi::home(sym);
        let (s, i) = (self.set.symbol(&home).cloned(), self.data.info(sym));
        let (tick, desc) = (if tick > 0.0 { tick } else { i.as_ref().map_or(0.0, |i| i.tick_size) }, if desc.is_empty() { i.as_ref().map_or(desc, |i| &i.description) } else { desc });
        f.set.vol_unit = self.unit(sym);
        if af_free::is_coin(&home) { (f.set.vap_mult, f.set.weekend) = (0.0, 1); }
        f.set.symbol = sym.into();
        f.set.kind = kind;
        (f.set.days, f.set.bar_type, f.set.bar_set, f.set.draw) = (self.set.new_days, self.set.new_type, self.set.new_bars.clone(), self.set.new_draw);
        f.set.draw = af_chart::bars::fit_draw(f.set.bars(), f.set.draw);
        if home.ends_with("-ECB") { f.set.draw = 4; }
        if kind == 0 { f.set.days = 9860.0; }
        f.set.cont = (crate::futures::parse(&home).is_some() && !af_free::is_free(&home)) as usize;
        f.set.desc = crate::futures::dated(&home, if desc.is_empty() { s.as_ref().map_or("", |s| s.desc.as_str()) } else { desc }, now().div_euclid(DAY));
        f.set.tick = if tick > 0.0 { tick } else { s.as_ref().map_or(0.01, |s| s.tick) };
        f.set.format = s.as_ref().map_or(format_for(f.set.tick), |s| s.format);
        f.set.tick_value = s.as_ref().map_or(if af_free::is_coin(&home) { f.set.tick } else { i.as_ref().map_or(1.0, |i| i.tick_size * i.point_value) }, |s| s.tick_value);
        if let Some(s) = &s { s.dress(&mut f.set, None); if s.qty > 0.0 { f.ticket.qty = s.qty; } }
        let k = self.add_chart(f);
        if !self.set.default_collection.is_empty() { let n = self.set.default_collection.clone(); self.add_collection(k, &n, false); }
        k
    }
    pub fn add_collection(&mut self, k: u32, name: &str, clean: bool) {
        let v: Vec<StudySet> = match collection_path(name).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()) { Some(v) => v, None => return self.say(format!("Indicator Collection {name} could not be read")) };
        let c = self.charts.get_mut(&k).unwrap();
        if clean { c.studies.clear(); }
        let base = c.next_id() - 1;
        let mut missing = vec![];
        for mut s in v { let d = s.def.clone(); s.id += base; if s.based_on > 0 { s.based_on += base; } match self.lib.open(s) { Some(mut s) => { shift_ids(&s.def.inputs, &mut s.set, base); c.studies.push(s) } None => missing.push(d) } }
        if missing.is_empty() { self.say(format!("Added Indicator Collection {name}")); } else { self.say(format!("Added Indicator Collection {name}; not installed: {}", missing.join(", "))); }
        self.after_studies(k);
    }
    pub fn add_anchored(&mut self, k: u32, ts: Nanos) {
        let Some(id) = self.add_study(k, prof::ANCHOR) else { return };
        let c = self.charts.get_mut(&k).unwrap();
        if c.s.is_empty() { return; }
        let i = c.index_of(ts).round().clamp(0.0, c.s.len() as f64 - 1.0) as usize;
        if let Some(s) = c.studies.iter_mut().find(|s| s.set.id == id) { prof::anchor(s, &c.s, i); }
        c.profiles();
        self.redraw(k);
    }
    pub fn after_studies(&mut self, k: u32) {
        let c = self.charts.get_mut(&k).unwrap();
        for s in &mut c.studies { s.apply(); }
        c.look.off = 0;
        if c.period() != c.s.period || crate::built::main(c).is_some() != c.base.is_some() { self.load(k); } else { self.calc(k, true); }
        let l = self.charts[&k].set.link;
        if l > 0 && self.charts[&k].set.link_what[4] && self.leads(k) {
            let v: Vec<StudySet> = self.charts[&k].studies.iter().map(|s| s.set.clone()).collect();
            for q in self.charts.values().filter(|c| c.key != k && c.set.link == l).map(|c| c.key).collect::<Vec<_>>() { let c = self.charts.get_mut(&q).unwrap(); c.studies = v.iter().filter_map(|s| self.lib.open(s.clone())).collect(); if c.period() != c.s.period { self.load(q); } else { self.calc(q, true); } }
        }
        self.redraw_all();
    }

    pub fn heat_press(&mut self, k: u32, id: u32, what: u32) {
        let Some(c) = self.charts.get_mut(&k) else { return };
        let sym = c.trade_symbol();
        let Some(st) = c.studies.iter_mut().find(|s| s.set.id == id) else { return };
        let i = st.ins();
        let (qty, on, plus) = (i.v(93).clamp(1.0, 1e6) as u32, i.yes(95), i.v(96) as i64);
        let parts = if on { crate::gauge::brackets(i.text(94), qty) } else { vec![] };
        if let Some((no, v)) = match what { 9 => Some((93, (qty as f64 - 1.0).max(1.0))), 10 => Some((93, qty as f64 + 1.0)), 11 => Some((95, !on as i32 as f64)), _ => None } {
            if let Some(n) = st.def.inputs.iter().position(|i| i.no == no) { st.set.inputs[n] = v; }
            return;
        }
        let best = { let m = self.market(k); m.0.zip(m.1) };
        let order = match (what, best) { (1, _) => (Side::Buy, OrderKind::Market), (2, _) => (Side::Sell, OrderKind::Market), (3, Some(b)) => (Side::Buy, OrderKind::Limit(b.0)), (4, Some(b)) => (Side::Sell, OrderKind::Limit(b.1)), _ => (Side::Buy, OrderKind::Stop(0)) };
        match what {
            5 => self.trade.flatten(&sym),
            6 => self.work(crate::orders::Work::CancelAll(sym)),
            7 => self.work(crate::orders::Work::Even(sym, plus)),
            8 => {
                let mut att = Attach::default();
                for (l, (target, stop, n)) in att.legs.iter_mut().zip(&parts) { *l = (*n, *target, *stop); }
                self.reverse(&sym, att);
            }
            1..=4 if order.1 != OrderKind::Stop(0) => {
                let one = |qty: u32, att: Attach| crate::orders::Send { chart: k, side: order.0, qty, kind: order.1.clone(), att, x: Default::default() };
                let v: Vec<_> = if parts.is_empty() { vec![one(qty, Attach::default())] } else { parts.iter().map(|(t, s, q)| one(*q, Attach::one(*t, *s))).collect() };
                self.send(v, false);
            }
            _ => self.say("There is no market yet"),
        }
        self.redraw_all();
    }
    fn snapshot(&mut self, win: sys::Hwnd) -> af_ui::Canvas {
        if let Some(f) = self.charts.values_mut().find(|c| c.win == win).and_then(|c| c.flow.as_mut()) { f.want = true; f.touch(); self.frames(); }
        if let Some(p) = self.charts.values_mut().find(|c| c.win == win).and_then(|c| c.flow.as_mut()).and_then(|f| f.shot.take()) { return p; }
        sys::capture(win)
    }
    pub fn save_image(&mut self, win: sys::Hwnd, name: &str, header: bool) {
        let dir = PathBuf::from(&self.set.image_dir);
        let _ = std::fs::create_dir_all(&dir);
        let t = sys::local_time();
        let p = dir.join(format!("{}_{:04}-{:02}-{:02}_{:02}_{:02}_{:02}.png", store::file_stem(name), t[0], t[1], t[2], t[3], t[4], t[5]));
        let (lay, s) = self.charts.values().find(|c| c.win == win).map_or((Default::default(), 1.0), |c| (c.lay.btns, sys::scale(win)));
        let top = if header || lay.w == 0 { 0 } else { lay.b() + (3.0 * s) as i32 };
        let r = std::fs::write(&p, self.snapshot(win).png_from(top));
        self.say(match r { Ok(()) => format!("Saved {}", p.display()), Err(e) => format!("{}: {e}", p.display()) });
    }

    fn backup(&self) -> std::io::Result<String> {
        let (y, m, d) = store::civil(now().div_euclid(DAY));
        let to = (1..).map(|n| self.root.join("Backups").join(format!("{y:04}-{m:02}-{d:02}{}", if n > 1 { format!(" {n}") } else { String::new() }))).find(|p| !p.exists()).unwrap();
        std::fs::create_dir_all(&to)?;
        for f in std::fs::read_dir(&self.root)?.flatten().filter(|f| f.path().is_file()) {
            let ok = f.path().extension().and_then(|e| e.to_str()).is_some_and(|e| ["afc", "afs", "json", "txt"].contains(&e.to_lowercase().as_str()));
            if ok { std::fs::copy(f.path(), to.join(f.file_name()))?; }
        }
        Ok(to.display().to_string())
    }
    fn new_instance(&self) -> Result<String, String> {
        let n = (2..30).map(|n| format!("Instance{n}")).find(|n| { let d = self.home.join(n); d != self.root && (!d.exists() || crate::hold(&d).is_ok()) }).ok_or("too many are running")?;
        let d = self.home.join(&n);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        if !d.join(FILE).exists() {
            Settings { connect_on_start: false, open_on_start: false, start_files: vec![], recent: vec![], main: None, data_dir: Settings::default().data_dir, ..self.set.clone() }.save(&d).map_err(|e| e.to_string())?;
        }
        std::env::current_exe().and_then(|p| std::process::Command::new(p).args(["--folder", &n]).spawn()).map_err(|e| e.to_string())?;
        Ok(n)
    }
    pub fn exit(&mut self) {
        if std::mem::replace(&mut self.quitting, true) { return; }
        let open: Vec<&str> = (0..self.books.len()).filter(|k| self.changed(*k)).map(|k| self.books[k].name.as_str()).chain(self.dlgs.values().filter_map(|d| d.0.unsaved())).collect();
        sys::choose(self.main, 0, "Arcticfox Trading", &exit_text(&open));
    }
    pub fn leave(&mut self, save: Option<bool>) {
        self.quitting = false;
        // Taken at once: whatever stops the saving also stops the restart.
        let setup = self.updates.restart.take();
        let Some(save) = save else { return };
        if save {
            for w in self.dlgs.iter().filter(|d| d.1 .0.unsaved().is_some()).map(|d| *d.0).collect::<Vec<_>>() { if !self.save_dlg(w) { return; } }
            for k in 0..self.books.len() { if self.changed(k) && !self.save_book(k, None) { return; } }
        } else {
            for k in 0..self.books.len() { self.keep_looks(k); }
        }
        self.finish();
        sys::destroy(self.main);
        self.data.wait();
        for u in &mut self.usage { u.wait(); }
        if let Some(Err(e)) = setup.map(|s| crate::update::run(&s)) { sys::alert("Arcticfox Trading", &format!("The update could not be started: {e}")); }
    }
    pub fn end(&mut self) {
        for k in 0..self.books.len() { if self.changed(k) { self.save_book(k, None); } }
        for d in self.dlgs.values_mut() {
            let open = d.0.unsaved().is_some();
            if let (true, Dlg::Sheet(s)) = (open, &mut d.0) { let _ = s.save(None); }
        }
        self.finish();
        self.data.wait();
        for u in &mut self.usage { u.wait(); }
    }
    fn keep_looks(&mut self, k: usize) {
        let b = &self.books[k];
        let Some(p) = b.path.as_ref().map(|p| p.to_string_lossy().into_owned()) else { return };
        let v = new_looks(&serde_json::from_str(&b.saved).unwrap_or_default(), &self.book_file(k));
        if v.is_empty() { self.set.looks.remove(&p); } else { self.set.looks.insert(p, v); }
    }
    pub fn keep_last(&mut self) {
        if let Some(c) = self.active().and_then(|k| self.charts.get(&k)) { self.set.last_look = look_of(&c.set, &c.look); }
    }
    fn finish(&mut self) {
        self.keep_last();
        let r = sys::normal_rect(self.main);
        self.set.main = Some([r.x, r.y, r.w, r.h, sys::is_max(self.main) as i32]);
        self.save_settings();
        self.save_account();
        self.data.disconnect();
        for k in self.charts.keys().copied().collect::<Vec<_>>() { let s = self.charts[&k].set.symbol.clone(); self.data.sync(&s); }
        self.data.job(Job::Flush(true));
        for u in &mut self.usage { u.end(); }
    }
    pub fn answer(&mut self, tag: u64, yes: bool) {
        let (who, tag) = ((tag >> 8) as u32, tag & 255);
        let book = self.books.iter().position(|b| b.id == who);
        match tag {
            1 => if let Some(k) = book {
                if yes && !self.save_book(k, None) { return; }
                if !yes { self.keep_looks(k); }
                self.cur = k;
                self.close_book(false);
            },
            3 if yes => if let Some(c) = self.charts.get(&who) {
                let (sym, tick, from, days) = (c.set.symbol.clone(), c.set.tick, c.from(), c.set.kind == 0);
                self.data.forget(&sym);
                self.data.job(Job::Delete { sym: sym.clone(), tick, from: i64::MIN, to: i64::MAX, days });
                self.data.ask(&sym, tick, if days { Hist::D1 } else { Hist::M1 }, from, i64::MAX, true);
                self.say(format!("{sym} | Data deleted; {}", if self.data.svc(&sym).is_some() { "downloading it again" } else { "it is downloaded again when the data feed is connected" }));
            },
            4 if yes => { self.use_account(who == 1); self.trade.clear(); if who != 1 { self.save_account(); } self.say(format!("Simulated orders, fills and positions of {} cleared", self.trade.name())); self.redraw_all(); }
            7 => {
                let (v, oco, replay) = std::mem::take(&mut self.pending);
                if yes && v.iter().any(|o| self.charts.get(&o.chart).is_some_and(|c| c.replay.is_some() != replay)) { self.say("The order was not entered: a replay of the chart began or ended since the question"); } else if yes { self.enter(v, oco); }
            }
            12 => if let Some(group) = self.group.take() {
                for k in (0..self.books.len()).filter(|k| self.changed(*k)).collect::<Vec<_>>() {
                    if !yes { self.keep_looks(k); } else if !self.save_book(k, None) { return; }
                }
                self.swap_books(group);
            },
            11 => if let Some((replay, w)) = self.doubt.take().filter(|_| yes) { self.use_account(replay); self.work_now(w); },
            8 if yes => {
                let n = std::mem::take(&mut self.doomed);
                self.set.templates.retain(|t| t.name != n);
                if self.set.template == n { let t = self.templates()[0].clone(); self.use_template(&t); } else { self.save_settings(); }
                self.redraw_dlg(|_| true);
            }
            9 if yes => if let Some(p) = collection_path(&self.doomed) {
                let r = std::fs::remove_file(p);
                self.say(match r { Ok(()) => format!("Deleted Indicator Collection {}", self.doomed), Err(e) => e.to_string() });
                self.redraw_dlg(|_| true);
            },
            _ => {}
        }
    }
    pub fn files(&mut self, tag: u64, v: Vec<PathBuf>) {
        let Some(p) = v.first().cloned() else { return };
        let (who, tag) = ((tag >> 8) as u32, tag & 255);
        if tag == 1 { for f in v { self.open_book(f); } return; }
        if tag == 10 && !self.set.group_closes { for p in v { self.open_book(p); } return; }
        if tag == 10 { self.group = Some(v); return self.open_group(); }
        if tag == 2 { if let Some(k) = self.books.iter().position(|b| b.id == who) { self.save_book(k, Some(p)); } return; }
        if tag == 8 { return self.open_sheet(p); }
        if matches!(tag, 11 | 12) { return self.symbol_list(tag == 11, &p); }
        let Some(k) = self.charts.contains_key(&who).then_some(who) else { return };
        let (sym, tick, unit) = { let s = &self.charts[&k].set; (s.symbol.clone(), s.tick, s.vol_unit) };
        match tag {
            3 | 7 => { self.say(format!("{sym} | Importing {}", p.display())); self.data.sync(&sym); self.data.job(Job::Import { sym, tick, unit, path: p, join: tag == 7 }); }
            4 => { self.data.sync(&sym); self.data.job(Job::Export { sym, tick, unit, path: p, open: None }); }
            5 | 6 => {
                let c = &self.charts[&k];
                let mut o = String::from("Date, Time, Open, High, Low, Last, Volume, NumberOfTrades, BidVolume, AskVolume");
                let subs: Vec<(usize, usize)> = if tag == 6 { c.studies.iter().enumerate().flat_map(|(i, s)| (0..s.def.subs.len()).map(move |j| (i, j))).collect() } else { vec![] };
                for (i, j) in &subs { o += &format!(", {} {}", c.studies[*i].name().replace(',', " "), c.studies[*i].def.subs[*j].1.replace(',', " ")); }
                for (n, b) in c.s.bars.iter().enumerate() { o += "\n"; o += &crate::data::text_row(&af_core::Bar { ts: c.s.local(n) * 1_000_000_000 + b.ts.rem_euclid(1_000_000_000), ..b.clone() }, tick, unit); for (i, j) in &subs { o += &format!(", {}", c.studies[*i].arr(*j).get(n).copied().filter(|v| v.is_finite()).map_or(String::new(), af_ui::ui::num_text)); } }
                let r = std::fs::write(&p, o);
                self.say(match r { Ok(()) => format!("Exported {} bars to {}", self.charts[&k].s.len(), p.display()), Err(e) => format!("{}: {e}", p.display()) });
            }
            _ => {}
        }
    }

    pub fn scan_step(&mut self) {
        let Some(mut x) = self.scan.take() else { return };
        let Some(c) = self.charts.get(&x.key) else { return self.test_over() };
        if !c.loaded || self.data.fetches(|s| c.uses(s)) || self.reload.keys().any(|s| c.uses(s)) { x.busy = now(); }
        if x.at > 0 && (now() - x.busy < 1_000_000_000 || self.tests.len() > 1) { self.scan = Some(x); return; }
        let list = c.set.watch.clone();
        if let Some(s) = x.at.checked_sub(1).and_then(|i| list.get(i)) {
            if x.test.is_some() {
                if c.s.len() > 2 && !c.set.flow { self.tests.insert(0, crate::backtest::Run::new(c, &self.charts, &self.lib, &self.set, None)); }
            } else if let Ok(e) = crate::formula::parse(&c.set.alert.formula) {
                let v = c.eval(&e, None, false, self.data.hubs.get(&c.set.symbol));
                if v.is_finite() && v != 0.0 { x.hits.push(s.clone()); }
            }
        }
        if x.at >= list.len() && x.again { x.at = 0; }
        if let Some(s) = list.get(x.at) {
            self.set_symbol(x.key, s, "", 0.0);
            (x.at, x.busy) = (x.at + 1, now());
            self.scan = Some(x);
        } else if x.test.is_some() {
            self.scan = Some(x);
            self.scan_stop();
        } else {
            let t = if x.hits.is_empty() { "Scan finished: no symbol fits the alert condition of the chart".to_string() } else { format!("Scan finished: {}", x.hits.join(", ")) };
            self.say(t.clone());
            self.open_dlg(Dlg::Message("Scan Result".into(), t));
        }
    }
    pub fn scan_stop(&mut self) {
        let Some(Scan { key, test: Some(s), .. }) = self.scan.take() else { return };
        if self.charts.contains_key(&key) { self.set_symbol(key, &s, "", 0.0); }
        if self.tests.is_empty() && self.reports.is_empty() { self.say("There are no bars to test"); }
        self.test_over();
    }
    pub fn scans(&self, k: u32) -> bool {
        self.scan.as_ref().is_some_and(|x| x.key == k)
    }
    pub fn duplicate_to(&mut self, k: u32, book: Option<usize>) {
        let Some(c) = self.charts.get(&k) else { return };
        let mut f = c.file();
        (f.num, f.detached) = (0, false);
        match book { Some(b) => self.show_book(b), None => { self.new_book(); } }
        self.add_chart(f);
    }
    fn swap_books(&mut self, group: Vec<PathBuf>) {
        while !self.books.is_empty() { self.cur = 0; self.close_book(false); }
        for p in group { self.open_book(p); }
    }
    pub fn open_group(&mut self) {
        let Some(group) = self.group.take() else { return };
        let open: Vec<&str> = (0..self.books.len()).filter(|k| self.changed(*k)).map(|k| self.books[k].name.as_str()).collect();
        if !open.is_empty() {
            sys::choose(self.main, 12, "Arcticfox Trading", &format!("Save changes before closing all chartbooks?\n\n{}\n\nNo closes them without saving. Cancel keeps all of them open.", open.join("\n")));
            self.group = Some(group);
            return;
        }
        self.swap_books(group);
    }
    fn data_symbols(&self, daily: bool) -> Vec<String> {
        let ext = if daily { "afd" } else { "aft" };
        let mut v: Vec<String> = std::fs::read_dir(&self.set.data_dir).into_iter().flatten().flatten().filter_map(|e| { let p = e.path(); (p.extension()? == ext).then(|| p.file_stem().unwrap().to_string_lossy().into_owned()) }).collect();
        v.retain(|s| !s.starts_with('_'));
        v.sort();
        v
    }
    fn step_symbol(&mut self, d: i32) {
        let Some(k) = self.active() else { return };
        let c = &self.charts[&k];
        let v: Vec<String> = if c.set.watch_only && !c.set.watch.is_empty() { c.set.watch.clone() } else { self.data_symbols(c.set.kind == 0) };
        if v.is_empty() { return; }
        let i = v.iter().position(|s| *s == c.set.symbol).map_or(0, |i| (i as i32 + d).rem_euclid(v.len() as i32) as usize);
        let s = v[i].clone();
        self.set_symbol(k, &s, "", 0.0);
    }

    pub fn cmd(&mut self, id: u32) {
        let act = self.active();
        self.account(act);
        if !self.state(id).0 && !(20_000..25_000).contains(&id) { return; }
        for u in &mut self.usage { u.feature(id); }
        if let Some((t, _)) = tools::by_id(id) {
            self.tool = t.into();
            self.mode = Mode::Pointer;
            for c in self.charts.values_mut() { c.view.pts.clear(); }
            return self.redraw_all();
        }
        let k = act.unwrap_or(0);
        macro_rules! set { (|$c:ident| $e:expr) => { if let Some($c) = self.charts.get_mut(&k) { $e; let q = $c.key; self.redraw(q); } }; }
        match id {
            32779 | 32929 | 33142 => {
                let s = act.and_then(|k| self.charts.get(&k)).map(|c| c.set.symbol.clone()).unwrap_or_default();
                let d = match id { 32779 => Dlg::open_as(1, s, self.data_symbols(true)), 32929 => Dlg::open_as(4, s, self.data_symbols(false)), _ => Dlg::find(s) };
                self.open_dlg(d);
            }
            35573 | 33857 => { let (s, d, t) = act.map_or((String::new(), String::new(), 0.0), |k| { let c = &self.charts[&k]; (c.set.symbol.clone(), c.set.desc.clone(), c.set.tick) }); if s.is_empty() { let v = self.data_symbols(false); self.open_dlg(Dlg::open_as(2, s, v)); } else { let k = self.open_chart(&s, &d, t, 1); let c = self.charts.get_mut(&k).unwrap(); (c.set.trade_dom, c.set.trade_mode, c.set.dom_width) = (true, true, 160.0); self.redraw(k); } }
            32999 => self.close_chart(k),
            32778 => { self.new_book(); }
            32817 => sys::file_dialog(self.main, 1, false, "Open Chartbook", "Chartbooks|*.afc|All Files|*.*", &self.root, "", true),
            35692 => sys::file_dialog(self.main, 10, false, if self.set.group_closes { "Open Chartbook Group: all open chartbooks are closed" } else { "Open Chartbook Group" }, "Chartbooks|*.afc|All Files|*.*", &self.root, "", true),
            32784 => self.close_book(true),
            33595 => { self.group = Some(vec![]); self.open_group(); }
            32803 | 34233 | 34300 => self.new_sheet(id),
            32812 => sys::file_dialog(self.main, 8, false, "Open Spreadsheet", "Spreadsheets|*.afs;*.csv;*.txt|All Files|*.*", &self.root, "", false),
            33538 => self.open_dlg(Dlg::Tns(k, 0.0)),
            33810 => self.open_dlg(Dlg::Depth(k)),
            32869 => { let c = self.cur; self.save_book(c, None); }
            32782 => if let Some(b) = self.books.get(self.cur) { sys::file_dialog(self.main, 2 | (b.id as u64) << 8, true, "Save Chartbook As", "Chartbooks|*.afc", &self.root, &format!("{}.afc", b.name), false); }
            32870 => { for k in 0..self.books.len() { self.save_book(k, None); } }
            32793 => self.open_grid(Target::Service, 0),
            32785 => self.connect(),
            32786 => self.disconnect(),
            59001 => { let on = !self.charts[&k].set.flow; self.show_flow(k, on); }
            59100..=59299 => if let Some(def) = heat_of(id) {
                let c = self.charts.get_mut(&k).unwrap();
                let n = c.studies.len();
                c.studies.retain(|s| s.def.id != def);
                if c.studies.len() != n { return self.after_studies(k); }
                if self.add_study(k, &def).is_some() && !self.charts[&k].set.flow { self.show_flow(k, true); }
            }
            59015 => self.open_dlg(Dlg::Find(crate::dlg::Find { join: true, ..Default::default() })),
            35698 => {
                if self.data.conn.is_none() { return self.say("Connect to the data feed (F11) first: the service says how it writes the symbols"); }
                let v: Vec<(u32, String, String)> = self.charts.values().filter(|c| c.ghost.is_none() && c.replay.is_none()).filter_map(|c| Some((c.key, c.set.symbol.clone(), self.data.resolve(&c.set.symbol)?))).filter(|x| x.1 != x.2).collect();
                for (k, old, new) in &v { self.set_symbol(*k, new, "", 0.0); self.note(format!("{old} is {new} at this service")); }
                self.say(format!("{} chart symbols translated to the current service", v.len()));
            }
            59007 => { self.flip(|s| s.tool_bar ^= true); self.layout(); }
            59006 => self.open_dlg(Dlg::Look(Default::default())),
            59070..=59079 => { self.set.term_look = (id as usize - 59070).min(crate::term::LOOKS.len() - 1); self.save_settings(); self.open_term(); self.redraw_dlg(|_| true); }
            59100..=59399 => if let Some(x) = self.templates().get(id as usize - 59100) { self.use_template(x); },
            59004 => if let Some((k, x, _)) = self.ctx_at { let c = &self.charts[&k]; let t = c.lay.geos.first().map(|g| c.time_at(g.1.bar(x as f32))); if let Some(t) = t { self.add_anchored(k, t); } }
            59005 => if let Some((k, x, y)) = self.ctx_at { let c = self.charts.get_mut(&k).unwrap(); if let Some(n) = tools::anchor_at(c, x, y, sys::scale(c.win)) { c.studies.remove(n); self.redraw(k); } }
            59002 => { let c = self.charts.get_mut(&k).unwrap(); c.set.heat ^= true; let (on, s) = (c.set.heat, c.set.symbol.clone()); if on { self.load_heat(&s); } self.redraw(k); }
            35007 => { let r = self.new_instance(); self.say(match r { Ok(n) => format!("Started {n}. It has its own settings and data, and is not connected: a Rithmic login works in one program at a time"), Err(e) => format!("A new instance could not start: {e}") }); }
            35608 => self.open_dlg(Dlg::Summary),
            57607 => { let p = std::env::temp_dir().join("arcticfox-print.png"); let w = self.charts[&k].win; if std::fs::write(&p, { let mut c = self.snapshot(w); if self.set.print_bw { black_white(c.pixels(), self.set.gfx_of(&self.charts[&k].set).background); } c.png() }).is_ok() { sys::shell("print", &p.to_string_lossy(), ""); } }
            21210..=21229 => if let Some(f) = self.set.recent.get(id as usize - 21210) { let f = PathBuf::from(f); self.open_book(f); },
            32900 => for f in self.set.recent.clone().into_iter().rev() { if Path::new(&f).exists() { self.open_book(f.into()); } },
            32937 => { self.set.recent.clear(); self.save_settings(); }
            32787 => self.exit(),

            59030 => { self.disconnect(); self.connect(); }

            59031 => { let w = self.main; let mut c = sys::capture(w); sys::clip_image(w, &mut c); self.say("Image of the main window copied to the clipboard"); }
            59032..=59034 => { let n = self.data.cancel((id != 59034).then_some(id == 59032)); self.say(format!("{n} waiting downloads cancelled. What is already being received ends by itself")); }
            59035 => { self.held = act.and_then(|k| { let c = &self.charts[&k]; c.drawings.iter().find(|d| Some(d.id) == c.view.sel).cloned() }); self.say("Drawing copied: Edit > Paste Chart Drawing puts it on the active chart"); }
            59036 => if let Some(d) = self.held.clone() { set!(|c| { c.remember(); let n = c.add_drawing(d); c.view.sel = Some(n); }) },
            34005 => { let w = self.charts[&k].win; let mut c = self.snapshot(w); sys::clip_image(self.main, &mut c); self.say("Chart image copied to the clipboard"); }
            32939 => { let w = self.charts[&k].win; let r = std::fs::write("Chart.bmp", self.snapshot(w).bmp()); self.say(match r { Ok(()) => "Saved Chart.bmp".into(), Err(e) => format!("Chart.bmp: {e}") }); }
            32905 => { let t = crate::panel::values(&self.charts[&k], self.data.hubs.get(&self.charts[&k].set.symbol), None).iter().map(|r| format!("{}\t{}", r.0, r.1)).collect::<Vec<_>>().join("\n"); sys::clip_text(self.main, &t); self.say("Chart values copied to the clipboard"); }
            34232 | 34290 => { let c = &self.charts[&k]; let (w, n) = (c.win, c.title()); self.save_image(w, &n, id == 34290); }
            35629 => { let w = self.main; self.save_image(w, "Arcticfox", true); }
            32814 => { let c = &self.charts[&k]; let p = store::daily_path(Path::new(&self.set.data_dir), &c.set.symbol); if p.exists() { let e = self.set.editor.clone(); let _ = std::process::Command::new(e).arg(p).spawn(); } else { self.say("There is no historical daily data file for this symbol yet"); } }
            32914 | 33949 | 34998 | 35176 | 35010 => self.download(id, k),
            33495 | 33836 => { let c = &self.charts[&k]; let (s, t, f) = (c.set.symbol.clone(), c.set.tick, c.s.bars.last().map_or(now(), |b| b.ts.min(now())) - 60 * MIN); self.data.sync(&s); self.data.job(Job::Rows { sym: s.clone(), tick: t, from: f, max: crate::dlg::EDITOR_MAX }); self.open_dlg(Dlg::Editor(crate::dlg::Editor { sym: s, tick: t, from: f, rows: vec![], sel: None, wait: true, text: String::new(), file: None, buf: None })); }
            33606 | 33788 => sys::ask(self.main, 3 | (k as u64) << 8, "Arcticfox Trading", &format!("Delete all intraday data of {} and download it again?", self.charts[&k].set.symbol)),
            32815 => { let d = Dlg::Adjust(crate::dlg::Adjust { chart: k, mul: 1.0, vol: 1.0, ..Default::default() }); self.open_dlg(d) }
            33692 | 33693 => set!(|c| { let (a, b) = if id == 33692 { (&mut c.undo, &mut c.redo) } else { (&mut c.redo, &mut c.undo) }; if let Some(v) = a.pop() { b.push(std::mem::replace(&mut c.drawings, v)); } }),
            35793 => set!(|c| { c.set.alert.enabled = false; for s in &mut c.studies { s.set.alert.enabled = false; } }),
            35794 => { for k in self.books.get(self.cur).map_or(vec![], |b| b.charts.clone()) { let c = self.charts.get_mut(&k).unwrap(); c.set.alert.enabled = false; for s in &mut c.studies { s.set.alert.enabled = false; } } self.say("All alerts of the chartbook are off"); }
            32893 => self.load(k),
            34004 => self.calc(k, true),
            35001 | 35002 | 32934 => for k in self.charts.values().filter(|c| id == 32934 || (c.set.kind != 0) == (id == 35001)).map(|c| c.key).collect::<Vec<_>>() { self.load(k); },
            35795 => for k in self.charts.keys().copied().collect::<Vec<_>>() { self.calc(k, true); },
            33767 => sys::file_dialog(self.main, 7 | (k as u64) << 8, false, "Join Intraday Data", "Intraday Data|*.aft;*.scid;*.txt;*.csv|All Files|*.*", Path::new(&self.set.data_dir), "", false),
            33051 => sys::file_dialog(self.main, 3 | (k as u64) << 8, false, "Import and Load Data", "Data Files|*.txt;*.csv;*.aft;*.scid;*.dly;*.afd|All Files|*.*", Path::new(&self.set.data_dir), "", false),
            33492 | 34962 | 35011 => { let n = format!("{}.txt", self.charts[&k].set.symbol); sys::file_dialog(self.main, match id { 33492 => 4, 34962 => 5, _ => 6 } | (k as u64) << 8, true, "Export Data", "Text|*.txt;*.csv", &self.root, &n, false); }
            33050 => { let c = &self.charts[&k]; let (s, t, unit) = (c.set.symbol.clone(), c.set.tick, c.set.vol_unit); self.data.sync(&s); let p = std::env::temp_dir().join(format!("{}.txt", store::file_stem(&s))); self.data.job(Job::Export { sym: s, tick: t, unit, path: p, open: Some(self.set.editor.clone()) }); self.say("After editing, load the file with Edit > Import and Load Intraday Data"); }
            34952 | 32791 => self.open_dlg(Dlg::List(ListUi { items: self.charts.values().map(|c| c.set.symbol.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect(), days: 60.0, ..Default::default() })),
            35022 => { let c = &self.charts[&k]; let j = Job::FixSides { sym: c.set.symbol.clone(), tick: c.set.tick }; self.data.job(j); }
            35779 => self.move_expired(),

            32794 => self.open_grid(Target::Chart(k), 0),
            33885 | 59037 => self.open_grid(Target::ChartGfx(k), (id == 59037) as usize),
            59038 => set!(|c| c.set.master ^= true),
            59039 => set!(|c| if c.look.range == 2 { center(c) } else { c.look.range = 0 }),
            59040 => set!(|c| c.set.hide_time ^= true),
            59041 => set!(|c| c.set.hide_scale ^= true),
            59042 | 59043 => { set!(|c| c.look.spacing = if id == 59042 { 10.0 } else { 1.0 }); self.link_view(k); }
            33816..=33830 | 34236 | 34239 => if let Some(d) = DRAW_IDS.iter().find(|d| d.0 == id) { self.set.used_draw(d.1); set!(|c| c.set.draw = d.1) },
            33496 => { set!(|c| c.set.evening = !c.set.evening); self.load(k); }
            33189 => set!(|c| c.set.lock_fill = !c.set.lock_fill),
            34360 => set!(|c| { let v = !c.set.grid_h.iter().all(|g| *g); c.set.grid_h.fill(v) }),
            34361..=34368 => set!(|c| c.set.grid_h[id as usize - 34361] ^= true),
            32903 => set!(|c| c.set.grid_v = !c.set.grid_v),
            32908 => set!(|c| c.set.log = !c.set.log),
            33769 => set!(|c| { let on = c.set.bid_ask && !c.set.ba_avg; (c.set.bid_ask, c.set.ba_avg) = (!on, false) }),
            33773 => set!(|c| { let on = c.set.bid_ask && c.set.ba_avg; (c.set.bid_ask, c.set.ba_avg) = (!on, !on) }),
            34507 => { let c = &self.charts[&k]; let a = SymAlert { symbol: c.set.symbol.clone(), tick: c.set.tick, value: c.s.bars.last().map_or(0.0, |b| b.c as f64 * c.set.tick), field: 3, cmp: 4, sound: 1, ..Default::default() }; self.open_dlg(Dlg::AddAlert(a)) }
            32983 => self.open_dlg(Dlg::Replay(ReplayUi { chart: k, ..Default::default() })),
            35108 => self.replay(k, true),
            35109 => self.stop_replay(k),
            35701 | 35702 => self.jump(k, if id == 35701 { -5 * MIN } else { 5 * MIN }),
            33057 => set!(|c| c.set.watch_only = !c.set.watch_only),
            33705 => { let items = self.charts[&k].set.watch.clone(); self.open_dlg(Dlg::List(ListUi { chart: Some(k), items, ..Default::default() })) }
            32801 => self.step_symbol(1),
            32800 => self.step_symbol(-1),
            32909 | 35582 => { if self.charts[&k].set.watch.is_empty() { self.say("Add symbols first: Chart > Associated Watch List"); return self.cmd(33705); } self.scan_stop(); self.scan = Some(Scan { key: k, again: id == 35582, ..Default::default() }); }
            32910 => { self.say("Scan stopped"); self.scan_stop(); }
            32672..=32692 => set!(|c| c.set.link = id as usize - 32672),
            _ if LINK_IDS.contains(&id) => set!(|c| c.set.link_what[LINK_IDS.iter().position(|x| *x == id).unwrap()] ^= true),
            34297 => { set!(|c| c.set.title_bar = !c.set.title_bar); self.layout(); }
            34298 => set!(|c| c.set.scroll_bar = !c.set.scroll_bar),
            34502 => { if self.lead() { self.lead_menu ^= true; } else { self.shown_menu ^= true; } self.use_menu(); self.layout(); if !self.menu_on() { self.say("Menu hidden. Ctrl-F10 shows it again."); } }
            _ if PERIODS.iter().any(|p| p.0 == id) => { let p = PERIODS.iter().find(|p| p.0 == id).unwrap(); self.set_period(k, p.1, 0, p.3, p.2); }
            33910 | 33560 => self.open_dlg(Dlg::Period(k, self.charts[&k].set.bar_type, self.charts[&k].set.bar_set.clone(), { let c = &self.charts[&k].set; [c.gap, c.brick, c.draw] })),
            33807 => { let s = self.charts[&k].set.symbol.clone(); match crate::futures::next_contract(&s) { Some(n) => { self.set_symbol(k, &n, "", 0.0); self.say(format!("Rolled over from {s} to {n}")); } None => self.say(format!("{s} is not a futures contract with a month and year")) } }
            34252 => set!(|c| { let s = c.set.symbol.clone(); for d in &mut c.drawings { d.symbol = s.clone(); } }),
            34771 => set!(|c| c.set.show_rollover = !c.set.show_rollover),
            33529 | 35574 => {
                let v: Vec<ChartFile> = if id == 35574 { self.books.get(self.cur).map_or(vec![], |b| b.charts.iter().map(|k| self.charts[k].file()).collect()) } else { vec![self.charts[&k].file()] };
                if id != 33529 { self.new_book(); }
                for mut f in v { f.num = 0; f.detached = false; self.add_chart(f); }
            }
            33701 => self.open_dlg(Dlg::ToBook(k, self.books.len().checked_sub(1).map(|_| self.cur))),
            32773 => { let text = self.charts[&k].title(); self.open_dlg(Dlg::Prompt(Prompt { title: "Rename Chart", label: "Title Bar Name", text, id: CHART_NAME | k, fresh: false })) }
            33658 => self.detach(k),
            33753 => set!(|c| { if c.look.ratio > 0.0 { c.look.ratio = 0.0; } else if let Some((_, g)) = c.lay.geos.first() { (c.look.range, c.look.top, c.look.bottom, c.look.ratio) = (2, g.hi, g.lo, (g.hi - g.lo) * c.look.spacing as f64 * sys::scale(c.win) as f64 / g.r.h.max(1) as f64); } }),
            33186 | 35778 => { for q in self.charts.values_mut().filter(|c| id == 35778 || c.key == k) { q.look.range = 0; q.dirty = true; sys::redraw(q.win); } }
            33784 | 33785 => set!(|c| c.look.range = id as usize - 33784),
            33787 | 35564 => set!(|c| { if let Some((_, g)) = c.lay.geos.first() { (c.look.range, c.look.top, c.look.bottom) = (if id == 33787 { 2 } else { 3 }, g.hi, g.lo); } }),
            33748 | 34256 => set!(|c| center(c)),
            35693..=35695 => set!(|c| c.look.follow = match id { 35693 => 0, 35694 => 2, _ => 3 }),
            35696 | 35697 => set!(|c| c.look.follow = if id == 35696 { 1 } else { 4 }),
            33484 | 33487 => { self.mode = if id == 33487 { Mode::Hand } else { Mode::Pointer }; self.say(if id == 33487 { "Drag the chart to move it in both directions" } else { "Drag the price scale to change its range" }); }
            33489 => set!(|c| { if let Some((_, g)) = c.lay.geos.first() { (c.look.range, c.look.top, c.look.bottom, c.look.follow) = (3, g.hi, g.lo, 0); } }),
            34074 => set!(|c| { let o = Look::default(); (c.look.spacing, c.look.width, c.look.range, c.look.fill) = (o.spacing, o.width, 0, o.fill) }),
            33567 => self.arrange(0),
            34006 => set!(|c| c.set.hide_drawings = !c.set.hide_drawings),
            35012 => set!(|c| c.set.hide_others ^= true),
            33593 => self.open_dlg(Dlg::Goto(k, now().div_euclid(DAY) as f64, 0.0, None)),
            33717 | 33718 => { let n = self.charts[&k].lay.end.saturating_sub(self.charts[&k].lay.first) as i32 * 9 / 10; set!(|c| c.look.off = (c.look.off + if id == 33717 { n } else { -n }).max(0)); self.link_view(k); }
            32796 | 32797 | 32891 | 32892 => { let f = match id { 32796 => 1.0 / 1.1, 32797 => 1.1, 32891 => 0.6, _ => 1.6 }; set!(|c| c.space(f)); self.link_view(k); }
            34072 | 34073 => set!(|c| { let by = (2.0 / c.look.spacing).clamp(0.08, 0.4); c.look.width = (c.look.width + if id == 34072 { by } else { -by }).clamp(0.05, 1.0) }),
            33046 => set!(|c| c.look.off = c.s.len() as i32),
            33047 => set!(|c| c.look.to_end(c.set.lock_fill)),
            33661 => for c in self.charts.values_mut() { c.look.to_end(c.set.lock_fill); c.dirty = true; sys::redraw(c.win); },
            34961 => self.show_sheet(),

            32804 => self.open_dlg(Dlg::Studies(StudiesUi::new(k))),
            33535 | 33504 | 59008 => self.edit_code(None),
            35019 | 35020 => { set!(|c| c.set.hide_studies = id == 35019); self.after_studies(k); }
            24_000..=24_999 => if let (Some(n), true) = (collections().get(id as usize - 24_000).cloned(), act.is_some()) { self.add_collection(k, &n, false); },
            STUDY_MENU..=27_999 => self.study_menu(id),
            20_000..=20_199 => { let n = id as usize - 20_000; if let Some((k, ..)) = self.ctx_at { if let Some(c) = self.charts.get(&k).filter(|c| n < c.studies.len()) { let d = Dlg::study(k, c, n); self.open_dlg(d); } } }

            32806 => { self.tool.clear(); self.mode = Mode::Pointer; self.redraw_all(); }
            32808 | 32895 | 33749 | 33720 | 32988 | 32947 | 33110 | 33552 | 32810 | 32912 | 34977..=34980 => {
                let sel = act.and_then(|k| self.charts[&k].view.sel);
                if let (32912, Some(s)) = (id, sel) { set!(|c| { c.remember(); c.drawings.retain(|d| d.id != s || d.locked); c.view.sel = None }); return; }
                self.tool.clear();
                let m = match id { 32808 => Mode::Cross, 32895 => Mode::Regions, 33749 => Mode::Hand, 33720 => Mode::Zoom, 32988 => Mode::Move, 32947 => Mode::Adjust, 33110 => Mode::CopyMove, 33552 => Mode::CopyAdjust, 32810 | 34978 => Mode::Erase, 32912 => Mode::EraseOne, 34977 => Mode::Cut, _ => Mode::Hide };
                self.mode = if self.mode == m { Mode::Pointer } else { m };
                self.redraw_all();
            }
            33723 => { self.mode = Mode::Pointer; set!(|c| if let Some(l) = c.view.unzoom.take() { c.look = l }); if act.is_some() { self.link_view(k); } }
            34357 => set!(|c| c.erase(|d| d.tool == "Draw Volume Profile")),
            32811 => set!(|c| { c.remember(); if let Some(i) = c.drawings.iter().rposition(|d| !d.locked) { c.drawings.remove(i); } }),
            33111 => set!(|c| c.erase(|d| matches!(d.tool.as_str(), "Text" | "Stationary Text"))),
            32933 => set!(|c| c.erase(|d| !matches!(d.tool.as_str(), "Text" | "Stationary Text"))),
            34049 => self.open_dlg(Dlg::Drawings(DrawingsUi { chart: k, ..Default::default() })),
            35581 => { let t = act.map_or(String::new(), |k| { let c = &self.charts[&k]; let mut m = std::collections::BTreeMap::new(); for d in &c.drawings { *m.entry(d.tool.clone()).or_insert(0) += 1; } format!("{} drawings: {}", c.drawings.len(), m.iter().map(|(a, b)| format!("{a} {b}")).collect::<Vec<_>>().join(", ")) }); self.say(t); }
            33150 => { let t = if self.tool.is_empty() { "Line".to_string() } else { self.tool.clone() }; self.open_grid(Target::Tool(t), 0) }
            _ if tool_config(id).is_some() => self.open_grid(Target::Tool(tool_config(id).unwrap()), 0),
            33981..=33988 | 35076..=35091 => { let n = if id < 35000 { id as usize - 33981 } else { id as usize - 35068 }; let one = tools::config_of(&self.tool).to_string(); for t in tools::TOOLS.iter().chain(&tools::MORE).filter(|t| one.is_empty() || t.1 == one) { self.set.tool_cfg.insert(t.1.into(), n); } self.save_settings(); self.say(format!("{} Config {}", if one.is_empty() { "Drawing tools use".into() } else { format!("{one} uses") }, n + 1)); }
            33975 => self.flip(|s| s.snap_new ^= true),
            33976 => self.flip(|s| s.snap_adjust ^= true),
            33088 => self.flip(|s| s.cursor_mode = if s.cursor_mode == 1 { 0 } else { 1 }),
            33089 => self.flip(|s| s.cursor_mode = if s.cursor_mode == 2 { 0 } else { 2 }),
            33498 => self.synchronize(self.set.sync_linked),
            33499 => self.flip(|s| s.sync_linked ^= true),

            33602 => self.say("Orders are always simulated in this version: no order leaves the program"),
            34976 => { self.flip(|s| s.locked ^= true); let l = self.set.locked; self.say(if l { "Trading is locked" } else { "Trading is unlocked" }); }
            33564 if self.set.trade_side => { let back = std::mem::take(&mut self.side_off); set!(|c| c.set.trade_open = back || !c.set.trade_open); self.docks(); if self.charts[&k].set.trade_open && self.charts[&k].room == 0 { self.say("The chart is too narrow for its trade window: it shows when the chart is wider"); } }
            33564 => { let d = Dlg::Trade(TradeUi::new(&self.charts[&k], false)); self.open_dlg(d) }
            33758 => { self.side_off = false; self.docks(); self.flip(|s| s.trade_side ^= true); if self.set.trade_side { set!(|c| c.set.trade_open = true); } self.docks(); }
            34209 => { if self.set.trade_side { for c in self.charts.values_mut() { c.set.trade_open = false; } self.docks(); } self.close_dlgs(|d| matches!(d, Dlg::Trade(..))); }
            33576 => { set!(|c| c.set.trade_mode = !c.set.trade_mode); let on = self.charts[&k].set.trade_mode; self.say(if on { "Chart Trade Mode: Ctrl-click for a limit order, Ctrl-Shift-click for a stop order. Drag an order to move it." } else { "Chart Trade Mode is off" }); }
            33574 => set!(|c| c.set.trade_dom = !c.set.trade_dom),
            33745 => set!(|c| c.set.show_fills = !c.set.show_fills),
            33869 => set!(|c| c.set.show_orders = !c.set.show_orders),
            33944 => set!(|c| c.set.own_orders = !c.set.own_orders),
            33956 => { let v = crate::dlg::dom_rows(&self.charts[&k].set.dom_cols); self.open_dlg(Dlg::Cols(k, v)) }
            33959 => set!(|c| { c.set.dom_columns = !c.set.dom_columns; c.set.dom_numbers = c.set.dom_columns }),
            33708 => set!(|c| c.set.dom_graph = !c.set.dom_graph),
            34770 | 34774 | 35769 | 35770 => {
                let one = if id < 35_000 { let Some(c) = act.and_then(|k| self.charts.get(&k)) else { return }; Some(if c.set.trade_only { c.set.symbol.clone() } else { c.trade_symbol() }) } else { None };
                for h in self.data.hubs.values_mut().chain(self.charts.values_mut().filter_map(|c| c.replay.as_mut()).map(|r| r.market())).filter(|h| one.as_ref().is_none_or(|s| *s == h.sym)) { let t = h.clock(); if matches!(id, 34770 | 35769) { h.fresh = t } else { h.counted = t } }
                self.say(if matches!(id, 34770 | 35769) { "Recent bid and ask volume cleared" } else { "Current traded bid and ask volume cleared" });
                self.redraw_all();
            }
            35765 | 35766 | 36025 | 35767 | 33649 => self.open_dlg(match id { 35765 => Dlg::Orders(0, None, 0.0, 0.0, Default::default()), 35767 => Dlg::Balance, 33649 => Dlg::Activity(Default::default()), _ => Dlg::Positions(None) }),
            33505 => self.open_dlg(Dlg::Log("order".into())),
            32821 => { let open = self.dlgs.iter().find(|d| matches!(d.1 .0, Dlg::Log(..))).map(|d| *d.0); match open { Some(w) => sys::destroy(w), None => self.open_dlg(Dlg::Log(String::new())) } }
            34204 => { self.trade.changed = true; self.say("Simulated trading data is up to date"); }
            33168 | 34969 => self.open_grid(Target::Trade, (id == 34969) as usize),
            33954 | 33955 => self.open_grid(Target::Chart(k), if id == 33954 { crate::grid::TRADING } else { crate::grid::DEPTH }),
            33752 => sys::ask(self.main, 4 | (self.trade.replay as u64) << 8, "Arcticfox Trading", &format!("Clear all simulated orders, fills, positions and the trade activity log of {}?", self.trade.name())),
            34003 | 35621 | 33811 => self.backtest(k, id == 35621, id == 33811),
            34276 => {
                self.flip(|s| s.trade_keys ^= true);
                if self.set.trade_keys {
                    let v: Vec<String> = crate::orders::keys().filter_map(|(id, _, key)| { let k = self.set.keys.get(&id).map_or(key, String::as_str); (!k.is_empty()).then(|| format!("{k} {}", label(id))) }).collect();
                    self.say(format!("Trading keys on a chart: {}", v.join(", ")));
                }
            }
            crate::orders::MENU..=60_199 => self.order_cmd(id),
            33941 => self.flip(|s| s.auto_trade ^= true),
            33942 => self.flip(|s| s.auto_off_on_start ^= true),
            35576 => { set!(|c| c.set.auto_trade = !c.set.auto_trade); if self.charts[&k].set.auto_trade { self.say("Auto trading: long while the chart's alert condition is true, flat when it is false. It also needs Trade > Auto Trading Enabled - Global."); } }
            35786 | 35787 => self.goto_fill(k, id == 35786),

            32790 | 36008 => self.open_grid(Target::General, 0),
            36001 | 36006 => self.open_grid(Target::Service, 1),
            33650 | 32882 => self.open_grid(Target::General, crate::grid::SHEETS),
            32792 | 59057 => self.open_grid(Target::Gfx, (id == 59057) as usize),
            59058 => { let r = self.backup(); self.say(match r { Ok(p) => format!("Backup made: {p}"), Err(e) => format!("The backup could not be made: {e}") }); }
            33841 => self.open_grid(Target::Symbols, 0),
            33191..=33198 => self.open_dlg(Dlg::Bars(BarsUi::new(id as usize - 33191))),
            33500 | 35789 => self.open_grid(Target::Header, (id == 35789) as usize),
            33809 | 34051 | 34077 => self.open_dlg(Dlg::Bars(BarsUi::new(match id { 33809 => 8, 34051 => 9, _ => 10 }))),
            34269 | 34761 => self.open_dlg(Dlg::Keys(KeysUi::default())),
            33870 => sys::sound(""),
            34953 => { self.flip(|s| s.mute ^= true); if self.set.mute { sys::sound(""); } }
            35013 => self.desktop_link(),
            35636..=35655 => self.gfx_slot(id as usize - 35636),
            35782 => { let p = Path::new("TradeActivityLog.txt"); let r = std::fs::write(p, self.trade.log_text()); self.say(match r { Ok(()) => "Saved TradeActivityLog.txt".into(), Err(e) => format!("TradeActivityLog.txt: {e}") }); }

            57650 => self.arrange(0),
            32818 => self.arrange(1),
            32819 => self.arrange(2),
            35015 => self.arrange(3),
            35016 => self.arrange(4),
            33590 if self.tiled() => self.alone(),
            33590 if self.lead() => {}
            33588 if self.lead() => { set!(|c| c.min = false); self.solo = false; self.layout(); }
            33590 => { set!(|c| (c.max, c.min) = (!c.max, false)); self.layout(); }
            34271 | 34991 => { let lead = self.lead(); set!(|c| { c.min = true; c.max &= lead; }); let next = self.books.get(self.cur).and_then(|b| b.charts.iter().copied().find(|k| !self.charts[k].min)); if let Some(n) = next { self.activate(n); } self.layout(); }
            33588 => { set!(|c| (c.max, c.min) = (false, false)); self.layout(); }
            33510 => self.layout(),
            33747 => { self.top = !self.top; sys::topmost(self.main, self.top); }
            34210 => if let Some(c) = self.charts.get(&k).filter(|c| c.detached) { sys::topmost(c.frame, true); } else { self.say("Detach the chart window first (Ctrl-Alt-D)"); },
            34247 | 34248 => for c in self.charts.values().filter(|c| c.detached) { sys::show(c.frame, if id == 34247 { Show::Min } else { Show::Restore }); },
            33568 | 33569 => { self.side_off = id == 33568; self.docks(); for (w, _) in self.dlgs.iter().filter(|d| matches!(&d.1 .0, Dlg::Orders(..) | Dlg::Positions(_) | Dlg::Balance) || matches!(&d.1 .0, Dlg::Trade(t) if !t.side)) { sys::show(*w, if id == 33568 { Show::Hide } else { Show::NoActivate }); } }
            33301..=33308 => { let n = id as usize - 33301; self.flip(|s| s.bars_on[n] ^= true); if self.set.bars_on[n] && self.set.bars[n].is_empty() { self.cmd(33191 + n as u32); } self.layout(); }
            33562 => self.open_dlg(Dlg::Windows(None)),
            33509 => { for (w, _) in &self.dlgs { let a = sys::work_area(self.main); let r = sys::get_rect(*w); sys::set_rect(*w, af_ui::rect(a.x + 80, a.y + 80, r.w, r.h)); } for c in self.charts.values().filter(|c| c.detached) { let r = sys::get_rect(c.frame); sys::set_rect(c.frame, af_ui::rect(60, 60, r.w, r.h)); } }
            59080..=59099 => { let mut s = self.set.clone(); s.look = (id as usize - 59080).min(crate::lead::LOOKS.len() - 1); self.take_settings(s); self.layout(); }
            59059 => sys::front(self.main),
            59061 => self.open_term(),
            59060 => for (w, (d, _)) in &self.dlgs { let (a, (x, y)) = (sys::work_area(self.main), d.size()); let q = sys::scale(*w); let (x, y) = sys::outer(*w, (x as f32 * q) as i32, (y as f32 * q) as i32); sys::set_rect(*w, af_ui::rect(a.x + (a.w - x) / 2, a.y + ((a.h - y) / 2).max(0), x, y)); },

            59049 => self.sheet_cmd(33148),
            59055 => self.open_grid(Target::Gfx, 0),
            59054 => { for h in self.data.hubs.values_mut() { h.tns.clear(); } self.redraw_all(); }
            59051 | 59056 => {
                let v: Vec<sys::Hwnd> = if id == 59051 { self.sheet_win().into_iter().collect() } else { self.dlgs.iter().filter(|d| matches!(d.1 .0, Dlg::Tns(..))).map(|d| *d.0).collect() };
                let on = !v.iter().any(|w| self.on_top.contains(w));
                self.on_top.retain(|w| self.dlgs.contains_key(w) && !v.contains(w));
                for w in v { sys::topmost(w, on); if on { self.on_top.insert(w); } }
            }
            35003 => self.log_on = !self.log_on,
            33571 => self.open_dlg(Dlg::Alerts(None, 0)),
            32977 => self.open_dlg(Dlg::Quote(k)),
            32973 => self.open_dlg(Dlg::Values(k)),
            32978 | 33802 => self.open_dlg(Dlg::Tool(k, id == 33802)),
            36019 => self.open_dlg(Dlg::Status),
            36027 => self.open_dlg(Dlg::Files),
            32922 | 32923 => if let Some(b) = self.books.get(self.cur).filter(|b| !b.charts.is_empty()) { let n = b.charts.len(); let i = b.charts.iter().position(|c| *c == b.active).unwrap_or(0); let q = b.charts[(i + if id == 32922 { 1 } else { n - 1 }) % n]; self.activate(q); },
            34959 => self.open_dlg(Dlg::GotoChart(1.0)),
            32887 | 32888 => { let n = self.books.len(); if n > 0 { let c = (self.cur + if id == 32887 { 1 } else { n - 1 }) % n; self.show_book(c); } }
            20_201..=20_399 => self.show_book(id as usize - 20_201),
            22_101..=22_499 => if let Some(q) = self.books.get(self.cur).and_then(|b| b.charts.get(id as usize - 22_101)).copied() { self.charts.get_mut(&q).unwrap().min = false; self.activate(q); },

            32837 | 32824 => self.help(id),
            59063 => self.update_check(true),
            32827 => self.open_dlg(Dlg::Message("About Arcticfox Trading".into(), format!("Arcticfox Trading {}\n\nCharting, market profile and simulated trading.\nOrders are simulated: nothing is sent to a broker.\n\nNot affiliated with or endorsed by Rithmic, Omnesys or Sierra Chart. Trademarks belong to their owners.\n\n{}", env!("CARGO_PKG_VERSION"), crate::dlg::NOTICES))),
            23_000..=23_004 => self.drawing_cmd(id),
            33886..=33895 | 34241 | 34242 | 34762 | 35570 | 35627 | 35628 | 35784 | 35785 | 35997..=35999 => {
                if self.ctx_at.is_none_or(|c| c.0 != k) { self.ctx_at = Some((k, self.charts.get(&k).map_or(0, |c| c.lay.plot.r() - 40), 0)); }
                self.tpo_cmd(id);
            }
            _ => self.sheet_cmd(id),
        }
        sys::redraw(self.main);
    }

    fn flip(&mut self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.set);
        self.save_settings();
        self.redraw_all();
    }
    fn drawing_cmd(&mut self, id: u32) {
        let Some((k, x, y)) = self.ctx_at else { return };
        let Some(c) = self.charts.get_mut(&k) else { return };
        let Some((d, _)) = tools::hit(c, x, y, sys::scale(c.win)) else { return };
        if id == 23_000 { let g = Dlg::drawing(k, c, d); return self.open_dlg(g); }
        if id == 23_004 { c.duplicate(d); return self.redraw(k); }
        c.remember();
        let i = c.drawings.iter().position(|q| q.id == d).unwrap();
        match id {
            23_001 => { c.drawings.remove(i); }
            23_002 => c.drawings[i].locked ^= true,
            23_003 => c.drawings[i].alert ^= true,
            _ => {}
        }
        self.redraw(k);
    }
    fn synchronize(&mut self, linked: bool) {
        let Some(k) = self.active() else { return };
        let c = &self.charts[&k];
        if c.s.is_empty() { return; }
        let (l, t) = (c.set.link, c.time_at((c.s.len() as i32 - 1 - c.look.off) as f64));
        for q in self.charts.values_mut().filter(|q| q.key != k && !q.s.is_empty() && (!linked || l > 0 && q.set.link == l)) { q.bars_back(); q.look.off = (q.s.len() as f64 - 1.0 - q.index_of(t)).max(0.0) as i32; q.dirty = true; sys::redraw(q.win); }
    }
    fn goto_fill(&mut self, k: u32, next: bool) {
        let sym = self.charts[&k].trade_symbol();
        let c = &self.charts[&k];
        let mid = c.time_at(c.lay.end as f64 - (c.lay.end - c.lay.first) as f64 / 2.0);
        let mut v: Vec<Nanos> = self.trade.fills.iter().filter(|f| f.sym == sym).map(|f| f.ts).collect();
        v.sort_unstable();
        let t = if next { v.into_iter().find(|t| *t > mid + MIN) } else { v.into_iter().rev().find(|t| *t < mid - MIN) };
        match t { Some(t) => self.goto(k, t), None => self.say("There is no other fill in that direction") }
    }
    pub fn goto(&mut self, k: u32, t: Nanos) {
        let c = self.charts.get_mut(&k).unwrap();
        let half = (c.lay.end.saturating_sub(c.lay.first) / 2) as f64;
        c.look.off = if c.is_tpo() { let v = &c.studies[c.study(prof::TPO).unwrap()].out.tpo; (v.len() - v.partition_point(|p| p.p.start <= t)) as i32 } else { (c.s.len() as f64 - 1.0 - c.index_of(t) - half).max(0.0) as i32 };
        self.redraw(k);
        self.link_view(k);
    }

    pub fn replay(&mut self, k: u32, toggle: bool) {
        let zone = self.set.zone;
        let c = self.charts.get_mut(&k).unwrap();
        if let Some(r) = &mut c.replay { if toggle { r.run = !r.run; } r.wall = now(); return self.redraw(k); }
        if c.s.len() < 10 { return self.say("There are not enough bars to replay"); }
        let at = if c.look.off > 0 { c.lay.end.saturating_sub(1) } else { c.s.len() / 2 };
        let t = c.s.bars[at].ts;
        self.start_replay(k, t, 1.0, true);
        let _ = zone;
    }
    pub fn start_replay(&mut self, k: u32, from: Nanos, speed: f64, skip: bool) {
        let c = &self.charts[&k];
        let (sym, tick) = (c.set.symbol.clone(), c.set.tick);
        self.data.sync(&sym);
        let p = store::intraday_path(Path::new(&self.set.data_dir), &sym);
        self.data.job(Job::Flush(false));
        std::thread::sleep(std::time::Duration::from_millis(60));
        let mut recs = vec![];
        if let Ok(mut f) = store::TickFile::open_path(&p) { f.view(tick); let _ = f.read(from, i64::MAX, &mut |r| if recs.len() < 4_000_000 { recs.push(r.clone()) }); }
        if recs.is_empty() { return self.say("There is no intraday data after that time"); }
        let opts = af_chart::bars::Opts { full: true, ..self.charts[&k].opts(self.set.zone) };
        let c = self.charts.get_mut(&k).unwrap();
        let mut s = af_chart::Series::new(c.period(), opts);
        let mut hub = crate::data::Hub::new(&sym, tick, "");
        if let Ok(mut f) = store::TickFile::open_path(&p) { f.view(tick); let _ = f.read(c.from(), from, &mut |r| { s.push(r); hub.replayed(r); }); }
        c.s = s;
        c.look.off = 0;
        let past = crate::data::Past::new(Path::new(&self.set.data_dir), &sym, tick, from - (c.set.heat_hours.max(0.1) * 3600e9) as i64, from, &mut hub);
        c.replay = Some(Replay { past, clock: from, recs, at: 0, speed, run: true, skip, empty: false, wall: now(), hub: hub.into() });
        self.replay_price(k);
        self.calc(k, true);
        self.say(format!("{sym} | Replaying"));
    }
    pub fn stop_replay(&mut self, k: u32) {
        if self.charts.get_mut(&k).unwrap().replay.take().is_some() { self.load(k); self.say("Replay stopped"); }
    }
    pub fn jump(&mut self, k: u32, d: Nanos) {
        let Some((clock, speed, skip, empty)) = self.charts[&k].replay.as_ref().map(|r| (r.clock, r.speed, r.skip, r.empty)) else { return self.say("The chart is not being replayed") };
        if d > 0 { let c = self.charts.get_mut(&k).unwrap(); c.replay.as_mut().unwrap().clock += d; } else { self.start_replay(k, clock + d, speed, skip); }
        if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { r.empty = empty; }
    }
    pub fn jump_trades(&mut self, k: u32, n: i64) {
        let Some(c) = self.charts.get_mut(&k).filter(|c| c.replay.is_some()) else { return self.say("The chart is not being replayed") };
        let mut r = c.replay.take().unwrap();
        if n > 0 {
            let (from, to) = (r.at, (r.at + n as usize).min(r.recs.len()));
            let read = c.reading();
            let hub = std::rc::Rc::get_mut(&mut r.hub).expect("no chart is being painted");
            for x in &r.recs[from..to] { let x = read.take(x); c.s.push(&x); hub.replayed(&x); }
            if let Some(x) = r.recs.get(to.wrapping_sub(1)).filter(|_| to > from) { r.clock = r.clock.max(x.ts); }
            (r.at, r.wall, c.dirty) = (to, now(), c.dirty | (to > from));
            c.replay = Some(r);
            self.replay_price(k);
        } else {
            let to = r.at.saturating_sub((-n) as usize).min(r.recs.len().saturating_sub(1));
            let (ts, speed, skip, empty) = (r.recs.get(to).map_or(r.clock, |x| x.ts), r.speed, r.skip, r.empty);
            c.replay = Some(r);
            self.start_replay(k, ts, speed, skip);
            if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { (r.empty, r.run) = (empty, false); }
        }
    }

    fn download(&mut self, id: u32, k: u32) {
        if self.data.conn.is_none() { return self.say("Connect to the data feed first (F11)"); }
        let v: Vec<(String, f64, usize, Nanos)> = match id {
            32914 | 35176 => vec![&self.charts[&k]].into_iter().map(|c| (c.set.symbol.clone(), c.set.tick, if id == 32914 { 0 } else { c.set.kind }, if id == 35176 { c.s.bars.last().map_or(c.from(), |b| b.ts) } else { c.from() })).collect(),
            35010 => self.charts.get(&k).map_or(vec![], |c| c.set.watch.iter().map(|s| (s.clone(), self.set.symbol(s).map_or(0.01, |x| x.tick), 1, c.from())).collect()),
            _ => self.charts.values().filter(|c| c.set.kind == 0 || id == 34998).map(|c| (c.set.symbol.clone(), c.set.tick, 0, c.from())).collect(),
        };
        let n = v.len();
        for (s, t, kind, from) in v {
            self.data.open(&s, t, "");
            if kind == 0 { self.data.ask(&s, t, Hist::D1, from.min(now() - 3650 * DAY), i64::MAX, true); } else { self.data.ask(&s, t, Hist::M1, from, i64::MAX, true); }
        }
        self.say(format!("Downloading historical data for {n} symbols"));
    }
    pub fn bulk(&mut self, v: &[String], days: f64) {
        if self.data.conn.is_none() { return self.say("Connect to the data feed first (F11)"); }
        for s in v {
            let t = self.set.symbol(s).map_or(0.01, |x| x.tick);
            self.data.open(s, t, "");
            self.data.ask(s, t, Hist::D1, now() - 3650 * DAY, i64::MAX, true);
            self.data.ask(s, t, Hist::M1, now() - days as i64 * DAY, i64::MAX, true);
        }
        self.say(format!("Downloading data for {} symbols", v.len()));
    }
    fn move_expired(&mut self) {
        const M: &[u8] = b"FGHJKMNQUVXZ";
        let (y, m, _) = store::civil(now().div_euclid(DAY));
        let mut n = 0;
        for e in std::fs::read_dir(&self.set.data_dir).into_iter().flatten().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if self.data.hubs.keys().any(|k| name.starts_with(k.as_str())) { continue; }
            let Some((s, _)) = name.split_once('-') else { continue };
            let d = s.bytes().rev().take_while(u8::is_ascii_digit).count();
            if d == 0 || d > 2 || s.len() < d + 2 { continue; }
            let yr: i64 = s[s.len() - d..].parse().unwrap_or(0);
            let year = if d == 2 { 2000 + yr } else { let q = y / 10 * 10 + yr; if q > y + 5 { q - 10 } else { q } };
            let Some(mon) = M.iter().position(|c| *c == s.as_bytes()[s.len() - d - 1]) else { continue };
            if (year, mon as u32 + 1) < (y, m) { let dir = Path::new(&self.set.data_dir).join("Expired"); let _ = std::fs::create_dir_all(&dir); n += std::fs::rename(&p, dir.join(&name)).is_ok() as u32; }
        }
        self.say(format!("Moved {n} data files of expired contracts to {}/Expired", self.set.data_dir));
    }
    fn gfx_slot(&mut self, n: usize) {
        if let Some(g) = self.set.gfx_saved[n].clone() { self.set.gfx = g; self.say(format!("Loaded graphics settings {}", n + 1)); } else { self.set.gfx_saved[n] = Some(self.set.gfx.clone()); self.say(format!("Saved the current graphics settings as {}", n + 1)); }
        self.save_settings();
        self.redraw_all();
    }
    fn desktop_link(&mut self) {
        let exe = std::env::current_exe().unwrap_or_default();
        let q = |s: &str| s.replace('\'', "''");
        let ps = format!("$s=(New-Object -ComObject WScript.Shell);$l=$s.CreateShortcut([IO.Path]::Combine([Environment]::GetFolderPath('Desktop'),'Arcticfox Trading.lnk'));$l.TargetPath='{}';$l.WorkingDirectory='{}';$l.Save()", q(&exe.to_string_lossy()), q(&self.root.to_string_lossy()));
        let r = std::process::Command::new("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps]).spawn();
        self.say(if r.is_ok() { "Created a desktop shortcut" } else { "The desktop shortcut could not be created" });
    }
    fn help(&mut self, id: u32) {
        let p = self.root.join("help.html");
        match std::fs::write(&p, handbook(if id == 32824 { "news" } else { "book" }, &self.set.keys)) {
            Ok(()) => { sys::shell("open", &p.to_string_lossy(), ""); }
            Err(e) => self.log.push(format!("The handbook could not be written to {}: {e}", p.display())),
        }
    }
    pub fn chart_list(&self) -> Vec<u32> {
        self.books.iter().flat_map(|b| b.charts.iter().copied()).collect()
    }
}

fn handbook(page: &str, keys: &std::collections::BTreeMap<u32, String>) -> String {
    let menu: Vec<_> = items().filter(|i| i.label != "---").map(|i| (i.depth, i.label.replace('&', ""), keys.get(&i.id).map_or(i.key, String::as_str))).collect();
    let data = serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "page": page, "menu": menu }).to_string().replace('<', "\\u003c");
    include_str!("handbook.html").replacen("<!--arcticfox-->", &format!("<script>window.ARCTICFOX={data}</script>"), 1)
}

fn shift_ids(inputs: &[InDef], s: &mut StudySet, by: u32) {
    if by == 0 { return; }
    for (d, v) in inputs.iter().zip(&mut s.inputs) { if d.kind == InKind::Study && *v > 0.0 { *v += by as f64; } }
    for t in s.texts.values_mut().chain([&mut s.alert.formula]) { *t = shift_text(t, by); }
}
fn shift_text(t: &str, by: u32) -> String {
    let mut o = String::new();
    let mut rest = t;
    while let Some(at) = rest.find("ID").into_iter().chain(rest.find("id")).min() {
        let (a, b) = rest.split_at(at + 2);
        let n = b.bytes().take_while(u8::is_ascii_digit).count();
        let word = a[..at].chars().last().or(o.chars().last()).is_some_and(|c| c.is_alphanumeric() || c == '_');
        o += a;
        match b[..n].parse::<u32>() { Ok(v) if v > 0 && !word && b[n..].get(..3).is_some_and(|x| x.eq_ignore_ascii_case(".SG")) => o += &(v + by).to_string(), _ => o += &b[..n] }
        rest = &b[n..];
    }
    o + rest
}
fn center(c: &mut Chart) {
    if let (Some((_, g)), Some(b)) = (c.lay.geos.first(), c.s.bars.last()) { let (r, p) = ((g.hi - g.lo) / 2.0, b.c as f64 * c.set.tick); (c.look.range, c.look.top, c.look.bottom) = (2, p + r, p - r); }
}

pub fn items_top() -> Vec<&'static str> {
    items().filter(|i| i.depth == 0).map(|i| i.label).collect()
}
fn tool_config(id: u32) -> Option<String> {
    let l = items().find(|i| i.id == id)?.label.strip_suffix(" Config")?;
    Some(match l { "Pitchfork - Schiff" | "Pitchfork - Modified Schiff" => l.into(), "Reward/Risk" => l.into(), _ => tools::TOOLS.iter().chain(&tools::MORE).find(|t| t.1 == l)?.1.into() })
}
const DRAW_IDS: [(u32, usize); 17] = [(33818, 0), (33817, 1), (33816, 3), (33819, 2), (33820, 4), (33821, 5), (33822, 6), (33823, 7), (33824, 8), (33825, 9), (33826, 10), (33827, 11), (33828, 12), (33829, 13), (34236, 17), (34239, 18), (33830, 19)];
const LINK_IDS: [u32; 10] = [34228, 34229, 34230, 34231, 34963, 34964, 34965, 34982, 35572, 35780];
const PERIODS: [(u32, usize, usize, &str); 14] = [
    (32874, 0, 0, "0-1-0"), (32875, 0, 1, "0-1-0"), (32876, 0, 2, "0-1-0"), (33805, 0, 3, "0-1-0"), (33806, 0, 4, "0-1-0"), (33898, 1, 0, "0-1-0"), (33899, 1, 0, "0-5-0"), (33900, 1, 0, "0-10-0"), (33901, 1, 0, "0-15-0"),
    (33908, 1, 0, "0-30-0"), (33903, 1, 0, "0-60-0"), (33904, 1, 0, "0-120-0"), (33905, 1, 0, "0-180-0"), (33907, 1, 0, "0-240-0"),
];

fn exit_text(open: &[&str]) -> String {
    if open.is_empty() { return "Close Arcticfox?\n\nThere are no unsaved changes: Yes and No both close the program, Cancel keeps it open.".into(); }
    format!("Save changes before closing?\n\n{}\n\nNo closes without saving them; the looks and settings of the program are kept. Cancel keeps the program open.", open.join("\n"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_black_and_white_print_has_a_white_ground() {
        let mut dark = [0x101820, 0x182028, 0xffffff, 0x39ff14, 0xd040ff];
        super::black_white(&mut dark, 0x101820);
        assert_eq!(dark, [0xffffff, 0xffffff, 0, 0, 0]);
        let mut light = [0xffffff, 0xf0f0f0, 0x202020];
        super::black_white(&mut light, 0xffffff);
        assert_eq!(light, [0xffffff, 0xffffff, 0]);
    }
    use super::*;

    #[test]
    fn the_handbook_has_the_menus_and_needs_no_network() {
        let h = handbook("news", &[(32837, "Ctrl-<".to_string())].into_iter().collect());
        assert!(h.contains(r#""page":"news""#) && h.contains(r#"[1,"Getting Started (Handbook)","Ctrl-\u003c"]"#) && !h.contains("<!--arcticfox-->"));
        assert!(!h.contains("src=\"http") && !h.contains("href=\"http") && !h.contains("url(http"));
        assert!(h.contains(concat!("## ", env!("CARGO_PKG_VERSION"), " (")));
    }
    #[test]
    fn the_closing_question_names_only_real_changes() {
        let t = exit_text(&["Day", "Levels.afs"]);
        assert!(t.starts_with("Save changes") && t.contains("Day\nLevels.afs"));
        let t = exit_text(&[]);
        assert!(!t.contains("Save") && t.contains("no unsaved changes"));
    }

    #[test]
    fn ids_of_a_collection_are_shifted() {
        assert_eq!(shift_text("AND(ID2.SG1 > id10.sg3, GRID2.SG1, ID0.SG1, C > ID2)", 5), "AND(ID7.SG1 > id15.sg3, GRID2.SG1, ID0.SG1, C > ID2)");
    }
    #[test]
    fn every_indicator_of_the_heatmap_has_its_menu_entry() {
        let mut found: Vec<String> = items().filter(|i| (59_100..=59_299).contains(&i.id)).map(|i| heat_of(i.id).unwrap_or_else(|| panic!("{}", i.label))).collect();
        let mut all: Vec<String> = crate::heat::ids().map(str::to_string).collect();
        found.sort();
        all.sort();
        assert_eq!(found, all);
    }
    #[test]
    fn menu_text_is_well_formed() {
        let v: Vec<Item> = items().collect();
        assert!(v.len() > 650);
        assert_eq!(items_top().len(), 14);
        assert!(v.windows(2).all(|w| w[1].depth <= w[0].depth + 1), "a submenu may only be one level deeper");
        assert_eq!(label(32804), "Indicators");
    }
    #[test]
    fn shortcuts_are_read_from_the_menu() {
        let k = shortcuts(&Settings::default());
        let m = |c, s, a| Mods { ctrl: c, shift: s, alt: a };
        assert_eq!((k.get(&(m(false, false, false), 0x7a)), k.get(&(m(true, false, true), b'G' as u16)), k.get(&(m(true, false, false), b'S' as u16))), (Some(&32785), Some(&33593), Some(&32869)));
        let every: Vec<&str> = items().filter(|i| !i.key.is_empty()).map(|i| i.key).collect();
        assert!(every.iter().all(|k| key_code(k).is_some()), "{:?}", every.iter().find(|k| key_code(k).is_none()));
    }
    #[test]
    fn every_drawing_tool_of_the_menu_exists() {
        let mut on = false;
        for i in items().filter(|i| i.depth >= 1) {
            if i.id > 0 && i.label.ends_with(" Config") { assert!(tool_config(i.id).is_some(), "{}", i.label); }
            on |= i.id == 32809;
            if i.id == 34977 || i.id == 33150 { on = false; }
            if on && i.id > 0 && !matches!(i.id, 34357 | 34977..=34980 | 35581) { assert!(tools::by_id(i.id).is_some(), "{}", i.label); }
        }
    }
}
