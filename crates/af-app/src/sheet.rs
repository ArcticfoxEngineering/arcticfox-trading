use crate::chart::Chart;
use crate::data::Hub;
use crate::dlg::{Dlg, Prompt};
use crate::formula::{self, cell_name, cell_ref, Env, Val};
use crate::grid::formats;
use crate::model::*;
use crate::App;
use af_ui::gfx::lerp;
use af_ui::sys;
use af_ui::{rect, Align, Font, Hwnd, Rgb, Ui};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

const COLS: usize = 256;
const ROWS: usize = 20_000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Cell {
    pub text: String,
    pub fmt: Option<usize>,
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub face: usize,
    pub size: i32,
    pub align: usize,
    pub note: String,
    pub open: bool,
    pub edges: [u8; 4],
    pub edge: Option<Rgb>,
    pub free: bool,
}
type At = (usize, usize);
pub struct Clip {
    doc: Weak<RefCell<Doc>>,
    page: String,
    at: At,
    cut: bool,
    text: String,
    cells: Vec<Vec<Cell>>,
}
const REDO: u32 = 59_020;
const FIND: u32 = 59_021;
const DETACH: u32 = 59_022;
const REPLACE: u32 = 59_023;
const PROTECT: u32 = 59_024;
const QUOTE: [u32; 5] = [59_047, 59_048, 59_050, 59_052, 59_053];
const BORDERS: [&str; 7] = ["No Border", "Outline", "All Lines", "Top", "Right", "Bottom", "Left"];
const PROTECTED: &str = "This sheet is protected: only cells that are not locked can be changed (Spreadsheet > Protect Sheet)";
const ALIGN: [&str; 4] = ["Automatic", "Left", "Center", "Right"];
const SIZES: [i32; 13] = [0, 8, 9, 10, 11, 12, 13, 14, 16, 18, 20, 24, 32];
const OWN: usize = 100;
const OWN_FORMATS: [(&str, &str); 7] = [("1,234", "#,##0"), ("1,234.00", "#,##0.00"), ("12.34% Of 0.1234", "0.00%"), ("1.23E+04", "0.00E+00"), ("Date", "yyyy-mm-dd"), ("Time", "hh:mm:ss"), ("Date And Time", "yyyy-mm-dd hh:mm:ss")];
fn in_format(v: f64, f: usize) -> String {
    f.checked_sub(OWN).and_then(|k| OWN_FORMATS.get(k)).map_or_else(|| show(v, f), |p| formula::format(v, p.1))
}
const MENU: [u32; 41] = [34273, 0, 32842, 32841, 34288, 32843, 33835, REDO, 32871, 0, 34279, 34280, 34281, 34283, 0, 33642, 33643, 32867, 0, 32866, 33628, 34272, PROTECT, 0, 32859, 32860, 35620, 33679, 0, 33148, 33501, 33502, 0, 33651, 33652, 33653, 33654, 0, 32850, FIND, REPLACE];
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Page {
    pub name: String,
    #[serde(with = "as_list")]
    pub cells: BTreeMap<At, Cell>,
    pub widths: BTreeMap<usize, i32>,
    pub fixed: At,
    pub quote: bool,
    pub protect: bool,
    pub study: Option<(u32, u32)>,
}
mod as_list {
    use super::*;
    pub fn serialize<S: serde::Serializer>(m: &BTreeMap<At, Cell>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(m.iter().map(|(k, v)| (k.0, k.1, v)))
    }
    pub fn deserialize<'d, D: serde::Deserializer<'d>>(d: D) -> Result<BTreeMap<At, Cell>, D::Error> {
        Ok(Vec::<(usize, usize, Cell)>::deserialize(d)?.into_iter().filter(|x| x.0 < ROWS && x.1 < COLS).map(|x| ((x.0, x.1), x.2)).collect())
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Doc {
    pub pages: Vec<Page>,
    #[serde(skip)]
    undo: Vec<Step>,
    #[serde(skip)]
    redo: Vec<Step>,
    #[serde(skip)]
    changed: bool,
    #[serde(skip)]
    told: HashMap<(u32, u32), Vec<String>>,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    vals: HashMap<At, Val>,
    #[serde(skip)]
    auto: HashMap<At, usize>,
    #[serde(skip)]
    dates: HashMap<At, &'static str>,
    #[serde(skip)]
    ready: Option<usize>,
}
type Step = (usize, Vec<Rc<Page>>);

#[derive(Default, PartialEq)]
enum Drag {
    #[default]
    None,
    Sel,
    Col(usize, i32, i32),
}
pub struct Sheet {
    doc: Rc<RefCell<Doc>>,
    pub name: String,
    told: String,
    find: String,
    with: String,
    case: bool,
    whole: bool,
    swap: bool,
    border: (usize, usize, Rgb),
    refused: bool,
    seek: bool,
    free: bool,
    page: usize,
    cur: At,
    end: At,
    left: usize,
    edit: Option<String>,
    drag: Drag,
    props: bool,
    sorted: Option<(usize, bool)>,
}

pub const FIELDS: [&str; 17] = ["Description", "Last", "Net Change", "% Change", "Bid", "Ask", "Bid Size", "Ask Size", "Last Size", "Open", "High", "Low", "Volume", "Trades", "Prior Close", "Position", "Time"];

fn quote(h: &Hub, set: &Settings, pos: i32, f: &str) -> Option<(Val, Option<usize>)> {
    let price = Some(set.symbol(&h.sym).map_or(format_for(h.tick), |s| s.format));
    let p = |t: Option<i64>| t.map(|t| (Val::N(h.px(t)), price));
    let n = |v: Option<u64>| v.map(|v| (Val::N(v as f64), Some(11)));
    let q = |v: Option<u64>| v.map(|v| if h.unit == 1.0 { (Val::N(v as f64), Some(11)) } else { (Val::N(v as f64 * h.unit), Some(13)) });
    let last = h.last.as_ref().map(|l| l.px).or(h.close);
    let day = (h.day.0 != 0).then_some(h.day);
    match f.trim().to_uppercase().as_str() {
        "DESCRIPTION" => Some((Val::S(h.desc.clone()), None)),
        "LAST" => p(last),
        "NET CHANGE" | "CHANGE" => p(last.zip(h.prev.or(day.map(|d| d.1))).map(|(l, z)| l - z)),
        "% CHANGE" | "PERCENT CHANGE" => last.zip(h.prev.or(day.map(|d| d.1))).filter(|x| x.1 != 0).map(|(l, z)| (Val::N((l - z) as f64 / z as f64), Some(22))),
        "BID" => p(h.bid().map(|b| b.0)),
        "ASK" => p(h.ask().map(|b| b.0)),
        "BID SIZE" => q(h.bid().map(|b| b.1 as u64)),
        "ASK SIZE" => q(h.ask().map(|b| b.1 as u64)),
        "LAST SIZE" => q(h.last.as_ref().map(|l| l.qty as u64)),
        "OPEN" => p(day.map(|d| d.1)),
        "HIGH" => p(day.map(|d| d.2)),
        "LOW" => p(day.map(|d| d.3)),
        "VOLUME" => q(day.map(|d| d.4)),
        "TRADES" => n(day.map(|d| d.5 as u64)),
        "PRIOR CLOSE" => p(h.prev),
        "POSITION" => Some((Val::N(pos as f64), Some(11))),
        "TIME" => h.last.as_ref().map(|l| (Val::S(crate::draw::date_time(l.ts.div_euclid(1_000_000_000))[12..].to_string()), None)),
        _ => None,
    }
}

struct World<'a> {
    pages: &'a [Page],
    hubs: &'a HashMap<String, Hub>,
    charts: &'a HashMap<u32, Chart>,
    book: u32,
    set: &'a Settings,
    done: RefCell<HashMap<(usize, At), Val>>,
    open: RefCell<HashSet<(usize, At)>>,
    at: std::cell::Cell<(usize, At)>,
    needs: RefCell<Vec<(usize, At)>>,
}
impl World<'_> {
    fn page_of(&self, sheet: Option<&str>) -> Option<usize> {
        sheet.map_or(Some(self.at.get().0), |s| self.pages.iter().position(|p| p.name.eq_ignore_ascii_case(s)))
    }
    fn find(&self, k: (usize, At)) {
        formula::settle(k, &|k| self.done.borrow().contains_key(&k), &|k| self.work(k));
    }
    fn work(&self, k: (usize, At)) -> Vec<(usize, At)> {
        self.open.borrow_mut().insert(k);
        self.at.set(k);
        self.needs.borrow_mut().clear();
        let v = self.pages[k.0].cells.get(&k.1).map_or(Val::Blank, |x| {
            let t = x.text.trim();
            if t.len() > 1 && t.starts_with('=') { formula::parse(t).map_or(formula::NAME, |e| formula::eval(&e, self, 0)) } else { formula::read(&x.text) }
        });
        let mut n = self.needs.take();
        if n.is_empty() { self.done.borrow_mut().insert(k, v); return n; }
        n.retain(|n| { let circle = self.open.borrow().contains(n); if circle { self.done.borrow_mut().insert(*n, formula::REF); } !circle });
        n
    }
}
impl Env for World<'_> {
    fn cell(&self, sheet: Option<&str>, c: usize, r: usize) -> Val {
        let Some(pg) = self.page_of(sheet) else { return formula::REF };
        let k = (pg, (r, c));
        if let Some(v) = self.done.borrow().get(&k) { return v.clone(); }
        if !self.pages[pg].cells.contains_key(&k.1) { return Val::Blank; }
        self.needs.borrow_mut().push(k);
        formula::LATER
    }
    fn size(&self, sheet: Option<&str>) -> Option<(usize, usize)> { Some((COLS, self.pages[self.page_of(sheet)?].cells.keys().next_back().map_or(0, |k| k.0 + 1))) }
    fn here(&self) -> (usize, usize, usize) { let (r, c) = self.at.get().1; (c, r, 0) }
    fn func(&self, f: &str, a: &[Val]) -> Option<Val> {
        match f {
            "QUOTE" => quote(self.hubs.get(&a.first()?.text().to_uppercase())?, self.set, 0, &a.get(1)?.text()).map(|q| q.0),
            "CHART" => {
                let c = self.charts.values().find(|c| a.first().is_some_and(|a| c.num as f64 == a.num()) && c.book == self.book)?;
                let e = formula::parse(&a.get(1)?.text()).ok()?;
                Some(Val::N(c.eval(&e, None, false, self.hubs.get(&c.set.symbol))))
            }
            _ => None,
        }
    }
}
fn linked(charts: &HashMap<u32, Chart>, book: u32, (num, id): (u32, u32)) -> Option<(&Chart, usize)> {
    let c = charts.values().find(|c| c.num == num && c.book == book)?;
    Some((c, c.studies.iter().position(|s| s.set.id == id && crate::built::has_sheet(&s.def.id))?))
}
fn agree(told: &str, cell: &str, study: &str) -> String {
    if cell != told { cell.into() } else { study.into() }
}
fn shifted(f: &str, dr: i64, dc: i64) -> String { formula::refs(f, &|l| l.moved(dr, dc)) }
fn names(l: &formula::Link, sheet: &str) -> bool { l.sheet.as_ref().is_some_and(|s| s.eq_ignore_ascii_case(sheet)) }

