use crate::chart::{Chart, Def, GROUPS, VISIBLE};
use crate::data::{now, Job, MIN};
use crate::grid::{self, formats, hms, it, parse_hms, parse_ymd, rows, sounds, ymd, Grid, Item, K};
use crate::model::*;
use crate::panel::TradeUi;
use crate::sheet::Sheet;
use crate::{cmd, formula, futures, tools, App};
use af_chart::bars::{Period, TYPES};
use af_core::store::DAY;
use af_core::{Bar, Found, Nanos};
use af_sdk_sys::DRAW_STYLES;
use af_ui::sys::{self, Kind, Show};
use af_ui::{col, rect, Align, Canvas, Ev, Font, Hwnd, Mem, Rect, Row, Ui};
use serde_json::{json, Value};
use std::rc::Rc;

#[derive(Default)]
pub struct Act { pub sel: Option<usize>, pub page: usize, pub sym: String, pub from: String, pub to: String, pub read: Option<(usize, Vec<crate::audit::Entry>)> }

#[derive(Default)]
pub struct OrdView { pub sort: Option<(usize, bool)>, pub sym: String, pub state: usize }

pub enum Dlg {
    Line(Box<crate::lead::LineUi>),
    Pad(crate::atlas::Pad),
    Grid(Box<Grid>),
    Find(Find),
    Message(String, String),
    /// A new version: offered, or downloaded to the given file.
    Update(Box<crate::update::Offer>, Option<std::path::PathBuf>),
    Prompt(Prompt),
    Log(String),
    Values(u32),
    Tool(u32, bool),
    Quote(u32),
    Tns(u32, f64),
    Depth(u32),
    Summary,
    Status,
    Files,
    ToBook(u32, Option<usize>),
    Editor(Editor),
    Adjust(Adjust),
    List(ListUi),
    AddAlert(SymAlert),
    Alerts(Option<usize>, usize),
    Replay(ReplayUi),
    Period(u32, usize, String, [usize; 3]),
    Goto(u32, f64, f64, grid::Buf),
    Cols(u32, Vec<(u8, bool, f64)>),
    GotoChart(f64),
    Scale(u32),
    Studies(StudiesUi),
    Study(Box<StudyUi>),
    Drawings(DrawingsUi),
    Drawing(Box<DrawUi>),
    Trade(TradeUi),
    Orders(usize, Option<String>, f64, f64, OrdView),
    Positions(Option<String>),
    Balance,
    Activity(Act),
    Bars(BarsUi),
    Keys(KeysUi),
    Windows(Option<usize>),
    Sheet(Box<Sheet>),
    Look(crate::look::LookUi),
    Code(Box<crate::code::CodeUi>),
    Term(Box<crate::term::TermUi>),
    Test(Box<crate::backtest::TestUi>),
}


pub fn field(u: &mut Ui, r: &mut Rect, label: &str, w: i32) -> Rect {
    let mut q = r.top(u.px(27));
    r.top(u.px(7));
    let l = q.left(u.px(w));
    u.dim(l, label);
    q
}
pub fn foot(u: &mut Ui, mut r: Rect, names: &[&str]) -> Option<usize> {
    let g = u.px(8);
    let w = ((r.w - g * (names.len() as i32 - 1)) / names.len() as i32).min(u.px(170));
    let mut hit = None;
    for (k, n) in names.iter().enumerate() {
        let q = r.left(w);
        r.left(g);
        if if k == 0 { u.button_main(q, n) } else { u.button(q, n) } { hit = Some(k); }
    }
    hit
}
pub fn strip(u: &mut Ui, mut r: Rect, names: &[(&str, bool)]) -> Option<usize> {
    let mut hit = None;
    for (k, (n, on)) in names.iter().enumerate() {
        let f = u.font();
        let w = u.c.text_w(n, f) + u.px(20);
        if u.button_on(r.left(w), n, *on) { hit = Some(k); }
        r.left(u.px(6));
    }
    hit
}
fn inside(u: &Ui) -> Rect {
    u.c.bounds().inset(u.px(12))
}
fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}
fn to<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_default()
}

impl Dlg {
    pub fn find(text: String) -> Dlg {
        Dlg::Find(Find { text, ..Default::default() })
    }
    pub fn open_as(how: usize, text: String, have: Vec<String>) -> Dlg {
        let rows = have.into_iter().map(|s| Found { exchange: s.rsplit_once('-').map_or("", |x| x.1).into(), symbol: s, description: FILE.into(), tick_size: 0.0, point_value: 0.0, unit: 1.0 }).collect();
        Dlg::Find(Find { text, how, rows, ..Default::default() })
    }
    pub fn study(chart: u32, c: &Chart, n: usize) -> Dlg {
        let s = &c.studies[n];
        let v = to(&s.set);
        Dlg::Study(Box::new(StudyUi { chart, id: s.set.id, def: s.def.clone(), base: v.clone(), v, tab: 0, general: false, sg: Some(0), buf: None }))
    }
    pub fn drawing(chart: u32, c: &Chart, id: u32) -> Dlg {
        let d = c.drawings.iter().find(|d| d.id == id).cloned().unwrap_or_default();
        Dlg::Drawing(Box::new(DrawUi { chart, id, v: DrawUi::read(c, &d), d, buf: None, fresh: false }))
    }
    pub fn text(chart: u32, c: &Chart, id: u32) -> Dlg {
        let mut d = Dlg::drawing(chart, c, id);
        if let Dlg::Drawing(x) = &mut d { x.fresh = true; }
        d
    }
    pub fn chart(&self) -> Option<u32> {
        match self {
            Dlg::Grid(g) => g.chart(),
            Dlg::Scale(k) | Dlg::Values(k) | Dlg::Tool(k, _) | Dlg::Quote(k) | Dlg::Tns(k, _) | Dlg::Depth(k) | Dlg::Period(k, ..) | Dlg::Goto(k, ..) | Dlg::Cols(k, _) | Dlg::ToBook(k, _) => Some(*k),
            Dlg::Adjust(a) => Some(a.chart),
            Dlg::Replay(r) => Some(r.chart),
            Dlg::Studies(s) => Some(s.chart),
            Dlg::Study(s) => Some(s.chart),
            Dlg::Drawings(d) => Some(d.chart),
            Dlg::Drawing(d) => Some(d.chart),
            Dlg::Trade(t) => Some(t.chart),
            Dlg::List(l) => l.chart,
            _ => None,
        }
    }
    pub fn live(&self, live: bool, trade: bool) -> bool {
        match self {
            Dlg::Values(_) | Dlg::Quote(_) | Dlg::Tns(..) | Dlg::Depth(_) | Dlg::Summary | Dlg::Status | Dlg::Files => live,
            Dlg::Trade(_) | Dlg::Orders(..) | Dlg::Positions(_) | Dlg::Balance => live || trade,
            Dlg::Activity(_) => trade,
            Dlg::Replay(_) => true,
            Dlg::Find(f) => f.asked || f.wait.is_some(),
            Dlg::Code(c) => c.busy(),
            _ => false,
        }
    }
    fn title(&self, a: &App) -> String {
        let c = |k: &u32| a.charts.get(k).map_or(String::new(), |c| c.title());
        match self {
            Dlg::Grid(g) => g.title(a),
            Dlg::Find(f) => if f.join { "Multibook Customizer" } else if f.insert != 0 { "Find Symbol and Insert" } else { ["Find Symbol", "New/Open Historical Chart", "Open Trading DOM", "Open Market Heatmap", "New/Open Intraday Chart"][f.how.min(4)] }.into(),
            Dlg::Line(_) | Dlg::Pad(_) => String::new(),
            Dlg::Message(t, _) => t.clone(),
            Dlg::Update(_, p) => if p.is_some() { "Update Ready" } else { "Update Available" }.into(),
            Dlg::Prompt(p) => p.title.into(),
            Dlg::Log(_) => "Message Log".into(),
            Dlg::Values(k) => format!("{} - Chart Values", c(k)),
            Dlg::Tool(k, _) => format!("{} - Chart Values For Tools", c(k)),
            Dlg::Quote(k) => format!("{} - Current Quote", c(k)),
            Dlg::Tns(k, _) => format!("Time and Sales - {}", c(k)),
            Dlg::Depth(k) => format!("Market Depth - {}", c(k)),
            Dlg::Summary => "Indicator Summary".into(),
            Dlg::Status => "Server Status Monitoring".into(),
            Dlg::Files => "Download Files".into(),
            Dlg::ToBook(..) => "Duplicate Chart To Chartbook".into(),
            Dlg::Editor(e) => format!("Edit Intraday Data - {}", e.sym),
            Dlg::Adjust(_) => "Adjust Data".into(),
            Dlg::List(l) => if l.chart.is_some() { "Associated Watch List" } else if l.keep { "Intraday File Update List" } else { "Bulk Historical Data Download" }.into(),
            Dlg::AddAlert(_) => "Add Symbol Alert".into(),
            Dlg::Alerts(..) => "Alert Manager".into(),
            Dlg::Replay(r) => format!("Replay Chart - {}", c(&r.chart)),
            Dlg::Period(..) => "Bar Period".into(),
            Dlg::Goto(..) => "Go to Date-Time".into(),
            Dlg::Cols(..) => "Customize Chart/Trade DOM Columns".into(),
            Dlg::GotoChart(_) => "Goto Chart Number".into(),
            Dlg::Scale(k) => format!("Scale - {}", c(k)),
            Dlg::Studies(s) => format!("Chart Indicators - {}", c(&s.chart)),
            Dlg::Study(s) => format!("Indicator Settings: {} (ID:{})", s.def.name, s.id),
            Dlg::Drawings(d) => format!("Manage Drawings: {}", c(&d.chart)),
            Dlg::Drawing(d) => format!("{} Properties", d.d.tool),
            Dlg::Trade(t) => format!("Trade Window - {}", c(&t.chart)),
            Dlg::Orders(..) => "Trade Orders".into(),
            Dlg::Positions(_) => "Trade Positions".into(),
            Dlg::Balance => "Trade Account Monitor".into(),
            Dlg::Activity(_) => "Trade Activity Log".into(),
            Dlg::Bars(b) => match b.n { 8 => "Customize Chart Shortcut Menu".into(), 9 => "Customize Chart Trade Menu".into(), 10 => "Customize Chart Drawing Menu".into(), n => format!("Customize Control Bar {}", n + 1) },
            Dlg::Keys(_) => "Customize Keyboard Shortcuts and Menu Items".into(),
            Dlg::Windows(_) => "Windows and Chartbooks".into(),
            Dlg::Sheet(s) => s.title(),
            Dlg::Look(_) => "Templates".into(),
            Dlg::Code(c) => c.title(),
            Dlg::Term(_) => "Arcticfox Terminal".into(),
            Dlg::Test(t) => t.title(),
        }
    }
    pub fn size(&self) -> (i32, i32) {
        match self {
            Dlg::Grid(g) => g.size(),
            Dlg::Find(f) => (1000, if f.join { 680 } else { 560 }),
            Dlg::Message(_, t) => (560, (if t.contains(NOTICES) { 182 } else { 150 } + 19 * t.lines().map(|l| 1 + l.chars().count() as i32 / 78).sum::<i32>()).clamp(180, 620)),
            Dlg::Update(o, p) => (560, if p.is_some() { 300 } else { (170 + 19 * o.notes.lines().map(|l| 1 + l.chars().count() as i32 / 78).sum::<i32>()).clamp(240, 620) }),
            Dlg::Prompt(_) | Dlg::GotoChart(_) => (420, 130),
            Dlg::Line(_) | Dlg::Pad(_) => (900, 660),
            Dlg::Scale(_) => (460, 400),
            Dlg::Goto(..) => (360, 170),
            Dlg::Cols(..) => (440, 440),
            Dlg::Log(_) => (860, 380),
            Dlg::Values(_) => (430, 640),
            Dlg::Tool(_, short) => (360, if *short { 190 } else { 400 }),
            Dlg::Quote(_) => (360, 470),
            Dlg::Tns(..) => (520, 520),
            Dlg::Depth(_) => (520, 560),
            Dlg::Summary => (820, 440),
            Dlg::Status => (640, 420),
            Dlg::Files => (520, 300),
            Dlg::ToBook(..) => (380, 300),
            Dlg::Editor(_) => (960, 600),
            Dlg::Adjust(_) => (470, 420),
            Dlg::List(_) => (420, 460),
            Dlg::AddAlert(_) => (430, 470),
            Dlg::Alerts(..) => (820, 420),
            Dlg::Replay(_) => (480, 330),
            Dlg::Period(..) => (500, 370),
            Dlg::Studies(_) => (1160, 620),
            Dlg::Study(_) => (1100, 660),
            Dlg::Drawings(_) => (1060, 470),
            Dlg::Drawing(_) => (520, 640),
            Dlg::Trade(_) => (400, 840),
            Dlg::Orders(..) => (900, 380),
            Dlg::Positions(_) => (760, 320),
            Dlg::Balance => (420, 300),
            Dlg::Activity(_) => (1080, 420),
            Dlg::Bars(_) => (860, 560),
            Dlg::Keys(_) => (760, 560),
            Dlg::Windows(_) => (620, 480),
            Dlg::Sheet(_) => (1040, 600),
            Dlg::Look(_) => (980, 660),
            Dlg::Code(_) => (1260, 780),
            Dlg::Term(_) => (1480, 860),
            Dlg::Test(_) => (980, 720),
        }
    }
    fn same(&self, o: &Dlg) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(o) && self.chart() == o.chart() && match (self, o) { (Dlg::Grid(a), Dlg::Grid(b)) => a.title_key() == b.title_key(), (Dlg::Study(a), Dlg::Study(b)) => a.id == b.id, (Dlg::Sheet(_), _) => false, _ => true }
    }
    pub fn unsaved(&self) -> Option<&str> {
        match self { Dlg::Sheet(s) if s.changed() => Some(&s.name), Dlg::Code(c) if c.changed() => Some(c.file()), _ => None }
    }
    fn esc(&self) -> bool {
        !matches!(self, Dlg::Sheet(_) | Dlg::Code(_) | Dlg::Term(_)) && !matches!(self, Dlg::Trade(t) if t.side)
    }
}

