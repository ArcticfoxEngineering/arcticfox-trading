//! Safe Rust wrapper over the study C ABI. Users depend on this crate and build a `cdylib`.
pub mod ta;
pub use af_sdk_sys as sys;
pub use af_sdk_sys::{AfDepth, AfFill, AfHeatBar, AfHost, AfLevel, AfOrder, AfPosition, AfQuote, AfTrade, AfStudyCtx, AfStudyDef, AF_ABI_VERSION};
use af_sdk_sys::*;
use std::ffi::CString;
use std::ops::RangeInclusive;
use std::os::raw::c_char;
use std::sync::atomic::{AtomicPtr, Ordering};

#[derive(Clone, Copy)]
pub enum Draw {
    Line = 0,
    Histogram = 1,
    Points = 2,
    Dash = 3,
    /// Data only: nothing drawn, other studies and the values window can read it.
    Hidden = 4,
    /// As `Hidden`, and left out of the scale and the values window.
    Ignore = 5,
    StairStep = 6,
    /// Marker drawn below the value (e.g. a bullish signal at the low).
    MarkerUp = 10,
    /// Marker drawn above the value.
    MarkerDown = 11,
    Square = 7,
    ColorBar = 18,
    LineSkipZeros = 26,
    /// Area between this subgraph and the next one, which uses `FillBottom`.
    FillTop = 27,
    FillBottom = 28,
    Text = 29,
    Diamond = 37,
    FillToZero = 47,
    Background = 75,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

fn copy_name(dst: &mut [c_char], s: &str) {
    dst.fill(0);
    let max = dst.len() - 1;
    for (d, b) in dst.iter_mut().zip(s.bytes().take(max)) {
        *d = b as c_char;
    }
}

/// Base arrays, bars `0..=index`.
#[derive(Clone, Copy)]
pub struct Bars<'a> {
    pub o: &'a [f64],
    pub h: &'a [f64],
    pub l: &'a [f64],
    pub c: &'a [f64],
    pub v: &'a [f64],
    pub nt: &'a [f64],
    pub bv: &'a [f64],
    pub av: &'a [f64],
    pub t: &'a [i64],
    /// Trading day of each bar, days since 1970-01-01.
    pub day: &'a [i32],
    /// Bar open in the chart's time zone, seconds of the day.
    pub time: &'a [i32],
}

/// What the study sees. Counterpart of ACSIL's `sc`.
pub struct Ctx<'a>(&'a mut AfStudyCtx);

