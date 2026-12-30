use af_chart::bars::{Opts, Period};
use af_chart::time::Session;
use af_core::Nanos;
use af_ui::{Rgb, THEME};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SERVICES: [&str; 5] = ["No Service    [data]", "Rithmic Trading    [trading]", "DTC Service    [trading]", "Simulated Data    [data]", "Free Exchanges    [data]"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Service {
    pub service: usize,
    pub rithmic_system: String,
    pub rithmic_gateway: String,
    pub rithmic_user: String,
    pub rithmic_pass: String,
    pub dtc_host: String,
    pub dtc_port: f64,
    pub dtc_user: String,
    pub dtc_pass: String,
    pub free: bool,
    pub ice: bool,
}
impl Default for Service {
    fn default() -> Self {
        Service { service: 1, rithmic_system: "Rithmic Paper Trading".into(), rithmic_gateway: "Default".into(), rithmic_user: String::new(), rithmic_pass: String::new(), dtc_host: "127.0.0.1".into(), dtc_port: 11099.0, dtc_user: String::new(), dtc_pass: String::new(), free: true, ice: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Gfx {
    pub background: Rgb,
    pub grid: Rgb,
    pub text: Rgb,
    pub up: Rgb,
    pub down: Rgb,
    pub up_fill: Rgb,
    pub down_fill: Rgb,
    pub line: Rgb,
    pub bid: Rgb,
    pub ask: Rgb,
    pub buy: Rgb,
    pub sell: Rgb,
    pub border: Rgb,
    pub glow: bool,
    pub font_size: f64,
    #[serde(default)]
    pub rev: u8,
    pub veil: BTreeMap<String, Veil>,
    pub pens: BTreeMap<String, Pen>,
    pub fonts: Fonts,
    pub line_width: f64,
    pub shape: Shape,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Shape {
    pub candle: f64,
    pub ohlc: f64,
    pub volume: f64,
    pub wick_fill: bool,
    pub ohlc_prev: bool,
    pub quotes_end: bool,
    pub underline: bool,
}
impl Shape {
    pub fn width(&self, ty: usize, now: f32) -> f32 {
        let pct = match ty { 0 | 6 | 7 => self.ohlc, 1..=3 | 13 | 14 | 17 | 18 => self.candle, _ => 0.0 };
        if pct > 0.0 { pct as f32 / 100.0 * now / Look::default().width } else { now }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Pen {
    pub color: Option<Rgb>,
    pub width: f64,
    pub line: usize,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Face {
    pub face: usize,
    pub size: f64,
    pub bold: bool,
}
impl Face {
    pub fn on(&self, usual: af_ui::Font, s: f32) -> af_ui::Font {
        af_ui::Font {
            face: self.face.checked_sub(1).and_then(|k| crate::tools::FACES.get(k)).copied().unwrap_or(usual.face),
            px: if self.size > 0.0 { (self.size.clamp(6.0, 40.0) as f32 * s) as i32 } else { usual.px },
            weight: if self.bold { 700 } else { usual.weight },
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Fonts {
    pub header: Face,
    pub names: Face,
    pub scale: Face,
    pub dom: Face,
    pub orders: Face,
    pub values: Face,
    pub tool: Face,
    pub tns: Face,
    pub depth: Face,
    pub summary: Face,
}
pub const PENS: &[(&str, &str, (&str, &str, f32), bool)] = &[
    ("", "Grid and Scales", ("", "", 0.0), false),
    ("grid_v", "Chart Grid - Vertical", ("grid", "", 0.0), true),
    ("grid_h", "Chart Grid - Horizontal", ("grid", "", 0.0), true),
    ("grid2", "Chart Grid Secondary (New Day, Month, Year)", ("grid", "text", 0.18), true),
    ("scale_text", "Scale Text", ("text", "", 0.0), false),
    ("scale_lines", "Scale Marks", ("border", "", 0.0), false),
    ("dates", "Highlighted Dates On The Time Scale", ("*accent", "", 0.0), false),
    ("region", "Region Dividing Lines", ("border", "", 0.0), true),
    ("scroll_back", "Scroll Not End Color", ("*faint", "", 0.0), false),
    ("scroll_end", "Scroll End Color", ("scroll_back", "", 0.0), false),
    ("rollover", "Contract Rollover Line", ("*accent2", "", 0.0), true),
    ("", "Prices", ("", "", 0.0), false),
    ("last_line", "Last Trade Price Line (Usual: The Box)", ("last_up", "", 0.0), true),
    ("last_up", "Last Trade Price Box - Rising Bar", ("up", "", 0.0), false),
    ("last_down", "Last Trade Price Box - Falling Bar", ("down", "", 0.0), false),
    ("last_text", "Last Trade Price Box Foreground", ("background", "", 0.0), false),
    ("last_edge", "Last Trade Price Box Outline", ("none", "", 0.0), false),
    ("bid_line", "Bid Line", ("bid", "", 0.0), true),
    ("ask_line", "Ask Line", ("ask", "", 0.0), true),
    ("average", "Bid Ask Average Line", ("*warn", "", 0.0), true),
    ("", "Chart Header and Names", ("", "", 0.0), false),
    ("head_name", "Chart Header Symbol", ("*accent", "", 0.0), false),
    ("head_text", "Chart Header Text", ("text", "", 0.0), false),
    ("head_up", "Chart Header Last Price - Rising Bar", ("up", "", 0.0), false),
    ("head_down", "Chart Header Last Price - Falling Bar", ("down", "", 0.0), false),
    ("net_up", "Net Change Up", ("background", "up", 0.75), false),
    ("net_down", "Net Change Down", ("background", "down", 0.75), false),
    ("names", "Indicator Names", ("*dim", "", 0.0), false),
    ("", "Bars", ("", "", 0.0), false),
    ("ohlc_up", "Bar High-Low Up", ("up", "", 0.0), false),
    ("ohlc_down", "Bar High-Low Down", ("down", "", 0.0), false),
    ("bar_open", "Bar Open (Usual: As High-Low)", ("ohlc_up", "", 0.0), false),
    ("bar_close", "Bar Close (Usual: As High-Low)", ("ohlc_up", "", 0.0), false),
    ("vol_bid", "Bid Ask Bar: Bid Volume", ("down", "", 0.0), false),
    ("vol_ask", "Bid Ask Bar: Ask Volume", ("up", "", 0.0), false),
    ("", "Chart Values", ("", "", 0.0), false),
    ("cross", "Chart Values: Crosshair", ("*dim", "", 0.0), true),
    ("cross_box", "Chart Values: Price and Time Boxes", ("*raised", "", 0.0), false),
    ("cross_text", "Chart Values: Price and Time Boxes Text", ("*text", "", 0.0), false),
    ("cross_edge", "Chart Values: Price Box Outline", ("*accent", "", 0.0), false),
    ("cross_far", "Global Cursor Of Another Chart", ("*accent2", "", 0.0), true),
    ("", "Chart Trading", ("", "", 0.0), false),
    ("order_text", "Chart Trading Order Line Text Color", ("background", "", 0.0), false),
    ("buy_limit", "Chart Trading Order Line Buy Limit", ("buy", "", 0.0), true),
    ("sell_limit", "Chart Trading Order Line Sell Limit", ("sell", "", 0.0), true),
    ("buy_stop", "Chart Trading Order Line Buy Stop", ("buy", "", 0.0), true),
    ("sell_stop", "Chart Trading Order Line Sell Stop", ("sell", "", 0.0), true),
    ("buy_target", "Chart Trading Order Line Buy Limit - Child", ("buy_limit", "", 0.0), true),
    ("sell_target", "Chart Trading Order Line Sell Limit - Child", ("sell_limit", "", 0.0), true),
    ("buy_exit", "Chart Trading Order Line Buy Stop - Child", ("buy_stop", "", 0.0), true),
    ("sell_exit", "Chart Trading Order Line Sell Stop - Child", ("sell_stop", "", 0.0), true),
    ("pos_up", "Chart Trading Position Line Long/Profit", ("up", "", 0.0), true),
    ("pos_down", "Chart Trading Position Line Short/Loss", ("down", "", 0.0), true),
    ("order_new", "Chart Trading Orders Being Inputted", ("*text", "", 0.0), true),
    ("order_link", "Chart Trading Order Association Lines", ("*dim", "", 0.0), true),
    ("fill_buy", "Chart Trading Order Fills - Buy Entry", ("buy", "", 0.0), false),
    ("fill_buy_exit", "Chart Trading Order Fills - Buy Exit", ("fill_buy", "", 0.0), false),
    ("fill_sell", "Chart Trading Order Fills - Sell Entry", ("sell", "", 0.0), false),
    ("fill_sell_exit", "Chart Trading Order Fills - Sell Exit", ("fill_sell", "", 0.0), false),
    ("fill_text", "Chart Trading Order Fills - Text Color", ("text", "", 0.0), false),
    ("fill_line", "Chart Trading Order Fills Entry/Exit Connecting Lines Primary", ("buy", "", 0.0), true),
    ("fill_line2", "Chart Trading Order Fills Entry/Exit Connecting Lines Secondary", ("sell", "", 0.0), true),
    ("mode_box", "Chart Trade Mode Box", ("down", "", 0.0), false),
    ("mode_box_sim", "Chart Trade Mode Box - Simulation", ("*accent", "", 0.0), false),
    ("", "DOM Graph and Chart DOM", ("", "", 0.0), false),
    ("graph_bid", "DOM Graph Bid Lines", ("bid", "", 0.0), false),
    ("graph_ask", "DOM Graph Ask Lines", ("ask", "", 0.0), false),
    ("dom_back", "Chart DOM Background", ("background", "text", 0.03), false),
    ("dom_lines", "Chart DOM Column Separator Lines", ("background", "border", 0.6), true),
    ("dom_bid", "Chart DOM Bid Depth Bars", ("bid", "", 0.0), false),
    ("dom_ask", "Chart DOM Ask Depth Bars", ("ask", "", 0.0), false),
    ("dom_bid_text", "Chart DOM Bid Depth Quantities", ("text", "", 0.0), false),
    ("dom_ask_text", "Chart DOM Ask Depth Quantities", ("text", "", 0.0), false),
    ("dom_bid_bar", "Chart DOM Current Traded Bid Volume Volume Bar", ("down", "", 0.0), false),
    ("dom_ask_bar", "Chart DOM Current Traded Ask Volume Volume Bar", ("up", "", 0.0), false),
    ("dom_bid_vol", "Chart DOM Current Traded Bid Volume", ("text", "", 0.0), false),
    ("dom_ask_vol", "Chart DOM Current Traded Ask Volume", ("text", "", 0.0), false),
    ("dom_recent_bid", "Chart DOM Recent Bid Volume", ("text", "", 0.0), false),
    ("dom_recent_ask", "Chart DOM Recent Ask Volume", ("text", "", 0.0), false),
    ("dom_recent_bid_back", "Chart DOM Last Traded Recent Bid Volume Background", ("down", "", 0.0), false),
    ("dom_recent_ask_back", "Chart DOM Last Traded Recent Ask Volume Background", ("up", "", 0.0), false),
    ("dom_recent_bid_last", "Chart DOM Last Traded Recent Bid Volume Text", ("text", "", 0.0), false),
    ("dom_recent_ask_last", "Chart DOM Last Traded Recent Ask Volume Text", ("text", "", 0.0), false),
    ("dom_recent_bid_best", "Chart DOM Recent Bid Best Bid Background", ("background", "bid", 0.25), false),
    ("dom_recent_ask_best", "Chart DOM Recent Ask Best Ask Background", ("background", "ask", 0.25), false),
    ("dom_recent_bid_same_back", "Chart DOM Recent Bid Same Price and Side Background Color", ("dom_recent_bid_back", "", 0.0), false),
    ("dom_recent_ask_same_back", "Chart DOM Recent Ask Same Price and Side Background Color", ("dom_recent_ask_back", "", 0.0), false),
    ("dom_recent_bid_same", "Chart DOM Recent Bid Same Price and Side Text Color", ("dom_recent_bid_last", "", 0.0), false),
    ("dom_recent_ask_same", "Chart DOM Recent Ask Same Price and Side Text Color", ("dom_recent_ask_last", "", 0.0), false),
    ("dom_recent_bid_bar", "Chart DOM Recent Bid Volume Volume Bar", ("down", "", 0.0), false),
    ("dom_recent_ask_bar", "Chart DOM Recent Ask Volume Volume Bar", ("up", "", 0.0), false),
    ("dom_pull_bid", "Chart DOM Bid Market Depth Pulling/Stacking", ("up", "", 0.0), false),
    ("dom_pull_bid_neg", "Chart DOM Bid Market Depth Pulling/Stacking Negative", ("down", "", 0.0), false),
    ("dom_pull_ask", "Chart DOM Ask Market Depth Pulling/Stacking", ("up", "", 0.0), false),
    ("dom_pull_ask_neg", "Chart DOM Ask Market Depth Pulling/Stacking Negative", ("down", "", 0.0), false),
    ("dom_pull_bid_bar", "Chart DOM Bid Market Depth Pulling/Stacking Volume Bar", ("bid", "", 0.0), false),
    ("dom_pull_ask_bar", "Chart DOM Ask Market Depth Pulling/Stacking Volume Bar", ("ask", "", 0.0), false),
    ("dom_high", "Chart DOM Daily High Line", ("up", "", 0.0), true),
    ("dom_low", "Chart DOM Daily Low Line", ("down", "", 0.0), true),
    ("dom_center", "Chart DOM Recenter Line", ("*accent", "", 0.0), true),
    ("dom_buy", "Chart DOM Buy Orders", ("buy", "", 0.0), false),
    ("dom_sell", "Chart DOM Sell Orders", ("sell", "", 0.0), false),
    ("dom_buy_text", "Chart DOM Buy Order Quantity Text", ("background", "", 0.0), false),
    ("dom_sell_text", "Chart DOM Sell Order Quantity Text", ("background", "", 0.0), false),
    ("dom_bid_sum", "Chart DOM Total/Percentage Text - Bid", ("bid", "", 0.0), false),
    ("dom_ask_sum", "Chart DOM Total/Percentage Text - Ask", ("ask", "", 0.0), false),
    ("dom_spread", "Chart DOM Spread Text", ("text", "", 0.0), false),
    ("", "Time and Sales", ("", "", 0.0), false),
    ("tns_bid_back", "Time and Sales: Bid Trades Background", ("*down", "", 0.0), false),
    ("tns_bid_text", "Time and Sales: Bid Trades Text", ("*down", "", 0.0), false),
    ("tns_below_back", "Time and Sales: Below Bid Trades Background", ("tns_bid_back", "", 0.0), false),
    ("tns_below_text", "Time and Sales: Below Bid Trades Text", ("tns_bid_text", "", 0.0), false),
    ("tns_ask_back", "Time and Sales: Ask Trades Background", ("*up", "", 0.0), false),
    ("tns_ask_text", "Time and Sales: Ask Trades Text", ("*up", "", 0.0), false),
    ("tns_above_back", "Time and Sales: Above Ask Trades Background", ("tns_ask_back", "", 0.0), false),
    ("tns_above_text", "Time and Sales: Above Ask Trades Text", ("tns_ask_text", "", 0.0), false),
];
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Veil {
    pub hide: bool,
    pub pct: f64,
}
impl Default for Gfx {
    fn default() -> Self {
        crate::look::built_in()[0].gfx.clone()
    }
}
impl Gfx {
    pub fn renew(&mut self) -> bool {
        if self.rev > 1 { return false; }
        self.rev = 2;
        let old = crate::look::built_in();
        for c in [&mut self.up, &mut self.up_fill] { if old.iter().any(|t| t.ui[12] == *c) { *c = crate::look::CANDLES.0; } }
        for c in [&mut self.down, &mut self.down_fill] { if *c == 0xa66bff || old.iter().any(|t| t.ui[13] == *c) { *c = crate::look::CANDLES.1; } }
        true
    }
    pub fn left(&self, key: &str) -> f32 {
        self.veil.get(key).map_or(1.0, |v| if v.hide { 0.0 } else { (1.0 - v.pct / 100.0).clamp(0.0, 1.0) as f32 })
    }
    pub fn shown(&self) -> Gfx {
        let mut g = self.clone();
        for (k, c) in [("grid", &mut g.grid), ("text", &mut g.text), ("line", &mut g.line), ("bid", &mut g.bid), ("ask", &mut g.ask), ("buy", &mut g.buy), ("sell", &mut g.sell), ("border", &mut g.border)] { *c = self.veiled(k, *c); }
        g
    }
    pub fn bars(&self) -> Gfx {
        let mut g = self.clone();
        for (k, c) in [("up", &mut g.up), ("down", &mut g.down), ("up_fill", &mut g.up_fill), ("down_fill", &mut g.down_fill)] { *c = self.veiled(k, *c); }
        g
    }
    pub fn keep(&mut self, old: Gfx, other: bool) {
        if self.veil.is_empty() { self.veil = old.veil; }
        if self.fonts == Fonts::default() { self.fonts = old.fonts; }
        if self.pens.is_empty() { self.pens = old.pens.into_iter().map(|(k, p)| (k, Pen { color: p.color.filter(|_| !other), ..p })).filter(|p| p.1 != Pen::default()).collect(); }
        if self.line_width == Gfx::default().line_width { self.line_width = old.line_width; }
        if self.shape == Shape::default() { self.shape = old.shape; }
    }
    fn named(&self, n: &str) -> Rgb {
        let t = THEME;
        match n {
            "background" => self.background, "grid" => self.grid, "text" => self.text, "border" => self.border, "up" => self.up, "down" => self.down,
            "bid" => self.bid, "ask" => self.ask, "buy" => self.buy, "sell" => self.sell,
            "*accent" => t.accent, "*accent2" => t.accent2, "*dim" => t.dim, "*faint" => t.faint, "*text" => t.text, "*raised" => t.raised, "*warn" => t.warn, "*up" => t.up, "*down" => t.down,
            _ => if PENS.iter().any(|p| !n.is_empty() && p.0 == n) { self.tint(n) } else { af_ui::NONE },
        }
    }
    pub fn usual(&self, key: &str) -> Rgb {
        let Some((_, _, (a, b, k), _)) = PENS.iter().find(|p| p.0 == key) else { return af_ui::NONE };
        let (x, y) = (self.named(a), self.named(b));
        if x == af_ui::NONE || y == af_ui::NONE { x } else { af_ui::gfx::lerp(x, y, *k) }
    }
    pub fn tint(&self, key: &str) -> Rgb {
        self.tint_or(key, self.usual(key))
    }
    pub fn tint_or(&self, key: &str, usual: Rgb) -> Rgb {
        self.veiled(key, self.own(key).unwrap_or(usual))
    }
    pub fn own(&self, key: &str) -> Option<Rgb> {
        self.pens.get(key).and_then(|p| p.color)
    }
    pub fn stroke(&self, key: &str, width: f32, line: u32) -> (f32, u32) {
        self.pens.get(key).map_or((width, line), |p| (if p.width > 0.0 { p.width as f32 } else { width }, if p.line > 0 { p.line as u32 - 1 } else { line }))
    }
    fn veiled(&self, key: &str, c: Rgb) -> Rgb {
        let left = self.left(key);
        if left <= 0.0 || c == af_ui::NONE { af_ui::NONE } else if left >= 1.0 { c } else { af_ui::gfx::lerp(self.background, c, left) }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Style {
    pub color: Rgb,
    pub color2: Rgb,
    pub width: f64,
    pub line: usize,
    pub fill: bool,
    pub alpha: f64,
    pub size: f64,
    pub labels: bool,
    pub right: bool,
    pub levels: String,
    pub looks: Vec<LevelLook>,
    pub one_look: bool,
    pub left: bool,
    pub begin: bool,
    pub end: bool,
    pub text_color: Rgb,
    pub ground: bool,
    pub ground_color: Rgb,
    pub face: usize,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub upright: bool,
    pub al: usize,
    pub val: usize,
    pub show: Vec<bool>,
    pub multi: bool,
    pub round: bool,
    pub from_end: bool,
    pub label_end: bool,
    pub verticals: usize,
    pub tags: [usize; 4],
    pub by_time: bool,
    pub cycles: f64,
    pub reach: f64,
    pub mid: bool,
    pub sides: bool,
    pub within: bool,
    pub under: bool,
    pub copy: bool,
    pub mark: usize,
    pub by_bar: bool,
    pub head: f64,
    pub head_fixed: bool,
    #[serde(default)]
    pub ver: u8,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct LevelLook {
    pub color: Rgb,
    pub width: f64,
    pub line: usize,
    pub size: f64,
    pub hide: bool,
}
impl Default for LevelLook {
    fn default() -> Self {
        LevelLook { color: THEME.accent, width: 1.0, line: 0, size: 5.0, hide: false }
    }
}
impl Default for Style {
    fn default() -> Self {
        Style { color: THEME.accent, color2: THEME.accent2, width: 1.5, line: 0, fill: true, alpha: 18.0, size: 11.0, labels: true, right: false, levels: String::new(), looks: vec![], one_look: true, left: false, begin: false, end: false, text_color: THEME.text,
            ground: false, ground_color: THEME.raised, face: 0, bold: false, italic: false, underline: false, upright: false, al: 0, val: 0, show: (0..crate::tools::SHOW.len()).map(|k| k < 6).collect(), multi: false, round: false, from_end: false, label_end: false, verticals: 0, tags: [1, 0, 0, 0],
            by_time: false, cycles: 0.0, reach: 0.0, mid: false, sides: true, within: false, under: false, copy: true, mark: 0, by_bar: false, head: 5.0, head_fixed: true, ver: 2 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SymSet {
    pub pattern: String,
    pub desc: String,
    pub tick: f64,
    pub tick_value: f64,
    pub format: usize,
    pub commission: f64,
    pub hist_mult: f64,
    pub price_mult: f64,
    pub vol_mult: f64,
    pub vol_digits: usize,
    pub vap_mult: f64,
    pub zone: usize,
    pub own_times: bool,
    pub start: f64,
    pub end: f64,
    pub evening: bool,
    pub eve_start: f64,
    pub eve_end: f64,
    pub new_bar: bool,
    pub trade_symbol: String,
    pub zero: bool,
    pub exclude: String,
    pub qty: f64,
    pub max_qty: f64,
    pub max_pos: f64,
}
impl SymSet {
    pub fn dress(&self, s: &mut ChartSet, old: Option<&SymSet>) {
        let (none, usual) = (SymSet::default(), ChartSet::default());
        let old = old.unwrap_or(&none);
        let vap = if af_free::is_coin(&crate::multi::home(&s.symbol)) { 0.0 } else { usual.vap_mult };
        for (new, was, now, usual) in [(self.hist_mult, old.hist_mult, &mut s.hist_mult, 1.0), (self.price_mult, old.price_mult, &mut s.price_mult, 1.0), (self.vol_mult, old.vol_mult, &mut s.vol_mult, 1.0), (self.vap_mult, old.vap_mult, &mut s.vap_mult, vap)] {
            if new > 0.0 { *now = new; } else if was > 0.0 { *now = usual; }
        }
        for (new, was, now) in [(self.vol_digits, old.vol_digits, &mut s.vol_digits), (self.zone, old.zone, &mut s.zone)] { if new > 0 || was > 0 { *now = new; } }
        if self.zero || old.zero { s.zero = self.zero; }
        for (new, was, now) in [(&self.exclude, &old.exclude, &mut s.exclude), (&self.trade_symbol, &old.trade_symbol, &mut s.trade_symbol)] {
            if !new.is_empty() { *now = new.clone(); } else if !was.is_empty() && now == was { now.clear(); }
        }
        if self.own_times { (s.start, s.end, s.evening, s.eve_start, s.eve_end, s.new_bar) = (self.start, self.end, self.evening, self.eve_start, self.eve_end, self.new_bar); }
        else if old.own_times { (s.start, s.end, s.evening, s.eve_start, s.eve_end, s.new_bar) = (usual.start, usual.end, usual.evening, usual.eve_start, usual.eve_end, usual.new_bar); }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub svc: Service,
    pub configs: BTreeMap<String, Service>,
    pub connect_on_start: bool,
    pub reconnect: bool,
    pub store_unit: usize,
    pub max_days: f64,
    pub days_ticks: f64,
    pub tns_records: f64,
    pub depth_levels: f64,
    pub record_depth: bool,

    pub data_dir: String,
    pub image_dir: String,
    pub editor: String,
    pub update_ms: f64,
    pub open_on_start: bool,
    pub start_files: Vec<String>,
    pub default_collection: String,
    pub new_days: f64,
    pub new_type: usize,
    pub new_bars: String,
    pub new_draw: usize,
    pub new_spacing: f64,
    pub new_fill: f64,
    pub week_monday: bool,
    pub print_bw: bool,
    pub auto_hide: bool,
    pub menu_sort: usize,
    pub cw_sort: usize,
    pub zone: usize,
    pub sounds: Vec<String>,
    pub mute: bool,
    pub alert_popup: bool,
    pub wheel_zoom: bool,
    pub scroll_bars: f64,
    pub autosave_min: f64,
    pub log_file: bool,
    pub title_name: String,
    pub tabs_bottom: bool,
    pub type_symbol: bool,
    pub hide_inputs: bool,
    pub chart_messages: bool,
    pub reset_symbol: bool,
    pub reset_period: bool,
    pub min_detached: bool,
    pub front_detached: bool,
    pub link_tabs: bool,
    pub tile_open: bool,
    pub group_closes: bool,
    pub tab_period: bool,
    pub no_wheel: bool,
    pub alert_log: bool,
    pub alert_file: bool,
    pub sound_times: Vec<f64>,
    pub sound_names: Vec<String>,
    pub name_only: bool,
    pub conn_sound: usize,
    pub conn_popup: bool,
    pub alert_program: String,
    pub alert_programs: Vec<String>,
    pub gfx: Gfx,
    pub gfx_saved: Vec<Option<Gfx>>,
    #[serde(default)]
    pub template: String,
    #[serde(default)]
    pub all_symbols: bool,
    #[serde(default)]
    pub calc_symbols: bool,
    pub templates: Vec<crate::look::Template>,
    pub last_look: LookMap,
    pub looks: BTreeMap<String, BTreeMap<u32, LookMap>>,

    pub bars: Vec<Vec<u32>>,
    pub bars_on: Vec<bool>,
    pub tool_bar: bool,
    pub header: Vec<bool>,
    pub header_dom: Vec<bool>,
    pub shortcut_menu: Vec<u32>,
    pub trade_menu: Vec<u32>,
    pub draw_menu: Vec<u32>,
    pub hidden: Vec<u32>,
    pub keys: BTreeMap<u32, String>,
    pub recent: Vec<String>,
    pub tools: BTreeMap<String, Style>,
    pub tool_cfg: BTreeMap<String, usize>,
    pub snap_new: bool,
    pub snap_adjust: bool,
    pub cursor_mode: usize,
    pub sync_linked: bool,
    pub update_list: Vec<String>,
    pub term_fav: Vec<String>,
    pub term_recent: Vec<String>,
    pub term_panes: Vec<String>,
    pub term_words: Vec<String>,
    pub folios: Vec<crate::folio::Folio>,
    pub folio: String,
    pub link: bool,
    pub term_look: usize,
    pub look: usize,
    pub quiet: Vec<usize>,
    pub lanes: crate::axis::Lanes,
    pub glass_ui: bool,
    pub glass_charts: bool,
    pub line_recent: Vec<String>,
    pub symbols: Vec<SymSet>,
    pub alerts: Vec<SymAlert>,
    pub defaults: BTreeMap<String, StudySet>,
    pub sheet_heads: bool,
    pub sheet_grid: bool,
    pub sheet_bars: bool,
    pub sheet_auto: bool,
    pub sheet_px: f64,
    pub main: Option<[i32; 5]>,

    pub locked: bool,
    pub confirm: bool,
    pub confirm_change: bool,
    pub confirm_cancel: bool,
    pub trade_account: bool,
    pub trade_side: bool,
    pub max_qty: f64,
    pub max_pos: f64,
    pub need_stop: bool,
    pub no_add_loss: bool,
    pub loss_limit: f64,
    pub loss_flatten: bool,
    pub flat_time: f64,
    pub trade_keys: bool,
    pub auto_trade: bool,
    pub auto_off_on_start: bool,
    pub fill_sound: bool,
    pub list_fees: bool,
    pub list_lifo: bool,
    pub list_filter: bool,
    pub list_day: f64,
    pub list_time: f64,

    pub rithmic_mac: String,
    pub rithmic_adapter: String,
    pub rithmic_metric: u32,
    /// Whether the one-time first-run usage-data notice has been shown.
    pub usage_notice_shown: bool,
    pub usage: bool,
    pub usage_server: String,
    pub usage_pin: String,
    pub usage_id: String,
    pub usage_rating: usize,
}
pub const STORE_UNITS: [&str; 5] = ["1 Tick", "1 Second", "10 Seconds", "30 Seconds", "1 Minute"];
pub const STORE_SECS: [i64; 5] = [0, 1, 10, 30, 60];

const BAR1: [u32; 37] = [
    33142, 32817, 32869, 32784, 33538, 0, 32793, 32785, 32786, 0, 32796, 32797, 34073, 34072, 0, 32794, 32804, 59006, 0, 32806, 32808, 32895, 32809, 32907, 32932, 0, 32983, 32973, 32978, 32821, 35766, 0, 32874, 33898, 33899, 33908, 33903,
];

impl Default for Settings {
    fn default() -> Self {
        let mut bars = vec![BAR1.to_vec()];
        bars.resize(8, vec![]);
        Settings {
            svc: Service::default(),
            configs: BTreeMap::new(),
            connect_on_start: false,
            reconnect: true,
            store_unit: 0,
            max_days: 0.0,
            days_ticks: 2.0,
            tns_records: 2000.0,
            depth_levels: 100.0,
            record_depth: true,
            data_dir: "Data".into(),
            image_dir: "Images".into(),
            editor: "notepad.exe".into(),
            update_ms: 200.0,
            open_on_start: false,
            start_files: vec![],
            default_collection: String::new(),
            new_days: 10.0,
            new_type: 0,
            new_bars: "0-1-0".into(),
            new_draw: 1,
            new_spacing: 0.0,
            new_fill: 6.0,
            week_monday: true,
            print_bw: false,
            auto_hide: false,
            menu_sort: 0,
            cw_sort: 0,
            zone: af_chart::time::UTC,
            sounds: (1..=10).map(|n| format!("AlertSounds/Alert{n}.wav")).collect(),
            mute: false,
            alert_popup: true,
            wheel_zoom: true,
            scroll_bars: 3.0,
            autosave_min: 0.0,
            log_file: false,
            title_name: String::new(),
            tabs_bottom: false,
            type_symbol: true,
            hide_inputs: false,
            chart_messages: true,
            reset_symbol: false,
            reset_period: false,
            min_detached: false,
            front_detached: false,
            link_tabs: false,
            tile_open: false,
            group_closes: true,
            tab_period: false,
            no_wheel: false,
            alert_log: false,
            alert_file: false,
            sound_times: vec![1.0; 10],
            sound_names: vec![String::new(); 10],
            name_only: false,
            conn_sound: 0,
            conn_popup: false,
            alert_program: String::new(),
            alert_programs: vec![String::new(); 10],
            gfx: Gfx::default(),
            gfx_saved: vec![None; 20],
            template: crate::look::built_in()[0].name.clone(),
            templates: vec![],
            last_look: LookMap::new(),
            looks: BTreeMap::new(),
            bars,
            bars_on: vec![true, false, false, false, false, false, false, false],
            tool_bar: true,
            header: vec![true; HEADER.len()],
            header_dom: (0..HEADER.len()).map(|k| matches!(k, 0 | 1 | 10 | 11 | 12 | 15)).collect(),
            shortcut_menu: vec![32806, 32809, 32808, 32973, 32794, 32804, 33836, 33606],
            trade_menu: crate::orders::menu(),
            draw_menu: vec![32988, 32947, 33110, 0, 34049],
            hidden: vec![],
            keys: BTreeMap::new(),
            recent: vec![],
            tools: BTreeMap::new(),
            tool_cfg: BTreeMap::new(),
            snap_new: false,
            snap_adjust: false,
            cursor_mode: 0,
            sync_linked: false,
            update_list: vec![],
            symbols: default_symbols(),
            all_symbols: true,
            calc_symbols: true,
            alerts: vec![],
            term_fav: vec![],
            term_recent: vec![],
            term_panes: vec![],
            term_words: vec![],
            folios: vec![], folio: String::new(), link: false,
            term_look: 0,
            quiet: vec![], lanes: Default::default(), look: 0,
            glass_ui: false,
            glass_charts: false,
            line_recent: vec![],
            defaults: BTreeMap::new(),
            sheet_heads: true,
            sheet_grid: true,
            sheet_bars: true,
            sheet_auto: true,
            sheet_px: 13.0,
            main: None,
            locked: false,
            confirm: false,
            confirm_change: false,
            confirm_cancel: false,
            trade_account: false,
            trade_side: false,
            max_qty: 10.0,
            max_pos: 20.0,
            need_stop: false,
            no_add_loss: false,
            loss_limit: 0.0,
            loss_flatten: false,
            flat_time: 0.0,
            trade_keys: false,
            auto_trade: false,
            auto_off_on_start: true,
            fill_sound: true,
            list_fees: false,
            list_lifo: false,
            list_filter: true,
            list_day: 0.0,
            list_time: 0.0,
            rithmic_mac: String::new(),
            rithmic_adapter: String::new(),
            rithmic_metric: 0,
            usage_notice_shown: false,
            usage: true,
            usage_server: String::new(),
            usage_pin: String::new(),
            usage_id: String::new(),
            usage_rating: 0,
        }
    }
}

pub const HEADER: [&str; 17] = [
    "Symbol, Period and Chart Number", "Last Price", "Number of Trades", "Price Change", "Daily Price Change", "Bar Date-Time", "High", "Low", "Open", "Volume", "Bid Price", "Ask Price",
    "Bid x Ask Size", "Time/Amount Remaining in Bar", "Bid Volume and Ask Volume", "Daily Volume", "Indicator Names and Values",
];

fn default_symbols() -> Vec<SymSet> {
    [
        ("ES?#-CME", "E-Mini S&P 500", 0.25, 12.5),
        ("MES?#-CME", "Micro E-Mini S&P 500", 0.25, 1.25),
        ("NQ?#-CME", "E-Mini Nasdaq-100", 0.25, 5.0),
        ("MNQ?#-CME", "Micro E-Mini Nasdaq-100", 0.25, 0.5),
        ("RTY?#-CME", "E-Mini Russell 2000", 0.1, 5.0),
        ("M2K?#-CME", "Micro E-Mini Russell 2000", 0.1, 0.5),
        ("YM?#-CBOT", "E-Mini Dow", 1.0, 5.0),
        ("MYM?#-CBOT", "Micro E-Mini Dow", 1.0, 0.5),
        ("ZN?#-CBOT", "10-Year T-Note", 0.015625, 15.625),
        ("ZB?#-CBOT", "30-Year T-Bond", 0.03125, 31.25),
        ("ZF?#-CBOT", "5-Year T-Note", 0.0078125, 7.8125),
        ("ZC?#-CBOT", "Corn", 0.25, 12.5),
        ("ZS?#-CBOT", "Soybeans", 0.25, 12.5),
        ("ZW?#-CBOT", "Wheat", 0.25, 12.5),
        ("CL?#-NYMEX", "Crude Oil", 0.01, 10.0),
        ("MCL?#-NYMEX", "Micro Crude Oil", 0.01, 1.0),
        ("NG?#-NYMEX", "Natural Gas", 0.001, 10.0),
        ("GC?#-COMEX", "Gold", 0.1, 10.0),
        ("MGC?#-COMEX", "Micro Gold", 0.1, 1.0),
        ("SI?#-COMEX", "Silver", 0.005, 25.0),
        ("HG?#-COMEX", "Copper", 0.0005, 12.5),
        ("6A?#-CME", "Australian Dollar", 0.00005, 5.0),
        ("6B?#-CME", "British Pound", 0.0001, 6.25),
        ("6C?#-CME", "Canadian Dollar", 0.00005, 5.0),
        ("6E?#-CME", "Euro FX", 0.00005, 6.25),
        ("6J?#-CME", "Japanese Yen", 0.0000005, 6.25),
        ("6S?#-CME", "Swiss Franc", 0.00005, 6.25),
        ("BTC?#-CME", "Bitcoin", 5.0, 25.0),
        ("MBT?#-CME", "Micro Bitcoin", 5.0, 0.5),
        ("FDAX####-EUREX", "DAX", 1.0, 25.0),
        ("FDXM####-EUREX", "Mini DAX", 1.0, 5.0),
        ("FDXS####-EUREX", "Micro DAX", 1.0, 1.0),
        ("FESX####-EUREX", "Euro STOXX 50", 1.0, 10.0),
        ("FSXE####-EUREX", "Micro Euro STOXX 50", 0.5, 0.5),
        ("FXXP####-EUREX", "STOXX Europe 600", 0.1, 5.0),
        ("FGBL####-EUREX", "Euro-Bund", 0.01, 10.0),
        ("FGBM####-EUREX", "Euro-Bobl", 0.01, 10.0),
        ("FGBS####-EUREX", "Euro-Schatz", 0.005, 5.0),
        ("FGBX####-EUREX", "Euro-Buxl", 0.02, 20.0),
        ("FBTP####-EUREX", "Euro-BTP Long-Term", 0.01, 10.0),
        ("FBTS####-EUREX", "Euro-BTP Short-Term", 0.01, 10.0),
        ("FOAT####-EUREX", "Euro-OAT", 0.01, 10.0),
        ("VX####-CFE", "VIX", 0.05, 50.0),
        ("VXM####-CFE", "Mini VIX", 0.05, 5.0),
        ("E7?#-CME", "E-Mini Euro FX", 0.0001, 6.25),
        ("J7?#-CME", "E-Mini Japanese Yen", 0.000001, 6.25),
        ("6M?#-CME", "Mexican Peso", 0.00001, 5.0),
        ("6N?#-CME", "New Zealand Dollar", 0.00005, 5.0),
        ("EMD?#-CME", "E-Mini S&P MidCap 400", 0.1, 10.0),
        ("GF?#-CME", "Feeder Cattle", 0.025, 12.5),
        ("HE?#-CME", "Lean Hogs", 0.025, 10.0),
        ("LE?#-CME", "Live Cattle", 0.025, 10.0),
        ("HO?#-NYMEX", "Heating Oil", 0.0001, 4.2),
        ("M6A?#-CME", "Micro AUD/USD", 0.0001, 1.0),
        ("M6B?#-CME", "Micro GBP/USD", 0.0001, 0.625),
        ("M6E?#-CME", "Micro EUR/USD", 0.0001, 1.25),
        ("MSF?#-CME", "Micro CHF/USD", 0.0001, 1.25),
        ("MJY?#-CME", "Micro JPY/USD", 0.000001, 1.25),
        ("MCD?#-CME", "Micro CAD/USD", 0.0001, 1.0),
        ("NKD?#-CME", "Nikkei 225 (Dollar)", 5.0, 25.0),
        ("NIY?#-CME", "Nikkei 225 (Yen)", 5.0, 2500.0),
        ("MNK?#-CME", "Micro Nikkei (Dollar)", 5.0, 2.5),
        ("PA?#-NYMEX", "Palladium", 0.5, 50.0),
        ("PL?#-NYMEX", "Platinum", 0.1, 5.0),
        ("QG?#-NYMEX", "E-Mini Natural Gas", 0.005, 12.5),
        ("QM?#-NYMEX", "E-Mini Crude Oil", 0.025, 12.5),
        ("RB?#-NYMEX", "RBOB Gasoline", 0.0001, 4.2),
        ("SIL?#-COMEX", "Micro Silver", 0.005, 5.0),
        ("UB?#-CBOT", "Ultra T-Bond", 0.03125, 31.25),
        ("10Y?#-CBOT", "Micro 10-Year Yield", 0.001, 1.0),
        ("2YY?#-CBOT", "Micro 2-Year Yield", 0.001, 1.0),
        ("30Y?#-CBOT", "Micro 30-Year Yield", 0.001, 1.0),
        ("5YY?#-CBOT", "Micro 5-Year Yield", 0.001, 1.0),
        ("ZL?#-CBOT", "Soybean Oil", 0.01, 6.0),
        ("ZM?#-CBOT", "Soybean Meal", 0.1, 10.0),
        ("TN?#-CBOT", "Ultra 10-Year T-Note", 0.015625, 15.625),
        ("ZT?#-CBOT", "2-Year T-Note", 0.00390625, 7.8125),
        ("QO?#-COMEX", "E-Mini Gold", 0.25, 12.5),
        ("XC?#-CBOT", "Mini Corn", 0.125, 1.25),
        ("XW?#-CBOT", "Mini Wheat", 0.125, 1.25),
        ("XK?#-CBOT", "Mini Soybeans", 0.125, 1.25),
        ("QI?#-COMEX", "E-Mini Silver", 0.0125, 31.25),
        ("ZQ?#-CBOT", "30-Day Federal Funds", 0.0025, 10.4175),
        ("NES?#-CME", "Nano S&P 500", 0.5, 0.25),
        ("NDOW?#-CBOT", "Nano Dow", 2.0, 0.1),
        ("N2K?#-CME", "Nano Russell 2000", 0.2, 0.1),
        ("NNQ?#-CME", "Nano Nasdaq-100", 0.5, 0.1),
        ("SR3?#-CME", "3-Month SOFR", 0.005, 12.5),
        ("SR1?#-CME", "1-Month SOFR", 0.0025, 10.4175),
        ("MHG?#-COMEX", "Micro Copper", 0.0005, 1.25),
        ("6L?#-CME", "Brazilian Real", 0.00005, 5.0),
        ("CJY?#-CME", "CAD/JPY", 0.01, 2000.0),
        ("EAD?#-CME", "EUR/AUD", 0.0001, 12.5),
        ("ECD?#-CME", "EUR/CAD", 0.0001, 12.5),
        ("RP?#-CME", "EUR/GBP", 0.00005, 6.25),
        ("RY?#-CME", "EUR/JPY", 0.01, 1250.0),
        ("PJY?#-CME", "GBP/JPY", 0.01, 1250.0),
        ("ETH?#-CME", "Ether", 0.5, 25.0),
        ("MET?#-CME", "Micro Ether", 0.5, 0.05),
        ("LBR?#-CME", "Lumber", 0.5, 13.75),
        ("XAB?#-CME", "Materials Sector", 0.1, 10.0),
        ("XAE?#-CME", "Energy Sector", 0.1, 10.0),
        ("XAF?#-CME", "Financial Sector", 0.05, 12.5),
        ("XAI?#-CME", "Industrial Sector", 0.1, 10.0),
        ("XAK?#-CME", "Technology Sector", 0.1, 10.0),
        ("XAP?#-CME", "Consumer Staples Sector", 0.1, 10.0),
        ("XAU?#-CME", "Utilities Sector", 0.1, 10.0),
        ("XAV?#-CME", "Health Care Sector", 0.1, 10.0),
        ("XAY?#-CME", "Consumer Discretionary Sector", 0.1, 10.0),
        ("XAZ?#-CME", "Communication Services Sector", 0.05, 12.5),
        ("1OZ?#-COMEX", "1-Ounce Gold", 0.25, 0.25),
        ("ALI?#-COMEX", "Aluminum", 0.25, 6.25),
        ("KE?#-CBOT", "KC Wheat", 0.25, 12.5),
        ("MTN?#-CBOT", "Micro Ultra 10-Year T-Note", 0.015625, 1.5625),
        ("MWN?#-CBOT", "Micro Ultra T-Bond", 0.03125, 3.125),
        ("MZC?#-CBOT", "Micro Corn", 0.5, 2.5),
        ("MZL?#-CBOT", "Micro Soybean Oil", 0.02, 1.2),
        ("MZM?#-CBOT", "Micro Soybean Meal", 0.2, 2.0),
        ("MZS?#-CBOT", "Micro Soybeans", 0.5, 2.5),
        ("MZW?#-CBOT", "Micro Wheat", 0.5, 2.5),
        ("ZO?#-CBOT", "Oats", 0.25, 12.5),
        ("ZR?#-CBOT", "Rough Rice", 0.005, 10.0),
        ("BB?#-NYMEX", "Brent Crude Oil (Financial)", 0.01, 10.0),
        ("BZ?#-NYMEX", "Brent Crude Oil (Last Day)", 0.01, 10.0),
        ("MNG?#-NYMEX", "Micro Natural Gas", 0.001, 1.0),
        ("TTF?#-NYMEX", "Dutch TTF Natural Gas", 0.005, 3.5425),
        ("TTG?#-NYMEX", "Dutch TTF Natural Gas (Financial)", 0.005, 3.36),
        ("SEK?#-CME", "Swedish Krona", 0.000025, 50.0),
        ("NOK?#-CME", "Norwegian Krone", 0.000025, 50.0),
        ("6Z?#-CME", "South African Rand", 0.000025, 12.5),
        ("CNH?#-CME", "US Dollar / Offshore Yuan", 0.0001, 10.0),
        ("USDJPY-CALC", "US Dollar / Japanese Yen", 0.005, 0.005),
        ("USDCAD-CALC", "US Dollar / Canadian Dollar", 0.00005, 0.00005),
        ("USDCHF-CALC", "US Dollar / Swiss Franc", 0.00005, 0.00005),
        ("AUDCAD-CALC", "Australian Dollar / Canadian Dollar", 0.00005, 0.00005),
        ("AUDCHF-CALC", "Australian Dollar / Swiss Franc", 0.00005, 0.00005),
        ("AUDJPY-CALC", "Australian Dollar / Japanese Yen", 0.01, 0.01),
        ("AUDNZD-CALC", "Australian Dollar / New Zealand Dollar", 0.00005, 0.00005),
        ("CADJPY-CALC", "Canadian Dollar / Japanese Yen", 0.01, 0.01),
        ("CADCHF-CALC", "Canadian Dollar / Swiss Franc", 0.00005, 0.00005),
        ("CHFJPY-CALC", "Swiss Franc / Japanese Yen", 0.005, 0.005),
        ("EURAUD-CALC", "Euro / Australian Dollar", 0.00005, 0.00005),
        ("EURCAD-CALC", "Euro / Canadian Dollar", 0.00005, 0.00005),
        ("EURCHF-CALC", "Euro / Swiss Franc", 0.00005, 0.00005),
        ("EURGBP-CALC", "Euro / British Pound", 0.00005, 0.00005),
        ("EURJPY-CALC", "Euro / Japanese Yen", 0.005, 0.005),
        ("EURNOK-CALC", "Euro / Norwegian Krone", 0.00005, 0.00005),
        ("EURNZD-CALC", "Euro / New Zealand Dollar", 0.00005, 0.00005),
        ("EURSEK-CALC", "Euro / Swedish Krona", 0.0001, 0.0001),
        ("GBPAUD-CALC", "British Pound / Australian Dollar", 0.00005, 0.00005),
        ("GBPCAD-CALC", "British Pound / Canadian Dollar", 0.0001, 0.0001),
        ("GBPCHF-CALC", "British Pound / Swiss Franc", 0.00005, 0.00005),
        ("GBPJPY-CALC", "British Pound / Japanese Yen", 0.005, 0.005),
        ("GBPNZD-CALC", "British Pound / New Zealand Dollar", 0.0001, 0.0001),
        ("NZDCAD-CALC", "New Zealand Dollar / Canadian Dollar", 0.0001, 0.0001),
        ("NZDCHF-CALC", "New Zealand Dollar / Swiss Franc", 0.0001, 0.0001),
        ("NZDJPY-CALC", "New Zealand Dollar / Japanese Yen", 0.001, 0.001),
        ("USDCNH-CALC", "US Dollar / Offshore Yuan", 0.00005, 0.00005),
        ("USDNOK-CALC", "US Dollar / Norwegian Krone", 0.0001, 0.0001),
        ("USDSEK-CALC", "US Dollar / Swedish Krona", 0.0001, 0.0001),
        ("USDMXN-CALC", "US Dollar / Mexican Peso", 0.00005, 0.00005),
        ("USDZAR-CALC", "US Dollar / South African Rand", 0.005, 0.005),
        ("ZARJPY-CALC", "South African Rand / Japanese Yen", 0.0001, 0.0001),
        ("USDX-CALC", "US Dollar Index", 0.0001, 0.0001),
        ("USD-X-CALC", "US Dollar FX Index", 0.01, 0.01),
        ("EUR-X-CALC", "Euro FX Index", 0.01, 0.01),
        ("GBP-X-CALC", "British Pound FX Index", 0.01, 0.01),
        ("JPY-X-CALC", "Japanese Yen FX Index", 0.01, 0.01),
        ("CHF-X-CALC", "Swiss Franc FX Index", 0.01, 0.01),
        ("CAD-X-CALC", "Canadian Dollar FX Index", 0.01, 0.01),
        ("AUD-X-CALC", "Australian Dollar FX Index", 0.01, 0.01),
        ("NZD-X-CALC", "New Zealand Dollar FX Index", 0.01, 0.01),
    ]
    .into_iter()
    .map(|(p, d, t, v)| SymSet { pattern: p.into(), desc: d.into(), tick: t, tick_value: v, format: format_for(t), ..Default::default() })
    .collect()
}

pub fn pattern_fits(p: &str, s: &str) -> bool {
    fn go(p: &[u8], s: &[u8]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some(b'?') => s.first().is_some_and(u8::is_ascii_alphabetic) && go(&p[1..], &s[1..]),
            Some(b'#') => (1..=2.min(s.len())).any(|n| s[..n].iter().all(u8::is_ascii_digit) && go(&p[1..], &s[n..])),
            Some(c) => s.first().is_some_and(|x| x.eq_ignore_ascii_case(c)) && go(&p[1..], &s[1..]),
        }
    }
    go(p.as_bytes(), s.as_bytes())
}

impl Settings {
    fn add_symbols(&mut self) {
        let (all, made) = (std::mem::replace(&mut self.all_symbols, true), std::mem::replace(&mut self.calc_symbols, true));
        if !all { for s in &mut self.symbols { if s.format == decimals_for(s.tick) { s.format = format_for(s.tick); } } }
        let late = |p: &str| crate::calc::is(p) || ["SEK?#-CME", "NOK?#-CME", "6Z?#-CME", "CNH?#-CME"].contains(&p);
        for x in default_symbols().into_iter().filter(|x| if late(&x.pattern) { !made } else { !all }) { if !self.symbols.iter().any(|s| s.pattern == x.pattern) { self.symbols.push(x); } }
    }
    pub fn symbol(&self, s: &str) -> Option<&SymSet> {
        self.symbols.iter().find(|x| pattern_fits(&x.pattern, s))
    }
    pub fn limits(&self, sym: &str) -> (f64, f64) {
        let (q, p) = self.symbol(sym).map_or((0.0, 0.0), |x| (x.max_qty, x.max_pos));
        (if q > 0.0 { q } else { self.max_qty }, if p > 0.0 { p } else { self.max_pos })
    }
    pub fn alert_text(&self, text: String, sound: usize) -> String {
        match sound.checked_sub(1).and_then(|k| self.sound_names.get(k)).map(|n| n.trim()).filter(|n| !n.is_empty()) {
            Some(n) if self.name_only => n.into(),
            Some(n) => format!("{n}: {text}"),
            None => text,
        }
    }
    pub fn program_of(&self, sound: usize) -> Option<&str> {
        sound.checked_sub(1).and_then(|k| self.alert_programs.get(k)).map(|p| p.trim()).filter(|p| !p.is_empty())
    }
    pub fn gfx_of(&self, s: &ChartSet) -> Gfx {
        if s.own_gfx { s.gfx.shown() } else { self.gfx.shown() }
    }
    pub fn used_draw(&mut self, d: usize) {
        if d < 15 { self.new_draw = d; }
    }
    pub fn load(dir: &Path) -> Settings {
        let p = dir.join(FILE);
        let mut s: Settings = match std::fs::read(&p) {
            Ok(t) => serde_json::from_slice(&t).unwrap_or_else(|_| {
                let _ = std::fs::copy(&p, p.with_extension("unreadable.json"));
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        s.add_symbols();
        if s.look >= crate::lead::LOOKS.len() { s.look = 0; }
        for (k, t) in &mut s.tools { crate::tools::renew(k.split('#').next().unwrap_or(""), t); }
        for g in std::iter::once(&mut s.gfx).chain(s.gfx_saved.iter_mut().flatten()).chain(s.templates.iter_mut().map(|t| &mut t.gfx)) { g.renew(); }
        if s.trade_menu == [33564, 35765, 35766, 0, 33576, 33574, 33745, 33869, 0, 32794, 32804] { s.trade_menu = crate::orders::menu(); }
        if let Some(b) = s.bars.first_mut().filter(|b| BAR1.iter().filter(|c| **c != 59006).eq(b.iter())) { *b = BAR1.to_vec(); }
        s
    }
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        write_safe(&dir.join(FILE), &serde_json::to_string_pretty(self).unwrap_or_default())
    }
}
pub const FILE: &str = "arcticfox-settings.json";

pub fn write_safe(p: &Path, s: &str) -> std::io::Result<()> {
    let tmp = p.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut f, s.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, p)
}

pub const FORMATS: [(&str, f64); 23] = [
    ("1/256", 256.0),
    ("1/128", 128.0),
    ("1/64", 64.0),
    (".125/32", 32.0),
    (".25/32", 32.0),
    (".5/32", 32.0),
    ("1/32", 32.0),
    ("1/16", 16.0),
    ("1/8", 8.0),
    ("1/4", 4.0),
    ("1/2", 2.0),
    ("1", 0.0),
    ("0.1", 1.0),
    ("0.01", 2.0),
    ("0.001", 3.0),
    ("0.0001", 4.0),
    ("0.00001", 5.0),
    ("0.000001", 6.0),
    ("0.0000001", 7.0),
    ("0.00000001", 8.0),
    ("Inherited", 2.0),
    ("Large Integer With Suffix", 0.0),
    ("Percent", 2.0),
];
pub fn format_for(tick: f64) -> usize {
    if let Some(k) = [1.0 / 256.0, 1.0 / 128.0, 1.0 / 64.0, 1.0 / 32.0].iter().position(|t| *t == tick) { return 3 + k; }
    decimals_for(tick)
}
fn decimals_for(tick: f64) -> usize {
    let s = af_ui::ui::num_text(tick);
    let n = s.split_once('.').map_or(0, |d| d.1.len()).min(8);
    11 + if n == 1 { 2 } else { n }
}
pub fn cents(v: f64) -> String {
    let t = format!("{v:.2}");
    if t == "-0.00" { t[1..].into() } else { t }
}
pub fn show(v: f64, f: usize) -> String {
    let t = show_signed(v, f);
    if t.starts_with('-') && t.chars().all(|c| "-0.'%".contains(c)) { t[1..].to_string() } else { t }
}
fn show_signed(v: f64, f: usize) -> String {
    if !v.is_finite() {
        return String::new();
    }
    match f {
        0..=10 => {
            let w = v.abs().trunc();
            let part = (v.abs() - w) * FORMATS[f].1;
            let sg = if v < 0.0 { "-" } else { "" };
            if (3..=5).contains(&f) {
                let t = part.trunc();
                let rest = ((part - t) * 8.0).round() / 8.0;
                let r = if rest == 0.0 { String::new() } else { af_ui::ui::num_text(rest).trim_start_matches('0').to_string() };
                return format!("{sg}{w:.0}'{t:02.0}{r}");
            }
            format!("{sg}{w:.0}'{:02.0}", part.round())
        }
        21 => big(v),
        22 => format!("{:.2}%", v * 100.0),
        _ => format!("{v:.*}", FORMATS[f.min(22)].1 as usize),
    }
}
thread_local!(static UNIT: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) });
pub fn set_unit(u: f64) {
    UNIT.set(if u > 0.0 { u } else { 1.0 });
}
thread_local!(static GROUND: std::cell::Cell<Rgb> = const { std::cell::Cell::new(0) });
pub fn set_ground(c: Rgb) {
    GROUND.set(c);
}
pub fn ink(c: Rgb) -> Rgb {
    let g = GROUND.get();
    if af_ui::luma(g) > 0.5 { af_ui::seen(c, g) } else { c }
}
pub fn letters(c: Rgb) -> Rgb {
    let g = GROUND.get();
    let (a, b) = (af_ui::luma(c), af_ui::luma(g));
    if b > 0.5 && b - a >= 0.1 { return af_ui::gfx::lerp(c, 0, (1.0 - (b - 0.55).max(0.0) / a.max(0.01)).clamp(0.0, 1.0)); }
    if (a - b).abs() < 0.1 { af_ui::gfx::lerp(g, if af_ui::luma(g) > 0.5 { 0 } else { 0xffffff }, 0.7) } else { ink(c) }
}
pub fn wash(c: Rgb) -> Rgb {
    let g = GROUND.get();
    if af_ui::luma(g) > 0.5 { af_ui::gfx::lerp(c, g, 0.55) } else { c }
}
pub fn vol(v: f64) -> String {
    if DIGITS.get() > 0 { format!("{:.*}", DIGITS.get(), v * UNIT.get()) } else if UNIT.get() == 1.0 { format!("{v:.0}") } else { coins(v * UNIT.get()) }
}
pub fn bigv(v: f64) -> String {
    if UNIT.get() == 1.0 { big(v) } else { coins(v * UNIT.get()) }
}
thread_local!(static DIGITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
pub fn set_digits(n: usize) {
    DIGITS.set(n.min(8));
}
fn coins(x: f64) -> String {
    match x.abs() { a if a >= 1e4 => big(x), a if a >= 100.0 => format!("{x:.0}"), a if a >= 10.0 => format!("{x:.1}"), a if a >= 1.0 => format!("{x:.2}"), a if a >= 0.0005 => format!("{x:.3}"), a if a > 0.0 => format!("{x:.5}"), _ => "0".into() }
}
pub fn big(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("{:.2}B", v / 1e9)
    } else if a >= 1e6 {
        format!("{:.2}M", v / 1e6)
    } else if a >= 1e4 {
        format!("{:.1}K", v / 1e3)
    } else {
        format!("{v:.0}")
    }
}

pub const DRAW_TYPES: [&str; 20] = [
    "OHLC Bars", "Candlestick Bars", "Candlestick Body Only", "Candlestick Bars Hollow", "Line on Close", "Mountain", "HLC Bars", "HL Bars", "Line on Open", "Line on HL Avg",
    "Stair Step on Close", "Bid Ask Volume Bars", "Price Volume Bars", "Candle Price Volume Bars", "Candle Price Volume Bars Hollow", "Point and Figure Bars", "Point and Figure XO",
    "Renko Bricks", "Renko Bricks with Wicks", "Blank",
];

pub const CONT: [&str; 7] = [
    "None", "Continuous Futures Contract - Date Rule Rollover", "Continuous Futures Contract - Volume Based Rollover", "Continuous Futures Contract - Date Rule Rollover, Back Adjusted", "Continuous Futures Contract - Volume Based Rollover, Back Adjusted",
    "Continuous Futures Contract - Rollover Each Year, Same Month", "Continuous Futures Contract - Forward Curve Current Day",
];
pub const GRIDS: [&str; 11] = ["Automatic", "Seconds", "Minutes", "Hours", "Days", "Weeks", "Months", "Bars", "Session Start", "Pixels", "Start of Trading Day"];
pub const AVERAGES: [&str; 3] = ["Use Last In First Out Fill Matching for Open Position Average Price", "Use First In First Out Fill Matching for Open Position Average Price", "Use Flat to Flat Open Position Average Price"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ChartSet {
    pub symbol: String,
    pub trade_symbol: String,
    pub desc: String,
    pub kind: usize,
    pub bar_type: usize,
    pub bar_set: String,
    pub gap: usize,
    pub brick: usize,
    pub pull: usize,
    pub trade_only: bool,
    pub trade_mult: f64,
    pub live_hist: bool,
    pub zero: bool,
    pub sundays: bool,
    pub weekend_days: bool,
    pub forward: f64,
    pub region: usize,
    pub empty: bool,
    pub empty_hide: bool,
    pub empty_weekend: bool,
    pub empty_range: bool,
    pub hist_mult: f64,
    pub vol_mult: f64,
    pub vol_digits: usize,
    pub per_bar: f64,
    pub vol_whole: bool,
    pub one_trade: bool,
    pub exclude: String,
    pub hist: usize,
    pub hist_days: f64,
    pub draw: usize,
    pub zoom_foot: bool,
    pub zoom_foot_px: f64,
    pub use_days: bool,
    pub days_fit: bool,
    pub days: f64,
    pub from: f64,
    pub to: f64,
    pub tick: f64,
    pub auto_tick: bool,
    pub format: usize,
    pub tick_value: f64,
    pub start: f64,
    pub end: f64,
    pub evening: bool,
    pub eve_start: f64,
    pub eve_end: f64,
    pub new_bar: bool,
    pub weekend: usize,
    pub rollover: bool,
    pub cont: usize,
    pub zone: usize,
    pub split: bool,
    pub no_update: bool,
    pub vol_min: f64,
    pub vol_max: f64,
    pub price_mult: f64,
    pub invert: bool,

    pub region_lines: bool,
    pub left_scale: bool,
    pub grid_above: bool,
    pub hide_scale: bool,
    pub hide_time: bool,
    pub highlight_dates: bool,
    pub lock_fill: bool,
    pub pl_format: usize,
    pub today_fills: bool,
    pub fills_day: f64,
    pub fills_time: f64,
    pub average: usize,
    pub order_left: f64,
    pub order_cross: bool,
    pub order_right: bool,
    pub order_clear: bool,
    pub update_ms: f64,

    pub title: String,
    pub title_as_tab: bool,
    pub grid_v: bool,
    pub grid_unit: usize,
    pub grid_n: f64,
    pub grid_h: Vec<bool>,
    pub data_line: Vec<usize>,
    pub dom_graph: bool,
    pub dom_numbers: bool,
    pub dom_width: f64,
    pub dom_bars: f64,
    pub dom_most: bool,
    pub dom_single: bool,
    pub dom_totals: bool,
    pub dom_spread: bool,
    pub dom_prices: bool,
    pub dom_large: bool,
    pub dom_recent: f64,
    pub dom_join: f64,
    pub depth_calc: f64,
    pub link: usize,
    pub link_what: Vec<bool>,
    pub master: bool,
    pub copy_drawings: String,
    pub copy_other: bool,
    pub copy_edit: bool,
    pub show_hidden: bool,
    pub under_plain: bool,
    pub under_fill: bool,
    pub study_top: bool,
    pub snap_tick: bool,
    pub values_price: bool,

    pub weekday: bool,
    pub seconds: bool,
    pub month_names: bool,
    pub reset_scale: bool,
    pub clear_trade_sym: bool,
    pub keep_look: bool,
    pub wrap_header: bool,
    pub right_chars: f64,
    pub max_levels: f64,
    pub recenter: f64,

    pub log: bool,
    pub scaling: usize,
    pub bid_ask: bool,
    pub ba_avg: bool,
    pub heat: bool,
    pub flow: bool,
    pub view: FlowSet,
    pub heat_hours: f64,
    pub vol_unit: f64,
    pub vap_mult: f64,
    pub hide_studies: bool,
    pub hide_drawings: bool,
    pub hide_others: bool,
    pub title_bar: bool,
    pub scroll_bar: bool,
    pub show_fills: bool,
    pub show_orders: bool,
    pub trade_mode: bool,
    pub trade_dom: bool,
    pub dom_columns: bool,
    pub dom_cols: Vec<(u8, f64)>,
    pub auto_trade: bool,
    pub show_rollover: bool,
    pub own_gfx: bool,
    pub gfx: Gfx,
    pub alert: Alert,
    pub watch: Vec<String>,
    pub own_orders: bool,
    pub trade_open: bool,
    pub watch_only: bool,
}
#[cfg(test)]
#[test]
fn a_historical_chart_has_no_bricks() {
    let mut s = ChartSet { bar_type: 12, draw: 17, ..Default::default() };
    assert_eq!(af_chart::bars::fit_draw(s.bars(), s.draw), 17);
    s.kind = 0;
    assert_eq!(af_chart::bars::fit_draw(s.bars(), s.draw), 1);
    let mut s = ChartSet { days: 10.0, days_fit: true, ..Default::default() };
    let old = s.period();
    s.bar_set = "0-5-0".into();
    s.fit_days(old);
    assert_eq!(s.days, 50.0);
    s.days_fit = false;
    s.fit_days(old);
    assert_eq!(s.days, 50.0);
}
impl ChartSet {
    pub fn bars(&self) -> usize {
        if self.kind == 0 { 0 } else { self.bar_type }
    }
    pub fn fit_days(&mut self, old: af_chart::bars::Period) {
        use af_chart::bars::Period::Secs;
        if let (true, Secs(a), Secs(b)) = (self.days_fit && self.use_days && self.kind > 0, old, self.period()) { self.days = (self.days * b as f64 / a as f64).round().clamp(1.0, 20_000.0); }
    }
}
impl Default for ChartSet {
    fn default() -> Self {
        ChartSet {
            symbol: String::new(),
            trade_symbol: String::new(),
            desc: String::new(),
            kind: 1,
            bar_type: 0,
            bar_set: "0-1-0".into(),
            gap: 0,
            brick: 1,
            pull: 1,
            trade_only: false,
            trade_mult: 0.0,
            live_hist: true,
            zero: false,
            sundays: false,
            weekend_days: true,
            forward: 150.0,
            region: 0,
            empty: false,
            empty_hide: false,
            empty_weekend: false,
            empty_range: false,
            hist_mult: 1.0,
            vol_mult: 1.0,
            vol_digits: 0,
            per_bar: 1.0,
            vol_whole: false,
            one_trade: false,
            exclude: String::new(),
            hist: 0,
            hist_days: 1.0,
            draw: 1,
            zoom_foot: false,
            zoom_foot_px: 60.0,
            use_days: true,
            days_fit: false,
            days: 10.0,
            from: 0.0,
            to: 0.0,
            tick: 0.0,
            auto_tick: true,
            format: 13,
            tick_value: 1.0,
            start: 0.0,
            end: 86_399.0,
            evening: false,
            eve_start: 0.0,
            eve_end: 86_399.0,
            new_bar: true,
            weekend: 1,
            rollover: false,
            cont: 0,
            zone: 0,
            split: true,
            no_update: false,
            vol_min: 0.0,
            vol_max: 0.0,
            price_mult: 1.0,
            invert: false,
            region_lines: true,
            left_scale: false,
            grid_above: false,
            hide_scale: false,
            hide_time: false,
            highlight_dates: true,
            lock_fill: false,
            pl_format: 2,
            today_fills: false,
            fills_day: 0.0,
            fills_time: 0.0,
            average: 1,
            order_left: 100.0,
            order_cross: false,
            order_right: false,
            order_clear: false,
            update_ms: 0.0,
            title: String::new(),
            title_as_tab: false,
            grid_v: true,
            grid_unit: 0,
            grid_n: 1.0,
            grid_h: vec![true; 12],
            data_line: vec![0; 12],
            dom_graph: false,
            dom_numbers: true,
            dom_width: 90.0,
            dom_bars: 0.0,
            dom_most: false,
            dom_single: false,
            dom_totals: false,
            dom_spread: false,
            dom_prices: false,
            dom_large: false,
            dom_recent: 60.0,
            dom_join: 0.0,
            depth_calc: 0.0,
            link: 0,
            link_what: vec![true, false, false, false, false, false, false, false, false, false],
            master: false,
            copy_drawings: String::new(),
            copy_other: false,
            copy_edit: true,
            show_hidden: false,
            under_plain: false,
            under_fill: true,
            study_top: false,
            snap_tick: true,
            values_price: true,
            weekday: false,
            seconds: false,
            month_names: true,
            reset_scale: true,
            clear_trade_sym: true,
            keep_look: false,
            wrap_header: false,
            right_chars: 0.0,
            max_levels: 0.0,
            recenter: 20.0,
            log: false,
            scaling: 0,
            bid_ask: false,
            ba_avg: false,
            heat: false,
            flow: false,
            view: FlowSet::default(),
            heat_hours: 4.0,
            vol_unit: 1.0,
            vap_mult: 1.0,
            hide_studies: false,
            hide_drawings: false,
            hide_others: false,
            title_bar: true,
            scroll_bar: true,
            show_fills: true,
            show_orders: true,
            trade_mode: false,
            trade_dom: false,
            dom_columns: true,
            dom_cols: (0..5).map(|k| (k, 100.0)).collect(),
            auto_trade: false,
            show_rollover: false,
            own_gfx: false,
            gfx: Gfx::default(),
            alert: Alert::default(),
            watch: vec![],
            watch_only: false,
            own_orders: false,
            trade_open: false,
        }
    }
}
pub const LINKS: [&str; 10] = ["Symbol", "Bar Period", "Scroll Position", "Session Times", "Indicators", "Days to Load", "Bar Spacing", "Trade Window", "Vertical Scale", "Trade/Quote Symbol"];

impl ChartSet {
    pub fn look(&self) -> (f64, usize, f64) {
        (self.tick, self.format, self.tick_value)
    }
    pub fn excluded(&self) -> Vec<i64> {
        self.exclude.split([',', ';', ' ']).filter_map(|d| crate::grid::parse_ymd(d.trim())).filter(|d| *d > 0.0).map(|d| d as i64).collect()
    }
    pub fn period(&self) -> Period {
        if self.kind == 0 {
            return match self.hist {
                1 => Period::Weeks,
                2 => Period::Months(1),
                3 => Period::Months(3),
                4 => Period::Months(12),
                _ => Period::Secs(86_400 * self.hist_days.max(1.0) as i64),
            };
        }
        Period::parse(self.bar_type, &self.bar_set).unwrap_or(Period::Secs(60))
    }
    pub fn zone(&self, global: usize) -> usize {
        if self.zone == 0 { global } else { self.zone - 1 }
    }
    pub fn opts(&self, global_zone: usize) -> Opts {
        let sess = Session {
            zone: self.zone(global_zone),
            start: self.start as i64,
            end: self.end as i64,
            eve: self.evening.then_some((self.eve_start as i64, self.eve_end as i64)),
            weekend: [0, 3, 1, 2][self.weekend.min(3)],
        };
        Opts {
            sess,
            new_at_session: self.new_bar,
            split: self.split,
            vol_min: if self.vol_min > 0.0 { self.vol_min as u64 + 1 } else { 0 },
            vol_max: if self.vol_max > 0.0 { self.vol_max as u64 - 1 } else { u64::MAX },
            vap: self.vap_mult.max(0.0) as i64,
            gap: self.gap.min(3) as u8,
            brick: self.brick.min(11) as u8,
            pull: self.pull.min(2) as u8,
            prices: !self.vol_whole,
            one: self.one_trade,
            zero: self.zero,
            empty: self.empty || self.empty_range,
            empty_weekend: self.empty_weekend,
            ..Default::default()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Alert {
    pub formula: String,
    pub enabled: bool,
    pub once: bool,
    pub on_close: bool,
    pub reset: bool,
    pub stop_after: bool,
    pub log: bool,
    pub sound: usize,
    pub name: String,
    pub every_s: f64,
    pub run: bool,
}
impl Alert {
    pub fn active(&self) -> bool { self.enabled && !self.formula.trim().is_empty() }
}
impl Default for Alert {
    fn default() -> Self {
        Alert { formula: String::new(), enabled: true, once: false, on_close: false, reset: false, stop_after: false, log: false, sound: 1, name: String::new(), every_s: 0.0, run: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SymAlert {
    pub symbol: String,
    pub tick: f64,
    pub field: usize,
    pub cmp: usize,
    pub value: f64,
    pub comment: String,
    pub sound: usize,
    pub again: bool,
    pub show_log: bool,
    pub popup: bool,
    pub hit: Option<(String, f64)>,
    #[serde(skip)]
    pub was: Option<f64>,
}
pub const FIELDS: [&str; 9] = ["Open", "High", "Low", "Last", "Volume", "# Trades", "OHLC Avg", "HLC Avg", "HL Avg"];
pub const CMPS: [&str; 7] = ["Crossing", "Above", "Below", "Equal to", "Crossing or Equal to", "Above or Equal to", "Below or Equal to"];
impl SymAlert {
    pub fn check(&mut self, v: f64) -> bool {
        let is = |v: f64| match self.cmp { 1 => v > self.value, 2 => v < self.value, 3 => (v - self.value).abs() < self.tick.max(1e-9) / 2.0, 5 => v >= self.value, 6 => v <= self.value, _ => false };
        let old = self.was.replace(v);
        match (self.cmp, old) {
            (0 | 4, Some(o)) => o < self.value && v > self.value || o > self.value && v < self.value || self.cmp == 4 && v == self.value && o != self.value,
            (0 | 4, None) => self.cmp == 4 && v == self.value,
            (_, o) => is(v) && !o.is_some_and(is),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Sub {
    pub style: usize,
    pub color: Rgb,
    pub color2: Rgb,
    pub width: f64,
    pub line: usize,
    pub auto: usize,
    pub short: String,
    pub shift: f64,
    pub name_label: bool,
    pub value_label: bool,
    pub in_values: bool,
    pub in_line: bool,
}
pub const AUTO_COLORS: [&str; 6] = ["None", "Based on Slope", "Based on +/-", "Same as Base Graph", "Angle Based Gradient", "Same as Base Graph - Close To Close"];
impl Default for Sub {
    fn default() -> Self {
        Sub { style: 0, color: THEME.accent, color2: 0, width: 1.0, line: 0, auto: 0, short: String::new(), shift: 0.0, name_label: false, value_label: false, in_values: true, in_line: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct StudySet {
    pub def: String,
    pub id: u32,
    pub short: String,
    pub region: usize,
    pub based_on: u32,
    pub format: usize,
    pub main_graph: bool,
    pub hide: bool,
    pub under: bool,
    pub inputs: Vec<f64>,
    pub texts: BTreeMap<usize, String>,
    pub subs: Vec<Sub>,
    pub alert: Alert,
    pub show_name: bool,
    pub show_inputs: bool,
    pub show_values: bool,
    pub transparency: f64,
    pub marks: Vec<Mark>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
}
impl Default for StudySet {
    fn default() -> Self {
        StudySet {
            def: String::new(),
            id: 0,
            short: String::new(),
            region: 1,
            based_on: 0,
            format: 20,
            main_graph: false,
            hide: false,
            under: false,
            inputs: vec![],
            texts: BTreeMap::new(),
            subs: vec![],
            alert: Alert::default(),
            show_name: true,
            show_inputs: false,
            show_values: true,
            transparency: 75.0,
            marks: vec![],
            names: vec![],
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Split(Nanos),
    Merge(Nanos),
    Style(Nanos, u8),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Drawing {
    pub id: u32,
    pub tool: String,
    pub symbol: String,
    pub region: usize,
    pub pts: Vec<(Nanos, f64)>,
    pub text: String,
    pub style: Style,
    pub hidden: bool,
    pub locked: bool,
    pub alert: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Look {
    pub spacing: f32,
    pub width: f32,
    pub off: i32,
    pub fill: i32,
    pub frac: f32,
    pub shift: f32,
    pub range: usize,
    pub top: f64,
    pub bottom: f64,
    pub follow: usize,
    pub ratio: f64,
}
impl Default for Look {
    fn default() -> Self {
        Look { spacing: 8.0, width: 0.72, off: 0, fill: 6, frac: 0.0, shift: 0.0, range: 0, top: 0.0, bottom: 0.0, follow: 1, ratio: 0.0 }
    }
}

impl Look {
    pub fn plain(&mut self, s: &Settings) {
        let d = Look::default();
        (self.spacing, self.width, self.range) = (if s.new_spacing > 0.0 { s.new_spacing as f32 } else { d.spacing }, d.width, d.range);
    }
    pub fn pos(&self) -> f32 {
        (self.off - if self.off > 0 { 0 } else { self.fill }) as f32 + self.frac
    }
    pub fn to_end(&mut self, locked: bool) {
        (self.off, self.frac, self.shift) = (0, 0.0, 0.0);
        if !locked { self.fill = Look::default().fill; }
    }
    pub fn set_pos(&mut self, p: f32) {
        let k = p.floor();
        (self.off, self.fill, self.frac) = (k.max(0.0) as i32, (-k).max(0.0) as i32, p - k);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FlowSet {
    pub dots: bool,
    pub volume: bool,
    pub cvd: bool,
    pub profile: bool,
    pub book: bool,
    pub book_ticks: f64,
    pub price: bool,
    pub quotes: bool,
    pub walls: bool,
    pub dot_size: f64,
    pub dot_min: f64,
    pub low: f64,
    pub high: f64,
    pub scheme: usize,
    pub ms: f64,
    pub tick_px: f64,
    pub auto: bool,
}
impl Default for FlowSet {
    fn default() -> Self {
        FlowSet { dots: true, volume: true, cvd: false, profile: true, book: true, book_ticks: 0.0, price: true, quotes: false, walls: true, dot_size: 1.0, dot_min: 0.0, low: 0.2, high: 0.93, scheme: 0, ms: 60.0, tick_px: 0.0, auto: true }
    }
}
impl FlowSet {
    pub fn parts(&self) -> [bool; 8] {
        [self.dots, self.price, self.walls, self.quotes, self.volume, self.cvd, self.profile, self.book]
    }
    pub fn toggle(&mut self, k: usize) {
        *[&mut self.dots, &mut self.price, &mut self.walls, &mut self.quotes, &mut self.volume, &mut self.cvd, &mut self.profile, &mut self.book][k] ^= true;
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ChartFile {
    pub num: u32,
    pub set: ChartSet,
    pub look: Look,
    pub studies: Vec<StudySet>,
    pub drawings: Vec<Drawing>,
    pub heights: Vec<f32>,
    pub rect: [i32; 4],
    pub max: bool,
    pub min: bool,
    pub hidden: bool,
    pub detached: bool,
    pub tile: [f32; 4],
    pub spot: [f32; 4],
    pub place: [i32; 4],
    pub ticket: Ticket,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Ticket {
    pub qty: f64,
    pub buttons: [f64; 6],
    pub attach: bool,
    pub legs: [[f64; 3]; 3],
    pub trail: f64,
    pub after: f64,
    pub even: f64,
    pub plus: f64,
    pub limit: f64,
    pub chase: f64,
    pub rules: crate::trade::Rules,
    pub dom_near: usize,
    pub dom_far: usize,
}
impl Default for Ticket {
    fn default() -> Self {
        Ticket { rules: Default::default(), dom_near: 0, dom_far: 0,qty: 1.0, buttons: [1.0, 2.0, 3.0, 5.0, 10.0, 20.0], attach: false, legs: [[0.0, 8.0, 8.0], [0.0; 3], [0.0; 3]], trail: 0.0, after: 0.0, even: 0.0, plus: 0.0, limit: 0.0, chase: 8.0 }
    }
}
impl Ticket {
    pub fn attached(&self) -> crate::trade::Attach {
        if self.attach { self.orders() } else { Default::default() }
    }
    pub fn orders(&self) -> crate::trade::Attach {
        let n = |v: f64| v.max(0.0) as i64;
        crate::trade::Attach { legs: self.legs.map(|l| (n(l[0]) as u32, n(l[1]), n(l[2]))), trail: n(self.trail), after: n(self.after), even: n(self.even), plus: self.plus as i64 }
    }
}
pub type LookMap = serde_json::Map<String, serde_json::Value>;
const LOOKS: [&str; 23] = [
    "draw", "own_gfx", "gfx", "region_lines", "left_scale", "grid_above", "hide_scale", "hide_time", "highlight_dates", "grid_v", "grid_unit", "grid_n", "grid_h", "data_line", "title_bar", "scroll_bar", "wrap_header", "weekday", "seconds", "month_names", "bid_ask", "ba_avg", "view",
];
pub fn look_of(s: &ChartSet, l: &Look) -> LookMap {
    let v = serde_json::to_value(s).unwrap_or_default();
    LOOKS.iter().filter_map(|k| Some((k.to_string(), v.get(*k)?.clone()))).chain([("spacing".into(), l.spacing.into()), ("width".into(), l.width.into())]).collect()
}
pub fn wear(m: &LookMap, s: &mut ChartSet, l: &mut Look) {
    let mut v = serde_json::to_value(&*s).unwrap_or_default();
    for k in LOOKS { if let Some(x) = m.get(k) { v[k] = x.clone(); } }
    if let Ok(n) = serde_json::from_value(v) { *s = n; }
    for (k, x) in [("spacing", &mut l.spacing), ("width", &mut l.width)] { if let Some(n) = m.get(k).and_then(|n| n.as_f64()) { *x = n as f32; } }
}
pub fn new_looks(file: &BookFile, now: &BookFile) -> BTreeMap<u32, LookMap> {
    now.charts.iter().filter_map(|c| {
        let old = file.charts.iter().find(|o| o.num == c.num)?;
        let m = look_of(&c.set, &c.look);
        (m != look_of(&old.set, &old.look)).then_some((c.num, m))
    }).collect()
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct BookFile {
    pub charts: Vec<ChartFile>,
    pub active: u32,
}
impl BookFile {
    pub fn load(p: &Path) -> Result<BookFile, String> {
        let mut b: BookFile = serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| e.to_string())?).map_err(|e| format!("not a chartbook: {e}"))?;
        b.renew();
        Ok(b)
    }
    fn renew(&mut self) {
        for c in &mut self.charts {
            if !c.set.gfx.renew() { continue; }
            for s in c.studies.iter_mut().filter(|s| s.def == "arcticfox.hm_bars") { 
                for (b, old, new) in [(0, [0x2be3a0, 0x2be3a0], crate::look::CANDLES.0), (1, [0xff4d73, 0xa66bff], crate::look::CANDLES.1)] { if let Some(b) = s.subs.get_mut(b).filter(|b| old.contains(&b.color)) { b.color = new; } }
            }
        }
    }
    pub fn save(&self, p: &Path) -> std::io::Result<()> {
        write_safe(p, &serde_json::to_string(self).unwrap_or_default())
    }
}

pub fn collection_path(name: &str) -> Option<PathBuf> {
    let n: String = name.chars().filter(|c| c.is_alphanumeric() || " -_.()".contains(*c)).take(80).collect();
    let n = n.trim().trim_matches('.');
    (!n.is_empty()).then(|| Path::new("Collections").join(format!("{n}.json")))
}
pub fn collections() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("Collections").into_iter().flatten().flatten().filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_string())).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn older_settings_get_the_later_symbols_once() {
        let mut s = Settings { all_symbols: false, calc_symbols: false, symbols: vec![SymSet { pattern: "ES?#-CME".into(), tick: 1.0, ..Default::default() }], ..Default::default() };
        s.add_symbols();
        assert_eq!((s.symbols.len(), s.symbols[0].tick), (default_symbols().len(), 1.0));
        s.symbols.truncate(1);
        s.add_symbols();
        assert_eq!(s.symbols.len(), 1);
        s.calc_symbols = false;
        s.add_symbols();
        assert_eq!(s.symbols.len(), 1 + 4 + 41);
        for (_, m) in crate::futures::MARKETS { for (p, _) in m { assert!(default_symbols().iter().any(|x| crate::futures::product(&x.pattern) == *p), "{p}"); } }
        assert_eq!((crate::futures::alias("XAUUSD"), crate::futures::alias(""), crate::futures::alias("ESH7")), (Some("GC"), None, None));
    }
    #[test]
    fn a_server_saved_as_a_number_becomes_paper_trading() {
        for n in [0, 1] {
            let s: Settings = serde_json::from_str(&format!(r#"{{"svc": {{"service": 1, "rithmic_server": {n}, "rithmic_user": "me", "rithmic_pass": "sealed"}}}}"#)).unwrap();
            assert_eq!(s.svc, Service { rithmic_user: "me".into(), rithmic_pass: "sealed".into(), ..Default::default() });
        }
        let (s, g) = (Service::default().rithmic_system, Service::default().rithmic_gateway);
        assert!(af_rithmic::rapi_params(&s, &g).is_ok() && af_rithmic::rapi_gateways(&s).contains(&g.as_str()));
    }
    #[test]
    fn colours_that_are_not_set_follow_those_of_older_files() {
        let mut g: Gfx = serde_json::from_str(r#"{"background":1,"up":2,"text":3,"grid":4,"sell":5,"rev":1}"#).unwrap();
        assert!(g.pens.is_empty() && g.line_width == 1.6 && g.fonts == Fonts::default());
        for p in PENS.iter().filter(|p| !p.0.is_empty()) {
            assert_eq!(g.tint(p.0), g.usual(p.0), "{}", p.0);
            assert_eq!(g.usual(p.0) == af_ui::NONE, p.0 == "last_edge", "{}", p.0);
            assert_eq!(PENS.iter().filter(|q| q.0 == p.0).count(), 1);
        }
        assert_eq!((g.tint("last_line"), g.tint("last_text"), g.tint("sell_stop"), g.tint("grid2")), (2, 1, 5, af_ui::gfx::lerp(4, 3, 0.18)));
        g.up = 7;
        g.pens.insert("sell_stop".into(), Pen { color: Some(9), width: 3.0, line: 1 });
        g.veil.insert("pos_up".into(), Veil { hide: true, pct: 0.0 });
        assert_eq!((g.tint("last_line"), g.tint("sell_stop"), g.tint("sell_limit"), g.tint("pos_up")), (7, 9, 5, af_ui::NONE));
        assert_eq!((g.tint("sell_exit"), g.tint("sell_target")), (9, 5));
        g.pens.insert("sell_target".into(), Pen { color: Some(8), ..Default::default() });
        assert_eq!((g.tint("sell_target"), g.tint("sell_limit")), (8, 5));
        assert_eq!((g.stroke("sell_stop", 1.3, 1), g.stroke("sell_limit", 1.3, 1)), ((3.0, 0), (1.3, 1)));
        let g: Gfx = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        let mut n = Gfx::default();
        n.keep(g, true);
        assert_eq!((n.own("sell_stop"), n.stroke("sell_stop", 1.3, 1), n.left("pos_up")), (None, (3.0, 0), 0.0));
    }
    #[test]
    fn a_chosen_font_takes_the_place_of_the_usual_one() {
        let f = af_ui::Font { face: "Bahnschrift", px: 11, weight: 400 };
        assert_eq!(Face::default().on(f, 1.5), f);
        assert_eq!(Face { face: 2, size: 20.0, bold: true }.on(f, 1.5), af_ui::Font { face: "Arial", px: 30, weight: 700 });
    }
    #[test]
    fn symbol_settings_reach_the_chart_and_leave_with_the_symbol() {
        let old: SymSet = serde_json::from_str(r#"{"pattern":"ES?#-CME","tick":0.25,"tick_value":12.5,"format":13}"#).unwrap();
        let mut c = ChartSet { symbol: "ESH7-CME".into(), hist_mult: 2.0, start: 60.0, exclude: "2026-12-25".into(), ..Default::default() };
        let was = c.clone();
        old.dress(&mut c, None);
        assert_eq!(c, was);
        let new = SymSet { price_mult: 100.0, vol_digits: 2, zone: 3, own_times: true, start: 3600.0, end: 7200.0, trade_symbol: "X".into(), zero: true, ..Default::default() };
        new.dress(&mut c, Some(&old));
        assert_eq!((c.price_mult, c.hist_mult, c.vol_digits, c.zone, c.start, c.end, c.trade_symbol.as_str(), c.zero), (100.0, 2.0, 2, 3, 3600.0, 7200.0, "X", true));
        old.dress(&mut c, Some(&new));
        assert_eq!((c.price_mult, c.hist_mult, c.vol_digits, c.zone, c.start, c.end, c.trade_symbol.as_str(), c.zero, c.exclude.as_str()), (1.0, 2.0, 0, 0, 0.0, 86_399.0, "", false, "2026-12-25"));
    }
    #[test]
    fn only_the_program_of_an_alerts_own_number_starts() {
        let mut s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((0..12).filter_map(|n| s.program_of(n)).count(), 0);
        s.alert_programs[1] = " C:/tools/ring.exe ".into();
        assert_eq!((0..12).filter_map(|n| s.program_of(n).map(|p| (n, p))).collect::<Vec<_>>(), [(2, "C:/tools/ring.exe")]);
    }
    #[test]
    fn an_alert_carries_the_name_of_its_number() {
        let mut s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.alert_text("hit".into(), 2), "hit");
        s.sound_names[1] = "Breakout".into();
        assert_eq!((s.alert_text("hit".into(), 2), s.alert_text("hit".into(), 0)), ("Breakout: hit".into(), "hit".into()));
        s.name_only = true;
        assert_eq!(s.alert_text("hit".into(), 2), "Breakout");
    }
    #[test]
    fn bars_of_older_files_get_the_new_colours() {
        let mut b: BookFile = serde_json::from_str(r#"{"charts":[{"num":1,"set":{"gfx":{"down":16728690,"down_fill":255}}}]}"#).unwrap();
        b.renew();
        let g = &mut b.charts[0].set.gfx;
        assert_eq!((g.down, g.down_fill, g.up), (0xbf5fff, 255, 0x39ff14));
        g.down = 0xff4272;
        let mut b: BookFile = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        b.renew();
        assert_eq!(b.charts[0].set.gfx.down, 0xff4272);
        assert_eq!((Gfx::default().down, Gfx::default().down_fill, Gfx::default().up), (0xbf5fff, 0xbf5fff, 0x39ff14));
    }
    #[test]
    fn hidden_and_transparent_colours() {
        let g: Gfx = serde_json::from_str(r#"{"background":0,"grid":16777215}"#).unwrap();
        assert!(g.shown() == g && g.bars() == g);
        let g: Gfx = serde_json::from_str(r#"{"background":0,"grid":16777215,"veil":{"grid":{"pct":50},"text":{"hide":true},"border":{"pct":100},"up":{"hide":true},"down_fill":{"pct":100}}}"#).unwrap();
        let (s, b) = (g.shown(), g.bars());
        assert_eq!((s.grid, s.text, s.border, s.line), (0x7f7f7f, af_ui::NONE, af_ui::NONE, g.line));
        assert_eq!((b.up, b.up_fill, b.down, b.down_fill), (af_ui::NONE, g.up_fill, g.down, af_ui::NONE));
        assert_eq!((s.up, s.down_fill, g.left("grid"), g.left("text")), (g.up, g.down_fill, 0.5, 0.0));
        assert_eq!(af_ui::gfx::lerp(0xffffff, s.text, 0.5), af_ui::NONE);
        let mut c = af_ui::Canvas::new(8, 8);
        let all = af_ui::rect(0, 0, 8, 8);
        c.fill(all, 0x123456);
        c.fill(all, s.text);
        c.fill_a(all, s.text, 0.5);
        c.round(all, 2, Some(s.text), Some(s.text));
        c.line(0.0, 0.0, 8.0, 8.0, 2.0, s.text, 1.0);
        c.circle(4.0, 4.0, 3.0, 0.0, s.text, 1.0);
        assert!(c.pixels().iter().all(|p| *p == 0x123456));
    }
    #[test]
    fn looks_are_kept_without_the_chartbook() {
        let chart = |num| ChartFile { num, ..Default::default() };
        let file = BookFile { charts: vec![chart(1), chart(2)], active: 1 };
        let mut now = file.clone();
        assert!(new_looks(&file, &now).is_empty());
        let c = &mut now.charts[1];
        (c.set.own_gfx, c.set.gfx.down, c.set.draw, c.set.grid_v, c.look.width) = (true, 0x123456, 3, !c.set.grid_v, 0.4);
        (c.set.symbol, c.set.days) = ("NQH7-CME".into(), 77.0);
        let v = new_looks(&file, &now);
        assert_eq!(v.keys().collect::<Vec<_>>(), [&2]);
        let s: Settings = serde_json::from_str(&serde_json::to_string(&Settings { looks: [("a.afc".to_string(), v)].into(), ..Default::default() }).unwrap()).unwrap();
        let mut c = chart(2);
        wear(&s.looks["a.afc"][&2], &mut c.set, &mut c.look);
        let mut want = now.charts[1].clone();
        (want.set.symbol, want.set.days) = (String::new(), ChartSet::default().days);
        assert_eq!(c, want);
        assert_eq!(look_of(&c.set, &c.look).len(), LOOKS.len() + 2);
    }
    #[test]
    fn symbols_match_their_pattern() {
        assert!(pattern_fits("ES?#-CME", "ESH7-CME") && pattern_fits("ES?#-CME", "ESZ26-CME") && pattern_fits("6E?#-CME", "6EH7-CME"));
        assert!(!pattern_fits("ES?#-CME", "MESH7-CME") && !pattern_fits("ES?#-CME", "ES-CME") && !pattern_fits("ES?#-CME", "ESH7-CBOT"));
    }
    #[test]
    fn prices_are_shown_in_their_format() {
        assert_eq!((show(7419.25, 13), show(-0.5, 12), show(110.515625, 2), show(110.515625, 5)), ("7419.25".into(), "-0.5".into(), "110'33".into(), "110'16.5".into()));
        assert_eq!((format_for(0.25), format_for(0.00005), format_for(1.0), format_for(0.1)), (13, 16, 11, 13));
        assert_eq!((show(110.0 + 3.5 / 32.0, format_for(0.015625)), show(107.0 + 8.25 / 32.0, format_for(0.0078125)), show(118.0 + 5.0 / 32.0, format_for(0.03125))), ("110'03.5".into(), "107'08.25".into(), "118'05".into()));
        assert_eq!((big(26_327.0), big(1682.0)), ("26.3K".into(), "1682".into()));
    }
    #[test]
    fn symbol_alerts_fire_when_their_condition_turns_true() {
        let run = |cmp: usize, v: &[f64]| { let mut a = SymAlert { cmp, value: 10.0, tick: 0.25, ..Default::default() }; v.iter().map(|x| a.check(*x) as u8).collect::<Vec<_>>() };
        assert_eq!(run(0, &[9.0, 11.0, 12.0, 9.0]), [0, 1, 0, 1]);
        assert_eq!(run(4, &[9.0, 10.0, 10.0, 11.0]), [0, 1, 0, 0]);
        assert_eq!(run(5, &[10.0, 11.0, 9.0, 10.0]), [1, 0, 0, 1]);
    }
    #[test]
    fn volumes_of_coins_are_shown_in_coins() {
        assert_eq!((vol(12_345.0), bigv(12_345.0)), ("12345".into(), "12.3K".into()));
        set_unit(0.00001);
        assert_eq!([vol(1_234_567.0), vol(123_456.0), vol(1.0), bigv(5e9), vol(0.0)], ["12.3", "1.23", "0.00001", "50.0K", "0"]);
        set_unit(1.0);
    }
    #[test]
    fn a_chart_scrolls_by_parts_of_a_bar_and_past_its_end() {
        let mut l = Look::default();
        assert_eq!(l.pos(), -6.0);
        l.set_pos(-20.25);
        l.to_end(true);
        assert_eq!(l.pos(), -21.0);
        l.to_end(false);
        assert_eq!(l.pos(), -6.0);
        for p in [-20.25, -0.5, 0.0, 0.75, 12.5] { l.set_pos(p); assert_eq!(l.pos(), p); assert!(l.off >= 0 && l.fill >= 0 && (0.0..1.0).contains(&l.frac)); }
    }
    #[test]
    fn unknown_and_missing_fields_do_not_break_a_file() {
        let b: BookFile = serde_json::from_str(r#"{"charts":[{"num":3,"set":{"symbol":"ESH7-CME","future_field":1}}]}"#).unwrap();
        assert_eq!((b.charts[0].num, b.charts[0].set.bar_set.as_str(), b.charts[0].look.spacing), (3, "0-1-0", 8.0));
        assert_eq!(collection_path("../../x"), Some(Path::new("Collections").join("x.json")));
    }
}