impl App {
    pub fn credited(&mut self, d: &Dlg) -> bool {
        match d {
            Dlg::Trade(t) if t.side => false,
            Dlg::Values(k) | Dlg::Tool(k, _) | Dlg::Quote(k) | Dlg::Tns(k, _) | Dlg::Depth(k) => self.charts.get(k).is_some_and(|c| c.credit),
            Dlg::Trade(TradeUi { chart, .. }) | Dlg::Replay(ReplayUi { chart, .. }) => self.charts.get(chart).is_some_and(|c| c.credit),
            Dlg::Editor(e) => { let dir = std::path::PathBuf::from(&self.set.data_dir); self.data.rithmic(&dir, &e.sym) }
            Dlg::Find(_) | Dlg::Summary | Dlg::Status | Dlg::Files | Dlg::Alerts(..) | Dlg::Orders(..) | Dlg::Positions(_) | Dlg::Balance | Dlg::Activity(_) | Dlg::Sheet(_) | Dlg::Test(_) | Dlg::Term(_) => self.credit.0,
            _ => false,
        }
    }
    pub fn open_dlg(&mut self, d: Dlg) {
        if let Some(w) = self.dlgs.iter().find(|x| x.1 .0.same(&d)).map(|x| *x.0) {
            if !matches!(d, Dlg::Studies(_) | Dlg::Study(_) | Dlg::Trade(_) | Dlg::Replay(_) | Dlg::Code(_)) { sys::set_title(w, &d.title(self)); self.dlgs.get_mut(&w).unwrap().0 = d; }
            sys::redraw(w);
            return sys::front(w);
        }
        if self.stands_inside(&d) { return self.dock_dlg(d); }
        let home = self.home();
        let win = sys::create(Kind::Dialog, &d.title(self), rect(0, 0, 100, 100), home);
        let n = self.dlgs.len() as i32 % 8;
        let mut r = self.spot(&d, win, n);
        if self.credited(&d) { r.h += (CREDIT as f32 * sys::scale(home)) as i32; }
        sys::set_rect(win, r);
        sys::set_rect(win, r);
        af_ui::glass::stale();
        self.dlgs.insert(win, (d, Mem::default()));
        sys::show(win, Show::Normal);
        sys::redraw(win);
        sys::front(win);
    }
    pub fn spot(&self, d: &Dlg, win: Hwnd, n: i32) -> Rect {
        let home = self.home();
        let (a, s) = (sys::work_area(home), sys::scale(home));
        let (w, h) = d.size();
        let (w, h) = sys::outer(win, (w as f32 * s) as i32, (h as f32 * s) as i32);
        place((w, h), a, s, n, matches!(d, Dlg::Values(_) | Dlg::Tool(..) | Dlg::Quote(_) | Dlg::Tns(..) | Dlg::Depth(_) | Dlg::Trade(_)))
    }
    pub fn close_dlgs(&mut self, f: impl Fn(&Dlg) -> bool) {
        for w in self.dlgs.iter().filter(|d| f(&d.1 .0)).map(|d| *d.0).collect::<Vec<_>>() { sys::destroy(w); }
    }
    pub fn paint_dlg(&mut self, w: Hwnd, c: &mut Canvas) {
        let Some((mut d, mut m)) = self.dlgs.remove(&w) else { return };
        let mut u = Ui::new(c, &mut m, w);
        let all = u.c.bounds();
        if self.hazy(false) {
            let root = self.home();
            let (a, b) = (sys::to_screen(w, 0, 0), sys::to_screen(root, 0, 0));
            af_ui::glass::view(u.c, all, root, (a.0 - b.0, a.1 - b.1), u.t.panel);
        } else { u.fill(all, u.t.panel); }
        let line = if self.credited(&d) { u.px(CREDIT) } else { 0 };
        u.c.h = (all.h - line).max(1);
        u.c.set_clip(u.c.bounds());
        let keep = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run_dlg(&mut d, &mut u) && !(d.esc() && u.key(0x1b)))).unwrap_or(false);
        u.c.h = all.h;
        u.c.set_clip(all);
        if line > 0 { credit(&mut u, rect(0, all.h - line, all.w, line)); }
        u.finish();
        self.dlgs.insert(w, (d, m));
        if !keep { sys::later(move || sys::destroy(w)); }
    }
    pub fn save_dlg(&mut self, w: Hwnd) -> bool {
        let Some((mut d, m)) = self.dlgs.remove(&w) else { return true };
        let r = match &mut d { Dlg::Code(c) => c.save(self), Dlg::Sheet(s) => s.save(None), Dlg::Study(s) => { s.apply(self); Ok(()) } _ => Ok(()) };
        self.dlgs.insert(w, (d, m));
        r.map_err(|e| self.say(e)).is_ok()
    }
    pub fn dlg_event(&mut self, w: Hwnd, e: Ev) -> bool {
        if let (Ev::Down(..), Some((Dlg::Trade(t), _))) = (&e, self.dlgs.get(&w)) {
            let k = t.chart;
            if t.side && self.active() != Some(k) { self.activate(k); sys::focus(w); }
        }
        match e {
            Ev::Gone => { self.dlgs.remove(&w); self.undock(w); }
            Ev::Moved => if self.hazy(false) { sys::redraw(w); },
            Ev::Close => {
                if let Some(n) = self.dlgs.get(&w).and_then(|d| d.0.unsaved()) { sys::ask(w, 6, "Arcticfox Trading", &format!("Save changes to {n}?")); return true; }
                sys::destroy(w);
            }
            Ev::Answer(6, yes) => if !yes || self.save_dlg(w) { sys::destroy(w) },
            Ev::Answer(tag, yes) => self.answer(tag, yes),
            Ev::Files(tag, v) => {
                match (self.dlgs.get_mut(&w).map(|d| &mut d.0), v.first()) {
                    (Some(Dlg::Grid(g)), Some(p)) => g.file(tag as usize, p),
                    (Some(Dlg::Sheet(_)), Some(p)) if tag == 9 => self.save_sheet(w, p.clone()),
                    _ => self.files(tag, v),
                }
                sys::redraw(w);
            }
            Ev::Active(on) => { if on { if let Some((Dlg::Sheet(_), _)) = self.dlgs.get(&w) { self.sheet_on = w; } } }
            Ev::Key(vk, m) => {
                let sheet = matches!(self.dlgs.get(&w), Some((Dlg::Sheet(_) | Dlg::Code(_), _)));
                let typing = self.dlgs.get(&w).is_some_and(|d| d.1.focus != 0);
                if !sheet && ((0x70..=0x87).contains(&vk) || m.ctrl && !typing) && vk != 0x11 && self.key(vk, m) { return true; }
                if m.alt && !m.ctrl { return false; }
                if let Some(d) = self.dlgs.get_mut(&w) { if d.1.feed(&e) { sys::redraw(w); } }
            }
            e => if let Some(d) = self.dlgs.get_mut(&w) { if d.1.feed(&e) { sys::redraw(w); } },
        }
        true
    }
    fn run_dlg(&mut self, d: &mut Dlg, u: &mut Ui) -> bool {
        if d.chart().is_some_and(|k| !self.charts.contains_key(&k)) { return false; }
        self.account(if matches!(d, Dlg::Sheet(_)) { None } else { d.chart().or(self.active()) });
        match d {
            Dlg::Grid(g) => g.run(u, self),
            Dlg::Find(f) => f.run(u, self),
            Dlg::Line(l) => l.run(u, self),
            Dlg::Pad(p) => p.run(u, self),
            Dlg::Message(_, t) => message(u, t),
            Dlg::Update(o, p) => update(u, self, o, p.as_deref()),
            Dlg::Prompt(p) => p.run(u, self),
            Dlg::Editor(e) => e.run(u, self),
            Dlg::Adjust(a) => a.run(u, self),
            Dlg::List(l) => l.run(u, self),
            Dlg::AddAlert(a) => add_alert(u, self, a),
            Dlg::Replay(r) => r.run(u, self),
            Dlg::Period(k, t, s, o) => period(u, self, *k, t, s, o),
            Dlg::Goto(k, d, t, b) => goto(u, self, *k, d, t, b),
            Dlg::GotoChart(n) => goto_chart(u, self, n),
            Dlg::Cols(k, v) => columns(u, self, *k, v),
            Dlg::ToBook(k, sel) => to_book(u, self, *k, sel),
            Dlg::Scale(k) => scale(u, self, *k),
            Dlg::Studies(s) => s.run(u, self),
            Dlg::Study(s) => s.run(u, self),
            Dlg::Drawings(d) => d.run(u, self),
            Dlg::Drawing(d) => d.run(u, self),
            Dlg::Bars(b) => b.run(u, self),
            Dlg::Keys(k) => k.run(u, self),
            Dlg::Windows(s) => windows(u, self, s),
            Dlg::Sheet(s) => s.run(u, self),
            Dlg::Look(l) => l.run(u, self),
            Dlg::Code(c) => c.run(u, self),
            Dlg::Term(t) => t.run(u, self),
            Dlg::Test(t) => t.run(u, self),
            Dlg::Tool(k, short) => {
                let v = tool_values(&self.charts[k], &self.set, &self.tool, *short);
                let r = u.c.bounds();
                if v.is_empty() { u.dim(r.inset(u.px(12)), "Select a drawing, or draw one."); return true; }
                let id = u.id("tool");
                u.table_font = Some(self.set.gfx.fonts.tool.on(u.font(), u.s));
                u.table(id, r, &[col("Name", 140, Align::Left), col("Value", 200, Align::Left)], v.len(), &mut None, &mut |i| Row { cells: vec![v[i].0.into(), v[i].1.clone()], ..Default::default() });
                true
            }
            d => self.panel(d, u),
        }
    }
}

fn place((w, h): (i32, i32), a: Rect, s: f32, n: i32, side: bool) -> Rect {
    let (w, h, n) = (w.min(a.w), h.min(a.h), n * (26.0 * s) as i32);
    let (x, y) = if side { (a.r() - w - n - (70.0 * s) as i32, a.y + (110.0 * s) as i32 + n) } else { (a.x + (a.w - w) / 2 + n, a.y + (a.h - h) / 2 + n) };
    rect(x.clamp(a.x, a.r() - w), y.clamp(a.y, a.b() - h), w, h)
}
#[cfg(test)]
#[test]
fn a_window_fits_on_a_low_screen() {
    for (w, h, s) in [(1366, 728, 1.0f32), (1920, 1020, 1.5), (1280, 660, 1.5)] {
        let a = rect(100, 40, w, h);
        for n in 0..8 {
            for side in [true, false] {
                let r = place(((400.0 * s) as i32 + 16, (840.0 * s) as i32 + 39), a, s, n, side);
                assert_eq!((r.and(a), r.w, r.h), (r, (400.0 * s) as i32 + 16, h));
            }
        }
    }
}

fn tool_values(c: &Chart, set: &Settings, tool: &str, short: bool) -> Vec<(&'static str, String)> {
    let made = !c.view.pts.is_empty();
    let sel = c.drawings.iter().find(|d| c.view.sel == Some(d.id));
    let mut p = if made { c.view.pts.clone() } else { sel.map_or(vec![], |d| d.pts.clone()) };
    if made { p.extend(tools::point(c, c.view.at, set.snap_new)); }
    let name = if made { tool } else { sel.map_or("", |d| d.tool.as_str()) };
    let (Some(a), Some(b)) = (p.first(), p.last()) else { return vec![] };
    if name == "Stationary Text" || c.s.is_empty() { return vec![("Tool", name.into())]; }
    let zone = c.set.zone(set.zone);
    let time = |t: Nanos| crate::draw::date_time(t.div_euclid(1_000_000_000) + af_chart::time::offset(zone, t));
    let (i, j) = (c.index_of(a.0).round(), c.index_of(b.0).round());
    let (d, secs) = (b.1 - a.1, (b.0 - a.0).abs() / 1_000_000_000);
    let bars = &c.s.bars[(i.min(j).max(0.0) as usize).min(c.s.len())..(i.max(j).max(-1.0) as usize + 1).min(c.s.len())];
    let mut v = vec![("Tool", name.to_string())];
    if !short { v.extend([("Begin Date-Time", time(a.0)), ("Begin Value", show(a.1, c.set.format))]); }
    if p.len() < 2 { return v; }
    if !short { v.extend([("End Date-Time", time(b.0)), ("End Value", show(b.1, c.set.format))]); }
    v.extend([("Value Change", format!("{}  ({:.0} ticks)", show(d, c.set.format), d / c.set.tick)), ("Percent Change", format!("{:.2}%", d / a.1 * 100.0)), ("Bars", format!("{:.0}", (j - i).abs())), ("Time", format!("{}d {:02}:{:02}:{:02}", secs / 86_400, secs / 3600 % 24, secs / 60 % 60, secs % 60))]);
    if !short { v.extend([("Currency Value", format!("{:.2}", d / c.set.tick * c.set.tick_value)), ("Volume", vol(bars.iter().map(|b| b.vol).sum::<u64>() as f64))]); }
    v
}

pub const NOTICES: &str = "The R | API+\u{2122} software is Copyright \u{a9} 2026 by Rithmic, LLC. All rights reserved.
The R | Protocol API\u{2122} software is Copyright \u{a9} 2026 by Rithmic, LLC. All rights reserved.
Trading Platform by Rithmic\u{2122} is a trademark of Rithmic, LLC. All rights reserved.
The OMNE\u{2122} software is Copyright \u{a9} 2026 by Omnesys, LLC and Omnesys Technologies, Inc. All rights reserved.
Powered by OMNE\u{2122} is a trademark of Omnesys, LLC and Omnesys Technologies, Inc. All rights reserved.";
pub fn logos(u: &mut Ui, x: i32, y: i32, h: i32) -> i32 {
    macro_rules! art { ($f:literal) => { include_bytes!(concat!("../assets/", $f)).as_slice() } }
    let [a, b] = if u.t.light() { [art!("rithmic-dark.png"), art!("omne-dark.png")] } else { [art!("rithmic-light.png"), art!("omne-light.png")] };
    let (w, v, gap) = (h * 834 / 88, h * 225 / 26, u.px(16));
    u.c.image(a, rect(x - v - gap - w, y, w, h));
    u.c.image(b, rect(x - v, y, v, h));
    w + gap + v
}
pub const CREDIT: i32 = 26;
pub fn credit(u: &mut Ui, st: Rect) {
    u.fill(st, u.t.panel);
    u.c.hline(st.x, st.r(), st.y, u.t.line);
    let h = u.px(16).min((st.w - u.px(36)) / 19).max(1);
    let (x, y) = (st.r() - u.px(10), st.y + (st.h - h) / 2);
    logos(u, x, y, h);
}
fn message(u: &mut Ui, t: &str) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    r.bottom(u.px(10));
    if t.contains(NOTICES) { let (q, y, h) = (r.bottom(u.px(32)), u.px(6), u.px(18)); logos(u, q.r(), q.y + y, h); }
    let f = u.font();
    let c = u.t.text;
    let id = u.id("text");
    let h = u.c.wrapped(rect(r.x, -100_000, r.w - u.px(14), 0), t, f, c);
    let y = u.scroll(id, r, h);
    let old = u.c.clip(r);
    u.c.wrapped(rect(r.x, r.y - y, r.w - u.px(14), h), t, f, c);
    u.c.set_clip(old);
    match foot(u, b, &["OK", "Copy"]) { Some(1) => sys::clip_text(u.w, t), Some(_) => return false, None => {} }
    !u.key(13)
}

fn update(u: &mut Ui, a: &mut App, o: &crate::update::Offer, ready: Option<&std::path::Path>) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    r.bottom(u.px(10));
    let text = match ready {
        None => format!("Version {} is ready to download. You have {}.\n\nWhat changes:\n{}", o.version, env!("CARGO_PKG_VERSION"), o.notes),
        Some(_) => {
            let open: Vec<&str> = (0..a.books.len()).filter(|k| a.changed(*k)).map(|k| a.books[k].name.as_str()).chain(a.dlgs.values().filter_map(|d| d.0.unsaved())).collect();
            let unsaved = if open.is_empty() { "Nothing is unsaved.".to_string() } else { format!("Not saved yet:\n{}", open.join("\n")) };
            format!("Version {} is downloaded. Save your chartbooks now.\n\n{unsaved}\n\nSave and Restart saves them, installs the update and opens Arcticfox again.", o.version)
        }
    };
    let (f, c) = (u.font(), u.t.text);
    let id = u.id("text");
    let h = u.c.wrapped(rect(r.x, -100_000, r.w - u.px(14), 0), &text, f, c);
    let y = u.scroll(id, r, h);
    let old = u.c.clip(r);
    u.c.wrapped(rect(r.x, r.y - y, r.w - u.px(14), h), &text, f, c);
    u.c.set_clip(old);
    let hit = foot(u, b, if ready.is_some() { &["Save and Restart", "Later"] } else { &["Update Now", "Ask me later"] });
    if hit == Some(0) {
        match ready { Some(p) => a.update_restart(p.into()), None => a.update_get(o.clone()) }
    }
    hit.is_none()
}

pub struct Prompt {
    pub title: &'static str,
    pub label: &'static str,
    pub text: String,
    pub id: u32,
    pub fresh: bool,
}
impl Prompt {
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        let q = field(u, &mut r, self.label, 130);
        let id = u.id("text");
        if !std::mem::replace(&mut self.fresh, true) { if self.id & crate::cmd::SYMBOL_ENTRY != 0 && self.id & crate::cmd::CHART_NAME == 0 { u.focus_end(id) } else { u.focus(id) } }
        u.edit(id, q, &mut self.text);
        let hit = foot(u, b, &["OK", "Cancel"]);
        if hit == Some(0) || u.key(13) { a.prompt_done(self.id, self.text.trim()); return false; }
        hit.is_none()
    }
}


