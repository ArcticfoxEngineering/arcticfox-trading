
use crate::heat::host::{point, Module, Out};

const SECOND: i64 = 1_000_000_000;

#[derive(Debug, Clone, Copy)]
struct PriceBar {
    open: i32,
    high: i32,
    low: i32,
    close: i32,
}

impl PriceBar {
    const EMPTY: Self = Self { open: 0, high: 0, low: i32::MAX, close: 0 };

    fn has_data(&self) -> bool {
        self.close != 0
    }

    fn add_trade(&mut self, price: i32) {
        if self.open == 0 {
            self.open = price;
        }
        self.close = price;
        self.high = self.high.max(price);
        self.low = self.low.min(price);
    }

    fn merge(&mut self, other: &PriceBar) {
        if !other.has_data() {
            return;
        }
        if !self.has_data() {
            *self = *other;
        } else {
            self.close = other.close;
            self.high = self.high.max(other.high);
            self.low = self.low.min(other.low);
        }
    }

    fn roll(&mut self) {
        let c = self.close;
        *self = if self.has_data() { Self { open: c, high: c, low: c, close: c } } else { Self::EMPTY };
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AtrSettings {
    pub bar_units: i64,
    pub multiplier: f64,
    pub atr_period: i64,
    pub switch_ticks: i32,
}

impl Default for AtrSettings {
    fn default() -> Self {
        Self { bar_units: 30, multiplier: 3.0, atr_period: 15, switch_ticks: 3 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Trend {
    None,
    Up,
    Down,
}

struct Line {
    settings: AtrSettings,
    buy_name: String,
    sell_name: String,
    dot_names: [String; 2],
    marker_names: [String; 2],
    markers: bool,
    old: bool,
    offset: f64,
    buy: f64,
    sell: f64,
    trend: Trend,
    candles: i64,
    first_boundary_ns: i64,
    first_index: Option<i64>,
}

impl Line {
    fn new(number: usize, settings: AtrSettings) -> Self {
        Self {
            settings,
            buy_name: format!("Atr{number}LineBuy"),
            sell_name: format!("Atr{number}LineSell"),
            dot_names: ["Buy", "Sell"].map(|s| format!("Atr{number}Dots{s}")),
            marker_names: ["Buy", "Sell"].map(|s| format!("Atr{number}Marker{s}")),
            markers: false,
            old: false,
            offset: f64::NAN,
            buy: f64::NAN,
            sell: f64::NAN,
            trend: Trend::None,
            candles: 0,
            first_boundary_ns: 0,
            first_index: None,
        }
    }

    fn dot(&self, sell: bool, value: f64, out: &mut Out) {
        if self.markers {
            point(out, &self.dot_names[usize::from(sell)], f64::from(value as i32));
        }
    }

    fn start(&self, sell: bool, out: &mut Out) {
        let (name, value) = if sell { (&self.sell_name, self.sell) } else { (&self.buy_name, self.buy) };
        point(out, name, value);
        self.dot(sell, value, out);
        if self.markers {
            point(out, &self.marker_names[usize::from(sell)], f64::from(value as i32));
        }
    }

    fn check_flip(&mut self, bar: &PriceBar, out: &mut Out) {
        if self.offset.is_nan() || !bar.has_data() {
            return;
        }
        let (high, low, close) = (f64::from(bar.high), f64::from(bar.low), f64::from(bar.close));
        let switch = f64::from(self.settings.switch_ticks);
        match self.trend {
            Trend::Up => {
                if self.buy.is_nan() {
                    self.buy = close - self.offset;
                    self.start(false, out);
                } else if self.buy >= low + switch {
                    self.dot(false, self.buy, out);
                    point(out, &self.buy_name, self.buy);
                    point(out, &self.buy_name, f64::NAN);
                    let anchor = (self.buy - switch) as i32;
                    self.sell = if self.old { close } else { f64::from(anchor.min(bar.low)) } + self.offset;
                    self.buy = f64::NAN;
                    self.trend = Trend::Down;
                    self.start(true, out);
                } else if self.buy < high - self.offset {
                    self.buy = high - self.offset;
                    point(out, &self.buy_name, self.buy);
                }
            }
            Trend::Down => {
                if self.sell.is_nan() {
                    self.sell = close + self.offset;
                    self.start(true, out);
                } else if self.sell <= high - switch {
                    self.dot(true, self.sell, out);
                    point(out, &self.sell_name, self.sell);
                    point(out, &self.sell_name, f64::NAN);
                    let anchor = (self.sell + switch) as i32;
                    self.buy = if self.old { close } else { f64::from(anchor.max(bar.high)) } - self.offset;
                    self.sell = f64::NAN;
                    self.trend = Trend::Up;
                    self.start(false, out);
                } else if self.sell > low + self.offset {
                    self.sell = low + self.offset;
                    point(out, &self.sell_name, self.sell);
                }
            }
            Trend::None => {}
        }
    }

    fn on_history_bar(&mut self, now_ns: i64, history: &[PriceBar], out: &mut Out) {
        let index = history.len() as i64 - 1;
        let units = self.settings.bar_units.max(1);
        let first = match self.first_index {
            Some(first) => first,
            None if self.old => 0,
            None => {
                if self.first_boundary_ns == 0 {
                    let step = 10 * SECOND * units;
                    let mut boundary = step * (now_ns / step - 1);
                    while boundary < now_ns {
                        boundary += step;
                    }
                    self.first_boundary_ns = boundary;
                }
                if now_ns < self.first_boundary_ns {
                    return;
                }
                self.first_index = Some(index);
                index
            }
        };
        if (index - first) % units != 0 || index <= 0 {
            return;
        }
        if self.offset.is_nan() {
            point(out, &self.buy_name, f64::NAN);
            point(out, &self.sell_name, f64::NAN);
            self.offset = 0.0;
        }
        let bar = history[index as usize];
        if self.trend == Trend::None {
            self.trend = if bar.close > history[0].open { Trend::Up } else { Trend::Down };
        }
        self.candles += 1;
        let (high, low) = history
            .iter()
            .rev()
            .take(units as usize)
            .fold((0, i32::MAX), |(h, l), b| (h.max(b.high), l.min(b.low)));
        let range = if high != 0 && low != i32::MAX { high - low } else { 0 };
        let n = self.candles.min(self.settings.atr_period) as f64;
        let average = (self.offset * (n - 1.0) + f64::from(range) * self.settings.multiplier) / n;
        self.offset = (average + 0.5).floor();
        if bar.has_data() {
            let c = bar.close;
            self.check_flip(&PriceBar { open: c, high: c, low: c, close: c }, out);
            match self.trend {
                Trend::Up if !self.buy.is_nan() => self.dot(false, self.buy, out),
                Trend::Down if !self.sell.is_nan() => self.dot(true, self.sell, out),
                _ => {}
            }
        }
    }
}

pub struct TrendAtr {
    lines: [Line; 2],
    second: PriceBar,
    forming: PriceBar,
    history: Vec<PriceBar>,
    now_ns: i64,
    slot: Option<i64>,
    old: bool,
    calls: u32,
}

impl TrendAtr {
    pub fn new(first: AtrSettings, second: AtrSettings) -> Self {
        Self {
            lines: [Line::new(1, first), Line::new(2, second)],
            second: PriceBar::EMPTY,
            forming: PriceBar::EMPTY,
            history: Vec::new(),
            now_ns: 0,
            slot: None,
            old: false,
            calls: 0,
        }
    }

    pub fn with_markers(mut self) -> Self {
        for line in &mut self.lines {
            line.markers = true;
        }
        self
    }

    pub fn direction(&self) -> Option<bool> {
        match self.lines[0].trend {
            Trend::Up => Some(true),
            Trend::Down => Some(false),
            Trend::None => None,
        }
    }

    pub fn legacy(mut self) -> Self {
        self.old = true;
        for line in &mut self.lines {
            line.old = true;
        }
        self
    }
}

impl Module for TrendAtr {
    fn interval_ns(&self) -> Option<i64> {
        Some(SECOND)
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_time(&mut self, now_ns: i64) {
        self.now_ns = now_ns;
    }
    fn on_trade(&mut self, price: f64, size: i32, _out: &mut Out) {
        if size > 0 && price.is_finite() {
            self.second.add_trade(price as i32);
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        self.forming.merge(&self.second);
        for line in &mut self.lines {
            line.check_flip(&self.second, out);
        }
        self.second.roll();
        if self.old {
            self.calls += 1;
            if self.calls < 10 {
                return;
            }
            self.calls = 0;
        } else {
            let slot = self.now_ns / (10 * SECOND);
            if self.slot.replace(slot).is_none_or(|previous| previous == slot) {
                return;
            }
        }
        if self.forming.has_data() {
            self.history.push(self.forming);
            self.forming.roll();
        }
        if !self.history.is_empty() {
            for line in &mut self.lines {
                line.on_history_bar(self.now_ns, &self.history, out);
            }
        }
    }
}
