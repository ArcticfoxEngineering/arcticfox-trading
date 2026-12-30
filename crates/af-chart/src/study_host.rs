use af_core::Bar;
use af_sdk_sys::*;
use libloading::Library;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("load: {0}")]
    Load(#[from] libloading::Error),
    #[error("ABI mismatch: plugin {plugin:#x}, host {host:#x}")]
    Abi { plugin: u32, host: u32 },
    #[error("study id {0:?} is reserved for built-in studies")]
    ReservedId(String),
    #[error("study id {0:?} already loaded")]
    DuplicateId(String),
}

pub type Run = Box<dyn FnMut(*mut AfStudyCtx)>;
#[derive(Clone)]
pub struct StudyInfo {
    pub id: String,
    pub name: String,
    pub version: u32,
    pub script: bool,
    start: Rc<dyn Fn() -> Run>,
}
impl StudyInfo {
    pub fn script(id: &str, name: &str, start: Rc<dyn Fn() -> Run>) -> StudyInfo {
        StudyInfo { id: id.into(), name: name.into(), version: 1, script: true, start }
    }
}

pub struct Plugin {
    pub path: PathBuf,
    pub studies: Vec<StudyInfo>,
}

pub trait HostData {
    fn heat_bar(&self, _t0: i64, _t1: i64, _levels: usize) -> Option<AfHeatBar> {
        None
    }
    fn study(&self, _id: i32, _sg: usize) -> Option<&[f64]> {
        None
    }
    fn chart(&self, _chart: i32, _id: i32, _what: i32) -> Option<&[f64]> {
        None
    }
    fn vap(&self, _bar: usize) -> &[AfLevel] {
        &[]
    }
    fn quote(&self) -> Option<AfQuote> {
        None
    }
    fn depth(&self, _asks: bool) -> &[AfDepth] {
        &[]
    }
    fn trades(&self) -> &[AfTrade] {
        &[]
    }
    fn position(&self) -> Option<AfPosition> {
        None
    }
    fn fills(&self) -> &[AfFill] {
        &[]
    }
    fn charts(&self) -> &[i32] {
        &[]
    }
    fn name(&self, _chart: i32, _id: i32, _sg: i32) -> Option<&CStr> {
        None
    }
    fn ask(&self, _what: i32, _arg: f64) {}
    fn order(&self, _o: AfOrder) -> bool {
        false
    }
    fn condition(&self, _bar: usize) -> Option<bool> {
        None
    }
}
pub fn take_log() -> Vec<String> {
    std::mem::take(&mut LOG.lock().unwrap_or_else(|e| e.into_inner()))
}
static LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);

#[derive(Clone, Debug, PartialEq)]
pub struct StudyDraw {
    pub id: i32,
    pub kind: u32,
    pub bar: (i32, i32, i32),
    pub y: (f64, f64, f64),
    pub color: u32,
    pub background: Option<u32>,
    pub width: u32,
    pub align: u32,
    pub text: String,
}

struct HostPriv {
    alerts: Vec<(String, i32)>,
    draws: Vec<StudyDraw>,
    menu: Vec<(i32, String)>,
    ids: std::collections::HashMap<i32, usize>,
    data: Option<*const dyn HostData>,
    len: usize,
    bufs: Vec<Buf>,
    live: bool,
}
impl HostPriv {
    unsafe fn of<'a>(ctx: *mut AfStudyCtx) -> &'a mut HostPriv {
        &mut *((*ctx).host_private as *mut HostPriv)
    }
    fn data(&self) -> Option<&dyn HostData> {
        self.data.map(|d| unsafe { &*d })
    }
}