impl Page {
    fn symbols(&self) -> impl Iterator<Item = String> + '_ {
        self.cells.range((1, 0)..).filter(|x| x.0 .1 == 0 && self.quote).map(|x| x.1.text.trim().to_uppercase()).filter(|s| !s.is_empty())
    }
    fn list(&mut self, v: &[String]) {
        let old: Vec<At> = self.cells.range((1, 0)..).filter(|x| x.0 .1 == 0).map(|x| *x.0).collect();
        for k in old { self.set(k, ""); }
        for (k, s) in v.iter().enumerate() { self.set((k + 1, 0), s); }
    }
    fn set(&mut self, at: At, text: &str) {
        self.cells.entry(at).or_default().text = text.into();
        if self.cells[&at] == Cell::default() { self.cells.remove(&at); }
    }
    fn guarded(&self, new: &Page) -> Option<Page> {
        let rest = |p: &Page| Page { fixed: self.fixed, protect: true, cells: p.cells.iter().filter(|(k, _)| !self.cells.get(k).is_some_and(|c| c.free)).map(|(k, c)| (*k, c.clone())).collect(), ..p.clone() };
        if rest(self) != rest(new) { return None; }
        let mut out = Page { fixed: new.fixed, protect: new.protect, ..self.clone() };
        for (k, c) in out.cells.iter_mut().filter(|c| c.1.free) {
            let n = new.cells.get(k).cloned().unwrap_or_default();
            (c.text, c.note, c.open) = (n.text, n.note, n.open);
        }
        Some(out)
    }
}
impl Doc {
    fn splice(&mut self, page: usize, row: bool, n: usize, count: usize, add: bool) -> Result<(), String> {
        let to = |v: usize| if v < n { Some(v) } else if add { Some(v + count) } else if v < n + count { None } else { Some(v - count) };
        let k = |a: &At| if row { a.0 } else { a.1 };
        if add && self.pages[page].cells.iter().any(|(a, c)| !c.text.is_empty() && k(a) >= n && k(a) + count >= if row { ROWS } else { COLS }) { return Err("The last cells of the sheet would be lost".into()); }
        let name = self.pages[page].name.clone();
        for (q, g) in self.pages.iter_mut().enumerate() {
            for c in g.cells.values_mut() { c.text = formula::refs(&c.text, &|l| if l.sheet.is_none() && q == page || names(l, &name) { l.after(row, &to) } else { Some(l.clone()) }); }
        }
        let g = &mut self.pages[page];
        g.cells = std::mem::take(&mut g.cells).into_iter().filter_map(|(a, c)| Some((if row { (to(a.0)?, a.1) } else { (a.0, to(a.1)?) }, c))).filter(|(a, _)| a.0 < ROWS && a.1 < COLS).collect();
        if !row { g.widths = std::mem::take(&mut g.widths).into_iter().filter_map(|(c, w)| Some((to(c)?, w))).collect(); }
        let f = if row { &mut g.fixed.0 } else { &mut g.fixed.1 };
        *f = if !add { (0..*f).filter_map(to).count() } else if n < *f { *f + count } else { *f };
        Ok(())
    }
    fn snap(&self) -> Vec<Rc<Page>> {
        let last = self.undo.last().map(|s| &s.1);
        self.pages.iter().enumerate().map(|(k, p)| last.and_then(|l| l.get(k)).filter(|o| ***o == *p).cloned().unwrap_or_else(|| Rc::new(p.clone()))).collect()
    }
    fn keep(&mut self, page: usize, was: Vec<Rc<Page>>) {
        self.undo.push((page, was));
        if self.undo.len() > 60 { self.undo.remove(0); }
        self.redo.clear();
        (self.ready, self.changed) = (None, true);
    }
    fn back(&mut self, page: usize, redo: bool) -> Option<usize> {
        let now = self.snap();
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let (at, was) = from.pop()?;
        to.push((page, now));
        self.pages = was.iter().map(|p| (**p).clone()).collect();
        (self.ready, self.changed) = (None, true);
        Some(at)
    }
    fn export(&self, page: usize, by: char) -> String {
        let v: BTreeMap<At, String> = self.vals.keys().map(|k| (*k, self.shown(page, *k))).filter(|x| !x.1.is_empty()).collect();
        let Some((last, wide)) = v.keys().copied().reduce(|m, a| (m.0.max(a.0), m.1.max(a.1))) else { return String::new() };
        let one = |k: At| { let s = v.get(&k).map_or("", |s| s.as_str()); if s.contains([by, '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.into() } };
        (0..=last).map(|r| (0..=wide).map(|c| one((r, c))).collect::<Vec<_>>().join(&by.to_string()) + "\n").collect()
    }
    fn calc(&mut self, page: usize, a: &App) {
        let p = &self.pages[page];
        let w = World { pages: &self.pages, hubs: &a.data.hubs, charts: &a.charts, book: a.books.get(a.cur).map_or(0, |b| b.id), set: &a.set, done: Default::default(), open: Default::default(), at: Default::default(), needs: Default::default() };
        self.auto.clear();
        self.dates.clear();
        if p.quote {
            let heads: Vec<(usize, &str)> = p.cells.range((0, 1)..(1, 0)).map(|x| (x.0 .1, x.1.text.as_str())).collect();
            for (at, c) in p.cells.range((1, 0)..).filter(|x| x.0 .1 == 0) {
                let Some(h) = a.data.hubs.get(&c.text.trim().to_uppercase()) else { continue };
                let pos = a.trade.position(&h.sym).map_or(0, |p| p.net_qty);
                for (k, f) in &heads {
                    if p.cells.get(&(at.0, *k)).is_some_and(|c| !c.text.is_empty()) { continue; }
                    if let Some((v, f)) = quote(h, &a.set, pos, f) { w.done.borrow_mut().insert((page, (at.0, *k)), v); if let Some(f) = f { self.auto.insert((at.0, *k), f); } }
                }
            }
        }
        if let Some((c, k)) = p.study.and_then(|s| linked(&a.charts, w.book, s)) {
            let (heads, rows) = crate::built::sheet_rows(c, k);
            let mut done = w.done.borrow_mut();
            for (n, h) in heads.into_iter().enumerate() { done.insert((page, (1, n)), Val::S(h)); }
            for (r, v) in rows.into_iter().enumerate() {
                for (n, x) in v.into_iter().enumerate().take(COLS) {
                    if n == 0 { self.auto.insert((r + 2, 0), OWN + 6); } else if matches!(n, 1..=4 | 7) { self.auto.insert((r + 2, n), c.set.format); }
                    done.insert((page, (r + 2, n)), Val::N(x));
                }
            }
        }
        for (at, c) in &p.cells {
            w.find((page, *at));
            if let Some(f) = c.text.starts_with('=').then(|| formula::parse(&c.text).ok()).flatten().and_then(|e| formula::looks(&e)) { self.dates.insert(*at, f); }
        }
        self.vals = w.done.into_inner().into_iter().filter(|(k, _)| k.0 == page).map(|(k, v)| (k.1, v)).collect();
        self.ready = Some(page);
    }
    fn shown(&self, page: usize, at: At) -> String {
        let Some(v) = self.vals.get(&at) else { return String::new() };
        let c = self.pages[page].cells.get(&at);
        let Val::N(n) = v else { return v.text() };
        if !n.is_finite() { return v.text(); }
        if let Some(f) = c.and_then(|c| c.fmt).or(self.auto.get(&at).copied()) { return in_format(*n, f); }
        if let Some(f) = self.dates.get(&at) { return formula::format(*n, f); }
        c.map(|c| c.text.trim()).filter(|t| !t.is_empty() && !t.starts_with('=') && t.parse::<f64>().is_err()).map_or_else(|| v.text(), String::from)
    }
}

impl Sheet {
    fn with(mut doc: Doc, name: &str) -> Sheet {
        for p in &mut doc.pages { p.cells.retain(|_, c| *c != Cell::default()); }
        Sheet::of(Rc::new(RefCell::new(doc)), name)
    }
    fn of(doc: Rc<RefCell<Doc>>, name: &str) -> Sheet {
        Sheet { doc, name: name.into(), told: String::new(), find: String::new(), with: String::new(), case: false, whole: false, swap: false, border: (1, 0, 0), refused: false, seek: false, free: false, page: 0, cur: (0, 0), end: (0, 0), left: 0, edit: None, drag: Drag::None, props: false, sorted: None }
    }
    pub fn changed(&self) -> bool {
        self.doc.borrow().changed || self.edit.is_some()
    }
    pub fn title(&self) -> String {
        format!("{}{}", self.name, if self.changed() { " *" } else { "" })
    }
    pub fn symbols(&self) -> Vec<String> {
        self.doc.borrow().pages.iter().flat_map(|p| p.symbols().collect::<Vec<_>>()).collect()
    }
    pub fn live(&self) -> bool {
        self.doc.borrow().pages.get(self.page).is_some_and(|p| p.quote || p.study.is_some() || p.cells.values().any(|c| c.text.starts_with('=') && { let t = c.text.to_uppercase(); t.contains("QUOTE(") || t.contains("CHART(") }))
    }
    pub fn stale(&self) {
        self.doc.borrow_mut().ready = None;
    }
    pub fn save(&mut self, to: Option<PathBuf>) -> Result<(), String> {
        self.commit();
        let mut d = self.doc.borrow_mut();
        let free = || std::iter::once(self.name.clone()).chain((2..).map(|n| format!("{} {n}", self.name))).map(|n| PathBuf::from(n + ".afs")).find(|p| !p.exists());
        let Some(p) = to.or(d.path.clone()).or_else(free) else { return Err("There is no free file name".into()) };
        let bad = |e: String| format!("{}: {e}", p.display());
        if let Some(by) = separator(&p) {
            return write_safe(&p, &d.export(self.page, by)).map_err(|e| bad(e.to_string()));
        }
        write_safe(&p, &serde_json::to_string(&*d).map_err(|e| bad(e.to_string()))?).map_err(|e| bad(e.to_string()))?;
        self.name = stem(&p);
        (d.path, d.changed) = (Some(p), false);
        Ok(())
    }
    fn step<R>(&mut self, f: impl FnOnce(&mut Sheet, &mut Doc) -> R) -> R {
        let rc = self.doc.clone();
        let mut d = rc.borrow_mut();
        self.page = self.page.min(d.pages.len() - 1);
        let (at, was) = (self.page, d.snap());
        let r = f(self, &mut d);
        for p in &mut d.pages { p.cells.retain(|_, c| *c != Cell::default()); }
        if was[at].protect {
            match (was.len() <= d.pages.len()).then(|| was[at].guarded(&d.pages[at])).flatten() {
                Some(p) => d.pages[at] = p,
                None => { d.pages = was.iter().map(|p| (**p).clone()).collect(); (self.page, self.refused) = (at, true); }
            }
        }
        if was.len() != d.pages.len() || was.iter().zip(&d.pages).any(|(a, b)| **a != *b) { d.keep(at, was); }
        r
    }
    fn fresh(&mut self, a: &App) {
        let mut d = self.doc.borrow_mut();
        self.page = self.page.min(d.pages.len() - 1);
        if d.ready != Some(self.page) { d.calc(self.page, a); }
    }
    fn range(&self) -> (At, At) {
        ((self.cur.0.min(self.end.0), self.cur.1.min(self.end.1)), (self.cur.0.max(self.end.0), self.cur.1.max(self.end.1)))
    }
    fn go(&mut self, r: i64, c: i64, extend: bool) {
        let t = (r.clamp(0, ROWS as i64 - 1) as usize, c.clamp(0, COLS as i64 - 1) as usize);
        if extend { self.end = t; } else { (self.cur, self.end) = (t, t); }
    }
    fn commit(&mut self) {
        let Some(t) = self.edit.take() else { return };
        self.step(|s, d| d.pages[s.page].set(s.cur, &t));
    }
    fn width(p: &Page, c: usize) -> i32 {
        p.widths.get(&c).copied().unwrap_or(if p.quote && c == 0 { 120 } else { 92 })
    }

    fn tell(&mut self, a: &mut App) { if std::mem::take(&mut self.refused) { a.say(PROTECTED); } }
    pub fn cmd(&mut self, id: u32, w: Hwnd, a: &mut App) {
        self.run_cmd(id, w, a);
        self.tell(a);
    }
    fn run_cmd(&mut self, id: u32, w: Hwnd, a: &mut App) {
        self.commit();
        self.fresh(a);
        let (p, at) = (self.page, self.cur);
        let (from, to) = self.range();
        let rc = self.doc.clone();
        let cell = |k: At| rc.borrow().pages[p].cells.get(&k).cloned().unwrap_or_default();
        let ask = |a: &mut App, title: &'static str, label: &'static str, text: String| a.open_dlg(Dlg::Prompt(Prompt { title, label, text, id, fresh: false }));
        match id {
            34273 => self.edit = Some(cell(at).text),
            32866 | 33628 | 34272 => self.props = true,
            35620 => { let n = Sheet::width(&rc.borrow().pages[p], at.1); ask(a, "Column Width", "Width in pixels", n.to_string()); }
            33679 => self.step(|_, d| for c in from.1..=to.1 {
                let n = d.vals.keys().filter(|k| k.1 == c).map(|k| { let px = d.pages[p].cells.get(k).map_or(0, |x| x.size); d.shown(p, *k).chars().count() as f64 * if px > 0 { px as f64 } else { a.set.sheet_px } }).fold(0.0, f64::max);
                d.pages[p].widths.insert(c, (if n > 0.0 { n * 0.62 + 16.0 } else { 80.0 } as i32).clamp(30, 600));
            }),
            33148 => a.open_dlg(Dlg::Find(crate::dlg::Find { insert: 1, ..Default::default() })),
            33501 | 33502 => { let s = cell((at.0, 0)).text.trim().to_uppercase(); if s.contains('-') { a.open_chart(&s, "", 0.0, (id == 33501) as usize); } else { a.say("Column A of the selected row has no symbol"); } }
            35005 | 35006 => { let n = rc.borrow().pages.len(); self.page = (p + if id == 35006 { 1 } else { n - 1 }) % n; }
            34522 => { let n = rc.borrow().pages[p].name.clone(); ask(a, "Rename Sheet", "Name", n); }
            32896 => a.set.sheet_heads ^= true,
            32862 => a.set.sheet_grid ^= true,
            34528 => a.set.sheet_bars ^= true,
            34751 => a.set.sheet_auto ^= true,
            35565 => rc.borrow_mut().ready = None,
            32842 | 32841 | 34288 => {
                let cells: Vec<Vec<Cell>> = (from.0..=to.0).map(|r| (from.1..=to.1).map(|c| if id == 32841 { Cell { text: rc.borrow().shown(p, (r, c)), ..Default::default() } } else { cell((r, c)) }).collect()).collect();
                let text = cells.iter().map(|l| l.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n");
                sys::clip_text(w, &text);
                let page = rc.borrow().pages[p].name.clone();
                a.sheet_from = (id != 32841).then(|| Clip { doc: Rc::downgrade(&rc), page, at: from, cut: id == 32842, text, cells });
                if id == 32842 { let _ = self.act(32871); }
            }
            32843 => {
                let t = sys::clip_get(w);
                let clip = a.sheet_from.take().filter(|c| c.text.lines().eq(t.lines()));
                self.paste(clip.as_ref(), &t);
                a.sheet_from = clip.filter(|c| !c.cut);
            }
            33835 | REDO => {
                if let Some(n) = rc.borrow_mut().back(p, id == REDO) { self.page = n; } else { a.say(if id == REDO { "Nothing to redo" } else { "Nothing to undo" }); }
                if let Some(c) = &mut a.sheet_from { c.cut = false; }
            }
            32850 => ask(a, "Goto Cell", "Cell", cell_name(at.1, at.0)),
            FIND => ask(a, "Find", "Text", self.find.clone()),
            REPLACE => self.swap ^= true,
            33651 => ask(a, "Edit Comment", "Comment", cell(at).note),
            34523 => a.open_dlg(Dlg::Sheet(Box::new(Sheet { page: p, ..Sheet::of(rc.clone(), &self.name) }))),
            DETACH => {
                self.free ^= true;
                sys::show(w, sys::Show::Hide);
                if self.free { sys::hand_over(w, a.home(), 0); sys::hand_over(w, a.main, 0); } else { sys::hand_over(w, 0, a.main); }
                sys::show(w, sys::Show::Normal);
            }
            _ => if let Err(e) = self.act(id) { a.say(e) },
        }
    }
    fn act(&mut self, id: u32) -> Result<(), String> {
        let (at, (from, to)) = (self.cur, self.range());
        let all = || (from.0..=to.0).flat_map(move |r| (from.1..=to.1).map(move |c| (r, c)));
        self.step(|s, d| {
            let p = s.page;
            match id {
                32859 => { let f = &mut d.pages[p].fixed.0; *f = if *f == at.0 + 1 { 0 } else { at.0 + 1 }; }
                32860 => { let f = &mut d.pages[p].fixed.1; *f = if *f == at.1 + 1 { 0 } else { at.1 + 1 }; }
                34958 => d.pages[p].quote ^= true,
                PROTECT => d.pages[p].protect ^= true,
                32844 => {
                    let name = (d.pages.len() + 1..).map(|n| format!("Sheet{n}")).find(|n| !d.pages.iter().any(|p| p.name.eq_ignore_ascii_case(n))).unwrap_or_default();
                    d.pages.push(Page { name, ..Default::default() });
                    s.page = d.pages.len() - 1;
                }
                32845 => {
                    if d.pages.len() < 2 { return Err("The last sheet cannot be deleted".into()); }
                    let name = d.pages.remove(p).name;
                    for c in d.pages.iter_mut().flat_map(|g| g.cells.values_mut()) { c.text = formula::refs(&c.text, &|l| (!names(l, &name)).then(|| l.clone())); }
                    s.page = p.min(d.pages.len() - 1);
                }
                32867 => {
                    let down = s.sorted == Some((from.1, false));
                    s.sorted = Some((from.1, down));
                    let g = &mut d.pages[p];
                    let head = g.fixed.0.max(g.quote as usize);
                    let last = g.cells.keys().next_back().map_or(0, |k| k.0);
                    let (a0, a1) = if from.0 == to.0 { (head, last) } else { (from.0.max(head), to.0.min(last)) };
                    let kind = |v: &Val| match v { Val::N(_) => 0, Val::S(_) => 1, Val::B(_) => 2, _ => 3 };
                    let key = |r: usize| d.vals.get(&(r, from.1)).filter(|v| **v != Val::Blank).map(|v| (kind(v), v.num(), v.text().to_lowercase()));
                    let mut v: Vec<usize> = (a0..=a1).collect();
                    v.sort_by(|x, y| match (key(*x), key(*y)) {
                        (Some(x), Some(y)) => { let o = x.0.cmp(&y.0).then_with(|| if x.0 == 0 { x.1.total_cmp(&y.1) } else { x.2.cmp(&y.2) }); if down { o.reverse() } else { o } }
                        (x, y) => y.is_some().cmp(&x.is_some()),
                    });
                    let to: HashMap<usize, usize> = v.iter().enumerate().map(|(n, r)| (*r, a0 + n)).collect();
                    g.cells = std::mem::take(&mut g.cells).into_iter().map(|((r, c), mut x)| { let n = to.get(&r).copied().unwrap_or(r); x.text = shifted(&x.text, n as i64 - r as i64, 0); ((n, c), x) }).collect();
                }
                32871 => for k in all() { d.pages[p].cells.remove(&k); },
                34279 | 34281 => return d.splice(p, true, from.0, to.0 - from.0 + 1, id == 34279),
                34280 | 34283 => return d.splice(p, false, from.1, to.1 - from.1 + 1, id == 34280),
                33642 | 33643 => {
                    let (r0, c0) = (if from.0 == to.0 { from.0.saturating_sub(1) } else { from.0 }, if from.1 == to.1 { from.1.saturating_sub(1) } else { from.1 });
                    for (r, c) in all() {
                        let s = if id == 33642 { (r0, c) } else { (r, c0) };
                        if s == (r, c) { continue; }
                        match d.pages[p].cells.get(&s).cloned() { Some(mut x) => { x.text = shifted(&x.text, r as i64 - s.0 as i64, c as i64 - s.1 as i64); d.pages[p].cells.insert((r, c), x); } None => { d.pages[p].cells.remove(&(r, c)); } }
                    }
                }
                33652..=33654 => for k in all() { if let Some(c) = d.pages[p].cells.get_mut(&k) { c.open = id == 33652 && !c.note.is_empty(); if id == 33654 { c.note.clear(); } } },
                _ => {}
            }
            Ok(())
        })
    }
    fn paste(&mut self, clip: Option<&Clip>, text: &str) {
        let (from, to) = self.range();
        let me = Rc::as_ptr(&self.doc);
        let rows: Vec<Vec<Cell>> = clip.map_or_else(|| text.lines().map(|l| l.split('\t').map(|s| Cell { text: s.into(), ..Default::default() }).collect()).collect(), |c| c.cells.clone());
        let cut = clip.is_some_and(|c| c.cut);
        self.step(|s, d| {
            let p = s.page;
            let mut put = |at: At, x: &Cell, r: usize, c: usize| {
                if at.0 >= ROWS || at.1 >= COLS { return; }
                let Some(k) = clip else { return d.pages[p].set(at, &x.text) };
                let mut x = x.clone();
                if !cut { x.text = shifted(&x.text, at.0 as i64 - (k.at.0 + r) as i64, at.1 as i64 - (k.at.1 + c) as i64); }
                d.pages[p].cells.insert(at, x);
            };
            if !cut && rows.len() == 1 && rows[0].len() == 1 { for r in from.0..=to.0 { for c in from.1..=to.1 { put((r, c), &rows[0][0], 0, 0); } } }
            else { for (r, l) in rows.iter().enumerate() { for (c, x) in l.iter().enumerate() { put((from.0 + r, from.1 + c), x, r, c); } } }
            let Some(k) = clip.filter(|k| k.cut && k.doc.as_ptr() == me && k.page == d.pages[p].name) else { return };
            let end = (k.at.0 + rows.len() - 1, k.at.1 + rows[0].len() - 1);
            let by = (from.0 as i64 - k.at.0 as i64, from.1 as i64 - k.at.1 as i64);
            for (q, g) in d.pages.iter_mut().enumerate() {
                for c in g.cells.values_mut() { c.text = formula::refs(&c.text, &|l| Some(if (l.sheet.is_none() && q == p || names(l, &k.page)) && l.inside(k.at, end) { l.carried(by.0, by.1) } else { l.clone() })); }
            }
        });
    }
    fn text(&mut self, id: u32, t: &str) -> Result<(), String> {
        let (from, to) = self.range();
        match id {
            32850 => {
                let (c, r) = cell_ref(&t.trim().to_uppercase()).filter(|x| x.0 < COLS && x.1 < ROWS).ok_or(format!("There is no cell {t}"))?;
                self.go(r as i64, c as i64, false);
                self.seek = true;
                Ok(())
            }
            FIND => { (self.find, self.case, self.whole) = (t.into(), false, false); self.find_next(false) }
            _ => self.step(|s, d| {
                let p = s.page;
                match id {
                    35620 => { let w = t.trim().parse::<i32>().map_err(|_| format!("{t} is not a width"))?; for c in from.1..=to.1 { d.pages[p].widths.insert(c, w.clamp(20, 1000)); } }
                    34522 => {
                        let new = t.trim().replace(['\'', '!'], "");
                        if new.is_empty() || d.pages.iter().enumerate().any(|(q, g)| q != p && g.name.eq_ignore_ascii_case(&new)) { return Err(format!("A sheet cannot be named \"{new}\": the name is empty or in use")); }
                        let old = std::mem::replace(&mut d.pages[p].name, new.clone());
                        for c in d.pages.iter_mut().flat_map(|g| g.cells.values_mut()) { c.text = formula::refs(&c.text, &|l| { let mut n = l.clone(); if names(l, &old) { n.sheet = Some(new.as_str().into()); } Some(n) }); }
                    }
                    33651 => d.pages[p].cells.entry(s.cur).or_default().note = t.trim().into(),
                    _ => {}
                }
                Ok(())
            }),
        }
    }
    fn look(&mut self, old: &Cell, new: &Cell, plain: bool) {
        let (from, to) = self.range();
        self.step(|s, d| for r in from.0..=to.0 { for c in from.1..=to.1 {
            let x = d.pages[s.page].cells.entry((r, c)).or_default();
            if plain { *x = Cell { text: std::mem::take(&mut x.text), note: std::mem::take(&mut x.note), open: x.open, free: x.free, ..Default::default() }; continue; }
            if new.fmt != old.fmt { x.fmt = new.fmt; }
            if new.fg != old.fg { x.fg = new.fg; }
            if new.bg != old.bg { x.bg = new.bg; }
            if new.bold != old.bold { x.bold = new.bold; }
            if new.italic != old.italic { x.italic = new.italic; }
            if new.underline != old.underline { x.underline = new.underline; }
            if new.face != old.face { x.face = new.face; }
            if new.size != old.size { x.size = new.size; }
            if new.align != old.align { x.align = new.align; }
            if new.free != old.free { x.free = new.free; }
        } });
    }
    fn frame(&mut self, kind: usize, width: u8, color: Rgb) {
        let (from, to) = self.range();
        self.step(|s, d| for r in from.0..=to.0 { for c in from.1..=to.1 {
            let x = d.pages[s.page].cells.entry((r, c)).or_default();
            let outer = [r == from.0, c == to.1, r == to.0, c == from.1];
            if kind == 0 { (x.edges, x.edge) = ([0; 4], None); continue; }
            for (k, out) in outer.into_iter().enumerate() {
                if kind == 2 || out && (kind == 1 || kind == k + 3) { (x.edges[k], x.edge) = (width, Some(color)); }
            }
        } });
    }
    fn replace(&mut self, all: bool) -> Result<usize, String> {
        if self.find.is_empty() { return Ok(0); }
        let ((from, to), one) = (self.range(), self.cur == self.end);
        let n = self.step(|s, d| {
            let mut n = 0;
            for (_, x) in d.pages[s.page].cells.iter_mut().filter(|(k, _)| if all { one || (from.0..=to.0).contains(&k.0) && (from.1..=to.1).contains(&k.1) } else { **k == s.cur }) {
                let (t, hits) = swapped(&x.text, &s.find, &s.with, s.case, s.whole);
                if hits > 0 { (x.text, n) = (t, n + hits); }
            }
            n
        });
        if self.refused { return Ok(0); }
        if all && n == 0 { return Err(format!("\"{}\" was not found", self.find)); }
        if !all { self.find_next(true)?; }
        Ok(n)
    }
    fn find_next(&mut self, typed: bool) -> Result<(), String> {
        if self.find.is_empty() { return Ok(()); }
        let has = |t: &str| swapped(t, &self.find, "", self.case, self.whole).1 > 0;
        let hit = {
            let d = self.doc.borrow();
            let g = &d.pages[self.page];
            let mut v: Vec<At> = g.cells.keys().chain(d.vals.keys()).copied().collect();
            v.sort();
            v.dedup();
            let n = v.partition_point(|k| *k <= self.cur);
            v.rotate_left(n);
            v.into_iter().find(|k| g.cells.get(k).is_some_and(|c| has(&c.text)) || !typed && has(&d.shown(self.page, *k)))
        };
        let (r, c) = hit.ok_or(format!("\"{}\" was not found", self.find))?;
        self.go(r as i64, c as i64, false);
        self.seek = true;
        Ok(())
    }
    fn menu(&self, w: Hwnd, x: i32, y: i32) {
        let m = sys::menu_popup();
        for id in MENU { sys::menu_add(m, id, &if id == 0 { "---".into() } else { crate::cmd::label(id) }, true, false); }
        let (x, y) = sys::to_screen(w, x, y);
        sys::track(w, m, x, y);
    }

    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let t = u.t;
        let w = u.w;
        let mut r = u.c.bounds();
        self.page = self.page.min(self.doc.borrow().pages.len() - 1);
        if let Some(p) = &self.doc.borrow().path { self.name = stem(p); }
        let mut bar = r.top(u.px(36)).inset(u.px(5));
        let f = u.bold();
        u.c.text_in(bar.left(u.px(58)), &cell_name(self.cur.1, self.cur.0), f, t.accent, Align::Center);
        let mut b = bar.right(u.px(300));
        bar.right(u.px(8));
        let mut act = None;
        for (n, id) in [("Save", 1), ("Save As", 2), ("Format", 3), ("Symbol", 33148)] { let fw = u.font(); let ww = u.c.text_w(n, fw) + u.px(20); if u.button(b.left(ww), n) { act = Some(id); } b.left(u.px(5)); }
        let fid = u.id("formula");
        let (find_id, with_id) = (u.id("find"), u.id("with"));
        let asking = self.swap && (u.m.focus == find_id || u.m.focus == with_id);
        let grid = u.m.focus != fid && !asking;
        let ctrl = u.inp().mods.ctrl;
        if grid && self.edit.is_none() && !ctrl && u.inp().chars.iter().any(|c| !c.is_control()) { self.edit = Some(String::new()); }
        if self.edit.is_some() && grid { u.focus_end(fid); }
        if u.eat(0x1b) { self.edit = None; u.m.focus = 0; }
        let next = asking && u.eat(13);
        let (enter, tab) = (!asking && u.eat(13), !asking && u.eat(9));
        let mut s = self.edit.clone().unwrap_or_else(|| self.doc.borrow().pages[self.page].cells.get(&self.cur).map_or(String::new(), |c| c.text.clone()));
        if u.edit(fid, bar, &mut s) { self.edit = Some(s); }
        let sh = u.inp().mods.shift;
        let (cr, cc) = (self.cur.0 as i64, self.cur.1 as i64);
        if enter || tab {
            self.commit();
            u.m.focus = 0;
            if enter { self.go(cr + if sh { -1 } else { 1 }, cc, false); } else { self.go(cr, cc + if sh { -1 } else { 1 }, false); }
        } else if grid {
            let (er, ec) = if sh { (self.end.0 as i64, self.end.1 as i64) } else { (cr, cc) };
            let keys = u.inp().keys.clone();
            for (k, m) in keys {
                match (k, m.ctrl) {
                    (0x44, true) if m.alt => act = Some(DETACH),
                    (0x49, true) if m.alt => act = Some(33501),
                    (0x48, true) if m.alt => act = Some(33502),
                    (_, true) if m.alt => {}
                    (0x44, true) => act = Some(33642),
                    (0x52, true) => act = Some(33643),
                    (0x59, true) => act = Some(REDO),
                    (0x46, true) => act = Some(FIND),
                    (0x48, true) => act = Some(REPLACE),
                    (0x47, true) => act = Some(32850),
                    (0x72, _) => act = Some(4),
                    (0x26, false) => self.go(er - 1, ec, sh),
                    (0x28, false) => self.go(er + 1, ec, sh),
                    (0x25, false) => self.go(er, ec - 1, sh),
                    (0x27, false) => self.go(er, ec + 1, sh),
                    (0x21, false) => self.go(er - 25, ec, sh),
                    (0x22, false) => self.go(er + 25, ec, sh),
                    (0x24, c) => self.go(if c { 0 } else { er }, 0, sh),
                    (0x2e, _) => act = Some(32871),
                    (0x71, _) => act = Some(34273),
                    (0x43, true) => act = Some(34288),
                    (0x58, true) => act = Some(32842),
                    (0x56, true) => act = Some(32843),
                    (0x5a, true) => act = Some(33835),
                    (0x53, true) => act = Some(1),
                    (0x31, true) => act = Some(32860),
                    (0x32, true) => act = Some(32867),
                    (0x22, true) => act = Some(35006),
                    (0x21, true) => act = Some(35005),
                    _ => {}
                }
            }
        }
        if self.props {
            let mut q = r.top(u.px(34)).inset(u.px(4));
            let mut c =self.doc.borrow().pages[self.page].cells.get(&self.cur).cloned().unwrap_or_default();
            let old = c.clone();
            u.dim(q.left(u.px(96)), "Number Format");
            let id = u.id("fmt");
            let mut names = vec!["General".to_string()];
            names.extend(formats());
            let own = names.len();
            names.extend(OWN_FORMATS.iter().map(|f| f.0.to_string()));
            let mut n = c.fmt.map_or(0, |f| if f >= OWN { f - OWN + own } else { f + 1 });
            if u.combo(id, q.left(u.px(150)), &mut n, &names) { c.fmt = if n >= own { Some(n - own + OWN) } else { n.checked_sub(1) }; }
            q.left(u.px(8));
            u.dim(q.left(u.px(32)), "Font");
            let (face, size, side) = (u.id("face"), u.id("size"), u.id("align"));
            u.combo(face, q.left(u.px(120)), &mut c.face, &crate::tools::FACES.map(String::from));
            q.left(u.px(4));
            let mut n = SIZES.iter().position(|s| *s == c.size).unwrap_or(0);
            if u.combo(size, q.left(u.px(64)), &mut n, &SIZES.map(|s| if s == 0 { "Auto".into() } else { s.to_string() })) { c.size = SIZES[n]; }
            for (n, v) in [("B", &mut c.bold), ("I", &mut c.italic), ("U", &mut c.underline)] { q.left(u.px(4)); if u.toggle(q.left(u.px(26)), n, *v) { *v = !*v; } }
            q.left(u.px(8));
            u.combo(side, q.left(u.px(90)), &mut c.align, &ALIGN.map(String::from));
            for (n, v, d) in [("Text", &mut c.fg, t.text), ("Background", &mut c.bg, t.field)] { q.left(u.px(12)); let f = u.font(); let ww = u.c.text_w(n, f) + u.px(8); u.dim(q.left(ww), n); let mut x = v.unwrap_or(d); let id = u.id(n); if u.color(id, q.left(u.px(40)), &mut x) { *v = Some(x); } }
            q.left(u.px(12));
            let plain = u.button(q.left(u.px(60)), "Plain");
            let mut q = r.top(u.px(34)).inset(u.px(4));
            u.dim(q.left(u.px(96)), "Border");
            let (kind, wide, color) = (u.id("border"), u.id("border w"), u.id("border c"));
            u.combo(kind, q.left(u.px(120)), &mut self.border.0, &BORDERS.map(String::from));
            q.left(u.px(4));
            u.combo(wide, q.left(u.px(90)), &mut self.border.1, &["Thin", "Medium", "Thick"].map(String::from));
            q.left(u.px(4));
            let mut x = if self.border.2 == 0 { t.text } else { self.border.2 };
            if u.color(color, q.left(u.px(40)), &mut x) { self.border.2 = x; }
            q.left(u.px(4));
            if u.button(q.left(u.px(96)), "Set Border") { self.frame(self.border.0, self.border.1 as u8 + 1, x); u.again(); }
            q.left(u.px(16));
            let mut lock = !c.free;
            if u.check(q.left(u.px(120)), "Locked Cell", &mut lock) { c.free = !lock; }
            let mut on = self.doc.borrow().pages[self.page].protect;
            if u.check(q.left(u.px(140)), "Protect Sheet", &mut on) { act = Some(PROTECT); }
            if c != old || plain { self.look(&old, &c, plain); u.again(); }
        }
        if self.swap {
            let mut q = r.top(u.px(34)).inset(u.px(4));
            u.dim(q.left(u.px(40)), "Find");
            u.edit(find_id, q.left(u.px(170)), &mut self.find);
            q.left(u.px(8));
            u.dim(q.left(u.px(90)), "Replace With");
            u.edit(with_id, q.left(u.px(170)), &mut self.with);
            q.left(u.px(8));
            u.check(q.left(u.px(110)), "Match Case", &mut self.case);
            u.check(q.left(u.px(110)), "Whole Cell", &mut self.whole);
            let mut hit = next.then_some(0);
            for (k, n) in ["Find Next", "Replace", "Replace All", "Close"].into_iter().enumerate() { let f = u.font(); let ww = u.c.text_w(n, f) + u.px(20); if u.button(q.left(ww), n) { hit = Some(k); } q.left(u.px(5)); }
            if hit.is_some() { self.commit(); self.fresh(a); u.again(); }
            match hit {
                Some(0) => if let Err(e) = self.find_next(false) { a.say(e); },
                Some(1) => if let Err(e) = self.replace(false) { a.say(e); },
                Some(2) => match self.replace(true) { Ok(n) if n > 0 => a.say(format!("{n} replaced")), Ok(_) => {} Err(e) => a.say(e) },
                Some(_) => { self.swap = false; u.m.focus = 0; }
                None => {}
            }
        }
        let mut tabs = r.bottom(u.px(28));
        u.fill(tabs, t.panel);
        let names: Vec<String> = self.doc.borrow().pages.iter().map(|p| p.name.clone()).collect();
        for (i, n) in names.iter().enumerate() {
            let f = u.font();
            let ww = u.c.text_w(n, f) + u.px(24);
            let q = tabs.left(ww);
            let on = i == self.page;
            u.fill(q, if on { t.raised } else { t.panel });
            if on { u.fill(rect(q.x, q.y, q.w, u.px(2)), t.accent); }
            u.c.text_in(q, n, f, if on { t.text } else { t.dim }, Align::Center);
            if u.clicked(q) && !on { self.commit(); self.page = i; self.doc.borrow_mut().ready = None; (self.cur, self.end) = ((0, 0), (0, 0)); u.again(); }
        }
        if u.button(tabs.left(u.px(30)).inset(u.px(3)), "+") { act = Some(32844); }
        let bars = a.set.sheet_bars;
        if bars {
            let mut arrows = tabs.right(u.px(66)).inset(u.px(3));
            if u.button(arrows.left(u.px(28)), "\u{25C2}") { self.left = self.left.saturating_sub(1); }
            arrows.left(u.px(4));
            if u.button(arrows.left(u.px(28)), "\u{25B8}") { self.left = (self.left + 1).min(COLS - 1); }
        }
        let px = u.px(a.set.sheet_px as i32);
        let rh = px.max(u.px(self.doc.borrow().pages[self.page].cells.values().map(|c| c.size).max().unwrap_or(0).min(96))) + u.px(9);
        let heads = a.set.sheet_heads;
        let (hw, hh) = if heads { (u.px(46), rh) } else { (0, 0) };
        let (page, fixed) = { let d = self.doc.borrow(); (self.page, d.pages[self.page].fixed) };
        u.fill(r, t.field);
        let body = rect(r.x + hw, r.y + hh, r.w - hw, r.h - hh);
        let top = body.y + fixed.0 as i32 * rh;
        let used = self.doc.borrow().pages[page].cells.keys().map(|k| k.0).max().unwrap_or(0).max(self.cur.0).max(self.end.0) + 60;
        let area = rect(body.x, top, body.w, body.b() - top);
        let sid = u.id("rows");
        let moved = u.inp().keys.iter().any(|k| (0x21..=0x28).contains(&k.0)) || enter || tab || std::mem::take(&mut self.seek);
        {
            let y = if bars { u.scroll(sid, area, used as i32 * rh) } else { let y = (u.m.scroll_at(sid) - if area.has(u.inp().mx, u.inp().my) { u.inp().wheel * rh * 3 / 120 } else { 0 }).clamp(0, (used as i32 * rh - area.h).max(0)); u.m.scroll_to(sid, y); y };
            if moved && self.end.0 >= fixed.0 { let want = (self.end.0 - fixed.0) as i32 * rh; let n = if want < y { want } else if want + rh * 2 > y + area.h { want + rh * 2 - area.h } else { y }; u.m.scroll_to(sid, n); } }
        let first = fixed.0 + (u.m.scroll_at(sid) / rh) as usize;
        if moved { if self.end.1 < self.left.max(fixed.1) && self.end.1 >= fixed.1 { self.left = self.end.1; } }
        let mut d = self.doc.borrow_mut();
        let layout = |left: usize, p: &Page| -> Vec<(usize, i32, i32)> { let mut x = body.x; let mut v = vec![]; for c in (0..fixed.1).chain(left.max(fixed.1)..COLS) { let w = u.px(Sheet::width(p, c)); v.push((c, x, w)); x += w; if x > body.r() { break; } } v };
        let mut cols = layout(self.left, &d.pages[page]);
        while moved && self.end.1 > fixed.1 && cols.last().is_some_and(|l| l.0 <= self.end.1 && l.1 + l.2 > body.r()) && self.left < self.end.1 { self.left += 1; cols = layout(self.left, &d.pages[page]); }
        if d.ready != Some(page) { d.calc(page, a); }
        let rows: Vec<(usize, i32)> = (0..fixed.0).map(|k| (k, body.y + k as i32 * rh)).chain((0..).map(|k| (first + k, top + k as i32 * rh)).take_while(|x| x.1 < body.b() && x.0 < ROWS)).collect();
        let (from, to) = self.range();
        let (mx, my, press, down, dbl) = { let i = u.inp(); (i.mx, i.my, i.press, i.down, i.dbl) };
        let at = |x: i32, y: i32| -> Option<At> { Some((rows.iter().find(|r| y >= r.1 && y < r.1 + rh)?.0, cols.iter().find(|c| x >= c.1 && x < c.1 + c.2)?.0)) };
        let clip = u.c.clip(body);
        for (row, y) in &rows {
            for (c, x, w) in &cols {
                let q = rect(*x, *y, *w, rh);
                let cell = d.pages[page].cells.get(&(*row, *c));
                let sel = (from.0..=to.0).contains(row) && (from.1..=to.1).contains(c);
                if let Some(b) = cell.and_then(|c| c.bg) { u.c.fill(q, b); }
                if sel { u.c.fill_a(q, t.accent, 0.14); }
                if a.set.sheet_grid { u.c.hline(q.x, q.r(), q.b() - 1, lerp(t.field, t.line, 0.8)); u.c.vline(q.r() - 1, q.y, q.b(), lerp(t.field, t.line, 0.8)); }
                let s = d.shown(page, (*row, *c));
                if !s.is_empty() {
                    let n = matches!(d.vals.get(&(*row, *c)), Some(Val::N(_)));
                    let chg = n && d.pages[page].quote && *row > 0 && d.pages[page].cells.get(&(0, *c)).is_some_and(|h| h.text.to_uppercase().contains("CHANGE"));
                    let auto = if chg { let v = d.vals[&(*row, *c)].num(); if v > 0.0 { t.up } else if v < 0.0 { t.down } else { t.text } } else if d.pages[page].quote && (*row == 0 || *c == 0) { t.accent } else { t.text };
                    let plain = Cell::default();
                    let x = cell.unwrap_or(&plain);
                    let bold = x.bold || d.pages[page].quote && *row == 0;
                    let font = Font { face: crate::tools::FACES[x.face.min(crate::tools::FACES.len() - 1)], px: if x.size > 0 { u.px(x.size.min(96)) } else { px }, weight: if bold { 600 } else { 400 } + if x.italic { 1000 } else { 0 } + if x.underline { 2000 } else { 0 } };
                    let al = match x.align { 1 => Align::Left, 2 => Align::Center, 3 => Align::Right, _ => if n { Align::Right } else { Align::Left } };
                    u.c.text_in(rect(q.x + 5, q.y, q.w - 10, q.h), &s, font, x.fg.unwrap_or(auto), al);
                }
                if let Some(x) = cell.filter(|c| c.edges != [0; 4]) {
                    let q2 = x.edge.unwrap_or(t.text);
                    let n = x.edges.map(|e| if e == 0 { 0 } else { u.px(e.min(3) as i32).max(1) });
                    for z in [rect(q.x, q.y, q.w, n[0]), rect(q.r() - n[1], q.y, n[1], q.h), rect(q.x, q.b() - n[2], q.w, n[2]), rect(q.x, q.y, n[3], q.h)] { if z.w > 0 && z.h > 0 { u.c.fill(z, q2); } }
                }
                if let Some(c) = cell.filter(|c| !c.note.is_empty()) {
                    let k = 5.0 * u.s;
                    u.c.poly(&[(q.r() as f32 - k, q.y as f32), (q.r() as f32, q.y as f32), (q.r() as f32, q.y as f32 + k)], t.warn, 1.0);
                    if c.open || q.has(mx, my) { let f = u.small(); let ww = u.c.text_w(&c.note, f) + u.px(12); let z = rect(q.r() + 2, q.y, ww, f.px + u.px(9)); u.c.round(z, 4, Some(t.raised), Some(t.warn)); u.c.text_in(z, &c.note, f, t.text, Align::Center); }
                }
                if (*row, *c) == self.cur { u.c.frame(q, t.accent); }
            }
        }
        u.c.set_clip(clip);
        if fixed.0 > 0 { u.c.hline(r.x, r.r(), top - 1, t.accent2); }
        if fixed.1 > 0 { if let Some(c) = cols.iter().find(|c| c.0 + 1 == fixed.1) { u.c.vline(c.1 + c.2 - 1, r.y, r.b(), t.accent2); } }
        if heads {
            let old = u.c.clip(r);
            u.fill(rect(r.x, r.y, r.w, hh), t.raised);
            let f = u.small();
            for (c, x, w) in &cols { let n = cell_name(*c, 0); u.c.text_in(rect(*x, r.y, *w, hh).and(r), n.trim_end_matches('1'), f, if (from.1..=to.1).contains(c) { t.accent } else { t.dim }, Align::Center); u.c.vline(x + w - 1, r.y + 4, r.y + hh - 4, t.line); }
            for (n, y) in &rows { let q = rect(r.x, *y, hw, rh); u.fill(q, t.raised); u.c.text_in(q, &(n + 1).to_string(), f, if (from.0..=to.0).contains(n) { t.accent } else { t.dim }, Align::Center); }
            u.fill(rect(r.x, r.y, hw, hh), t.raised);
            u.c.set_clip(old);
        }
        if let Some(n) = self.edit.as_ref().filter(|t| t.starts_with('=')).and_then(|t| formula::hint(t)) {
            let f = u.small();
            let q = rect(bar.x, r.y, u.c.text_w(&n, f) + u.px(16), u.px(22));
            u.fill(q, t.raised);
            u.c.frame(q, t.accent2);
            u.c.text_in(q, &n, f, t.text, Align::Center);
        }
        let grip = cols.iter().find(|c| heads && !d.pages[page].protect && my >= r.y && my < r.y + hh && (mx - c.1 - c.2).abs() < u.px(4));
        if grip.is_some() { sys::set_cursor(sys::Cursor::SizeWe); }
        let shift = u.inp().mods.shift;
        let bar_area = mx >= body.r() - u.px(10) && bars;
        let right = u.inp().right && r.has(mx, my) && !bar_area;
        if (press || right) && r.has(mx, my) && u.m.focus != fid {
            let kept = |inside: bool| right && inside;
            if let (Some(g), true) = (grip, press) { self.drag = Drag::Col(g.0, Sheet::width(&d.pages[page], g.0), mx); } else if heads && my >= r.y && my < r.y + hh { if let Some(c) = cols.iter().find(|c| mx >= c.1 && mx < c.1 + c.2).filter(|c| !kept((from.1..=to.1).contains(&c.0) && from.0 == 0 && to.0 > 0)) { (self.cur, self.end) = ((0, c.0), (d.pages[page].cells.keys().next_back().map_or(0, |k| k.0).max(59), c.0)); } } else if heads && mx < r.x + hw { if let Some(n) = rows.iter().find(|n| my >= n.1 && my < n.1 + rh).filter(|n| !kept((from.0..=to.0).contains(&n.0) && to.1 == COLS - 1)) { (self.cur, self.end) = ((n.0, 0), (n.0, COLS - 1)); } }
        }
        match self.drag { Drag::Col(c, w0, x0) if down => { let w = (w0 + ((mx - x0) as f32 / u.s) as i32).clamp(20, 1000); let old = Sheet::width(&d.pages[page], c); if w != old { if old == w0 { let was = d.snap(); d.keep(page, was); } d.pages[page].widths.insert(c, w); u.again(); } } Drag::Sel if down => if let Some(p) = at(mx, my) { if p != self.end { self.end = p; u.again(); } }, Drag::None => {} _ => self.drag = Drag::None }
        drop(d);
        if press && !bar_area { if let Some(p) = at(mx, my).filter(|_| body.has(mx, my)) {
            if self.edit.is_some() { self.commit(); }
            u.m.focus = 0;
            if shift { self.end = p; } else { (self.cur, self.end) = (p, p); }
            self.drag = Drag::Sel;
            if dbl { act = Some(34273); }
            u.again();
        } }
        if right {
            if let Some(p) = at(mx, my).filter(|_| body.has(mx, my)) {
                self.commit();
                u.m.focus = 0;
                if !((from.0..=to.0).contains(&p.0) && (from.1..=to.1).contains(&p.1)) { (self.cur, self.end) = (p, p); }
            }
            self.menu(w, mx, my);
            u.again();
        }
        if let Some(id) = act {
            let saved = self.doc.borrow().path.is_some();
            match id {
                1 if saved => { let r = self.save(None); a.say(match r { Ok(()) => format!("Saved {}", self.name), Err(e) => e }); }
                1 | 2 => { self.commit(); sys::file_dialog(w, 9, true, "Save Spreadsheet", "Spreadsheets|*.afs|Values Of This Sheet|*.csv|Values As Text With Tabs|*.txt", &a.root, &format!("{}.afs", self.name), false); }
                3 => self.props ^= true,
                4 => if let Err(e) = self.find_next(false) { a.say(e); },
                id => self.cmd(id, w, a),
            }
            u.again();
        }
        self.tell(a);
        let title = self.title();
        if title != self.told { sys::set_title(w, &title); self.told = title; }
        if enter || tab || moved { u.again(); }
        true
    }
}

impl App {
    pub fn new_sheet(&mut self, id: u32) {
        let q = id != 32803;
        let open: Vec<String> = self.dlgs.values().filter_map(|d| match &d.0 { Dlg::Sheet(s) => Some(s.name.clone()), _ => None }).collect();
        let name = (1..).map(|n| format!("{}{n}", if q { "Quotes" } else { "Spreadsheet" })).find(|n| !open.contains(n) && !std::path::Path::new(&format!("{n}.afs")).exists()).unwrap_or_default();
        let mut p = Page { name: "Sheet1".into(), quote: q, ..Default::default() };
        if q {
            p.set((0, 0), "Symbol");
            for (k, f) in FIELDS.iter().enumerate() { p.set((0, k + 1), f); }
            p.widths = [(1, 190), (17, 80)].into_iter().collect();
            p.fixed = (1, 1);
            let mut s: Vec<String> = self.data.hubs.keys().cloned().collect();
            s.sort();
            for (k, s) in s.iter().enumerate() { p.set((k + 1, 0), s); }
        }
        let mut s = Sheet::with(Doc { pages: vec![p], ..Default::default() }, &name);
        if q { s.cur = (self.data.hubs.len() + 1, 0); s.end = s.cur; }
        self.open_dlg(Dlg::Sheet(Box::new(s)));
        self.sheets_tick();
    }
    pub fn open_sheet(&mut self, p: PathBuf) {
        let real = |p: &std::path::Path| std::fs::canonicalize(p).ok();
        let open = self.dlgs.iter().find(|d| matches!(&d.1 .0, Dlg::Sheet(s) if s.doc.borrow().path.as_ref().is_some_and(|q| real(q).is_some() && real(q) == real(&p)))).map(|d| *d.0);
        if let Some(w) = open { return sys::front(w); }
        let t = match std::fs::read_to_string(&p) { Ok(t) => t, Err(e) => return self.say(format!("{}: {e}", p.display())) };
        let doc = if let Some(by) = separator(&p) {
            let mut g = Page { name: "Sheet1".into(), ..Default::default() };
            for (r, l) in split_text(&t, by).into_iter().enumerate().take(ROWS) { for (c, s) in l.into_iter().enumerate().take(COLS) { if !s.is_empty() { g.set((r, c), &s); } } }
            Doc { pages: vec![g], ..Default::default() }
        } else {
            match serde_json::from_str::<Doc>(&t) { Ok(d) if !d.pages.is_empty() => Doc { path: Some(p.clone()), ..d }, _ => return self.say(format!("{} is not a spreadsheet", p.display())) }
        };
        self.open_dlg(Dlg::Sheet(Box::new(Sheet::with(doc, &stem(&p)))));
    }
    pub fn save_sheet(&mut self, w: Hwnd, p: PathBuf) {
        let Some((mut d, m)) = self.dlgs.remove(&w) else { return };
        if let Dlg::Sheet(s) = &mut d {
            s.commit();
            s.fresh(self);
            let r = s.save(Some(p.clone()));
            self.say(match r { Ok(()) => format!("Saved {}", p.display()), Err(e) => e });
        }
        self.dlgs.insert(w, (d, m));
    }
    pub fn sheet_state(&self, id: u32) -> Option<(bool, bool)> {
        if QUOTE.contains(&id) || matches!(id, 59049 | 59051) { return Some((self.sheet_win().and_then(|w| self.dlgs.get(&w)).is_some_and(|d| matches!(&d.0, Dlg::Sheet(s) if s.doc.borrow().pages.get(s.page).is_some_and(|p| p.quote))), id == 59051 && self.sheet_win().is_some_and(|w| self.on_top.contains(&w)))); }
        if !matches!(id, 32866 | 33628 | 34272 | 32859 | 32860 | 35620 | 33679 | 34958 | 33148 | 33501 | 33502 | 35005 | 35006 | 32844 | 34522 | 32845 | 32896 | 32862 | 34528 | 32867 | 34751 | 35565 | 34523 | 32842 | 32841 | 34288 | 32843 | 33835 | 32871 | 34279..=34283 | 33642 | 33643 | 32850 | 33651..=33654 | 34273 | 34961 | REDO | FIND | DETACH | REPLACE | PROTECT) { return None; }
        let Some((Dlg::Sheet(s), _)) = self.sheet_win().and_then(|w| self.dlgs.get(&w)) else { return Some((id == 34961, false)) };
        let d = s.doc.borrow();
        let p = &d.pages[s.page.min(d.pages.len() - 1)];
        let on = match id { 33835 => !d.undo.is_empty() || s.edit.is_some(), REDO => !d.redo.is_empty(), 32845 | 35005 | 35006 => d.pages.len() > 1, _ => true };
        let check = match id { 32859 => p.fixed.0 > 0, 32860 => p.fixed.1 > 0, 34958 => p.quote, PROTECT => p.protect, REPLACE => s.swap, 32896 => self.set.sheet_heads, 32862 => self.set.sheet_grid, 34528 => self.set.sheet_bars, 34751 => self.set.sheet_auto, DETACH => s.free, _ => false };
        Some((on, check))
    }
    pub fn sheet_win(&self) -> Option<Hwnd> {
        let is = |w: &Hwnd| matches!(self.dlgs.get(w), Some((Dlg::Sheet(_), _)));
        Some(self.sheet_on).filter(|w| is(w)).or(self.dlgs.keys().copied().find(is))
    }
    pub fn study_sheet(&mut self, k: u32, id: u32) {
        let Some(c) = self.charts.get(&k) else { return };
        let (link, book) = ((c.num, id), c.book);
        if self.books.get(self.cur).is_none_or(|b| b.id != book) { return; }
        let at = self.dlgs.iter_mut().find_map(|(w, d)| if let Dlg::Sheet(s) = &mut d.0 { let p = s.doc.borrow().pages.iter().position(|p| p.study == Some(link))?; s.page = p; s.stale(); Some(*w) } else { None });
        if let Some(w) = at { sys::redraw(w); return sys::front(w); }
        let mut p = Page { name: format!("Chart {}", link.0), study: Some(link), fixed: (2, 1), widths: [(0, 170)].into_iter().collect(), ..Default::default() };
        p.set((0, 0), &format!("{}  ID:{id}", c.title()));
        self.open_dlg(Dlg::Sheet(Box::new(Sheet::with(Doc { pages: vec![p], ..Default::default() }, &format!("Chart {} Study {id}", link.0)))));
        self.sheets_tick();
    }
    fn share_formulas(&mut self) {
        let Some(book) = self.books.get(self.cur).map(|b| b.id) else { return };
        let mut new: Vec<((u32, u32), usize, String)> = vec![];
        for (d, _) in self.dlgs.values() {
            let Dlg::Sheet(s) = d else { continue };
            let mut d = s.doc.borrow_mut();
            let Doc { pages, told, ready, .. } = &mut *d;
            for p in pages {
                let Some((link, (c, k))) = p.study.and_then(|l| Some((l, linked(&self.charts, book, l)?))) else { continue };
                let told = told.entry(link).or_insert_with(|| vec![String::new(); 16]);
                for (j, old) in told.iter_mut().enumerate() {
                    let raw = c.studies[k].ins().text(101 + j as u32).trim().to_string();
                    let study = if raw.is_empty() || raw.starts_with('=') { raw } else { format!("={raw}") };
                    let cell = p.cells.get(&(2, 10 + j)).map_or("", |c| c.text.trim()).to_string();
                    let t = agree(old, &cell, &study);
                    if t != cell { p.set((2, 10 + j), &t); *ready = None; }
                    if t != study { new.push((link, j, t.clone())); }
                    *old = t;
                }
            }
        }
        for (link, j, t) in new {
            let Some(key) = linked(&self.charts, book, link).map(|x| x.0.key) else { continue };
            let Some(s) = self.charts.get_mut(&key).and_then(|c| c.studies.iter_mut().find(|s| s.set.id == link.1)) else { continue };
            if let Some(n) = s.def.inputs.iter().position(|i| i.no == 101 + j as u32) { s.set.texts.insert(n, t); }
            self.calc(key, true);
        }
    }
    pub fn show_sheet(&mut self) {
        let own = self.active().and_then(|k| self.charts[&k].studies.iter().find(|s| crate::built::has_sheet(&s.def.id)).map(|s| (k, s.set.id)));
        if let Some((k, id)) = own { return self.study_sheet(k, id); }
        if let Some(w) = self.sheet_win() { sys::front(w); } else { self.say("No spreadsheet is open: File > New Spreadsheet makes one."); }
    }
    fn on_sheet(&mut self, f: impl FnOnce(&mut Sheet, Hwnd, &mut App)) {
        let Some(w) = self.sheet_win() else { return };
        let Some((mut d, m)) = self.dlgs.remove(&w) else { return };
        if let Dlg::Sheet(s) = &mut d { f(s, w, self); }
        self.dlgs.insert(w, (d, m));
        sys::redraw(w);
    }
    pub fn symbol_list(&mut self, save: bool, p: &std::path::Path) {
        let Some(Dlg::Sheet(s)) = self.sheet_win().and_then(|w| self.dlgs.get(&w)).map(|d| &d.0) else { return };
        if save {
            let v = s.symbols();
            let r = std::fs::write(p, v.join("\n") + "\n");
            return self.say(match r { Ok(()) => format!("Saved {} symbols to {}", v.len(), p.display()), Err(e) => format!("{}: {e}", p.display()) });
        }
        match std::fs::read_to_string(p) {
            Ok(t) => self.set_symbols(t.lines().map(|l| l.trim().to_uppercase()).filter(|l| !l.is_empty()).take(ROWS - 1).collect()),
            Err(e) => self.say(format!("{}: {e}", p.display())),
        }
    }
    fn set_symbols(&mut self, v: Vec<String>) {
        self.on_sheet(|s, _, a| { s.step(|s, d| d.pages[s.page].list(&v)); s.tell(a); });
        self.sheets_tick();
    }
    fn quote_cmd(&mut self, id: u32) {
        let Some(Dlg::Sheet(s)) = self.sheet_win().and_then(|w| self.dlgs.get(&w)).map(|d| &d.0) else { return };
        let (v, name) = (s.symbols(), s.name.clone());
        match id {
            59047 => sys::file_dialog(self.main, 11, true, "Save Symbol List", "Symbol Lists|*.txt", &self.root, &format!("{name}.txt"), false),
            59048 => sys::file_dialog(self.main, 12, false, "Load Symbol List", "Symbol Lists|*.txt|All Files|*.*", &self.root, "", false),
            59050 => self.set_symbols(vec![]),
            59052 => {
                let new: Vec<String> = v.iter().map(|s| rolled(s, crate::data::now().div_euclid(af_core::store::DAY))).collect();
                let n = v.iter().zip(&new).filter(|x| x.0 != x.1).count();
                if n > 0 { self.set_symbols(new); }
                self.say(format!("{n} symbols rolled over"));
            }
            _ => {
                let row = s.cur.0;
                let sym = s.doc.borrow().pages[s.page].cells.get(&(row, 0)).map_or(String::new(), |c| c.text.trim().to_uppercase());
                if row == 0 || !sym.contains('-') { return self.say("Choose the row of a symbol first"); }
                let tick = self.set.symbol(&sym).map_or(0.01, |x| x.tick);
                self.open_dlg(Dlg::AddAlert(SymAlert { symbol: sym, tick, field: 3, cmp: 4, sound: 1, ..Default::default() }));
            }
        }
    }
    pub fn sheet_cmd(&mut self, id: u32) {
        if QUOTE.contains(&id) { return self.quote_cmd(id); }
        self.on_sheet(|s, w, a| s.cmd(id, w, a));
        self.save_settings();
    }
    pub fn sheet_text(&mut self, id: u32, t: &str) {
        self.on_sheet(|s, _, a| { s.fresh(a); if let Err(e) = s.text(id, t) { a.say(e); } s.tell(a); });
    }
    pub fn insert_symbol(&mut self, sym: &str) {
        self.on_sheet(|s, _, a| {
            s.step(|s, d| d.pages[s.page].set(s.cur, sym));
            s.go(s.cur.0 as i64 + 1, s.cur.1 as i64, false);
            s.tell(a);
        });
        self.sheets_tick();
    }
    pub fn sheets_tick(&mut self) {
        self.share_formulas();
        let mut need = vec![];
        for (w, (d, _)) in &self.dlgs {
            let Dlg::Sheet(s) = d else { continue };
            need.extend(s.symbols().into_iter().filter(|s| s.contains('-') && !self.data.hubs.contains_key(s)));
            if self.set.sheet_auto && s.live() { s.stale(); sys::redraw(*w); }
        }
        for s in need { let (t, n) = self.set.symbol(&s).map_or((0.01, String::new()), |x| (x.tick, x.desc.clone())); self.data.open(&s, t, &n); self.data.ask(&s, t, af_core::Hist::D1, crate::data::now() - 10 * af_core::store::DAY, i64::MAX, false); }
    }
}
fn rolled(sym: &str, today: i64) -> String {
    crate::futures::rollover_day(sym, today).filter(|d| today >= *d).and_then(|_| crate::futures::better(sym, today)).unwrap_or_else(|| sym.into())
}
fn swapped(t: &str, find: &str, with: &str, case: bool, whole: bool) -> (String, usize) {
    let (v, q): (Vec<char>, Vec<char>) = (t.chars().collect(), find.chars().collect());
    if q.is_empty() || whole && v.len() != q.len() { return (t.into(), 0); }
    let same = |a: &char, b: &char| a == b || !case && a.to_lowercase().eq(b.to_lowercase());
    let (mut out, mut n, mut i) = (String::new(), 0, 0);
    while i < v.len() {
        if v.len() - i >= q.len() && v[i..].iter().zip(&q).all(|(a, b)| same(a, b)) { out += with; (n, i) = (n + 1, i + q.len()); } else { out.push(v[i]); i += 1; }
    }
    (out, n)
}
fn stem(p: &std::path::Path) -> String { p.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned()) }
fn separator(p: &std::path::Path) -> Option<char> {
    let e = p.extension()?.to_string_lossy().to_lowercase();
    match e.as_str() { "csv" => Some(','), "txt" => Some('\t'), _ => None }
}
fn split_text(t: &str, by: char) -> Vec<Vec<String>> {
    let (mut rows, mut v, mut s, mut q) = (vec![], vec![], String::new(), false);
    let mut i = t.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = i.next() {
        match c {
            '"' if q && i.peek() == Some(&'"') => { i.next(); s.push('"'); }
            '"' if q || s.is_empty() => q = !q,
            '\r' if !q => {}
            '\n' if !q => { v.push(std::mem::take(&mut s)); rows.push(std::mem::take(&mut v)); }
            c if c == by && !q => v.push(std::mem::take(&mut s)),
            c => s.push(c),
        }
    }
    if !s.is_empty() || !v.is_empty() { v.push(s); rows.push(v); }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world<'a>(p: &'a Page, h: &'a HashMap<String, Hub>, c: &'a HashMap<u32, Chart>, s: &'a Settings) -> World<'a> {
        World { pages: std::slice::from_ref(p), hubs: h, charts: c, book: 0, set: s, done: Default::default(), open: Default::default(), at: Default::default(), needs: Default::default() }
    }
    #[test]
    fn contracts_of_a_quote_board_roll_over() {
        let t = af_core::store::days_from_civil(2026, 12, 26);
        assert_eq!((rolled("ESU6-CME", t), rolled("ESH7-CME", t), rolled("AAPL-NQTV", t)), ("ESH7-CME".into(), "ESH7-CME".into(), "AAPL-NQTV".into()));
        let mut p = Page { quote: true, ..Default::default() };
        p.set((0, 0), "Symbol");
        p.list(&["A-X".into(), "B-X".into()]);
        p.list(&["C-X".into()]);
        assert_eq!((p.symbols().collect::<Vec<_>>(), p.cells[&(0, 0)].text.as_str()), (vec!["C-X".to_string()], "Symbol"));
    }
    #[test]
    fn formulas_of_a_study_and_its_sheet_agree() {
        assert_eq!(agree("", "", "=E3"), "=E3");
        assert_eq!(agree("=E3", "=C3", "=E3"), "=C3");
        assert_eq!(agree("=E3", "", "=E3"), "");
        assert_eq!(agree("=E3", "=E3", "=D3"), "=D3");
    }
    #[test]
    fn formulas_use_other_cells_and_survive_circles() {
        let mut p = Page::default();
        for (k, t) in [((0, 0), "2"), ((1, 0), "3"), ((2, 0), "=SUM(A1:A2)*B1"), ((0, 1), "=A1+2"), ((3, 0), "=A4+1"), ((4, 0), "ESH7-CME"), ((5, 0), "=1+")] { p.set(k, t); }
        let (h, c, s) = (HashMap::new(), HashMap::new(), Settings::default());
        for r in 10..12_000 { p.set((r, 2), &format!("=C{}+1", r + 2)); }
        let w = world(&p, &h, &c, &s);
        for k in p.cells.keys() { w.find((0, *k)); }
        let v = |c, r| w.cell(None, c, r);
        assert_eq!((v(0, 2), v(0, 4), v(0, 5), v(0, 3)), (Val::N(20.0), Val::S("ESH7-CME".into()), formula::NAME, formula::REF));
        assert_eq!(v(2, 10), Val::N(11_990.0), "a long chain from below");
    }
    #[test]
    fn copied_formulas_move_their_references() {
        assert_eq!(shifted("=A1+$B$2+C$3*SUM(A1:A5)&\"A1\"", 1, 2), "=C2+$B$2+E$3*SUM(C2:C6)&\"A1\"");
        assert_eq!((shifted("A1", 1, 1), shifted("=ID2.SG1+LOG10(4)", 3, 3)), ("A1".into(), "=ID2.SG1+LOG10(4)".into()));
    }
    fn sheet(cells: &[(At, &str)]) -> Sheet {
        let mut p = Page { name: "Sheet1".into(), ..Default::default() };
        for (k, t) in cells { p.set(*k, t); }
        Sheet::with(Doc { pages: vec![p], ..Default::default() }, "x")
    }
    fn at(s: &Sheet, k: At) -> String { s.doc.borrow().pages[s.page].cells.get(&k).map_or(String::new(), |c| c.text.clone()) }
    fn run(s: &mut Sheet, from: At, to: At, id: u32) {
        (s.cur, s.end) = (from, to);
        values(s);
        s.act(id).unwrap();
    }
    fn values(s: &Sheet) {
        let mut d = s.doc.borrow_mut();
        let (h, c, set) = (HashMap::new(), HashMap::new(), Settings::default());
        let w = world(&d.pages[s.page], &h, &c, &set);
        for k in d.pages[s.page].cells.keys() { w.find((0, *k)); }
        let v = w.done.into_inner().into_iter().map(|(k, v)| (k.1, v)).collect();
        d.vals = v;
    }
    fn back(s: &mut Sheet, redo: bool) -> bool {
        let n = s.doc.borrow_mut().back(s.page, redo);
        s.page = n.unwrap_or(s.page);
        n.is_some()
    }
    #[test]
    fn rows_and_columns_can_be_added_and_removed() {
        let mut s = sheet(&[((0, 0), "1"), ((1, 0), "2"), ((2, 0), "=A1+A2"), ((3, 0), "=SUM(A1:A2)")]);
        run(&mut s, (1, 0), (2, 0), 34279);
        assert_eq!((at(&s, (3, 0)), at(&s, (4, 0)), at(&s, (5, 0))), ("2".into(), "=A1+A4".into(), "=SUM(A1:A4)".into()));
        run(&mut s, (1, 0), (2, 0), 34281);
        assert_eq!((at(&s, (2, 0)), at(&s, (3, 0))), ("=A1+A2".into(), "=SUM(A1:A2)".into()));
        run(&mut s, (1, 0), (1, 0), 34281);
        assert_eq!((at(&s, (1, 0)), at(&s, (2, 0))), ("=A1+#REF!".into(), "=SUM(A1:A1)".into()), "a deleted cell has no name any more");
        s.doc.borrow_mut().pages[0].widths.insert(0, 50);
        run(&mut s, (0, 0), (0, 0), 34280);
        assert_eq!((at(&s, (2, 1)), s.doc.borrow().pages[0].widths.get(&1).copied()), ("=SUM(B1:B1)".into(), Some(50)));
        s.doc.borrow_mut().pages[0].set((ROWS - 1, 0), "x");
        (s.cur, s.end) = ((0, 0), (0, 0));
        assert!(s.act(34279).is_err() && at(&s, (ROWS - 1, 0)) == "x", "nothing falls off the end");
    }
    #[test]
    fn sorting_moves_whole_rows_with_their_formulas() {
        let mut s = sheet(&[((0, 0), "b"), ((0, 1), "=A1&1"), ((1, 0), "10"), ((1, 1), "=A2*$A$2"), ((3, 0), "9")]);
        run(&mut s, (0, 0), (3, 0), 32867);
        let col = |s: &Sheet| (0..4).map(|r| at(s, (r, 0))).collect::<Vec<_>>();
        assert_eq!(col(&s), ["9", "10", "b", ""]);
        assert_eq!((at(&s, (1, 1)), at(&s, (2, 1))), ("=A2*$A$2".into(), "=A3&1".into()));
        run(&mut s, (0, 0), (3, 0), 32867);
        assert_eq!(col(&s), ["b", "10", "9", ""], "the second time from the other end, empty rows stay last");
    }
    #[test]
    fn cells_are_filled_down_and_right() {
        let mut s = sheet(&[((0, 0), "=B1+$C$1"), ((0, 3), "7")]);
        run(&mut s, (0, 0), (2, 0), 33642);
        assert_eq!((at(&s, (1, 0)), at(&s, (2, 0))), ("=B2+$C$1".into(), "=B3+$C$1".into()));
        run(&mut s, (0, 3), (0, 5), 33643);
        run(&mut s, (1, 5), (1, 5), 33642);
        assert_eq!((at(&s, (0, 5)), at(&s, (1, 5))), ("7".into(), "7".into()), "a single cell takes the one above");
    }
    #[test]
    fn undo_and_redo_take_every_step() {
        let mut s = sheet(&[((0, 0), "1"), ((1, 0), "=A1")]);
        run(&mut s, (0, 0), (0, 0), 32844);
        assert_eq!((s.page, s.doc.borrow().pages.len()), (1, 2));
        s.edit = Some("=Sheet1!A1".into());
        s.commit();
        s.page = 0;
        s.text(34522, "Main").unwrap();
        assert_eq!(s.doc.borrow().pages[1].cells[&(0, 0)].text, "=Main!A1");
        assert!(s.text(34522, "sheet2").is_err(), "two sheets of one name");
        run(&mut s, (0, 0), (0, 0), 32845);
        assert_eq!(at(&s, (0, 0)), "=#REF!");
        assert!(s.act(32845).is_err());
        let old = Cell::default();
        s.look(&old, &Cell { bold: true, fmt: Some(13), ..old.clone() }, false);
        run(&mut s, (5, 5), (5, 5), 32871);
        assert_eq!(s.doc.borrow().undo.len(), 5, "what changes nothing is no step");
        assert!(back(&mut s, false) && back(&mut s, false));
        assert_eq!((s.page, s.doc.borrow().pages.len(), at(&s, (1, 0))), (0, 2, "=A1".into()), "a deleted sheet comes back");
        while back(&mut s, false) {}
        assert_eq!((s.doc.borrow().pages.len(), s.doc.borrow().pages[0].name.as_str()), (1, "Sheet1"));
        while back(&mut s, true) {}
        assert_eq!((s.doc.borrow().pages.len(), at(&s, (0, 0)), s.doc.borrow().pages[0].cells[&(0, 0)].bold), (1, "=#REF!".into(), true));
        back(&mut s, false);
        run(&mut s, (0, 0), (0, 0), 34958);
        assert!(!back(&mut s, true), "a new change ends the way forward");
    }
    #[test]
    fn copies_shift_and_cuts_take_their_references_along() {
        let mut s = sheet(&[((0, 0), "5"), ((0, 1), "=A1"), ((4, 0), "=B1")]);
        let mut clip = Clip { doc: Rc::downgrade(&s.doc), page: "Sheet1".into(), at: (0, 1), cut: false, text: "=A1".into(), cells: vec![vec![Cell { text: "=A1".into(), bold: true, ..Default::default() }]] };
        (s.cur, s.end) = ((1, 1), (2, 1));
        s.paste(Some(&clip), "");
        assert_eq!((at(&s, (1, 1)), at(&s, (2, 1)), s.doc.borrow().pages[0].cells[&(2, 1)].bold), ("=A2".into(), "=A3".into(), true));
        clip.cut = true;
        (s.cur, s.end) = ((9, 2), (9, 2));
        s.paste(Some(&clip), "");
        assert_eq!((at(&s, (9, 2)), at(&s, (4, 0))), ("=A1".into(), "=C10".into()));
        s.paste(None, "1\t2\n3");
        assert_eq!((at(&s, (9, 3)), at(&s, (10, 2))), ("2".into(), "3".into()));
    }
    #[test]
    fn a_protected_sheet_only_takes_text_in_free_cells() {
        let mut s = sheet(&[((0, 0), "1"), ((1, 0), "2"), ((1, 1), "3")]);
        (s.cur, s.end) = ((1, 0), (1, 0));
        s.look(&Cell::default(), &Cell { free: true, bold: true, ..Default::default() }, false);
        s.act(PROTECT).unwrap();
        s.step(|_, d| d.pages[0].set((1, 0), "20"));
        assert_eq!((at(&s, (1, 0)), s.refused), ("20".into(), false));
        run(&mut s, (1, 0), (1, 0), 32871);
        assert!(s.doc.borrow().pages[0].cells[&(1, 0)].bold && at(&s, (1, 0)).is_empty() && !s.refused);
        for id in [32871, 34279, 34281, 32867] {
            run(&mut s, (0, 0), (1, 1), id);
            assert!(std::mem::take(&mut s.refused) || id == 32867, "{id}");
            assert_eq!((at(&s, (0, 0)), at(&s, (1, 1))), ("1".into(), "3".into()));
        }
        s.act(PROTECT).unwrap();
        run(&mut s, (0, 0), (0, 0), 32871);
        assert!(at(&s, (0, 0)).is_empty() && !s.refused);
    }
    #[test]
    fn text_is_replaced_in_the_cells() {
        assert_eq!(swapped("Aa-a", "a", "xy", false, false), ("xyxy-xy".into(), 3));
        assert_eq!((swapped("Aa", "a", "b", true, false), swapped("aa", "a", "b", false, true)), (("Ab".into(), 1), ("aa".into(), 0)));
        let mut s = sheet(&[((0, 0), "=SUM(B1:B2)"), ((1, 0), "sum"), ((2, 0), "x")]);
        (s.find, s.with) = ("sum".into(), "MAX".into());
        assert_eq!(s.replace(false), Ok(1));
        assert_eq!((at(&s, (0, 0)), s.cur), ("=MAX(B1:B2)".into(), (1, 0)));
        assert_eq!((s.replace(true), at(&s, (1, 0)), s.replace(true).is_err()), (Ok(1), "MAX".into(), true));
    }
    #[test]
    fn borders_go_around_the_selection() {
        let mut s = sheet(&[((0, 0), "1")]);
        (s.cur, s.end) = ((0, 0), (1, 1));
        s.frame(1, 2, 7);
        let e = |s: &Sheet, k: At| s.doc.borrow().pages[0].cells.get(&k).map_or([0; 4], |c| c.edges);
        assert_eq!((e(&s, (0, 0)), e(&s, (1, 1))), ([2, 0, 0, 2], [0, 2, 2, 0]));
        s.frame(0, 1, 7);
        assert_eq!((e(&s, (0, 0)), s.doc.borrow().pages[0].cells.len()), ([0; 4], 1));
    }
    #[test]
    fn cells_show_what_they_are() {
        let mut s = sheet(&[((0, 0), "5%"), ((1, 0), "=1=1"), ((2, 0), "=1/0"), ((3, 0), "1234.5"), ((4, 0), "Total five")]);
        values(&s);
        let shown = |s: &Sheet, r| s.doc.borrow().shown(0, (r, 0));
        assert_eq!((0..4).map(|r| shown(&s, r)).collect::<Vec<_>>(), ["5%", "TRUE", "#DIV/0!", "1234.5"]);
        s.doc.borrow_mut().pages[0].cells.get_mut(&(3, 0)).unwrap().fmt = Some(OWN + 1);
        assert_eq!(shown(&s, 3), "1,234.50");
        s.text(FIND, "FIVE").unwrap();
        assert_eq!(s.cur, (4, 0));
        assert!(s.text(FIND, "six").is_err());
    }
    #[test]
    fn a_sheet_reads_back_from_its_file() {
        let mut s = sheet(&[((3, 1), "=1+1"), ((0, 0), "a,\"b\"")]);
        let new = Cell { fmt: Some(OWN), fg: Some(1), italic: true, face: 2, size: 18, align: 2, ..Default::default() };
        (s.cur, s.end) = ((3, 1), (3, 1));
        s.look(&Cell::default(), &new, false);
        s.text(33651, "note").unwrap();
        s.text(35620, "77").unwrap();
        for id in [33652, 32859, 32860, 34958] { s.act(id).unwrap(); }
        let dir = std::env::temp_dir().join(format!("af-sheet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("one.afs");
        assert!(s.changed());
        s.save(Some(p.clone())).unwrap();
        assert!(!s.changed() && s.name == "one");
        let d: Doc = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(d.pages, s.doc.borrow().pages);
        assert!(d.pages[0].cells[&(3, 1)].open && d.pages[0].fixed == (4, 2));
        s.doc.borrow_mut().changed = true;
        values(&s);
        s.save(Some(dir.join("two.csv"))).unwrap();
        assert!(s.changed() && s.name == "one", "values alone are not the spreadsheet");
        let t = std::fs::read_to_string(dir.join("two.csv")).unwrap();
        assert_eq!((split_text(&t, ',')[0][0].as_str(), split_text(&t, ',')[3][1].as_str()), ("a,\"b\"", "2"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(split_text("a,\"b,\"\"c\",,d\r\n\"x\ny\"", ','), [vec!["a", "b,\"c", "", "d"], vec!["x\ny"]]);
        let old: Doc = serde_json::from_str(r#"{"pages":[{"name":"Q","cells":[[1,2,{"text":"5","fmt":13,"fg":null,"bg":255,"bold":true,"note":"n"}]],"widths":{"1":190},"fixed":[1,1],"quote":true}]}"#).unwrap();
        assert!(old.pages[0].cells[&(1, 2)].bold && old.pages[0].widths[&1] == 190 && old.pages[0].quote, "files of earlier versions open");
    }
}
