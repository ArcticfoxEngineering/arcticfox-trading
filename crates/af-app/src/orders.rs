use crate::model::{show, Settings, Ticket};
use crate::trade::{self, kind_name, price_of, Attach, Extra, Trade};
use crate::App;
use af_core::*;
use af_ui::sys;

pub const MENU: u32 = 60_000;
pub const KEYS: u32 = 60_100;
const NAMES: [&str; 49] = [
    "Buy Market", "Sell Market", "Buy Limit", "Sell Limit", "Buy Stop", "Sell Stop", "Buy Stop-Limit", "Sell Stop-Limit", "Cancel All", "Flatten and Cancel", "Reverse and Cancel", "Move Stop to Breakeven",
    "Buy OCO Limit and Stop", "Sell OCO Limit and Stop", "OCO Buy Stop Sell Stop", "OCO Buy Stop Sell Stop (Auto-Set)", "OCO Buy Stop Limit Sell Stop Limit (Auto-Set)", "OCO Buy Stop Sell Stop at Market", "Send Attached Orders By Position",
    "OCO Buy Stop Limit Sell Stop Limit", "OCO Buy Limit Sell Limit", "OCO Buy Limit Sell Limit (Auto-Set)", "Send Attached Orders By Price", "Buy MIT", "Sell MIT", "Buy Trailing Stop", "Sell Trailing Stop", "Buy Trailing Stop-Limit", "Sell Trailing Stop-Limit",
    "Buy OCO Limit & Stop-Limit", "Sell OCO Limit & Stop-Limit", "Cancel Buy Orders", "Cancel Sell Orders", "Sell Triggered Stop", "Buy Triggered Stop", "Buy Limit Chase", "Sell Limit Chase", "Move Targets to Price", "Move Attached Stops to Price",
    "Buy Limit Touch Chase", "Sell Limit Touch Chase", "Sell Triggered Limit", "Buy Triggered Limit", "Sell Triggered Limit (Auto-Set)", "Buy Triggered Limit (Auto-Set)", "Buy Market if Touched - Client", "Sell Market if Touched - Client", "Buy Limit if Touched - Client", "Sell Limit if Touched - Client",
];
const KEY_NAMES: [(&str, &str); 67] = [
    ("Buy Market", "B"), ("Sell Market", "S"), ("Buy Bid", ""), ("Buy Ask", ""), ("Sell Bid", ""), ("Sell Ask", ""), ("Flatten and Cancel", "X"), ("Flatten Only", ""), ("Flatten All Positions - All Accounts", ""), ("Reverse and Cancel", "V"),
    ("Cancel Buy Orders", ""), ("Cancel Sell Orders", ""), ("Cancel All", "C"), ("Cancel Orders All Symbols - All Accounts", ""), ("Move To Break Even", ""), ("Order Quantity Button 1", ""), ("Order Quantity Button 2", ""), ("Order Quantity Button 3", ""),
    ("Order Quantity Button 4", ""), ("Order Quantity Button 5", ""), ("Order Quantity Button 6", ""), ("Non-attached Limit Order Tick Up", ""), ("Non-attached Limit Order Tick Down", ""), ("Target Order Tick Up", ""), ("Target Order Tick Down", ""),
    ("Stop Order Tick Up", ""), ("Stop Order Tick Down", ""), ("Buy Bid - 1 Tick", ""), ("Buy Bid - 2 Tick", ""), ("Buy Bid - 3 Tick", ""), ("Buy Bid + 1 Tick", ""), ("Sell Ask + 1 Tick", ""), ("Sell Ask + 2 Tick", ""), ("Sell Ask + 3 Tick", ""), ("Sell Ask - 1 Tick", ""),
    ("Buy Stop Ask + 1 Tick", ""), ("Buy Stop Ask + 2 Tick", ""), ("Buy Stop Ask + 3 Tick", ""), ("Sell Stop Bid - 1 Tick", ""), ("Sell Stop Bid - 2 Tick", ""), ("Sell Stop Bid - 3 Tick", ""), ("Buy Stop-Limit Ask + 1 Tick", ""), ("Buy Stop-Limit Ask + 2 Tick", ""),
    ("Buy Stop-Limit Ask + 3 Tick", ""), ("Sell Stop-Limit Bid - 1 Tick", ""), ("Sell Stop-Limit Bid - 2 Tick", ""), ("Sell Stop-Limit Bid - 3 Tick", ""), ("Use Attached Orders", ""), ("Send Attached Orders - Position", ""), ("Enable Confirmation For Buy Sell", ""),
    ("Buy Send Attached Orders - Position", ""), ("Sell Send Attached Orders - Position", ""), ("Save Trade Window Configuration", ""), ("Load Trade Window Configuration", ""), ("Support Scale In", ""), ("Support Scale Out", ""), ("Maintain Same Quantity in OCA Group", ""),
    ("Cancel Orders on Flat Position", ""), ("Use Limit Orders on Chart DOM", ""), ("Use Market if Touched Orders on Chart DOM", ""), ("Use Limit Chase Orders on Chart DOM", ""), ("Use Stop Orders on Chart DOM", ""), ("Use Stop-Limit Orders on Chart DOM", ""),
    ("Use Trailing Stop Orders on Chart DOM", ""), ("Use Trailing Stop-Limit Orders on Chart DOM", ""),
    ("Enable Confirmation For Order Change", ""), ("Enable Confirmation For Order Cancel", ""),
];
const NEAR: [u32; 3] = [2, 23, 35];
const FAR: [u32; 4] = [4, 6, 25, 27];
const SAVED: &str = "trade-window.json";
pub fn is_on(n: u32, t: &Ticket, s: &Settings) -> bool {
    match n {
        47 => t.attach,
        49 => s.confirm,
        65 => s.confirm_change,
        66 => s.confirm_cancel,
        54 => t.rules.scale_in,
        55 => t.rules.scale_out,
        56 => t.rules.same,
        57 => t.rules.flat,
        58..=60 => t.dom_near.min(2) == n as usize - 58,
        61..=64 => t.dom_far.min(3) == n as usize - 61,
        _ => false,
    }
}
const TWO: [u32; 11] = [12, 13, 14, 19, 20, 29, 30, 33, 34, 41, 42];

