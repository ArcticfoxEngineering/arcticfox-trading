pub type Ticks = i64;
pub type Nanos = i64;
pub type SymbolId = String;

#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    pub id: SymbolId,
    pub exchange: String,
    pub tick_size: f64,
    pub point_value: f64,
}

impl Symbol {
    pub fn to_ticks(&self, px: f64) -> Ticks {
        (px / self.tick_size).round() as Ticks
    }
    pub fn to_px(&self, t: Ticks) -> f64 {
        t as f64 * self.tick_size
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Buy,
    Sell,
}
impl Side {
    pub fn opposite(self) -> Side {
        match self {
            Side::Buy => Side::Sell,
            Side::Sell => Side::Buy,
        }
    }
    pub fn sign(self) -> i32 {
        match self {
            Side::Buy => 1,
            Side::Sell => -1,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trade {
    pub sym: SymbolId,
    pub ts: Nanos,
    pub px: Ticks,
    pub qty: u32,
    pub aggressor: Side,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bbo {
    pub sym: SymbolId,
    pub ts: Nanos,
    pub bid: Ticks,
    pub bid_qty: u32,
    pub ask: Ticks,
    pub ask_qty: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DepthUpdate {
    pub sym: SymbolId,
    pub ts: Nanos,
    pub side: Side,
    pub px: Ticks,
    pub qty: u32,
}

#[derive(Debug, Clone)]
pub struct Bar {
    pub ts: Nanos,
    pub o: Ticks,
    pub h: Ticks,
    pub l: Ticks,
    pub c: Ticks,
    pub vol: u64,
    pub bid_vol: u64,
    pub ask_vol: u64,
    pub trades: u32,
    pub near: [i16; 2],
}
impl PartialEq for Bar {
    fn eq(&self, b: &Bar) -> bool { let k = |b: &Bar| (b.ts, b.o, b.h, b.l, b.c, b.vol, b.bid_vol, b.ask_vol, b.trades); k(self) == k(b) }
}
impl Bar {
    pub fn quoted(mut self, bid: Ticks, ask: Ticks) -> Bar {
        if bid < ask { if let (Ok(b), Ok(a)) = ((self.c - bid).try_into(), (ask - self.c).try_into()) { self.near = [b, a]; } }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hist {
    Ticks,
    M1,
    D1,
}

impl Bar {
    pub fn tick(ts: Nanos, px: Ticks, qty: u32, sell: bool) -> Bar {
        let q = qty as u64;
        Bar { ts, o: px, h: px, l: px, c: px, vol: q, bid_vol: if sell { q } else { 0 }, ask_vol: if sell { 0 } else { q }, trades: 1, near: [0; 2] }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sides {
    px: Ticks,
    sell: bool,
}
impl Sides {
    pub fn sold(&mut self, px: Ticks, known: Option<bool>, bid: Ticks, ask: Ticks) -> bool {
        let sell = known.unwrap_or(if ask != 0 && px >= ask { false } else if bid != 0 && px <= bid { true } else if self.px == 0 || px == self.px { self.sell } else { px < self.px });
        *self = Sides { px, sell };
        sell
    }
}
#[cfg(test)]
#[test]
fn a_side_is_found_from_the_prices() {
    let mut s = Sides::default();
    assert_eq!([s.sold(10, None, 10, 11), s.sold(11, None, 10, 11), s.sold(12, None, 0, 0), s.sold(12, None, 0, 0), s.sold(11, None, 0, 0), s.sold(11, None, 0, 0), s.sold(11, Some(false), 0, 0)], [true, false, false, false, true, true, false]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Stop,
    Iceberg,
    Liquidation,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Hidden {
    pub sym: SymbolId,
    pub ts: Nanos,
    pub px: Ticks,
    pub qty: u32,
    pub side: Side,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Single {
    pub sym: SymbolId,
    pub ts: Nanos,
    pub id: u64,
    pub side: Side,
    pub px: Ticks,
    pub qty: u32,
    pub gone: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub sym: SymbolId,
    pub ts: Nanos,
    pub px: Ticks,
    pub qty: u32,
    pub buy: bool,
    pub taker: u64,
    pub maker: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MdEvent {
    Trade(Trade),
    Hidden(Hidden),
    Bbo(Bbo),
    Depth(DepthUpdate),
    Order(Single),
    Fill(Fill),
    DepthSnapshotEnd(SymbolId),
    History { sym: SymbolId, kind: Hist, bars: Vec<Bar>, last: bool },
    Cut { sym: SymbolId, kind: Hist, from: Nanos, to: Nanos },
    Gap { sym: SymbolId, ts: Nanos },
    Tick { sym: SymbolId, tick: f64 },
}
fn level(px: Ticks, by: f64, side: Side) -> Ticks {
    let p = px as f64 * by;
    if by >= 1.0 { p.round() as Ticks } else if side == Side::Buy { (p + 1e-6).floor() as Ticks } else { (p - 1e-6).ceil() as Ticks }
}
#[derive(Default, Clone)]
pub struct Levels(pub [std::collections::BTreeMap<Ticks, u32>; 2]);
impl Levels {
    pub fn fit(&mut self, ev: &mut MdEvent, by: f64) {
        if let MdEvent::Depth(d) = ev {
            let m = &mut self.0[(d.side == Side::Sell) as usize];
            if d.qty == 0 { m.remove(&d.px); } else { m.insert(d.px, d.qty); }
            let p = level(d.px, by, d.side);
            let (a, b) = (((p - 1) as f64 / by).floor() as Ticks, ((p + 1) as f64 / by).ceil() as Ticks);
            d.qty = m.range(a..=b).filter(|x| level(*x.0, by, d.side) == p).fold(0u32, |s, x| s.saturating_add(*x.1));
        }
        ev.scale(by);
    }
}
impl MdEvent {
    pub fn scale(&mut self, by: f64) {
        let f = |p: &mut Ticks| *p = (*p as f64 * by).round() as Ticks;
        match self {
            MdEvent::Trade(t) => f(&mut t.px),
            MdEvent::Fill(x) => f(&mut x.px),
            MdEvent::Hidden(h) => f(&mut h.px),
            MdEvent::Depth(d) => d.px = level(d.px, by, d.side),
            MdEvent::Order(o) if o.px != Ticks::MIN => o.px = level(o.px, by, o.side),
            MdEvent::Bbo(b) => (b.bid, b.ask) = (level(b.bid, by, Side::Buy), level(b.ask, by, Side::Sell)),
            _ => {}
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub enum OrderKind {
    Market,
    Limit(Ticks),
    Stop(Ticks),
    StopLimit { stop: Ticks, limit: Ticks },
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct OrderRequest {
    pub client_tag: String,
    pub account: String,
    pub sym: SymbolId,
    pub side: Side,
    pub qty: u32,
    pub kind: OrderKind,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub enum OrderStatus {
    PendingNew,
    Working,
    PartFilled,
    Filled,
    Cancelled,
    Rejected(String),
    Unknown,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct OrderState {
    pub client_tag: String,
    pub basket_id: Option<String>,
    pub req: OrderRequest,
    pub status: OrderStatus,
    pub filled: u32,
    pub avg_px: Option<f64>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct Position {
    pub account: String,
    pub sym: SymbolId,
    pub net_qty: i32,
    pub avg_px: f64,
    pub open_pnl: f64,
    pub closed_pnl: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConnState {
    Connecting,
    Up,
    Down(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Plant {
    Ticker,
    Order,
    History,
    Pnl,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GwEvent {
    Order(OrderState),
    Fill { client_tag: String, px: Ticks, qty: u32 },
    Position(Position),
    AccountPnl { account: String, day_pnl: f64 },
    Connection(Plant, ConnState),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Opt {
    pub strike: f64,
    pub expiry: Nanos,
    pub call: bool,
    pub oi: f64,
    pub size: f64,
    pub iv: f64,
    pub price: f64,
    pub quote: f64,
    pub vol: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OptTrade {
    pub ts: Nanos,
    pub strike: f64,
    pub expiry: Nanos,
    pub call: bool,
    pub price: f64,
    pub qty: f64,
    pub size: f64,
    pub buy: bool,
    pub iv: f64,
    pub spot: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub symbol: String,
    pub exchange: String,
    pub description: String,
    pub tick_size: f64,
    pub point_value: f64,
    pub unit: f64,
}
