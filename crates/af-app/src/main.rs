#![windows_subsystem = "windows"]
mod audit;
mod backtest;
mod big;
mod built;
mod calc;
mod chart;
mod cmd;
mod code;
mod cover;
mod data;
mod dlg;
mod draw;
mod events;
mod flow;
mod focus;
mod foot;
mod frame;
mod funcs;
mod formula;
mod futures;
mod gauge;
mod gex;
mod grid;
mod bm;
mod heat;
mod join;
mod lead;
mod look;
mod model;
mod multi;
mod news;
mod nic;
mod opt;
mod orders;
mod play;
mod panel;
mod prof;
mod regime;
mod sheet;
mod side;
mod desk;
mod bonds;
mod firms;
mod folio;
mod link;
mod own;
mod vols;
mod desks;
mod term;
mod axis;
mod matrix;
mod track;
mod journal;
mod wires;
mod account;
mod atlas;
mod watch;
mod web;
mod tools;
mod update;
mod usage;
mod trade;

use af_core::*;
use af_ui::gfx::lerp;
use af_ui::sys::{self, Cursor, Kind, Show};
use af_ui::{rect, Align, Btn, Canvas, Ev, Hwnd, Mem, Mods, Rect, Ui, THEME};
use chart::{Chart, Library};
use data::{Data, Done};
use draw::{Ctx, Drag};
use model::*;
use std::collections::HashMap;
use std::path::PathBuf;
use trade::Trade;

pub struct Book {
    pub id: u32,
    pub name: String,
    pub path: Option<PathBuf>,
    pub charts: Vec<u32>,
    pub active: u32,
    pub saved: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Pointer,
    Cross,
    Regions,
    Hand,
    Zoom,
    Move,
    Adjust,
    CopyMove,
    CopyAdjust,
    Erase,
    EraseOne,
    Hide,
    Cut,
}

#[derive(Default)]
pub struct Haze {
    worst: f32,
    seen: Nanos,
    bad: u8,
    off: u8,
}
impl Haze {
    fn step(&mut self, charts: bool) -> bool {
        self.bad = if std::mem::take(&mut self.worst) > 17.0 { self.bad + 1 } else { 0 };
        if self.bad < 3 || self.off > 1 { return false; }
        (self.bad, self.off) = (0, if charts && self.off == 0 { 1 } else { 2 });
        true
    }
}
#[cfg(test)]
#[test]
fn glass_gives_way_on_charts_first() {
    let mut h = Haze::default();
    let slow = |h: &mut Haze, n: usize| (0..n).filter(|_| { h.worst = 30.0; h.step(true) }).count();
    assert_eq!((slow(&mut h, 2), h.off), (0, 0));
    assert!(!h.step(true));
    assert_eq!((slow(&mut h, 3), h.off), (1, 1));
    assert_eq!((slow(&mut h, 9), h.off), (1, 2));
}

pub struct App {
    pub set: Settings,
    pub root: PathBuf,
    pub home: PathBuf,
    _lock: Option<std::fs::File>,
    pub main: Hwnd,
    pub mdi: Hwnd,
    mem: Mem,
    beside: Option<Canvas>,
    hint: Option<String>,
    pub data: Data,
    pub lib: Library,
    pub trade: Trade,
    pub other: Trade,
    replaying: bool,
    kept: (Nanos, bool),
    pub chains: gex::Chains,
    pub charts: HashMap<u32, Chart>,
    pub books: Vec<Book>,
    pub cur: usize,
    pub dlgs: HashMap<Hwnd, (dlg::Dlg, Mem)>,
    pub log: Vec<String>,
    pub log_on: bool,
    pub alerts: Vec<[String; 4]>,
    pub tool: String,
    pub mode: Mode,
    pub keys: HashMap<(Mods, u16), u32>,
    pub key: u32,
    pub status: String,
    pub menu: sys::Hmenu,
    pub want: bool,
    pub retry: Nanos,
    pub credit: (bool, Nanos),
    autosaved: Nanos,
    pub scan: Option<cmd::Scan>,
    pub go: Option<(u32, Nanos)>,
    pub flash: Nanos,
    slow: Nanos,
    pub ctx_at: Option<(u32, i32, i32)>,
    pub quitting: bool,
    pub merge_from: Option<Nanos>,
    pub side_off: bool,
    pub shown_menu: bool,
    pub lead_menu: bool,
    pub solo: bool,
    pub stage: focus::Stage,
    pub lone: bool,
    pub track: track::Tracks,
    pub journal: journal::Journal,
    pub wires: wires::Wires,
    pub atlas: atlas::Atlas,
    pub lane: (usize, Option<(f64, f64, Rect)>),
    pub watch: watch::Watch,
    pub events: events::Events,
    pub haze: Haze,
    pub pulls: Option<(lead::Edge, i32)>,
    carried: Option<u32>,
    pub max_menu: bool,
    pub held: Option<Drawing>,
    pub on_top: std::collections::HashSet<Hwnd>,
    outs: HashMap<Hwnd, Mem>,
    only: Option<u32>,
    pub top: bool,
    low: bool,
    pub pending: (Vec<orders::Send>, bool, bool),
    pub doubt: Option<(bool, orders::Work)>,
    pub tests: Vec<backtest::Run>,
    freed: bool,
    pub reports: Vec<backtest::Report>,
    pub second: Option<orders::Second>,
    pub sheet_on: Hwnd,
    pub sheet_from: Option<sheet::Clip>,
    pub group: Option<Vec<PathBuf>>,
    pub doomed: String,
    updated: std::collections::HashSet<String>,
    looked: i64,
    pub usage: [usage::Usage; 2],
    pub account: Option<std::sync::mpsc::Receiver<account::Got>>,
    pub updates: update::Updates,
    reload: HashMap<String, Nanos>,
}

pub const NAME: &str = concat!("Arcticfox Trading ", env!("CARGO_PKG_VERSION"));
pub const TIMER_MS: u32 = 50;
thread_local! {
    static CRASH: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) };
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if matches!(argv.first().map(String::as_str), Some("study" | "indicator")) { std::process::exit(af_cli::run(&argv[1..])); }
    if argv.first().is_some_and(|a| a == "--version") {
        println!("Arcticfox Trading {}+{}", env!("CARGO_PKG_VERSION"), env!("AF_BUILD"));
        return;
    }
    std::panic::set_hook(Box::new(|i| {
        let t = format!("{} | {} {}\n", audit::stamp(), env!("AF_BUILD"), i);
        eprint!("{t}");
        CRASH.with_borrow_mut(|c| c.push(t.clone()));
        use std::io::Write;
        let _ = std::fs::OpenOptions::new().create(true).append(true).open("arcticfox-errors.log").and_then(|mut f| f.write_all(t.as_bytes()));
    }));
    let home = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
    let root = argv.iter().position(|a| a == "--folder").and_then(|k| argv.get(k + 1)).map_or(home.clone(), |f| home.join(f));
    let _ = std::fs::create_dir_all(&root);
    let mut lock = match hold(&root) { Ok(f) => f, Err(w) => { if w != 0 { sys::front(w); } return; } };
    let _ = std::env::set_current_dir(&root);
    let mut set = Settings::load(&root);
    look::start(&mut set);
    web::start(std::path::Path::new(&set.data_dir));
    af_chart::time::weeks_from_sunday(!set.week_monday);
    sys::init();
    if !root.join(FILE).exists() { import_login(&mut set); }
    let (lib, notes) = Library::load(&home);
    let main = sys::create(Kind::Main, NAME, rect(60, 40, 1500, 900), 0);
    let mdi = sys::create(Kind::Child, "", rect(0, 0, 100, 100), main);
    let mut a = App {
        data: Data::new(std::path::Path::new(&set.data_dir)), root, home, _lock: None, main, mdi, mem: Mem::default(), beside: None, hint: None, lib, trade: Trade::default(), other: Trade::replays(), replaying: false, kept: (0, false), chains: gex::Chains::new(std::path::Path::new(&set.data_dir).join("Options")), charts: HashMap::new(), books: vec![], cur: 0, dlgs: HashMap::new(), log: vec![], log_on: true,
        alerts: vec![], tool: String::new(), mode: Mode::Pointer, keys: HashMap::new(), key: 0, looked: 0, usage: Default::default(), account: None, updates: Default::default(), status: String::new(), menu: 0, want: false, retry: 0, credit: (false, 0), autosaved: data::now(), scan: None, go: None, flash: 0, slow: 0, ctx_at: None, quitting: false, merge_from: None, side_off: false, shown_menu: true, lead_menu: false, solo: false, stage: Default::default(), lane: (1, None), lone: false, track: Default::default(), journal: Default::default(), wires: Default::default(), atlas: Default::default(), watch: Default::default(), events: Default::default(), haze: Default::default(), pulls: None, carried: None, max_menu: false, held: None, on_top: Default::default(), outs: HashMap::new(), only: None, top: false, low: false, pending: Default::default(), doubt: None, second: None, tests: vec![], freed: false, reports: vec![], sheet_on: 0, sheet_from: None, group: None, doomed: String::new(), updated: Default::default(), reload: HashMap::new(), set,
    };
    if let Some(f) = &mut lock { use std::io::Write; let _ = f.set_len(0).and_then(|_| write!(f, "{main}")); }
    a._lock = lock;
    if !a.root.join(FILE).exists() { a.save_settings(); }
    a.note("Arcticfox Trading started. Orders are simulated.");
    for n in notes { a.note(n); }
    let (t, told) = Trade::load(&std::path::Path::new(audit::DIR).join(trade::FILE));
    a.trade = t;
    if !told.is_empty() { a.say(told); }
    if a.set.auto_off_on_start { a.set.auto_trade = false; }
    a.keys = cmd::shortcuts(&a.set);
    a.menu = a.build_menu(&[]);
    a.use_menu();
    match a.set.main {
        Some([x, y, w, h, m]) if sys::on_screen(rect(x, y, w, h)) => {
            sys::set_rect(main, rect(x, y, w, h));
            sys::set_rect(main, rect(x, y, w, h));
            sys::show(main, if m == 1 { Show::Max } else { Show::Normal });
        }
        _ => sys::show(main, Show::Max),
    }
    sys::show(mdi, Show::NoActivate);
    if let Some(t) = account::token() { a.account = Some(account::start(t, std::path::Path::new(&a.set.data_dir))); }
    if a.set.open_on_start { for f in a.set.start_files.clone() { a.open_book(PathBuf::from(f)); } }
    for f in argv.iter().filter(|f| f.ends_with(".afc")) { a.open_book(PathBuf::from(f)); }
    if a.set.connect_on_start { a.connect(); }
    a.title();
    if !a.set.data_notice_shown {
        let usage = if a.set.usage { "\n\nArcticfox sends usage data automatically: a random number of this install, version, country, hours of use, functions, indicators, chart types, symbols, kind of feed, rating. It goes to the Arcticfox server with a random token that this install made itself, and to your own server if its address is set in General Settings. Never sent as data: names, logins, passwords, trading accounts, orders, file paths, text of scripts." } else { "" };
        sys::note(main, "Arcticfox Trading", &format!("Arcticfox needs no account.\n\nYour Rithmic login is kept on this PC only. It goes to Rithmic when you connect and never to the Arcticfox server. That server only gives past market depth and options, free.{usage}"));
        a.set.data_notice_shown = true;
        a.save_settings();
    }
    sys::timer(main, 1, TIMER_MS);
    sys::run(Box::new(a));
}

const REACH: f64 = 120.0;
fn further(left: Nanos, first: Option<Nanos>, heated: f64, wait: bool, now: Nanos) -> Option<f64> {
    if wait || heated <= 0.0 || heated >= REACH || left >= first.unwrap_or(now) { return None; }
    let seen = first.map_or(0.0, |_| (now - left) as f64 / 3600e9 + 1.0);
    Some((heated * 2.0).max(seen).min(REACH))
}
#[cfg(test)]
#[test]
fn the_heatmap_reaches_further_back_only_as_long_as_it_helps() {
    let (h, now) = (3_600_000_000_000, 1000 * 3_600_000_000_000);
    assert_eq!(further(now - 3 * h, Some(now - 4 * h), 4.0, false, now), None);
    assert_eq!(further(now - 5 * h, Some(now - 4 * h), 4.0, false, now), Some(8.0));
    assert_eq!(further(now - 30 * h, Some(now - 4 * h), 4.0, false, now), Some(31.0));
    assert_eq!(further(0, None, 4.0, false, now), Some(8.0));
    assert_eq!((further(now - 5 * h, Some(now - 4 * h), 4.0, true, now), further(0, None, REACH, false, now), further(i64::MAX, None, 4.0, false, now)), (None, None, None));
}

pub fn hold(root: &std::path::Path) -> Result<Option<std::fs::File>, Hwnd> {
    use std::os::windows::fs::OpenOptionsExt;
    let p = root.join("arcticfox.lock");
    match std::fs::OpenOptions::new().create(true).truncate(false).write(true).share_mode(1).open(&p) {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.raw_os_error() == Some(32) => Err(std::fs::read_to_string(&p).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0)),
        Err(_) => Ok(None),
    }
}

fn import_login(s: &mut Settings) {
    let Ok(c) = config::Config::load(std::path::Path::new("config.toml")) else { return };
    let r = c.rithmic;
    if r.user.is_empty() { return; }
    if let Some(g) = af_rithmic::rapi_gateways(&r.system).first() { (s.svc.rithmic_system, s.svc.rithmic_gateway) = (r.system, g.to_string()); }
    s.svc.rithmic_pass = secret::seal(r.password.expose());
    s.svc.rithmic_user = r.user;
}

impl App {
    fn append(&self, file: &str, line: &str) {
        use std::io::Write;
        let f = std::fs::OpenOptions::new().create(true).append(true).open(std::path::Path::new(&self.set.data_dir).join(file));
        if let Ok(mut f) = f { let _ = writeln!(f, "{line}"); }
    }
    pub fn note(&mut self, s: impl Into<String>) {
        if !self.log_on { return; }
        let line = format!("{} | {}", s.into(), audit::stamp());
        if self.set.log_file { self.append("MessageLog.txt", &line); }
        self.log.push(line);
        if self.log.len() > 5000 { self.log.drain(..1000); }
        self.redraw_dlg(|d| matches!(d, dlg::Dlg::Log(..)));
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.flash = data::now();
        self.note(self.status.clone());
        sys::redraw(self.main);
    }
    pub fn save_settings(&mut self) {
        if let Err(e) = self.set.save(&self.root) { self.note(format!("Settings could not be saved: {e}")); }
    }
    pub fn book(&mut self) -> Option<&mut Book> {
        self.books.get_mut(self.cur)
    }
    pub fn active(&self) -> Option<u32> {
        if self.only.is_some() { return self.only; }
        self.books.get(self.cur).map(|b| b.active).filter(|k| self.charts.contains_key(k))
    }
    pub fn chart(&mut self) -> Option<&mut Chart> {
        let k = self.active()?;
        self.charts.get_mut(&k)
    }
    pub fn redraw_dlg(&self, f: impl Fn(&dlg::Dlg) -> bool) {
        for (w, (d, _)) in &self.dlgs { if f(d) { sys::redraw(*w); } }
    }
    pub fn redraw(&mut self, k: u32) {
        if let Some(c) = self.charts.get_mut(&k) { c.dirty = true; sys::redraw(c.win); if let Some(f) = c.flow.as_mut() { f.touch(); } }
    }
    pub fn redraw_all(&mut self) {
        for c in self.charts.values_mut() { c.dirty = true; sys::redraw(c.win); sys::redraw(c.frame); if let Some(f) = c.flow.as_mut() { f.touch(); } }
        sys::redraw(self.main);
    }

    pub fn connect(&mut self) {
        self.want = true;
        let pass = secret::open(if self.set.svc.service == 2 { &self.set.svc.dtc_pass } else { &self.set.svc.rithmic_pass });
        match self.data.connect(&self.set, pass) {
            Ok(()) => {
                let n = self.data.conn_name.clone();
                let warn = if self.set.svc.service == 1 { nic::warning(&self.set.rithmic_mac, &nic::list()) } else { None };
                self.say(format!("{n} | Connecting...{}", warn.map_or(String::new(), |w| format!(" {w}"))));
            }
            Err(e) => { self.want = false; self.say(e); self.open_grid(grid::Target::Service, 0); }
        }
        sys::redraw(self.main);
    }
    pub fn disconnect(&mut self) {
        self.want = false;
        if self.data.conn.is_some() || self.data.busy() || self.data.has_free() || self.retry > 0 { self.retry = 0; self.data.disconnect(); self.say("Disconnected from the data feed"); }
    }

