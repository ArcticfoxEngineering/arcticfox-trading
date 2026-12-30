use crate::data::{Reading, now, Data, Hub, Job, MIN};
use crate::formula::{self, Env, Expr, Name};
use crate::model::*;
use crate::futures::{self, Leg};
use crate::{big, prof};
use af_chart::bars::{Opts, Period, Series};
use af_chart::heatmap::StoreSource;
use af_chart::study_host::{file_hash, CalcIn, HostData, Prices, StudyHost, StudyInfo, StudyInstance};
use af_core::store::DAY;
use af_core::{Bar, Hist, Nanos};
use af_sdk_sys::*;
use af_ui::{Hwnd, Rgb};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::CStr;
use std::path::PathBuf;
use std::rc::Rc;

pub const VISIBLE: usize = 200;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Num, Int, Bool, Color, List, Time, Date, Text, Study, Subgraph, Chart }

#[derive(Clone, Debug)]
pub struct InDef {
    pub no: u32,
    pub slot: usize,
    pub name: String,
    pub kind: Kind,
    pub def: f64,
    pub text: String,
    pub choices: Vec<String>,
    pub min: f64,
    pub max: f64,
}
#[derive(Clone, Debug)]
pub struct Def {
    pub id: String,
    pub name: String,
    pub inputs: Vec<InDef>,
    pub subs: Vec<(u32, String, bool, Sub)>,
    pub flags: u32,
    pub native: bool,
    pub own: bool,
    pub broken: bool,
}
pub const GROUPS: [&str; 5] = ["Candlestick: Default", "Candlestick: Other", "Heatmap: Default", "Heatmap: Other", "My Indicators"];
const NOT_SIERRA: [&str; 3] = ["arcticfox.t_harmonic", "arcticfox.t_elliott", "arcticfox.t_diverge"];
impl Def {
    pub fn in_group(&self, group: usize) -> bool {
        let id = self.id.as_str();
        if self.own || group > 3 { return self.own && group > 3; }
        let only = crate::heat::text(id).is_some();
        let heat = only || prof::is_vbp(id) || crate::opt::text(id).is_some() || [prof::TPO, crate::gex::GEX, crate::big::BIG, crate::news::NEWS, crate::regime::REGIME].contains(&id) || NOT_SIERRA.contains(&id);
        let sierra = id.starts_with(TABLED) && !NOT_SIERRA.contains(&id) || [prof::VBP, prof::TPO, crate::foot::NB].contains(&id) || crate::built::text(id).is_some();
        (if group < 2 { !only } else { heat }) && sierra == (group % 2 == 0)
    }
}

pub const PRICE: [&str; 11] = ["Open", "High", "Low", "Last", "Volume", "# of Trades", "OHLC Avg", "HLC Avg", "HL Avg", "Bid Volume", "Ask Volume"];
const TABLED: &str = "arcticfox.t_";

#[derive(Default)]
pub struct Library {
    host: StudyHost,
    pub defs: Vec<Rc<Def>>,
    seen: BTreeMap<PathBuf, std::time::SystemTime>,
    barred: BTreeMap<PathBuf, String>,
    pub renewed: Vec<String>,
}
fn names(d: &Def) -> Vec<String> {
    d.inputs.iter().map(|i| format!("i{}", i.name)).chain(d.subs.iter().map(|s| format!("s{}", s.1))).collect()
}
const ANEW: char = '\u{1}';
pub fn fit(set: &mut StudySet, d: &Def) {
    for n in &mut set.names { *n = n.replace("Volume by Price", "Volume Profile").replace("Volume By Price", "Volume Profile"); }
    if set.names.is_empty() || d.broken || set.names == names(d) { return; }
    let (ins, subs): (Vec<&str>, Vec<&str>) = (set.names.iter().filter_map(|n| n.strip_prefix('i')).collect(), set.names.iter().filter_map(|n| n.strip_prefix('s')).collect());
    let find = |v: &[&str], n: &str, nth: usize| v.iter().enumerate().filter(|(_, x)| x.trim_start_matches(ANEW) == n).nth(nth).filter(|(_, x)| !x.starts_with(ANEW)).map(|x| x.0);
    let old = |k: usize| find(&ins, &d.inputs[k].name, d.inputs[..k].iter().filter(|i| i.name == d.inputs[k].name).count());
    let inputs = d.inputs.iter().enumerate().map(|(k, i)| old(k).and_then(|k| set.inputs.get(k)).copied().unwrap_or(i.def)).collect();
    let texts = d.inputs.iter().enumerate().filter(|(_, i)| i.kind == Kind::Text).map(|(k, i)| (k, old(k).and_then(|k| set.texts.get(&k)).unwrap_or(&i.text).clone())).collect();
    let looks = d.subs.iter().enumerate().map(|(k, s)| find(&subs, &s.1, d.subs[..k].iter().filter(|x| x.1 == s.1).count()).and_then(|k| set.subs.get(k)).unwrap_or(&s.3).clone()).collect();
    (set.inputs, set.texts, set.subs, set.names) = (inputs, texts, looks, names(d));
}
impl Library {
    pub fn load(dir: &std::path::Path) -> (Library, Vec<String>) {
        let mut l = Library::default();
        let mut notes = vec![];
        for n in ["arcticfox_studies_64.dll", "arcticfox_indicators_64.dll"] {
            if let Err(e) = l.host.load(&dir.join(n), Some(&dir.join("Indicators/.loaded")), true) { notes.push(format!("{n}: {e}")); }
        }
        l.scan(dir, &mut notes);
        l.index();
        l.renewed.clear();
        (l, notes)
    }
    pub fn scan(&mut self, dir: &std::path::Path, notes: &mut Vec<String>) -> bool {
        let folder = dir.join("Indicators");
        let (mut changed, mut here) = (false, std::collections::BTreeSet::new());
        for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let p = e.path();
            let script = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("afi"));
            if !script && !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dll")) { continue; }
            let Some(t) = e.metadata().ok().and_then(|m| m.modified().ok()) else { continue };
            here.insert(p.clone());
            if self.seen.insert(p.clone(), t) == Some(t) && !self.barred.get(&p).is_some_and(|h| af_cli::trusted(&folder, h)) { continue; }
            if script {
                let (name, r) = (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), self.script(&p));
                notes.push(match r { Ok(()) => format!("Loaded indicator {name}"), Err(e) => format!("{name}, {e}") });
                changed = true;
                continue;
            }
            self.barred.remove(&p);
            let hash = file_hash(&p);
            if !hash.as_ref().is_ok_and(|h| af_cli::trusted(&folder, h)) {
                if let Ok(h) = hash { self.barred.insert(p.clone(), h); }
                notes.push(format!("Untrusted indicator DLL {0}: run `arcticfox indicator trust \"{0}\"` to allow it", p.display()));
                continue;
            }
            self.host.unload(&p);
            match self.host.load(&p, Some(&folder.join(".loaded")), false) {
                Ok(()) => { notes.push(format!("Loaded indicator DLL {}", p.display())); changed = true; self.renewed.extend(self.host.of(&p)); }
                Err(e) => notes.push(format!("Indicator DLL {}: {e}", p.display())),
            }
        }
        let gone: Vec<PathBuf> = self.seen.keys().filter(|p| !here.contains(*p)).cloned().collect();
        for p in gone { self.seen.remove(&p); changed |= self.host.unload(&p); }
        if changed { self.index(); }
        changed
    }
    fn script(&mut self, p: &std::path::Path) -> Result<(), String> {
        let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let id = format!("own.{stem}");
        let r = std::fs::read(p).map_err(|e| e.to_string()).and_then(|t| af_script::compile(&String::from_utf8_lossy(&t), &stem).map_err(|f| f.to_string()));
        match r {
            Ok(s) => {
                self.host.script(p, StudyInfo::script(&id, &s.name.clone(), af_script::starter(Rc::new(s))));
                self.renewed.push(id);
                Ok(())
            }
            Err(e) => {
                if self.host.of(p).is_empty() { self.host.script(p, StudyInfo::script(&id, &stem, af_script::failed(e.clone()))); }
                Err(e)
            }
        }
    }
    pub fn of(&self, p: &std::path::Path) -> Vec<String> {
        self.host.of(p)
    }
    pub fn path(&self, id: &str) -> Option<PathBuf> {
        self.host.plugins.iter().find(|p| p.studies.iter().any(|s| s.script && s.id == id)).map(|p| p.path.clone())
    }
    fn index(&mut self) {
        let mut v: Vec<Rc<Def>> = [prof::VBP, prof::ANCHOR, prof::TPO, crate::gex::GEX, crate::foot::NB, crate::big::BIG, crate::news::NEWS, crate::regime::REGIME].into_iter().chain(crate::opt::ids()).chain(crate::heat::ids()).chain(crate::built::ids()).map(|id| Rc::new(prof::def(id))).collect();
        let all: Vec<_> = self.host.all().filter(|i| i.id.starts_with(TABLED)).chain(self.host.all().filter(|i| !i.id.starts_with(TABLED))).collect();
        for i in all {
            let own = !i.id.starts_with("arcticfox.");
            let taken = v.iter().any(|d| d.name.eq_ignore_ascii_case(&i.name));
            if v.iter().any(|d| d.id == i.id) || taken && !own { continue; }
            let x = StudyInstance::new(i);
            let name = if taken { format!("{} (own)", i.name) } else { i.name.clone() };
            let mut inputs: Vec<InDef> = x.inputs().into_iter().enumerate().filter(|(_, d)| !d.name.is_empty()).map(|(k, d)| {
                let part = d.name.strip_prefix('#').and_then(|r| r.split_once(' ')).and_then(|(n, r)| Some(((n.parse::<i32>().ok()? + 1) as u32, r.to_string())));
                let (no, name) = part.unwrap_or((k as u32 + 1, d.name));
                InDef { no, slot: k, name,
                kind: match d.kind { AF_INPUT_INT => Kind::Int, AF_INPUT_BOOL => Kind::Bool, AF_INPUT_COLOR => Kind::Color, AF_INPUT_LIST => Kind::List, AF_INPUT_TIME => Kind::Time, AF_INPUT_DATE => Kind::Date, AF_INPUT_STUDY => Kind::Study, AF_INPUT_SUBGRAPH => Kind::Subgraph, AF_INPUT_CHART => Kind::Chart, AF_INPUT_TEXT => Kind::Text, _ => Kind::Num },
                def: d.value, text: if d.kind == AF_INPUT_TEXT { d.choices.concat() } else { String::new() }, choices: d.choices, min: d.min, max: d.max,
                }
            }).collect();
            inputs.sort_by_key(|d| (d.no, if d.slot + 1 == d.no as usize { 0 } else { 64 - d.slot }));
            let subs = x.subgraphs().into_iter().enumerate().filter(|(_, s)| !s.name.is_empty()).map(|(k, s)| (k as u32 + 1, s.name, s.color2 != 0, Sub { style: s.style as usize, color: s.color, color2: s.color2, width: s.width.max(1) as f64, line: s.line_style as usize, auto: s.auto_color as usize, in_line: !s.quiet, in_values: !s.quiet, ..Sub::default() })).collect();
            v.push(Rc::new(Def { id: i.id.clone(), name, inputs, subs, flags: x.decl_flags(), native: false, own, broken: x.failed.is_some() }));
        }
        v.sort_by_key(|d| d.name.to_lowercase());
        self.defs = v;
    }
    pub fn find(&self, id: &str) -> Option<Rc<Def>> {
        self.defs.iter().find(|d| d.id == id).cloned()
    }
    pub fn fresh(&self, id: &str, num: u32) -> Option<Study> {
        let d = self.find(id)?;
        let set = StudySet {
            def: d.id.clone(), id: num, region: if d.flags & AF_DECL_SEPARATE_PANE != 0 { 2 } else { 1 }, under: d.flags & AF_DECL_UNDERNEATH != 0, main_graph: d.flags & AF_DECL_MAIN_PRICE != 0,
            inputs: d.inputs.iter().map(|i| if i.kind == Kind::Study && i.def == num as f64 { 0.0 } else { i.def }).collect(), texts: d.inputs.iter().enumerate().filter(|(_, i)| i.kind == Kind::Text).map(|(k, i)| (k, i.text.clone())).collect(), subs: d.subs.iter().map(|s| s.3.clone()).collect(), ..Default::default()
        };
        Some(self.make(set, d))
    }
    pub fn open(&self, mut set: StudySet) -> Option<Study> {
        let d = match self.find(&set.def) {
            Some(d) => d,
            None => {
                let name = self.host.all().find(|i| i.id == set.def)?.name.clone();
                let d = self.defs.iter().find(|d| d.name.eq_ignore_ascii_case(&name)).cloned()?;
                (set.def, set.inputs, set.subs) = (d.id.clone(), vec![], vec![]);
                d
            }
        };
        fit(&mut set, &d);
        for (k, i) in d.inputs.iter().enumerate() { if set.inputs.len() <= k { set.inputs.push(i.def); } }
        for (k, s) in d.subs.iter().enumerate() { if set.subs.len() <= k { set.subs.push(s.3.clone()); } }
        Some(self.make(set, d))
    }
    pub fn renew(&self, s: &Study) -> Option<Study> {
        let mut set = s.set.clone();
        for (k, d) in s.def.inputs.iter().enumerate() {
            let same = if d.kind == Kind::Text { set.texts.get(&k) == Some(&d.text) } else { set.inputs.get(k) == Some(&d.def) };
            if let (true, Some(n)) = (same, set.names.get_mut(k)) { n.insert(1, ANEW); }
        }
        for (k, d) in s.def.subs.iter().enumerate() {
            if let (true, Some(n)) = (set.subs.get(k) == Some(&d.3), set.names.get_mut(s.def.inputs.len() + k)) { n.insert(1, ANEW); }
        }
        let home = |d: &Def| if d.flags & AF_DECL_SEPARATE_PANE != 0 { 2 } else { 1 };
        let d = self.find(&set.def)?;
        if !s.def.broken && !d.broken && home(&s.def) != home(&d) && (set.region > 1) == (home(&s.def) > 1) { set.region = home(&d); }
        let has = |d: &Def, f: u32| d.flags & f != 0;
        if !s.def.broken && !d.broken {
            if set.under == has(&s.def, AF_DECL_UNDERNEATH) { set.under = has(&d, AF_DECL_UNDERNEATH); }
            if set.main_graph == has(&s.def, AF_DECL_MAIN_PRICE) { set.main_graph = has(&d, AF_DECL_MAIN_PRICE); }
        }
        let mut n = self.open(set)?;
        n.watch = Watch::default();
        Some(n)
    }
    fn make(&self, mut set: StudySet, def: Rc<Def>) -> Study {
        if def.own && !def.broken { set.names = names(&def); }
        let inst = self.host.find(&def.id).filter(|_| !def.native).map(StudyInstance::new);
        let mut s = Study { set, def, inst, out: Default::default(), ms: 0.0, full_ms: 0.0, watch: Watch::default() };
        s.apply();
        s
    }
}