unsafe extern "C" fn host_alert(ctx: *mut AfStudyCtx, msg: *const c_char, prio: i32) {
    HostPriv::of(ctx).live = true;
    HostPriv::of(ctx).alerts.push((CStr::from_ptr(msg).to_string_lossy().into_owned(), prio));
}
unsafe extern "C" fn host_heat_bar(ctx: *mut AfStudyCtx, t0: i64, t1: i64, levels: i32, out: *mut AfHeatBar) -> i32 {
    HostPriv::of(ctx).live = true;
    match HostPriv::of(ctx).data().and_then(|d| d.heat_bar(t0, t1, levels.max(1) as usize)) {
        Some(b) => {
            *out = b;
            1
        }
        None => 0,
    }
}
unsafe extern "C" fn host_array(ctx: *mut AfStudyCtx, slot: i32, k: i32) -> *mut std::ffi::c_void {
    let hp = HostPriv::of(ctx);
    let n = hp.len;
    let Some(b) = usize::try_from(slot).ok().and_then(|s| hp.bufs.get_mut(s)) else { return std::ptr::null_mut() };
    let s = &mut (*ctx).subgraphs[slot as usize];
    if k < 0 {
        size(&mut b.colors, n, 0);
        s.colors = b.colors.as_mut_ptr();
        s.colors as *mut std::ffi::c_void
    } else {
        let Some(v) = b.extra.get_mut(k as usize) else { return std::ptr::null_mut() };
        size(v, n, 0.0);
        s.extra[k as usize] = v.as_mut_ptr();
        s.extra[k as usize] as *mut std::ffi::c_void
    }
}
fn size<T: Clone>(v: &mut Vec<T>, n: usize, fill: T) {
    if n > v.capacity() { v.reserve_exact(n + 256 - v.len()); }
    v.resize(n, fill);
}
fn array(v: Option<&[f64]>, len: usize) -> *const f64 {
    v.filter(|a| a.len() >= len).map_or(std::ptr::null(), |a| a.as_ptr())
}
unsafe extern "C" fn host_study(ctx: *mut AfStudyCtx, id: i32, sg: i32) -> *const f64 {
    let hp = HostPriv::of(ctx);
    if sg < 0 { return std::ptr::null(); }
    array(hp.data().and_then(|d| d.study(id, sg as usize)), hp.len)
}
unsafe extern "C" fn host_chart(ctx: *mut AfStudyCtx, chart: i32, id: i32, what: i32) -> *const f64 {
    let hp = HostPriv::of(ctx);
    array(hp.data().and_then(|d| d.chart(chart, id, what)), hp.len)
}
unsafe extern "C" fn host_vap(ctx: *mut AfStudyCtx, bar: i32, out: *mut *const AfLevel) -> i32 {
    let v = HostPriv::of(ctx).data().map_or(&[][..], |d| if bar >= 0 { d.vap(bar as usize) } else { &[] });
    *out = v.as_ptr();
    v.len() as i32
}
unsafe extern "C" fn host_quote(ctx: *mut AfStudyCtx, out: *mut AfQuote) -> i32 {
    HostPriv::of(ctx).live = true;
    match HostPriv::of(ctx).data().and_then(|d| d.quote()) {
        Some(q) => {
            *out = q;
            1
        }
        None => 0,
    }
}
unsafe extern "C" fn host_draw(ctx: *mut AfStudyCtx, d: *const AfDraw) {
    let (hp, d) = (HostPriv::of(ctx), &*d);
    let text = if d.text.is_null() { String::new() } else { CStr::from_ptr(d.text).to_string_lossy().into_owned() };
    let n = StudyDraw { id: d.id, kind: d.kind, bar: (d.bar1, d.bar2, d.bar3), y: (d.y1, d.y2, d.y3), color: d.color, background: (d.background != u32::MAX).then_some(d.background), width: d.width, align: d.align, text };
    if n.kind == AF_CLEAR {
        hp.draws.retain(|x| x.id < n.id);
        hp.ids = hp.draws.iter().enumerate().filter(|(_, x)| x.id != 0).map(|(k, x)| (x.id, k)).collect();
        return;
    }
    match hp.ids.get(&n.id) {
        Some(&k) => hp.draws[k] = n,
        None => {
            if hp.draws.len() >= 20_000 {
                hp.draws.drain(..2_000);
                hp.ids = hp.draws.iter().enumerate().filter(|(_, x)| x.id != 0).map(|(k, x)| (x.id, k)).collect();
            }
            if n.id != 0 { hp.ids.insert(n.id, hp.draws.len()); }
            hp.draws.push(n);
        },
    }
}
unsafe extern "C" fn host_log(msg: *const c_char) {
    let mut l = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if l.len() < 1000 { l.push(CStr::from_ptr(msg).to_string_lossy().into_owned()); }
}