    pub fn new_book(&mut self) -> usize {
        let n = (1..).find(|n| !self.books.iter().any(|b| b.name == format!("Chartbook{n}")) && !std::path::Path::new(&format!("Chartbook{n}.afc")).exists()).unwrap_or(1);
        self.key += 1;
        self.books.push(Book { id: self.key, name: format!("Chartbook{n}"), path: None, charts: vec![], active: 0, saved: String::new() });
        self.show_book(self.books.len() - 1);
        self.cur
    }
    pub fn show_book(&mut self, k: usize) {
        self.cur = k.min(self.books.len().saturating_sub(1));
        self.layout();
        self.title();
    }
    pub fn title(&mut self) {
        let mut t = if self.set.title_name.trim().is_empty() { String::from(NAME) } else { self.set.title_name.trim().to_string() };
        if self.root != self.home { t += &format!(" ({})", self.root.file_name().unwrap_or_default().to_string_lossy()); }
        if let Some(b) = self.books.get(self.cur) { t += &format!("  {}", b.name); }
        if let Some(c) = self.active().and_then(|k| self.charts.get(&k)) { t += &format!(" - [{}{}]", c.title(), if c.set.desc.is_empty() { String::new() } else { format!(" | {}", c.set.desc) }); }
        sys::set_title(self.main, &t);
        sys::redraw(self.main);
        for c in self.charts.values().filter(|c| c.frame != 0) { sys::set_title(c.frame, &if c.set.desc.is_empty() { c.title() } else { format!("{} | {}", c.title(), c.set.desc) }); sys::redraw(c.frame); }
    }
    pub fn add_chart(&mut self, f: ChartFile) -> u32 {
        if self.books.is_empty() { self.new_book(); }
        self.key += 1;
        let key = self.key;
        let mut notes = vec![];
        let mut f = f;
        f.set.desc = futures::dated(&multi::home(&f.set.symbol), &f.set.desc, data::now().div_euclid(af_core::store::DAY));
        let book = &self.books[self.cur];
        if f.num == 0 || book.charts.iter().any(|k| self.charts[k].num == f.num) { f.num = book.charts.iter().map(|k| self.charts[k].num).max().unwrap_or(0) + 1; }
        if f.rect[2] < 50 { let n = (book.charts.len() % 8) as i32 * 30; f.rect = [n, n, 900, 560]; f.max = true; }
        let mut c = Chart::new(key, f, &self.lib, &mut notes);
        c.book = book.id;
        c.win = sys::create(Kind::Child, "", rect(c.rect[0], c.rect[1], c.rect[2], c.rect[3]), self.mdi);
        for n in notes { self.note(n); }
        let det = c.detached;
        c.detached = false;
        self.use_account(false);
        self.trade.value(&c.trade_symbol(), c.set.look(), None);
        self.charts.insert(key, c);
        self.books[self.cur].charts.push(key);
        self.load(key);
        self.activate(key);
        if det { self.detach(key); }
        key
    }
    pub fn load(&mut self, key: u32) {
        let Some(c) = self.charts.get(&key) else { return };
        let today = data::now().div_euclid(af_core::store::DAY);
        if c.set.rollover && futures::rollover_day(&c.set.symbol, today).is_some_and(|d| today >= d) {
            if let Some(n) = futures::better(&c.set.symbol, today) { let s = c.set.symbol.clone(); self.note(format!("Rolled over from {s} to {n}")); return self.set_symbol(key, &n, "", 0.0); }
        }
        self.with_chart(key, |c, a| { c.broken = false; c.load(&mut a.data, &a.set) });
        let Some(c) = self.charts.get(&key) else { return };
        if c.reads_depth() { let s = c.set.symbol.clone(); if c.set.flow { sys::pulse(self.main); } self.load_heat(&s); }
        self.redraw(key);
        self.title();
    }
    pub fn load_heat(&mut self, sym: &str) {
        let Some(tick) = self.data.hubs.get(sym).map(|h| h.tick).or_else(|| self.charts.values().find(|c| c.set.symbol == sym).map(|c| c.set.tick)) else { return };
        let hours = self.charts.values().filter(|c| c.set.symbol == sym || c.set.flow && heat::wanted(c).iter().any(|w| w == sym)).map(|c| c.set.heat_hours.max(c.reach)).fold(1.0, f64::max);
        let busy = self.data.fetches(|s| s == sym);
        if let Some(h) = self.data.hubs.get_mut(sym) {
            h.cold = busy;
            if busy && h.heated >= hours { return; }
            (h.heated, h.spared, h.reading) = (hours, false, true);
        }
        self.data.sync(sym);
        let walls = self.data.hubs.get(sym).is_some_and(|h| h.heat_want.get());
        self.data.job(data::Job::Heat { sym: sym.into(), tick, from: data::now() - (hours * 3600.0) as i64 * 1_000_000_000, walls });
    }
    fn reach_back(&mut self, t: Nanos) {
        let mut more = vec![];
        for c in self.charts.values_mut().filter(|c| c.replay.is_none()) {
            let (Some(f), Some(h)) = (&c.flow, self.data.hubs.get(&c.set.symbol)) else { continue };
            let empty = h.tape.is_empty();
            let left = if empty && !h.live { 0 } else { f.back().unwrap_or(i64::MAX) };
            if let Some(r) = further(left, h.tape.first(), h.heated, h.reading || h.tape.is_full(), t) { c.reach = r; more.push(c.set.symbol.clone()); }
        }
        for s in more { self.load_heat(&s); }
    }
    pub fn show_flow(&mut self, k: u32, on: bool) {
        let Some(c) = self.charts.get_mut(&k) else { return };
        (c.set.flow, c.flow) = (on, None);
        let s = c.set.symbol.clone();
        if on { sys::pulse(self.main); self.load_heat(&s); }
        self.redraw(k);
    }
    fn frames(&mut self) {
        let keys: Vec<u32> = self.charts.values().filter(|c| c.set.flow).map(|c| c.key).collect();
        if keys.is_empty() { return sys::pulse(0); }
        let (hidden, active) = (sys::is_min(self.main), self.active());
        for k in keys {
            let c = &self.charts[&k];
            if !sys::visible(c.win) || if c.frame != 0 { sys::is_min(c.frame) } else { hidden } { continue; }
            self.with_chart(k, |c, a| {
                if c.lay.plot.w < 50 || c.broken { return; }
                let Some(mut f) = c.flow.take().or_else(|| flow::Flow::new(c.win, &c.set.view).map(Box::new)) else {
                    (c.set.flow, c.set.heat, c.dirty) = (false, true, true);
                    a.note("The graphics driver has no OpenGL 2: the market heatmap is drawn behind the bars instead");
                    return sys::redraw(c.win);
                };
                let (r, s) = (c.lay.plot, sys::scale(c.win));
                f.tool.clone_from(&a.tool);
                let others = a.linked_drawings(c);
                let tr = a.account_of(c);
                f.frame(c, &a.data.hubs, tr, &a.set, &others, r, s, active == Some(k));
                for (n, t, snd) in std::mem::take(&mut f.extras.alerts) { a.alarm(format!("{} | {n}", c.title()), t, snd); }
                c.flow = Some(f);
            });
        }
    }
    fn heat_drawing(&mut self, k: u32, e: &Ev) -> bool {
        let c = &self.charts[&k];
        let Some(g) = c.lay.geos.first().map(|g| g.1).filter(|g| g.clock.is_some()) else { return false };
        let (s, tool, mode) = (sys::scale(c.win), !self.tool.is_empty(), self.mode);
        let picks = !matches!(mode, Mode::Hand | Mode::Regions | Mode::Zoom);
        let free = |x: i32, y: i32| g.r.has(x, y) && !c.flow.as_ref().is_some_and(|f| f.spot_at(x - c.lay.plot.x, y - c.lay.plot.y));
        let used = match *e {
            Ev::Down(Btn::L, x, y, m) if free(x, y) && (tool || picks && tools::hit(c, x, y, s).is_some()) => self.press(k, Btn::L, x, y, m, s),
            Ev::Down(Btn::L, x, y, _) if free(x, y) => { let c = self.charts.get_mut(&k).unwrap(); c.view.sel = None; false }
            Ev::Dbl(x, y, m) if free(x, y) => {
                if self.tool == "Zig-Zag" && c.view.pts.len() > 1 { let p = std::mem::take(&mut self.charts.get_mut(&k).unwrap().view.pts); self.finish_drawing(k, p); true }
                else if let Some((id, _)) = tools::hit(c, x, y, s) { let d = dlg::Dlg::drawing(k, c, id); self.open_dlg(d); true }
                else if tool { self.press(k, Btn::L, x, y, m, s) } else { false }
            }
            Ev::Up(Btn::L, x, y, m) if tool && tools::clicks(&self.tool) > 1 && c.view.pts.len() == 1 && (x - c.view.press.0).abs().max((y - c.view.press.1).abs()) > 8 => self.press(k, Btn::L, x, y, m, s),
            Ev::Up(b, x, y, _) if matches!(c.view.drag, Drag::Draw { .. }) => { self.up(k, b, x, y); true }
            Ev::Move(x, y, _) if tool || matches!(c.view.drag, Drag::Draw { .. }) => { self.moved(k, x, y, s); false }
            _ => false,
        };
        if used { if let Some(f) = self.charts.get_mut(&k).and_then(|c| c.flow.as_mut()) { f.touch(); } }
        used
    }
    fn flow_event(&mut self, k: u32, e: Ev) -> bool {
        if let Ev::Down(Btn::L, x, y, _) = e { let c = &self.charts[&k]; if news::click(c.win, x - c.lay.plot.x, y - c.lay.plot.y) { return true; } }
        if matches!(e, Ev::Down(..)) && self.active() != Some(k) { self.activate(k); }
        if self.heat_drawing(k, &e) { return true; }
        let now = self.data.hubs.get(&self.charts[&k].set.symbol).map_or(0, data::Hub::clock);
        let c = self.charts.get_mut(&k).unwrap();
        let (ox, oy, s) = (c.lay.plot.x, c.lay.plot.y, sys::scale(c.win));
        if let (Ev::Down(Btn::L, x, y, _), true) = (&e, self.second.is_some()) { if c.lay.plot.has(*x, *y) { return self.second_click(k, *y); } }
        let e = match e {
            Ev::Down(b, x, y, m) if c.lay.btns.has(x, y) => return self.down(k, b, x, y, m, s),
            Ev::Down(b, x, y, m) => Ev::Down(b, x - ox, y - oy, m),
            Ev::Up(b, x, y, m) => Ev::Up(b, x - ox, y - oy, m),
            Ev::Dbl(x, y, m) => Ev::Dbl(x - ox, y - oy, m),
            Ev::Move(x, y, m) => Ev::Move(x - ox, y - oy, m),
            Ev::Wheel(d, x, y, m) => Ev::Wheel(d, x - ox, y - oy, m),
            e => e,
        };
        let dom = c.set.trade_dom || c.set.trade_mode;
        match c.flow.as_mut().unwrap().event(&e, &mut c.set.view, dom, now) {
            flow::Act::Used => {}
            flow::Act::Menu => if let Ev::Down(_, x, y, _) = e { self.ctx_at = Some((k, x + ox, y + oy)); self.chart_menu(k, x + ox, y + oy); },
            flow::Act::Cancel(t) => self.work(orders::Work::Cancel(t)),
            flow::Act::Move(t, px) => self.work(orders::Work::Change(t, Some(px), None)),
            flow::Act::Order(px, stop) => self.dom_order(k, px, stop),
            flow::Act::Symbol(s) => self.set_symbol(k, &s, "", 0.0),
            flow::Act::Press(id, what) => self.heat_press(k, id, what),
            flow::Act::Study(n, b) => self.study_button(k, n, b),
            flow::Act::Heights(a, b, f) => { let (h, a, b) = (&mut c.heights, a.clamp(1, 12) - 1, b.clamp(1, 12) - 1); let all = h[a] + h[b]; let f = f.clamp(0.05, 0.95); (h[a], h[b]) = (all * f, all * (1.0 - f)); }
            flow::Act::Anchor(id, t) => {
                let l = t.div_euclid(1_000_000_000) + af_chart::time::offset(c.s.opts.sess.zone, t);
                if let Some(q) = c.studies.iter_mut().find(|q| q.set.id == id) { for (no, v) in [(45, l.div_euclid(86_400)), (46, l.rem_euclid(86_400))] { if let Some(n) = q.def.inputs.iter().position(|i| i.no == no) { q.set.inputs[n] = v as f64; } } }
            }
            flow::Act::None => if let Ev::Key(vk, m) = e { return self.key(vk, m); } else { return false; },
        }
        true
    }
    fn with_chart<R>(&mut self, key: u32, f: impl FnOnce(&mut Chart, &mut App) -> R) -> Option<R> {
        let mut c = self.charts.remove(&key)?;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut c, self)));
        c.broken |= r.is_err();
        self.charts.insert(key, c);
        r.ok()
    }
    fn match_charts(&mut self, key: u32) {
        let Some(c) = self.charts.get(&key).filter(|c| c.set.kind != 0 && c.replay.is_none()) else { return };
        for num in c.joined() {
            let Some(c) = self.charts.get(&key) else { return };
            let Some(q) = self.charts.values().find(|q| q.num == num && q.book == c.book && q.set.kind != 0 && q.replay.is_none()).map(|q| q.key) else { continue };
            if self.charts.values().any(|o| o.book == c.book && o.num < c.num && o.key != q && o.joined().contains(&num)) { continue; }
            let s = c.set.clone();
            if self.charts.get_mut(&q).is_some_and(|q| chart::follow(&s, &mut q.set)) {
                self.note(format!("Chart #{num} now has the bar period, days to load and session times of the chart its bars are joined with"));
                self.load(q);
            }
        }
    }
    pub fn calc(&mut self, key: u32, full: bool) {
        if full { self.match_charts(key); }
        if let Some(c) = self.charts.get(&key).filter(|c| full && c.loaded && c.set.kind != 0 && c.replay.is_none()) {
            let o = c.opts(self.set.zone);
            let has = c.s.opts;
            if o.full && !has.full || o.takes.is_some_and(|t| o.join != has.join || has.takes.is_none_or(|h| t < h)) { return self.load(key); }
        }
        self.with_chart(key, |c, a| {
            c.broken &= !full;
            c.auto = a.set.auto_trade && c.set.auto_trade && c.replay.is_none() && !a.scans(key);
            a.use_account(c.replay.is_some());
            let left = a.set.loss_limit + a.trade.today(&a.set);
            c.facts = [if a.set.locked { "Trading Locked".into() } else if a.set.loss_limit <= 0.0 { "No Daily Loss Limit".into() } else if left <= 0.0 { "Daily Loss Limit Reached".into() } else { format!("Daily Loss Limit {:.2}, {left:.2} Left", a.set.loss_limit) }, a.root.join("Data").to_string_lossy().into_owned(), format!("{}1{}", a.set.locked as u8, c.set.trade_mode as u8)];
            c.calc(full, &a.charts, a.data.hubs.get(&c.set.symbol), Some(&a.trade));
            c.dirty = true;
            sys::redraw(c.win);
        });
    }
    pub fn activate(&mut self, key: u32) {
        let Some(k) = self.books.iter().position(|b| b.charts.contains(&key)) else { return };
        self.books[k].active = key;
        if let Some(c) = self.charts.get_mut(&key) { c.hidden = false; }
        if k != self.cur { self.cur = k; }
        self.layout();
        if let Some(c) = self.charts.get(&key) { if c.frame != 0 { sys::front(c.frame); } else { sys::raise(c.win); } }
        for q in self.books[k].charts.clone() { self.redraw(q); }
        self.title();
        self.redraw_dlg(|_| true);
    }
    pub fn close_chart(&mut self, key: u32) {
        if self.active() == Some(key) { self.keep_last(); }
        if let Some(c) = self.charts.get(&key) { self.keep_dlgs(c.frame); }
        if let Some(c) = self.charts.remove(&key) { sys::destroy(c.win); if c.frame != 0 { sys::destroy(c.frame); self.outs.remove(&c.frame); } }
        for b in &mut self.books {
            b.charts.retain(|k| *k != key);
            if b.active == key { b.active = b.charts.last().copied().unwrap_or(0); }
        }
        let gone: Vec<Hwnd> = self.dlgs.iter().filter(|(_, d)| d.0.chart() == Some(key)).map(|(w, _)| *w).collect();
        for w in gone { sys::destroy(w); }
        self.release();
        self.layout();
        self.title();
    }
    pub fn release(&mut self) {
        let used: Vec<String> = self.charts.values().flat_map(|c| [c.set.symbol.clone(), c.trade_symbol()]).chain(self.dlgs.values().filter_map(|d| match &d.0 { dlg::Dlg::Sheet(s) => Some(s.symbols()), dlg::Dlg::Term(t) => Some(t.symbols()), _ => None }).flatten()).chain(self.set.alerts.iter().map(|a| a.symbol.clone())).chain(self.set.update_list.iter().cloned()).chain(self.trade.needs().into_iter().chain(self.other.needs()).map(|n| n.0)).chain(self.chains.futures.iter().cloned()).chain(self.charts.values().flat_map(heat::wanted)).chain(self.charts.values().filter_map(|c| multi::parts(&c.set.symbol)).flatten()).collect();
        self.data.keep(&|s| used.iter().any(|u| u == s));
    }
    pub fn book_file(&self, k: usize) -> BookFile {
        let b = &self.books[k];
        BookFile { charts: b.charts.iter().filter_map(|c| self.charts.get(c)).map(Chart::file).collect(), active: self.charts.get(&b.active).map_or(0, |c| c.num) }
    }
    pub fn save_book(&mut self, k: usize, path: Option<PathBuf>) -> bool {
        let Some(b) = self.books.get(k) else { return false };
        let p = path.or_else(|| b.path.clone()).unwrap_or_else(|| PathBuf::from(format!("{}.afc", b.name)));
        let p = std::path::absolute(&p).unwrap_or(p);
        let f = self.book_file(k);
        let r = f.save(&p);
        let ok = r.is_ok();
        match r {
            Ok(()) => {
                let b = &mut self.books[k];
                b.name = p.file_stem().map_or(b.name.clone(), |s| s.to_string_lossy().into_owned());
                b.path = Some(p.clone());
                b.saved = serde_json::to_string(&f).unwrap_or_default();
                self.set.looks.remove(p.to_string_lossy().as_ref());
                self.recent(&p);
                self.say(format!("Saved {}", p.display()));
            }
            Err(e) => self.say(format!("{} could not be saved: {e}", p.display())),
        }
        self.title();
        ok
    }
    pub fn recent(&mut self, p: &std::path::Path) {
        let s = std::path::absolute(p).unwrap_or(p.into()).to_string_lossy().into_owned();
        self.set.recent.retain(|r| *r != s);
        self.set.recent.insert(0, s);
        self.set.recent.truncate(14);
        self.save_settings();
    }
    pub fn open_book(&mut self, p: PathBuf) {
        let p = std::path::absolute(&p).unwrap_or(p);
        if let Some(k) = self.books.iter().position(|b| b.path.as_ref() == Some(&p)) { return self.show_book(k); }
        match BookFile::load(&p) {
            Ok(f) => {
                self.key += 1;
                self.books.push(Book { id: self.key, name: p.file_stem().map_or("Chartbook".into(), |s| s.to_string_lossy().into_owned()), path: Some(p.clone()), charts: vec![], active: 0, saved: serde_json::to_string(&f).unwrap_or_default() });
                self.cur = self.books.len() - 1;
                let looks = self.set.looks.get(p.to_string_lossy().as_ref()).cloned().unwrap_or_default();
                for mut c in f.charts.clone() { if let Some(m) = looks.get(&c.num) { wear(m, &mut c.set, &mut c.look); } self.add_chart(c); }
                if let Some(k) = self.books[self.cur].charts.iter().copied().find(|k| self.charts[k].num == f.active) { self.activate(k); }
                self.recent(&p);
                self.note(format!("Opened {}", p.display()));
            }
            Err(e) => self.say(format!("{}: {e}", p.display())),
        }
        self.show_book(self.cur);
    }
    pub fn changed(&self, k: usize) -> bool {
        let b = &self.books[k];
        !b.charts.is_empty() && serde_json::to_string(&self.book_file(k)).unwrap_or_default() != b.saved
    }
    pub fn close_book(&mut self, ask: bool) {
        let k = self.cur;
        if k >= self.books.len() { return; }
        if ask && self.changed(k) { return sys::choose(self.main, 1 | (self.books[k].id as u64) << 8, "Arcticfox Trading", &format!("Save changes to {}?", self.books[k].name)); }
        for c in self.books[k].charts.clone() { self.close_chart(c); }
        self.books.remove(k);
        self.show_book(k.min(self.books.len().saturating_sub(1)));
    }

    pub fn bars_h(&self, s: f32) -> i32 {
        let n = self.set.bars.iter().zip(&self.set.bars_on).filter(|(b, on)| **on && !b.is_empty()).count() as i32;
        ((n * 38) as f32 * s) as i32
    }
    pub fn bar_w(&self, w: Hwnd) -> i32 { if self.set.tool_bar { (side::WIDTH as f32 * sys::scale(w)) as i32 } else { 0 } }
    pub fn room(&self) -> (i32, i32) { let (w, h) = sys::client(self.main); ((w - self.bar_w(self.main)).max(10), h) }
    pub fn run_bar(&mut self, u: &mut Ui, r: Rect) {
        self.hint = None;
        if r.w <= 0 { return; }
        let (hit, name) = u.scope(9000, |u| side::run(u, self, r));
        self.hint = name;
        if let Some(id) = hit { sys::post(u.w, Ev::Cmd(id)); }
    }
    pub fn news(&self) -> Option<&str> { self.hint.as_deref().or_else(|| (data::now() - self.flash < 6_000_000_000).then_some(self.status.as_str())) }
    pub fn layout(&mut self) {
        af_ui::glass::stale();
        let (w, h) = sys::client(self.main);
        let s = sys::scale(self.main);
        let px = |v: i32| (v as f32 * s) as i32;
        let lead = self.lead();
        let (up, down) = if lead { (lead::BAR, lead::KEYS) } else if self.books.is_empty() { (0, 22) } else if self.set.tabs_bottom { (0, 70) } else { (24, 46) };
        let top = if lead { 0 } else { self.bars_h(s) } + px(up);
        let bot = px(down + if self.credit.0 && !lead { 4 } else { 0 });
        let side = self.bar_w(self.main);
        let (side, top, right, bot) = if self.placed() { let [l, t, r, b] = self.stage_margins(); (side + l, t, r, b) } else { (side, top, 0, bot) };
        let (mw, mh) = ((w - side - right).max(10), (h - top - bot).max(10));
        self.lay_docked();
        sys::set_rect(self.mdi, rect(side, top, mw, mh));
        let active = self.active();
        let any_max = active.and_then(|k| self.charts.get(&k)).is_some_and(|c| c.max && !c.min) && !lead;
        let tiles: HashMap<u32, Rect> = if lead { self.tile_rects().into_iter().collect() } else { HashMap::new() };
        if std::mem::replace(&mut self.max_menu, any_max) != any_max { self.new_menu(); }
        let mut strips = 0;
        let seen: Vec<u32> = self.books.get(self.cur).map_or(vec![], |b| b.charts.iter().copied().filter(|k| self.charts.get(k).is_some_and(|c| (c.rests || c.dozes) && if lead { tiles.contains_key(k) } else { !c.min && !c.hidden && (!any_max || Some(*k) == active) })).collect());
        for k in seen { self.wake(k); }
        for (bi, b) in self.books.iter().enumerate() {
            for k in &b.charts {
                let Some(c) = self.charts.get_mut(k) else { continue };
                if c.detached { continue; }
                if lead {
                    sys::set_hit(c.win, None);
                    match tiles.get(k) {
                        Some(q) => { if sys::get_rect(c.win) != *q { sys::set_rect(c.win, *q); } if !sys::visible(c.win) { sys::show(c.win, Show::NoActivate); } }
                        None => if sys::visible(c.win) { sys::show(c.win, Show::Hide); },
                    }
                    continue;
                }
                if bi == self.cur && c.min && !c.hidden && !any_max {
                    let (sw, sh, row) = (px(230), px(26), (mw / px(230)).max(1));
                    sys::set_hit(c.win, None);
                    sys::set_rect(c.win, rect(strips % row * sw, mh - (strips / row + 1) * sh, sw - 2, sh));
                    if !sys::visible(c.win) { sys::show(c.win, Show::NoActivate); }
                    sys::redraw(c.win);
                    strips += 1;
                    continue;
                }
                let on = bi == self.cur && !c.min && !c.hidden && (!any_max || Some(*k) == active);
                if on {
                    let q = if any_max { rect(0, 0, mw, mh) } else { rect(c.rect[0], c.rect[1], c.rect[2], c.rect[3]) };
                    sys::set_hit(c.win, (!any_max && c.set.title_bar && !c.tucked.0).then_some((rect(px(28), px(4), q.w - px(102), px(20)), px(5))));
                    if sys::get_rect(c.win) != q { sys::set_rect(c.win, q); }
                    if !sys::visible(c.win) { sys::show(c.win, Show::NoActivate); }
                } else if sys::visible(c.win) { sys::show(c.win, Show::Hide); }
            }
        }
        sys::redraw(self.mdi);
        sys::redraw(self.main);
        for k in self.charts.values().filter(|c| c.frame != 0).map(|c| c.key).collect::<Vec<_>>() { self.lay_frame(k); }
    }
    pub fn arrange(&mut self, how: u8) {
        if self.lead() { return self.tile_as(how); }
        let (w, h) = sys::client(self.mdi);
        let v: Vec<u32> = self.books.get(self.cur).map_or(vec![], |b| b.charts.iter().copied().filter(|k| self.charts.get(k).is_some_and(|c| !c.detached && !(self.set.tile_open && how > 0 && (c.min || c.hidden)))).collect());
        let n = v.len() as i32;
        if n == 0 { return; }
        let c = (n as f32).sqrt().ceil() as i32;
        for (i, k) in v.into_iter().enumerate() {
            let i = i as i32;
            let r = match how {
                0 => { let d = (30.0 * sys::scale(self.main)) as i32; [i % 10 * d, i % 10 * d, w * 2 / 3, h * 2 / 3] }
                1 => [0, h * i / n, w, h * (i + 1) / n - h * i / n],
                2 => [w * i / n, 0, w * (i + 1) / n - w * i / n, h],
                _ => {
                    let rows = (n + c - 1) / c;
                    let (a, b) = if how == 3 { (i % c, i / c) } else { (i / rows, i % rows) };
                    let cols = if how == 3 && b == rows - 1 { n - c * (rows - 1) } else { c };
                    if how == 3 { [w * a / cols, h * b / rows, w * (a + 1) / cols - w * a / cols, h * (b + 1) / rows - h * b / rows] } else { let cc = (n + rows - 1) / rows; [w * a / cc, h * b / rows, w * (a + 1) / cc - w * a / cc, h * (b + 1) / rows - h * b / rows] }
                }
            };
            let ch = self.charts.get_mut(&k).unwrap();
            (ch.rect, ch.max, ch.min) = (r, false, false);
        }
        self.layout();
    }

    pub fn hazy(&self, charts: bool) -> bool { if charts { self.set.glass_charts && self.haze.off < 1 } else { self.set.glass_ui && self.haze.off < 2 } }
    fn watch_glass(&mut self, t: Nanos) {
        if t - self.haze.seen < 1_000_000_000 || !(self.hazy(true) || self.hazy(false)) { return; }
        self.haze.seen = t;
        let charts = self.hazy(true);
        if !self.haze.step(charts) { return; }
        af_ui::glass::drop(true, !charts);
        self.say(format!("Glass effect off {} for now: pictures took longer than 17 ms. The setting stays as it is", if charts { "on charts" } else { "on windows" }));
        self.redraw_all();
        self.redraw_dlg(|_| true);
    }

    fn credits(&mut self, t: Nanos) {
        if t - self.credit.1 < 500_000_000 { return; }
        let dir = std::path::PathBuf::from(&self.set.data_dir);
        let mut any = self.set.svc.service == 1 || matches!(self.data.conn, Some(data::Conn::Rithmic(_)));
        let mut lay = vec![];
        for c in self.charts.values_mut() {
            let x = c.symbols().iter().any(|s| self.data.rithmic(&dir, s));
            if std::mem::replace(&mut c.credit, x) != x && c.frame != 0 { lay.push(c.key); }
            any |= x;
        }
        for k in lay { self.lay_frame(k); }
        if std::mem::replace(&mut self.credit, (any, t)).0 != any { self.layout(); sys::redraw(self.main); }
    }
    fn tick(&mut self) {
        self.test_tick();
        let low = sys::is_min(self.main);
        if std::mem::replace(&mut self.low, low) != low && self.set.min_detached {
            for c in self.charts.values().filter(|c| c.frame != 0) { sys::show(c.frame, if low { Show::Min } else { Show::Restore }); }
        }
        let t = data::now();
        self.credits(t);
        self.watch_glass(t);
        for e in CRASH.with_borrow_mut(std::mem::take) { self.say(format!("Internal error, please report it: {}", e.trim())); }
        let mut lap = std::time::Instant::now();
        let mut n = self.data.poll(&self.set);
        play::part("messages", &mut lap);
        self.accounts();
        for s in std::mem::take(&mut n.notes) { self.say(s); }
        for s in af_chart::study_host::take_log() { self.say(format!("Indicator: {s}")); }
        for s in std::mem::take(&mut n.heat) { self.load_heat(&s); }
        for (sym, recs) in &n.trades {
            play::took(sym, recs);
            let keys: Vec<u32> = self.charts.values().filter(|c| c.set.symbol == *sym).map(|c| c.key).collect();
            for k in keys { self.charts.get_mut(&k).unwrap().push(recs); }
        }
        play::part("trades", &mut lap);
        if n.connected { self.conn_notice(true); }
        if n.lost { self.conn_notice(false); }
        if self.set.autosave_min > 0.0 && t - self.autosaved >= (self.set.autosave_min * 60e9) as i64 {
            self.autosaved = t;
            for k in 0..self.books.len() { if self.books[k].path.is_some() && self.changed(k) { self.save_book(k, None); } }
        }
        if n.connected {
            for k in self.charts.values().filter(|c| c.replay.is_none()).map(|c| c.key).collect::<Vec<_>>() { self.load(k); }
            self.retry = 0;
            self.chains.asked.clear();
        }
        if n.forced { self.want = false; self.say("The login is used somewhere else, so it is not repeated by itself. Connect again with F11"); }
        if n.denied {
            (self.want, self.retry) = (false, 0);
            self.say("Rithmic refused the login with code 13. Usually another network adapter is active than at the first login, or the login data are wrong. It is not repeated by itself");
            self.open_helper();
        }
        if n.connected && matches!(&self.data.conn, Some(data::Conn::Rithmic(c)) if c.server.contains("R|API+")) {
            if let Some(mac) = nic::likely(&nic::list()).map(|a| a.mac.clone()).filter(|m| *m != self.set.rithmic_mac) { self.set.rithmic_mac = mac; self.save_settings(); }
        }
        if n.lost && self.want && self.set.reconnect { self.retry = t + 10_000_000_000; }
        if self.retry > 0 && t > self.retry && self.want && self.data.conn.is_none() && !self.data.busy() { self.retry = t + 30_000_000_000; self.connect(); }
        for d in std::mem::take(&mut n.done) { self.on_done(d); }
        self.reloads(t);
        if (t - self.looked).abs() >= 1_000_000_000 { self.looked = t; self.spare(t); self.follow_account(); self.follow_update(t); self.reach_back(t); self.watch_usage(t); }
        play::part("files", &mut lap);
        let odd: Vec<(u32, f64)> = self.charts.values().filter(|c| c.loaded && c.replay.is_none()).filter_map(|c| self.data.hubs.get(&c.set.symbol).map(|h| (c.key, h.tick, c.set.tick))).filter(|x| (x.1 / x.2 - 1.0).abs() > 1e-9).map(|x| (x.0, x.1)).collect();
        for (k, tick) in odd { self.charts.get_mut(&k).unwrap().set.tick = tick; self.load(k); }
        for e in &n.events {
            match e {
                MdEvent::Trade(x) => self.accts().0.print(&x.sym, x.px),
                MdEvent::Bbo(b) => self.accts().0.quote(&b.sym, b.bid, b.ask),
                _ => {}
            }
        }
        if std::mem::take(&mut self.trade.filled) | std::mem::take(&mut self.other.filled) { if self.set.fill_sound { self.sound(2); } }
        let l = af_ui::sys::local_time();
        let (day, secs) = (l[0] as u32 * 10_000 + l[1] as u32 * 100 + l[2] as u32, l[3] as f64 * 3600.0 + l[4] as f64 * 60.0 + l[5] as f64);
        let (live, old) = trade::both(&mut self.trade, &mut self.other);
        let told = live.guard(&mut self.set, day, secs).or_else(|| if self.replaying && self.data.conn.is_none() { old.guard(&mut self.set, day, secs) } else { None });
        if let Some(m) = told { self.say(m); self.redraw_all(); }
        self.replays(t);
        self.tuck();
        self.docks();
        if t - self.kept.0 > 1_000_000_000 && self.accts().0.dirty { self.save_account(); }
        for c in self.charts.values_mut() {
            c.dirty |= t / 1_000_000_000 != c.shown / 1_000_000_000 && c.studies.iter().any(|s| s.def.flags & af_sdk_sys::AF_DECL_CLOCK != 0);
            c.dirty |= c.s.bars.is_empty() && n.touched.contains(&c.set.symbol);
            c.dirty |= c.again || c.studies.iter().any(|s| s.out.again && !s.set.hide);
        }
        for k in self.charts.values().filter(|c| c.poor()).map(|c| c.key).collect::<Vec<_>>() { self.load(k); }
        play::part("orders", &mut lap);
        let mut keys = built::follow(&mut self.charts);
        keys.extend(self.charts.keys().filter(|k| !keys.contains(k)).copied().collect::<Vec<_>>());
        self.resting(t);
        for k in keys {
            let c = self.charts.get_mut(&k).unwrap();
            if std::mem::take(&mut c.again) { self.calc(k, true); }
            if self.charts[&k].rests {
                let c = self.charts.get_mut(&k).unwrap();
                (c.dirty, c.echo, c.quoted, c.shown) = (false, false, false, t);
                continue;
            }
            let c = &self.charts[&k];
            let ms = if c.set.update_ms > 0.0 { c.set.update_ms } else { self.set.update_ms }.max(20.0) as i64;
            let wait = t - c.shown;
            let due = wait >= ms * 1_000_000;
            let live = c.quoted || self.trade.changed || self.other.changed || n.touched.contains(&c.set.symbol) && (c.set.bid_ask || c.set.dom_graph || c.set.trade_dom || c.set.heat);
            if !due || !(c.dirty || c.echo || live) || lap.elapsed().as_millis() >= 6 && wait < ms * 4_000_000 { self.charts.get_mut(&k).unwrap().quoted = live; continue; }
            let calc = (c.dirty || c.echo) && c.loaded;
            if calc { self.calc(k, false); self.check_alerts(k); self.auto_trade(k); self.study_orders(k); }
            let c = self.charts.get_mut(&k).unwrap();
            (c.dirty, c.echo, c.quoted, c.shown) = (false, false, false, t);
            if c.set.flow { continue; }
            if sys::visible(c.win) { c.lay.first = usize::MAX.min(c.lay.first); sys::redraw(c.win); }
        }
        play::part("charts", &mut lap);
        self.study_asks();
        if t - self.slow > 250_000_000 {
            self.slow = t;
            let news: Vec<Hwnd> = self.charts.values().filter(|c| c.studies.iter().any(|s| s.def.id == news::NEWS && !s.set.hide)).map(|c| c.win).collect();
            news::use_dir(std::path::Path::new(&self.set.data_dir));
            news::used(self.active().and_then(|k| self.charts.get(&k)).map_or(0, |c| c.win));
            if !news.is_empty() && news::tick(t) { for w in news { sys::redraw(w); } }
            self.check_symbol_alerts();
            if self.watching() { news::keep(t); self.watch_events(); }
            let trade = std::mem::take(&mut self.trade.changed) | std::mem::take(&mut self.other.changed);
            let live = !n.touched.is_empty() || t % 1_000_000_000 < 260_000_000;
            self.redraw_dlg(|d| d.live(live, trade));
            self.sheets_tick();
            self.term_tick();
            self.options_tick();
            self.partners();
            self.account_symbols();
            self.ghosts();
            self.curves(t);
            self.updates();
            if t % 2_000_000_000 < 260_000_000 { self.lib_scan(); }
            self.scan_step();
            sys::redraw(self.main);
            if self.on_atlas() { sys::redraw(self.mdi); }
            for c in self.charts.values().filter(|c| c.frame != 0) { sys::redraw(c.frame); }
        }
        play::part("windows", &mut lap);
        play::memory(&self.charts);
    }
    fn accts(&mut self) -> (&mut Trade, &mut Trade) {
        trade::both(&mut self.trade, &mut self.other)
    }
    pub fn use_account(&mut self, replay: bool) {
        trade::turn(&mut self.trade, &mut self.other, replay);
    }
    pub fn account(&mut self, k: Option<u32>) {
        let r = k.and_then(|k| self.charts.get(&k)).is_some_and(|c| c.replay.is_some());
        self.use_account(r);
    }
    fn account_of(&self, c: &Chart) -> &Trade {
        if self.trade.replay == c.replay.is_some() { &self.trade } else { &self.other }
    }
    pub fn replay_price(&mut self, k: u32) {
        let c = &self.charts[&k];
        let Some(l) = c.s.bars.last().map(|b| b.c) else { return };
        let ts = c.replay.as_ref().map(|r| r.hub.last.as_ref().map_or(r.clock, |l| l.ts));
        let (sym, look) = (c.trade_symbol(), c.set.look());
        let old = self.accts().1;
        old.value(&sym, look, None);
        old.clock = ts;
        old.quote(&sym, l, l + 1);
    }
    fn accounts(&mut self) {
        let on = self.charts.values().any(|c| c.replay.is_some());
        if on == self.replaying { return; }
        self.replaying = on;
        let old = trade::both(&mut self.trade, &mut self.other).1;
        if on && old.fills.is_empty() { audit::flat(data::now(), true); }
        old.changed = true;
        self.say(if on { "Replay: simulated trades of the replayed chart go to an account of their own, which is not saved" } else { "No chart is replayed any more: simulated trades go to the account they went to before" });
        self.redraw_all();
    }
    pub fn save_account(&mut self) {
        self.meet_charts();
        self.kept.0 = data::now();
        match self.accts().0.save(&std::path::Path::new(audit::DIR).join(trade::FILE)) {
            Ok(()) => self.kept.1 = false,
            Err(e) => if !std::mem::replace(&mut self.kept.1, true) { self.say(format!("The simulated account could not be saved: {e}")); },
        }
    }
    fn meet_charts(&mut self) {
        let v: Vec<(u32, String)> = self.books.iter().filter_map(|b| Some((b, b.path.as_ref()?.display()))).flat_map(|(b, p)| b.charts.iter().filter_map(|k| Some((*k, format!("{p}|{}", self.charts.get(k)?.num)))).collect::<Vec<_>>()).collect();
        self.accts().0.meet(&v)
    }
    fn account_symbols(&mut self) {
        self.meet_charts();
        if self.data.conn.is_none() { return; }
        for (s, tick) in self.accts().0.needs() {
            if self.data.hubs.contains_key(&s) || self.data.svc(&s).is_none() { continue; }
            if af_free::is_free(&s) { self.data.join(&s, &self.set); } else { self.data.quote(&s, tick); }
        }
    }
    fn updates(&mut self) {
        if self.data.conn.is_none() { return self.updated.clear(); }
        for s in self.set.update_list.clone() {
            if self.updated.contains(&s) { continue; }
            self.data.join(&s, &self.set);
            let (Some(tick), Some(svc)) = (self.data.hubs.get(&s).map(|h| h.tick), self.data.svc(&s)) else { continue };
            let days = if self.set.max_days > 0.0 { self.set.max_days } else { self.set.new_days };
            self.data.job(data::Job::Need { sym: s.clone(), tick, svc, from: data::now() - days as i64 * af_core::store::DAY });
            self.updated.insert(s);
        }
    }
    fn spare(&mut self, t: Nanos) {
        let used: std::collections::HashSet<String> = self.charts.values().filter(|c| c.reads_depth()).map(|c| c.set.symbol.clone()).chain(self.charts.values().flat_map(heat::wanted)).collect();
        let mut back = vec![];
        for (s, h) in &mut self.data.hubs {
            if used.contains(s) { if std::mem::take(&mut h.spared) { back.push(s.clone()); } continue; }
            if !self.set.record_depth || h.aside || h.tape.first().is_none_or(|a| a > t - 12 * 60_000_000_000) { continue; }
            h.tape.forget(t - 10 * 60_000_000_000);
            (h.spared, h.heated) = (true, 0.0);
        }
        for s in back { self.load_heat(&s); }
    }
    pub fn wake_all(&mut self) {
        for k in self.charts.keys().copied().collect::<Vec<_>>() { self.wake(k); }
    }
    fn wake(&mut self, k: u32) {
        let Some(c) = self.charts.get_mut(&k) else { return };
        if c.rests { self.calc(k, true); } else if std::mem::take(&mut c.dozes) { self.calc(k, false); }
    }
    fn resting(&mut self, t: Nanos) {
        let all = self.scan.is_some() || !self.tests.is_empty() || self.dlgs.values().any(|d| matches!(d.0, dlg::Dlg::Sheet(_) | dlg::Dlg::Summary));
        let asked: Vec<u32> = self.dlgs.values().filter_map(|d| d.0.chart()).collect();
        let own: Vec<u32> = self.charts.values().filter(|c| c.studies.iter().any(|s| s.def.own)).map(|c| c.book).collect();
        let mut one = false;
        let (mut wake, mut late) = (vec![], vec![]);
        for c in self.charts.values_mut() {
            if sys::visible(c.win) { c.away = 0; } else if c.away == 0 { c.away = t; }
            let needed = c.away == 0 || all || asked.contains(&c.key) || own.contains(&c.book);
            if (c.rests || c.dozes) && (needed || c.read.get() > c.dozes as u8) { wake.push(c.key); if c.read.get() > 0 { late.push(c.book); } }
            else if (!c.rests || c.put_away().is_none() && c.s.len() > 1000) && !needed && t - c.away > 20_000_000_000 && !one && c.can_rest() { c.rest(); sys::forget(c.win); one = true; }
            else if !c.rests && !c.dozes && !needed && t - c.away > 20_000_000_000 && !one && c.can_doze() { c.doze(); sys::forget(c.win); one = true; }
        }
        let used: Vec<u32> = self.charts.values().filter(|c| (c.rests || c.dozes) && self.charts.values().any(|q| q.key != c.key && built::shows(q, c))).map(|c| c.key).collect();
        for k in used { self.charts[&k].read.set(2); wake.push(k); }
        for k in wake { self.wake(k); }
        if one { self.freed = true; } else if std::mem::take(&mut self.freed) { sys::compact(); }
        if !late.is_empty() { for c in self.charts.values_mut().filter(|c| late.contains(&c.book)) { c.again |= !c.rests && (c.reads_all || c.studies.iter().any(|s| s.def.inputs.iter().any(|d| d.kind == chart::Kind::Chart))); } }
    }
    fn reloads(&mut self, t: Nanos) {
        for s in self.data.hubs.iter().filter(|h| h.1.cold).map(|h| h.0.clone()).collect::<Vec<_>>() { if !self.data.fetches(|q| q == s) { self.load_heat(&s); } }
        let now = self.data.waiting() == 0;
        let any = self.reload.values().any(|r| *r <= t);
        let due: Vec<String> = self.reload.iter().filter(|r| *r.1 <= t || now && !self.data.loading.iter().any(|l| l.0 == *r.0) || any && !now).map(|r| r.0.clone()).collect();
        for s in &due { self.reload.remove(s); }
        for s in &due { if self.charts.values().any(|c| c.set.symbol != *s && heat::wanted(c).contains(s)) { self.load_heat(s); } }
        for k in self.charts.values().filter(|c| c.replay.is_none() && due.iter().any(|s| c.uses(s))).map(|c| c.key).collect::<Vec<_>>() { self.load(k); }
    }
    fn partners(&mut self) {
        let want: std::collections::BTreeSet<String> = self.charts.values().flat_map(heat::wanted).chain(self.charts.values().filter_map(|c| multi::parts(&c.set.symbol)).flatten()).collect();
        let heat: std::collections::BTreeSet<String> = self.charts.values().flat_map(heat::wanted).collect();
        let quiet: Vec<String> = self.charts.values().filter(|c| calc::is(&c.set.symbol)).flat_map(|c| multi::parts(&c.set.symbol).unwrap_or_default()).filter(|s| !heat.contains(s)).collect();
        for s in want {
            if !self.data.join(&s, &self.set) || quiet.contains(&s) { continue; }
            self.load_heat(&s);
            let tick = self.data.hubs[&s].tick;
            self.data.trades(&s, tick, &self.set);
        }
        let v = self.charts.values().filter(|c| heat::orders(c)).map(|c| c.set.symbol.clone()).collect();
        self.data.follow(v);
    }
    fn ghosts(&mut self) {
        let mut want = vec![];
        for c in self.charts.values().filter(|c| c.ghost.is_none()) {
            for s in c.studies.iter().filter(|s| s.def.id == built::SYMBOL && !s.set.hide) {
                let sym = s.ins().text(1).trim().to_string();
                if !sym.is_empty() { want.push(((c.key, s.set.id), ChartSet { symbol: sym, trade_symbol: String::new(), flow: false, heat: false, cont: 0, rollover: false, link: 0, tick: 0.0, ..c.set.clone() })); }
            }
        }
        let gone: Vec<u32> = self.charts.values().filter(|c| c.ghost.is_some_and(|g| !want.iter().any(|w| w.0 == g && w.1.symbol == c.set.symbol))).map(|c| c.key).collect();
        for k in &gone { self.charts.remove(k); }
        if !gone.is_empty() { self.release(); }
        for (owner, mut set) in want {
            let same = |a: &ChartSet, b: &ChartSet| (a.kind, a.period(), a.days, a.use_days, a.from, a.to) == (b.kind, b.period(), b.days, b.use_days, b.from, b.to);
            let old = self.charts.values().find(|c| c.ghost == Some(owner)).map(|c| (c.key, same(&c.set, &set), c.set.tick));
            if old.is_some_and(|o| o.1) { continue; }
            let i = self.data.info(&set.symbol);
            let known = i.as_ref().map(|i| i.tick_size).or_else(|| self.set.symbol(&multi::home(&set.symbol)).map(|s| s.tick)).or_else(|| self.data.tick_of(&set.symbol));
            let Some(tick) = known.filter(|t| *t > 0.0) else { self.data.join(&set.symbol, &self.set); continue };
            (set.tick, set.vol_unit) = (tick, i.map_or(1.0, |i| i.unit));
            let key = match old {
                Some((k, ..)) => { self.charts.get_mut(&k).unwrap().set = set; k }
                None => {
                    self.key += 1;
                    let mut c = Chart::new(self.key, ChartFile { set, ..Default::default() }, &self.lib, &mut vec![]);
                    (c.ghost, c.book) = (Some(owner), self.charts.get(&owner.0).map_or(0, |c| c.book));
                    self.charts.insert(self.key, c);
                    self.key
                }
            };
            self.load(key);
        }
    }
    fn curves(&mut self, t: Nanos) {
        let today = t.div_euclid(af_core::store::DAY);
        let mut jobs = vec![];
        for c in self.charts.values_mut() {
            let (key, sym, tick) = (c.key, multi::home(&c.set.symbol), c.set.tick);
            for s in c.studies.iter_mut().filter(|s| s.def.id == built::CURVE && !s.set.hide) {
                let i = s.ins();
                let back: Vec<usize> = (2..=6).map(|n| i.v(n).max(0.0) as usize).collect();
                let months = i.v(1).clamp(1.0, 24.0) as usize;
                let want = back.iter().fold(months as u64, |a, b| a * 1009 + *b as u64);
                let short = s.out.curve.iter().any(|c| c.1.iter().zip(&back).any(|(v, b)| *b > 0 && v.is_none()));
                if s.out.key.2 == want && t - s.out.key.0 < if short { 60 } else { 3600 } * 1_000_000_000 { continue; }
                s.out.key = (t, 0, want);
                let legs: Vec<_> = futures::curve(&sym, today).into_iter().take(months).collect();
                if !legs.is_empty() { jobs.push((sym.clone(), key, s.set.id, tick, legs, back)); }
            }
        }
        for (sym, key, id, tick, legs, back) in jobs { let ask = self.data.svc(&sym); self.data.job(data::Job::Curves { key, id, tick, legs, back, ask }); }
    }
    fn lib_scan(&mut self) {
        let mut notes = vec![];
        let home = self.home.clone();
        self.lib.scan(&home, &mut notes);
        for n in notes { self.say(n); }
        let new = std::mem::take(&mut self.lib.renewed);
        if new.is_empty() { return; }
        for k in self.charts.keys().copied().collect::<Vec<_>>() {
            let c = self.charts.get_mut(&k).unwrap();
            let mut hit = false;
            for s in c.studies.iter_mut().filter(|s| new.contains(&s.set.def)) { if let Some(n) = self.lib.renew(s) { *s = n; hit = true; } }
            if hit { self.calc(k, true); self.redraw(k); }
        }
    }
    fn on_done(&mut self, d: Done) {
        match d {
            Done::Loaded { key, gen, series, first, last, need } => {
                self.with_chart(key, |c, a| if c.gen == gen {
                    c.on_loaded(*series, first.zip(last), need, &mut a.data, &a.set);
                    let last = c.s.bars.last().map(|b| b.c);
                    a.use_account(c.replay.is_some());
                    a.trade.value(&c.trade_symbol(), c.set.look(), last);
                });
                self.calc(key, true);
                self.title();
                if let Some((_, t)) = self.go.take_if(|g| g.0 == key && self.charts.contains_key(&key)) { self.goto(key, t); }
            }
            Done::Changed(sym, why) => {
                if !why.is_empty() { self.say(format!("{sym} | {why}")); }
                let more = self.data.loading.iter().any(|l| l.0 == sym);
                let chain = self.data.waiting() > 0 && self.charts.values().any(|c| c.legs.len() > 1 && c.uses(&sym));
                let wait = if chain { 3_000_000_000 } else if more { 2_000_000_000 } else { 0 };
                self.reload.entry(sym).and_modify(|t| if wait == 0 { *t = 0 }).or_insert(data::now() + wait);
            }
            Done::Rows(sym, v) => {
                for (d, _) in self.dlgs.values_mut() { if let dlg::Dlg::Editor(e) = d { if e.sym == sym { e.rows = v.clone(); e.wait = false; e.file = None; } } }
                self.redraw_dlg(|d| matches!(d, dlg::Dlg::Editor(..)));
            }
            Done::Heat(sym, tick, h, t, lent) => { self.data.adopt(&sym, tick, h, *t, lent); for c in self.charts.values_mut().filter(|c| c.set.symbol == sym) { c.dirty = true; sys::redraw(c.win); } }
            Done::Note(s) => self.say(s),
            Done::Curves(key, id, v, need) => {
                for (s, a, b) in need { let tick = self.charts.get(&key).map_or(0.01, |c| c.set.tick); self.data.ask(&s, tick, af_core::Hist::D1, a, b, false); }
                if let Some(q) = self.charts.get_mut(&key).and_then(|c| c.studies.iter_mut().find(|s| s.set.id == id)) { q.out.curve = v; }
                self.redraw(key);
            }
            Done::Need(tick, v) => for (s, a, b) in v { self.data.ask(&s, tick, af_core::Hist::M1, a, b, false); },
            Done::Gaps(..) | Done::Short(..) | Done::Day(..) => {}
        }
    }
    fn replays(&mut self, t: Nanos) {
        self.track_clock();
        for k in self.charts.values().filter(|c| c.replay.as_ref().is_some_and(|r| r.run)).map(|c| c.key).collect::<Vec<_>>() {
            let c = self.charts.get_mut(&k).unwrap();
            let Some(mut r) = c.replay.take() else { continue };
            r.clock += ((t - r.wall) as f64 * r.speed) as i64;
            r.wall = t;
            let from = r.at;
            while r.at < r.recs.len() && r.recs[r.at].ts <= r.clock { r.at += 1; }
            if r.at == from && r.at < r.recs.len() && r.skips(r.recs[r.at].ts - r.clock) { r.clock = r.recs[r.at].ts; }
            let last = r.recs.get(r.at.wrapping_sub(1)).cloned();
            let read = c.reading();
            let hub = std::rc::Rc::get_mut(&mut r.hub).expect("no chart is being painted");
            for x in &r.recs[from..r.at] { let x = read.take(x); c.s.push(&x); hub.replayed(&x); }
            r.follow(r.clock);
            if r.at >= r.recs.len() { r.run = false; }
            c.dirty |= r.at > from;
            let sym = c.trade_symbol();
            c.replay = Some(r);
            if let Some(l) = last { let old = self.accts().1; old.clock = Some(l.ts); old.quote(&sym, l.c, l.c + 1); old.print(&sym, l.c); }
        }
    }
    fn tuck(&mut self) {
        let (mx, my) = sys::mouse();
        let mut again = false;
        for c in self.charts.values_mut().filter(|c| c.win != 0 && c.view.drag == Drag::None) {
            let near = (28.0 * sys::scale(c.win)) as i32;
            let (x, y) = sys::to_screen(c.win, 0, 0);
            let (w, h) = sys::client(c.win);
            let over = mx >= x && mx < x + w && my >= y && my < y + h;
            let t = if self.set.auto_hide { (!(over && my < y + near), !(over && my >= y + h - near)) } else { (false, false) };
            if t == c.tucked { continue; }
            again |= t.0 != c.tucked.0;
            c.tucked = t;
            sys::redraw(c.win);
        }
        if again { self.layout(); }
    }
    fn run_program(&mut self, path: &str, text: &str) {
        let p = path.trim().trim_matches('"');
        if p.is_empty() { return self.say("No alert program is set in General Settings"); }
        if let Err(e) = std::process::Command::new(p).arg(text).spawn() { self.say(format!("The alert program could not be started: {e}")); }
    }
    fn conn_notice(&mut self, up: bool) {
        let what = if up { "The connection was made" } else { "The connection was lost" };
        self.say(what);
        self.sound(self.set.conn_sound);
        if self.set.conn_popup { self.open_dlg(dlg::Dlg::Message("Connection".into(), what.into())); }
    }
    pub fn sound(&self, k: usize) {
        if k == 0 || self.set.mute { return; }
        sys::sound_times(self.set.sounds.get(k - 1).map_or("none", String::as_str), self.set.sound_times.get(k - 1).map_or(1, |n| *n as u32));
    }
    pub fn alarm(&mut self, source: String, text: String, sound: usize) {
        let text = self.set.alert_text(text, sound);
        self.sound(sound);
        self.alerts.push(["Alert".into(), source.clone(), text.clone(), audit::stamp()]);
        if self.watching() { self.events.alerts.push((source.clone(), text.clone())); }
        if self.set.alert_file { self.append("AlertsLog.txt", &format!("{} | {source} | {text}", audit::stamp())); }
        if self.set.alert_log { self.open_dlg(dlg::Dlg::Alerts(None, 0)); }
        self.say(format!("{source} | {text}"));
        if let Some(p) = self.set.program_of(sound).map(String::from) { self.run_program(&p, &text); }
        if self.set.alert_popup { self.open_dlg(dlg::Dlg::Message("Alert".into(), format!("{source}\n\n{text}"))); }
        self.redraw_dlg(|d| matches!(d, dlg::Dlg::Alerts(..)));
    }
    fn check_alerts(&mut self, k: u32) {
        let r = self.with_chart(k, |c, a| {
            let fired = c.alerts(a.data.hubs.get(&c.set.symbol));
            let n = c.s.len();
            let mut hits = vec![];
            if n > 1 {
                let (a, b, t) = (c.s.bars[n - 2].c as f64 * c.set.tick, c.s.bars[n - 1].c as f64 * c.set.tick, c.s.bars[n - 1].ts);
                for d in c.drawings.iter().filter(|d| d.alert && d.region <= 1 && (d.symbol.is_empty() || d.symbol == c.set.symbol)) { if tools::value_at(c, d, t).iter().any(|v| a < *v && b >= *v || a > *v && b <= *v) { hits.push((d.id, d.tool.clone())); } }
            }
            for h in &hits { if let Some(d) = c.drawings.iter_mut().find(|d| d.id == h.0) { d.alert = false; } }
            (fired, hits, c.title())
        });
        let Some((fired, hits, title)) = r else { return };
        for f in fired {
            if f.run { let p = self.set.alert_program.clone(); self.run_program(&p, &f.text); }
            if f.sound == usize::MAX { self.note(format!("{} | {}", f.source, f.text)); } else { self.alarm(f.source, f.text, f.sound); } }
        for h in hits { self.alarm(title.clone(), format!("Price crossed the {} drawing", h.1), 1); }
    }

    pub fn study_orders(&mut self, k: u32) {
        self.account(Some(k));
        let c = self.charts.get_mut(&k).unwrap();
        let (all, tick, sym) = (std::mem::take(&mut c.orders), c.set.tick, c.trade_symbol());
        for o in all {
            if let Some((side, qty, kind, att)) = orders::obey(&mut self.trade, &sym, tick, &o) { self.enter(vec![orders::Send { chart: k, side, qty, kind, att, x: Default::default() }], false); }
        }
    }
    fn study_asks(&mut self) {
        use af_sdk_sys::*;
        let all: Vec<(u32, u32, i32, f64)> = self.charts.values_mut().flat_map(|c| { let k = c.key; std::mem::take(&mut c.asked).into_iter().map(move |(id, what, arg)| (k, id, what, arg)) }).collect();
        for (k, id, what, arg) in all {
            let Some(c) = self.charts.get_mut(&k) else { continue };
            let Some(st) = c.studies.iter_mut().find(|s| s.set.id == id) else { continue };
            match what {
                AF_ASK_CLOSE_CHART => {
                    if let Some(j) = st.def.inputs.iter().position(|d| d.kind == chart::Kind::Chart) { st.set.inputs[j] = 0.0; st.apply(); }
                    let Some(q) = self.books.iter().find(|b| b.charts.contains(&k)).and_then(|b| b.charts.iter().copied().find(|q| self.charts[q].num as f64 == arg)) else { continue };
                    self.say(format!("An indicator closes chart #{arg}"));
                    self.close_chart(q);
                }
                AF_ASK_CLOSE_BOOK => {
                    let Some(j) = st.def.inputs.iter().position(|d| d.slot as f64 == arg) else { continue };
                    let name = st.set.texts.insert(j, String::new()).unwrap_or_default();
                    st.apply();
                    let bare = |s: &str| std::path::Path::new(s).file_stem().map_or(String::new(), |s| s.to_string_lossy().to_lowercase());
                    match self.books.iter().position(|b| bare(&b.name) == bare(&name)) {
                        Some(b) => { self.say(format!("An indicator closes chartbook {name}")); self.show_book(b); self.close_book(true); }
                        None => self.say(format!("Close Chartbook: {name} is not open")),
                    }
                }
                AF_ASK_SCALE_AUTO => if c.look.range != 0 { c.look.range = 0; sys::redraw(c.win); },
                AF_ASK_EVENING => if c.set.evening != (arg != 0.0) { c.set.evening = arg != 0.0; self.load(k); },
                AF_ASK_PROFILE_NOW => {
                    let now = self.data.hubs.get(&c.set.symbol).map(|h| h.clock()).filter(|t| *t > 0).unwrap_or_else(data::now);
                    let Some(i) = c.s.len().checked_sub(1) else { continue };
                    let (ts, at) = (c.s.bars[i].ts.div_euclid(1_000_000_000), c.s.time[i] as i64);
                    let sec = at + now.div_euclid(1_000_000_000) - ts;
                    let day = (ts - at + 43_200).div_euclid(86_400) + sec.div_euclid(86_400);
                    let Some(v) = c.studies.iter_mut().find(|s| s.set.id as f64 == arg && prof::is_vbp(&s.def.id)) else { self.say("Volume Profile Reset Button: the reference is not a Volume Profile indicator"); continue };
                    for (no, x) in [(33, 5.0), (37, day as f64), (38, 1.0), (39, sec.rem_euclid(86_400) as f64)] { if let Some(j) = v.def.inputs.iter().position(|d| d.no == no) { v.set.inputs[j] = x; } }
                    self.calc(k, true);
                }
                _ => {}
            }
        }
    }
    fn auto_trade(&mut self, k: u32) {
        self.account(Some(k));
        let c = &self.charts[&k];
        if !(self.set.auto_trade && c.set.auto_trade) || self.scans(k) || c.set.alert.formula.trim().is_empty() { return; }
        let Ok(e) = formula::parse(&c.set.alert.formula) else { return };
        let v = c.eval(&e, None, true, self.data.hubs.get(&c.set.symbol));
        let sym = c.trade_symbol();
        let have = self.trade.position(&sym).map_or(0, |p| p.net_qty);
        if v.is_finite() && v != 0.0 && have == 0 && self.trade.working(&sym).next().is_none() { self.order(k, Side::Buy, OrderKind::Market); } else if v == 0.0 && have > 0 { self.trade.flatten(&sym); self.say(format!("{sym} | Auto trading: the condition ended, position closed")); }
    }

    fn paint_bars(&self, u: &mut Ui, a: &mut Rect) -> u32 {
        let (t, mut run) = (THEME, 0);
        let conn = self.data.conn.is_some();
        for k in 0..8 {
            if !self.set.bars_on[k] || self.set.bars[k].is_empty() { continue; }
            let mut r = a.top(u.px(38));
            u.fill(r, t.panel);
            u.c.hline(r.x, r.r(), r.b() - 1, t.line);
            if k == 0 {
                let q = r.left(u.px(250)).inset(u.px(4));
                let (col, head, line) = if conn {
                    let name = self.data.conn_name.split(" (").last().unwrap_or("").trim_end_matches(')').to_string();
                    let load = self.data.loading.first().map(|l| format!("Downloading {}{}", l.0, if self.data.loading.len() > 1 { format!(" +{}", self.data.loading.len() - 1) } else { String::new() }));
                    let (age, rate) = self.data.fresh();
                    let live = match age { Some(a) if a < 0 => format!("Live, {rate:.0} trades/s, PC clock {} ms slow", -a), Some(a) if a < 5_000 => format!("Live, {a} ms delay, {rate:.0} trades/s"), Some(a) => format!("Live, last trade {} s ago", a / 1000), None => "Connected, open a chart".into() };
                    (if load.is_some() { t.warn } else { t.up }, name, load.unwrap_or(live))
                } else if self.data.busy() { (t.warn, "Connecting...".into(), self.data.conn_name.clone()) } else { (t.down, "Not Connected".into(), "F11 connects to the data feed".into()) };
                u.c.round(q, u.px(6), Some(lerp(t.panel, col, 0.14)), Some(lerp(t.panel, col, 0.45)));
                u.c.circle(q.x as f32 + 12.0 * u.s, (q.y + q.h / 2) as f32, 4.0 * u.s, 0.0, col, 1.0);
                let (f, g) = (u.bold(), u.small());
                let (x, w) = (q.x + u.px(24), q.w - u.px(28));
                u.c.text_in(rect(x, q.y + u.px(1), w, q.h / 2), &head, f, t.text, Align::Left);
                u.c.text_in(rect(x, q.y + q.h / 2, w, q.h / 2 - u.px(1)), &line, g, t.dim, Align::Left);
            }
            let bar = self.set.bars[k].clone();
            let f = u.small();
            let wide = |u: &mut Ui, id: u32| if id == 0 { u.px(9) } else { cmd::short(id).lines().map(|l| u.c.text_w(l, f)).max().unwrap_or(0) + u.px(12) };
            if bar.iter().map(|id| wide(u, *id)).sum::<i32>() > r.w {
                let q = r.right(u.px(24));
                let mut left = r.w;
                let n = bar.iter().take_while(|id| { left -= wide(u, **id); left >= 0 }).count();
                let rest: Vec<u32> = bar[n..].iter().copied().filter(|id| *id != 0).collect();
                let tag = u.id(&format!("more commands {k}"));
                if u.scope(900 + k as u64, |u| cmd::tool_button(u, q, "\u{00BB}", true, false)) { u.pop(tag, &rest.iter().map(|id| cmd::short(*id).replace("-\n", "").replace('\n', " ")).collect::<Vec<_>>()); }
                if let Some(id) = u.picked(tag).and_then(|i| rest.get(i)) { run = *id; }
            }
            for (i, id) in bar.iter().enumerate() {
                if *id == 0 { let q = r.left(u.px(9)); u.c.vline(q.x + q.w / 2, q.y + u.px(9), q.b() - u.px(9), t.line); continue; }
                let label = cmd::short(*id);
                let f = u.small();
                let w = label.lines().map(|l| u.c.text_w(l, f)).max().unwrap_or(0) + u.px(12);
                if r.w < w { break; }
                let q = r.left(w);
                let (on, chk) = self.state(*id);
                let hit = u.scope((k * 100 + i) as u64, |u| cmd::tool_button(u, q, &label, on, chk));
                if hit && on { run = *id; }
            }
        }
        run
    }
    fn paint_main(&mut self, c: &mut Canvas) {
        let x = self.bar_w(self.main);
        if x == 0 || !self.placed() { self.hint = None; return self.paint_display(c); }
        let mut mem = std::mem::take(&mut self.mem);
        let bar = c.bounds().left(x);
        self.run_bar(&mut Ui::new(c, &mut mem, self.main), bar);
        mem.shift(x);
        self.mem = mem;
        let (w, h) = ((c.w - x).max(1), c.h);
        let mut q = self.beside.take().filter(|q| (q.w, q.h) == (w, h)).unwrap_or_else(|| Canvas::new(w, h));
        self.paint_display(&mut q);
        self.mem.shift(-x);
        q.pixels();
        c.blit(&q, x, 0);
        self.beside = Some(q);
    }
    fn paint_display(&mut self, c: &mut Canvas) {
        if self.focus() { return self.paint_focus(c); }
        if self.watching() { return self.paint_watch(c); }
        if self.on_axis() { return self.paint_axis(c); }
        if self.on_matrix() { return self.paint_matrix(c); }
        if self.on_tracks() { return self.paint_tracks(c); }
        if self.on_journal() { return self.paint_journal(c); }
        if self.on_wires() { return self.paint_wires(c); }
        if self.on_atlas() { return self.paint_atlas(c); }
        if self.lead() { return self.paint_lead_main(c); }
        self.account(self.active());
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let t = THEME;
        let all = u.c.bounds();
        u.fill(all, t.bg);
        let mut a = all;
        let mut run = 0;
        run = self.paint_bars(&mut u, &mut a).max(run);
        let mut book_bar = if self.books.is_empty() || self.set.tabs_bottom { None } else { Some(a.top(u.px(24))) };
        let rithmic = self.credit.0;
        let mut st = a.bottom(u.px(if rithmic { 26 } else { 22 }));
        let tabs = if self.books.is_empty() { None } else { Some(a.bottom(u.px(24))) };
        if self.set.tabs_bottom && !self.books.is_empty() { book_bar = Some(a.bottom(u.px(24))); }
        if let Some(mut r) = book_bar {
            u.fill(r, t.bg);
            let f = u.font();
            let wide: Vec<i32> = self.books.iter().map(|b| u.c.text_w(&b.name, f) + u.px(26)).collect();
            let (from, go) = more_tabs(&mut u, &mut r, &wide, self.cur, [32888, 32887]);
            if go > 0 { run = go; }
            for (i, b) in self.books.iter().enumerate().skip(from) {
                let w = wide[i].min(r.w);
                if w <= 0 { break; }
                if tab(&mut u, r.left(w), &b.name, i == self.cur, i as u64) { run = 1_000_000 + i as u32; }
            }
        }
        let bar = a.left(self.bar_w(self.main));
        self.run_bar(&mut u, bar);
        let hint = &self.hint;
        u.fill(st, t.panel);
        u.c.hline(st.x, st.r(), st.y, t.line);
        let f = u.small();
        let right = st.right(u.px(440));
        if rithmic { let (y, h) = (st.y + u.px(5), u.px(16)); let w = dlg::logos(&mut u, st.r(), y, h); st.right(w + u.px(10)); }
        let pl = self.trade.today(&self.set) + 0.0;
        let trade = format!("Simulated trading{}{}   |   Daily P/L {pl:+.2}   |   {}", if self.trade.replay { " (replay)" } else { "" }, if self.set.locked { " - LOCKED" } else { "" }, audit::stamp());
        u.c.text_in(rect(right.x, right.y, right.w - u.px(10), right.h), &trade, f, if self.set.locked { t.warn } else { t.dim }, Align::Right);
        let fresh = data::now() - self.flash < 6_000_000_000;
        u.c.text_in(rect(st.x + u.px(10), st.y, st.w - u.px(10), st.h), hint.as_ref().unwrap_or(&self.status), f, if fresh || hint.is_some() { t.text } else { t.dim }, Align::Left);
        let mut flip = None;
        if let (Some(b), Some(mut r)) = (self.books.get(self.cur), tabs) {
            u.fill(r, t.bg);
            let mut names = vec![];
            for (i, k) in b.charts.iter().enumerate() {
                let Some(c) = self.charts.get(k).filter(|c| !c.hidden) else { continue };
                let name = if c.set.title_as_tab && !c.set.title.is_empty() { if self.set.tab_period { format!("{}  {}", c.set.title, c.set.period().name()) } else { c.set.title.clone() } } else { c.title() };
                let f = u.font();
                let w = (u.c.text_w(&name, f) + u.px(26)).min(u.px(320));
                names.push((i, *k, name, w, c.set.link));
            }
            let wide: Vec<i32> = names.iter().map(|n| n.3).collect();
            let (from, go) = more_tabs(&mut u, &mut r, &wide, names.iter().position(|n| n.1 == b.active).unwrap_or(0), [32923, 32922]);
            if go > 0 { run = go; }
            for (i, k, name, w, link) in names.into_iter().skip(from) {
                let w = w.min(r.w);
                if w <= 0 { break; }
                let q = r.left(w);
                if tab(&mut u, q, &name, k == b.active, 500 + i as u64) { run = 2_000_000 + k; }
                if self.set.link_tabs && link > 0 { u.fill(rect(q.x, q.b() - u.px(3), q.w - 1, u.px(3)), LINK_COLORS[(link - 1) % LINK_COLORS.len()]); }
            }
            if let Some(c) = self.charts.get(&b.active) {
                r.left(u.px(14));
                for (n, st) in c.studies.iter().enumerate().rev() {
                    let (f, name) = (u.small(), st.name());
                    let w = u.c.text_w(&name, f) + u.px(24);
                    if w > r.w { break; }
                    let q = r.right(w);
                    let (on, hot) = (!st.set.hide, u.over(q));
                    let (x, y, k) = ((q.x + u.px(9)) as f32, (q.y + q.h / 2) as f32, 3.6 * u.s);
                    if on { u.c.circle(x, y, k, 0.0, t.accent, 1.0); } else { u.c.circle(x, y, k, 1.3 * u.s, t.faint, 1.0); }
                    u.c.text_in(rect(q.x + u.px(17), q.y, q.w, q.h), &name, f, if hot { t.text } else if on { t.dim } else { t.faint }, Align::Left);
                    if u.clicked(q) { flip = Some((b.active, n)); }
                }
            }
        }
        u.finish();
        self.mem = mem;
        if let Some((k, n)) = flip { self.study_button(k, n, 0); sys::redraw(self.main); }
        if run >= 2_000_000 { let k = run - 2_000_000; if let Some(c) = self.charts.get_mut(&k) { c.min = false; } self.activate(k); } else if run >= 1_000_000 { self.show_book(run as usize - 1_000_000); } else if run > 0 { sys::post(self.main, Ev::Cmd(run)); }
    }
    fn paint_mdi(&self, c: &mut Canvas) {
        let t = THEME;
        let r = c.bounds();
        c.gradient(r, t.bg, 1.0, lerp(t.bg, t.panel, 0.9), 1.0);
        if self.books.get(self.cur).is_some_and(|b| !b.charts.is_empty()) { if self.on_matrix() { self.paint_holes(c); } else if self.on_wires() { self.paint_wire_lanes(c); } else if self.on_atlas() { self.paint_ground(c); } return; }
        let s = sys::scale(self.mdi);
        let f = |px: i32, w: i32| af_ui::Font { face: if w > 500 { "Bahnschrift" } else { "Segoe UI" }, px: (px as f32 * s) as i32, weight: w };
        let y = r.h / 2 - (70.0 * s) as i32;
        c.text_in(rect(0, y, r.w, (48.0 * s) as i32), "ARCTICFOX", f(38, 600), lerp(t.bg, t.accent, 0.55), Align::Center);
        for (k, l) in ["F11   Connect to Data Feed", "File > Find Symbol   Open a chart", "Global Settings > Data/Trade Service Settings   Choose the service and login", if self.set.svc.service == 1 && self.set.rithmic_mac.is_empty() { "Rithmic: before the first connection leave only one network adapter active" } else { "" }].iter().enumerate() {
            c.text_in(rect(0, y + ((62 + 24 * k as i32) as f32 * s) as i32, r.w, (22.0 * s) as i32), l, f(13, 400), t.faint, Align::Center);
        }
    }
    fn paint_chart(&mut self, k: u32, c: &mut Canvas) {
        let head = self.tile_head(k);
        let mist = self.charts.get(&k).filter(|_| self.hazy(true)).map(|c| { let r = if c.frame != 0 { c.frame } else { self.main }; let (a, b) = (sys::to_screen(c.win, 0, 0), sys::to_screen(r, 0, 0)); ((a.0 - b.0, a.1 - b.1), sys::client(r)) });
        let framed = head.is_some() || self.charts.get(&k).is_some_and(|ch| !ch.detached && !ch.max) && !self.active().and_then(|a| self.charts.get(&a)).is_some_and(|c| c.max);
        let framed = framed && (!self.placed() || head.is_some());
        let mark = self.event_mark(k);
        let (track, plan) = (self.track_look(k), self.plan_lines(k));
        let bare = self.on_axis() && !self.charts.get(&k).is_some_and(|c| c.detached);
        let (focus, edited) = (self.focus() && !self.charts.get(&k).is_some_and(|c| c.detached), self.dlgs.get(&self.stage.study).and_then(|d| match &d.0 { dlg::Dlg::Study(s) if s.of(k).is_some() => s.of(k), _ => None }));
        let active = self.active() == Some(k) || self.books.get(self.cur).is_some_and(|b| b.active == k);
        let done = self.with_chart(k, |ch, a| {
            if ch.broken { return false; }
            let s = sys::scale(ch.win);
            if ch.min && !ch.detached { draw::strip(c, ch, active, s); return true; }
            if ch.set.flow { draw::around(c, ch, active, framed, s, head); return true; }
            let hub = a.data.hubs.get(&ch.set.symbol).filter(|_| ch.replay.is_none());
            let other = Some(ch.trade_symbol()).filter(|t| *t != ch.set.symbol && !ch.set.trade_only).and_then(|t| a.data.hubs.get(&t)).filter(|_| ch.replay.is_none());
            let ratio = other.map_or(1.0, |h| h.tick / ch.set.tick * if ch.set.trade_mult > 0.0 { ch.set.trade_mult } else { 1.0 });
            let replayed = ch.replay.as_ref().map(|r| r.hub.clone());
            let x = Ctx { set: &a.set, hub, quote: other.or(hub).or(replayed.as_deref()), ratio, trade: a.account_of(ch), active, framed, tool: &a.tool, others: a.linked_drawings(ch), head, mist, levels: focus && !a.stage.peek, edited, mark, bare, track, plan };
            set_unit(ch.set.vol_unit);
            set_digits(ch.set.vol_digits);
            draw::paint(c, ch, &x, s);
            draw::overlay(c, ch, &x, s);
            set_unit(1.0);
            set_digits(0);
            true
        });
        self.axis_moved(k);
        self.track_moved(k);
        if done == Some(true) { return; }
        c.set_clip(c.bounds());
        let (r, f) = (c.bounds(), af_ui::Font { face: "Segoe UI", px: 26, weight: 400 });
        c.fill(r, THEME.bg);
        c.text_in(r, "This chart ran into an error (see arcticfox-errors.log). Press Insert to reload it.", f, THEME.warn, Align::Center);
    }
    fn copied(&self, ch: &Chart) -> Vec<(u32, Drawing)> {
        let v: Vec<u32> = ch.set.copy_drawings.split([',', ' ']).filter_map(|x| x.trim().parse().ok()).collect();
        if v.is_empty() || ch.set.hide_others { return vec![]; }
        self.charts.values().filter(|c| c.key != ch.key && c.book == ch.book && v.contains(&c.num) && (ch.set.copy_other || c.set.symbol == ch.set.symbol)).flat_map(|c| c.drawings.iter().filter(|d| d.region <= 1 && d.style.copy).map(|d| (c.key, d.clone()))).collect()
    }
    fn linked_drawings(&self, ch: &Chart) -> Vec<Drawing> {
        self.copied(ch).into_iter().filter(|(k, d)| ch.view.lent.is_none_or(|l| (l.0, l.1) != (*k, d.id))).map(|x| x.1).collect()
    }
    fn borrow_drawing(&mut self, k: u32, x: i32, y: i32, s: f32) -> Option<(u32, Option<usize>)> {
        let c = &self.charts[&k];
        if !c.set.copy_edit || c.set.copy_drawings.is_empty() { return None; }
        let (of, list): (Vec<u32>, Vec<Drawing>) = self.copied(c).into_iter().unzip();
        let (n, point) = tools::hit_in(c, &list, x, y, s)?;
        let d = list[n].clone();
        let c = self.charts.get_mut(&k)?;
        let id = c.drawings.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        c.view.lent = Some((of[n], d.id, id));
        c.drawings.push(Drawing { id, ..d });
        Some((id, point))
    }
    fn give_back(&mut self, k: u32) {
        let Some(c) = self.charts.get_mut(&k) else { return };
        let Some((of, there, here)) = c.view.lent.take() else { return };
        let d = c.drawings.iter().position(|d| d.id == here).map(|n| c.drawings.remove(n));
        c.view.sel = None;
        let Some(o) = self.charts.get_mut(&of) else { return };
        o.remember();
        if let Some(n) = o.drawings.iter().position(|x| x.id == there) { match d { Some(d) => o.drawings[n] = Drawing { id: there, ..d }, None => { o.drawings.remove(n); } } }
        let win = o.win;
        sys::redraw(win);
        self.redraw(k);
    }

    fn chart_event(&mut self, k: u32, e: Ev) -> bool {
        self.account(Some(k));
        let Some(c) = self.charts.get(&k) else { return false };
        let s = sys::scale(c.win);
        if self.on_axis() && self.lane.0 != 1 && matches!(e, Ev::Down(Btn::L, ..)) { self.lane.0 = 1; sys::redraw(self.main); }
        if self.stage.peek && !c.detached && matches!(e, Ev::Down(Btn::L, ..)) { self.activate(k); self.close_edges(); return true; }
        if self.lead() && !c.detached {
            if let Some(done) = self.title_event(k, &e) { return done; }
        } else if c.min && !c.detached {
            let b = c.lay.btns;
            let Ev::Down(Btn::L, x, y, _) = e else { return if let Ev::Key(vk, m) = e { self.key(vk, m) } else { false } };
            let i = if b.w > 0 && b.has(x, y) { (x - b.x) * 3 / b.w } else { 0 };
            if i == 2 { self.close_chart(k); return true; }
            let c = self.charts.get_mut(&k).unwrap();
            (c.min, c.max) = (false, i == 1);
            self.activate(k);
            return true;
        }
        if let (true, Ev::Wheel(d, x, y, m)) = (self.on_atlas() && self.watch.page == 0 && !self.solo, &e) {
            if let Some(c) = self.charts.get(&k).filter(|c| !c.detached && (m.alt || self.active() != Some(k))) { let r = sys::get_rect(c.win); self.atlas_wheel(*d, r.x + x, r.y + y); return true; }
        }
        if self.set.no_wheel && matches!(e, Ev::Wheel(..)) { return true; }
        let Some(c) = self.charts.get(&k) else { return true };
        if c.flow.is_some() && matches!(e, Ev::Down(..) | Ev::Up(..) | Ev::Dbl(..) | Ev::Move(..) | Ev::Leave | Ev::Wheel(..) | Ev::Key(..)) { return self.flow_event(k, e); }
        match e {
            Ev::Size(..) | Ev::Moved => {
                let lead = self.lead();
                let c = self.charts.get_mut(&k).unwrap();
                if !lead && !c.max && !c.detached && sys::visible(c.win) { let r = sys::get_rect(c.win); c.rect = [r.x, r.y, r.w, r.h]; }
                if matches!(e, Ev::Size(..)) { c.dirty = true; }
            }
            Ev::Active(true) => if self.books.get(self.cur).is_some_and(|b| b.active != k) { self.activate(k) },
            Ev::Down(b, x, y, m) => return self.down(k, b, x, y, m, s),
            Ev::Dbl(x, y, m) => {
                let c = self.charts.get_mut(&k).unwrap();
                if self.tool == "Zig-Zag" && c.view.pts.len() > 1 { let p = std::mem::take(&mut c.view.pts); self.finish_drawing(k, p); return true; }
                if c.lay.scale.has(x, y) && c.set.scaling == 2 { return true; }
                if c.lay.scale.has(x, y) || c.lay.time.has(x, y) { c.look.range = 0; if c.lay.time.has(x, y) { (c.look.spacing, c.look.shift) = (8.0, 0.0); c.look.set_pos(-6.0); } self.redraw(k); return true; }
                if let Some(n) = c.lay.name(x, y).filter(|n| n.2.is_none()).map(|n| n.0).or_else(|| tools::anchor_at(c, x, y, s)) { let d = dlg::Dlg::study(k, c, n); self.open_dlg(d); return true; }
                if let Some((id, _)) = tools::hit(c, x, y, s) { let d = dlg::Dlg::drawing(k, c, id); self.open_dlg(d); return true; }
                return self.down(k, Btn::L, x, y, m, s);
            }
            Ev::Up(Btn::L, x, y, m) if tools::clicks(&self.tool) > 1 && c.view.pts.len() == 1 && (x - c.view.press.0).abs().max((y - c.view.press.1).abs()) > 8 => return self.press(k, Btn::L, x, y, m, s),
            Ev::Up(b, x, y, _) => self.up(k, b, x, y),
            Ev::Move(x, y, _) => self.moved(k, x, y, s),
            Ev::Leave => { let c = self.charts.get_mut(&k).unwrap(); if c.view.drag == Drag::None { c.view.at = None; sys::redraw(c.win); } self.far_cursor(k, None); }
            Ev::Wheel(d, x, _, m) => {
                let c = self.charts.get_mut(&k).unwrap();
                let n = d as f32 / 120.0;
                if c.lay.scale.has(x, c.lay.plot.y + 1) { if c.set.scaling == 2 { return true; } scale_by(c, 0.9f64.powf(n as f64)); } else if m.ctrl == self.set.wheel_zoom || m.shift {
                    let step = if c.is_tpo() { 1.0 } else { self.set.scroll_bars.max(1.0) as f32 };
                    if c.is_tpo() { c.look.shift += n * 90.0; } else { let p = c.look.pos() + n * step; c.look.set_pos(p); }
                } else {
                    let old = c.look.spacing;
                    c.look.spacing = (old * 1.12f32.powf(n)).clamp(0.2, 200.0);
                    let from_right = (c.lay.plot.r() - x) as f32 / s;
                    if !c.is_tpo() { let p = c.look.pos() + from_right / old - from_right / c.look.spacing; c.look.set_pos(p); }
                }
                self.redraw(k);
                self.link_view(k);
            }
            Ev::Key(vk, m) => return self.key(vk, m),
            Ev::Char('j' | 'k' | 'J' | 'K') if self.watching() => {}
            Ev::Char(ch) if self.stage.edges && ch.is_ascii_alphabetic() => { self.close_edges(); self.open_line(&ch.to_string()); }
            Ev::Char(ch) if self.lead() => if self.set.type_symbol && ch.is_ascii_alphabetic() && self.tool.is_empty() { self.open_line(&ch.to_ascii_uppercase().to_string()); },
            Ev::Char(ch) if self.set.type_symbol && ch.is_ascii_alphanumeric() && self.tool.is_empty() => {
                let text = ch.to_ascii_uppercase().to_string();
                self.open_dlg(dlg::Dlg::Prompt(dlg::Prompt { title: "Change Symbol", label: "Symbol", text, id: cmd::SYMBOL_ENTRY | k, fresh: false }));
            }
            _ => return false,
        }
        true
    }
    fn down(&mut self, k: u32, b: Btn, x: i32, y: i32, m: Mods, s: f32) -> bool {
        let used = self.press(k, b, x, y, m, s);
        if self.charts.get(&k).is_some_and(|c| c.view.lent.is_some() && !matches!(c.view.drag, Drag::Draw { .. })) { self.give_back(k); }
        used
    }
    fn press(&mut self, k: u32, b: Btn, x: i32, y: i32, m: Mods, s: f32) -> bool {
        if self.active() != Some(k) { self.activate(k); }
        if b == Btn::L && self.charts.get(&k).is_some_and(|c| !c.set.flow && news::click(c.win, x, y)) { return true; }
        let set = self.set.clone();
        let sel_mode = self.mode;
        let c = self.charts.get_mut(&k).unwrap();
        c.view.at = Some((x, y));
        if c.lay.btns.w > 0 && c.lay.btns.has(x, y) && b == Btn::L {
            let i = (x - c.lay.btns.x) * 3 / c.lay.btns.w;
            match i { 0 => c.min = true, 1 if self.set.look == 0 => return { self.alone(); true }, 1 => c.max = true, _ => { self.close_chart(k); return true; } }
            self.layout();
            return true;
        }
        if b == Btn::L && c.lay.burger.has(x, y) {
            let (x, y) = (c.lay.burger.x, c.lay.burger.b());
            self.ctx_at = Some((k, x, y));
            self.chart_menu(k, x, y);
            return true;
        }
        if b == Btn::R {
            if !c.view.pts.is_empty() { c.view.pts.clear(); sys::redraw(c.win); return true; }
            self.ctx_at = Some((k, x, y));
            self.chart_menu(k, x, y);
            return true;
        }
        if self.second.is_some() && c.lay.plot.has(x, y) { return self.second_click(k, y); }
        if b == Btn::M { c.view.drag = Drag::Pan { x, y, pos: c.pan(), top: c.lay.geos.first().map_or(0.0, |g| g.1.hi), bottom: c.lay.geos.first().map_or(0.0, |g| g.1.lo) }; return true; }
        if let Some((n, _, Some(m))) = c.lay.name(x, y) { self.study_button(k, n, m); return true; }
        let geo = c.lay.geos.first().map(|g| g.1);
        if c.lay.latest.has(x, y) { c.look.set_pos(-6.0); self.redraw(k); self.link_view(k); return true; }
        if c.lay.log.has(x, y) { c.set.log ^= true; self.redraw(k); return true; }
        if c.lay.auto.has(x, y) {
            if c.look.range >= 2 { c.look.range = 0; } else if let Some(g) = geo { (c.look.range, c.look.follow, c.look.top, c.look.bottom) = (2, 0, g.hi, g.lo); }
            self.redraw(k);
            return true;
        }
        if c.lay.scroll.has(x, y) { c.view.drag = Drag::Bar { x, off: c.look.off }; return true; }
        if c.lay.scale.has(x, y) { if let Some(g) = geo.filter(|g| y < g.r.b() && c.set.scaling != 2) { c.view.drag = Drag::Scale { y, top: g.hi, bottom: g.lo, moving: m.ctrl != (c.set.scaling == 1) }; } return true; }
        if c.lay.time.has(x, y) { c.view.drag = Drag::Time { x, sp: c.look.spacing }; return true; }
        if let Some(i) = c.lay.downward().windows(2).position(|w| (y - w[1].1.r.y + (14.0 * s) as i32).abs() < (4.0 * s) as i32) { c.view.drag = Drag::Split { k: i }; return true; }
        if let Some((tag, r)) = c.lay.tags.iter().find(|t| t.1.has(x, y)).cloned() {
            if x > r.r() - (17.0 * s) as i32 { self.work(orders::Work::Cancel(tag)); self.redraw(k); } else if let Some(px) = self.trade.working("").find(|o| o.client_tag == tag).and_then(trade::price) { c.view.drag = Drag::Order { tag, px }; }
            return true;
        }
        if c.lay.dom.has(x, y) && c.set.trade_dom || c.set.trade_mode && self.tool.is_empty() && m.ctrl {
            if let Some(g) = geo { let px = (g.val(y as f32) / c.set.tick).round() as i64; self.dom_order(k, px, m.shift); }
            return true;
        }
        let snap = set.snap_new;
        if !self.tool.is_empty() {
            let Some(p) = tools::point(c, Some((x, y)), snap || self.tool == "Swing Marker" || self.tool == "OHLC Ray") else { return true };
            if c.view.pts.is_empty() { c.view.press = (x, y); c.view.region = c.lay.region(y).map_or(1, |g| g.0); }
            let p = c.lay.region(y).filter(|_| self.tool == "Stationary Text").map_or(p, |g| { let r = g.1.r; (((x - r.x) as f64 / r.w as f64 * 1e6) as i64, (y - r.y) as f64 / r.h as f64) });
            c.view.pts.push(p);
            let need = tools::clicks(&self.tool);
            if need > 0 && c.view.pts.len() >= need { let v = std::mem::take(&mut c.view.pts); self.finish_drawing(k, v); } else { sys::redraw(c.win); }
            return true;
        }
        if let Some(n) = tools::anchor_at(c, x, y, s) { c.view.drag = Drag::Anchor { k: n }; return true; }
        let mut hit = tools::hit(c, x, y, s);
        if hit.is_none() && !matches!(sel_mode, Mode::Zoom | Mode::Hand | Mode::Regions) { hit = self.borrow_drawing(k, x, y, s); }
        let c = self.charts.get_mut(&k).unwrap();
        match (sel_mode, hit) {
            (Mode::Erase | Mode::EraseOne | Mode::Cut, Some((id, _))) => {
                c.remember();
                if sel_mode == Mode::Cut { if let Some(d) = c.drawings.iter().find(|d| d.id == id) { sys::clip_text(c.win, &serde_json::to_string(d).unwrap_or_default()); } }
                c.drawings.retain(|d| d.id != id || d.locked);
                if sel_mode != Mode::Erase { self.mode = Mode::Pointer; }
                self.redraw(k);
                return true;
            }
            (Mode::Hide, Some((id, _))) => { c.remember(); if let Some(d) = c.drawings.iter_mut().find(|d| d.id == id) { d.hidden = true; } self.redraw(k); return true; }
            (Mode::Zoom, _) => { c.view.drag = Drag::Zoom { x, y }; return true; }
            (Mode::Hand | Mode::Regions, _) => {}
            (_, Some((id, point))) => {
                c.view.sel = Some(id);
                let d = c.drawings.iter().find(|d| d.id == id).unwrap().clone();
                if let (false, Some(from)) = (d.locked, tools::point(c, Some((x, y)), false)) { c.view.drag = Drag::Draw { id, point: if matches!(sel_mode, Mode::Move | Mode::CopyMove) { None } else { point }, from, pts: d.pts, copy: matches!(sel_mode, Mode::CopyMove | Mode::CopyAdjust) }; }
                sys::redraw(c.win);
                return true;
            }
            _ => {}
        }
        c.view.sel = None;
        let (top, bottom) = geo.map_or((0.0, 0.0), |g| (g.hi, g.lo));
        c.view.drag = Drag::Pan { x, y, pos: c.pan(), top, bottom };
        sys::redraw(c.win);
        true
    }
    fn moved(&mut self, k: u32, x: i32, y: i32, s: f32) {
        let snap = self.set.snap_adjust;
        let drawing = !self.tool.is_empty();
        let mode = self.mode;
        let c = self.charts.get_mut(&k).unwrap();
        c.view.at = Some((x, y));
        c.view.cross = mode == Mode::Cross || drawing;
        let sp = (c.look.spacing * s).max(0.05);
        let mut full = true;
        match c.view.drag.clone() {
            Drag::Pan { x: x0, y: y0, pos, top, bottom } => {
                let g = c.lay.geos[0].1;
                if c.is_tpo() { c.look.shift = pos + (x - x0) as f32 / s; } else { let room = c.lay.plot.w as f32 / sp - 3.0; c.look.set_pos((pos + (x - x0) as f32 / sp).max(-room)); }
                let far = (14.0 * s) as i32;
                if c.set.scaling != 2 && (c.look.range >= 2 || (y - y0).abs() > far || mode == Mode::Hand) {
                    let dy = if c.look.range >= 2 { y - y0 } else { 0 };
                    if c.look.range < 2 { (c.look.range, c.look.follow) = (2, 0); c.view.drag = Drag::Pan { x: x0, y, pos, top, bottom }; }
                    let d = dy as f64 / g.r.h.max(1) as f64 * (top - bottom) * if g.inv { -1.0 } else { 1.0 };
                    (c.look.top, c.look.bottom) = (top + d, bottom + d);
                }
            }
            Drag::Bar { x: x0, off } => { let w = c.lay.scroll.w.max(1); let n = c.s.len() as i32; c.look.off = (off - (x - x0) * n / w).max(0); }
            Drag::Scale { y: y0, top, bottom, moving } => {
                let h = c.lay.geos[0].1.r.h.max(1) as f64;
                c.look.range = c.look.range.max(3);
                if moving { let d = (y - y0) as f64 / h * (top - bottom); (c.look.top, c.look.bottom) = (top + d, bottom + d); } else { let (mid, r) = ((top + bottom) / 2.0, (top - bottom) / 2.0 * (1.0 + (y - y0) as f64 / h * 2.0).max(0.05)); (c.look.top, c.look.bottom) = (mid + r, mid - r); }
            }
            Drag::Time { x: x0, sp: s0 } => c.look.spacing = (s0 * (1.0 + (x0 - x) as f32 / (300.0 * s)).max(0.05)).clamp(0.2, 200.0),
            Drag::Split { k: i } => {
                let g = c.lay.downward();
                let (a, b) = (g[i], g[i + 1]);
                let total = c.heights[a.0 - 1] + c.heights[b.0 - 1];
                let (y0, y1) = (a.1.r.y, b.1.r.b());
                let f = ((y - y0) as f32 / (y1 - y0).max(1) as f32).clamp(0.05, 0.95);
                (c.heights[a.0 - 1], c.heights[b.0 - 1]) = (total * f, total * (1.0 - f));
            }
            Drag::Draw { id, point, from, pts, .. } => {
                if let Some(p) = tools::point(c, Some((x, y)), snap) {
                    let (di, dv, flow) = (c.index_of(p.0) - c.index_of(from.0), p.1 - from.1, c.flow.is_some());
                    let new: Vec<_> = pts.iter().enumerate().map(|(i, q)| match point { Some(j) if i == j => p, Some(_) => *q, None if flow => (q.0 + (p.0 - from.0), q.1 + dv), None => (c.time_at(c.index_of(q.0) + di), q.1 + dv) }).collect();
                    if let Some(d) = c.drawings.iter_mut().find(|d| d.id == id) { if d.tool != "Stationary Text" { d.pts = new; } else if let Some(g) = c.lay.region(y) { d.pts = vec![(((x - g.1.r.x) as f64 / g.1.r.w as f64 * 1e6) as i64, (y - g.1.r.y) as f64 / g.1.r.h as f64)]; } }
                }
            }
            Drag::Anchor { k: n } => if !c.s.is_empty() {
                let i = c.lay.geos[0].1.bar(x as f32).round().clamp(0.0, c.s.len() as f64 - 1.0) as usize;
                if let Some(q) = c.studies.get_mut(n) { prof::anchor(q, &c.s, i); }
                c.profiles();
            },
            Drag::Order { tag, .. } => { let g = c.lay.geos[0].1; c.view.drag = Drag::Order { tag, px: (g.val(y as f32) / c.set.tick).round() as i64 }; }
            Drag::Zoom { .. } => {}
            Drag::None => {
                full = c.view.cross || c.lay.scale.w > 0;
                let near = c.lay.geos.windows(2).any(|w| (y - w[1].1.r.y + (14.0 * s) as i32).abs() < (4.0 * s) as i32);
                let on = !drawing && (tools::hit(c, x, y, s).is_some() || tools::anchor_at(c, x, y, s).is_some() || c.lay.tags.iter().any(|t| t.1.has(x, y)));
                sys::set_cursor(if near { Cursor::SizeNs } else if c.lay.scale.has(x, y) { Cursor::SizeNs } else if c.lay.time.has(x, y) { Cursor::SizeWe } else if on || mode == Mode::Hand { Cursor::Hand } else if drawing || mode == Mode::Cross || mode == Mode::Zoom { Cursor::Cross } else { Cursor::Arrow });
            }
        }
        if full { sys::redraw(c.win); }
        let far = c.lay.geos.first().filter(|_| c.lay.plot.has(x, y)).map(|g| (if g.1.clock.is_some() { g.1.time(x as f32) } else { c.time_at(g.1.bar(x as f32)) }, g.1.val(y as f32)));
        let dragging = c.view.drag != Drag::None;
        self.far_cursor(k, far);
        if dragging { self.link_view(k); }
        self.redraw_dlg(|d| matches!(d, dlg::Dlg::Values(..) | dlg::Dlg::Tool(..)));
    }
    fn far_cursor(&mut self, k: u32, at: Option<(Nanos, f64)>) {
        let on = self.on_tracks();
        if on && self.track.at != at.map(|a| a.0) { self.track.at = at.map(|a| a.0); sys::redraw(self.main); }
        if self.set.cursor_mode == 0 && !on && at.is_some() { return; }
        let sym = self.charts[&k].set.symbol.clone();
        let mode = if on { 1 } else { self.set.cursor_mode };
        for c in self.charts.values_mut().filter(|c| c.key != k) {
            let new = at.filter(|_| mode == 1 || mode == 2 && c.set.symbol == sym);
            if c.view.far != new { c.view.far = new; sys::redraw(c.win); }
        }
    }
    fn up(&mut self, k: u32, b: Btn, x: i32, y: i32) {
        if b == Btn::R { return; }
        let c = self.charts.get_mut(&k).unwrap();
        match std::mem::take(&mut c.view.drag) {
            Drag::Zoom { x: x0, y: y0 } => {
                if (x - x0).abs() > 8 && !c.is_tpo() {
                    let g = c.lay.geos[0].1;
                    c.view.unzoom.get_or_insert(c.look);
                    let (a, b) = (g.bar(x0.min(x) as f32).max(0.0), g.bar(x0.max(x) as f32));
                    let n = (b - a).max(2.0);
                    c.look.spacing = (g.r.w as f64 / n / sys::scale(c.win) as f64) as f32;
                    c.look.off = (c.s.len() as f64 - 1.0 - b).max(0.0) as i32;
                    if c.look.off == 0 { c.look.fill = 0; }
                    if (y - y0).abs() > 8 { let (p, q) = (g.val(y0.min(y) as f32), g.val(y0.max(y) as f32)); (c.look.range, c.look.top, c.look.bottom) = (3, p.max(q), p.min(q)); }
                }
                self.mode = Mode::Pointer;
            }
            Drag::Draw { id, pts, copy, .. } => {
                let now_pts = c.drawings.iter().find(|d| d.id == id).map(|d| d.pts.clone());
                if now_pts.as_ref().is_some_and(|p| *p != pts) {
                    if let Some(d) = c.drawings.iter_mut().find(|d| d.id == id) { d.pts = pts.clone(); }
                    c.remember();
                    let new = now_pts.unwrap();
                    if copy { let mut d = c.drawings.iter().find(|d| d.id == id).unwrap().clone(); d.pts = new; d.id = c.drawings.iter().map(|d| d.id).max().unwrap() + 1; c.drawings.push(d); } else if let Some(d) = c.drawings.iter_mut().find(|d| d.id == id) { d.pts = new; }
                }
                if matches!(self.mode, Mode::Move | Mode::Adjust | Mode::CopyMove | Mode::CopyAdjust) { self.mode = Mode::Pointer; }
            }
            Drag::Order { tag, px } => self.work(orders::Work::Change(tag, Some(px), None)),
            _ => {}
        }
        self.give_back(k);
        self.redraw(k);
        self.link_view(k);
    }
    pub fn finish_drawing(&mut self, k: u32, pts: Vec<(Nanos, f64)>) {
        let tool = self.tool.clone();
        if tool == tools::ANCHORED { self.tool.clear(); return self.add_anchored(k, pts[0].0); }
        let style = tools::style(&self.set, &tool);
        let c = self.charts.get_mut(&k).unwrap();
        let mut pts = pts;
        if tool == "Swing Marker" { pts[0].0 = c.time_at(c.index_of(pts[0].0)); }
        let id = c.add_drawing(Drawing { tool: tool.clone(), region: c.view.region.max(1), pts, style, ..Default::default() });
        c.view.sel = Some(id);
        self.tool.clear();
        self.redraw(k);
        if matches!(tool.as_str(), "Text" | "Stationary Text" | "Date Marker") { let d = dlg::Dlg::text(k, &self.charts[&k], id); self.open_dlg(d); }
    }

    pub fn key(&mut self, vk: u16, m: Mods) -> bool {
        if vk == 0x79 && m.ctrl { self.cmd(34502); return true; }
        if vk == 0x1b && (self.stage.edges || self.stage.peek) { self.close_edges(); return true; }
        if vk == 0x1b {
            if self.second.take().is_some() { self.say("The order was not entered"); }
            self.tool.clear();
            self.mode = Mode::Pointer;
            if let Some(c) = self.chart() { c.view.pts.clear(); c.view.sel = None; c.view.drag = Drag::None; sys::redraw(c.win); }
            return true;
        }
        if self.lead() && self.lead_key(vk, m) { return true; }
        if m == Mods::default() || vk == 0x24 || vk == 0x23 {
            if let Some(k) = self.active() {
                let c = self.charts.get_mut(&k).unwrap();
                let tpo = c.is_tpo();
                let page = if tpo { 3 } else { (c.lay.plot.w as f32 / (c.look.spacing * sys::scale(c.win)).max(0.1)) as i32 };
                let all = c.s.len() as i32;
                let done = match vk {
                    0x25 => { c.look.off += 1; true }
                    0x27 => { c.look.off = (c.look.off - 1).max(0); true }
                    0x26 => { c.space(1.1); true }
                    0x28 => { c.look.spacing = (c.look.spacing / 1.1).max(0.2); true }
                    0x21 => { c.space(1.6); true }
                    0x22 => { c.look.spacing = (c.look.spacing / 1.6).max(0.2); true }
                    0x24 if !m.ctrl => { c.look.off = all - page / 2; true }
                    0x23 if !m.ctrl => { c.look.to_end(c.set.lock_fill); true }
                    0x2e if c.view.sel.is_some() => { let id = c.view.sel.take().unwrap(); c.remember(); c.drawings.retain(|d| d.id != id || d.locked); true }
                    _ => false,
                };
                if done { self.redraw(k); self.link_view(k); return true; }
            }
        }
        self.shortcut(vk, m)
    }
    fn shortcut(&mut self, vk: u16, m: Mods) -> bool {
        if let Some(id) = self.keys.get(&(m, vk)).copied().filter(|id| self.set.trade_keys || !(orders::MENU..orders::KEYS + 100).contains(id)) { self.cmd(id); return true; }
        false
    }
    pub fn leads(&self, k: u32) -> bool {
        let c = &self.charts[&k].set;
        c.master || !self.charts.values().any(|q| q.set.link == c.link && q.set.master)
    }
    pub fn link_view(&mut self, k: u32) {
        let c = &self.charts[&k];
        let (l, w) = (c.set.link, c.set.link_what.clone());
        if l == 0 || !(w[2] || w[6] || w[8]) || c.is_tpo() || !self.leads(k) { return; }
        let last = c.time_at((c.s.len() as i32 - 1 - c.look.off) as f64);
        let look = c.look;
        for q in self.charts.values_mut().filter(|q| q.key != k && q.set.link == l && !q.s.is_empty()) {
            q.bars_back();
            if w[2] { q.look.off = if look.off == 0 { 0 } else { (q.s.len() as f64 - 1.0 - q.index_of(last)).max(0.0) as i32 }; }
            if w[6] { q.look.spacing = look.spacing; }
            if w[8] { (q.look.range, q.look.top, q.look.bottom) = (look.range, look.top, look.bottom); }
            sys::redraw(q.win);
        }
    }
}