pub fn menu() -> Vec<u32> {
    (0..11).map(|k| MENU + k).chain([0, 33564, 33576, 32794, 32804]).collect()
}
pub fn name(id: u32) -> Option<&'static str> {
    match id {
        MENU..=60_099 => NAMES.get((id - MENU) as usize).copied(),
        KEYS..=60_199 => KEY_NAMES.get((id - KEYS) as usize).map(|k| k.0),
        _ => None,
    }
}
pub fn keys() -> impl Iterator<Item = (u32, String, &'static str)> {
    KEY_NAMES.iter().enumerate().map(|(k, n)| (KEYS + k as u32, format!("Trading Keyboard Shortcuts > {}", n.0), n.1))
}
pub fn entries() -> impl Iterator<Item = (u32, String)> {
    NAMES.iter().enumerate().map(|(k, n)| (MENU + k as u32, format!("Trade Menu > {n}")))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Send {
    pub chart: u32,
    pub side: Side,
    pub qty: u32,
    pub kind: OrderKind,
    pub att: Attach,
    pub x: Extra,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Work {
    Cancel(String),
    CancelAll(String),
    CancelSide(String, Side),
    Change(String, Option<Ticks>, Option<u32>),
    Exits(String, bool, Ticks),
    Nudge(String, u32, i64),
    Even(String, i64),
}
impl Work {
    fn question(&self, t: &Trade, s: &Settings) -> Option<String> {
        use Work::*;
        if !if matches!(self, Cancel(_) | CancelAll(_) | CancelSide(..)) { s.confirm_cancel } else { s.confirm_change } { return None; }
        let one = |tag: &String| t.working("").find(|o| o.client_tag == *tag);
        let text = |o: &OrderState| format!("order {}: {:?} {} {} {}{}", o.client_tag, o.req.side, o.req.qty, o.req.sym, t.kind(o), trade::price(o).map_or(String::new(), |p| format!(" at {}", t.text(&o.req.sym, p))));
        let count = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}{}", if n == 1 { "" } else { "s" }));
        let of = |sym: &str| if sym.is_empty() { " of all symbols".into() } else { format!(" of {sym}") };
        Some(match self {
            Cancel(tag) => format!("Cancel {}", text(one(tag)?)),
            CancelAll(sym) => format!("Cancel {}{}", count(t.working(sym).count(), "order")?, of(sym)),
            CancelSide(sym, side) => format!("Cancel {}{}", count(t.working(sym).filter(|o| o.req.side == *side).count(), &format!("{side:?} order"))?, of(sym)),
            Change(tag, px, qty) => {
                let o = one(tag)?;
                let (px, qty) = (px.filter(|p| trade::price(o) != Some(*p)), qty.filter(|q| *q != o.req.qty));
                if px.is_none() && qty.is_none() { return None; }
                format!("Change {}\nto{}{}", text(o), qty.map_or(String::new(), |q| format!(" quantity {q}")), px.map_or(String::new(), |p| format!(" price {}", t.text(&o.req.sym, p))))
            }
            Exits(sym, stops, px) => format!("Move {}{} to {}", count(t.picked(sym, 1 + *stops as u32).len(), if *stops { "stop" } else { "target" })?, of(sym), t.text(sym, *px)),
            Nudge(sym, which, by) => format!("Move {}{} by {by:+} tick", count(t.picked(sym, *which).len(), ["limit order", "target", "stop"][*which as usize])?, of(sym)),
            Even(sym, plus) => { t.position(sym).filter(|p| p.net_qty != 0)?; format!("Move the stops{} to break even {plus:+}", of(sym)) }
        })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Second {
    pub chart: u32,
    n: u32,
    first: Ticks,
}

fn misplaced(side: Side, kind: &OrderKind, last: Ticks) -> Option<&'static str> {
    match (side, kind) {
        (Side::Buy, OrderKind::Limit(p)) if *p > last => Some("A buy limit order has to be at or below the last price"),
        (Side::Sell, OrderKind::Limit(p)) if *p < last => Some("A sell limit order has to be at or above the last price"),
        (Side::Buy, OrderKind::Stop(p) | OrderKind::StopLimit { stop: p, .. }) if *p < last => Some("A buy stop order has to be at or above the last price"),
        (Side::Sell, OrderKind::Stop(p) | OrderKind::StopLimit { stop: p, .. }) if *p > last => Some("A sell stop order has to be at or below the last price"),
        _ => None,
    }
}
fn build(n: u32, px: Ticks, second: Option<Ticks>, last: Ticks, limit: i64, far: i64) -> (Vec<(Side, OrderKind, Extra)>, bool) {
    let (buy, sell, no) = (Side::Buy, Side::Sell, Extra::default());
    let sl = |s: Side, p: Ticks| OrderKind::StopLimit { stop: p, limit: p + s.sign() as i64 * limit };
    let other = second.unwrap_or(2 * last - px);
    let (lo, hi) = (px.min(other), px.max(other));
    let side = |first: Side| if (n % 2 == 0) == (first == buy) { buy } else { sell };
    let trail = Extra { trail: (px - last).abs(), ..no };
    match n {
        0 | 1 => (vec![(side(buy), OrderKind::Market, no)], false),
        2 | 3 => (vec![(side(buy), OrderKind::Limit(px), no)], false),
        4 | 5 => (vec![(side(buy), OrderKind::Stop(px), no)], false),
        6 | 7 => (vec![(side(buy), sl(side(buy), px), no)], false),
        12 => (vec![(buy, OrderKind::Limit(lo), no), (buy, OrderKind::Stop(hi), no)], true),
        13 => (vec![(sell, OrderKind::Limit(hi), no), (sell, OrderKind::Stop(lo), no)], true),
        14 | 15 => (vec![(buy, OrderKind::Stop(hi), no), (sell, OrderKind::Stop(lo), no)], true),
        16 | 19 => (vec![(buy, sl(buy, hi), no), (sell, sl(sell, lo), no)], true),
        17 => (vec![(buy, OrderKind::Stop(last + far.max(1)), no), (sell, OrderKind::Stop(last - far.max(1)), no)], true),
        20 | 21 => (vec![(buy, OrderKind::Limit(lo), no), (sell, OrderKind::Limit(hi), no)], true),
        23 | 24 | 45 | 46 => (vec![(side(sell), OrderKind::Limit(px), Extra { touch: true, ..no })], false),
        25 | 26 => (vec![(side(sell), OrderKind::Stop(px), trail)], false),
        27 | 28 => (vec![(side(sell), sl(side(sell), px), trail)], false),
        29 => (vec![(buy, OrderKind::Limit(lo), no), (buy, sl(buy, hi), no)], true),
        30 => (vec![(sell, OrderKind::Limit(hi), no), (sell, sl(sell, lo), no)], true),
        33 | 34 => (vec![(side(buy), OrderKind::Stop(other), Extra { trigger: Some(px), ..no })], false),
        35 | 36 => (vec![(side(sell), OrderKind::Limit(px), Extra { chase: far, ..no })], false),
        39 | 40 => (vec![(side(sell), OrderKind::Limit(px), Extra { chase: far, shy: true, ..no })], false),
        41 | 42 => (vec![(side(buy), OrderKind::Limit(other), Extra { trigger: Some(px), ..no })], false),
        43 | 44 => { let s = side(buy); (vec![(s, OrderKind::Limit(px + s.sign() as i64 * limit), Extra { trigger: Some(px), ..no })], false) }
        47 | 48 => (vec![(side(sell), OrderKind::Limit(px), Extra { trigger: Some(px), ..no })], false),
        _ => (vec![], false),
    }
}

pub fn obey(t: &mut Trade, sym: &str, tick: f64, o: &af_sdk_sys::AfOrder) -> Option<(Side, u32, OrderKind, Attach)> {
    let px = |p: f64| (p / tick).round() as i64;
    match o.action {
        af_sdk_sys::AF_ORDER_FLATTEN => t.flatten(sym),
        af_sdk_sys::AF_ORDER_CANCEL => t.cancel_all(sym),
        af_sdk_sys::AF_ORDER_MOVE => { t.move_exits(sym, o.kind != 1, px(o.price)); }
        _ => {
            let kind = match o.kind { 1 => OrderKind::Limit(px(o.price)), 2 => OrderKind::Stop(px(o.price)), 3 => OrderKind::StopLimit { stop: px(o.price), limit: px(o.limit) }, _ => OrderKind::Market };
            return Some((if o.qty < 0.0 { Side::Sell } else { Side::Buy }, o.qty.abs().round() as u32, kind, Attach::one(px(o.target.abs()), px(o.stop.abs()))));
        }
    }
    None
}

impl App {
    pub fn price_at(&self, k: u32, y: i32) -> Option<Ticks> {
        let c = self.charts.get(&k)?;
        if let Some(f) = &c.flow { return Some(f.price((y - c.lay.plot.y) as f32).round() as i64); }
        c.lay.geos.first().map(|g| (g.1.val(y as f32) / c.set.tick).round() as i64)
    }
    pub fn market(&self, k: u32) -> (Option<Ticks>, Option<Ticks>, Option<Ticks>) {
        let c = &self.charts[&k];
        if c.replay.is_some() { let l = c.s.bars.last().map(|b| b.c); return (l, l.map(|l| l + 1), l); }
        let h = self.data.hubs.get(&c.trade_symbol()).or(self.data.hubs.get(&c.set.symbol));
        (h.and_then(|h| h.bid()).map(|b| b.0), h.and_then(|h| h.ask()).map(|b| b.0), h.and_then(|h| h.last.as_ref()).map(|l| l.px).or(c.s.bars.last().map(|b| b.c)))
    }
    pub fn order_cmd(&mut self, id: u32) {
        let s = &mut self.set;
        if let Some((on, what)) = match id.wrapping_sub(KEYS) { 49 => Some((&mut s.confirm, "Orders")), 65 => Some((&mut s.confirm_change, "Changes of orders")), 66 => Some((&mut s.confirm_cancel, "Cancellations of orders")), _ => None } {
            *on ^= true;
            let t = format!("{what} {}", if *on { "have to be confirmed" } else { "are not confirmed" });
            self.save_settings();
            self.redraw_dlg(|_| true);
            return self.say(t);
        }
        let Some(k) = self.active() else { return };
        if id >= KEYS { self.order_key(k, id - KEYS); } else {
            let Some(px) = self.ctx_at.filter(|c| c.0 == k).and_then(|c| self.price_at(k, c.2)) else { return self.say("Open the menu on the chart, at the price of the order") };
            self.order_at(k, id - MENU, px, None);
        }
        self.redraw_all();
    }
    pub fn second_click(&mut self, k: u32, y: i32) -> bool {
        let Some(s) = self.second.take() else { return false };
        match self.price_at(k, y).filter(|_| s.chart == k) { Some(px) => self.order_at(k, s.n, s.first, Some(px)), None => self.say(format!("{} ended", NAMES[s.n as usize])) }
        self.redraw_all();
        true
    }
    fn order_at(&mut self, k: u32, n: u32, px: Ticks, second: Option<Ticks>) {
        self.account(Some(k));
        let c = &self.charts[&k];
        let (sym, t, look) = (c.trade_symbol(), c.ticket, (c.set.tick, c.set.format));
        let Some(last) = self.market(k).2 else { return self.say("There is no market yet") };
        match n {
            8 => return self.work(Work::CancelAll(sym)),
            9 => return self.trade.flatten(&sym),
            10 => return self.reverse(&sym, t.attached()),
            11 => return self.work(Work::Even(sym, t.plus as i64)),
            18 | 22 => { let r = self.trade.protect(&sym, t.orders(), (n == 22).then_some(px)); return self.say(r.unwrap_or_else(|e| e)); }
            31 | 32 => return self.work(Work::CancelSide(sym, if n == 31 { Side::Buy } else { Side::Sell })),
            37 | 38 => return self.work(Work::Exits(sym, n == 38, px)),
            _ => {}
        }
        let what = NAMES[n as usize];
        if second.is_none() && TWO.contains(&n) {
            self.second = Some(Second { chart: k, n, first: px });
            let at = show(px as f64 * look.0, look.1);
            return self.say(if n > 30 { format!("{what}: {at} is the trigger. Click the price of the order now, Esc ends it") } else { format!("{what}: {at} is the first price. Click the other one now, Esc ends it") });
        }
        let (v, oco) = build(n, px, second, last, t.limit.max(0.0) as i64, t.chase.max(1.0) as i64);
        if let Some(e) = v.iter().filter(|o| o.2.trigger.is_none()).find_map(|o| misplaced(o.0, &o.1, last)) { self.sound(3); return self.say(e); }
        if matches!(n, 25..=28) && px == last { return self.say("A trailing stop needs a distance to the last price"); }
        let (qty, att) = (t.qty.max(1.0) as u32, t.attached());
        self.send(v.into_iter().map(|(side, kind, x)| Send { chart: k, side, qty, kind, att, x }).collect(), oco);
    }
    fn order_key(&mut self, k: u32, n: u32) {
        self.account(Some(k));
        let c = self.charts.get_mut(&k).unwrap();
        let (sym, t) = (c.trade_symbol(), c.ticket);
        let i = n as i64;
        match n {
            6 => return self.trade.flatten(&sym),
            7 => return self.trade.close_only(&sym),
            8 => return self.trade.flatten(""),
            9 => return self.reverse(&sym, t.attached()),
            10 | 11 => return self.work(Work::CancelSide(sym, if n == 10 { Side::Buy } else { Side::Sell })),
            12 => return self.work(Work::CancelAll(sym)),
            13 => return self.work(Work::CancelAll(String::new())),
            14 => return self.work(Work::Even(sym, t.plus as i64)),
            15..=20 => { c.ticket.qty = t.buttons[n as usize - 15].max(1.0); let q = c.ticket.qty; return self.say(format!("Order quantity {q}")); }
            21..=26 => return self.work(Work::Nudge(sym, (n - 21) / 2, if n % 2 == 1 { 1 } else { -1 })),
            47 => { c.ticket.attach ^= true; let on = c.ticket.attach; return self.say(if on { "Attached orders are used" } else { "Attached orders are not used" }); }
            48 => { let r = self.trade.protect(&sym, t.orders(), None); return self.say(r.unwrap_or_else(|e| e)); }
            50 | 51 => {
                let side = if n == 50 { 1 } else { -1 };
                if self.trade.position(&sym).is_some_and(|p| p.net_qty.signum() == -side) { return self.say(if n == 50 { "The position is short" } else { "The position is long" }); }
                let r = self.trade.protect(&sym, t.orders(), None);
                return self.say(r.unwrap_or_else(|e| e));
            }
            52 => {
                let r = serde_json::to_string_pretty(&t).map_err(|e| e.to_string()).and_then(|s| std::fs::write(self.root.join(SAVED), s).map_err(|e| e.to_string()));
                return self.say(match r { Ok(()) => format!("Trade window configuration saved to {SAVED}"), Err(e) => format!("{SAVED} could not be written: {e}") });
            }
            53 => {
                let r = std::fs::read_to_string(self.root.join(SAVED)).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Ticket>(&s).map_err(|e| e.to_string()));
                if let Ok(s) = r { (c.ticket, self.trade.rules) = (s, s.rules); }
                return self.say(match r { Ok(_) => "Trade window configuration loaded".into(), Err(e) => format!("{SAVED} could not be read: {e}") });
            }
            54..=64 => {
                let w = &mut c.ticket;
                match n { 54 => w.rules.scale_in ^= true, 55 => w.rules.scale_out ^= true, 56 => w.rules.same ^= true, 57 => w.rules.flat ^= true, 58..=60 => w.dom_near = n as usize - 58, _ => w.dom_far = n as usize - 61 }
                self.trade.rules = w.rules;
                let on = is_on(n, w, &self.set);
                return self.say(format!("{}: {}", KEY_NAMES[n as usize].0, if on { "on" } else { "off" }));
            }
            _ => {}
        }
        let (Some(bid), Some(ask), _) = self.market(k) else { return self.say("There is no bid and ask yet") };
        let (buy, sell) = (Side::Buy, Side::Sell);
        let sl = |s: Side, p: Ticks| OrderKind::StopLimit { stop: p, limit: p + s.sign() as i64 * t.limit.max(0.0) as i64 };
        let (side, kind) = match n {
            0 => (buy, OrderKind::Market),
            1 => (sell, OrderKind::Market),
            2 => (buy, OrderKind::Limit(bid)),
            3 => (buy, OrderKind::Limit(ask)),
            4 => (sell, OrderKind::Limit(bid)),
            5 => (sell, OrderKind::Limit(ask)),
            27..=29 => (buy, OrderKind::Limit(bid - (i - 26))),
            30 => (buy, OrderKind::Limit(bid + 1)),
            31..=33 => (sell, OrderKind::Limit(ask + (i - 30))),
            34 => (sell, OrderKind::Limit(ask - 1)),
            35..=37 => (buy, OrderKind::Stop(ask + (i - 34))),
            38..=40 => (sell, OrderKind::Stop(bid - (i - 37))),
            41..=43 => (buy, sl(buy, ask + (i - 40))),
            44..=46 => (sell, sl(sell, bid - (i - 43))),
            _ => return,
        };
        self.order(k, side, kind);
    }
    pub fn dom_order(&mut self, k: u32, px: Ticks, stop: bool) {
        let (t, last) = (self.charts[&k].ticket, self.market(k).2.unwrap_or(px));
        let n = if stop { FAR[t.dom_far.min(3)] } else { NEAR[t.dom_near.min(2)] };
        self.order_at(k, n + ((px <= last) == stop) as u32, px, None);
    }
    pub fn order(&mut self, k: u32, side: Side, kind: OrderKind) {
        let t = self.charts[&k].ticket;
        self.send(vec![Send { chart: k, side, qty: t.qty.max(1.0) as u32, kind, att: t.attached(), x: Extra::default() }], false);
    }
    pub fn send(&mut self, v: Vec<Send>, oco: bool) {
        if !self.set.confirm || v.is_empty() { return self.enter(v, oco); }
        if self.asking() { return; }
        let text = |o: &Send| {
            let c = &self.charts[&o.chart];
            let px = price_of(&o.kind).map_or(String::new(), |p| format!(" at {}", show(p as f64 * c.set.tick, c.set.format)));
            format!("{:?} {} {} {}{px}", o.side, o.qty, c.trade_symbol(), kind_name(&o.kind))
        };
        let t = format!("{} (simulated)?", v.iter().map(text).collect::<Vec<_>>().join(if oco { "\nor " } else { "\n" }));
        let replay = self.charts[&v[0].chart].replay.is_some();
        self.pending = (v, oco, replay);
        sys::ask(self.main, 7, "Confirm Order", &t);
    }
    fn asking(&mut self) -> bool {
        let on = self.doubt.is_some() || !self.pending.0.is_empty();
        if on { self.say("Answer the open question about an order first"); }
        on
    }
    pub fn work(&mut self, w: Work) {
        let Some(q) = w.question(&self.trade, &self.set) else { return self.work_now(w) };
        if self.asking() { return; }
        self.doubt = Some((self.trade.replay, w));
        sys::ask(self.main, 11, "Confirm Order", &format!("{q} (simulated{})?", if self.trade.replay { ", replay" } else { "" }));
    }
    pub fn reverse(&mut self, sym: &str, att: Attach) {
        if let Err(e) = self.trade.reverse(&self.set, sym, att) { self.sound(3); self.say(format!("The position was not reversed: {e}")); }
    }
    pub fn work_now(&mut self, w: Work) {
        match w {
            Work::Cancel(tag) => self.trade.cancel(&tag),
            Work::CancelAll(sym) => self.trade.cancel_all(&sym),
            Work::CancelSide(sym, side) => self.trade.cancel_side(&sym, side),
            Work::Change(tag, px, qty) => if let Err(e) = self.trade.change(&self.set, &tag, px, qty) { self.sound(3); self.say(format!("Order not changed: {e}")); },
            Work::Exits(sym, stops, px) => { let m = self.trade.move_exits(&sym, stops, px); self.say(format!("Moved {m} {}", if stops { "stops" } else { "targets" })); }
            Work::Nudge(sym, which, by) => { let m = self.trade.nudge(&sym, which, by); self.say(format!("Moved {m} orders")); }
            Work::Even(sym, plus) => { let r = self.trade.break_even(&sym, plus); self.say(r.unwrap_or_else(|e| e)); }
        }
        self.redraw_all();
    }
    pub fn enter(&mut self, v: Vec<Send>, oco: bool) {
        self.account(v.first().map(|o| o.chart));
        let g = if oco { self.trade.group() } else { 0 };
        for o in v {
            let Some(c) = self.charts.get(&o.chart) else { continue };
            let (sym, look, last, rules) = (c.trade_symbol(), c.set.look(), c.s.bars.last().map(|b| b.c), c.ticket.rules);
            self.account(Some(o.chart));
            self.trade.value(&sym, look, last);
            (self.trade.chart, self.trade.rules) = (o.chart, rules);
            let r = self.trade.place(&self.set, &sym, o.side, o.qty, o.kind, o.att, o.x, g);
            self.trade.chart = 0;
            match r {
                Ok(id) => {
                    self.say(format!("Simulated order {id}: {:?} {} {sym}", o.side, o.qty));
                    if oco && self.trade.orders.iter().any(|x| x.client_tag == id.to_string() && x.status == OrderStatus::Filled) { break; }
                }
                Err(e) => { self.sound(3); self.say(format!("Order rejected: {e}")); }
            }
        }
        self.redraw_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OrderKind::*;
    use Side::*;

    #[test]
    fn every_entry_has_a_name_and_keys_do_not_collide() {
        assert_eq!((name(MENU), name(MENU + 48), name(MENU + 49), name(KEYS + 49), name(KEYS + 67), name(33564)), (Some("Buy Market"), Some("Sell Limit if Touched - Client"), None, Some("Enable Confirmation For Buy Sell"), None, None));
        assert!(menu().iter().filter(|m| **m >= MENU).count() == 11 && keys().count() == 67 && entries().count() == 49);
        assert_eq!([65, 66].map(|n| name(KEYS + n).unwrap()), ["Enable Confirmation For Order Change", "Enable Confirmation For Order Cancel"]);
        for i in crate::cmd::items().filter(|i| (KEYS..=60_199).contains(&i.id)) { assert_eq!(Some(i.label), name(i.id)); }
        assert_eq!([54, 57, 58, 60, 61, 64].map(|n| name(KEYS + n).unwrap()), ["Support Scale In", "Cancel Orders on Flat Position", "Use Limit Orders on Chart DOM", "Use Limit Chase Orders on Chart DOM", "Use Stop Orders on Chart DOM", "Use Trailing Stop-Limit Orders on Chart DOM"]);
        for (k, n) in NEAR.iter().chain(&FAR).enumerate() { assert!(NAMES[*n as usize].starts_with("Buy ") && NAMES[*n as usize + 1].starts_with("Sell "), "{k}"); }
        let mut k: Vec<_> = keys().map(|k| k.2).filter(|k| !k.is_empty()).collect();
        k.sort();
        k.dedup();
        assert_eq!(k, ["B", "C", "S", "V", "X"]);
    }

    #[test]
    fn changes_and_cancellations_are_asked_for_on_their_own() {
        let (mut t, mut s) = (Trade::default(), Settings::default());
        t.value("ES", (0.25, 13, 12.5), Some(100));
        t.quote("ES", 100, 101);
        let tag = t.submit(&s, "ES", Buy, 2, Limit(96), Attach::default()).unwrap();
        let (cancel, change) = (Work::Cancel(tag.clone()), Work::Change(tag.clone(), Some(95), None));
        assert_eq!((cancel.question(&t, &s), change.question(&t, &s)), (None, None), "off at first");
        s.confirm_cancel = true;
        assert!(cancel.question(&t, &s).is_some_and(|q| q.contains("Buy 2 ES Lmt at 24.00")) && change.question(&t, &s).is_none());
        assert!(Work::CancelAll(String::new()).question(&t, &s).is_some_and(|q| q == "Cancel 1 order of all symbols") && Work::CancelSide("ES".into(), Sell).question(&t, &s).is_none());
        (s.confirm_cancel, s.confirm_change) = (false, true);
        assert!(cancel.question(&t, &s).is_none() && change.question(&t, &s).is_some_and(|q| q.ends_with("to price 23.75")));
        assert_eq!(Work::Change(tag.clone(), Some(96), Some(2)).question(&t, &s), None);
        assert!(Work::Nudge("ES".into(), 0, 1).question(&t, &s).is_some() && Work::Even("ES".into(), 0).question(&t, &s).is_none());
        t.cancel(&tag);
        assert_eq!(change.question(&t, &s), None);
        assert_eq!([49, 65, 66].map(|n| is_on(n, &Ticket::default(), &s)), [false, true, false]);
    }

    #[test]
    fn names_say_what_is_built() {
        for (n, what) in NAMES.iter().enumerate() {
            let n = n as u32;
            for px in [104, 96] {
                let (v, oco) = build(n, px, None, 100, 2, 5);
                if v.is_empty() { assert!(matches!(n, 8..=11 | 18 | 22 | 31 | 32 | 37 | 38), "{what}"); continue; }
                assert_eq!((v.len() == 2, oco), (what.contains("OCO"), what.contains("OCO")), "{what}");
                if !oco { assert_eq!(v[0].0, if what.starts_with("Buy") { Buy } else { Sell }, "{what}"); }
                if let Some(e) = v.iter().find(|o| what.contains("Stop") != matches!(o.1, Stop(_) | StopLimit { .. })) { assert!(oco && what.contains("Limit"), "{what}: {e:?}"); }
            }
            let (v, _) = build(n, 104, Some(96), 100, 2, 5);
            if v.len() == 2 { assert!(v.iter().all(|o| misplaced(o.0, &o.1, 100).is_none()), "{what}: {v:?}"); }
        }
    }

    #[test]
    fn prices_go_where_they_belong() {
        let no = Extra::default();
        assert_eq!(build(6, 104, None, 100, 2, 5).0, [(Buy, StopLimit { stop: 104, limit: 106 }, no)]);
        assert_eq!(build(7, 96, None, 100, 2, 5).0, [(Sell, StopLimit { stop: 96, limit: 94 }, no)]);
        for (a, b) in [(97, 108), (108, 97)] { assert_eq!(build(12, a, Some(b), 100, 0, 5).0, [(Buy, Limit(97), no), (Buy, Stop(108), no)]); }
        assert_eq!(build(15, 103, None, 100, 0, 5).0, [(Buy, Stop(103), no), (Sell, Stop(97), no)]);
        assert_eq!(build(17, 0, None, 100, 0, 5).0, [(Buy, Stop(105), no), (Sell, Stop(95), no)]);
        assert_eq!(build(26, 93, None, 100, 0, 5).0, [(Sell, Stop(93), Extra { trail: 7, ..no })]);
        assert_eq!(build(42, 96, Some(94), 100, 0, 5).0, [(Buy, Limit(94), Extra { trigger: Some(96), ..no })]);
        assert_eq!((misplaced(Buy, &Limit(101), 100).is_some(), misplaced(Buy, &Limit(100), 100), misplaced(Sell, &Stop(101), 100).is_some(), misplaced(Sell, &Market, 100)), (true, None, true, None));
    }
}