impl<'a> Ctx<'a> {
    /// First call after the study is added: declare inputs and subgraphs, then return. No calculation.
    pub fn set_defaults(&self) -> bool {
        self.0.flags & AF_FLAG_SET_DEFAULTS != 0
    }
    pub fn is_full_recalc(&self) -> bool {
        self.0.flags & AF_FLAG_FULL_RECALC != 0
    }
    pub fn is_last_bar(&self) -> bool {
        self.0.flags & AF_FLAG_LAST_BAR != 0
    }
    pub fn index(&self) -> usize {
        self.0.index as usize
    }
    pub fn len(&self) -> usize {
        self.0.array_size as usize
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn update_start(&self) -> usize {
        self.0.update_start as usize
    }
    pub fn tick_size(&self) -> f64 {
        self.0.tick_size
    }

    fn at(&self, p: *const f64, i: usize) -> f64 {
        debug_assert!(i <= self.index(), "study read bar {i} after current index {}", self.index());
        debug_assert!(i < self.len());
        unsafe { *p.add(i) }
    }
    /// Base arrays up to and including the current bar. Detached from `self` so a study can read them while it writes
    /// its own subgraphs; valid only for the duration of this call, never store them.
    pub fn bars(&self) -> Bars<'_> {
        let n = self.index() + 1;
        let f = |p: *const f64| unsafe { std::slice::from_raw_parts(p, n) };
        Bars { o: f(self.0.open), h: f(self.0.high), l: f(self.0.low), c: f(self.0.close), v: f(self.0.volume), nt: f(self.0.num_trades), bv: f(self.0.bid_volume), av: f(self.0.ask_volume), t: unsafe { std::slice::from_raw_parts(self.0.datetime, n) }, day: unsafe { std::slice::from_raw_parts(self.0.day, n) }, time: unsafe { std::slice::from_raw_parts(self.0.time, n) } }
    }
    /// Subgraph output array, full length, detached from `self`. Ask for each slot at most once at a time.
    pub fn out(&self, slot: usize) -> &'static mut [f64] {
        let p = self.0.subgraphs[slot].data;
        assert!(!p.is_null(), "subgraph {slot} not declared");
        unsafe { std::slice::from_raw_parts_mut(p, self.len()) }
    }
    /// The places after the last bar, for bars to come: `bars` of them count and are drawn.
    pub fn ahead(&self, slot: usize, bars: usize) -> &'static mut [f64] {
        let n = bars.min(AF_AHEAD);
        // SAFETY: as in `set_look`; the host keeps AF_AHEAD places after the bars
        unsafe {
            let s = &mut (*(self.0 as *const _ as *mut AfStudyCtx)).subgraphs[slot];
            s.ahead = n as i32;
            std::slice::from_raw_parts_mut(s.data.add(self.len()), n)
        }
    }
    /// Scratch array, full length, detached from `self`.
    pub fn ex(&self, slot: usize, k: usize) -> &'static mut [f64] {
        let mut p = self.0.subgraphs[slot].extra[k];
        if p.is_null() { p = self.array(slot, k as i32) as *mut f64; }
        assert!(!p.is_null());
        unsafe { std::slice::from_raw_parts_mut(p, self.len()) }
    }
    /// Asks the host for an array the study did not need so far.
    #[cold]
    fn array(&self, slot: usize, k: i32) -> *mut std::ffi::c_void {
        // SAFETY: the context is the one the host passed; it only changes the pointer of this array
        unsafe { ((*self.0.host).array)(self.0 as *const AfStudyCtx as *mut AfStudyCtx, slot as i32, k) }
    }
    pub fn open(&self, i: usize) -> f64 { self.at(self.0.open, i) }
    pub fn high(&self, i: usize) -> f64 { self.at(self.0.high, i) }
    pub fn low(&self, i: usize) -> f64 { self.at(self.0.low, i) }
    pub fn close(&self, i: usize) -> f64 { self.at(self.0.close, i) }
    pub fn volume(&self, i: usize) -> f64 { self.at(self.0.volume, i) }
    pub fn num_trades(&self, i: usize) -> f64 { self.at(self.0.num_trades, i) }
    pub fn bid_volume(&self, i: usize) -> f64 { self.at(self.0.bid_volume, i) }
    pub fn ask_volume(&self, i: usize) -> f64 { self.at(self.0.ask_volume, i) }
    pub fn datetime(&self, i: usize) -> i64 {
        debug_assert!(i <= self.index());
        unsafe { *self.0.datetime.add(i) }
    }

    fn declare_input(&mut self, slot: usize, name: &str, kind: u32, v: f64, min: f64, max: f64) -> f64 {
        if self.set_defaults() {
            let c = &mut *self.0;
            c.inputs[slot] = AfInput { name: [0; AF_NAME_LEN], kind, value: v, min, max, choices: std::ptr::null() };
            copy_name(&mut c.inputs[slot].name, name);
            c.num_inputs = c.num_inputs.max(slot as u32 + 1);
            v
        } else {
            self.0.inputs[slot].value
        }
    }
    /// Declares input `slot` (effective only in `set_defaults`) and returns its current value.
    pub fn input_int(&mut self, slot: usize, name: &str, default: i32, range: RangeInclusive<i32>) -> i32 {
        self.declare_input(slot, name, AF_INPUT_INT, default as f64, *range.start() as f64, *range.end() as f64) as i32
    }
    pub fn input_float(&mut self, slot: usize, name: &str, default: f64, range: RangeInclusive<f64>) -> f64 {
        self.declare_input(slot, name, AF_INPUT_FLOAT, default, *range.start(), *range.end())
    }
    pub fn input_bool(&mut self, slot: usize, name: &str, default: bool) -> bool {
        self.declare_input(slot, name, AF_INPUT_BOOL, default as u8 as f64, 0.0, 1.0) != 0.0
    }
    pub fn input_color(&mut self, slot: usize, name: &str, default: u32) -> u32 {
        self.declare_input(slot, name, AF_INPUT_COLOR, default as f64, 0.0, 16_777_215.0) as u32
    }
    /// A drop-down input. `choices` = "First;Second;Third"; the value is the index.
    pub fn input_list(&mut self, slot: usize, name: &str, default: i32, choices: &'static std::ffi::CStr) -> i32 {
        let n = choices.to_bytes().iter().filter(|b| **b == b';').count();
        let v = self.declare_input(slot, name, AF_INPUT_LIST, default as f64, 0.0, n as f64);
        if self.set_defaults() { self.0.inputs[slot].choices = choices.as_ptr(); }
        v as i32
    }
    /// A time of day in seconds.
    pub fn input_time(&mut self, slot: usize, name: &str, default: i32) -> i32 {
        self.declare_input(slot, name, AF_INPUT_TIME, default as f64, 0.0, 86_399.0) as i32
    }
    /// A date in days since 1970-01-01, 0 = none.
    pub fn input_date(&mut self, slot: usize, name: &str) -> i32 {
        self.declare_input(slot, name, AF_INPUT_DATE, 0.0, 0.0, 100_000.0) as i32
    }
    /// Another study on the chart (its id, 0 = none) and, in the next slot, one of its subgraphs (1-based).
    pub fn input_study(&mut self, slot: usize, name: &str) -> (i32, i32) {
        let id = self.declare_input(slot, name, AF_INPUT_STUDY, 0.0, 0.0, 10_000.0) as i32;
        (id, self.declare_input(slot + 1, &format!("{name} Subgraph"), AF_INPUT_SUBGRAPH, 1.0, 1.0, AF_MAX_SUBGRAPHS as f64) as i32)
    }
    /// One half of a study setting in a slot of its own: the study (AF_INPUT_STUDY) or its subgraph (AF_INPUT_SUBGRAPH).
    pub fn input_part(&mut self, slot: usize, name: &str, kind: u32, default: i32) -> i32 {
        let sub = kind == AF_INPUT_SUBGRAPH;
        self.declare_input(slot, name, kind, default as f64, sub as u8 as f64, if sub { AF_MAX_SUBGRAPHS as f64 } else { 10_000.0 }) as i32
    }
    /// A text; read it with `input_str`.
    pub fn input_text(&mut self, slot: usize, name: &str, default: &'static std::ffi::CStr) {
        self.declare_input(slot, name, AF_INPUT_TEXT, 0.0, 0.0, 0.0);
        if self.set_defaults() { self.0.inputs[slot].choices = default.as_ptr(); }
    }
    pub fn input_str(&self, slot: usize) -> String {
        let p = self.0.inputs[slot].choices;
        if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() }
    }
    /// A chart number, 0 = this chart.
    pub fn input_chart(&mut self, slot: usize, name: &str, default: i32) -> i32 {
        self.declare_input(slot, name, AF_INPUT_CHART, default as f64, 0.0, 10_000.0) as i32
    }
    pub fn point_value(&self) -> f64 {
        self.0.point_value
    }
    /// Length of time bars in seconds, 0 for other bar types.
    pub fn bar_seconds(&self) -> i32 {
        self.0.bar_seconds
    }
    pub fn chart_number(&self) -> i32 {
        self.0.chart_number
    }
    /// Colours bar `i` of subgraph `slot`.
    pub fn color(&self, slot: usize, i: usize, rgb: u32) {
        self.paint(slot, i, 0xFF00_0000 | rgb);
    }
    /// Shows bar `i` of subgraph `slot` in the second colour of the subgraph, or in its first.
    pub fn second(&self, slot: usize, i: usize, on: bool) {
        self.paint(slot, i, on as u32);
    }
    fn paint(&self, slot: usize, i: usize, v: u32) {
        let mut p = self.0.subgraphs[slot].colors;
        // no colours yet: all bars have the first one anyway
        if i >= self.len() || p.is_null() && v == 0 { return; }
        if p.is_null() { p = self.array(slot, -1) as *mut u32; }
        if !p.is_null() { unsafe { *p.add(i) = v } }
    }
    /// Colours and width the user chose for a subgraph: first, second, width.
    pub fn look(&self, slot: usize) -> (u32, u32, u32) {
        let s = &self.0.subgraphs[slot];
        (s.color, s.color2, s.width)
    }
    /// Colours the subgraph takes by itself from its two: 0 none, 1 slope, 2 above or below 0, 3 as the bars, 4 angle, 5 as the closes.
    pub fn auto_color(&mut self, slot: usize, mode: u32) {
        if self.set_defaults() { self.0.subgraphs[slot].auto_color = mode; }
    }
    /// Line style: 0 solid, 1 dash, 2 dot, 3 dash-dot, 4 dash-dot-dot.
    pub fn pattern(&mut self, slot: usize, style: u32) {
        if self.set_defaults() { self.0.subgraphs[slot].line_style = style; }
    }
    /// Leaves the subgraph out of the header line and the values window until the user wants it there.
    pub fn quiet(&mut self, slot: usize) {
        if self.set_defaults() { self.0.subgraphs[slot].quiet = 1; }
    }
    pub fn style(&self, slot: usize) -> u32 {
        self.0.subgraphs[slot].style
    }
    /// Draws a subgraph a number of bars further right.
    pub fn shift(&self, slot: usize, bars: i32) {
        // SAFETY: as in `set_look`
        unsafe { (*(self.0 as *const _ as *mut AfStudyCtx)).subgraphs[slot].shift = bars }
    }
    /// Study whose values stand in open to close, 0 = the price graph.
    pub fn based_on(&self) -> i32 {
        self.0.based_on
    }
    /// Trading day of the last bar of the chart.
    pub fn last_day(&self) -> i32 {
        unsafe { *self.0.day.add(self.len() - 1) }
    }
    /// Output of subgraph `sg` (1-based) of study `id` on this chart.
    pub fn study(&self, id: i32, sg: i32) -> Option<&'static [f64]> {
        let p = unsafe { ((*self.0.host).study)(self.0 as *const _ as *mut _, id, sg - 1) };
        (!p.is_null()).then(|| unsafe { std::slice::from_raw_parts(p, self.len()) })
    }
    /// Array of another chart (0 = this one) matched to this chart's bars: 0 open, 1 high, 2 low, 3 close, 4 volume, 5 trades,
    /// 6 bid volume, 7 ask volume, 8 and 9 volume at rising and falling prices, 10 and 11 trades at the bid and the ask,
    /// and the highest and lowest inside the bar of 12 13 ask minus bid volume, 14 15 rising minus falling volume, 16 17 ask
    /// minus bid trades. 19: 1 when the last trade of the bar was at the bid, else 0. 1000 more: matched by the place from the end. 2000 more: the bar that opened closest in time. 3000 more:
    /// the same for 0 to 7 and the time (18), filled in only from the first bar of this calculation on.
    pub fn chart(&self, chart: i32, what: i32) -> Option<&'static [f64]> {
        self.chart_study(chart, 0, what - 99)
    }
    /// Subgraph `sg` (1-based) of study `id` on another chart, matched to this chart's bars.
    pub fn chart_study(&self, chart: i32, id: i32, sg: i32) -> Option<&'static [f64]> {
        let p = unsafe { ((*self.0.host).chart)(self.0 as *const _ as *mut _, chart, id, 99 + sg) };
        (!p.is_null()).then(|| unsafe { std::slice::from_raw_parts(p, self.len()) })
    }
    /// Volume at price of bar `i`, lowest price first.
    pub fn vap(&self, i: usize) -> &'static [AfLevel] {
        let mut p = std::ptr::null();
        let n = unsafe { ((*self.0.host).vap)(self.0 as *const _ as *mut _, i as i32, &mut p) };
        if n <= 0 || p.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(p, n as usize) } }
    }
    pub fn quote(&self) -> Option<AfQuote> {
        let mut q = AfQuote::default();
        (unsafe { ((*self.0.host).quote)(self.0 as *const _ as *mut _, &mut q) } != 0).then_some(q)
    }
    fn list<T>(&self, f: impl FnOnce(&AfHost, *mut AfStudyCtx, *mut *const T) -> i32) -> &'static [T] {
        let mut p = std::ptr::null();
        let n = f(unsafe { &*self.0.host }, self.0 as *const _ as *mut _, &mut p);
        if n <= 0 || p.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(p, n as usize) } }
    }
    /// Levels of the book now, best price first: bids, or asks.
    pub fn depth(&self, asks: bool) -> &'static [AfDepth] {
        self.list(|h, c, p| unsafe { (h.depth)(c, asks as i32, p) })
    }
    /// Time and sales, newest last.
    pub fn trades(&self) -> &'static [AfTrade] {
        self.list(|h, c, p| unsafe { (h.trades)(c, p) })
    }
    pub fn fills(&self) -> &'static [AfFill] {
        self.list(|h, c, p| unsafe { (h.fills)(c, p) })
    }
    pub fn charts(&self) -> &'static [i32] {
        self.list(|h, c, p| unsafe { (h.charts)(c, p) })
    }
    pub fn position(&self) -> Option<AfPosition> {
        let mut q = AfPosition::default();
        (unsafe { ((*self.0.host).position)(self.0 as *const _ as *mut _, &mut q) } != 0).then_some(q)
    }
    /// Symbol of a chart (id 0), name of a study (sg -1) or of its subgraph (0-based); chart 0 = this one.
    pub fn name(&self, chart: i32, id: i32, sg: i32) -> Option<String> {
        let p = unsafe { ((*self.0.host).name)(self.0 as *const _ as *mut _, chart, id, sg) };
        (!p.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }
    /// Asks the program for something: AF_ASK_*.
    pub fn ask(&self, what: i32, arg: f64) {
        unsafe { ((*self.0.host).ask)(self.0 as *const _ as *mut _, what, arg) }
    }
    /// Sends an order in the symbol the chart trades; false when automatic trading is off. Always simulated.
    pub fn order(&self, o: AfOrder) -> bool {
        unsafe { ((*self.0.host).order)(self.0 as *const _ as *mut _, &o) != 0 }
    }
    /// Adds an entry to the shortcut menu of the chart; add all of them at each calculation of the last bar.
    pub fn menu(&self, id: i32, text: &str) {
        let c = CString::new(text).unwrap_or_default();
        unsafe { ((*self.0.host).menu)(self.0 as *const _ as *mut _, id, c.as_ptr()) }
    }
    /// Menu entry that was chosen just now, and the price under the mouse.
    pub fn event(&self) -> Option<(i32, f64)> {
        (self.0.event != 0).then_some((self.0.event, self.0.event_price))
    }
    /// The alert condition the user gave this study, at bar `i`; None when there is none.
    pub fn condition(&self, i: usize) -> Option<bool> {
        match unsafe { ((*self.0.host).condition)(self.0 as *const _ as *mut _, i as i32) } { 0 => Some(false), 1 => Some(true), _ => None }
    }
    /// Start and end of the day session in seconds of the day.
    pub fn session(&self) -> (i32, i32) {
        (self.0.session[0], self.0.session[1])
    }
    pub fn evening(&self) -> Option<(i32, i32)> {
        (self.0.session[2] >= 0).then_some((self.0.session[2], self.0.session[3]))
    }
    /// Clock of the data service, unix ns.
    pub fn now(&self) -> i64 {
        self.0.now
    }
    /// Place in the list of bar period types (0 time, 1 volume, 2 trades, 3 range ...) and the numbers of its setting.
    pub fn bar_type(&self) -> (i32, [f64; 4]) {
        (self.0.bar_type, self.0.bar_param)
    }
    /// Open and close of the brick of a Renko bar, or first and last box of a Point and Figure column, in price; None for
    /// other bars.
    pub fn brick(&self, i: usize) -> Option<(f64, f64)> {
        if self.0.brick.is_null() || i >= self.0.array_size as usize { return None; }
        // SAFETY: two numbers for each bar, as long as the call lasts
        let (o, c) = unsafe { (*self.0.brick.add(i * 2), *self.0.brick.add(i * 2 + 1)) };
        Some((o as f64 * self.0.tick_size, c as f64 * self.0.tick_size))
    }
    pub fn set_style(&self, slot: usize, style: u32) {
        // SAFETY: as in `set_look`
        unsafe { (*(self.0 as *const _ as *mut AfStudyCtx)).subgraphs[slot].style = style }
    }
    /// Changes the look of a subgraph; the program keeps it as if the user had set it.
    pub fn set_look(&self, slot: usize, from: usize) {
        // SAFETY: the context belongs to this call; the subgraph array is plain numbers
        let s = unsafe { &mut (*(self.0 as *const _ as *mut AfStudyCtx)).subgraphs };
        let f = (s[from].style, s[from].color, s[from].color2, s[from].width);
        (s[slot].style, s[slot].color, s[slot].color2, s[slot].width) = f;
    }
    pub fn draw(&self, d: AfDraw, text: &str) {
        let c = CString::new(text).unwrap_or_default();
        unsafe { ((*self.0.host).draw)(self.0 as *const _ as *mut _, &AfDraw { text: c.as_ptr(), ..d }) }
    }
    /// Text at a bar and price. `align`: 0 left, 1 centre, 2 right; +4 below the price, +8 above it, +64 evades the texts before it.
    pub fn text(&self, id: i32, bar: usize, y: f64, text: &str, color: u32, size: u32, align: u32) {
        self.draw(AfDraw { id, kind: AF_TEXT, bar1: bar as i32, bar2: 0, y1: y, y2: 0.0, color, background: u32::MAX, width: size, align, ..Default::default() }, text);
    }
    /// Text at a fixed place, in percent of the region from the left and the bottom.
    pub fn text_fixed(&self, id: i32, x: i32, y: f64, text: &str, color: u32, size: u32) {
        self.draw(AfDraw { id, kind: AF_TEXT_FIXED, bar1: x, bar2: 0, y1: y, y2: 0.0, color, background: u32::MAX, width: size, align: 0, ..Default::default() }, text);
    }
    /// Text at a bar, `y` percent of the region from the bottom.
    pub fn text_bar(&self, id: i32, bar: usize, y: f64, text: &str, color: u32, size: u32, align: u32) {
        self.draw(AfDraw { id, kind: AF_TEXT_BAR, bar1: bar as i32, bar2: 0, y1: y, y2: 0.0, color, background: u32::MAX, width: size, align, ..Default::default() }, text);
    }
    pub fn line(&self, id: i32, a: (usize, f64), b: (usize, f64), color: u32, width: u32, extend: bool) {
        self.draw(AfDraw { id, kind: if extend { AF_RAY } else { AF_LINE }, bar1: a.0 as i32, bar2: b.0 as i32, y1: a.1, y2: b.1, color, background: u32::MAX, width, align: 0, ..Default::default() }, "");
    }
    /// Current value of input `slot` (use after declaring).
    pub fn input(&self, slot: usize) -> f64 {
        self.0.inputs[slot].value
    }

    /// Declares a subgraph with a draw style given by its number in `DRAW_STYLES`.
    pub fn subgraph_style(&mut self, slot: usize, name: &str, style: u32, color: u32, color2: u32, width: u32) {
        self.subgraph(slot, name, Draw::Line, color, width);
        if self.set_defaults() { let s = &mut self.0.subgraphs[slot]; (s.style, s.color2, s.plain) = (style, color2, 1); }
    }

    /// Declare subgraph `slot` (only in `set_defaults`).
    pub fn subgraph(&mut self, slot: usize, name: &str, draw: Draw, color: u32, width: u32) {
        if !self.set_defaults() {
            return;
        }
        let c = &mut *self.0;
        c.subgraphs[slot].style = draw as u32;
        c.subgraphs[slot].color = color;
        c.subgraphs[slot].width = width;
        copy_name(&mut c.subgraphs[slot].name, name);
        c.num_subgraphs = c.num_subgraphs.max(slot as u32 + 1);
    }
    /// Output array of subgraph `slot`, `len()` long. Undefined bars hold NaN.
    pub fn sg(&mut self, slot: usize) -> &mut [f64] {
        let (p, n) = (self.0.subgraphs[slot].data, self.len());
        assert!(!p.is_null(), "subgraph {slot} not declared");
        unsafe { std::slice::from_raw_parts_mut(p, n) }
    }
    /// Scratch array `k` of subgraph `slot`, kept between calls, zero at start.
    pub fn extra(&mut self, slot: usize, k: usize) -> &mut [f64] {
        self.ex(slot, k)
    }
    /// Eight numbers of the study that also outlast a full calculation.
    pub fn keep(&self) -> &'static mut [f64] {
        // SAFETY: the context lives as long as the study; one call works on it at a time
        unsafe { std::slice::from_raw_parts_mut((*(self.0 as *const _ as *mut AfStudyCtx)).persist.as_mut_ptr().add(AF_MAX_PERSIST - 8), 8) }
    }
    pub fn persist(&self, slot: usize) -> f64 {
        self.0.persist[slot]
    }
    pub fn set_persist(&mut self, slot: usize, v: f64) {
        self.0.persist[slot] = v;
    }

    pub fn alert(&self, msg: &str, priority: i32) {
        if let Ok(c) = CString::new(msg) {
            unsafe { ((*self.0.host).alert)(self.0 as *const _ as *mut _, c.as_ptr(), priority) }
        }
    }
    pub fn log(&self, msg: &str) {
        if let Ok(c) = CString::new(msg) {
            unsafe { ((*self.0.host).log)(c.as_ptr()) }
        }
    }
    /// Declare what the study adds to the chart (`AF_DECL_*` bits), only in `set_defaults`.
    pub fn declare(&mut self, flags: u32) {
        if self.set_defaults() {
            self.0.decl_flags |= flags;
        }
    }
    /// End of bar `i`: the next bar's open, or one bar length after the last bar's open.
    pub fn bar_end(&self, i: usize) -> i64 {
        let n = self.len();
        if i + 1 < n {
            unsafe { *self.0.datetime.add(i + 1) }
        } else if i > 0 {
            let t = unsafe { (*self.0.datetime.add(i), *self.0.datetime.add(i - 1)) };
            t.0 + (t.0 - t.1)
        } else {
            self.datetime(i) + 60_000_000_000
        }
    }
    /// Liquidity summary for bar `i` (needs a host with the heatmap API and recorded depth). None when unavailable.
    pub fn heat_bar(&self, i: usize, levels: i32) -> Option<AfHeatBar> {
        let (t0, t1) = (self.datetime(i), self.bar_end(i));
        let host = self.0.host;
        if host.is_null() || (unsafe { (*host).size } as usize) < std::mem::size_of::<AfHost>() {
            return None;
        }
        let mut out = AfHeatBar::default();
        let ok = unsafe { ((*host).heat_bar)(self.0 as *const _ as *mut _, t0, t1, levels, &mut out) };
        (ok != 0).then_some(out)
    }
    /// Mark the study failed: the host stops calling it and shows `msg`.
    pub fn fail(&mut self, msg: &str) {
        self.0.failed = 1;
        copy_name(&mut self.0.error, msg);
    }
}