#[derive(Default)]
pub struct Find {
    pub text: String,
    pub insert: u32,
    pub how: usize,
    pub prod: Option<usize>,
    pub group: String,
    pub pairs: Option<Vec<Found>>,
    pub sel: Option<usize>,
    pub rows: Vec<Found>,
    pub asked: bool,
    pub fresh: bool,
    pub filter: String,
    pub wait: Option<(String, String)>,
    pub join: bool,
    pub picks: Vec<Found>,
    pub pick: Option<usize>,
    pub why: String,
}
#[derive(Clone, Copy)]
enum Entry { Own(usize), Free(&'static str, &'static str), Set(usize), Pair(usize) }
fn groups(futures: impl Iterator<Item = String>, free: bool) -> Vec<String> {
    let mut v: Vec<String> = futures.filter(|e| !e.is_empty()).collect();
    let rank = |e: &str| ["CME", "CBOT", "NYMEX", "COMEX"].iter().position(|x| *x == e).unwrap_or(9);
    v.sort_by(|a, b| (rank(a), a).cmp(&(rank(b), b)));
    v.dedup();
    let kinds = if v.is_empty() { &[][..] } else { &futures::MARKETS[..] };
    let mut v: Vec<String> = std::iter::once("All".into()).chain(kinds.iter().map(|m| format!("{MARKET}{}", m.0))).chain(v.into_iter().map(|e| format!("{FUTURES}{e}"))).collect();
    if free { v.push(POPULAR.into()); v.extend(af_free::exchanges().map(|e| format!("{FREE_EX}{}", e.1))); }
    v
}
const FUTURES: &str = "Futures - ";
const MARKET: &str = "Market - ";
const FREE_EX: &str = "Free - ";
const POPULAR: &str = "Free - Most Used";
fn own_contracts(a: &App, p: &af_rithmic::Product) -> Vec<Found> {
    let set = |s: &str| a.set.symbol(s).map(|x| (x.tick, x.tick_value));
    let tick = p.contracts.iter().take(1).find_map(|c| a.data.tick_of(&format!("{}-{}", c.1, p.exchange)));
    let over = p.contracts.first().and_then(|c| futures::expired(&format!("{}-{}", c.1, p.exchange), now().div_euclid(DAY))).filter(|s| !p.contracts.iter().any(|c| s.split('-').next() == Some(&c.1)));
    let (t, v) = over.as_ref().and_then(|s| set(s)).unwrap_or((tick.unwrap_or(0.0), 0.0));
    let over = over.map(|symbol| Found { symbol, exchange: p.exchange.clone(), description: format!("{}{OVER}", p.name), tick_size: t, point_value: v / t.max(1e-12), unit: 1.0 });
    most_traded(p.contracts.iter().map(|(exp, c)| {
        let symbol = format!("{c}-{}", p.exchange);
        let (t, v) = set(&symbol).unwrap_or((tick.unwrap_or(0.0), 0.0));
        let when = exp.get(4..6).and_then(|m| m.parse::<usize>().ok()).filter(|m| (1..=12).contains(m)).map_or(String::new(), |m| format!(" {}{}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m - 1], &exp[2..4]));
        Found { symbol, exchange: p.exchange.clone(), description: format!("{}{when}", p.name), tick_size: t, point_value: v / t.max(1e-12), unit: 1.0 }
    }).chain(over).collect())
}
impl Find {
    fn search(&mut self, a: &mut App) {
        let t = self.text.trim().to_uppercase();
        self.sel = None;
        self.prod = None;
        self.rows = a.set.symbols.iter().find(|s| futures::product(&s.pattern) == t).map_or(vec![], contracts);
        if a.data.conn.is_some() && !t.is_empty() { a.data.search(&t); self.asked = true; }
    }
    fn open(&mut self, a: &mut App, how: usize) -> bool {
        let s = self.text.trim().to_uppercase();
        if s.is_empty() { a.say("Enter or choose a symbol first"); return true; }
        let s = a.symbol_meant(s);
        let s = self.rows.iter().find(|r| r.symbol.eq_ignore_ascii_case(&s)).map(|r| r.symbol.clone()).or_else(|| a.data.resolve(&s)).unwrap_or(s);
        let home = crate::multi::home(&s);
        if af_free::is_free(&home) && a.data.info(&s).is_none() {
            if !a.data.has_free() { a.say("Connect to the data feed (F11) first: the free exchanges are used as soon as a service is connected"); return true; }
            a.data.search(home.rsplit_once('-').map_or("", |x| x.0));
            self.asked = true;
            a.say(format!("Reading the symbols of the exchange: choose {s} again when it is listed"));
            return true;
        }
        let f = self.rows.iter().find(|r| r.symbol == s);
        let (d, t) = f.map_or((String::new(), 0.0), |f| (f.description.replace(MOST, "").replace(OVER, "").replace(FILE, ""), f.tick_size));
        if self.insert == 1 { a.insert_symbol(&s); return false; }
        if self.insert > 1 { a.set_symbol(self.insert, &s, &d, t); return false; }
        self.launch(a, &s, &d, t, how)
    }
    fn take(&mut self, a: &mut App, k: Option<usize>) {
        let Some(f) = k.and_then(|k| self.rows.get(k)) else { return a.say("Choose a symbol in the list first") };
        match crate::multi::fits(&self.picks, f) {
            Ok(()) => { let mut f = f.clone(); f.description = f.description.replace(MOST, "").replace(FILE, ""); self.picks.push(f); self.why.clear(); }
            Err(e) => self.why = e,
        }
    }
    fn picked(&mut self, u: &mut Ui, a: &mut App, mut r: Rect) {
        let q = r.top(u.px(24));
        let (f, c) = (u.font(), u.t.warn);
        if self.why.is_empty() { u.dim(q, "Joined order books. The first one gives the price, the ticks and the history. Double-click a symbol above to add it."); } else { u.c.text_in(q, &self.why, f, c, Align::Left); }
        let mut b = r.right(u.px(120));
        r.right(u.px(10));
        let cols = [col("Symbol", 190, Align::Left), col("Description", 250, Align::Left), col("Tick Size", 70, Align::Right)];
        let id = u.id("picks");
        let v = &self.picks;
        u.table(id, r, &cols, v.len(), &mut self.pick, &mut |i| Row { cells: vec![v[i].symbol.clone(), v[i].description.clone(), af_ui::ui::num_text(v[i].tick_size)], ..Default::default() });
        for (k, name) in ["Add Selected", "Remove", "Make First"].iter().enumerate() {
            let z = b.top(u.px(28));
            b.top(u.px(5));
            if !u.button(z, name) { continue; }
            match (k, self.pick.filter(|p| *p < self.picks.len())) {
                (0, _) => self.take(a, self.sel),
                (1, Some(p)) => { self.picks.remove(p); self.pick = None; }
                (2, Some(p)) => { self.picks[..=p].rotate_right(1); self.pick = Some(0); }
                _ => a.say("Choose one of the joined symbols first"),
            }
            u.again();
        }
    }
    fn launch(&self, a: &mut App, s: &str, d: &str, t: f64, how: usize) -> bool {
        let k = a.open_chart(s, d, t, (how != 1) as usize);
        if let (2, Some(c)) = (how, a.charts.get_mut(&k)) { (c.set.trade_dom, c.set.trade_mode, c.set.dom_width) = (true, true, 160.0); (c.look.range, c.look.top, c.look.bottom) = (2, 0.0, 0.0); }
        if how == 3 {
            if let Some(c) = a.charts.get_mut(&k) { (c.set.days, c.set.use_days) = (1.0, true); }
            a.show_flow(k, true);
        }
        false
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let mut q = r.top(u.px(29));
        r.top(u.px(10));
        u.dim(q.left(u.px(66)), "Symbol");
        let go = q.right(u.px(110));
        q.right(u.px(8));
        let id = u.id("symbol");
        if !std::mem::replace(&mut self.fresh, true) { u.focus(id); }
        if u.edit(id, q, &mut self.text) { self.filter = self.text.trim().to_uppercase(); }
        let enter = u.key(13) && u.m.focus == id;
        let end = self.text.trim().to_uppercase().rsplit_once('-').map_or(String::new(), |x| x.1.to_string());
        let full = a.data.resolve(&self.text.trim().to_uppercase()).is_some_and(|s| crate::calc::is(&s)) || !end.is_empty() && (af_free::exchanges().any(|e| e.0 == end) || a.set.symbols.iter().any(|s| s.pattern.ends_with(&format!("-{end}"))) || a.data.products().1.iter().any(|p| p.exchange == end));
        if u.button(go, "Search") || enter && !full { self.search(a); u.again(); }
        if self.asked { let (v, done) = a.data.found(); if !v.is_empty() { self.rows = most_traded(v); } self.asked = !done; }
        if self.join { let q = r.bottom(u.px(140)); r.bottom(u.px(8)); self.picked(u, a, q); }
        let gr = r.left(u.px(190));
        r.left(u.px(8));
        let l = r.left(u.px(290));
        r.left(u.px(8));
        let mut info = r.bottom(u.px(24));
        info.left(u.px(4));
        let names = [col("Symbol", 115, Align::Left), col("Name", 155, Align::Left)];
        let syms = &a.set.symbols;
        const FREE: [(&str, &str); 14] = [("BTC", "Bitcoin"), ("ETH", "Ethereum"), ("SOL", "Solana"), ("XRP", "XRP"), ("BNB", "BNB"), ("DOGE", "Dogecoin"), ("XAU", "Gold"), ("XAG", "Silver"), ("EUR/USD", "Euro"), ("GBP/USD", "British Pound"), ("USD/JPY", "Japanese Yen"), ("SP500", "S&P 500 index"), ("TSLA", "Tesla"), ("NVDA", "Nvidia")];
        let free: &[(&str, &str)] = if a.data.has_free() { &FREE } else { &[] };
        let only = a.set.svc.service == 4;
        let (_, own) = a.data.products();
        let mut list: Vec<Entry> = vec![];
        let root = |k: usize| futures::product(&syms[k].pattern);
        let typed = self.filter.clone();
        let fits = |code: &str, name: &str| typed.is_empty() || code.starts_with(&typed) || typed.len() > 1 && name.to_uppercase().contains(&typed) || typed.contains(['-', '.', ':', '/']);
        if let Some(p) = self.wait.as_ref().and_then(|(c, e)| own.iter().find(|p| p.code == *c && p.exchange == *e)) { self.rows = own_contracts(a, p); self.wait = None; }
        let ex = |k: usize| syms[k].pattern.rsplit_once('-').map_or("", |x| x.1).trim_start_matches(crate::calc::EX);
        let all = groups((0..if only { 0 } else { syms.len() }).map(|k| ex(k).to_string()).chain(own.iter().filter(|_| !only).map(|p| p.exchange.clone())), a.data.has_free());
        let mut at = all.iter().position(|g| *g == self.group).or(Some(0));
        let idg = u.id("groups");
        let h = u.table(idg, gr, &[col("Group", 180, Align::Left)], all.len(), &mut at, &mut |i| Row { cells: vec![all[i].clone()], ..Default::default() });
        if let Some(k) = h.click.filter(|k| all[*k] != self.group) {
            (self.group, self.prod, self.pairs) = (all[k].clone(), None, None);
            (self.text, self.filter) = Default::default();
            u.again();
        }
        let group = all[at.unwrap_or(0)].clone();
        let whole = group == "All";
        let there = |e: &str| whole || group.strip_prefix(FUTURES) == Some(e);
        let kind = futures::MARKETS.iter().find(|m| group.strip_prefix(MARKET) == Some(m.0)).map(|m| m.1);
        let shop = af_free::exchanges().find(|e| group == format!("{FREE_EX}{}", e.1)).map(|e| e.0);
        if let (Some(id), None) = (shop, &self.pairs) {
            self.pairs = a.data.free_list(id);
            if self.pairs.is_none() && h.click.is_some() { a.data.search("BTC"); self.asked = true; }
        }
        let has = |k: usize| own.iter().find(|p| p.code == root(k) && p.exchange == ex(k));
        if !only {
            let known = futures::alias(&self.filter);
            let mut v: Vec<usize> = (0..syms.len()).filter(|k| (there(ex(*k)) || kind.is_some_and(|m| m.iter().any(|p| p.0 == root(*k)))) && (fits(root(*k), &syms[*k].desc) || known == Some(root(*k)))).collect();
            if let Some(m) = kind { v.sort_by_key(|k| m.iter().position(|p| p.0 == root(*k))); }
            list.extend(v.into_iter().map(Entry::Set));
            let mut v: Vec<usize> = (0..own.len()).filter(|k| there(&own[*k].exchange) && fits(&own[*k].code, &own[*k].name) && !(0..syms.len()).any(|i| root(i) == own[*k].code && ex(i) == own[*k].exchange)).collect();
            v.sort_by_cached_key(|k| (own[*k].code.len(), own[*k].code.clone()));
            list.extend(v.into_iter().map(Entry::Own));
        }
        let listed = a.data.listed();
        if whole || group == POPULAR { list.extend(free.iter().filter(|f| only || fits(f.0, f.1)).map(|f| Entry::Free(f.0, f.1))); }
        let pairs: &[Found] = self.pairs.as_deref().filter(|_| shop.is_some()).unwrap_or(&[]);
        list.extend((0..pairs.len()).filter(|k| fits(&pairs[*k].symbol, &pairs[*k].description)).map(Entry::Pair));
        let idp = u.id("products");
        let h = u.table(idp, l, &names, list.len(), &mut self.prod, &mut |i| Row { cells: match list[i] { Entry::Pair(k) => vec![pairs[k].symbol.rsplit_once('-').map_or(pairs[k].symbol.clone(), |x| x.0.into()), pairs[k].description.clone()], Entry::Own(k) => vec![own[k].code.clone(), format!("{}  {}", own[k].name, own[k].exchange)], Entry::Set(k) => vec![root(k).into(), if listed && has(k).is_none() { format!("{} (not with this login)", syms[k].desc) } else { syms[k].desc.clone() }], Entry::Free(c, n) => vec![c.into(), format!("{n} (free exchanges)")] }, ..Default::default() });
        if let Some(i) = h.click {
            (self.sel, self.asked) = (None, false);
            match list[i] { Entry::Pair(k) => { let f = pairs[k].clone(); self.text = f.symbol.clone(); (self.rows, self.sel) = (vec![f], Some(0)); }, Entry::Own(k) => self.rows = own_contracts(a, &own[k]), Entry::Set(k) => {
                self.rows = has(k).map_or_else(|| contracts(&syms[k]), |p| own_contracts(a, p));
                if has(k).is_none() && a.data.conn.is_some() && !ex(k).is_empty() { a.data.ask_products(Some((root(k), ex(k)))); self.wait = Some((root(k).into(), ex(k).into())); }
            } Entry::Free(c, _) => { self.text = c.into(); self.rows.clear(); a.data.search(c); self.asked = true; } }
            u.again();
        }
        let of = |r: &Found| (futures::parse(&r.symbol).map_or(String::new(), |c| c.root.to_string()), r.exchange.clone());
        for k in 0..self.rows.len() {
            if self.rows[k].tick_size > 0.0 || self.rows[..k].iter().any(|r| of(r) == of(&self.rows[k])) { continue; }
            let (Some(t), w) = (a.data.tick_of(&self.rows[k].symbol), of(&self.rows[k])) else { continue };
            for r in self.rows[k..].iter_mut().filter(|r| r.tick_size <= 0.0) { if of(r) == w { r.tick_size = t; } }
        }
        let cols = [col("Symbol", 140, Align::Left), col("Description", 120, Align::Left), col("Exchange", 110, Align::Left), col("Tick Size", 70, Align::Right)];
        let ids = u.id("found");
        let n = self.rows.len();
        let v = &self.rows;
        let h = u.table(ids, r, &cols, n, &mut self.sel, &mut |i| Row { cells: vec![v[i].symbol.clone(), v[i].description.clone(), v[i].exchange.clone(), if v[i].tick_size > 0.0 { af_ui::ui::num_text(v[i].tick_size) } else { String::new() }], ..Default::default() });
        if let Some(k) = h.click.or(h.dbl) { self.text = v[k].symbol.clone(); u.again(); }
        let t = if self.asked { format!("Searching... {n} symbols") } else if a.data.conn.is_none() { "Connect to the data feed (F11) to search every symbol of the service.".into() } else { format!("{n} symbols") };
        let rithmic = matches!(a.data.conn, Some(crate::data::Conn::Rithmic(_)));
        if rithmic && u.button(info.right(u.px(190)), "List All Futures Of This Login") { a.data.ask_products(None); a.say("Asking the service for all futures of this login: the list grows for some minutes, the Message Log tells when it is complete"); }
        if !self.join && self.insert == 0 && u.button(info.right(u.px(160)), "Join Order Books...") { self.join = true; sys::set_title(u.w, "Multibook Customizer"); u.again(); }
        u.dim(info, &t);
        if self.join {
            if h.dbl.is_some() { self.take(a, h.dbl); u.again(); }
            let Some(k) = foot(u, b, &["Open Market Heatmap", "Open Intraday Chart", "Cancel"]) else { return true };
            if k == 2 { return false; }
            if self.picks.len() < 2 { a.say("Pick two symbols or more to join them"); return true; }
            let s = self.picks.iter().map(|p| p.symbol.as_str()).collect::<Vec<_>>().join("+");
            return self.launch(a, &s, &self.picks[0].description, self.picks[0].tick_size, [3, 0][k]);
        }
        let mut hit = if self.insert == 1 { foot(u, b, &["Insert", "Cancel"]).map(|k| k * 4) } else if self.insert > 1 { foot(u, b, &["Change Symbol", "Cancel"]).map(|k| k * 4) } else { 
            const ALL: [&str; 5] = ["Open Intraday Chart", "Open Historical Chart", "Open Trading DOM", "Open Market Heatmap", "Cancel"];
            let h = self.how % 4;
            let at: Vec<usize> = std::iter::once(h).chain((0..5).filter(|k| *k != h)).collect();
            foot(u, b, &at.iter().map(|k| ALL[*k]).collect::<Vec<_>>()).map(|k| at[k])
        };
        if h.dbl.is_some() || enter && full { hit = Some(self.how % 4); }
        match hit { Some(4) => false, Some(k) => self.open(a, k), None => true }
    }
}
#[test]
fn groups_begin_with_the_exchanges_most_traded() {
    let v = groups(["EUREX", "COMEX", "CME", "", "CME"].into_iter().map(String::from), true);
    let n = futures::MARKETS.len();
    assert_eq!((v[0].as_str(), v[1].as_str()), ("All", "Market - Stock Indexes"));
    assert_eq!(v[n + 1..n + 5], ["Futures - CME", "Futures - COMEX", "Futures - EUREX", "Free - Most Used"]);
    assert_eq!(v.len(), n + 5 + af_free::exchanges().count());
    assert_eq!(groups(std::iter::empty(), false), ["All"]);
}
const FILE: &str = "data file";
const MOST: &str = " (most traded)";
const OVER: &str = " (expired)";
fn most_traded(mut v: Vec<Found>) -> Vec<Found> {
    let today = now().div_euclid(DAY);
    for f in &mut v { if futures::parse(&f.symbol).is_some_and(|c| futures::rollover_day(&f.symbol, today).is_some() && futures::active(c.root, c.ex, today) == f.symbol) { f.description += MOST; } }
    v.sort_by_key(|f| !f.description.ends_with(MOST));
    v
}
fn contracts(s: &SymSet) -> Vec<Found> {
    let ex = if crate::calc::is(&s.pattern) { "Calculated" } else { s.pattern.split('-').nth(1).unwrap_or("") };
    futures::contracts(&s.pattern, now().div_euclid(DAY)).into_iter().enumerate().map(|(k, c)| Found { description: if k == 0 { format!("{}{MOST}", s.desc) } else if futures::ended(&c, now().div_euclid(DAY)).is_some() { format!("{}{OVER}", s.desc) } else { s.desc.clone() }, exchange: ex.into(), tick_size: s.tick, point_value: s.tick_value / s.tick.max(1e-12), unit: 1.0, symbol: c }).collect()
}

impl App {
    fn symbol_meant(&self, s: String) -> String {
        let s = futures::alias(&s).filter(|_| self.set.svc.service == 1).map_or(s, String::from);
        self.set.symbols.iter().find(|p| futures::product(&p.pattern) == s).filter(|p| p.pattern.contains(['?', '#']) || crate::calc::is(&p.pattern)).map_or(s, |p| contracts(p).remove(0).symbol)
    }
    pub fn symbol_named(&self, s: &str) -> String {
        let s = self.symbol_meant(s.trim().to_uppercase());
        self.data.resolve(&s).unwrap_or(s)
    }
}
#[derive(Default)]
pub struct ListUi {
    pub chart: Option<u32>,
    pub keep: bool,
    pub items: Vec<String>,
    pub days: f64,
    pub sel: Option<usize>,
    pub text: String,
}
impl ListUi {
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        if self.chart.is_none() && !self.keep { let mut q = r.bottom(u.px(34)); let q = field(u, &mut q, "Days of intraday data", 170); let id = u.id("days"); u.num(id, q, &mut self.days, 1.0, 1.0, 3650.0); }
        let side = r.right(u.px(120));
        r.right(u.px(10));
        let mut q = r.top(u.px(28));
        r.top(u.px(6));
        let add = q.right(u.px(60));
        q.right(u.px(6));
        let id = u.id("new");
        u.edit(id, q, &mut self.text);
        if u.button(add, "Add") || u.key(13) && u.m.focus == id {
            for s in self.text.split([' ', ',', ';', '\n', '\t']).map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty()) { if !self.items.contains(&s) { self.items.push(s); } }
            self.text.clear();
            u.again();
        }
        let id = u.id("list");
        u.list(id, r, &self.items, &mut self.sel);
        let (n, sel) = (self.items.len(), self.sel.filter(|s| *s < self.items.len()));
        let mut s = side;
        for (k, name) in ["Remove", "Remove All", "Move Up", "Move Down", "Sort", "Paste List", "Copy List", "Find Symbol"].iter().enumerate() {
            let q = s.top(u.px(28));
            s.top(u.px(6));
            if !u.button(q, name) { continue; }
            match (k, sel) {
                (0, Some(i)) => { self.items.remove(i); }
                (1, _) => self.items.clear(),
                (2, Some(i)) if i > 0 => { self.items.swap(i, i - 1); self.sel = Some(i - 1); }
                (3, Some(i)) if i + 1 < n => { self.items.swap(i, i + 1); self.sel = Some(i + 1); }
                (4, _) => self.items.sort(),
                (5, _) => self.text = sys::clip_get(u.w).replace('\n', " "),
                (6, _) => sys::clip_text(u.w, &self.items.join("\n")),
                (7, _) => a.open_dlg(Dlg::find(String::new())),
                _ => {}
            }
            u.again();
        }
        match foot(u, b, &[if self.chart.is_some() || self.keep { "OK" } else { "Download" }, "Cancel"]) {
            Some(0) => { match self.chart { _ if self.keep => { a.set.update_list = self.items.clone(); a.save_settings(); a.release(); } Some(k) => if let Some(c) = a.charts.get_mut(&k) { c.set.watch = self.items.clone(); }, None => a.bulk(&self.items, self.days) } false }
            Some(_) => false,
            None => true,
        }
    }
}