#[derive(Default)]
pub struct Watch {
    was: bool,
    bar: Option<usize>,
    off: bool,
    said: Option<usize>,
    at: i64,
}
pub struct Study {
    pub set: StudySet,
    pub def: Rc<Def>,
    pub inst: Option<StudyInstance>,
    pub out: prof::Out,
    pub ms: f32,
    pub full_ms: f32,
    pub watch: Watch,
}
impl Study {
    pub fn paint(&self, sg: usize, i: usize) -> Option<Rgb> {
        match *self.inst.as_ref()?.colors(self.def.subs.get(sg)?.0 as usize - 1).get(i)? {
            0 => None,
            1 => Some(self.set.subs[sg].color2),
            q => Some(q & 0xffffff),
        }
    }
    pub fn name(&self) -> String {
        if self.set.short.is_empty() { self.def.name.clone() } else { self.set.short.clone() }
    }
    pub fn apply(&mut self) {
        if let Some(x) = &mut self.inst {
            if !self.def.broken { x.restart(); }
            for (k, (d, v)) in self.def.inputs.iter().zip(&self.set.inputs).enumerate() {
                if d.kind == Kind::Text { x.set_text(d.slot, self.set.texts.get(&k).map_or("", String::as_str)); } else { x.set_input(d.slot, *v); }
            }
            for (d, s) in self.def.subs.iter().zip(&self.set.subs) { x.set_look(d.0 as usize - 1, s.style as u32, s.color, s.color2, s.width as u32); }
        }
        self.watch = Watch::default();
    }
    fn is_main(&self) -> bool { self.set.main_graph && !self.set.hide && self.inst.is_some() && self.def.subs.len() >= 4 && self.def.flags & AF_DECL_BARS != 0 }
    pub fn own_format(&self) -> usize { if matches!(self.def.id.as_str(), "arcticfox.t_pct_open" | "arcticfox.t_pct_close") { 22 } else { 13 } }
    pub fn arr(&self, sg: usize) -> &[f64] {
        let Some(no) = self.def.subs.get(sg).map(|s| s.0) else { return &[] };
        self.inst.as_ref().map_or_else(|| self.out.arr.get(&no).map_or(&[][..], |v| v), |x| x.output(no as usize - 1))
    }
    fn slot(&self, no: usize) -> Option<&[f64]> {
        self.def.subs.iter().position(|s| s.0 as usize == no + 1).map(|j| self.arr(j))
    }
    fn alerts(&self) -> bool {
        self.def.inputs.iter().zip(&self.set.inputs).any(|(d, v)| *v > 0.0 && !matches!(d.kind, Kind::Color | Kind::Text) && (d.choices.first().is_some_and(|c| c == "No Alert") || d.name.to_lowercase().contains("alert")))
    }
    pub fn can_rest(&self) -> bool {
        !self.def.own && !self.alerts() && !self.set.alert.active() && self.failed().is_none()
            && match &self.inst { Some(x) => x.from_bars(), None => [prof::VBP, prof::TPO, prof::ANCHOR, big::BIG, crate::foot::NB, crate::built::VALUES, crate::built::VALUES2, crate::built::LARGE].contains(&self.def.id.as_str()) }
    }
    pub fn failed(&self) -> Option<&str> {
        self.inst.as_ref().and_then(|x| x.failed.as_deref())
    }
    pub fn ins(&self) -> prof::In<'_> {
        prof::In { d: &self.def, s: &self.set }
    }
}

pub struct Replay {
    pub recs: Vec<Bar>,
    pub at: usize,
    pub speed: f64,
    pub run: bool,
    pub clock: Nanos,
    pub skip: bool,
    pub empty: bool,
    pub wall: Nanos,
    pub hub: std::rc::Rc<crate::data::Hub>,
    pub past: crate::data::Past,
}
impl Replay {
    pub fn market(&mut self) -> &mut crate::data::Hub { std::rc::Rc::get_mut(&mut self.hub).expect("no chart is being painted") }
    pub fn follow(&mut self, to: Nanos) {
        let hub = std::rc::Rc::get_mut(&mut self.hub).expect("no chart is being painted");
        while let Some(e) = self.past.next(to) { hub.booked(&e); }
    }
    pub fn skips(&self, gap: i64) -> bool { self.skip && gap > if self.empty { 0 } else { 60_000_000_000 } }
}
pub fn boundary(clock: Nanos, unit: Nanos, dir: i64) -> Nanos {
    let unit = unit.max(1);
    if dir > 0 { (clock.div_euclid(unit) + 1) * unit } else { (clock - 1).div_euclid(unit) * unit }
}

pub struct Chart {
    pub key: u32,
    pub num: u32,
    pub win: Hwnd,
    pub set: ChartSet,
    pub look: Look,
    pub studies: Vec<Study>,
    pub drawings: Vec<Drawing>,
    pub undo: Vec<Vec<Drawing>>,
    pub redo: Vec<Vec<Drawing>>,
    pub heights: Vec<f32>,
    pub rect: [i32; 4],
    pub max: bool,
    pub min: bool,
    pub hidden: bool,
    pub detached: bool,
    pub credit: bool,
    pub top: bool,
    pub frame: Hwnd,
    pub menu: af_ui::sys::Hmenu,
    pub room: i32,
    pub tucked: (bool, bool),
    pub place: [i32; 4],
    pub tile: crate::lead::Tile,
    pub spot: [f32; 4],
    pub s: Series,
    pub away: Nanos,
    pub rests: bool,
    pub dozes: bool,
    packed: Option<af_chart::bars::Packed>,
    pub read: std::cell::Cell<u8>,
    pub reads_all: bool,
    prices: Prices,
    pub base: Option<Series>,
    pub ghost: Option<(u32, u32)>,
    pub book: u32,
    pub loaded: bool,
    pub deep: std::cell::Cell<bool>,
    pub gen: u64,
    pending: Vec<Bar>,
    pub cover: Option<(Nanos, Nanos)>,
    pub legs: Vec<Leg>,
    pub lay: crate::draw::Layout,
    pub view: crate::draw::Pointer,
    pub replay: Option<Replay>,
    pub fills: Vec<crate::trade::Fill>,
    pub watch: Watch,
    pub dirty: bool,
    pub echo: bool,
    pub quoted: bool,
    pub broken: bool,
    pub paint_ms: f32,
    pub calc_ms: f32,
    pub heat: Option<crate::draw::Heat>,
    pub flow: Option<Box<crate::flow::Flow>>,
    pub reach: f64,
    pub shown: Nanos,
    pub again: bool,
    pub auto: bool,
    pub orders: Vec<AfOrder>,
    pub asked: Vec<(u32, i32, f64)>,
    pub ticket: Ticket,
    pub facts: [String; 3],
}

