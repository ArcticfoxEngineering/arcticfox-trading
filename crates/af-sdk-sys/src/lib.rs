#![allow(non_camel_case_types)]
use std::os::raw::{c_char, c_void};

pub const AF_ABI_MAJOR: u32 = 3;
pub const AF_ABI_MINOR: u32 = 2;
pub const AF_ABI_VERSION: u32 = (AF_ABI_MAJOR << 16) | AF_ABI_MINOR;

pub const AF_MAX_INPUTS: usize = 64;
pub const AF_MAX_SUBGRAPHS: usize = 68;
pub const AF_MAX_EXTRA: usize = 6;
pub const AF_AHEAD: usize = 200;
pub const AF_MAX_PERSIST: usize = 32;
pub const AF_NAME_LEN: usize = 80;
pub const AF_ERR_LEN: usize = 128;

pub const AF_FLAG_SET_DEFAULTS: u32 = 1;
pub const AF_FLAG_FULL_RECALC: u32 = 2;
pub const AF_FLAG_LAST_BAR: u32 = 4;

pub const AF_INPUT_INT: u32 = 1;
pub const AF_INPUT_FLOAT: u32 = 2;
pub const AF_INPUT_BOOL: u32 = 3;
pub const AF_INPUT_COLOR: u32 = 4;
pub const AF_INPUT_LIST: u32 = 5;
pub const AF_INPUT_TIME: u32 = 6;
pub const AF_INPUT_DATE: u32 = 7;
pub const AF_INPUT_STUDY: u32 = 8;
pub const AF_INPUT_SUBGRAPH: u32 = 9;
pub const AF_INPUT_CHART: u32 = 10;
pub const AF_INPUT_TEXT: u32 = 11;

pub const DRAW_STYLES: [&str; 105] = [
    "Line", "Bar", "Point", "Dash", "Hidden", "Ignore", "Stair Step", "Square", "Star", "Plus", "Arrow Up", "Arrow Down", "Arrow Left", "Arrow Right",
    "Fill Top", "Fill Bottom", "Fill Rectangle Top", "Fill Rectangle Bottom", "Color Bar", "Box Top", "Box Bottom", "Color Bar Hollow", "Color Bar Candle Fill",
    "Custom Text", "Bar Top", "Bar Bottom", "Line - Skip Zeros", "Transparent Fill Top", "Transparent Fill Bottom", "Text", "Point On Low", "Point On High",
    "Triangle Up", "Triangle Down", "Transparent Fill Rectangle Top", "Transparent Fill Rectangle Bottom", "Background", "Diamond", "Left Price Bar Dash",
    "Right Price Bar Dash", "Triangle Left", "Triangle Right", "Triangle Right Offset", "Triangle Right Offset for Candlestick", "Candlestick Body Open",
    "Candlestick Body Close", "Fill To Zero", "Transparent Fill To Zero", "Square Offset Left", "Square Offset Left for Candlestick", "Value On High",
    "Value On Low", "Value of Subgraph", "Subgraph Name and Value Labels Only", "Line at Last Bar to Edge", "Fill Rectangle to Zero",
    "Transparent Fill Rectangle to Zero", "X", "Custom Value at Y", "Transparent Bar Top", "Transparent Bar Bottom", "Left Offset Box Top",
    "Left Offset Box Bottom", "Right Offset Box Top", "Right Offset Box Bottom", "Horizontal Profile", "Horizontal Profile Hollow", "Square Offset Right",
    "Square Offset Right for Candlestick", "Transparent Circle", "Circle Hollow", "Transparent Circle Variable Size", "Circle Hollow Variable Size",
    "Point Variable Size", "Line Extend to Edge", "Background Transparent", "Custom Value at Y with Border", "Left Side Tick Size Rectangle",
    "Right Side Tick Size Rectangle", "Line at Last Bar to Left Side", "Transparent Text", "Text With Background", "Transparent Custom Value at Y",
    "Left Offset Box Top for Candlestick", "Left Offset Box Bottom for Candlestick", "Color Background at Price", "Right Offset Box Top for Candlestick",
    "Right Offset Box Bottom for Candlestick", "Line at Last Bar Left to Right", "Box Top Center", "Box Bottom Center", "Point Variable Size with Border",
    "Line From End of Chart Left to Right", "Transparent Square Offset Left for Candlestick", "Transparent Square Offset Right for Candlestick",
    "Transparent Left Side Tick Size Rectangle", "Transparent Right Side Tick Size Rectangle", "Transparent Circle Variable Size With Border",
    "Left Side Tick Size Rectangle Outline", "Right Side Tick Size Rectangle Outline", "Custom Value at Y Left Aligned", "Custom Value at Y Right Aligned",
    "Stair Step To Edge", "Transparent Custom Value at Y Left Aligned", "Transparent Custom Value at Y Right Aligned",
];
pub const AF_DRAW_LINE: u32 = 0;
pub const AF_DRAW_BAR: u32 = 1;
pub const AF_DRAW_POINT: u32 = 2;
pub const AF_DRAW_DASH: u32 = 3;
pub const AF_DRAW_HIDDEN: u32 = 4;
pub const AF_DRAW_IGNORE: u32 = 5;
pub const AF_DRAW_STAIR: u32 = 6;
pub const AF_DRAW_ARROW_UP: u32 = 10;
pub const AF_DRAW_ARROW_DOWN: u32 = 11;
pub const AF_DRAW_FILL_TOP: u32 = 27;
pub const AF_DRAW_FILL_BOTTOM: u32 = 28;
pub const AF_DRAW_COLOR_BAR: u32 = 18;
pub const AF_DRAW_BACKGROUND: u32 = 75;
pub const AF_DRAW_LINE_SKIP_ZEROS: u32 = 26;