pub struct Editor {
    pub sym: String,
    pub tick: f64,
    pub from: Nanos,
    pub rows: Vec<Bar>,
    pub sel: Option<usize>,
    pub wait: bool,
    pub text: String,
    pub file: Option<(Nanos, Nanos)>,
    pub buf: grid::Buf,
}
pub const EDITOR_MAX: usize = 20_000;
impl Editor {
    fn load(&mut self, a: &mut App) {
        self.wait = true;
        self.sel = None;
        self.file = None;
        a.data.sync(&self.sym);
        a.data.job(Job::Rows { sym: self.sym.clone(), tick: self.tick, from: self.from, max: EDITOR_MAX });
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        if !self.wait && self.file.is_none() { self.file = self.rows.first().map(|b| (b.ts, self.rows[self.rows.len() - 1].ts)); }
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let mut q = r.top(u.px(29));
        r.top(u.px(8));
        u.dim(q.left(u.px(150)), "Records from (UTC)");
        let (mut d, mut t) = (self.from.div_euclid(DAY) as f64, (self.from.rem_euclid(DAY) / 1_000_000_000) as f64);
        let (rd, rt) = (q.left(u.px(120)), { q.left(u.px(6)); q.left(u.px(100)) });
        let ed = date_edit(u, "date", rd, &mut d, &mut self.buf) | time_edit(u, "time", rt, &mut t, &mut self.buf);
        if ed { self.from = d as i64 * DAY + t as i64 * 1_000_000_000; }
        q.left(u.px(8));
        if u.button(q.left(u.px(90)), "Load") { self.load(a); }
        q.left(u.px(12));
        u.dim(q, &if self.wait { "Loading...".into() } else { format!("{} records{}", self.rows.len(), if self.rows.len() >= EDITOR_MAX { " (the first ones; load from a later time for more)" } else { "" }) });
        let mut e = r.bottom(u.px(29));
        r.bottom(u.px(8));
        let put = e.right(u.px(90));
        e.right(u.px(8));
        let id = u.id("record");
        u.edit(id, e, &mut self.text);
        let ok = crate::data::parse_text(&self.text, self.tick, 1.0);
        if u.button_on(put, "Replace", self.sel.is_some() && ok.len() == 1) { let i = self.sel.unwrap(); self.rows[i] = ok[0].clone(); self.rows.sort_by_key(|b| b.ts); u.again(); }
        let cols: Vec<_> = ["Date", "Time", "Open", "High", "Low", "Last", "Volume", "Trades", "BidVolume", "AskVolume"].iter().enumerate().map(|(k, n)| col(n, [90, 125, 95, 95, 95, 95, 70, 60, 75, 75][k], if k < 2 { Align::Left } else { Align::Right })).collect();
        let id = u.id("records");
        let (v, tick) = (&self.rows, self.tick);
        let h = u.table(id, r, &cols, v.len(), &mut self.sel, &mut |i| Row { cells: crate::data::text_row(&v[i], tick, 1.0).split(", ").map(String::from).collect(), ..Default::default() });
        if h.click.is_some() || u.key(0x26) || u.key(0x28) { if let Some(i) = self.sel { self.text = crate::data::text_row(&self.rows[i], self.tick, 1.0); u.again(); } }
        match foot(u, b, &["Save", "Delete Record", "Delete To End", "Download Again", "Cancel"]) {
            Some(0) => {
                if let Some((x, y)) = self.file {
                    a.data.job(Job::Edit { sym: self.sym.clone(), tick: self.tick, from: x, to: y + 1, bars: std::mem::take(&mut self.rows) });
                    a.say(format!("{} | Saved the edited intraday data", self.sym));
                }
                return false;
            }
            Some(1) => if let Some(i) = self.sel.filter(|i| *i < self.rows.len()) { self.rows.remove(i); self.sel = (i < self.rows.len()).then_some(i); self.text = self.sel.map_or(String::new(), |i| crate::data::text_row(&self.rows[i], self.tick, 1.0)); u.again(); },
            Some(2) => if let Some(i) = self.sel { self.rows.truncate(i); self.sel = None; u.again(); },
            Some(3) => { let t = self.from; a.data.job(Job::Unedit { sym: self.sym.clone(), from: t }); a.data.ask(&self.sym, self.tick, af_core::Hist::M1, t, i64::MAX, true); a.data.ask(&self.sym, self.tick, af_core::Hist::Ticks, t.max(now() - 14 * DAY), i64::MAX, false); a.say(if a.data.conn.is_some() { "Downloading the data again" } else { "Connect to the data feed first (F11)" }); }
            Some(_) => return false,
            None => {}
        }
        true
    }
}
fn time_edit(u: &mut Ui, name: &str, r: Rect, v: &mut f64, buf: &mut grid::Buf) -> bool {
    typed(u, name, r, hms(*v), buf, &mut |s| parse_hms(s).map(|x| *v = x).is_some())
}
fn date_edit(u: &mut Ui, name: &str, r: Rect, v: &mut f64, buf: &mut grid::Buf) -> bool {
    typed(u, name, r, ymd(*v), buf, &mut |s| parse_ymd(s).map(|x| *v = x).is_some())
}
fn typed(u: &mut Ui, name: &str, r: Rect, text: String, buf: &mut grid::Buf, set: &mut dyn FnMut(&str) -> bool) -> bool {
    let id = u.id(name);
    let mut s = match buf { Some((k, s)) if *k == id && u.m.focus == id => s.clone(), _ => text };
    if !u.edit(id, r, &mut s) { return false; }
    let ok = set(&s);
    *buf = Some((id, s));
    ok
}

#[derive(Default)]
pub struct Adjust {
    pub chart: u32,
    pub mul: f64,
    pub vol: f64,
    pub add: f64,
    pub split: (f64, f64),
    pub shift: f64,
    pub kind: usize,
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub days: bool,
    pub fresh: bool,
    pub buf: grid::Buf,
}
impl Adjust {
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let s = &a.charts[&self.chart];
        if !std::mem::replace(&mut self.fresh, true) {
            let (x, y) = s.cover.unwrap_or((now() - DAY, now()));
            self.days = s.set.kind == 0;
            (self.from, self.to, self.split) = ((x.div_euclid(DAY) as f64, 0.0), (y.div_euclid(DAY) as f64, 86_399.0), (1.0, 1.0));
        }
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        let q = field(u, &mut r, "Symbol", 190);
        u.label(q, &s.set.symbol.clone());
        let q = field(u, &mut r, "Adjustment Type", 190);
        let id = u.id("kind");
        u.combo(id, q, &mut self.kind, &strings(&["Adjust for Split", "Adjust Price and Volume", "Add/Subtract Amount", "Time Adjustment"]));
        let num = |u: &mut Ui, r: &mut Rect, l: &str, v: &mut f64, step: f64| { let q = field(u, r, l, 190); let id = u.id(l); u.num(id, q, v, step, -1e9, 1e9); };
        match self.kind {
            0 => { num(u, &mut r, "New shares", &mut self.split.0, 1.0); num(u, &mut r, "For old shares", &mut self.split.1, 1.0); }
            1 => { num(u, &mut r, "Price Multiplier", &mut self.mul, 0.1); num(u, &mut r, "Volume Multiplier", &mut self.vol, 0.1); }
            2 => num(u, &mut r, "Amount to Add/Subtract", &mut self.add, s.set.tick),
            _ => num(u, &mut r, "Seconds to add (may be negative)", &mut self.shift, 3600.0),
        }
        for (l, v) in [("First Date and Time (UTC)", &mut self.from), ("Last Date and Time (UTC)", &mut self.to)] {
            let mut q = field(u, &mut r, l, 190);
            let d = q.left(u.px(120));
            q.left(u.px(6));
            date_edit(u, &format!("{l}d"), d, &mut v.0, &mut self.buf);
            time_edit(u, &format!("{l}t"), q, &mut v.1, &mut self.buf);
        }
        let f = u.small();
        let c = u.t.dim;
        u.c.wrapped(r, if self.days { "The daily data file of the symbol is changed. Copy it first if you may want the old data back." } else { "The intraday data file of the symbol is changed. Export it first if you may want the old data back (Edit > Export Intraday Data to Text File)." }, f, c);
        match foot(u, b, &["OK", "Cancel"]) {
            Some(0) => {
                let (mul, add, vol, shift) = match self.kind { 0 => { let k = self.split.0 / self.split.1; (1.0 / k, 0.0, k, 0.0) } 1 => (self.mul, 0.0, self.vol, 0.0), 2 => (1.0, self.add, 1.0, 0.0), _ => (1.0, 0.0, 1.0, self.shift) };
                if !(mul > 0.0 && mul.is_finite() && vol >= 0.0) { a.say("The multipliers must be above 0"); return true; }
                let ns = |v: (f64, f64)| (v.0 * 86_400.0 + v.1) as i64 * 1_000_000_000;
                let (sym, tick) = (s.set.symbol.clone(), s.set.tick);
                a.data.sync(&sym);
                a.data.job(Job::Adjust { sym, tick, from: ns(self.from), to: ns(self.to) + 1_000_000_000, mul, add, vol, shift: shift as i64 * 1_000_000_000, days: self.days });
                false
            }
            Some(_) => false,
            None => true,
        }
    }
}