/// Used by `export_studies!`: runs `f` and turns a panic into a failed study instead of unwinding across the C boundary.
pub fn run_guarded(sc: *mut AfStudyCtx, f: impl FnOnce(&mut Ctx)) {
    let ctx = unsafe { &mut *sc };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut Ctx(unsafe { &mut *sc }))));
    if ctx.flags & AF_FLAG_SET_DEFAULTS != 0 { ctx.decl_flags |= sys::AF_DECL_ASKS; }
    if let Err(e) = r {
        let msg = e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into());
        ctx.failed = 1;
        copy_name(&mut ctx.error, &msg);
    }
}

pub struct DefTable<const N: usize>(pub [AfStudyDef; N]);
// The table only holds pointers to 'static literals and fn pointers.
unsafe impl<const N: usize> Sync for DefTable<N> {}

pub static HOST: AtomicPtr<AfHost> = AtomicPtr::new(std::ptr::null_mut());
pub fn host_init(h: *const AfHost) {
    HOST.store(h as *mut AfHost, Ordering::Release);
}

/// `export_studies! { ("acme.my_ma", "My MA", 1, my_ma_fn), ... }` where `my_ma_fn: fn(&mut Ctx)`.
#[macro_export]
macro_rules! export_studies {
    ($(($id:literal, $name:literal, $ver:expr, $f:path)),+ $(,)?) => {
        static __AF_DEFS: $crate::DefTable<{ [$($id),+].len() }> = $crate::DefTable([$(
            $crate::AfStudyDef {
                id: concat!($id, "\0").as_ptr() as *const ::std::os::raw::c_char,
                name: concat!($name, "\0").as_ptr() as *const ::std::os::raw::c_char,
                version: $ver,
                run: {
                    extern "C" fn tramp(sc: *mut $crate::AfStudyCtx) { $crate::run_guarded(sc, $f) }
                    tramp
                },
            }
        ),+]);
        #[no_mangle]
        pub extern "C" fn af_abi_version() -> u32 { $crate::AF_ABI_VERSION }
        #[no_mangle]
        pub extern "C" fn af_studies(count: *mut u32) -> *const $crate::AfStudyDef {
            unsafe { *count = __AF_DEFS.0.len() as u32 };
            __AF_DEFS.0.as_ptr()
        }
        #[no_mangle]
        pub extern "C" fn af_plugin_init(host: *const $crate::AfHost) { $crate::host_init(host) }
    };
}