struct Refs<'a> {
    studies: &'a [Study],
    charts: &'a HashMap<u32, Chart>,
    s: &'a Series,
    hub: Option<&'a Hub>,
    tick: f64,
    cache: RefCell<HashMap<(i32, i32, i32), Box<[f64]>>>,
    own: &'a Chart,
    trade: Option<&'a crate::trade::Trade>,
    book: [OnceCell<Vec<AfDepth>>; 2],
    prints: OnceCell<Vec<AfTrade>>,
    fills: OnceCell<Vec<AfFill>>,
    nums: OnceCell<Vec<i32>>,
    names: RefCell<HashMap<(i32, i32, i32), Box<CStr>>>,
    asks: RefCell<Vec<(i32, f64)>>,
    orders: RefCell<Vec<AfOrder>>,
    from: usize,
    at: usize,
    cond: OnceCell<Option<Expr>>,
}
fn closest(s: &Series, ts: i64, mut j: usize) -> usize {
    while j + 1 < s.len() && (s.bars[j + 1].ts - ts).abs() <= (s.bars[j].ts - ts).abs() { j += 1; }
    j
}
impl HostData for Refs<'_> {
    fn heat_bar(&self, t0: i64, t1: i64, n: usize) -> Option<AfHeatBar> {
        let h = self.hub?;
        h.heat_want.set(true);
        StoreSource { store: h.heat.as_ref()?, tick_size: self.tick }.heat_bar(t0, t1, n)
    }
    fn study(&self, id: i32, sg: usize) -> Option<&[f64]> {
        self.studies.iter().find(|s| s.set.id as i32 == id)?.slot(sg)
    }
    fn chart(&self, num: i32, id: i32, what: i32) -> Option<&[f64]> {
        let k = (num, id, what);
        if !self.cache.borrow().contains_key(&k) {
            let (by_end, near, tail, what) = (what / 1000 == 1, what / 1000 >= 2, what / 1000 == 3, what % 1000);
            let c = if num == 0 || num == self.own.num as i32 { self.own } else { self.charts.values().find(|c| c.num as i32 == num && c.book == self.own.book)? };
            c.read.set(c.read.get().max(if what >= 100 { 2 } else { 1 }));
            let (t, u) = (c.set.tick, c.set.vol_unit);
            let value = |b: &Bar| match what { 0 => b.o as f64 * t, 1 => b.h as f64 * t, 2 => b.l as f64 * t, 4 => b.vol as f64 * u, 5 => b.trades as f64, 6 => b.bid_vol as f64 * u, 7 => b.ask_vol as f64 * u, 18 => b.ts as f64 / 1e9, _ => b.c as f64 * t };
            if tail && (what < 8 || what == 18) && !std::ptr::eq(c, self.own) {
                let mut v = vec![0.0; self.s.len()];
                let mut j = self.s.bars.get(self.from).map_or(0, |b| c.s.bars.partition_point(|x| x.ts <= b.ts).saturating_sub(1));
                for i in self.from..self.s.len() { let ts = self.s.bars[i].ts; j = closest(&c.s, ts, j); v[i] = c.s.bars.get(j).map_or(f64::NAN, value); }
                self.cache.borrow_mut().insert(k, v.into_boxed_slice());
                let p = self.cache.borrow().get(&k).map(|b| b.as_ref() as *const [f64])?;
                return Some(unsafe { &*p });
            }
            let src: Vec<f64> = if what >= 100 { c.studies.iter().find(|s| s.set.id as i32 == id)?.slot(what as usize - 100)?.to_vec() } else if (8..18).contains(&what) || (19..22).contains(&what) {
                let u = c.set.vol_unit;
                c.deep.set(true);
                if what > 19 { let side = what as usize - 20; c.s.inner.iter().zip(&c.s.bars).map(|(q, b)| if q.near == [0; 2] { f64::NAN } else { (b.c + [-1, 1][side] * q.near[side] as i64) as f64 * t }).collect() } else { c.s.inner.iter().map(|q| match what { 8 => q.up as f64 * u, 9 => q.down as f64 * u, 10 => q.bid_n as f64, 11 => q.ask_n as f64, 12 => q.delta.0 as f64 * u, 13 => q.delta.1 as f64 * u, 14 => q.tick.0 as f64 * u, 15 => q.tick.1 as f64 * u, 16 => q.count.0 as f64, 17 => q.count.1 as f64, _ => q.sold as u8 as f64 }).collect() }
            } else { c.s.bars.iter().map(value).collect() };
            let mut j = 0;
            let v: Vec<f64> = if std::ptr::eq(c, self.own) { src.into_iter().take(self.s.len()).collect() } else if near { self.s.bars.iter().map(|b| {
                j = closest(&c.s, b.ts, j);
                src.get(j).copied().unwrap_or(f64::NAN)
            }).collect() } else if by_end { (0..self.s.len()).map(|i| (i + src.len()).checked_sub(self.s.len()).and_then(|k| src.get(k)).copied().unwrap_or(f64::NAN)).collect() } else { (0..self.s.len()).map(|i| {
                let end = self.s.bars.get(i + 1).map_or(i64::MAX, |b| b.ts);
                while j + 1 < c.s.len() && c.s.bars[j + 1].ts < end { j += 1; }
                if c.s.bars.get(j).is_some_and(|b| b.ts < end) { src.get(j).copied().unwrap_or(f64::NAN) } else { f64::NAN }
            }).collect() };
            self.cache.borrow_mut().insert(k, v.into_boxed_slice());
        }
        let p = self.cache.borrow().get(&k).map(|b| b.as_ref() as *const [f64])?;
        Some(unsafe { &*p })
    }
    fn vap(&self, bar: usize) -> &[AfLevel] {
        self.own.deep.set(true);
        let v = self.s.vap.get(bar).map_or(&[][..], |v| v);
        unsafe { std::slice::from_raw_parts(v.as_ptr() as *const AfLevel, v.len()) }
    }
    fn quote(&self) -> Option<AfQuote> {
        let h = self.hub?;
        let (b, a, l) = (h.bid()?, h.ask()?, h.last.as_ref()?);
        let all = |m: &BTreeMap<af_core::Ticks, u32>| m.values().map(|q| *q as f64).sum::<f64>() * h.unit;
        let d = h.day;
        Some(AfQuote {
            bid: h.px(b.0), ask: h.px(a.0), bid_size: b.1 as f64 * h.unit, ask_size: a.1 as f64 * h.unit, last: h.px(l.px), last_size: l.qty as f64 * h.unit, time: l.ts,
            open: h.px(d.1), high: h.px(d.2), low: h.px(d.3), prev_close: h.prev.map_or(0.0, |p| h.px(p)), volume: d.4 as f64 * h.unit, bid_total: all(&h.bids), ask_total: all(&h.asks),
        })
    }
    fn depth(&self, asks: bool) -> &[AfDepth] {
        self.book[asks as usize].get_or_init(|| {
            let Some(h) = self.hub else { return vec![] };
            let row = |(p, q): (&af_core::Ticks, &u32)| AfDepth { price: h.px(*p), size: *q as f64 * h.unit, change: h.change(asks, *p) as f64 * h.unit };
            if asks { h.asks.iter().map(row).collect() } else { h.bids.iter().rev().map(row).collect() }
        })
    }
    fn trades(&self) -> &[AfTrade] {
        self.prints.get_or_init(|| self.hub.map_or(vec![], |h| h.tns.iter().map(|t| {
            let z = |q: u32| q as f64 * h.unit;
            AfTrade { time: t.ts, price: h.px(t.px), qty: z(t.qty), bid: h.px(t.bid), ask: h.px(t.ask), bid_size: z(t.size.0), ask_size: z(t.size.1), bid_total: z(t.all.0), ask_total: z(t.all.1), side: if t.sell { -1 } else { 1 } }
        }).collect()))
    }
    fn position(&self) -> Option<AfPosition> {
        let sym = self.own.trade_symbol();
        let (t, tick) = (self.trade?, self.own.set.tick);
        let p = t.position(&sym);
        Some(AfPosition { qty: p.map_or(0.0, |p| p.net_qty as f64), price: p.map_or(0.0, |p| p.avg_px * tick), open_pl: p.map_or(0.0, |p| p.open_pnl), closed_pl: p.map_or(0.0, |p| p.closed_pnl), working: t.working(&sym).count() as i32, order_qty: self.own.ticket.qty, account_pl: t.day_pl() })
    }
    fn fills(&self) -> &[AfFill] {
        self.fills.get_or_init(|| {
            let sym = self.own.trade_symbol();
            self.trade.map_or(vec![], |t| t.fills.iter().filter(|f| f.sym == sym).map(|f| AfFill { time: f.ts, price: f.px as f64 * self.own.set.tick, qty: if f.side == af_core::Side::Sell { -(f.qty as f64) } else { f.qty as f64 } }).collect())
        })
    }
    fn charts(&self) -> &[i32] {
        self.nums.get_or_init(|| { let mut v: Vec<i32> = self.charts.values().filter(|c| c.book == self.own.book).map(|c| c.num as i32).chain([self.own.num as i32]).collect(); v.sort(); v.dedup(); v })
    }
    fn name(&self, num: i32, id: i32, sg: i32) -> Option<&CStr> {
        let k = (num, id, sg);
        if !self.names.borrow().contains_key(&k) {
            let c = if num <= 0 || num == self.own.num as i32 { self.own } else { self.charts.values().find(|c| c.num as i32 == num && c.book == self.own.book)? };
            let st = c.studies.iter().find(|s| s.set.id as i32 == id);
            let n = if num < 0 { match id { 1 => c.facts[0].clone(), 2 => c.set.desc.clone(), 3 => c.trade_symbol(), 4 => crate::futures::rollover_day(&c.set.symbol, now().div_euclid(DAY)).map(|d| crate::grid::ymd(d as f64))?, 5 => c.facts[1].clone(), 6 => c.facts[2].clone(), _ => return None } } else { match (id, sg) { (0, s) if s < 0 => c.set.symbol.clone(), (0, s) => PRICE.get(s as usize)?.to_string(), (_, s) if s < 0 => st?.name(), (_, s) => st?.def.subs.iter().find(|x| x.0 as i32 == s + 1)?.1.clone() } };
            self.names.borrow_mut().insert(k, std::ffi::CString::new(n).ok()?.into_boxed_c_str());
        }
        let p = self.names.borrow().get(&k).map(|b| b.as_ref() as *const CStr)?;
        Some(unsafe { &*p })
    }
    fn ask(&self, what: i32, arg: f64) {
        self.asks.borrow_mut().push((what, arg));
    }
    fn order(&self, o: AfOrder) -> bool {
        if self.own.auto { self.orders.borrow_mut().push(o); }
        self.own.auto
    }
    fn condition(&self, bar: usize) -> Option<bool> {
        let a = &self.own.studies[self.at].set.alert;
        let e = self.cond.get_or_init(|| formula::parse(&a.formula).ok().filter(|_| !a.formula.trim().is_empty())).as_ref()?;
        let v = formula::eval(e, &BarEnv { c: self.own, own: Some(self.at), i: bar, hub: self.hub }, 0).num();
        Some(v.is_finite() && v != 0.0)
    }
}