fn add_alert(u: &mut Ui, a: &mut App, s: &mut SymAlert) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    let q = field(u, &mut r, "Symbol", 130);
    let id = u.id("symbol");
    u.edit(id, q, &mut s.symbol);
    for (l, v, c) in [("Field", &mut s.field, strings(&FIELDS)), ("Comparison", &mut s.cmp, strings(&CMPS))] { let q = field(u, &mut r, l, 130); let id = u.id(l); u.combo(id, q, v, &c); }
    let q = field(u, &mut r, "Value", 130);
    let id = u.id("value");
    u.num(id, q, &mut s.value, s.tick.max(1e-6), -1e12, 1e12);
    let q = field(u, &mut r, "Monitoring Option", 130);
    let id = u.id("again");
    let mut k = s.again as usize;
    if u.combo(id, q, &mut k, &strings(&["One Time", "Continuous"])) { s.again = k == 1; }
    let q = field(u, &mut r, "Alert Sound", 130);
    let id = u.id("sound");
    u.combo(id, q, &mut s.sound, &sounds());
    let q = field(u, &mut r, "Comment", 130);
    let id = u.id("comment");
    u.edit(id, q, &mut s.comment);
    for (l, v) in [("Show Alert Log When Triggered", &mut s.show_log), ("Show Alert Popup When Triggered", &mut s.popup)] { let q = r.top(u.px(28)); u.check(q, l, v); }
    match foot(u, b, &["Add", "Alert Manager", "Cancel"]) {
        Some(0) => {
            let mut n = s.clone();
            n.symbol = n.symbol.trim().to_uppercase();
            if n.symbol.is_empty() { return true; }
            if let Some(x) = a.set.symbol(&n.symbol) { n.tick = x.tick; }
            a.say(format!("Added a symbol alert: {} {} {} {}", n.symbol, FIELDS[n.field], CMPS[n.cmp], n.value));
            a.set.alerts.push(n);
            a.save_settings();
            false
        }
        Some(1) => { a.open_dlg(Dlg::Alerts(None, 1)); true }
        Some(_) => false,
        None => true,
    }
}


#[derive(Default)]
pub struct ReplayUi {
    pub chart: u32,
    pub who: usize,
    pub use_date: bool,
    pub date: f64,
    pub time: f64,
    pub speed: f64,
    pub unit: f64,
    pub how: usize,
    pub trades: f64,
    pub mode: usize,
    pub skip: bool,
    pub empty: bool,
    pub fresh: bool,
    pub buf: grid::Buf,
}
impl ReplayUi {
    fn charts(&self, a: &App) -> Vec<u32> {
        let l = a.charts[&self.chart].set.link;
        match self.who { 1 => a.books.iter().find(|b| b.charts.contains(&self.chart)).map_or(vec![], |b| b.charts.clone()), 2 if l > 0 => a.charts.values().filter(|c| c.set.link == l).map(|c| c.key).collect(), _ => vec![self.chart] }
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        if !std::mem::replace(&mut self.fresh, true) { (self.speed, self.unit, self.skip, self.date, self.trades) = (1.0, 300.0, true, now().div_euclid(DAY) as f64, 100.0); }
        let (clock, run, on, done) = a.charts[&self.chart].replay.as_ref().map_or((0, false, false, false), |r| (r.clock, r.run, true, r.at >= r.recs.len()));
        let mut r = inside(u);
        let b = r.bottom(u.px(34));
        let q = field(u, &mut r, "Charts to Replay", 130);
        let id = u.id("who");
        u.combo(id, q, &mut self.who, &strings(&["Single Chart", "All Charts in Chartbook", "Charts with Same Link Number"]));
        let mut q = field(u, &mut r, "", 130);
        let c = q.left(u.px(150));
        u.check(c, "Use Start Date-Time", &mut self.use_date);
        let d = q.left(u.px(100));
        q.left(u.px(6));
        date_edit(u, "date", d, &mut self.date, &mut self.buf);
        time_edit(u, "time", q, &mut self.time, &mut self.buf);
        let mut q = field(u, &mut r, "Speed", 130);
        let id = u.id("speed");
        let mut new = u.num(id, q.left(u.px(90)), &mut self.speed, 1.0, 0.1, 30_720.0);
        for s in [1.0, 10.0, 60.0, 480.0, 3840.0] { q.left(u.px(5)); if u.toggle(q.left(u.px(44)), &format!("{s}"), self.speed == s) { self.speed = s; new = true; } }
        let mut q = field(u, &mut r, "", 130);
        let id = u.id("mode");
        new |= u.combo(id, q.left(u.px(260)), &mut self.mode, &strings(&["Standard (Skip Gaps Over A Minute)", "Accurate (Real Time Gaps)", "Without Empty Times"]));
        (self.skip, self.empty) = (self.mode != 1, self.mode == 2);
        if new { for k in self.charts(a) { if let Some(p) = a.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { (p.speed, p.skip, p.empty) = (self.speed, self.skip, self.empty); } } }
        let mut q = field(u, &mut r, "Jump", 130);
        let id = u.id("how");
        u.combo(id, q.left(u.px(120)), &mut self.how, &strings(&["By Time", "To Next Bar", "To Next Time Increment", "By Trades"]));
        q.left(u.px(6));
        let t = q.left(u.px(80));
        if self.how == 0 || self.how == 2 { time_edit(u, "unit", t, &mut self.unit, &mut self.buf); }
        if self.how == 3 { let id = u.id("trades"); u.num(id, t, &mut self.trades, 10.0, 1.0, 1_000_000.0); }
        for (n, k) in [("<<", -1), (">>", 1)] {
            q.left(u.px(6));
            if u.button_on(q.left(u.px(44)), n, on) {
                for c in self.charts(a) {
                    if self.how == 3 { a.jump_trades(c, k * self.trades as i64); continue; }
                    if self.how == 2 { let clock = a.charts[&c].replay.as_ref().map(|r| r.clock); if let Some(t) = clock { a.jump(c, crate::chart::boundary(t, (self.unit as i64).max(1) * 1_000_000_000, k) - t); } continue; }
                    let step = if self.how == 0 { self.unit as i64 * 1_000_000_000 } else { match a.charts[&c].s.period { Period::Secs(s) => s * 1_000_000_000, _ => MIN } };
                    if a.charts[&c].replay.is_some() { a.jump(c, k * step); }
                }
            }
        }
        let zone = a.charts[&self.chart].set.zone(a.set.zone);
        let t = if on { let l = clock.div_euclid(1_000_000_000) + af_chart::time::offset(zone, clock); format!("{}{}", crate::draw::date_time(l), if done { "   end of the data" } else { "" }) } else { "Press Play. Without a start time the replay begins at the last bar shown.".into() };
        u.dim(r, &t);
        match foot(u, b, &[if run { "Pause" } else { "Play" }, "Stop", "Close"]) {
            Some(0) => for k in self.charts(a) {
                if a.charts[&k].replay.is_some() { if let Some(p) = a.charts.get_mut(&k).unwrap().replay.as_mut() { (p.run, p.wall) = (!run, now()); } continue; }
                if self.use_date {
                    let l = self.date as i64 * 86_400 + self.time as i64;
                    let z = a.charts[&k].set.zone(a.set.zone);
                    let g = l * 1_000_000_000;
                    a.start_replay(k, g - af_chart::time::offset(z, g) * 1_000_000_000, self.speed, self.skip);
                } else { a.replay(k, false); }
                if let Some(p) = a.charts.get_mut(&k).unwrap().replay.as_mut() { (p.speed, p.skip, p.empty) = (self.speed, self.skip, self.empty); }
            },
            Some(1) => for k in self.charts(a) { a.stop_replay(k); },
            Some(_) => return false,
            None => {}
        }
        true
    }
}

fn period(u: &mut Ui, a: &mut App, k: u32, ty: &mut usize, set: &mut String, o: &mut [usize; 3]) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    let q = field(u, &mut r, "Bar Period Type", 130);
    let id = u.id("type");
    if u.combo(id, q, ty, &strings(&TYPES)) {
        *set = af_chart::bars::STARTS[*ty].into();
        o[2] = af_chart::bars::fit_draw(*ty, o[2]);
    }
    let q = field(u, &mut r, "Setting", 130);
    let id = u.id("set");
    if u.m.focus == 0 { u.focus(id); }
    u.edit(id, q, set);
    let ok = Period::parse(*ty, set);
    let q = field(u, &mut r, "", 130);
    u.dim(q, af_chart::bars::parts(*ty));
    let mut q = field(u, &mut r, "", 130);
    let t = match (&ok, *ty) { (Some(p), _) => p.name(), (None, 0) => "Days-Minutes-Seconds, for example 0-5-0".into(), _ => "This setting is not valid for the bar type".into() };
    let c = if ok.is_some() { u.t.dim } else { u.t.warn };
    let f = u.font();
    u.c.text_in(q.left(u.px(300)), &t, f, c, Align::Left);
    let q = field(u, &mut r, "Presets", 130);
    let id = u.id("presets");
    let mut pick = 0;
    let items: Vec<String> = std::iter::once("Choose a size").chain(af_chart::bars::presets(*ty).iter().copied()).map(String::from).collect();
    if u.combo(id, q, &mut pick, &items) && pick > 0 { *set = items[pick].clone(); }
    if !matches!(*ty, 10..=13 | 17) {
        let q = field(u, &mut r, "Gap Fill", 130);
        let id = u.id("gap");
        u.combo(id, q, &mut o[0], &strings(&af_chart::bars::GAPS));
    }
    if (10..=13).contains(ty) {
        let q = field(u, &mut r, "New Renko Bars", 130);
        let id = u.id("brick");
        u.combo(id, q, &mut o[1], &strings(&af_chart::bars::BRICKS));
    }
    let q = field(u, &mut r, "Graph Draw Type", 130);
    let id = u.id("draw");
    u.combo(id, q, &mut o[2], &strings(&DRAW_TYPES));
    let hit = foot(u, b, &["OK", "Cancel"]);
    if (hit == Some(0) || u.key(13)) && ok.is_some() {
        if let Some(c) = a.charts.get_mut(&k) { (c.set.gap, c.set.brick, c.set.draw) = (o[0], o[1], o[2]); }
        a.set.used_draw(o[2]);
        a.set_period(k, 1, *ty, set, 0);
        return false;
    }
    hit != Some(1)
}
fn goto(u: &mut Ui, a: &mut App, k: u32, d: &mut f64, t: &mut f64, buf: &mut grid::Buf) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    let q = field(u, &mut r, "Date (yyyy-mm-dd)", 140);
    if u.m.focus == 0 { let id = u.id("date"); u.focus(id); }
    date_edit(u, "date", q, d, buf);
    let q = field(u, &mut r, "Time (HH:MM:SS)", 140);
    time_edit(u, "time", q, t, buf);
    let hit = foot(u, b, &["OK", "Cancel"]);
    if hit == Some(0) || u.key(13) {
        let g = (*d as i64 * 86_400 + *t as i64) * 1_000_000_000;
        let z = a.charts[&k].set.zone(a.set.zone);
        a.goto(k, g - af_chart::time::offset(z, g) * 1_000_000_000);
        return false;
    }
    hit.is_none()
}
pub fn dom_rows(cols: &[(u8, f64)]) -> Vec<(u8, bool, f64)> {
    let mut v: Vec<(u8, bool, f64)> = cols.iter().map(|c| (c.0, true, c.1)).collect();
    v.extend((0..DOM_NAMES.len() as u8).filter(|k| !cols.iter().any(|c| c.0 == *k)).map(|k| (k, false, 100.0)));
    v
}
const DOM_NAMES: [&str; 11] = ["Volume Traded at Bid", "Bid Size", "Ask Size", "Volume Traded at Ask", "Orders", "Recent Bid Volume", "Recent Ask Volume", "Bid Pulling/Stacking", "Ask Pulling/Stacking", "Traded Ask Volume Minus Bid Volume", "Recent Ask Volume Minus Bid Volume"];
fn columns(u: &mut Ui, a: &mut App, k: u32, v: &mut Vec<(u8, bool, f64)>) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    r.bottom(u.px(8));
    let mut swap = None;
    for i in 0..v.len() {
        let mut q = r.top(u.px(34));
        let (up, down) = (q.right(u.px(30)), { q.right(u.px(4)); q.right(u.px(30)) });
        q.right(u.px(8));
        let wide = q.right(u.px(90));
        u.check(q.left(u.px(230)), DOM_NAMES[v[i].0 as usize], &mut v[i].1);
        let id = u.id(&format!("w{i}"));
        u.num(id, wide, &mut v[i].2, 10.0, 10.0, 1000.0);
        if u.button(down, "v") && i + 1 < v.len() { swap = Some(i); }
        if u.button(up, "^") && i > 0 { swap = Some(i - 1); }
    }
    if let Some(i) = swap { v.swap(i, i + 1); u.again(); }
    match foot(u, b, &["OK", "Cancel"]) {
        Some(0) => {
            if let Some(c) = a.charts.get_mut(&k) { c.set.dom_cols = v.iter().filter(|x| x.1).map(|x| (x.0, x.2)).collect(); c.set.dom_columns = true; }
            a.redraw(k);
            false
        }
        Some(_) => false,
        None => true,
    }
}

fn to_book(u: &mut Ui, a: &mut App, k: u32, sel: &mut Option<usize>) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    r.bottom(u.px(8));
    let mut names: Vec<String> = a.books.iter().map(|b| b.name.clone()).collect();
    names.push("New Chartbook".into());
    let id = u.id("books");
    let hit = u.list(id, r, &names, sel);
    let pick = foot(u, b, &["OK", "Cancel"]);
    if pick == Some(0) || hit.dbl.is_some() {
        if let Some(i) = *sel { a.duplicate_to(k, (i < a.books.len()).then_some(i)); return false; }
    }
    pick.is_none()
}

fn goto_chart(u: &mut Ui, a: &mut App, n: &mut f64) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    let q = field(u, &mut r, "Chart Number", 130);
    let id = u.id("n");
    if u.m.focus == 0 { u.focus(id); }
    u.num(id, q, n, 1.0, 1.0, 9999.0);
    let hit = foot(u, b, &["OK", "Cancel"]);
    if hit == Some(0) || u.key(13) {
        let k = a.books.get(a.cur).and_then(|b| b.charts.iter().copied().find(|k| a.charts[k].num as f64 == *n));
        match k { Some(k) => { a.charts.get_mut(&k).unwrap().min = false; a.activate(k); } None => a.say(format!("There is no chart #{n} in this chartbook")) }
        return false;
    }
    hit.is_none()
}