unsafe fn give<T: 'static>(ctx: *mut AfStudyCtx, out: *mut *const T, f: impl FnOnce(&'static dyn HostData) -> &'static [T]) -> i32 {
    let v = HostPriv::of(ctx).data().map_or(&[][..], |d| f(std::mem::transmute::<&dyn HostData, &'static dyn HostData>(d)));
    *out = v.as_ptr();
    v.len() as i32
}
unsafe extern "C" fn host_depth(ctx: *mut AfStudyCtx, side: i32, out: *mut *const AfDepth) -> i32 {
    HostPriv::of(ctx).live = true;
    give(ctx, out, |d| d.depth(side != 0))
}
unsafe extern "C" fn host_trades(ctx: *mut AfStudyCtx, out: *mut *const AfTrade) -> i32 {
    HostPriv::of(ctx).live = true;
    give(ctx, out, |d| d.trades())
}
unsafe extern "C" fn host_fills(ctx: *mut AfStudyCtx, out: *mut *const AfFill) -> i32 {
    HostPriv::of(ctx).live = true;
    give(ctx, out, |d| d.fills())
}
unsafe extern "C" fn host_charts(ctx: *mut AfStudyCtx, out: *mut *const i32) -> i32 {
    give(ctx, out, |d| d.charts())
}
unsafe extern "C" fn host_position(ctx: *mut AfStudyCtx, out: *mut AfPosition) -> i32 {
    HostPriv::of(ctx).live = true;
    match HostPriv::of(ctx).data().and_then(|d| d.position()) {
        Some(p) => {
            *out = p;
            1
        }
        None => 0,
    }
}
unsafe extern "C" fn host_name(ctx: *mut AfStudyCtx, chart: i32, id: i32, sg: i32) -> *const c_char {
    HostPriv::of(ctx).data().and_then(|d| d.name(chart, id, sg)).map_or(std::ptr::null(), |n| n.as_ptr())
}
unsafe extern "C" fn host_ask(ctx: *mut AfStudyCtx, what: i32, arg: f64) {
    HostPriv::of(ctx).live = true;
    if let Some(d) = HostPriv::of(ctx).data() { d.ask(what, arg); }
}
unsafe extern "C" fn host_order(ctx: *mut AfStudyCtx, o: *const AfOrder) -> i32 {
    HostPriv::of(ctx).live = true;
    HostPriv::of(ctx).data().is_some_and(|d| d.order(*o)) as i32
}
unsafe extern "C" fn host_menu(ctx: *mut AfStudyCtx, id: i32, text: *const c_char) {
    let m = &mut HostPriv::of(ctx).menu;
    if m.len() < 16 { m.push((id, CStr::from_ptr(text).to_string_lossy().into_owned())); }
}
unsafe extern "C" fn host_condition(ctx: *mut AfStudyCtx, bar: i32) -> i32 {
    HostPriv::of(ctx).live = true;
    HostPriv::of(ctx).data().filter(|_| bar >= 0).and_then(|d| d.condition(bar as usize)).map_or(-1, |v| v as i32)
}

pub static HOST: AfHost = AfHost { size: std::mem::size_of::<AfHost>() as u32, abi_version: AF_ABI_VERSION, alert: host_alert, log: host_log, heat_bar: host_heat_bar, study: host_study, chart: host_chart, vap: host_vap, quote: host_quote, draw: host_draw, depth: host_depth, trades: host_trades, position: host_position, fills: host_fills, charts: host_charts, name: host_name, ask: host_ask, order: host_order, menu: host_menu, condition: host_condition, array: host_array };

pub fn file_hash(p: &Path) -> std::io::Result<String> {
    sha256(&std::fs::read(p)?)
}

#[cfg(windows)]
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptHash(alg: isize, secret: *const u8, secret_len: u32, input: *const u8, input_len: u32, out: *mut u8, out_len: u32) -> i32;
}
#[cfg(not(windows))]
pub fn sha256(b: &[u8]) -> std::io::Result<String> {
    Ok(ring::digest::digest(&ring::digest::SHA256, b).as_ref().iter().map(|x| format!("{x:02x}")).collect())
}
#[cfg(windows)]
pub fn sha256(b: &[u8]) -> std::io::Result<String> {
    const SHA256: isize = 0x41;
    let mut h = [0u8; 32];
    let n = u32::try_from(b.len()).map_err(std::io::Error::other)?;
    let r = unsafe { BCryptHash(SHA256, std::ptr::null(), 0, b.as_ptr(), n, h.as_mut_ptr(), 32) };
    if r != 0 { return Err(std::io::Error::other(format!("SHA-256 failed: {r:#x}"))); }
    Ok(h.iter().map(|x| format!("{x:02x}")).collect())
}
#[cfg(test)]
#[test]
fn sha256_is_the_standard_one() {
    assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

impl Plugin {
    pub fn load(path: &Path, copy_to: Option<&Path>) -> Result<Plugin, PluginError> {
        let real = match copy_to {
            Some(dir) => {
                let bytes = std::fs::read(path)?;
                std::fs::create_dir_all(dir)?;
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("plugin");
                let p = dir.join(format!("{stem}.{}.dll", &sha256(&bytes)?[..16]));
                if std::fs::read(&p).map_or(true, |b| b != bytes) {
                    std::fs::write(&p, &bytes)?;
                }
                p
            }
            None => path.to_path_buf(),
        };
        unsafe {
            let lib = Arc::new(Library::new(&real)?);
            let ver = *lib.get::<AfAbiVersionFn>(b"af_abi_version\0")?;
            let v = ver();
            if !abi_compatible(v, AF_ABI_VERSION) {
                return Err(PluginError::Abi { plugin: v, host: AF_ABI_VERSION });
            }
            if let Ok(init) = lib.get::<AfPluginInitFn>(b"af_plugin_init\0") {
                init(&HOST);
            }
            let list = *lib.get::<AfStudiesFn>(b"af_studies\0")?;
            let mut n = 0u32;
            let defs = list(&mut n);
            let studies = (0..n as usize)
                .map(|i| {
                    let d = &*defs.add(i);
                    let (run, lib) = (d.run, lib.clone());
                    StudyInfo {
                        id: CStr::from_ptr(d.id).to_string_lossy().into_owned(),
                        name: CStr::from_ptr(d.name).to_string_lossy().into_owned(),
                        version: d.version,
                        script: false,
                        start: Rc::new(move || { let lib = lib.clone(); Box::new(move |c| { let _keep = &lib; run(c) }) }),
                    }
                })
                .collect();
            Ok(Plugin { path: path.to_path_buf(), studies })
        }
    }
}

#[derive(Default)]
pub struct StudyHost {
    pub plugins: Vec<Plugin>,
}

impl StudyHost {
    pub fn load(&mut self, path: &Path, copy_to: Option<&Path>, builtin: bool) -> Result<(), PluginError> {
        let p = Plugin::load(path, copy_to)?;
        for s in &p.studies {
            if !builtin && s.id.starts_with("arcticfox.") {
                return Err(PluginError::ReservedId(s.id.clone()));
            }
            if self.find(&s.id).is_some() {
                return Err(PluginError::DuplicateId(s.id.clone()));
            }
        }
        self.plugins.push(p);
        Ok(())
    }
    pub fn script(&mut self, path: &Path, s: StudyInfo) {
        self.unload(path);
        self.plugins.push(Plugin { path: path.to_path_buf(), studies: vec![s] });
    }
    pub fn of(&self, path: &Path) -> Vec<String> {
        self.plugins.iter().filter(|p| p.path == path).flat_map(|p| p.studies.iter().map(|s| s.id.clone())).collect()
    }
    pub fn unload(&mut self, path: &Path) -> bool {
        let n = self.plugins.len();
        self.plugins.retain(|p| p.path != path);
        self.plugins.len() != n
    }
    pub fn find(&self, id: &str) -> Option<&StudyInfo> {
        self.plugins.iter().flat_map(|p| p.studies.iter()).find(|s| s.id == id)
    }
    pub fn all(&self) -> impl Iterator<Item = &StudyInfo> {
        self.plugins.iter().flat_map(|p| p.studies.iter())
    }
}

#[derive(Debug, Clone)]
pub struct InputDecl {
    pub name: String,
    pub kind: u32,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub choices: Vec<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct SubgraphDecl {
    pub name: String,
    pub style: u32,
    pub color: u32,
    pub color2: u32,
    pub width: u32,
    pub line_style: u32,
    pub auto_color: u32,
    pub quiet: bool,
}

#[derive(Clone, Copy, Default)]
pub struct CalcIn<'a> {
    pub bars: &'a [Bar],
    pub day: &'a [i32],
    pub time: &'a [i32],
    pub brick: &'a [[i64; 2]],
    pub tick: f64,
    pub unit: f64,
    pub point: f64,
    pub secs: i32,
    pub chart: i32,
    pub session: [i32; 4],
    pub bar_type: (i32, [f64; 4]),
    pub now: i64,
    pub redo: usize,
    pub based_on: i32,
    pub base: Option<[&'a [f64]; 4]>,
    pub prices: Option<&'a Prices>,
    pub data: Option<&'a dyn HostData>,
}

struct Buf {
    data: Vec<f64>,
    colors: Vec<u32>,
    extra: [Vec<f64>; AF_MAX_EXTRA],
}

#[derive(Default)]
pub struct Prices {
    base: Base,
    by: (f64, f64),
}
impl Prices {
    pub fn follow(&mut self, bars: &[Bar], day: &[i32], time: &[i32], tick: f64, unit: f64, full: bool) {
        let had = self.base.c.len();
        let start = if full || self.by != (tick, unit) || had > bars.len() { 0 } else { had.saturating_sub(2) };
        self.by = (tick, unit);
        self.base.fill(&CalcIn { bars, day, time, tick, unit, ..Default::default() }, start);
    }
}

#[derive(Default)]
struct Base {
    o: Vec<f64>,
    h: Vec<f64>,
    l: Vec<f64>,
    c: Vec<f64>,
    v: Vec<f64>,
    n: Vec<f64>,
    bv: Vec<f64>,
    av: Vec<f64>,
    t: Vec<i64>,
    day: Vec<i32>,
    time: Vec<i32>,
}
impl Base {
    fn fill(&mut self, x: &CalcIn, start: usize) {
        let n = x.bars.len();
        let from = start.min(self.c.len());
        for v in [&mut self.o, &mut self.h, &mut self.l, &mut self.c] { size(v, n, 0.0); }
        for i in from..n {
            let r = &x.bars[i];
            let px = [r.o, r.h, r.l, r.c].map(|p| p as f64 * x.tick);
            let px = match x.base { Some(a) => [0, 1, 2, 3].map(|k| a[k].get(i).copied().unwrap_or(f64::NAN)), None => px };
            (self.o[i], self.h[i], self.l[i], self.c[i]) = (px[0], px[1], px[2], px[3]);
        }
        if x.prices.is_some() { return; }
        let from = start.min(self.v.len());
        for v in [&mut self.v, &mut self.n, &mut self.bv, &mut self.av] { size(v, n, 0.0); }
        size(&mut self.t, n, 0);
        size(&mut self.day, n, 0);
        size(&mut self.time, n, 0);
        for i in from..n {
            let r = &x.bars[i];
            self.v[i] = r.vol as f64 * x.unit;
            self.n[i] = r.trades as f64;
            self.bv[i] = r.bid_vol as f64 * x.unit;
            self.av[i] = r.ask_vol as f64 * x.unit;
            self.t[i] = r.ts;
            self.day[i] = x.day.get(i).copied().unwrap_or(0);
            self.time[i] = x.time.get(i).copied().unwrap_or(0);
        }
    }
}

pub struct StudyInstance {
    info: StudyInfo,
    run: Run,
    ctx: Box<AfStudyCtx>,
    base: Base,
    hp: Box<HostPriv>,
    texts: std::collections::HashMap<usize, CString>,
    done: usize,
    pub failed: Option<String>,
}

fn cstr(a: &[c_char]) -> String {
    let b: Vec<u8> = a.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&b).into_owned()
}

impl StudyInstance {
    pub fn new(info: &StudyInfo) -> Self {
        let mut ctx: Box<AfStudyCtx> = Box::new(unsafe { std::mem::zeroed() });
        ctx.size = std::mem::size_of::<AfStudyCtx>() as u32;
        ctx.host = &HOST;
        let mut s = StudyInstance { info: info.clone(), run: (info.start)(), ctx, base: Base::default(), hp: Box::new(HostPriv { alerts: vec![], draws: vec![], menu: vec![], ids: Default::default(), data: None, len: 0, bufs: vec![], live: false }), texts: Default::default(), done: 0, failed: None };
        s.ctx.host_private = &mut *s.hp as *mut HostPriv as *mut _;
        s.ctx.flags = AF_FLAG_SET_DEFAULTS;
        (s.run)(&mut *s.ctx);
        s.check_failed();
        s.ctx.flags = 0;
        s
    }

    pub fn restart(&mut self) {
        (self.failed, self.ctx.failed) = (None, 0);
    }
    fn check_failed(&mut self) {
        if self.ctx.failed != 0 && self.failed.is_none() {
            self.failed = Some(cstr(&self.ctx.error));
        }
    }

    pub fn decl_flags(&self) -> u32 {
        self.ctx.decl_flags & !AF_DECL_ASKS
    }
    pub fn info(&self) -> &StudyInfo {
        &self.info
    }
    pub fn inputs(&self) -> Vec<InputDecl> {
        self.ctx.inputs[..self.ctx.num_inputs as usize]
            .iter()
            .map(|i| InputDecl {
                name: cstr(&i.name),
                kind: i.kind,
                value: i.value,
                min: i.min,
                max: i.max,
                choices: if i.choices.is_null() { vec![] } else if i.kind == AF_INPUT_TEXT { vec![unsafe { CStr::from_ptr(i.choices) }.to_string_lossy().into_owned()] } else { unsafe { CStr::from_ptr(i.choices) }.to_string_lossy().split(';').map(str::to_string).collect() },
            })
            .collect()
    }
    pub fn set_input(&mut self, slot: usize, v: f64) {
        let i = &mut self.ctx.inputs[slot];
        self.done = 0;
        i.value = v.clamp(i.min, i.max);
    }
    pub fn set_text(&mut self, slot: usize, t: &str) {
        self.done = 0;
        let c = CString::new(t.replace('\0', "")).unwrap_or_default();
        self.ctx.inputs[slot].choices = c.as_ptr();
        self.texts.insert(slot, c);
    }
    pub fn set_look(&mut self, slot: usize, style: u32, color: u32, color2: u32, width: u32) {
        let s = &mut self.ctx.subgraphs[slot];
        (s.style, s.color, s.color2, s.width) = (style, color, color2, width);
    }
    pub fn shift(&self, slot: usize) -> i32 {
        self.ctx.subgraphs[slot].shift
    }
    pub fn look(&self, slot: usize) -> (u32, u32, u32, u32) {
        let s = &self.ctx.subgraphs[slot];
        (s.style, s.color, s.color2, s.width)
    }
    pub fn subgraphs(&self) -> Vec<SubgraphDecl> {
        self.ctx.subgraphs[..self.ctx.num_subgraphs as usize]
            .iter()
            .map(|s| SubgraphDecl { name: cstr(&s.name), style: s.style, color: s.color, color2: s.color2, width: s.width, line_style: s.line_style, auto_color: s.auto_color, quiet: s.quiet != 0 })
            .collect()
    }
    pub fn output(&self, slot: usize) -> &[f64] {
        self.hp.bufs.get(slot).map_or(&[], |b| &b.data[..b.data.len().saturating_sub(AF_AHEAD) + if b.data.is_empty() { 0 } else { self.ctx.subgraphs[slot].ahead.clamp(0, AF_AHEAD as i32) as usize }])
    }
    pub fn from_bars(&self) -> bool {
        !self.hp.live && self.ctx.persist[AF_MAX_PERSIST - 8..].iter().all(|v| *v == 0.0) && self.ctx.decl_flags & AF_DECL_CLOCK == 0
    }
    pub fn rest(&mut self) {
        self.done = 0;
        self.base = Base::default();
        (self.hp.bufs, self.hp.draws, self.hp.ids) = (vec![], vec![], Default::default());
    }
    pub fn starts(&self, n: usize, redo: usize, full: bool) -> usize {
        if full || self.done == 0 || n < self.done { 0 } else { self.done.saturating_sub(1 + redo) }
    }
    pub fn is_new(&self) -> bool {
        self.done == 0
    }
    pub fn colors(&self, slot: usize) -> &[u32] {
        self.hp.bufs.get(slot).map_or(&[], |b| &b.colors)
    }
    pub fn draws(&self) -> &[StudyDraw] {
        &self.hp.draws
    }
    pub fn menu(&self) -> &[(i32, String)] {
        &self.hp.menu
    }
    pub fn choose(&mut self, id: i32, price: f64) {
        (self.ctx.event, self.ctx.event_price) = (id, price);
    }
    pub fn memory(&self) -> [(usize, usize); 4] {
        let f = |v: &Vec<f64>| (v.len() * 8, v.capacity() * 8);
        let sum = |i: &mut dyn Iterator<Item = (usize, usize)>| i.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        let b = &self.base;
        let half = |v: &Vec<i32>| (v.len() * 4, v.capacity() * 4);
        [
            sum(&mut [&b.o, &b.h, &b.l, &b.c, &b.v, &b.n, &b.bv, &b.av].into_iter().map(f).chain([(b.t.len() * 8, b.t.capacity() * 8), half(&b.day), half(&b.time)])),
            sum(&mut self.hp.bufs.iter().map(|b| f(&b.data))),
            sum(&mut self.hp.bufs.iter().map(|b| (b.colors.len() * 4, b.colors.capacity() * 4))),
            sum(&mut self.hp.bufs.iter().flat_map(|b| b.extra.iter().map(f))),
        ]
    }
    pub fn take_alerts(&mut self) -> Vec<(String, i32)> {
        std::mem::take(&mut self.hp.alerts)
    }

    pub fn calc(&mut self, bars: &[Bar], tick_size: f64, full: bool) {
        let (day, time): (Vec<i32>, Vec<i32>) = bars.iter().map(|b| ((b.ts.div_euclid(86_400_000_000_000)) as i32, (b.ts.rem_euclid(86_400_000_000_000) / 1_000_000_000) as i32)).unzip();
        self.calc_with(&CalcIn { bars, day: &day, time: &time, tick: tick_size, unit: 1.0, point: 1.0, secs: 60, chart: 1, session: [0, 86_399, -1, -1], ..Default::default() }, full)
    }

    pub fn calc_with(&mut self, x: &CalcIn, full: bool) {
        self.hp.data = x.data.map(|h| unsafe { std::mem::transmute::<&dyn HostData, *const dyn HostData>(h) });
        self.hp.menu.clear();
        self.calc_inner(x, full);
        self.ctx.event = 0;
        self.hp.data = None;
    }

    fn calc_inner(&mut self, x: &CalcIn, full: bool) {
        if self.failed.is_some() {
            return;
        }
        let n = x.bars.len();
        let full = full || self.done == 0 || n < self.done;
        let start = self.starts(n, x.redo, full);
        let ns = self.ctx.num_subgraphs as usize;
        self.hp.len = n;

        let shared = x.prices.map(|p| &p.base).filter(|b| b.c.len() == n);
        let x = &CalcIn { prices: x.prices.filter(|_| shared.is_some()), ..*x };
        if shared.is_some() && x.base.is_none() { self.base = Base::default(); } else { self.base.fill(x, start); }
        let own = &self.base;
        let (px, b) = (if x.base.is_some() { own } else { shared.unwrap_or(own) }, shared.unwrap_or(own));

        if full {
            self.hp.bufs.clear();
            self.hp.draws.clear();
            self.hp.ids.clear();
            self.ctx.persist[..AF_MAX_PERSIST - 8].fill(0.0);
            self.ctx.persist_ptr = [std::ptr::null_mut(); AF_MAX_PERSIST];
        }
        while self.hp.bufs.len() < ns {
            self.hp.bufs.push(Buf { data: vec![], colors: vec![], extra: Default::default() });
        }
        let c = &mut *self.ctx;
        let asks = c.decl_flags & AF_DECL_ASKS != 0;
        for (k, buf) in self.hp.bufs.iter_mut().enumerate() {
            let old = buf.data.len().saturating_sub(AF_AHEAD);
            buf.data.truncate(old);
            size(&mut buf.data, n + AF_AHEAD, f64::NAN);
            c.subgraphs[k].ahead = 0;
            c.subgraphs[k].data = buf.data.as_mut_ptr();
            if !asks || !buf.colors.is_empty() { size(&mut buf.colors, n, 0); }
            c.subgraphs[k].colors = if buf.colors.is_empty() { std::ptr::null_mut() } else { buf.colors.as_mut_ptr() };
            let plain = c.subgraphs[k].plain != 0;
            for (e, v) in buf.extra.iter_mut().enumerate() {
                if !asks && !plain || !v.is_empty() { size(v, n, 0.0); }
                c.subgraphs[k].extra[e] = if v.is_empty() { std::ptr::null_mut() } else { v.as_mut_ptr() };
            }
        }
        c.array_size = n as i32;
        c.tick_size = x.tick;
        c.point_value = x.point;
        c.bar_seconds = x.secs;
        c.chart_number = x.chart;
        (c.session, c.bar_type, c.bar_param, c.now) = (x.session, x.bar_type.0, x.bar_type.1, x.now);
        c.based_on = x.based_on;
        c.brick = if x.brick.len() == n && n > 0 { x.brick.as_ptr().cast() } else { std::ptr::null() };
        c.open = px.o.as_ptr();
        c.high = px.h.as_ptr();
        c.low = px.l.as_ptr();
        c.close = px.c.as_ptr();
        c.volume = b.v.as_ptr();
        c.num_trades = b.n.as_ptr();
        c.bid_volume = b.bv.as_ptr();
        c.ask_volume = b.av.as_ptr();
        c.datetime = b.t.as_ptr();
        c.day = b.day.as_ptr();
        c.time = b.time.as_ptr();
        c.update_start = start as i32;
        for i in start..n {
            c.index = i as i32;
            c.flags = (if full { AF_FLAG_FULL_RECALC } else { 0 }) | (if i + 1 == n { AF_FLAG_LAST_BAR } else { 0 });
            (self.run)(c);
            if c.failed != 0 {
                self.failed = Some(cstr(&c.error));
                return;
            }
        }
        self.done = n;
    }
}