struct BarEnv<'a> {
    c: &'a Chart,
    own: Option<usize>,
    i: usize,
    hub: Option<&'a Hub>,
}
impl Env for BarEnv<'_> {
    fn name(&self, n: &Name, off: i32) -> Option<f64> {
        let k = usize::try_from(self.i as i64 + off as i64).ok()?;
        let b = self.c.s.bars.get(k)?;
        let t = self.c.set.tick;
        let p = |x: i64| x as f64 * t;
        let u = self.c.set.vol_unit;
        match n {
            Name::Sg(Some(0), g) => Some(match g {
                1 => p(b.o),
                2 => p(b.h),
                3 => p(b.l),
                4 => p(b.c),
                5 => b.vol as f64 * u,
                6 => b.trades as f64,
                7 => p(b.o + b.h + b.l + b.c) / 4.0,
                8 => p(b.h + b.l + b.c) / 3.0,
                9 => p(b.h + b.l) / 2.0,
                10 => b.bid_vol as f64 * u,
                _ => b.ask_vol as f64 * u,
            }),
            Name::Sg(id, no) => {
                let st = match id { Some(id) => self.c.studies.iter().find(|s| s.set.id == *id)?, None => self.c.studies.get(self.own?)? };
                let j = st.def.subs.iter().position(|s| s.0 as u32 == *no)?;
                st.arr(j).get(k).copied()
            }
            Name::Word(w) => match w.as_str() {
                "BID" => self.hub.and_then(|h| h.bid()).map(|x| p(x.0)),
                "ASK" => self.hub.and_then(|h| h.ask()).map(|x| p(x.0)),
                _ => None,
            },
        }
    }
    fn why(&self, n: &Name) -> Option<String> {
        match n {
            Name::Sg(Some(0), _) => None,
            Name::Sg(None, no) if self.own.is_none() => Some(format!("SG{no} needs an indicator: write ID2.SG{no} to use the one with number 2")),
            Name::Sg(id, no) => {
                let Some(st) = (match id { Some(id) => self.c.studies.iter().find(|s| s.set.id == *id), None => self.c.studies.get(self.own?) }) else { return Some(format!("{n} is not known: there is no indicator with that number on this chart")) };
                st.def.subs.iter().any(|s| s.0 as u32 == *no).then_some(()).map_or(Some(format!("{n} is not known: that indicator has no subgraph {no}")), |_| None)
            }
            Name::Word(w) => (!matches!(w.as_str(), "BID" | "ASK")).then(|| format!("{w} is not known here: use O, H, L, C, V, NT, BV, AV, HL, HLC, OHLC, SG1 or ID2.SG1")),
        }
    }
    fn size(&self, _sheet: Option<&str>) -> Option<(usize, usize)> { None }
}

pub struct Fired {
    pub source: String,
    pub text: String,
    pub sound: usize,
    pub run: bool,
}

fn due(a: &Alert, on: bool, w: &mut Watch, bar: usize, now: i64) -> bool {
    if a.reset && w.bar != Some(bar) { w.was = false; }
    let again = on && w.was && a.every_s > 0.0 && now - w.at >= (a.every_s * 1e9) as i64;
    let fire = (on && !w.was || again) && !w.off && !(a.once && w.bar == Some(bar));
    w.was = on;
    if fire { (w.bar, w.off, w.at) = (Some(bar), a.stop_after, now); }
    fire
}

const JOINS: [&str; 14] = [
    "Combination Symbol Chart", "Difference (Bar)", "Difference (Bid and Ask Prices)", "McClellan Oscillator", "McClellan Summation Index", "Multiply Charts - Bar",
    "Overlay (Bar)", "Overlay (Single Line)", "Ratio (Bar)", "Spread - 3 Chart", "Spread - 4 Chart", "Spread - Butterfly", "Sum (Bar)", "Sum - 3 Chart",
];

pub fn follow(s: &ChartSet, o: &mut ChartSet) -> bool {
    let was = o.clone();
    (o.bar_type, o.bar_set, o.gap, o.brick, o.pull) = (s.bar_type, s.bar_set.clone(), s.gap, s.brick, s.pull);
    (o.start, o.end, o.evening, o.eve_start, o.eve_end, o.zone, o.new_bar, o.weekend) = (s.start, s.end, s.evening, s.eve_start, s.eve_end, s.zone, s.new_bar, s.weekend);
    (o.use_days, o.days, o.from, o.to) = (s.use_days, s.days, s.from, s.to);
    *o != was
}

impl Chart {
    pub fn new(key: u32, f: ChartFile, lib: &Library, notes: &mut Vec<String>) -> Chart {
        let studies = f.studies.into_iter().filter_map(|s| { let id = s.def.clone(); let r = lib.open(s); if r.is_none() { notes.push(format!("Indicator {id} is not installed: left out of chart #{}", f.num)); } r }).collect();
        let s = Series::new(f.set.period(), f.set.opts(0));
        Chart {
            key, credit: false, num: f.num, book: 0, echo: false, quoted: false, win: 0, look: f.look, studies, drawings: f.drawings.into_iter().map(crate::tools::renewed).collect(), undo: vec![], redo: vec![], heights: f.heights, rect: f.rect, max: f.max, min: f.min, hidden: f.hidden, detached: f.detached, top: false, frame: 0, menu: 0, room: 0, tucked: (false, false), place: f.place, tile: f.tile, spot: f.spot, s, base: None, away: 0, rests: false, dozes: false, packed: None, read: Default::default(), reads_all: false, prices: Default::default(), ghost: None, loaded: false, gen: 0,
            pending: vec![], deep: Default::default(), cover: None, legs: vec![], lay: Default::default(), view: Default::default(), replay: None, fills: vec![], watch: Watch::default(), dirty: true, broken: false, paint_ms: 0.0, calc_ms: 0.0, heat: None, flow: None, reach: 0.0, shown: 0, again: false, auto: false, orders: vec![], asked: vec![], ticket: f.ticket, facts: Default::default(), set: f.set,
        }
    }
    pub fn file(&self) -> ChartFile {
        let place = if self.frame != 0 { let r = af_ui::sys::normal_rect(self.frame); [r.x, r.y, r.w, r.h] } else { self.place };
        ChartFile { num: self.num, set: self.set.clone(), look: self.look, studies: self.studies.iter().map(|s| s.set.clone()).collect(), drawings: self.drawings.clone(), heights: self.heights.clone(), rect: self.rect, max: self.max, min: self.min, hidden: self.hidden, detached: self.detached, tile: self.tile, spot: self.spot, place, ticket: self.ticket }
    }
    pub fn study(&self, id: &str) -> Option<usize> {
        self.studies.iter().position(|s| s.def.id == id && !s.set.hide)
    }
    pub fn reg(&self, r: usize) -> usize {
        let (r, m) = (r.clamp(1, 12), self.set.region + 1);
        if r == m { 1 } else if r == 1 { m } else { r }
    }
    pub fn reads_depth(&self) -> bool {
        self.set.heat || self.set.flow || self.studies.iter().any(|s| !s.set.hide && matches!(s.def.id.as_str(), crate::built::DEPTH | crate::built::DEPTH_OLD | crate::built::VALUES2))
    }
    pub fn is_tpo(&self) -> bool {
        !self.set.hide_studies && self.study(prof::TPO).is_some()
    }
    pub fn next_id(&self) -> u32 {
        self.studies.iter().map(|s| s.set.id).max().unwrap_or(0) + 1
    }
    pub fn period(&self) -> Period {
        match self.study(prof::TPO).filter(|_| self.is_tpo() && self.set.kind != 0) {
            Some(k) => { let i = self.studies[k].ins(); Period::Secs(if i.pick(110) == 1 { i.v(5).clamp(1.0, 60.0) as i64 } else { 60 }) }
            None => match self.set.period() {
                Period::Volume(n) => Period::Volume(((n as f64 / self.set.vol_unit.max(1e-12)).round() as u64).max(1)),
                Period::Delta(n) => Period::Delta(((n as f64 / self.set.vol_unit.max(1e-12)).round() as i64).max(1)),
                p => p,
            },
        }
    }
    pub fn opts(&self, zone: usize) -> Opts {
        let mut o = self.set.opts(zone);
        for s in self.studies.iter().filter(|s| s.def.id == big::BIG || s.def.id == crate::built::LARGE) {
            let (min, join) = if s.def.id == big::BIG { big::wants(&s.ins(), self.set.vol_unit) } else { ((s.ins().v(1).max(0.0) / self.set.vol_unit.max(1e-12)).ceil() as u64, 0) };
            (o.takes, o.join) = (Some(o.takes.unwrap_or(u64::MAX).min(min)), o.join.max(join));
        }
        use crate::built::{BREAK, KAGI, VALUES, VALUES2};
        let own = |s: &Study| s.inst.is_none() && ([prof::VBP, prof::TPO, prof::ANCHOR, crate::foot::NB, VALUES, VALUES2, KAGI, BREAK].contains(&s.def.id.as_str()) || s.def.id.starts_with(crate::heat::PRE));
        o.full = self.deep.get() || self.studies.iter().any(own) || matches!(self.set.draw, 11..=14) || self.set.zoom_foot;
        o
    }
    pub fn levels(&self, r: std::ops::Range<usize>) -> &[Vec<af_chart::Lvl>] {
        self.deep.set(true);
        self.s.levels(r)
    }
    pub fn poor(&self) -> bool {
        self.loaded && self.deep.get() && !self.s.opts.full && self.replay.is_none() && self.set.kind != 0
    }
    pub fn space(&mut self, by: f32) {
        self.look.spacing = (self.look.spacing * by).clamp(0.2, 200.0);
        let half = self.lay.plot.w as f32 / (self.look.spacing * af_ui::sys::scale(self.win)).max(0.1) / 2.0;
        if by > 1.0 && self.look.fill as f32 > half { self.look.fill = half as i32; }
    }
    pub fn title(&self) -> String {
        if !self.set.title.is_empty() { return self.set.title.clone(); }
        match self.study(prof::TPO).filter(|_| self.is_tpo()) {
            Some(k) => {
                let i = self.studies[k].ins();
                let st = self.studies[k].out.tpo.first().map_or(1, |t| t.p.step) as f64 * self.set.tick;
                let unit = &i.d.inputs.iter().find(|x| x.no == 3).unwrap().choices[i.pick(3)];
                format!("{}  #{} - Period: {} {unit}, TPOs: {} x {} {}", self.set.symbol, self.num, i.v(2), crate::model::show(st, self.set.format), i.v(5), if i.pick(110) == 1 { "sec" } else { "min" })
            }
            None => format!("{}  {}  #{}", self.set.symbol, self.set.period().name(), self.num),
        }
    }
    pub fn under(&self) -> Option<usize> {
        let p = self.view.at.filter(|p| self.lay.plot.has(p.0, p.1))?;
        if self.is_tpo() { let n = prof::tpo_at(self.lay.cols.as_ref()?, p.0 as f32)?; return Some(self.studies[self.study(prof::TPO)?].out.tpo.get(n)?.p.bars.start); }
        let i = self.lay.geos.first()?.1.bar(p.0 as f32).round();
        (i >= 0.0 && (i as usize) < self.s.len()).then_some(i as usize)
    }
    pub fn from(&self) -> Nanos {
        let today = now().div_euclid(DAY);
        let end = futures::ended(&crate::multi::home(&self.set.symbol), today).map_or(today, |e| e.0);
        if self.set.use_days { (end - self.set.days.max(0.0) as i64) * DAY } else if self.set.from > 0.0 { self.set.from as i64 * DAY } else { 0 }
    }
    fn to(&self) -> Nanos {
        if !self.set.use_days && self.set.to > 0.0 { (self.set.to as i64 + 1) * DAY } else { i64::MAX }
    }