fn scale(u: &mut Ui, a: &mut App, k: u32) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    let Some(c) = a.charts.get_mut(&k) else { return false };
    let (old, shown) = ((c.look, c.set.log, c.set.invert), c.lay.geos.first().map(|g| (g.1.hi, g.1.lo)));
    let list = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut l = c.look;
    let pick = |u: &mut Ui, r: &mut Rect, name: &str, k: &mut usize, v: &[&str]| { let q = field(u, r, name, 190); let id = u.id(name); u.combo(id, q, k, &list(v)); };
    pick(u, &mut r, "Scale Range", &mut l.range, &["Automatic", "Independent", "Constant Range", "User Defined"]);
    if let (true, Some((hi, lo))) = (l.range < 2, shown) { (l.top, l.bottom) = (hi, lo); }
    let t = c.set.tick.max(1e-9);
    let mut span = l.top - l.bottom;
    let number = |u: &mut Ui, r: &mut Rect, name: &str, v: &mut f64, lo: f64, hi: f64| { let q = field(u, r, name, 190); let id = u.id(name); u.num(id, q, v, t, lo, hi) };
    let (top, low) = (number(u, &mut r, "Top", &mut l.top, -1e12, 1e12), number(u, &mut r, "Bottom", &mut l.bottom, -1e12, 1e12));
    if (top || low) && l.range < 2 { l.range = 3; }
    if number(u, &mut r, "Constant Range", &mut span, t, 1e12) { let m = (l.top + l.bottom) / 2.0; (l.range, l.top, l.bottom) = (2, m + span / 2.0, m - span / 2.0); }
    pick(u, &mut r, "Constant Range Mode", &mut l.follow, &["Manual Mode", "Keep The Last Bar Within View", "Center On Last Bar At Every Update", "Center On Last Trade Price At Every Update", "Center When Last Bar Is Number Of Ticks Away"]);
    let mut log = c.set.log as usize;
    pick(u, &mut r, "Scale Type", &mut log, &["Linear", "Logarithmic"]);
    let q = field(u, &mut r, "", 190);
    let mut inv = c.set.invert;
    u.check(q, "Invert Prices", &mut inv);
    if l.top > l.bottom || l.range < 2 { c.look = l; }
    (c.set.log, c.set.invert) = (log == 1, inv);
    if (c.look, c.set.log, c.set.invert) != old && (l.range >= 2 || old.0.range != l.range || (c.set.log, c.set.invert) != (old.1, old.2)) { a.redraw(k); a.link_view(k); u.again(); }
    match foot(u, b, &["Reset Scale", "Close"]) { Some(0) => { if let Some(c) = a.charts.get_mut(&k) { c.look.range = 0; } a.redraw(k); u.again(); true } Some(_) => false, None => true }
}

fn windows(u: &mut Ui, a: &mut App, sel: &mut Option<usize>) -> bool {
    let mut r = inside(u);
    let b = r.bottom(u.px(32));
    r.bottom(u.px(10));
    let mv = r.bottom(u.px(29));
    r.bottom(u.px(8));
    let q = field(u, &mut r, "Chartbook", 90);
    let names: Vec<String> = a.books.iter().map(|b| b.name.clone()).collect();
    let id = u.id("book");
    let mut k = a.cur;
    if u.combo(id, q, &mut k, &names) { a.show_book(k); *sel = None; }
    let keys = a.books.get(a.cur).map_or(vec![], |b| b.charts.clone());
    let cols = [col("Window", 330, Align::Left), col("Description", 170, Align::Left), col("State", 80, Align::Left)];
    let id = u.id("windows");
    let h = u.table(id, r, &cols, keys.len(), sel, &mut |i| { let c = &a.charts[&keys[i]]; Row { cells: vec![c.title(), c.set.desc.clone(), if c.detached { "Detached" } else if c.min { "Minimized" } else if c.max { "Maximized" } else { "" }.into()], ..Default::default() } });
    let k = sel.and_then(|s| keys.get(s)).copied();
    let on = k.is_some();
    let go = |a: &mut App, k: u32| { a.charts.get_mut(&k).unwrap().min = false; a.activate(k); };
    if let Some(n) = strip(u, mv, &[("Attach/Detach", on), ("Move Up", on), ("Move Down", on), ("Close Window", on), ("Rename Chartbook", !a.books.is_empty())]) {
        let (c, i) = (a.cur, sel.unwrap_or(0));
        match (n, k) {
            (0, Some(k)) => a.detach(k),
            (1, Some(_)) if i > 0 => { a.books[c].charts.swap(i, i - 1); *sel = Some(i - 1); }
            (2, Some(_)) if i + 1 < keys.len() => { a.books[c].charts.swap(i, i + 1); *sel = Some(i + 1); }
            (3, Some(k)) => a.close_chart(k),
            (4, _) => { let text = a.books[c].name.clone(); a.open_dlg(Dlg::Prompt(Prompt { title: "Rename Chartbook", label: "Name", text, id: 0, fresh: false })); }
            _ => {}
        }
        a.layout();
        u.again();
    }
    match foot(u, b, &["Go To", "Close"]) {
        Some(0) => { if let Some(k) = k { go(a, k); } false }
        Some(_) => false,
        None => match h.dbl { Some(i) => { go(a, keys[i]); false } None => true },
    }
}


pub struct StudiesUi {
    pub chart: u32,
    filter: String,
    group: Option<usize>,
    avail: Option<usize>,
    sel: Option<usize>,
    show: bool,
    coll: String,
    clean: bool,
    orig: Option<Vec<StudySet>>,
}
impl StudiesUi {
    pub fn new(chart: u32) -> StudiesUi {
        StudiesUi { chart, filter: String::new(), group: None, avail: None, sel: None, show: true, coll: String::new(), clean: false, orig: None }
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let k = self.chart;
        let have = |a: &App| -> Vec<StudySet> { a.charts[&k].studies.iter().map(|s| s.set.clone()).collect() };
        if self.orig.is_none() { self.orig = Some(have(a)); }
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let mut coll = r.bottom(u.px(66));
        r.bottom(u.px(8));
        let words: Vec<String> = self.filter.to_lowercase().split_whitespace().map(String::from).collect();
        let found: Vec<Rc<Def>> = a.lib.defs.iter().filter(|d| { let n = d.name.to_lowercase(); words.iter().all(|w| n.contains(w.as_str())) }).cloned().collect();
        let mut g = r.left(u.px(210));
        r.left(u.px(12));
        u.dim(g.top(u.px(22)), "Groups");
        let names: Vec<String> = GROUPS.iter().enumerate().map(|(k, n)| format!("{n} ({})", found.iter().filter(|d| d.in_group(k)).count())).collect();
        let mut group = Some(self.group.unwrap_or(if a.charts[&k].set.flow { 3 } else { 0 }));
        let id = u.id("groups");
        u.list(id, g, &names, &mut group);
        if self.group.is_some() && group != self.group { self.avail = None; u.again(); }
        self.group = group;
        let mut l = r.left((r.w as f32 * 0.42) as i32);
        r.left(u.px(12));
        let v: Vec<Rc<Def>> = found.into_iter().filter(|d| d.in_group(group.unwrap_or(0))).collect();
        let cap = l.top(u.px(22));
        u.dim(cap, &format!("Indicators Available ({})", v.len()));
        let mut q = l.top(u.px(28));
        l.top(u.px(6));
        u.dim(q.left(u.px(56)), "Search");
        let id = u.id("search");
        if u.m.focus == 0 { u.focus(id); }
        if u.edit(id, q, &mut self.filter) { self.avail = Some(0); u.again(); }
        let mut foot_l = l.bottom(u.px(29));
        l.bottom(u.px(8));
        let id = u.id("available");
        let h = u.table(id, l, &[col("", 200, Align::Left)], v.len(), &mut self.avail, &mut |i| Row { cells: vec![v[i].name.clone()], ..Default::default() });
        let mut add = h.dbl.or((u.key(13) && u.m.focus == u.id("search")).then_some(self.avail.unwrap_or(0)));
        if u.button_main(foot_l.left(u.px(110)), "Add >>") { add = self.avail; }
        foot_l.left(u.px(12));
        if u.button(foot_l.right(u.px(120)), "Write Your Own") { a.edit_code(None); }
        u.check(foot_l, "Show Settings", &mut self.show);
        if let Some(d) = add.and_then(|i| v.get(i)) {
            let id = a.add_study(k, &d.id);
            self.sel = a.charts[&k].studies.iter().position(|s| Some(s.set.id) == id);
            if let (Some(i), true) = (self.sel, self.show) { let d = Dlg::study(k, &a.charts[&k], i); a.open_dlg(d); }
            u.again();
        }
        let cap = r.top(u.px(22));
        u.dim(cap, "Indicators to Graph");
        let bar = r.bottom(u.px(29));
        r.bottom(u.px(8));
        let st = &a.charts[&k].studies;
        let n = st.len();
        let cols = [col("#", 26, Align::Right), col("ID", 40, Align::Left), col("Indicator", 245, Align::Left), col("Region", 65, Align::Right), col("Time", 60, Align::Right)];
        let id = u.id("graphed");
        let faint = u.t.faint;
        let h = u.table(id, r, &cols, n, &mut self.sel, &mut |i| { let s = &st[i]; Row { cells: vec![(i + 1).to_string(), s.set.id.to_string(), format!("{}{}{}", s.name(), if s.set.hide { "  (hidden)" } else { "" }, s.failed().map_or(String::new(), |e| format!("  stopped: {e}"))), s.set.region.to_string(), format!("{:.1} ms", s.ms)], fg: s.set.hide.then_some(faint), ..Default::default() } });
        let i = self.sel.filter(|i| *i < n);
        let on = i.is_some();
        let own = i.and_then(|i| a.lib.path(&st[i].set.def));
        let hit = strip(u, bar, &[("Settings", on), ("Hide/Show", on), ("Duplicate", on), ("Remove", on), ("Move Up", on), ("Move Down", on), ("Edit", own.is_some())]).or(h.dbl.map(|_| 0)).or((u.key(0x2e) && u.m.focus == u.id("graphed")).then_some(3));
        if let (Some(m), Some(i)) = (hit, i) {
            let id = a.charts[&k].next_id();
            let c = a.charts.get_mut(&k).unwrap();
            match m {
                0 => { let d = Dlg::study(k, c, i); a.open_dlg(d); }
                1 => c.studies[i].set.hide ^= true,
                2 => { let s = StudySet { id, ..c.studies[i].set.clone() }; if let Some(s) = a.lib.open(s) { a.charts.get_mut(&k).unwrap().studies.push(s); self.sel = Some(n); } }
                3 => { let s = c.studies.remove(i); let sid = s.set.id; self.sel = (n > 1).then(|| i.min(n - 2)); a.close_dlgs(|d| matches!(d, Dlg::Study(x) if x.chart == k && x.id == sid)); }
                4 if i > 0 => { c.studies.swap(i, i - 1); self.sel = Some(i - 1); }
                5 if i + 1 < n => { c.studies.swap(i, i + 1); self.sel = Some(i + 1); }
                6 => { a.edit_code(own); return true; }
                _ => {}
            }
            if m > 0 { a.after_studies(k); }
            u.again();
        }
        let mut q = coll.top(u.px(29));
        coll.top(u.px(6));
        u.dim(q.left(u.px(140)), "Indicator Collection");
        let id = u.id("name");
        u.edit(id, q.left(u.px(200)), &mut self.coll);
        q.left(u.px(6));
        let names = collections();
        let id = u.id("pick");
        let mut n = names.iter().position(|x| *x == self.coll).unwrap_or(usize::MAX);
        if u.combo(id, q.left(u.px(170)), &mut n, &names) { self.coll = names[n].clone(); u.again(); }
        q.left(u.px(10));
        let old = names.contains(&self.coll);
        match strip(u, q, &[("Load", old), ("Save Single", on && !self.coll.trim().is_empty()), ("Save All", !self.coll.trim().is_empty()), ("Delete", old)]) {
            Some(0) => { a.add_collection(k, &self.coll, self.clean); u.again(); }
            Some(m @ (1 | 2)) => {
                let v: Vec<StudySet> = if m == 1 { i.map(|i| a.charts[&k].studies[i].set.clone()).into_iter().collect() } else { have(a) };
                let r = collection_path(&self.coll).ok_or("the name is not valid".to_string()).and_then(|p| { std::fs::create_dir_all("Collections").map_err(|e| e.to_string())?; write_safe(&p, &serde_json::to_string_pretty(&v).unwrap_or_default()).map_err(|e| e.to_string()) });
                a.say(match r { Ok(()) => format!("Saved Indicator Collection {} with {} indicators", self.coll, v.len()), Err(e) => format!("The Indicator Collection could not be saved: {e}") });
            }
            Some(_) => { a.doomed = self.coll.clone(); sys::ask(a.main, 9, "Arcticfox Trading", &format!("Delete the Indicator Collection {}?", self.coll)); }
            None => {}
        }
        coll.left(u.px(140));
        u.check(coll, "Remove Existing Indicators When Loading A Collection", &mut self.clean);
        match foot(u, b, &["OK", "Cancel", "Apply"]) {
            Some(0) => false,
            Some(1) => {
                let o = self.orig.take().unwrap();
                if o != have(a) { let v = o.into_iter().filter_map(|s| a.lib.open(s)).collect(); a.charts.get_mut(&k).unwrap().studies = v; a.after_studies(k); }
                false
            }
            Some(_) => { self.orig = Some(have(a)); a.say("Applied"); true }
            None => true,
        }
    }
}
impl App {
    pub fn study_button(&mut self, k: u32, n: usize, b: usize) {
        let Some(c) = self.charts.get_mut(&k).filter(|c| n < c.studies.len()) else { return };
        if b == 1 { let d = Dlg::study(k, c, n); return self.open_dlg(d); }
        let (tpo, off) = (c.is_tpo(), c.look.off);
        if b == 0 { c.studies[n].set.hide ^= true; } else {
            let (id, name) = (c.studies[n].set.id, c.studies.remove(n).name());
            self.close_dlgs(|d| matches!(d, Dlg::Study(x) if x.chart == k && x.id == id));
            self.say(format!("Removed {name} (ID:{id})"));
        }
        self.after_studies(k);
        if let Some(c) = self.charts.get_mut(&k).filter(|c| c.is_tpo() == tpo) { c.look.off = off; self.redraw(k); }
    }
    pub fn add_study(&mut self, k: u32, def: &str) -> Option<u32> {
        let c = self.charts.get(&k)?;
        let id = c.next_id();
        let free = c.studies.iter().map(|s| s.set.region).max().unwrap_or(1).max(1) + 1;
        let mut s = match self.set.defaults.get(def) { Some(d) => self.lib.open(StudySet { id, marks: vec![], ..d.clone() })?, None => self.lib.fresh(def, id)? };
        if s.set.region == 2 { s.set.region = free.min(12); }
        let name = s.name();
        self.charts.get_mut(&k)?.studies.push(s);
        self.after_studies(k);
        self.say(format!("Added {name} (ID:{id})"));
        if crate::built::has_sheet(def) { self.study_sheet(k, id); }
        Some(id)
    }
}