pub const AF_DECL_HEATMAP_LAYER: u32 = 1;
pub const AF_DECL_BUBBLE_LAYER: u32 = 2;
pub const AF_DECL_SEPARATE_PANE: u32 = 4;
pub const AF_DECL_UNDERNEATH: u32 = 8;
pub const AF_DECL_MAIN_PRICE: u32 = 16;
pub const AF_DECL_BARS: u32 = 32;
pub const AF_DECL_CLOCK: u32 = 64;
pub const AF_DECL_ASKS: u32 = 128;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AfInput {
    pub name: [c_char; AF_NAME_LEN],
    pub kind: u32,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub choices: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AfSubgraph {
    pub name: [c_char; AF_NAME_LEN],
    pub style: u32,
    pub color: u32,
    pub color2: u32,
    pub width: u32,
    pub line_style: u32,
    pub shift: i32,
    pub plain: u32,
    pub quiet: u32,
    pub auto_color: u32,
    pub ahead: i32,
    pub data: *mut f64,
    pub colors: *mut u32,
    pub extra: [*mut f64; AF_MAX_EXTRA],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct AfLevel {
    pub px: i32,
    pub bid: u32,
    pub ask: u32,
    pub trades: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AfQuote {
    pub bid: f64,
    pub ask: f64,
    pub bid_size: f64,
    pub ask_size: f64,
    pub last: f64,
    pub last_size: f64,
    pub time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub prev_close: f64,
    pub volume: f64,
    pub bid_total: f64,
    pub ask_total: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct AfDepth {
    pub price: f64,
    pub size: f64,
    pub change: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct AfTrade {
    pub time: i64,
    pub price: f64,
    pub qty: f64,
    pub bid: f64,
    pub ask: f64,
    pub bid_size: f64,
    pub ask_size: f64,
    pub bid_total: f64,
    pub ask_total: f64,
    pub side: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct AfPosition {
    pub qty: f64,
    pub price: f64,
    pub open_pl: f64,
    pub closed_pl: f64,
    pub working: i32,
    pub order_qty: f64,
    pub account_pl: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct AfFill {
    pub time: i64,
    pub price: f64,
    pub qty: f64,
}

pub const AF_CLEAR: u32 = 0;
pub const AF_TEXT: u32 = 1;
pub const AF_LINE: u32 = 2;
pub const AF_RAY: u32 = 3;
pub const AF_RECT: u32 = 4;
pub const AF_TEXT_FIXED: u32 = 5;
pub const AF_TEXT_BAR: u32 = 6;
pub const AF_TRIANGLE: u32 = 7;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AfDraw {
    pub id: i32,
    pub kind: u32,
    pub bar1: i32,
    pub bar2: i32,
    pub y1: f64,
    pub y2: f64,
    pub color: u32,
    pub background: u32,
    pub width: u32,
    pub align: u32,
    pub text: *const c_char,
    pub bar3: i32,
    pub y3: f64,
}
impl Default for AfDraw {
    fn default() -> Self {
        AfDraw { id: 0, kind: AF_CLEAR, bar1: 0, bar2: 0, y1: 0.0, y2: 0.0, color: 0, background: u32::MAX, width: 1, align: 0, text: std::ptr::null(), bar3: 0, y3: 0.0 }
    }
}

#[repr(C)]
pub struct AfHost {
    pub size: u32,
    pub abi_version: u32,
    pub alert: unsafe extern "C" fn(ctx: *mut AfStudyCtx, msg: *const c_char, priority: i32),
    pub log: unsafe extern "C" fn(msg: *const c_char),
    pub heat_bar: unsafe extern "C" fn(ctx: *mut AfStudyCtx, t0: i64, t1: i64, levels: i32, out: *mut AfHeatBar) -> i32,
    pub study: unsafe extern "C" fn(ctx: *mut AfStudyCtx, id: i32, sg: i32) -> *const f64,
    pub chart: unsafe extern "C" fn(ctx: *mut AfStudyCtx, chart: i32, id: i32, what: i32) -> *const f64,
    pub vap: unsafe extern "C" fn(ctx: *mut AfStudyCtx, bar: i32, out: *mut *const AfLevel) -> i32,
    pub quote: unsafe extern "C" fn(ctx: *mut AfStudyCtx, out: *mut AfQuote) -> i32,
    pub draw: unsafe extern "C" fn(ctx: *mut AfStudyCtx, d: *const AfDraw),
    pub depth: unsafe extern "C" fn(ctx: *mut AfStudyCtx, side: i32, out: *mut *const AfDepth) -> i32,
    pub trades: unsafe extern "C" fn(ctx: *mut AfStudyCtx, out: *mut *const AfTrade) -> i32,
    pub position: unsafe extern "C" fn(ctx: *mut AfStudyCtx, out: *mut AfPosition) -> i32,
    pub fills: unsafe extern "C" fn(ctx: *mut AfStudyCtx, out: *mut *const AfFill) -> i32,
    pub charts: unsafe extern "C" fn(ctx: *mut AfStudyCtx, out: *mut *const i32) -> i32,
    pub name: unsafe extern "C" fn(ctx: *mut AfStudyCtx, chart: i32, id: i32, sg: i32) -> *const c_char,
    pub ask: unsafe extern "C" fn(ctx: *mut AfStudyCtx, what: i32, arg: f64),
    pub order: unsafe extern "C" fn(ctx: *mut AfStudyCtx, o: *const AfOrder) -> i32,
    pub menu: unsafe extern "C" fn(ctx: *mut AfStudyCtx, id: i32, text: *const c_char),
    pub condition: unsafe extern "C" fn(ctx: *mut AfStudyCtx, bar: i32) -> i32,
    pub array: unsafe extern "C" fn(ctx: *mut AfStudyCtx, slot: i32, k: i32) -> *mut c_void,
}
pub const AF_ORDER_MOVE: i32 = 3;
pub const AF_ORDER_ENTER: i32 = 0;
pub const AF_ORDER_FLATTEN: i32 = 1;
pub const AF_ORDER_CANCEL: i32 = 2;
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct AfOrder {
    pub action: i32,
    pub kind: i32,
    pub qty: f64,
    pub price: f64,
    pub limit: f64,
    pub target: f64,
    pub stop: f64,
}
pub const AF_ASK_RECALC: i32 = 1;
pub const AF_ASK_CLOSE_CHART: i32 = 2;
pub const AF_ASK_CLOSE_BOOK: i32 = 3;
pub const AF_ASK_SCALE_AUTO: i32 = 4;
pub const AF_ASK_EVENING: i32 = 5;
pub const AF_ASK_PROFILE_NOW: i32 = 6;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AfHeatBar {
    pub bid_wall_px: f64,
    pub bid_wall_qty: f64,
    pub bid_wall_age_ms: f64,
    pub ask_wall_px: f64,
    pub ask_wall_qty: f64,
    pub ask_wall_age_ms: f64,
    pub imbalance: f64,
    pub appeared_bid: u32,
    pub appeared_ask: u32,
    pub pulled_bid: u32,
    pub pulled_ask: u32,
    pub filled_bid: u32,
    pub filled_ask: u32,
    pub absorbed_bid: u32,
    pub absorbed_ask: u32,
    pub bid_max: f64,
    pub ask_max: f64,
}

#[repr(C)]
pub struct AfStudyCtx {
    pub size: u32,
    pub flags: u32,
    pub index: i32,
    pub array_size: i32,
    pub update_start: i32,
    pub tick_size: f64,
    pub open: *const f64,
    pub high: *const f64,
    pub low: *const f64,
    pub close: *const f64,
    pub volume: *const f64,
    pub num_trades: *const f64,
    pub bid_volume: *const f64,
    pub ask_volume: *const f64,
    pub datetime: *const i64,
    pub day: *const i32,
    pub time: *const i32,
    pub point_value: f64,
    pub bar_seconds: i32,
    pub chart_number: i32,
    pub num_inputs: u32,
    pub num_subgraphs: u32,
    pub inputs: [AfInput; AF_MAX_INPUTS],
    pub subgraphs: [AfSubgraph; AF_MAX_SUBGRAPHS],
    pub persist: [f64; AF_MAX_PERSIST],
    pub persist_ptr: [*mut c_void; AF_MAX_PERSIST],
    pub host: *const AfHost,
    pub host_private: *mut c_void,
    pub failed: u32,
    pub error: [c_char; AF_ERR_LEN],
    pub decl_flags: u32,
    pub session: [i32; 4],
    pub bar_type: i32,
    pub bar_param: [f64; 4],
    pub now: i64,
    pub based_on: i32,
    pub event: i32,
    pub event_price: f64,
    pub brick: *const i64,
}

#[repr(C)]
pub struct AfStudyDef {
    pub id: *const c_char,
    pub name: *const c_char,
    pub version: u32,
    pub run: extern "C" fn(sc: *mut AfStudyCtx),
}

pub type AfAbiVersionFn = unsafe extern "C" fn() -> u32;
pub type AfStudiesFn = unsafe extern "C" fn(count: *mut u32) -> *const AfStudyDef;
pub type AfPluginInitFn = unsafe extern "C" fn(host: *const AfHost);

pub fn abi_compatible(plugin: u32, host: u32) -> bool {
    plugin >> 16 == host >> 16 && (plugin & 0xFFFF) <= (host & 0xFFFF)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn abi_rules() {
        assert!(abi_compatible(AF_ABI_VERSION, AF_ABI_VERSION));
        assert!(abi_compatible(1 << 16, (1 << 16) | 2));
        assert!(!abi_compatible((1 << 16) | 3, (1 << 16) | 2));
        assert!(!abi_compatible(2 << 16, 1 << 16));
    }
}

pub fn value_area(w: &[f64], pct: f64, pair: bool) -> Option<(usize, usize, usize)> {
    let total: f64 = w.iter().sum();
    let max = w.iter().cloned().fold(0.0, f64::max);
    if max <= 0.0 { return None; }
    let mid = w.iter().filter(|x| **x != 0.0).count() as i64 - 1;
    let (_, poc) = (0..w.len()).filter(|&i| w[i] != 0.0).enumerate().filter(|&(_, i)| w[i] == max).min_by_key(|&(k, _)| ((2 * k as i64 - mid).abs(), std::cmp::Reverse(k)))?;
    let (mut lo, mut hi, mut acc) = (poc, poc, w[poc]);
    let n = if pair { 2 } else { 1 };
    let want = (total as f32 * pct as f32).round() as f64;
    let next = |ks: &mut dyn Iterator<Item = usize>| ks.filter(|&k| w[k] != 0.0).take(n).fold(None, |a: Option<(usize, f64)>, k| Some((k, a.map_or(0.0, |a| a.1) + w[k])));
    while acc < want {
        let (up, dn) = (next(&mut (hi + 1..w.len())), next(&mut (0..lo).rev()));
        if up.is_none() && dn.is_none() { break; }
        let (u, d) = (up.map_or(f64::MIN, |x| x.1), dn.map_or(f64::MIN, |x| x.1));
        if let Some((k, q)) = up.filter(|_| u >= d) { (hi, acc) = (k, acc + q); }
        if let Some((k, q)) = dn.filter(|_| d >= u) { (lo, acc) = (k, acc + q); }
    }
    Some((poc, lo, hi))
}