pub fn scale_by(c: &mut Chart, f: f64) {
    if let Some((_, g)) = c.lay.geos.first() { let (m, r) = ((g.hi + g.lo) / 2.0, (g.hi - g.lo) / 2.0 * f); (c.look.range, c.look.top, c.look.bottom) = (c.look.range.max(3), m + r, m - r); }
}

const LINK_COLORS: [af_ui::Rgb; 10] = [0xff4d73, 0x3b9dff, 0x2be3a0, 0xffd166, 0xc77dff, 0xff9d4d, 0x22d3ee, 0xb8f34a, 0xff5fa2, 0x9aa8ff];
fn first_tab(wide: &[i32], active: usize, room: i32) -> usize {
    if wide.iter().sum::<i32>() <= room { return 0; }
    let mut left = room;
    let n = wide.iter().take(active + 1).rev().take_while(|w| { left -= **w; left >= 0 }).count();
    (active + 1).saturating_sub(n.max(1)).min(wide.len().saturating_sub(1))
}
#[cfg(test)]
#[test]
fn the_tab_in_use_is_always_shown() {
    assert_eq!((first_tab(&[50, 50, 50], 2, 150), first_tab(&[50, 50, 50], 0, 100), first_tab(&[50, 50, 50], 2, 100)), (0, 0, 1));
    assert_eq!((first_tab(&[50, 90, 50], 1, 60), first_tab(&[], 0, -5)), (1, 0));
}
fn more_tabs(u: &mut Ui, r: &mut Rect, wide: &[i32], active: usize, go: [u32; 2]) -> (usize, u32) {
    if first_tab(wide, active, r.w) == 0 && wide.iter().sum::<i32>() <= r.w { return (0, 0); }
    let mut run = 0;
    for (s, id) in [("\u{25C2}", go[0]), ("\u{25B8}", go[1])] { if tab(u, r.left(u.px(34)), s, false, 0) { run = id; } }
    (first_tab(wide, active, r.w), run)
}
fn tab(u: &mut Ui, r: Rect, s: &str, on: bool, id: u64) -> bool {
    let t = u.t;
    let hot = u.over(r);
    u.fill(rect(r.x, r.y, r.w - 1, r.h), if on { t.raised } else if hot { t.hover } else { t.panel });
    if on { u.fill(rect(r.x, r.y, r.w - 1, u.px(2)), t.accent); }
    let f = u.font();
    u.c.text_in(rect(r.x + u.px(12), r.y, r.w - u.px(20), r.h), s, f, if on { t.text } else { t.dim }, Align::Left);
    let _ = id;
    u.clicked(r)
}