    pub fn joined(&self) -> Vec<u32> {
        let mut v = vec![];
        for s in self.studies.iter().filter(|s| JOINS.contains(&s.def.name.as_str())) {
            for (i, x) in s.def.inputs.iter().zip(&s.set.inputs) {
                let on = || s.def.name != "Combination Symbol Chart" || s.def.inputs.iter().zip(&s.set.inputs).any(|(u, on)| u.no + 1 == i.no && *on != 0.0);
                if i.kind == Kind::Chart && *x > 0.0 && *x as u32 != self.num && on() { v.push(*x as u32); }
            }
        }
        v
    }
    pub fn load(&mut self, d: &mut Data, s: &Settings) {
        if self.set.symbol.is_empty() { return; }
        if self.set.tick <= 0.0 { self.set.tick = s.symbol(&self.set.symbol).map(|x| x.tick).or_else(|| d.info(&self.set.symbol).map(|i| i.tick_size)).unwrap_or(0.01); }
        d.retick(&self.set.symbol, self.set.tick);
        let h = d.open(&self.set.symbol, self.set.tick, &self.set.desc);
        (h.unit, h.aside) = (self.set.vol_unit, false);
        if !self.set.trade_symbol.is_empty() && self.set.trade_symbol != self.set.symbol { let t = s.symbol(&self.set.trade_symbol).map_or(self.set.tick, |x| x.tick); d.open(&self.set.trade_symbol, t, ""); }
        let file = crate::multi::home(&self.set.symbol);
        d.sync(&file);
        self.gen += 1;
        self.pending.clear();
        self.loaded = false;
        self.replay = None;
        let (period, daily) = (self.period(), self.set.kind == 0);
        let days = if self.set.use_days && daily { (now().div_euclid(DAY) - self.set.days.max(365.0) as i64) * DAY } else { self.from() };
        let today = now().div_euclid(DAY);
        let first = days.div_euclid(DAY).max(0).max(af_core::store::days_from_civil(1997, 9, 1));
        self.legs = match self.set.cont { 0 => vec![], 5 => futures::chain(&file, first, today, true), _ => futures::chain(&file, first, today, false) };
        let gone = futures::ended(&file, today).is_some();
        if gone && self.legs.is_empty() { self.legs = futures::chain(&file, 0, today, false).pop().map(|l| Leg { from: l.from.max(first), ..l }).into_iter().collect(); }
        if self.legs.len() < 2 && !gone || crate::calc::is(&file) { self.legs.clear(); }
        let days = if self.legs.is_empty() { days.max(futures::first_day(&file, today) * DAY) } else { days };
        let own = self.legs.last().map_or(0, |l| l.from - 30) * DAY;
        let most = if s.max_days > 0.0 && !daily { (today - s.max_days as i64) * DAY } else { 0 };
        let from = if crate::calc::is(&file) { crate::multi::parts(&file).and_then(|p| d.svc(&p[0])) } else { d.svc(&file) };
        let ask = from.filter(|_| !self.set.no_update).map(|v| (v, days.max(own).max(most)));
        if self.set.cont == 6 {
            self.legs = futures::curve(&file, today);
            let ask = d.svc(&file);
            return d.job(Job::Curve { key: self.key, gen: self.gen, sym: file.clone(), tick: self.set.tick, legs: self.legs.clone(), ask });
        }
        d.job(Job::Load { key: self.key, gen: self.gen, sym: file.clone(), tick: self.set.tick, period, opts: self.opts(s.zone), from: days, to: self.to(), daily, read: self.reading(), legs: self.legs.clone(), join: self.join(), ask });
    }
    pub fn join(&self) -> (bool, bool) {
        (matches!(self.set.cont, 2 | 4), matches!(self.set.cont, 3 | 4))
    }
    pub fn uses(&self, sym: &str) -> bool {
        self.made_of(sym) || self.set.symbol == sym || crate::multi::home(&self.set.symbol) == sym || self.legs.iter().any(|l| l.sym == sym) || !self.legs.is_empty() && futures::front(&crate::multi::home(&self.set.symbol)).as_deref() == Some(sym)
    }
    fn made_of(&self, sym: &str) -> bool {
        crate::calc::is(&self.set.symbol) && crate::calc::tick(sym).is_some() && crate::multi::parts(&self.set.symbol).is_some_and(|v| v.iter().any(|p| p == sym || futures::front(p).as_deref() == Some(sym)))
    }
    pub fn symbols(&self) -> Vec<String> {
        let home = crate::multi::home(&self.set.symbol);
        let mut v = crate::multi::parts(&self.set.symbol).unwrap_or_default();
        if !self.legs.is_empty() { v.extend(futures::front(&home)); v.extend(self.legs.iter().map(|l| l.sym.clone())); }
        v.push(home);
        v
    }
    pub fn reading(&self) -> Reading {
        let s = &self.set;
        let m = |x: f64| if x > 0.0 { x } else { 1.0 };
        let whole = if crate::multi::parts(&s.symbol).is_some() && !af_free::is_free(&crate::multi::home(&s.symbol)) { 1.0 / m(s.vol_unit) } else { 1.0 };
        Reading { price: m(s.hist_mult), volume: m(s.vol_mult) * whole, skip: s.excluded(), sundays: s.sundays, weekend: s.weekend_days, live: s.live_hist && !s.no_update && s.cont != 6 }
    }
    pub fn on_loaded(&mut self, s: Series, cover: Option<(Nanos, Nanos)>, need: Vec<(String, Nanos, Nanos)>, d: &mut Data, set: &Settings) {
        let at_end = self.look.off <= 0;
        let first = self.s.is_empty();
        self.s = s;
        self.packed = None;
        self.cover = cover;
        self.base = None;
        if crate::built::main(self).is_some() { let e = Series::new(self.s.period, self.s.opts); self.base = Some(std::mem::replace(&mut self.s, e)); crate::built::convert(self); }
        self.loaded = true;
        self.dirty = true;
        let late = std::mem::take(&mut self.pending);
        self.push(&late);
        if first || at_end { self.look.off = 0; }
        if self.set.no_update { return; }
        let kind = if self.set.kind == 0 || self.set.cont == 6 { Hist::D1 } else { Hist::M1 };
        if self.set.empty_range && !self.set.use_days && self.set.to > 0.0 { self.s.blank(self.to()); }
        let calc = crate::calc::is(&self.set.symbol);
        for (s, a, b) in need { d.ask(&s, crate::calc::tick(&s).filter(|_| calc).unwrap_or(self.set.tick), kind, a, b, false); }
        if self.s.is_empty() && !d.fetches(|x| x == self.set.symbol || self.made_of(x)) { if let Some(h) = d.hubs.get_mut(&self.set.symbol) { h.answered = true; } }
        if self.set.kind != 0 { d.trades(&crate::multi::home(&self.set.symbol), self.set.tick, set); } else if self.set.live_hist { d.today(&crate::multi::home(&self.set.symbol), self.set.tick); }
    }
    pub fn push(&mut self, recs: &[Bar]) -> bool {
        if self.replay.is_some() || self.set.no_update || self.set.kind != 0 && !self.set.use_days && self.set.to > 0.0 || self.set.kind == 0 && !self.set.live_hist || self.set.cont == 6 { return false; }
        if !self.loaded { self.pending.extend_from_slice(recs); return false; }
        let n = self.s.len();
        let read = Reading { price: if self.set.price_mult > 0.0 { self.set.price_mult } else { 1.0 }, volume: if self.set.vol_mult > 0.0 { self.set.vol_mult } else { 1.0 }, ..self.reading() };
        let today = self.s.opts.sess.day(now().div_euclid(1_000_000_000) + af_chart::time::offset(self.s.opts.sess.zone, now()));
        if read.skip.contains(&today) { return false; }
        if let Some(b) = &mut self.base { for r in recs { b.push(&read.take(r)); } crate::built::convert(self); } else { for r in recs { self.s.push(&read.take(r)); } }
        if self.look.off > 0 { self.look.off += (self.s.len() - n) as i32; }
        self.dirty = true;
        true
    }