pub struct StudyUi {
    chart: u32,
    id: u32,
    def: Rc<Def>,
    v: Value,
    base: Value,
    tab: usize,
    general: bool,
    sg: Option<usize>,
    buf: grid::Buf,
}
impl StudyUi {
    pub fn of(&self, chart: u32) -> Option<u32> { (self.chart == chart).then_some(self.id) }
    fn renew(&mut self, a: &App) {
        let Some(s) = a.charts.get(&self.chart).and_then(|c| c.studies.iter().find(|s| s.set.id == self.id)) else { return };
        if s.def.broken || Rc::ptr_eq(&s.def, &self.def) { return; }
        let Ok(mut n) = serde_json::from_value::<StudySet>(self.v.clone()) else { return };
        crate::chart::fit(&mut n, &s.def);
        if let (Ok(v), Ok(b)) = (serde_json::to_value(&n), serde_json::to_value(&s.set)) { (self.v, self.base) = (v, b); }
        self.def = s.def.clone();
    }
    fn apply(&mut self, a: &mut App) {
        self.renew(a);
        if self.v == self.base { return; }
        let Ok(mut n) = serde_json::from_value::<StudySet>(self.v.clone()) else { return a.say("The settings could not be used") };
        let Some(s) = a.charts.get_mut(&self.chart).and_then(|c| c.studies.iter_mut().find(|s| s.set.id == self.id)) else { return a.say("The indicator is no longer on the chart") };
        n.marks = s.set.marks.clone();
        s.set = n;
        let old = std::mem::replace(&mut self.base, self.v.clone());
        a.after_studies(self.chart);
        a.share_study(self.chart, self.id, &old, &self.base);
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        self.renew(a);
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        let more = (r.w < u.px(700)).then(|| { r.bottom(u.px(8)); r.bottom(u.px(28)) });
        r.bottom(u.px(10));
        if r.w < u.px(700) { let (q, f, t) = (r.top(u.px(28)), Font { px: u.px(20), ..u.bold() }, u.t.accent); u.c.text_in(q, &self.def.name, f, t, Align::Left); r.top(u.px(4)); }
        let t = r.top(u.px(30));
        r.top(u.px(8));
        let slim = r.w < u.px(700);
        if slim {
            let mut at = if self.tab == 0 { self.general as usize } else { self.tab + 1 };
            if u.tabs(t, &mut at, &["Inputs", "General", "Subgraphs", "Alerts"]) { (self.tab, self.general) = (at.saturating_sub(1), at == 1); u.again(); }
        } else if u.tabs(t, &mut self.tab, &["Settings and Inputs", "Subgraphs", "Alerts"]) { u.again(); }
        let set: StudySet = serde_json::from_value(self.v.clone()).unwrap_or_default();
        let c = &a.charts[&self.chart];
        let others: Vec<(u32, String, Rc<Def>)> = c.studies.iter().map(|s| (s.set.id, s.name(), s.def.clone())).collect();
        let b2 = |n: &str, k: &str| it(n, k, K::Bool);
        let mut ch = None;
        match self.tab {
            0 => {
                let l = if slim { r } else { let l = r.left((r.w as f32 * 0.37) as i32); r.left(u.px(10)); l };
                let based = std::iter::once((0.0, "<Main Price Graph>".to_string())).chain(others.iter().filter(|o| o.0 != self.id).map(|o| (o.0 as f64, format!("ID:{}  {}", o.0, o.1)))).collect();
                let mut v = vec![it("General", "", K::Head)];
                if !self.def.native { v.push(it("Based On", "/based_on", K::Map(based))); }
                v.extend([it("Short Name", "/short", K::Text), it("Chart Region", "/region", K::Map((1..=12).map(|n| (n as f64, n.to_string())).collect())), it("Value Format", "/format", K::List(formats()))]);
                if !self.def.native { v.push(b2("Display As Main Price Graph", "/main_graph")); }
                v.extend([b2("Hide Indicator", "/hide"), b2("Draw Underneath Main Price Graph", "/under")]);
                if !slim || self.general { ch = u.scope(1, |u| rows(u, l, &v, &mut self.v, &mut self.buf, 0.58)).or(ch); }
                if ch.is_some() { if let Ok(n) = serde_json::from_value::<StudySet>(self.v.clone()) { for q in grid::input_items(&self.def, &n, &others, &[]) { if let (K::Map(m), Some(x)) = (&q.k, self.v.pointer_mut(&q.key).filter(|_| q.key.starts_with("/inputs/"))) { if n.based_on != set.based_on && !m.is_empty() && !m.iter().any(|y| Some(y.0) == x.as_f64()) { *x = serde_json::json!(m[0].0); } } } } }
                let book = a.charts.get(&self.chart).map_or(0, |c| c.book);
                let charts: Vec<(f64, String)> = a.charts.values().filter(|c| c.key != self.chart && c.book == book && c.ghost.is_none()).map(|c| (c.num as f64, c.title())).collect();
                let v = grid::input_items(&self.def, &set, &others, &charts);
                if slim && self.general {} else if v.is_empty() { u.dim(rect(r.x, r.y, r.w, u.px(30)), "This indicator has no inputs."); } else { ch = u.scope(2, |u| rows(u, r, &v, &mut self.v, &mut self.buf, 0.66)).or(ch); }
            }
            1 => {
                let top = r.top((r.h as f32 * 0.44) as i32);
                r.top(u.px(8));
                let name = |s: usize| if s == VISIBLE { "Visible" } else { DRAW_STYLES.get(s).copied().unwrap_or("") };
                let cols = [col("Subgraph", 330, Align::Left), col("Draw Style", 190, Align::Left), col("Line Style", 90, Align::Left), col("Width", 50, Align::Right), col("Label", 120, Align::Left)];
                let id = u.id("subgraphs");
                let d = &self.def;
                u.table(id, top, &cols, d.subs.len(), &mut self.sg, &mut |i| {
                    let (s, q) = (&d.subs[i], &set.subs[i]);
                    let off = q.style == 5;
                    let lab = [(q.name_label, "Name"), (q.value_label, "Value")].iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join(", ");
                    Row { cells: vec![format!("{} (SG{})", s.1, s.0), name(q.style).into(), if off { "-".into() } else { tools::LINE_STYLES.get(q.line).copied().unwrap_or("").into() }, if off { "-".into() } else { af_ui::ui::num_text(q.width) }, if lab.is_empty() { "-".into() } else { lab }], tile: Some((q.color, s.2.then_some(q.color2))), ..Default::default() }
                });
                let mut l = if slim { let l = r.top(r.h * 11 / 20); r.top(u.px(8)); l } else { let l = r.left((r.w as f32 * 0.5) as i32); r.left(u.px(10)); l };
                if let Some(n) = self.sg.filter(|n| *n < self.def.subs.len()) {
                    let s = &self.def.subs[n];
                    let k = |f: &str| format!("/subs/{n}/{f}");
                    let mut v: Vec<Item> = vec![it(&format!("{} (SG{})", s.1, s.0), "", K::Head), it("Color", k("color"), K::Color)];
                    if s.2 || !self.def.native { v.push(it("Second Color", k("color2"), K::Color)); }
                    v.push(it("Draw Style", k("style"), if s.3.style == VISIBLE { K::Map(vec![(VISIBLE as f64, "Visible".into()), (5.0, "Ignore".into())]) } else { K::List(strings(&DRAW_STYLES)) }));
                    v.extend([it("Line Style", k("line"), K::List(strings(&tools::LINE_STYLES))), it("Width/Size", k("width"), K::Num(1.0, 0.0, 100.0))]);
                    if !self.def.native { v.extend([it("Auto-Coloring", k("auto"), K::List(strings(&AUTO_COLORS))), it("Short Name", k("short"), K::Text), it("Displacement", k("shift"), K::Num(1.0, -1000.0, 1000.0)), it("Name Label", k("name_label"), K::Bool), it("Value Label", k("value_label"), K::Bool), it("Display Name and Value in Chart Values Windows", k("in_values"), K::Bool), it("Display Name and Value in Region Data Line", k("in_line"), K::Bool)]); }
                    ch = u.scope(10 + n as u64, |u| rows(u, l, &v, &mut self.v, &mut self.buf, 0.6)).or(ch);
                } else { l.top(u.px(10)); u.dim(l, "Select a subgraph in the list above."); }
                let v = vec![it("All Subgraphs", "", K::Head), b2("Display Indicator Name", "/show_name"), b2("Display Input Values", "/show_inputs"), b2("Display Indicator Subgraphs Name and Value - Global", "/show_values"), it("Transparency Level for Fill Styles", "/transparency", K::Num(5.0, 0.0, 100.0))];
                ch = u.scope(3, |u| rows(u, r, &v, &mut self.v, &mut self.buf, 0.68)).or(ch);
            }
            _ => {
                let mut v = grid::alert_rows();
                let f = set.alert.formula.trim().to_string();
                let msg = if f.is_empty() { "No alert condition".into() } else { match formula::parse(&f) { Err(e) => format!("Not valid: {e}"), Ok(e) => c.check(&e, c.studies.iter().position(|s| s.set.id == self.id)).map_or(format!("Value now: {}", af_ui::ui::num_text(c.eval(&e, c.studies.iter().position(|s| s.set.id == self.id), false, a.data.hubs.get(&c.set.symbol)))), |n| n) } };
                v.push(it("Check", "", K::Info(msg)));
                v.push(it("Names For The Formula", "", K::Head));
                v.push(it("O, H, L, C, V, NT, BV, AV", "", K::Info("the bar: C[-1] is the last price of the bar before".into())));
                for s in &self.def.subs { v.push(it(&format!("SG{}", s.0), "", K::Info(s.1.clone()))); }
                for o in others.iter().filter(|o| o.0 != self.id) { v.push(it(&format!("ID{}.SG1", o.0), "", K::Info(format!("first subgraph of {}", o.1)))); }
                ch = u.scope(4, |u| rows(u, r, &v, &mut self.v, &mut self.buf, 0.4)).or(ch);
            }
        }
        if ch.is_some() { u.again(); }
        let mut hit = foot(u, b, if slim { &["OK", "Cancel", "Apply"] } else { &["OK", "Cancel", "Apply", "Description", "Set Defaults", "Reset Defaults"] });
        if let Some(more) = more { if let Some(k) = strip(u, more, &[("Description", false), ("Set Defaults", false), ("Reset Defaults", false)]) { hit = Some(k + 3); } }
        match hit {
            Some(1) => return false,
            Some(2) => self.apply(a),
            Some(3) => a.open_dlg(Dlg::Message(self.def.name.clone(), describe(&self.def, a.lib.path(&self.def.id)))),
            Some(4) => if let Ok(s) = serde_json::from_value::<StudySet>(self.v.clone()) { a.set.defaults.insert(self.def.id.clone(), StudySet { marks: vec![], based_on: 0, ..s }); a.save_settings(); a.say(format!("These settings are now the defaults of {}", self.def.name)); },
            Some(5) => {
                a.set.defaults.remove(&self.def.id);
                a.save_settings();
                if let Some(s) = a.lib.fresh(&self.def.id, self.id) { self.v = to(&StudySet { region: set.region, based_on: set.based_on, ..s.set }); self.buf = None; }
                u.again();
            }
            _ => {}
        }
        if hit == Some(0) || u.key(13) { self.apply(a); return false; }
        true
    }
}
fn describe(d: &Def, script: Option<std::path::PathBuf>) -> String {
    let say = script.and_then(|p| std::fs::read_to_string(p).ok()).map_or(String::new(), |t| t.lines().map_while(|l| l.trim().strip_prefix("//").map(|l| l.trim().to_string() + "\n")).collect());
    let mut t = format!("{}\n{say}\nInputs:\n", d.name);
    for i in &d.inputs {
        t += &format!("  In:{}  {}", i.no, i.name);
        if !i.choices.is_empty() { t += &format!(": {}", i.choices.join(" / ")); }
        t += "\n";
    }
    t += "\nSubgraphs:\n";
    for s in &d.subs { t += &format!("  SG{}  {}\n", s.0, s.1); }
    t + &format!("\nUse a subgraph in an alert as SG1, or from another indicator as ID<number>.SG1.\nIndicator id: {}", d.id)
}


#[derive(Default)]
pub struct DrawingsUi {
    pub chart: u32,
    pub sel: Option<usize>,
    pub filter: usize,
    pub all: bool,
    pub sym: Option<String>,
}
fn move_to_symbol(v: &mut [Drawing], which: &[usize], sym: &str) -> bool {
    let sym = sym.trim().to_uppercase();
    if sym.is_empty() || which.iter().all(|i| v[*i].symbol == sym) { return false; }
    for i in which { v[*i].symbol = sym.clone(); }
    true
}
impl DrawingsUi {
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let k = self.chart;
        let zone = a.charts[&k].set.zone(a.set.zone);
        let c = a.charts.get_mut(&k).unwrap();
        let mut r = inside(u);
        let b = r.bottom(u.px(30));
        r.bottom(u.px(10));
        let mut kinds = vec!["All".to_string(), "Drawings with Alerts".into(), "Hidden Drawings".into()];
        for d in &c.drawings { if !kinds.contains(&d.tool) { kinds.push(d.tool.clone()); } }
        let mut q = r.top(u.px(28));
        r.top(u.px(8));
        u.dim(q.left(u.px(100)), "Drawing Type");
        let id = u.id("kind");
        if u.combo(id, q.left(u.px(240)), &mut self.filter, &kinds) { self.sel = None; }
        q.left(u.px(12));
        u.check(q.left(u.px(220)), "Select All In The List", &mut self.all);
        let f = self.filter;
        let v: Vec<usize> = (0..c.drawings.len()).filter(|i| { let d = &c.drawings[*i]; match f { 0 => true, 1 => d.alert, 2 => d.hidden, _ => kinds.get(f) == Some(&d.tool) } }).collect();
        let cols = [col("Type", 180, Align::Left), col("Symbol", 100, Align::Left), col("Region", 50, Align::Right), col("Begin", 150, Align::Left), col("Value", 80, Align::Right), col("Text", 160, Align::Left), col("State", 130, Align::Left)];
        let id = u.id("drawings");
        let (fmt, ds) = (c.set.format, &c.drawings);
        let h = u.table(id, r, &cols, v.len(), &mut self.sel, &mut |i| {
            let d = &ds[v[i]];
            let p = d.pts.first().copied().unwrap_or_default();
            let free = d.tool == "Stationary Text";
            let st: Vec<&str> = [(d.locked, "Locked"), (d.hidden, "Hidden"), (d.alert, "Alert")].iter().filter(|x| x.0).map(|x| x.1).collect();
            Row { cells: vec![d.tool.clone(), d.symbol.clone(), d.region.to_string(), if free { String::new() } else { crate::draw::date_time(p.0.div_euclid(1_000_000_000) + af_chart::time::offset(zone, p.0)) }, if free { String::new() } else { show(p.1, fmt) }, d.text.replace('\n', " "), st.join(", ")], tile: Some((d.style.color, None)), ..Default::default() }
        });
        let i = self.sel.and_then(|s| v.get(s)).copied();
        if h.click.is_some() { self.all = false; }
        let on = i.is_some() || self.all && !v.is_empty();
        if h.click.is_some() { c.view.sel = i.map(|i| c.drawings[i].id); sys::redraw(c.win); }
        if let Some(mut s) = self.sym.take() {
            let mut b = b;
            u.dim(b.left(u.px(230)), "Symbol Of The Chosen Drawings");
            let id = u.id("sym");
            u.edit(id, b.left(u.px(240)), &mut s);
            b.left(u.px(12));
            let ok = u.button_main(b.left(u.px(90)), "OK") || u.key(13);
            b.left(u.px(8));
            if u.button(b.left(u.px(90)), "Cancel") { u.again(); return true; }
            if !ok || !on { if on { self.sym = Some(s); } return true; }
            let which = if self.all { v } else { i.into_iter().collect() };
            let mut new = c.drawings.clone();
            if move_to_symbol(&mut new, &which, &s) { c.remember(); c.drawings = new; }
            a.redraw(k);
            u.again();
            return true;
        }
        let hit = strip(u, b, &[("Properties", on), ("Hide/Show", on), ("Lock/Unlock", on), ("Alert On/Off", on), ("Duplicate", on), ("Go To", on), ("Copy Text", on), ("Delete", on), ("Undo", !c.undo.is_empty()), ("Close", true), ("Edit Symbol", on)]).or(h.dbl.map(|_| 0));
        let Some(m) = hit else { return true };
        if m == 9 { return false; }
        if matches!(m, 1..=4 | 7) { c.remember(); }
        match (m, i) {
            (1..=3 | 7, _) if self.all => {
                let get = |d: &crate::model::Drawing| match m { 1 => d.hidden, 2 => d.locked, _ => d.alert };
                let new = v.iter().any(|i| !get(&c.drawings[*i]));
                for i in v.iter().rev() {
                    let d = &mut c.drawings[*i];
                    match m { 1 => d.hidden = new, 2 => d.locked = new, 3 => d.alert = new, _ => if !d.locked { c.drawings.remove(*i); } }
                }
                self.sel = None;
            }
            (4, _) if self.all => {
                let id = c.drawings.iter().map(|d| d.id).max().unwrap_or(0) + 1;
                for (n, i) in v.iter().enumerate() { let mut d = c.drawings[*i].clone(); d.id = id + n as u32; for p in &mut d.pts { p.1 += c.set.tick * 8.0; } c.drawings.push(d); }
            }
            (8, _) => if let Some(v) = c.undo.pop() { c.redo.push(std::mem::replace(&mut c.drawings, v)); },
            (0, Some(i)) => { let d = Dlg::drawing(k, c, c.drawings[i].id); a.open_dlg(d); }
            (1, Some(i)) => c.drawings[i].hidden ^= true,
            (2, Some(i)) => c.drawings[i].locked ^= true,
            (3, Some(i)) => c.drawings[i].alert ^= true,
            (4, Some(i)) => { let mut d = c.drawings[i].clone(); d.id = c.drawings.iter().map(|d| d.id).max().unwrap_or(0) + 1; for p in &mut d.pts { p.1 += c.set.tick * 8.0; } c.drawings.push(d); }
            (5, Some(i)) => { let t = c.drawings[i].pts[0].0; if c.drawings[i].tool != "Stationary Text" { a.goto(k, t); } }
            (6, Some(i)) => sys::clip_text(u.w, &c.drawings[i].text),
            (10, _) => { self.sym = Some(i.or(v.first().copied()).map_or(String::new(), |i| c.drawings[i].symbol.clone())); let id = u.id("sym"); u.focus(id); }
            (7, Some(i)) => { c.drawings.remove(i); self.sel = None; }
            _ => {}
        }
        a.redraw(k);
        u.again();
        true
    }
}