impl sys::App for App {
    fn paint(&mut self, w: Hwnd, c: &mut Canvas) {
        if w == self.main { return self.paint_main(c); }
        if w == self.mdi { return self.paint_mdi(c); }
        if let Some(k) = self.framed(w) { return self.paint_frame(k, c); }
        let t = std::time::Instant::now();
        match self.charts.values().find(|x| x.win == w).map(|x| x.key) { Some(k) => self.paint_chart(k, c), None => self.paint_dlg(w, c) }
        self.haze.worst = self.haze.worst.max(t.elapsed().as_secs_f32() * 1000.0);
    }
    fn event(&mut self, w: Hwnd, e: Ev) -> bool {
        if matches!(e, Ev::Down(Btn::L, ..)) && self.pad_open(w) { self.close_pad(); }
        if matches!(e, Ev::Down(..)) && w != self.main && self.framed(w).is_none() && self.line_win().is_some_and(|l| l != w) { self.close_line(); }
        if let Ev::KeyUp(vk) = e { self.key_up(vk); return true; }
        if let Some(k) = self.framed(w) { return self.frame_event(k, w, e); }
        if let Ev::Cmd(id) = e { self.cmd(id); return true; }
        if let Ev::MenuInit(m) = e { self.menu_init(m); return true; }
        if let Some(k) = self.charts.values().find(|x| x.win == w).map(|x| x.key) {
            if let Ev::Files(tag, v) = e { self.files(tag, v); return true; }
            return self.chart_event(k, e);
        }
        if w == self.main && (self.on_journal() || self.on_wires() || self.on_atlas()) {
            if matches!(e, Ev::Down(..)) { sys::focus(w); }
            if self.mem.focus != 0 && matches!(e, Ev::Key(_, m) if !m.alt) || self.mem.focus != 0 && matches!(e, Ev::Char(_)) { if self.mem.feed(&e) { sys::redraw(w); } return true; }
        }
        if w == self.main || w == self.mdi {
            match e {
                Ev::Frame => { let t = std::time::Instant::now(); self.tick(); let mut lap = std::time::Instant::now(); self.frames(); play::part("heatmap", &mut lap); play::round(t); }
                Ev::Timer(_) => self.tick(),
                Ev::Size(..) if w == self.main => self.layout(),
                Ev::Close => self.exit(),
                Ev::End if w == self.main => self.end(),
                Ev::Gone if w == self.main => sys::quit(),
                Ev::Key(vk, m) => return self.key(vk, m),
                Ev::Files(tag, v) => self.files(tag, v),
                Ev::Answer(tag, yes) => self.answer(tag, yes),
                Ev::Choice(0, save) => self.leave(save),
                Ev::Choice(tag, Some(yes)) => self.answer(tag, yes),
                Ev::Choice(..) => self.group = None,
                Ev::Active(true) if w == self.main => {
                    if self.set.front_detached { for c in self.charts.values().filter(|c| c.frame != 0 && !c.top && !sys::is_min(c.frame)) { sys::topmost(c.frame, true); sys::topmost(c.frame, false); } }
                    if let Some(c) = self.active().and_then(|k| self.charts.get(&k)) { if !c.detached { sys::focus(c.win); } }
                }
                Ev::Active(false) if w == self.main => self.drop_keys(),
                Ev::Char('j' | 'k' | 'J' | 'K') if self.watching() => {}
                Ev::Char(ch) if self.stage.edges && ch.is_ascii_alphanumeric() => { self.close_edges(); self.open_line(&ch.to_string()); }
                Ev::Char(ch) if self.lead() => if self.set.type_symbol && ch.is_ascii_alphabetic() { self.open_line(&ch.to_ascii_uppercase().to_string()); },
                e if w == self.mdi => if self.lead() { self.gap_event(&e); },
                e => if w == self.main && self.mem.feed(&e) { sys::redraw(w); },
            }
            return true;
        }
        self.dlg_event(w, e)
    }
}

pub mod secret {
    pub fn seal(s: &str) -> String {
        if s.is_empty() { String::new() } else { af_ui::sys::protect(s.as_bytes(), true).map(|b| b.iter().map(|x| format!("{x:02x}")).collect()).unwrap_or_default() }
    }
    pub fn open(s: &str) -> String {
        let b: Vec<u8> = (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()).collect();
        if b.is_empty() { String::new() } else { af_ui::sys::protect(&b, false).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default() }
    }
    #[cfg(test)]
    #[test]
    fn sealed_text_opens_again_and_is_not_readable() {
        let s = seal("p\u{e4}ss w0rd");
        assert!(!s.is_empty() && !s.contains("w0rd"));
        assert_eq!((open(&s).as_str(), open(""), open("zz")), ("p\u{e4}ss w0rd", String::new(), String::new()));
    }
}