    pub fn can_rest(&self) -> bool {
        self.quiet() && self.read.get() == 0 && !self.drawings.iter().any(|d| d.alert) && self.studies.iter().all(Study::can_rest) && self.studies.iter().map(|s| s.full_ms).sum::<f32>() < 50.0
    }
    fn quiet(&self) -> bool {
        self.loaded && !self.broken && self.read.get() < 2 && self.ghost.is_none() && self.replay.is_none() && self.base.is_none() && !self.set.flow && !self.set.alert.active() && !self.set.auto_trade
    }
    pub fn can_doze(&self) -> bool {
        let alone = |s: &Study| !s.def.own && !s.set.alert.active() && s.set.based_on == 0 && (s.inst.is_some() || s.def.id == crate::gex::GEX || crate::opt::text(&s.def.id).is_some())
            && !s.def.inputs.iter().zip(&s.set.inputs).any(|(d, v)| matches!(d.kind, Kind::Study | Kind::Subgraph) && *v > 0.0) && !self.studies.iter().any(|s| s.is_main());
        let (idle, busy): (Vec<&Study>, Vec<&Study>) = self.studies.iter().partition(|s| s.can_rest());
        self.quiet() && busy.into_iter().all(alone) && idle.iter().any(|s| s.inst.is_some()) && idle.iter().map(|s| s.full_ms).sum::<f32>() < 50.0
    }
    pub fn doze(&mut self) {
        self.dozes = true;
        for s in self.studies.iter_mut().filter(|s| s.inst.is_some() && s.can_rest()) { s.out = Default::default(); if let Some(x) = &mut s.inst { x.rest(); } }
    }
    pub fn rest(&mut self) {
        (self.rests, self.away) = (true, now());
        self.packed = self.s.pack();
        self.prices = Prices::default();
        for s in &mut self.studies { s.out = Default::default(); if let Some(x) = &mut s.inst { x.rest(); } }
    }
    pub fn bars_back(&mut self) {
        if let Some(p) = self.packed.take() { self.s.unpack(p); self.away = now(); }
    }
    pub fn put_away(&self) -> Option<usize> { self.packed.as_ref().map(|p| p.bytes()) }
    fn main_of(&self, k: usize) -> Option<usize> {
        if self.studies[k].set.based_on > 0 { return None; }
        let end = if self.studies[k].is_main() { k } else { self.studies.len() };
        self.studies[..end].iter().rposition(|s| s.is_main())
    }
    pub fn calc(&mut self, full: bool, charts: &HashMap<u32, Chart>, hub: Option<&Hub>, trade: Option<&crate::trade::Trade>) {
        let t = std::time::Instant::now();
        let full = std::mem::take(&mut self.rests) || full;
        self.dozes &= !full;
        self.bars_back();
        if full { crate::built::convert(self); self.reads_all = false; }
        let mut uses: Vec<Vec<usize>> = self.studies.iter().map(|s| {
            let ids = s.def.inputs.iter().zip(&s.set.inputs).filter(|(d, _)| d.kind == Kind::Study).map(|(_, v)| *v as u32).chain([s.set.based_on]);
            ids.filter(|b| *b > 0 && *b != s.set.id).filter_map(|b| self.studies.iter().position(|s| s.set.id == b)).collect()
        }).collect();
        for (k, u) in uses.iter_mut().enumerate() { u.extend(self.main_of(k)); }
        let mut depth = vec![0; self.studies.len()];
        for _ in 0..self.studies.len().min(20) { for k in 0..depth.len() { depth[k] = uses[k].iter().map(|j| depth[*j] + 1).max().unwrap_or(0).min(20); } }
        let mut order: Vec<usize> = (0..self.studies.len()).collect();
        order.sort_by_key(|&k| depth[k]);
        let secs = match self.s.period { Period::Secs(x) => x as i32, _ => 0 };
        let tick = self.set.tick * if self.set.invert { -1.0 } else { 1.0 };
        let q = &self.set;
        let session = [q.start as i32, q.end as i32, if q.evening { q.eve_start as i32 } else { -1 }, if q.evening { q.eve_end as i32 } else { -1 }];
        let mut bar_type = (if q.kind == 0 { 0 } else { q.bar_type as i32 }, [secs as f64, 0.0, 0.0, 0.0]);
        if bar_type.0 > 0 { for (p, x) in bar_type.1.iter_mut().zip(q.bar_set.split('-')) { *p = x.trim().parse().unwrap_or(0.0); } }
        if (10..=13).contains(&bar_type.0) { bar_type.1[3] = q.brick as f64; }
        let mut prices = std::mem::take(&mut self.prices);
        if self.studies.iter().any(|s| s.inst.is_some()) {
            let anew = full || !self.dozes && self.studies.iter().any(|s| s.inst.as_ref().is_some_and(|x| x.is_new()));
            prices.follow(&self.s.bars, &self.s.day, &self.s.time, tick, self.set.vol_unit, anew);
        } else { prices = Prices::default(); }
        for k in order {
            if self.dozes && self.studies[k].can_rest() { continue; }
            let t = std::time::Instant::now();
            let Some(mut x) = self.studies[k].inst.take() else { continue };
            let all = full || x.is_new();
            let redo = self.studies[k].def.inputs.iter().any(|d| d.kind == Kind::Chart) as usize;
            let refs = Refs { from: x.starts(self.s.len(), redo, full), studies: &self.studies, charts, s: &self.s, hub, tick: self.set.tick, cache: Default::default(), own: self, trade, book: Default::default(), prints: Default::default(), fills: Default::default(), nums: Default::default(), names: Default::default(), asks: Default::default(), orders: Default::default(), at: k, cond: Default::default() };
            let base = self.studies[k].set.based_on;
            let src = self.studies.iter().find(|s| base > 0 && s.set.id == base).or(self.main_of(k).map(|m| &self.studies[m])).filter(|s| s.inst.is_some()).map(|s| if s.def.subs.len() >= 4 && s.def.flags & AF_DECL_BARS != 0 { [s.arr(0), s.arr(1), s.arr(2), s.arr(3)] } else { [s.arr(0); 4] });
            x.calc_with(&CalcIn { bars: &self.s.bars, day: &self.s.day, time: &self.s.time, brick: &self.s.brick, tick, unit: self.set.vol_unit, point: self.set.tick_value / self.set.tick.max(1e-12), secs, chart: self.num as i32, session, bar_type, now: hub.map(|h| h.clock()).filter(|t| *t > 0).unwrap_or_else(now), redo, based_on: base as i32, base: src, prices: Some(&prices), data: Some(&refs) }, full);
            let reads_all = refs.nums.get().is_some();
            let (asks, orders) = (refs.asks.into_inner(), refs.orders.into_inner());
            if !full { self.orders.extend(orders); }
            self.again |= asks.iter().any(|a| a.0 == AF_ASK_RECALC);
            let id = self.studies[k].set.id;
            self.asked.extend(asks.into_iter().filter(|a| a.0 != AF_ASK_RECALC).map(|a| (id, a.0, a.1)));
            self.reads_all |= reads_all;
            for (d, s) in self.studies[k].def.clone().subs.iter().zip(&mut self.studies[k].set.subs) {
                let l = x.look(d.0 as usize - 1);
                if l != (s.style as u32, s.color, s.color2, s.width as u32) { (s.style, s.color, s.color2, s.width) = (l.0 as usize, l.1, l.2, l.3 as f64); }
            }
            self.studies[k].inst = Some(x);
            self.studies[k].ms = t.elapsed().as_secs_f32() * 1000.0;
            if all { self.studies[k].full_ms = self.studies[k].ms; }
        }
        self.prices = prices;
        for s in self.studies.iter_mut().filter(|s| s.def.id == big::BIG) {
            s.out.big = big::calc(&prof::In { d: &s.def, s: &s.set }, &self.s, self.set.vol_unit);
            s.out.arr = big::values(&s.out.big, self.s.len(), self.set.vol_unit);
        }
        crate::built::calc(self, charts, hub, trade.filter(|_| !full));
        self.profiles();
        crate::regime::calc(self, charts, full, hub.map(|h| h.clock()).filter(|t| *t > 0).unwrap_or_else(now));
        self.calc_ms = t.elapsed().as_secs_f32() * 1000.0;
    }
    pub fn profiles(&mut self) {
        let vis = self.lay.first.min(self.s.len())..self.lay.end.min(self.s.len());
        let vol_step = self.studies.iter().find(|s| s.def.id == prof::VBP && !s.set.hide && s.ins().pick(33) == 4).map(|s| s.ins().v(32).max(1.0) as i64 * self.s.vap_step.max(1));
        let mut tpo = vec![];
        for s in self.studies.iter_mut().filter(|s| s.def.id == prof::TPO) { s.out.tpo = if s.set.hide { vec![] } else { prof::tpo_calc(&prof::In { d: &s.def, s: &s.set }, &self.s, &s.set.marks, vol_step) }; }
        if let Some(k) = self.studies.iter().position(|s| s.def.id == prof::TPO) { tpo = std::mem::take(&mut self.studies[k].out.tpo); }
        for s in self.studies.iter_mut().filter(|s| prof::is_vbp(&s.def.id)) { 
            let i = prof::In { d: &s.def, s: &s.set };
            let v = if s.set.hide { vec![] } else { prof::vbp_calc(&i, &self.s, vis.clone(), &tpo) };
            let (arr, key) = prof::vbp_lines(&i, &self.s, self.set.tick, &v, &s.out);
            (s.out.vbp, s.out.arr, s.out.key) = (v, arr, key);
        }
        if let Some(k) = self.studies.iter().position(|s| s.def.id == prof::TPO) { self.studies[k].out.tpo = tpo; }
    }
    pub fn redo_visible(&mut self) {
        if self.studies.iter().any(|s| prof::is_vbp(&s.def.id) && !s.set.hide && s.ins().pick(33) == 0) { self.profiles(); }
    }

    pub fn check(&self, e: &Expr, own: Option<usize>) -> Option<String> { formula::unknown(e, &BarEnv { c: self, own, i: 0, hub: None }) }
    pub fn eval(&self, e: &Expr, own: Option<usize>, closed: bool, hub: Option<&Hub>) -> f64 {
        let Some(i) = self.s.len().checked_sub(1 + closed as usize) else { return f64::NAN };
        formula::eval(e, &BarEnv { c: self, own, i, hub }, 0).num()
    }
    pub fn value_at(&self, e: &Expr, own: Option<usize>, i: usize, hub: Option<&Hub>) -> f64 {
        formula::eval(e, &BarEnv { c: self, own, i, hub }, 0).num()
    }
    pub fn alerts(&mut self, hub: Option<&Hub>) -> Vec<Fired> {
        let mut out = vec![];
        let n = self.s.len();
        if n < 2 { return out; }
        for k in 0..=self.studies.len() {
            let own = k.checked_sub(1);
            let a = own.map_or(&self.set.alert, |j| &self.studies[j].set.alert).clone();
            if let Some(j) = own {
                let source = format!("{} | {}", self.title(), self.studies[j].name());
                out.extend(std::mem::take(&mut self.studies[j].out.fired).into_iter().map(|(text, sound)| Fired { source: source.clone(), text, sound, run: false }));
                let last = n - 1;
                let nm = self.studies[j].name();
                let st = &mut self.studies[j];
                let raised = st.inst.as_mut().map(|x| x.take_alerts()).unwrap_or_default();
                if st.inst.as_ref().is_some_and(|x| x.info().script) { out.extend(raised.into_iter().map(|(text, pr)| Fired { source: source.clone(), text, sound: pr.max(0) as usize, run: false })); }
                else if let (Some((m, pr)), true) = (raised.last(), st.watch.said != Some(last)) { st.watch.said = Some(last); out.push(Fired { source: format!("{} | {nm}", self.title()), text: m.clone(), sound: (*pr).max(1) as usize, run: false }); }
            }
            if !a.active() { continue; }
            let Ok(e) = formula::parse(&a.formula) else { continue };
            let v = self.eval(&e, own, a.on_close, hub);
            let on = v.is_finite() && v != 0.0;
            let title = self.title();
            let what = own.map(|j| self.studies[j].name());
            let last_px = show(self.s.bars[n - 1].c as f64 * self.set.tick, self.set.format);
            let bar = n - 1 - a.on_close as usize;
            let w = own.map_or(&mut self.watch, |j| &mut self.studies[j].watch);
            let fire = due(&a, on, w, bar, crate::data::now());
            if a.log { out.push(Fired { source: title.clone(), text: format!("Formula {} = {v}", a.formula), sound: usize::MAX, run: false }); }
            if fire {
                let name = if a.name.trim().is_empty() { String::new() } else { format!("{}: ", a.name.trim()) };
                out.push(Fired { source: what.map_or(title.clone(), |s| format!("{title} | {s}")), text: format!("{name}Alert condition is TRUE: {} | Last: {last_px}", a.formula.trim()), sound: a.sound, run: a.run });
            }
        }
        out
    }

    pub fn shows(&self, d: &Drawing) -> bool {
        (!d.hidden || self.set.show_hidden) && (self.set.copy_other || d.symbol.is_empty() || d.symbol == self.set.symbol)
    }
    pub fn erase(&mut self, f: impl Fn(&Drawing) -> bool) {
        let gone: Vec<u32> = self.drawings.iter().filter(|d| f(d) && !d.locked && self.shows(d)).map(|d| d.id).collect();
        if gone.is_empty() { return; }
        self.remember();
        self.drawings.retain(|d| !gone.contains(&d.id));
    }
    pub fn duplicate(&mut self, id: u32) {
        let Some(mut d) = self.drawings.iter().find(|d| d.id == id).cloned() else { return };
        let up = if d.tool == "Stationary Text" { 0.04 } else { self.set.tick * 8.0 };
        for p in &mut d.pts { p.1 += up; }
        let of = d.symbol.clone();
        self.view.sel = Some(self.add_drawing(d));
        self.drawings.last_mut().unwrap().symbol = of;
    }
    pub fn remember(&mut self) {
        self.dirty = true;
        if self.view.lent.is_some() { return; }
        self.undo.push(self.drawings.clone());
        if self.undo.len() > 100 { self.undo.remove(0); }
        self.redo.clear();
    }
    pub fn add_drawing(&mut self, mut d: Drawing) -> u32 {
        self.remember();
        d.id = self.drawings.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        d.symbol = self.set.symbol.clone();
        let id = d.id;
        self.drawings.push(d);
        id
    }