pub struct DrawUi {
    chart: u32,
    id: u32,
    d: Drawing,
    v: Value,
    buf: grid::Buf,
    fresh: bool,
}
impl DrawUi {
    fn read(_: &Chart, d: &Drawing) -> Value {
        let free = d.tool == "Stationary Text";
        let p: Vec<Value> = d.pts.iter().map(|p| if free { json!({"x": p.0 as f64 / 1e4, "v": p.1 * 100.0}) } else { json!({"d": p.0.div_euclid(DAY) as f64, "t": (p.0.rem_euclid(DAY) / 1_000_000_000) as f64, "v": p.1}) }).collect();
        json!({"style": to(&d.style), "text": d.text, "region": d.region.max(1), "locked": d.locked, "alert": d.alert, "hidden": d.hidden, "pts": p})
    }
    fn write(&self) -> Drawing {
        let v = &self.v;
        let n = |v: &Value| v.as_f64().unwrap_or(0.0);
        let mut d = self.d.clone();
        d.style = serde_json::from_value(v["style"].clone()).unwrap_or_default();
        d.text = v["text"].as_str().unwrap_or("").replace("\\n", "\n");
        d.region = n(&v["region"]) as usize;
        for (k, s) in [("locked", &mut d.locked), ("alert", &mut d.alert), ("hidden", &mut d.hidden)] { *s = v[k].as_bool().unwrap_or(false); }
        for (q, p) in d.pts.iter_mut().zip(v["pts"].as_array().into_iter().flatten()) {
            *q = if d.tool == "Stationary Text" { ((n(&p["x"]) * 1e4) as i64, n(&p["v"]) / 100.0) } else {
                let t = n(&p["d"]) as i64 * DAY + n(&p["t"]) as i64 * 1_000_000_000;
                (if t == q.0.div_euclid(1_000_000_000) * 1_000_000_000 { q.0 } else { t }, n(&p["v"]))
            };
        }
        d
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let c = &a.charts[&self.chart];
        let q = field(u, &mut r, "Text", 90);
        let id = u.id("text");
        if std::mem::replace(&mut self.fresh, false) { u.focus(id); }
        let mut s = self.v["text"].as_str().unwrap_or("").replace('\n', "\\n");
        if u.edit(id, q, &mut s) { self.v["text"] = json!(s.replace("\\n", "\n")); }
        let n = crate::tools::fit(&self.d.tool, &mut self.v["style"]);
        let mut v = grid::style_items(&self.d.tool, n, &|k| format!("/style/{k}"));
        v.push(it("Position", "", K::Head));
        for k in 0..self.d.pts.len() {
            let p = |f: &str| format!("/pts/{k}/{f}");
            if self.d.tool == "Stationary Text" { v.extend([it("From The Left %", p("x"), K::Num(1.0, 0.0, 100.0)), it("From The Top %", p("v"), K::Num(1.0, 0.0, 100.0))]); } else { v.extend([it(&format!("Point {} Date (UTC)", k + 1), p("d"), K::Date), it(&format!("Point {} Time (UTC)", k + 1), p("t"), K::Time), it(&format!("Point {} Value", k + 1), p("v"), K::Num(c.set.tick, -1e12, 1e12))]); }
        }
        v.extend([it("Chart Region", "/region", K::Map((1..=12).map(|n| (n as f64, n.to_string())).collect())), it("Other", "", K::Head), it("Lock", "/locked", K::Bool), it("Hide", "/hidden", K::Bool), it("Alert When The Price Crosses It", "/alert", K::Bool)]);
        if rows(u, r, &v, &mut self.v, &mut self.buf, 0.5).is_some() { u.again(); }
        let hit = foot(u, b, &["OK", "Cancel", "Apply", "Save As Default"]);
        if matches!(hit, Some(0 | 2)) || u.key(13) {
            let d = self.write();
            let c = a.charts.get_mut(&self.chart).unwrap();
            if let Some(i) = c.drawings.iter().position(|x| x.id == self.id) {
                if c.drawings[i] != d { c.remember(); c.drawings[i] = d.clone(); }
                if d.text.trim().is_empty() && matches!(d.tool.as_str(), "Text" | "Stationary Text") { c.drawings.remove(i); }
            }
            self.d = d;
            a.redraw(self.chart);
        }
        if hit == Some(1) {
            let c = a.charts.get_mut(&self.chart).unwrap();
            c.drawings.retain(|x| x.id != self.id || !x.text.trim().is_empty() || !matches!(x.tool.as_str(), "Text" | "Stationary Text"));
            a.redraw(self.chart);
        }
        if hit == Some(3) {
            let t = crate::tools::config_of(&self.d.tool);
            let n = a.set.tool_cfg.get(t).copied().unwrap_or(0);
            a.set.tools.insert(format!("{t}#{n}"), self.write().style);
            a.save_settings();
            a.say(format!("Saved as Config {} of {t}", n + 1));
        }
        !matches!(hit, Some(0 | 1)) && !u.key(13)
    }
}


#[derive(Default)]
pub struct BarsUi {
    pub n: usize,
    left: Option<usize>,
    right: Option<usize>,
    filter: String,
}
impl BarsUi {
    pub fn new(n: usize) -> BarsUi {
        BarsUi { n, ..Default::default() }
    }
    fn target<'a>(&self, s: &'a mut Settings) -> &'a mut Vec<u32> {
        match self.n { 8 => &mut s.shortcut_menu, 9 => &mut s.trade_menu, 10 => &mut s.draw_menu, n => &mut s.bars[n] }
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let mut q = r.top(u.px(28));
        r.top(u.px(8));
        u.dim(q.left(u.px(60)), "Search");
        let id = u.id("search");
        if u.m.focus == 0 { u.focus(id); }
        if u.edit(id, q.left(u.px(300)), &mut self.filter) { self.left = Some(0); }
        let f = self.filter.to_lowercase();
        let orders = crate::orders::entries().filter(|_| self.n == 9);
        let v: Vec<(u32, String)> = orders.chain(cmd::paths().into_iter().map(|p| (p.0, p.1))).filter(|p| p.1.to_lowercase().contains(&f)).collect();
        let mut l = r.left(r.w / 2 - u.px(62));
        let mut mid = r.left(u.px(124));
        l.right(0);
        let id = u.id("all");
        let h = u.table(id, l, &[col("Commands", 300, Align::Left)], v.len(), &mut self.left, &mut |i| Row { cells: vec![v[i].1.clone()], ..Default::default() });
        let mut t = self.target(&mut a.set).clone();
        let id = u.id("chosen");
        let h2 = u.table(id, r, &[col(if self.n < 8 { "On The Control Bar" } else { "In The Menu" }, 300, Align::Left)], t.len(), &mut self.right, &mut |i| Row { cells: vec![if t[i] == 0 { "---------".into() } else { cmd::label(t[i]) }], ..Default::default() });
        mid = mid.inset(u.px(8));
        mid.top(u.px(40));
        let mut hit = None;
        for (k, n) in ["Add >>", "Separator", "<< Remove", "Move Up", "Move Down", "Clear"].iter().enumerate() { let q = mid.top(u.px(28)); mid.top(u.px(7)); if u.button(q, n) { hit = Some(k); } }
        let hit = hit.or(h.dbl.map(|_| 0)).or(h2.dbl.map(|_| 2));
        let (n, i) = (t.len(), self.right.filter(|i| *i < t.len()));
        let at = i.map_or(n, |i| i + 1);
        match (hit, i) {
            (Some(0), _) => if let Some(x) = self.left.and_then(|i| v.get(i)) { t.insert(at, x.0); self.right = Some(at); },
            (Some(1), _) => { t.insert(at, 0); self.right = Some(at); }
            (Some(2), Some(i)) => { t.remove(i); self.right = (n > 1).then(|| i.min(n - 2)); }
            (Some(3), Some(i)) if i > 0 => { t.swap(i, i - 1); self.right = Some(i - 1); }
            (Some(4), Some(i)) if i + 1 < n => { t.swap(i, i + 1); self.right = Some(i + 1); }
            (Some(5), _) => t.clear(),
            _ => {}
        }
        let end = foot(u, b, &["Close", "Defaults"]);
        if end == Some(1) { t = self.target(&mut Settings::default()).clone(); }
        if *self.target(&mut a.set) != t {
            *self.target(&mut a.set) = t;
            if self.n < 8 { let on = !a.set.bars[self.n].is_empty(); a.set.bars_on[self.n] = on; }
            a.save_settings();
            a.layout();
            u.again();
        }
        end != Some(0)
    }
}

#[derive(Default)]
pub struct KeysUi {
    sel: Option<usize>,
    filter: String,
    key: String,
}
impl KeysUi {
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let mut r = inside(u);
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let mut q = r.top(u.px(28));
        r.top(u.px(8));
        u.dim(q.left(u.px(60)), "Search");
        let id = u.id("search");
        if u.m.focus == 0 { u.focus(id); }
        if u.edit(id, q.left(u.px(300)), &mut self.filter) { self.sel = None; }
        let mut e = r.bottom(u.px(29));
        r.bottom(u.px(8));
        let f = self.filter.to_lowercase();
        let v: Vec<(u32, String, &'static str)> = cmd::paths().into_iter().filter(|p| p.1.to_lowercase().contains(&f)).collect();
        let key = |a: &App, x: &(u32, String, &'static str)| a.set.keys.get(&x.0).cloned().unwrap_or(x.2.into());
        let cols = [col("Command", 440, Align::Left), col("Shortcut", 140, Align::Left), col("In Menu", 60, Align::Left)];
        let id = u.id("keys");
        let warn = u.t.accent;
        let h = u.table(id, r, &cols, v.len(), &mut self.sel, &mut |i| Row { cells: vec![v[i].1.clone(), key(a, &v[i]), if a.set.hidden.contains(&v[i].0) { "No" } else { "Yes" }.into()], tint: if a.set.keys.contains_key(&v[i].0) { vec![(1, warn)] } else { vec![] }, ..Default::default() });
        let x = self.sel.and_then(|i| v.get(i));
        if let (Some(_), Some(x)) = (h.click, x) { self.key = key(a, x); u.again(); }
        u.dim(e.left(u.px(150)), "Shortcut (Ctrl-Shift-X)");
        let id = u.id("key");
        u.edit(id, e.left(u.px(160)), &mut self.key);
        e.left(u.px(8));
        let ok = cmd::key_code(self.key.trim()).is_some();
        let hit = strip(u, e, &[("Set", x.is_some() && ok), ("None", x.is_some()), ("Default", x.is_some()), ("Hide/Show In Menu", x.is_some())]);
        if let (Some(m), Some(x)) = (hit, x) {
            match m {
                0 => { let k = self.key.trim().to_string(); let old = a.keys.get(&cmd::key_code(&k).unwrap()).copied().filter(|o| *o != x.0); if let Some(o) = old { a.set.keys.insert(o, String::new()); a.say(format!("{k} was taken away from {}", cmd::label(o))); } a.set.keys.insert(x.0, k); }
                1 => { a.set.keys.insert(x.0, String::new()); }
                2 => { a.set.keys.remove(&x.0); }
                _ => if a.set.hidden.contains(&x.0) { a.set.hidden.retain(|h| *h != x.0); } else { a.set.hidden.push(x.0); },
            }
            a.rebuild_menu();
            u.again();
        }
        match foot(u, b, &["Close", "Reset All"]) { Some(0) => return false, Some(_) => { a.set.keys.clear(); a.set.hidden.clear(); a.rebuild_menu(); u.again(); } None => {} }
        true
    }
}

pub fn profile_names(c: &Chart, id: &str) -> Vec<String> {
    c.study(id).and_then(|k| c.studies[k].def.inputs.iter().find(|i| i.name.starts_with("Chart Value 1")).map(|i| i.choices.clone())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_moves_to_another_symbol() {
        let d = |s: &str| Drawing { symbol: s.into(), ..Default::default() };
        let mut v = vec![d("ESH7-CME"), d("NQH7-CME"), d("ESH7-CME")];
        assert!(!move_to_symbol(&mut v, &[0], "  ") && !move_to_symbol(&mut v, &[], "X") && !move_to_symbol(&mut v, &[0], "ESH7-CME"));
        assert!(move_to_symbol(&mut v, &[0, 1], " esm7-cme "));
        assert_eq!(v.iter().map(|d| d.symbol.as_str()).collect::<Vec<_>>(), ["ESM7-CME", "ESM7-CME", "ESH7-CME"]);
    }
    #[test]
    fn dom_rows_list_hidden_columns_last() {
        let v = dlg_rows();
        assert_eq!(v.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [(4, true), (1, true), (0, false), (2, false), (3, false), (5, false), (6, false), (7, false), (8, false), (9, false), (10, false)]);
    }
    fn dlg_rows() -> Vec<(u8, bool, f64)> { dom_rows(&[(4, 50.0), (1, 100.0)]) }

    #[test]
    fn a_drawing_survives_its_properties_window() {
        let c = Chart::new(1, ChartFile::default(), &Default::default(), &mut vec![]);
        for tool in ["Line", "Stationary Text"] {
            let pts = if tool == "Line" { vec![(1_797_897_600_123_456_789, 7419.25), (1_797_897_661_000_000_000, 7420.0)] } else { vec![(500_000, 0.25)] };
            let d = Drawing { id: 3, tool: tool.into(), region: 1, pts, text: "a\nb".into(), locked: true, ..Default::default() };
            let w = DrawUi { chart: 1, id: 3, v: DrawUi::read(&c, &d), d: d.clone(), buf: None, fresh: false };
            assert_eq!(w.write(), d);
        }
    }
}
