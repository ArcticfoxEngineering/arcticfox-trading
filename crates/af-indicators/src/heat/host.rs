pub type Out = Vec<(String, f64)>;

pub(crate) fn point(out: &mut Out, name: &str, value: f64) {
    out.push((name.to_string(), value));
}

#[derive(Debug, Clone, Copy)]
pub enum Mbo<'a> {
    Send { id: &'a str, is_bid: bool, price: i32, size: i32 },
    Replace { id: &'a str, price: i32, size: i32 },
    Cancel { id: &'a str },
}

pub trait Module {
    fn interval_ns(&self) -> Option<i64>;
    fn on_price_scale(&self) -> bool;
    fn on_trade(&mut self, _price: f64, _size: i32, _out: &mut Out) {}
    fn on_aggressor_trade(&mut self, price: f64, size: i32, _bid_aggressor: bool, out: &mut Out) {
        self.on_trade(price, size, out);
    }
    fn on_exec(&mut self, e: &crate::heat::explorer::Exec, out: &mut Out) {
        self.on_aggressor_trade(f64::from(e.price), e.size, e.bid_aggressor, out);
    }
    fn on_order_update(&mut self, _id: &str, _out: &mut Out) {}
    fn on_order_removed(&mut self, _id: &str, _out: &mut Out) {}
    fn needs_mbo(&self) -> bool {
        false
    }
    fn on_mbo(&mut self, _event: &Mbo, _out: &mut Out) {}
    fn on_depth_event(&mut self, _out: &mut Out) {}
    fn on_depth(&mut self, _is_bid: bool, _price: i32, _size: i32) {}
    fn on_bbo(&mut self, _bid: i32, _ask: i32) {}
    fn on_snapshot_end(&mut self) {}
    fn on_time(&mut self, _now_ns: i64) {}
    fn on_interval(&mut self, _out: &mut Out) {}
}

#[derive(Debug, Clone, Copy)]
pub struct Bar {
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
}

impl Default for Bar {
    fn default() -> Self {
        Self { open: f64::NAN, high: f64::NAN, low: f64::NAN, close: f64::NAN }
    }
}

impl Bar {
    pub fn add_trade(&mut self, price: f64) {
        if self.open.is_nan() {
            *self = Self { open: price, high: price, low: price, close: price };
            return;
        }
        self.high = self.high.max(price);
        self.low = self.low.min(price);
        self.close = price;
    }

    pub fn start_next(&mut self) {
        let c = self.close;
        *self = Self { open: c, high: c, low: c, close: c };
    }
}

pub(crate) const JAVA_MIN_VALUE: f64 = f64::from_bits(1);