    pub fn index_of(&self, ts: Nanos) -> f64 {
        let n = self.s.len();
        if n == 0 { return 0.0; }
        let i = self.s.bars.partition_point(|b| b.ts <= ts);
        if i < n && i > 0 { return (i - 1) as f64; }
        let step = self.step();
        if i == 0 { (ts - self.s.bars[0].ts) as f64 / step } else { (n - 1) as f64 + ((ts - self.s.bars[n - 1].ts) as f64 / step).max(0.0) }
    }
    fn step(&self) -> f64 {
        let n = self.s.len();
        match self.s.period { Period::Secs(x) => x as f64 * 1e9, _ if n > 1 => ((self.s.bars[n - 1].ts - self.s.bars[0].ts) as f64 / (n - 1) as f64).max(1.0), _ => MIN as f64 }
    }
    pub fn time_at(&self, i: f64) -> Nanos {
        let n = self.s.len();
        if n == 0 { return now(); }
        let k = i.round();
        if k >= 0.0 && (k as usize) < n { return self.s.bars[k as usize].ts; }
        let e = if k < 0.0 { 0 } else { n - 1 };
        self.s.bars[e].ts + ((k - e as f64) * self.step()) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn volume_at_price_is_kept_when_something_reads_it() {
        let (lib, mut notes) = Library::load(std::path::Path::new("none"));
        let mut c = Chart::new(1, ChartFile::default(), &lib, &mut notes);
        c.set.kind = 1;
        assert!(!c.opts(0).full);
        for id in [prof::TPO, prof::VBP, crate::foot::NB] { c.studies = vec![lib.fresh(id, 1).unwrap()]; assert!(c.opts(0).full, "{id}"); }
        (c.studies, c.set.zoom_foot) = (vec![], true);
        assert!(c.opts(0).full);
        c.set.zoom_foot = false;
        c.studies = vec![lib.fresh(crate::regime::REGIME, 1).unwrap()];
        assert!(!c.opts(0).full);
        (c.s, c.loaded) = (Series::new(c.period(), c.opts(0)), true);
        assert!(!c.poor());
        c.levels(0..1);
        assert!(c.poor() && c.opts(0).full);
    }
    #[test]
    fn a_chart_out_of_sight_rests_and_comes_back_the_same() {
        let (lib, mut notes) = Library::load(std::path::Path::new("none"));
        let mut c = Chart::new(1, ChartFile::default(), &lib, &mut notes);
        c.studies = vec![lib.fresh(prof::VBP, 1).unwrap()];
        c.s = Series::new(c.period(), c.opts(0));
        for i in 0..5000i64 { let p = 1000 + i * 7 % 40; c.s.push(&Bar { ts: i * 60_000_000_000, o: p, h: p + 2, l: p - 1, c: p, vol: 5, bid_vol: 2, ask_vol: 3, trades: 2, near: [0; 2] }); }
        c.loaded = true;
        c.calc(true, &HashMap::new(), None, None);
        let show = |c: &Chart| format!("{:?}{:?}{:?}", c.s.bars, c.s.vap, c.studies[0].out.arr.iter().collect::<std::collections::BTreeMap<_, _>>());
        let was = show(&c);
        assert!(c.can_rest());
        c.rest();
        assert!(c.rests && c.s.bars.len() == 2 && c.put_away().is_some());
        c.calc(true, &HashMap::new(), None, None);
        assert!(!c.rests && c.put_away().is_none() && show(&c) == was);
        c.studies[0].set.alert = Alert { enabled: true, formula: "C > 5".into(), ..Default::default() };
        assert!(!c.can_rest());
        c.studies[0].set.alert.enabled = false;
        c.set.auto_trade = true;
        assert!(!c.can_rest());
    }
    #[test]
    fn all_charts_joined_bar_by_bar_as_at_once() {
        let exe = std::env::current_exe().unwrap();
        let Some(dir) = exe.ancestors().find(|d| d.join("arcticfox_indicators_64.dll").exists()) else { eprintln!("the indicators are not built: not tested"); return };
        let (lib, mut notes) = Library::load(dir);
        let mut chart = |n: u32| { let mut c = Chart::new(n, ChartFile { num: n, ..Default::default() }, &lib, &mut notes); (c.set.tick, c.set.vol_unit) = (1.0, 1.0); c.s = Series::new(c.period(), c.opts(0)); c.loaded = true; c };
        let push = |c: &mut Chart, i: i64, off: i64, x: i64| { let p = 1000 * x + i * 7 % 40; c.s.push(&Bar { ts: i * 60_000_000_000 + off, o: p, h: p + 2, l: p - 1, c: p, vol: 5 * x as u64, bid_vol: 2, ask_vol: 3, trades: 2, near: [0; 2] }); };
        let (mut own, mut b, mut d) = (chart(1), chart(2), chart(3));
        for (k, id) in ["t_sum_all", "t_sum_all_bar", "t_mul_all", "t_sum_list"].iter().enumerate() { own.studies.push(lib.fresh(&format!("arcticfox.{id}"), k as u32 + 1).unwrap()); }
        for i in 0..300 { push(&mut own, i, 0, 1); push(&mut b, i, 0, 2); if i % 3 == 0 { push(&mut d, i, 0, 3); } }
        let mut others = HashMap::from([(2, b), (3, d)]);
        own.calc(true, &others, None, None);
        for i in 300..340 {
            push(others.get_mut(&2).unwrap(), i, 0, 2);
            if i % 3 == 0 { push(others.get_mut(&3).unwrap(), i, 0, 3); }
            push(&mut own, i, 0, 1);
            own.calc(false, &others, None, None);
        }
        let show = |c: &Chart| c.studies.iter().map(|s| (0..4).map(|k| s.slot(k).unwrap()[..c.s.len()].to_vec()).collect::<Vec<_>>()).collect::<Vec<_>>();
        let was = show(&own);
        own.calc(true, &others, None, None);
        assert_eq!(format!("{was:?}"), format!("{:?}", show(&own)));
        assert!(was[0][3][320] > 5000.0, "{}", was[0][3][320]);
        own.studies = vec![lib.fresh("arcticfox.t_sum_all", 1).unwrap()];
        assert!(own.joined().is_empty());
        for (name, want) in [("Overlay (Bar)", 1), ("Difference (Bid and Ask Prices)", 1), ("Combination Symbol Chart", 4)] {
            let id = lib.defs.iter().find(|d| d.name == name).unwrap().id.clone();
            let mut s = lib.fresh(&id, 1).unwrap();
            for (k, i) in s.def.inputs.iter().enumerate() { if i.kind == Kind::Chart { s.set.inputs[k] = 2.0; } if i.name == "Use Chart 6" { s.set.inputs[k] = 0.0; } }
            own.studies = vec![s];
            assert_eq!(own.joined(), vec![2; want], "{name}");
        }
        let (mut a, mut z) = (own.set.clone(), ChartSet { symbol: "NQ".into(), ..own.set.clone() });
        (a.bar_set, a.days) = ("0-7-0".into(), 12.0);
        assert!(follow(&a, &mut z) && !follow(&a, &mut z));
        assert_eq!((z.symbol.as_str(), z.bar_set.as_str(), z.days), ("NQ", "0-7-0", 12.0));
        own.studies = ["t_sum_all", "t_sum_all_bar", "t_mul_all", "t_sum_list"].iter().map(|id| lib.fresh(&format!("arcticfox.{id}"), 1).unwrap()).collect();
        assert!(own.reads_all && others[&2].read.get() == 1 && !others[&2].can_rest());
    }
    #[test]
    #[ignore = "a tool: AF_SCID, AF_TICK, AF_FROM and AF_TO (seconds since 1970), AF_BAR=\"type setting\", AF_IDS, AF_OUT"]
    fn values_of_a_chart() {
        let v = |k: &str| std::env::var(k).unwrap();
        let (tick, from, to): (f64, i64, i64) = (v("AF_TICK").parse().unwrap(), v("AF_FROM").parse().unwrap(), v("AF_TO").parse().unwrap());
        let exe = std::env::current_exe().unwrap();
        let (lib, mut notes) = Library::load(exe.ancestors().find(|d| d.join("arcticfox_indicators_64.dll").exists()).unwrap());
        let mut c = Chart::new(1, ChartFile { num: 1, ..Default::default() }, &lib, &mut notes);
        (c.set.tick, c.set.vol_unit, c.set.tick_value) = (tick, 1.0, std::env::var("AF_POINT").map_or(50.0, |p| p.parse().unwrap()) * tick);
        (c.set.start, c.set.end, c.set.evening, c.set.eve_start, c.set.eve_end) = (52_200.0, 76_499.0, true, 76_500.0, 52_199.0);
        c.set.zone = af_chart::time::UTC + 1;
        let bar = v("AF_BAR");
        let (ty, set) = bar.split_once(' ').unwrap();
        let (set, rule) = set.split_once(' ').unwrap_or((set, "1"));
        c.set.brick = rule.parse().unwrap();
        (c.set.kind, c.set.bar_type, c.set.bar_set) = (1, ty.parse().unwrap(), set.into());
        let ids = std::fs::read_to_string(v("AF_IDS")).unwrap();
        let given = std::env::var("AF_SET").unwrap_or_default();
        for (k, id) in ids.lines().enumerate() {
            let mut st = lib.fresh(id, k as u32 + 1).unwrap_or_else(|| panic!("no {id}"));
            for (i, v) in given.split(',').filter_map(|x| x.split_once('=')).filter_map(|(at, v)| Some((at.strip_prefix(&format!("{}.", k + 1))?, v))) { st.set.inputs[i.parse::<usize>().unwrap()] = v.parse().unwrap(); st = lib.open(st.set).unwrap(); }
            c.studies.push(st);
        }
        c.deep.set(true);
        c.s = Series::new(c.period(), c.opts(0));
        af_dtc::scid::each(std::path::Path::new(&v("AF_SCID")), tick, from * 1_000_000_000, &mut |b| if b.ts < to * 1_000_000_000 { c.s.push(&b); }).unwrap();
        if crate::built::main(&c).is_some() { let e = Series::new(c.s.period, c.s.opts); c.base = Some(std::mem::replace(&mut c.s, e)); crate::built::convert(&mut c); }
        c.loaded = true;
        let more = std::env::var("AF_MORE").unwrap_or_default().split(',').filter_map(|m| m.split_once('=')).map(|(n, min)| {
            let num: u32 = n.parse().unwrap();
            let mut d = Chart::new(num, ChartFile { num, ..Default::default() }, &lib, &mut notes);
            d.set = c.set.clone();
            d.set.bar_set = format!("0-{min}-0");
            d.deep.set(true);
            d.s = Series::new(d.period(), d.opts(0));
            af_dtc::scid::each(std::path::Path::new(&v("AF_SCID")), tick, from * 1_000_000_000, &mut |b| if b.ts < to * 1_000_000_000 { d.s.push(&b); }).unwrap();
            d.loaded = true;
            (num, d)
        }).collect::<HashMap<_, _>>();
        if !more.is_empty() { c.num = 2; }
        if let Some((a, z)) = std::env::var("AF_VIEW").ok().as_deref().and_then(|x| x.split_once('-')) { (c.lay.first, c.lay.end) = (a.parse().unwrap(), z.parse().unwrap()); }
        c.calc(true, &more, None, None);
        let (mut out, mut names, mut bars) = (Vec::new(), String::new(), Vec::new());
        for (k, b) in c.s.bars.iter().enumerate() { let q = c.s.brick.get(k).copied().unwrap_or([b.l, b.h]); for x in [b.ts, b.o, b.h, b.l, b.c, b.vol as i64, b.bid_vol as i64, b.ask_vol as i64, b.trades as i64, q[0], q[1]] { bars.extend(x.to_le_bytes()); } }
        for s in &c.studies {
            let Some(s) = &s.inst else {
                let n = s.out.arr.keys().max().copied().unwrap_or(0);
                names += "\n";
                out.extend((n as i32).to_le_bytes());
                for k in 1..=n { for i in 0..c.s.len() { out.extend(s.out.arr.get(&k).and_then(|a| a.get(i)).copied().unwrap_or(f64::NAN).to_le_bytes()); } }
                continue
            };
            names += &(s.subgraphs().iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join("|") + "\n");
            let n = (0..60).rev().find(|k| !s.output(*k).is_empty()).map_or(0, |k| k + 1);
            out.extend((n as i32).to_le_bytes());
            for k in 0..n { for i in 0..c.s.len() { out.extend(s.output(k).get(i).copied().unwrap_or(f64::NAN).to_le_bytes()); } }
        }
        std::fs::write(v("AF_OUT"), out).unwrap();
        std::fs::write(v("AF_OUT") + ".names", names).unwrap();
        std::fs::write(v("AF_OUT") + ".bars", bars).unwrap();
    }
    #[test]
    fn studies_follow_the_main_price_graph() {
        let exe = std::env::current_exe().unwrap();
        let Some(dir) = exe.ancestors().find(|d| d.join("arcticfox_indicators_64.dll").exists()) else { return };
        let (lib, _) = Library::load(dir);
        let mut c = chart(5);
        c.studies = ["t_avg_price", "t_fund_bars"].iter().enumerate().map(|(k, id)| lib.fresh(&format!("arcticfox.{id}"), k as u32 + 1).unwrap()).collect();
        assert!(c.studies[1].set.main_graph);
        c.calc(true, &HashMap::new(), None, None);
        assert_eq!(c.studies[0].arr(0)[4], 103.5 * 0.25);
        c.studies[1].set.hide = true;
        c.calc(true, &HashMap::new(), None, None);
        assert_eq!(c.studies[0].arr(0)[4], 104.0 * 0.25);
    }
    #[test]
    fn alert_repeat() {
        let mut a = Alert { every_s: 10.0, ..Default::default() };
        let mut w = Watch::default();
        let s = 1_000_000_000;
        assert!(due(&a, true, &mut w, 5, 0));
        assert!(!due(&a, true, &mut w, 5, 9 * s));
        assert!(due(&a, true, &mut w, 5, 10 * s));
        a.once = true;
        assert!(!due(&a, true, &mut w, 5, 30 * s), "once per bar holds back the repeat");
        a.once = false;
        a.stop_after = true;
        assert!(due(&a, true, &mut w, 6, 40 * s));
        assert!(!due(&a, false, &mut w, 6, 41 * s) && !due(&a, true, &mut w, 6, 99 * s), "once only");
    }
    #[test]
    fn replay_steps() {
        let r = |skip, empty| Replay { recs: vec![], at: 0, speed: 1.0, run: true, clock: 0, skip, empty, wall: 0, past: crate::data::Past::new(std::path::Path::new("none"), "", 1.0, 0, 0, &mut crate::data::Hub::new("", 1.0, "")), hub: std::rc::Rc::new(crate::data::Hub::new("", 1.0, "")) };
        assert!(r(true, false).skips(61_000_000_000) && !r(true, false).skips(5_000_000_000));
        assert!(r(true, true).skips(1) && !r(false, true).skips(1 << 40));
        assert_eq!(boundary(125, 60, 1), 180);
        assert_eq!(boundary(120, 60, 1), 180);
        assert_eq!(boundary(125, 60, -1), 120);
        assert_eq!(boundary(120, 60, -1), 60);
    }
    use af_chart::Lvl;

    #[test]
    fn own_indicators_change_while_charts_use_them() {
        let dir = std::env::temp_dir().join(format!("af-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("Indicators/My MA.afi");
        std::fs::create_dir_all(dir.join("Indicators")).unwrap();
        let mut day = std::time::SystemTime::now();
        let mut write = |t: &str| {
            std::fs::write(&f, t).unwrap();
            day += std::time::Duration::from_secs(5);
            std::fs::File::options().write(true).open(&f).unwrap().set_modified(day).unwrap();
        };
        write("indicator(\"My MA\")\nn = input(\"Length\", 20)\nk = input(\"Factor\", 1.5)\nplot(sma(close, n) * k, \"MA\", red)\nplot(close, \"Price\", blue)");
        let (mut l, _) = Library::load(&dir);
        let mut s = l.fresh("own.My MA", 3).unwrap();
        assert_eq!((s.name().as_str(), &s.set.inputs, &s.set.names, l.path("own.My MA")), ("My MA", &vec![20.0, 1.5], &["iLength", "iFactor", "sMA", "sPrice"].map(String::from).to_vec(), Some(f.clone())));
        s.set.inputs[0] = 50.0;
        s.set.subs[1].width = 4.0;
        let saved = s.set.clone();
        write("indicator(\"My MA\")\nplot(sma(close))");
        let mut notes = vec![];
        assert!(l.scan(&dir, &mut notes) && notes[0].contains("line 2") && l.renewed.is_empty());
        assert!(!l.find("own.My MA").unwrap().broken);
        write("indicator(\"My MA\", below)\nx = input(\"Text\", \"a\")\nk = input(\"Factor\", 2.5)\nn = input(\"Length\", 20)\nplot(close, \"Price\", blue)\nplot(sma(close, n) * k, \"MA\", green)");
        l.scan(&dir, &mut notes);
        assert_eq!(std::mem::take(&mut l.renewed), ["own.My MA"]);
        let n = l.renew(&s).unwrap();
        assert_eq!((&n.set.inputs, n.set.texts.get(&0).map(String::as_str), n.set.region), (&vec![0.0, 2.5, 50.0], Some("a"), 2));
        assert_eq!((n.set.subs[0].width, n.set.subs[1].color, n.set.id), (4.0, 0x2be3a0, 3));
        assert_eq!(l.open(saved).unwrap().set.inputs, [0.0, 1.5, 50.0]);
        write("plot(");
        let (mut l, _) = Library::load(&dir);
        let b = l.open(n.set.clone()).unwrap();
        assert!(b.def.broken && b.failed().is_some() && b.set == n.set);
        write("n = input(\"Length\", 5)\nplot(n, \"MA\")");
        l.scan(&dir, &mut notes);
        assert_eq!(l.renew(&b).unwrap().set.inputs, [50.0]);
        std::fs::remove_file(&f).unwrap();
        l.scan(&dir, &mut notes);
        assert!(l.find("own.My MA").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn price_levels_have_the_layout_plugins_expect() {
        let l = Lvl { px: -5, bid: 1, ask: 2, n: 3 };
        let a: AfLevel = unsafe { std::mem::transmute(l) };
        assert_eq!((a.px, a.bid, a.ask, a.trades), (-5, 1, 2, 3));
    }

    #[test]
    fn indicators_stand_in_their_groups() {
        let groups = |d: &Def| (0..GROUPS.len()).filter(|g| d.in_group(*g)).collect::<Vec<_>>();
        let named = |id: &str| Def { id: id.into(), ..prof::def(crate::foot::NB) };
        assert_eq!(groups(&prof::def(prof::VBP)), [0, 2]);
        assert_eq!(groups(&prof::def(prof::ANCHOR)), [1, 3]);
        assert_eq!(groups(&prof::def(crate::foot::NB)), [0]);
        for id in crate::built::ids() { assert_eq!(groups(&prof::def(id)), [0], "{id}"); }
        for id in crate::heat::ids() { assert_eq!(groups(&prof::def(id)), [3], "{id}"); }
        assert_eq!((groups(&named("arcticfox.t_wave")), groups(&named("arcticfox.t_elliott")), groups(&named("arcticfox.doji"))), (vec![0], vec![1, 3], vec![1]));
        assert_eq!(groups(&Def { own: true, ..named("own.x") }), [4]);
    }
    #[test]
    fn settings_saved_under_the_old_name_of_volume_profile_stay() {
        let mut d = prof::def(prof::VBP);
        d.inputs.truncate(1);
        d.subs.clear();
        d.inputs[0].name = "Volume Profile Study".into();
        let mut s = StudySet { names: vec!["iVolume by Price Study".into()], inputs: vec![7.0], ..Default::default() };
        fit(&mut s, &d);
        assert_eq!((s.inputs, s.names), (vec![7.0], names(&d)));
    }
    #[test]
    fn an_anchored_profile_starts_with_its_bar() {
        let lib = Library { defs: vec![Rc::new(prof::def(prof::ANCHOR))], ..Default::default() };
        let mut st = lib.fresh(prof::ANCHOR, 1).unwrap();
        let from = |st: &Study, s: &Series| prof::vbp_calc(&st.ins(), s, 0..0, &[]).into_iter().map(|v| v.bars).collect::<Vec<_>>();
        let mut s = Series::new(Period::Secs(60), Opts::default());
        for d in 10..13i64 { for m in 0..100i64 { s.push(&Bar::tick((d * 86_400 + m * 60) * 1_000_000_000, 1000 + m % 20, 10, false)); } }
        assert_eq!(from(&st, &s), [200..300]);
        for b in [0, 130, 299] { prof::anchor(&mut st, &s, b); assert_eq!(from(&st, &s), [b..300]); }
        let sess = af_chart::time::Session { zone: af_chart::time::UTC, start: 9 * 3600, end: 16 * 3600, eve: Some((18 * 3600, 9 * 3600 - 1)), weekend: 3 };
        let mut s = Series::new(Period::Secs(3600), Opts { sess, ..Default::default() });
        for h in 240..312i64 { s.push(&Bar::tick(h * 3600 * 1_000_000_000, 1000 + h, 10, false)); }
        for b in 0..s.len() { prof::anchor(&mut st, &s, b); assert_eq!(from(&st, &s), [b..s.len()]); }
    }

    fn chart(n: i64) -> Chart {
        let mut c = Chart::new(1, ChartFile { num: 1, set: ChartSet { symbol: "ESH7-CME".into(), tick: 0.25, ..Default::default() }, ..Default::default() }, &Library::default(), &mut vec![]);
        for i in 0..n { c.s.push(&Bar::tick(i * 60_000_000_000, 100 + i, 1, false)); }
        c.loaded = true;
        c
    }

    #[test]
    fn alert_fires_once_when_its_condition_turns_true() {
        let mut c = chart(5);
        c.set.alert.formula = "=C >= 26.25".into();
        assert!(c.alerts(None).is_empty());
        for (px, n) in [(105, 1), (106, 0), (104, 0), (107, 1)] {
            c.push(&[Bar::tick(5 * 60_000_000_000, px, 1, false)]);
            assert_eq!(c.alerts(None).len(), n, "at {px}");
        }
        c.set.alert.once = true;
        c.push(&[Bar::tick(5 * 60_000_000_000, 100, 1, false)]);
        c.alerts(None);
        c.push(&[Bar::tick(5 * 60_000_000_000, 110, 1, false)]);
        assert!(c.alerts(None).is_empty(), "only once per bar");
    }

    #[test]
    fn times_map_to_bars_and_back_also_in_the_future() {
        let c = chart(10);
        assert_eq!((c.index_of(3 * 60_000_000_000 + 5), c.index_of(12 * 60_000_000_000)), (3.0, 12.0));
        assert_eq!((c.time_at(4.2), c.time_at(12.0)), (4 * 60_000_000_000, 12 * 60_000_000_000));
    }

    #[test]
    fn undo_steps_keep_the_drawings() {
        let mut c = chart(3);
        c.add_drawing(Drawing { tool: "Line".into(), ..Default::default() });
        assert_eq!(c.add_drawing(Drawing::default()), 2);
        assert_eq!((c.drawings.len(), c.undo.len(), c.undo[1].len()), (2, 2, 1));
    }
}
