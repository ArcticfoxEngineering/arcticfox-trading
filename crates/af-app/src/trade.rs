use crate::data::now;
use crate::model::{show, Settings};
use af_core::*;
use std::collections::BTreeMap;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Fill {
    pub ts: Nanos,
    pub sym: String,
    pub side: Side,
    pub px: Ticks,
    pub qty: u32,
    pub tag: String,
}
pub fn matched(v: &[&Fill], lifo: bool) -> (Vec<bool>, Vec<(usize, usize)>) {
    let (mut exit, mut links, mut lots) = (vec![false; v.len()], vec![], std::collections::VecDeque::<(usize, u32)>::new());
    for (i, f) in v.iter().enumerate() {
        let mut left = f.qty;
        while left > 0 && lots.front().is_some_and(|l| v[l.0].side != f.side) {
            let l = if lifo { lots.back_mut() } else { lots.front_mut() }.unwrap();
            let n = left.min(l.1);
            links.push((l.0, i));
            (left, l.1) = (left - n, l.1 - n);
            if l.1 == 0 { if lifo { lots.pop_back(); } else { lots.pop_front(); } }
        }
        if left > 0 { lots.push_back((i, left)); } else { exit[i] = true; }
    }
    (exit, links)
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Attach {
    pub legs: [(u32, i64, i64); 3],
    pub trail: i64,
    pub after: i64,
    pub even: i64,
    pub plus: i64,
}
impl Attach {
    pub fn one(target: i64, stop: i64) -> Attach {
        Attach { legs: [(0, target, stop), (0, 0, 0), (0, 0, 0)], ..Default::default() }
    }
    fn parts(&self, qty: u32) -> Vec<(u32, i64, i64)> {
        let v: Vec<_> = self.legs.iter().filter(|l| l.1 > 0 || l.2 > 0).collect();
        let (mut left, mut out) = (qty, vec![]);
        for (k, l) in v.iter().enumerate() {
            let n = if l.0 == 0 || k + 1 == v.len() { left } else { l.0.min(left) };
            if n > 0 { out.push((n, l.1, l.2)); }
            left -= n;
        }
        out
    }
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Extra {
    pub trail: i64,
    pub after: i64,
    pub even: i64,
    pub plus: i64,
    pub touch: bool,
    pub trigger: Option<Ticks>,
    pub chase: i64,
    pub shy: bool,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
struct More {
    entered: Nanos,
    changed: Nanos,
    attach: Attach,
    group: u32,
    x: Extra,
    from: Ticks,
    best: Ticks,
    child: bool,
    chart: u32,
    up: bool,
    keep: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub scale_in: bool,
    pub scale_out: bool,
    pub same: bool,
    pub flat: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Trade {
    pub rules: Rules,
    #[serde(serialize_with = "only_live")]
    pub orders: Vec<OrderState>,
    pub fills: Vec<Fill>,
    pub pos: BTreeMap<String, Position>,
    #[serde(skip)]
    pub log: Vec<[String; 8]>,
    more: BTreeMap<String, More>,
    next: u32,
    #[serde(skip)]
    px: BTreeMap<String, (Ticks, Ticks)>,
    look: BTreeMap<String, (f64, usize, f64)>,
    wait: BTreeMap<String, f64>,
    #[serde(skip)]
    last: BTreeMap<String, Ticks>,
    #[serde(skip)]
    pub changed: bool,
    #[serde(skip)]
    pub filled: bool,
    #[serde(skip)]
    pub dirty: bool,
    #[serde(skip)]
    stuck: bool,
    #[serde(skip)]
    pub replay: bool,
    flat_day: u32,
    began: (u32, f64),
    #[serde(skip)]
    kept: ((usize, u32), String),
    #[serde(skip)]
    keep: bool,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub clock: Option<Nanos>,
    #[serde(skip)]
    pub chart: u32,
    entry: BTreeMap<String, u32>,
    names: BTreeMap<u32, String>,
}
const AWAY: u32 = 1 << 31;
pub const FILE: &str = "account.json";
fn only_live<S: serde::Serializer>(v: &[OrderState], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(v.iter().filter(|o| live(o)))
}

pub const ACCOUNT: &str = "Sim1";
pub fn turn(a: &mut Trade, b: &mut Trade, replay: bool) {
    if a.replay != replay { std::mem::swap(a, b); }
}
pub fn both<'a>(a: &'a mut Trade, b: &'a mut Trade) -> (&'a mut Trade, &'a mut Trade) {
    if a.replay { (b, a) } else { (a, b) }
}
pub const TYPES: [&str; 8] = ["Market", "Limit", "Stop", "Stop Limit", "Market If Touched", "Trailing Stop", "Trailing Stop Limit", "Limit Chase"];

pub fn price(o: &OrderState) -> Option<Ticks> {
    price_of(&o.req.kind)
}
pub fn price_of(k: &OrderKind) -> Option<Ticks> {
    match k {
        OrderKind::Limit(p) | OrderKind::Stop(p) => Some(*p),
        OrderKind::StopLimit { stop, .. } => Some(*stop),
        OrderKind::Market => None,
    }
}
pub fn kind_name(k: &OrderKind) -> &'static str {
    match k {
        OrderKind::Market => "Mkt",
        OrderKind::Limit(_) => "Lmt",
        OrderKind::Stop(_) => "Stp",
        OrderKind::StopLimit { .. } => "StpLmt",
    }
}
fn live(o: &OrderState) -> bool {
    matches!(o.status, OrderStatus::Working | OrderStatus::PartFilled | OrderStatus::PendingNew)
}

impl Trade {
    pub fn replays() -> Trade {
        Trade { replay: true, next: 1_000_000, ..Default::default() }
    }
    pub fn name(&self) -> String {
        format!("{ACCOUNT}{}", if self.replay { " Replay" } else { "" })
    }
    pub fn load(p: &std::path::Path) -> (Trade, String) {
        let text = std::fs::read(p);
        let none = text.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        let mut t: Trade = match serde_json::from_slice(&text.unwrap_or_default()) {
            Ok(t) => t,
            Err(e) => {
                crate::audit::flat(now(), false);
                let mut t = Trade { dirty: true, ..Default::default() };
                if none { return (t, String::new()); }
                let bad = p.with_file_name(format!("account-damaged-{}.json", now()));
                let r = std::fs::rename(p, &bad);
                t.stuck = r.is_err();
                return (t, format!("The simulated account could not be read ({e}). It starts flat, without orders. {}", match r { Ok(()) => format!("The file is kept as {}", bad.display()), Err(e) => format!("{} could not be renamed ({e}): the account is not saved", p.display()) }));
            }
        };
        t.slim();
        let away: BTreeMap<u32, u32> = t.names.keys().copied().zip(AWAY..).collect();
        for c in t.more.values_mut().map(|m| &mut m.chart).chain(t.entry.values_mut()) { *c = away.get(c).copied().unwrap_or(0); }
        t.names = std::mem::take(&mut t.names).into_values().zip(AWAY..).map(|(n, k)| (k, n)).collect();
        let was = std::mem::take(&mut t.wait);
        for (s, _) in t.needs() {
            let p = t.pos.get_mut(&s).map_or(0.0, |p| std::mem::take(&mut p.open_pnl));
            t.wait.insert(s.clone(), was.get(&s).copied().unwrap_or(p));
        }
        let (n, o) = (t.pos.values().filter(|p| p.net_qty != 0).count(), t.orders.len());
        let say = if n + o == 0 { String::new() } else { format!("Simulated account restored: {n} open positions, {o} working orders. Prices missed while the program was closed fill no orders: they go on with the next quote") };
        (t, say)
    }
    pub fn save(&mut self, p: &std::path::Path) -> std::io::Result<()> {
        if self.replay || self.quiet || self.stuck { return Ok(()); }
        if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
        crate::model::write_safe(p, &serde_json::to_string(self)?)?;
        self.dirty = false;
        Ok(())
    }
    pub fn meet(&mut self, open: &[(u32, String)]) {
        for (k, n) in open {
            if let Some(old) = self.names.iter().find(|x| *x.0 >= AWAY && x.1 == n).map(|x| *x.0) {
                self.names.remove(&old);
                for c in self.more.values_mut().map(|m| &mut m.chart).chain(self.entry.values_mut()).filter(|c| **c == old) { *c = *k; }
            }
            if self.entry.values().chain(self.more.values().map(|m| &m.chart)).any(|c| c == k) { self.names.insert(*k, n.clone()); }
        }
    }
    pub fn needs(&self) -> Vec<(String, f64)> {
        let v: std::collections::BTreeSet<&String> = self.pos.values().filter(|p| p.net_qty != 0).map(|p| &p.sym).chain(self.working("").map(|o| &o.req.sym)).collect();
        v.into_iter().map(|s| (s.clone(), self.look.get(s).map_or(0.01, |l| l.0))).collect()
    }
    pub fn waits(&self, sym: &str) -> bool {
        self.wait.contains_key(sym) && (self.pos.get(sym).is_some_and(|p| p.net_qty != 0) || self.working(sym).next().is_some())
    }
    pub fn worth(&self, sym: &str) -> f64 { self.look.get(sym).map_or(1.0, |l| l.2) }
    pub fn working<'a>(&'a self, sym: &'a str) -> impl Iterator<Item = &'a OrderState> + 'a {
        self.orders.iter().filter(move |o| live(o) && (sym.is_empty() || o.req.sym == sym))
    }
    pub fn shows(&self, tag: &str, chart: u32, only: bool) -> bool {
        !only || self.more.get(tag).is_some_and(|m| m.chart == chart)
    }
    pub fn group_of(&self, tag: &str) -> u32 { self.more.get(tag).map_or(0, |m| m.group) }
    pub fn position(&self, sym: &str) -> Option<&Position> {
        self.pos.get(sym)
    }
    pub fn valued(&self, p: &Position, average: usize) -> Position {
        if average > 1 || p.net_qty == 0 || self.waits(&p.sym) { return p.clone(); }
        let mut lots: std::collections::VecDeque<(Side, f64, u32)> = Default::default();
        for f in self.fills.iter().filter(|f| f.sym == p.sym) {
            let mut left = f.qty;
            while left > 0 && lots.front().is_some_and(|l| l.0 != f.side) {
                let l = if average == 0 { lots.back_mut() } else { lots.front_mut() }.unwrap();
                let n = left.min(l.2);
                (left, l.2) = (left - n, l.2 - n);
                if l.2 == 0 { if average == 0 { lots.pop_back(); } else { lots.pop_front(); } }
            }
            if left > 0 { lots.push_back((f.side, f.px as f64, left)); }
        }
        let n: u32 = lots.iter().map(|l| l.2).sum();
        if n as i32 != p.net_qty.abs() { return p.clone(); }
        let avg = lots.iter().map(|l| l.1 * l.2 as f64).sum::<f64>() / n as f64;
        let v = self.worth(&p.sym);
        Position { avg_px: avg, open_pnl: p.open_pnl + (p.avg_px - avg) * p.net_qty as f64 * v, closed_pnl: p.closed_pnl - (p.avg_px - avg) * p.net_qty as f64 * v, ..p.clone() }
    }
    pub fn times(&self, tag: &str) -> (Nanos, Nanos) {
        self.more.get(tag).map_or((0, 0), |m| (m.entered, m.changed))
    }
    pub fn child(&self, tag: &str) -> bool { self.more.get(tag).is_some_and(|m| m.child) }
    pub fn fees(&self, s: &Settings) -> f64 {
        self.fills.iter().fold(0.0, |t, f| t + f.qty as f64 * s.symbol(&f.sym).map_or(0.0, |x| x.commission))
    }
    pub fn guard(&mut self, s: &mut Settings, day: u32, secs: f64) -> Option<&'static str> {
        if self.began.0 != day { self.began = (day, if self.began.0 == 0 && !self.replay { -crate::audit::kept_day(day) } else { self.day_pl() - self.fees(s) }); self.dirty = true; }
        let at = (self.fills.len(), (secs / 60.0) as u32);
        if self.kept.0 != at && !self.replay {
            let line = format!("{day} {:.2}", self.today(s));
            if line != self.kept.1 { crate::audit::keep_day(&line); self.dirty = true; }
            self.kept = (at, line);
        }
        if s.loss_limit > 0.0 && !s.locked && self.today(s) <= -s.loss_limit {
            s.locked = true;
            if s.loss_flatten { self.flatten(""); }
            return Some("Daily loss limit reached: trading is locked");
        }
        if s.flat_time > 0.0 && secs >= s.flat_time && self.flat_day != day {
            (self.flat_day, self.dirty) = (day, true);
            if self.pos.values().any(|p| p.net_qty != 0) || self.working("").next().is_some() { self.flatten(""); return Some("Flatten time reached: positions flattened, orders canceled"); }
        }
        None
    }
    pub fn today(&self, s: &Settings) -> f64 { self.day_pl() - self.fees(s) - self.began.1 }
    pub fn day_pl(&self) -> f64 {
        self.pos.values().map(|p| p.open_pnl + p.closed_pnl).chain(self.wait.values().copied()).sum()
    }
    pub fn pl_text(&self, p: &Position, f: usize, tick: f64, value: f64) -> String {
        if self.waits(&p.sym) { return String::new(); }
        let ticks = p.open_pnl / value.max(1e-12);
        let per = ticks / p.net_qty.unsigned_abs().max(1) as f64;
        let pts = |v: f64| crate::model::cents(v * tick) + "P";
        let tk = |v: f64| format!("{v:.0}T");
        let cur = crate::model::cents(p.open_pnl) + "C";
        match f { 0 => String::new(), 1 => cur, 2 => pts(ticks), 3 => pts(per), 4 => tk(ticks), 5 => tk(per), 6 => format!("{cur} {}", pts(ticks)), 7 => format!("{cur} {}", pts(per)), 8 => format!("{cur} {}", tk(ticks)), _ => format!("{cur} {}", tk(per)) }
    }

    fn note(&mut self, what: &str, o: &OrderRequest, extra: &str) {
        if self.quiet { return; }
        self.dirty = true;
        let t = af_ui::sys::local_time();
        let qty = self.fills.last().filter(|_| what == "Fill").map_or(o.qty, |f| f.qty);
        self.log.push([format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t[0], t[1], t[2], t[3], t[4], t[5]), what.into(), o.sym.clone(), o.client_tag.clone(), format!("{:?}", o.side), qty.to_string(), kind_name(&o.kind).into(), extra.into()]);
        let fill = self.fills.last().filter(|_| what == "Fill").map(|f| { let (tick, _, value) = self.look.get(&f.sym).copied().unwrap_or((1.0, 0, 1.0)); (f.px as f64 * tick, tick, value, f.ts) });
        crate::audit::write(&crate::audit::Entry { ts: now(), what: format!("{}{what}", if self.replay { crate::audit::REPLAY } else { "" }), id: o.client_tag.clone(), sym: o.sym.clone(), side: o.side, qty, kind: kind_name(&o.kind).into(), info: extra.into(), fill });
        self.changed = true;
    }

    pub fn kind(&self, o: &OrderState) -> &'static str {
        let x = self.more.get(&o.client_tag).map_or(Extra::default(), |m| m.x);
        match (&o.req.kind, x) {
            (_, Extra { trigger: Some(_), .. }) => if matches!(o.req.kind, OrderKind::Limit(_)) { "TrgLmt" } else { "TrgStp" },
            (OrderKind::Stop(_), x) if x.trail > 0 => "TrlStp",
            (OrderKind::StopLimit { .. }, x) if x.trail > 0 => "TrlStpLmt",
            (OrderKind::Limit(_), x) if x.touch => "MIT",
            (OrderKind::Limit(_), x) if x.chase > 0 => "LmtChase",
            (k, _) => kind_name(k),
        }
    }
    pub fn group(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
    pub fn submit(&mut self, s: &Settings, sym: &str, side: Side, qty: u32, kind: OrderKind, attach: Attach) -> Result<String, String> {
        self.place(s, sym, side, qty, kind, attach, Extra::default(), 0)
    }
    fn over(&self, s: &Settings, sym: &str, side: Side, qty: u32, group: u32, old: &str) -> Option<String> {
        let net = self.pos.get(sym).map_or(0, |p| p.net_qty);
        if net != 0 && net.signum() != side.sign() && qty <= net.unsigned_abs() { return None; }
        let open: i32 = self.working(sym).filter(|o| o.client_tag != old && o.req.side == side && (group == 0 || self.more.get(&o.client_tag).is_none_or(|m| m.group != group))).map(|o| (o.req.qty - o.filled) as i32).sum();
        let after = (net as i64 + side.sign() as i64 * (qty as i64 + open as i64)).abs();
        if after > 1 << 30 { return Some(format!("The quantity {qty} is too large")); }
        if s.no_add_loss && net.signum() == side.sign() && self.pos[sym].open_pnl < 0.0 { return Some(format!("The position in {sym} has an open loss and may not grow")); }
        let (most, far) = s.limits(sym);
        if qty as f64 > most { return Some(format!("The quantity is above the maximum of {most} for {sym}")); }
        (far > 0.0 && after as f64 > far).then(|| format!("The position in {sym} could reach {after}, the maximum is {far}"))
    }
    pub fn change(&mut self, s: &Settings, tag: &str, px: Option<Ticks>, qty: Option<u32>) -> Result<(), String> {
        if let Some((o, q)) = self.working("").find(|o| o.client_tag == tag).zip(qty).filter(|(o, q)| *q > o.req.qty) {
            if let Some(e) = self.over(s, &o.req.sym, o.req.side, q, self.more.get(tag).map_or(0, |m| m.group), tag) { return Err(e); }
        }
        self.modify(tag, px, qty);
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn place(&mut self, s: &Settings, sym: &str, side: Side, qty: u32, kind: OrderKind, attach: Attach, x: Extra, group: u32) -> Result<String, String> {
        self.next += 1;
        let req = OrderRequest { client_tag: format!("{}", self.next), account: ACCOUNT.into(), sym: sym.into(), side, qty, kind };
        let net = self.pos.get(sym).map_or(0, |p| p.net_qty);
        let reduces = net != 0 && net.signum() != side.sign() && qty <= net.unsigned_abs();
        let bad = if s.locked { "Trading is locked (Trade > Trading Locked)".into() } else if qty == 0 { "The quantity is 0".into() } else if let Some(e) = self.over(s, sym, side, qty, group, "") { e } else if let Some(e) = self.barred(s, qty, &attach).filter(|_| !reduces) { e } else if !self.px.contains_key(sym) { "There is no market price for this symbol yet".into() } else { String::new() };
        if !bad.is_empty() {
            self.note("Order rejected", &req, &bad);
            self.orders.push(OrderState { client_tag: req.client_tag.clone(), basket_id: None, status: OrderStatus::Rejected(bad.clone()), req, filled: 0, avg_px: None });
            return Err(bad);
        }
        let tag = req.client_tag.clone();
        let (b, a) = self.px[sym];
        let from = self.last.get(sym).copied().unwrap_or(if side == Side::Buy { a } else { b });
        self.enter(req, attach, group, x, from, false);
        self.quote(sym, b, a);
        Ok(tag)
    }
    fn enter(&mut self, req: OrderRequest, attach: Attach, group: u32, x: Extra, from: Ticks, child: bool) {
        let t = now();
        let from = if let (true, OrderKind::Limit(p)) = (x.chase > 0, &req.kind) { *p } else { from };
        let chart = if child { self.entry.get(&req.sym).copied().unwrap_or(0) } else { self.entry.insert(req.sym.clone(), self.chart); self.chart };
        self.more.insert(req.client_tag.clone(), More { entered: t, changed: t, attach, group, chart, x, from, best: from, child, up: x.trigger.is_some_and(|p| p > from), keep: self.keep });
        let t = self.price_text(&req);
        self.note("Order entered", &req, &t);
        self.orders.push(OrderState { client_tag: req.client_tag.clone(), basket_id: None, status: OrderStatus::Working, req, filled: 0, avg_px: None });
    }
    pub fn cancel(&mut self, tag: &str) {
        let Some(k) = self.orders.iter().position(|o| o.client_tag == tag && live(o)) else { return };
        self.orders[k].status = OrderStatus::Cancelled;
        if let Some(m) = self.more.get_mut(tag) { m.changed = now(); }
        let r = self.orders[k].req.clone();
        self.note("Order canceled", &r, "");
    }
    pub fn cancel_all(&mut self, sym: &str) {
        let v: Vec<String> = self.working(sym).map(|o| o.client_tag.clone()).collect();
        for t in v { self.cancel(&t); }
    }
    pub fn cancel_side(&mut self, sym: &str, side: Side) {
        let v: Vec<String> = self.working(sym).filter(|o| o.req.side == side).map(|o| o.client_tag.clone()).collect();
        for t in v { self.cancel(&t); }
    }
    fn exits(&self, sym: &str, stops: bool) -> Vec<String> {
        let Some(n) = self.pos.get(sym).map(|p| p.net_qty).filter(|n| *n != 0) else { return vec![] };
        self.working(sym).filter(|o| (o.req.side == Side::Sell) == (n > 0) && matches!(o.req.kind, OrderKind::Stop(_) | OrderKind::StopLimit { .. }) == stops).map(|o| o.client_tag.clone()).collect()
    }
    pub fn move_exits(&mut self, sym: &str, stops: bool, px: Ticks) -> usize {
        let v = self.exits(sym, stops);
        for t in &v { self.modify(t, Some(px), None); }
        v.len()
    }
    pub fn picked(&self, sym: &str, which: u32) -> Vec<String> {
        match which { 0 => self.working(sym).filter(|o| matches!(o.req.kind, OrderKind::Limit(_)) && !self.more.get(&o.client_tag).is_some_and(|m| m.child)).map(|o| o.client_tag.clone()).collect(), k => self.exits(sym, k == 2) }
    }
    pub fn nudge(&mut self, sym: &str, which: u32, by: i64) -> usize {
        let v = self.picked(sym, which);
        for t in &v { if let Some(p) = self.orders.iter().find(|o| o.client_tag == *t).and_then(price) { self.modify(t, Some(p + by), None); } }
        v.len()
    }
    pub fn protect(&mut self, sym: &str, att: Attach, from: Option<Ticks>) -> Result<String, String> {
        let Some(p) = self.pos.get(sym).filter(|p| p.net_qty != 0).cloned() else { return Err("There is no open position".into()) };
        if att.parts(1).is_empty() { return Err("The trade window has no targets and stops".into()); }
        let side = if p.net_qty > 0 { Side::Buy } else { Side::Sell };
        self.bracket(sym, side, p.net_qty.unsigned_abs(), from.unwrap_or(p.avg_px.round() as i64), &att);
        if let Some((b, a)) = self.px.get(sym).copied() { self.quote(sym, b, a); }
        Ok("Attached orders entered".into())
    }
    pub fn close_only(&mut self, sym: &str) {
        if let Some(n) = self.pos.get(sym).map(|p| p.net_qty).filter(|n| *n != 0) { (self.keep = true, self.close(sym, n, 1, Attach::default()), self.keep = false); }
    }
    pub fn modify(&mut self, tag: &str, px: Option<Ticks>, qty: Option<u32>) {
        let Some(o) = self.orders.iter_mut().find(|o| o.client_tag == tag && live(o)) else { return };
        if let Some(p) = px {
            match &mut o.req.kind { OrderKind::Limit(x) | OrderKind::Stop(x) => *x = p, OrderKind::StopLimit { stop, limit } => { *limit += p - *stop; *stop = p; } OrderKind::Market => {} }
        }
        if let Some(q) = qty { o.req.qty = q.max(o.filled + 1); }
        let r = o.req.clone();
        if let Some(m) = self.more.get_mut(tag) { m.changed = now(); }
        let t = self.price_text(&r);
        self.note("Order modified", &r, &t);
        let group = self.more.get(tag).map_or(0, |m| m.group);
        if self.rules.same && qty.is_some() && group > 0 {
            let v: Vec<String> = self.orders.iter().filter(|o| live(o) && o.req.qty != r.qty && self.more.get(&o.client_tag).is_some_and(|m| m.group == group)).map(|o| o.client_tag.clone()).collect();
            for t in v { self.modify(&t, None, Some(r.qty)); }
        }
        if let Some((b, a)) = self.px.get(&r.sym).copied() { self.quote(&r.sym, b, a); }
    }
    pub fn flatten(&mut self, sym: &str) {
        self.cancel_all(sym);
        let v: Vec<(String, i32)> = self.pos.values().filter(|p| p.net_qty != 0 && (sym.is_empty() || p.sym == sym)).map(|p| (p.sym.clone(), p.net_qty)).collect();
        for (s, n) in v { self.close(&s, n, 1, Attach::default()); }
    }
    pub fn reverse(&mut self, s: &Settings, sym: &str, att: Attach) -> Result<(), String> {
        let Some(n) = self.pos.get(sym).map(|p| p.net_qty).filter(|n| *n != 0) else { self.cancel_all(sym); return Ok(()) };
        if let Some(e) = self.barred(s, n.unsigned_abs(), &att) { return Err(e); }
        self.cancel_all(sym);
        self.close(sym, n, 2, att);
        Ok(())
    }
    fn barred(&self, s: &Settings, qty: u32, att: &Attach) -> Option<String> {
        if s.locked { return Some("Trading is locked (Trade > Trading Locked)".into()); }
        let legs = att.parts(qty);
        if s.need_stop && (legs.is_empty() || legs.iter().any(|l| l.2 <= 0)) { return Some("The order needs an attached stop (Require Stop Loss in General Trade Settings)".into()); }
        (s.loss_limit > 0.0 && self.today(s) <= -s.loss_limit).then(|| format!("The daily loss limit of {} is reached", s.loss_limit))
    }
    pub fn break_even(&mut self, sym: &str, plus: i64) -> Result<String, String> {
        let Some(p) = self.pos.get(sym).filter(|p| p.net_qty != 0).cloned() else { return Err("There is no open position".into()) };
        let k = p.net_qty.signum() as i64;
        let at = if k > 0 { p.avg_px.ceil() } else { p.avg_px.floor() } as i64 + k * plus;
        let Some((b, a)) = self.px.get(sym).copied() else { return Err("There is no market price for this symbol yet".into()) };
        if if k > 0 { b <= at } else { a >= at } { return Err(format!("The market is not beyond {} yet", self.text(sym, at))); }
        let out = if k > 0 { Side::Sell } else { Side::Buy };
        let v: Vec<String> = self.working(sym).filter(|o| o.req.side == out && matches!(o.req.kind, OrderKind::Stop(_) | OrderKind::StopLimit { .. })).map(|o| o.client_tag.clone()).collect();
        if v.is_empty() {
            self.next += 1;
            self.enter(OrderRequest { client_tag: format!("{}", self.next), account: ACCOUNT.into(), sym: sym.into(), side: out, qty: p.net_qty.unsigned_abs(), kind: OrderKind::Stop(at) }, Attach::default(), 0, Extra::default(), at, true);
        }
        for t in &v { self.modify(t, Some(at), None); }
        Ok(format!("Stop at {}", self.text(sym, at)))
    }
    fn close(&mut self, sym: &str, net: i32, times: u32, att: Attach) {
        if !self.px.contains_key(sym) {
            let v: Vec<String> = self.working(sym).filter(|o| o.req.kind == OrderKind::Market && self.more.get(&o.client_tag).is_none_or(|m| m.x.trigger.is_none())).map(|o| o.client_tag.clone()).collect();
            for t in v { self.cancel(&t); }
        }
        self.next += 1;
        let req = OrderRequest { client_tag: format!("{}", self.next), account: ACCOUNT.into(), sym: sym.into(), side: if net > 0 { Side::Sell } else { Side::Buy }, qty: net.unsigned_abs() * times, kind: OrderKind::Market };
        self.enter(req, att, 0, Extra::default(), 0, false);
        if let Some((b, a)) = self.px.get(sym).copied() { self.quote(sym, b, a); }
    }
    pub fn clear(&mut self) {
        if !self.quiet { crate::audit::flat(now(), self.replay); }
        *self = Trade { next: self.next, began: (self.began.0, 0.0), flat_day: self.flat_day, replay: self.replay, quiet: self.quiet, stuck: self.stuck, dirty: true, px: std::mem::take(&mut self.px), look: std::mem::take(&mut self.look), changed: true, ..Default::default() };
    }

    pub fn quote(&mut self, sym: &str, bid: Ticks, ask: Ticks) {
        if (bid == 0 || ask == 0) && self.waits(sym) { return; }
        self.wait.remove(sym);
        let v = self.worth(sym);
        self.px.insert(sym.into(), (bid, ask));
        self.run(sym, bid, ask, None);
        if let Some(p) = self.pos.get_mut(sym).filter(|p| p.net_qty != 0) {
            let m = if p.net_qty > 0 { bid } else { ask } as f64;
            let n = (m - p.avg_px) * p.net_qty as f64 * v;
            if n != p.open_pnl { p.open_pnl = n; self.changed = true; }
        }
    }
    pub fn value(&mut self, sym: &str, (tick, fmt, tick_value): (f64, usize, f64), last: Option<Ticks>) {
        let l = (tick, fmt, tick_value);
        if self.look.insert(sym.into(), l) != Some(l) { self.dirty = true; }
        if self.waits(sym) || self.px.get(sym).is_some_and(|p| *p != (0, 0)) { return; }
        match last { Some(l) => self.px.insert(sym.into(), (l, l + 1)), None => self.px.remove(sym) };
    }
    pub fn print(&mut self, sym: &str, px: Ticks) {
        self.last.insert(sym.into(), px);
        if self.waits(sym) { self.quote(sym, px, px + 1); }
        if let Some((b, a)) = self.px.get(sym).copied() { self.run(sym, b, a, Some(px)); }
    }
    pub fn pass(&mut self, sym: &str, px: Ticks) {
        if let Some(x) = self.px.get_mut(sym) { (x.0, x.1) = (px - 1, px + 1); }
        self.print(sym, px);
        let v = self.worth(sym);
        if let Some(p) = self.pos.get_mut(sym).filter(|p| p.net_qty != 0) { p.open_pnl = (px as f64 - p.avg_px) * p.net_qty as f64 * v; }
    }
    pub fn slim(&mut self) {
        self.orders.retain(live);
        if self.more.len() > self.orders.len() { let v: std::collections::HashSet<String> = self.orders.iter().map(|o| o.client_tag.clone()).collect(); self.more.retain(|k, _| v.contains(k)); }
    }
    fn follow(&mut self, sym: &str, bid: Ticks, ask: Ticks, last: Ticks) {
        for o in self.orders.iter_mut().filter(|o| live(o) && o.req.sym == sym) {
            let Some(m) = self.more.get_mut(&o.client_tag).filter(|m| m.x != Extra::default()) else { continue };
            let buy = o.req.side == Side::Buy;
            if let Some(t) = m.x.trigger {
                if if m.up { last >= t } else { last <= t } { (m.x.trigger, m.from, m.best) = (None, last, last); (self.changed, self.dirty) = (true, true); }
                continue;
            }
            let best = if buy { m.best.min(last) } else { m.best.max(last) };
            if best != m.best { (m.best, self.dirty) = (best, true); }
            let (won, k) = if buy { (m.from - m.best, 1) } else { (m.best - m.from, -1) };
            let mut to = None;
            if m.x.even > 0 && won >= m.x.even { (to, m.x.even) = (Some(m.from - k * m.x.plus), 0); }
            if m.x.trail > 0 && won >= m.x.after { let t = m.best + k * m.x.trail; to = Some(to.map_or(t, |q| if buy { q.min(t) } else { q.max(t) })); }
            let closer = |p: Ticks| to.filter(|t| if buy { *t < p } else { *t > p });
            match &mut o.req.kind {
                OrderKind::Stop(p) => if let Some(t) = closer(*p) { *p = t; (self.changed, self.dirty) = (true, true); },
                OrderKind::StopLimit { stop, limit } => if let Some(t) = closer(*stop) { *limit += t - *stop; *stop = t; (self.changed, self.dirty) = (true, true); },
                OrderKind::Limit(p) if m.x.chase > 0 => {
                    if m.x.shy { m.x.shy = if buy { last > *p } else { last < *p }; self.dirty |= !m.x.shy; continue; }
                    let t = if buy { bid.min(m.from + m.x.chase) } else { ask.max(m.from - m.x.chase) };
                    if if buy { t > *p } else { t < *p } { *p = t; (self.changed, self.dirty) = (true, true); }
                }
                _ => {}
            }
        }
    }
    fn run(&mut self, sym: &str, bid: Ticks, ask: Ticks, last: Option<Ticks>) {
        if let Some(l) = last { self.follow(sym, bid, ask, l); }
        let mut hits = vec![];
        for (i, o) in self.orders.iter_mut().enumerate().filter(|(_, o)| live(o) && o.req.sym == sym) {
            let x = self.more.get(&o.client_tag).map_or(Extra::default(), |m| m.x);
            if x.trigger.is_some() { continue; }
            let buy = o.req.side == Side::Buy;
            let mkt = if buy { ask } else { bid };
            if let OrderKind::StopLimit { stop, limit } = o.req.kind {
                let Some(l) = last.filter(|l| if buy { *l >= stop } else { *l <= stop }) else { continue };
                o.req.kind = OrderKind::Limit(limit);
                self.dirty = true;
                let q = if buy { mkt.max(l) } else { mkt.min(l) };
                if if buy { q <= limit } else { q >= limit } { hits.push((i, q)); }
                continue;
            }
            let px = match o.req.kind {
                OrderKind::Market => Some(mkt),
                OrderKind::Limit(p) if x.touch => (if buy { ask <= p || last.is_some_and(|l| l <= p) } else { bid >= p || last.is_some_and(|l| l >= p) }).then_some(mkt),
                OrderKind::Limit(p) => if buy { (ask <= p || last.is_some_and(|l| l < p)).then_some(p.min(ask.max(bid))) } else { (bid >= p || last.is_some_and(|l| l > p)).then_some(p.max(bid.min(ask))) }.map(|q| if last.is_some() { p } else { q }),
                OrderKind::Stop(p) => last.filter(|l| if buy { *l >= p } else { *l <= p }).map(|l| if buy { mkt.max(l) } else { mkt.min(l) }),
                OrderKind::StopLimit { .. } => None,
            };
            if let Some(p) = px { hits.push((i, p)); }
        }
        for (i, p) in hits { if live(&self.orders[i]) { self.fill(i, p); } }
    }
    fn fill(&mut self, i: usize, px: Ticks) {
        let o = &mut self.orders[i];
        let qty = o.req.qty - o.filled;
        (o.filled, o.avg_px, o.status) = (o.req.qty, Some(px as f64), OrderStatus::Filled);
        let r = o.req.clone();
        let m = self.more.entry(r.client_tag.clone()).or_default();
        let ts = self.clock.unwrap_or_else(now);
        m.changed = ts;
        let (att, group, keep) = (m.attach, m.group, m.keep);
        self.fills.push(Fill { ts, sym: r.sym.clone(), side: r.side, px, qty, tag: r.client_tag.clone() });
        let v = self.worth(&r.sym);
        let p = self.pos.entry(r.sym.clone()).or_insert(Position { account: ACCOUNT.into(), sym: r.sym.clone(), net_qty: 0, avg_px: 0.0, open_pnl: 0.0, closed_pnl: 0.0 });
        let d = r.side.sign() * qty as i32;
        let was = p.net_qty;
        if p.net_qty == 0 || p.net_qty.signum() == d.signum() {
            p.avg_px = (p.avg_px * p.net_qty.abs() as f64 + px as f64 * qty as f64) / (p.net_qty.abs() + qty as i32) as f64;
        } else {
            let c = p.net_qty.abs().min(qty as i32);
            p.closed_pnl += (px as f64 - p.avg_px) * (c * p.net_qty.signum()) as f64 * v;
            if qty as i32 > p.net_qty.abs() { p.avg_px = px as f64; }
        }
        p.net_qty += d;
        if p.net_qty == 0 { (p.avg_px, p.open_pnl) = (0.0, 0.0); }
        let now = p.net_qty;
        self.filled = true;
        let t = self.text(&r.sym, px);
        self.note("Fill", &r, &t);
        if group > 0 {
            let v: Vec<String> = self.orders.iter().filter(|o| live(o) && self.more.get(&o.client_tag).is_some_and(|m| m.group == group)).map(|o| o.client_tag.clone()).collect();
            for t in v { self.cancel(&t); }
        }
        if !keep && was != 0 && was.signum() != now.signum() {
            let v: Vec<String> = self.orders.iter().filter(|o| live(o) && o.req.sym == r.sym && self.more.get(&o.client_tag).is_some_and(|m| m.child)).map(|o| o.client_tag.clone()).collect();
            for t in v { self.cancel(&t); }
        }
        if self.rules.flat && !keep && was != 0 && now == 0 { self.cancel_all(&r.sym); }
        let (adds, less) = (was.signum() == d.signum(), now != 0 && now.signum() == was.signum() && now.abs() < was.abs());
        if self.rules.scale_out && less { self.resize(&r.sym, was.unsigned_abs(), now.unsigned_abs()); }
        if self.rules.scale_in && adds && self.resize(&r.sym, was.unsigned_abs(), now.unsigned_abs()) { return; }
        let opens = if was.signum() == -d.signum() { qty.saturating_sub(was.unsigned_abs()) } else { qty };
        if att != Attach::default() && opens > 0 { self.bracket(&r.sym, r.side, opens, px, &att); }
    }
    fn resize(&mut self, sym: &str, was: u32, now: u32) -> bool {
        let mut v: BTreeMap<u32, (u32, Vec<String>)> = BTreeMap::new();
        for o in self.orders.iter().filter(|o| live(o) && o.req.sym == sym) {
            let Some(m) = self.more.get(&o.client_tag).filter(|m| m.child) else { continue };
            let e = v.entry(m.group).or_default();
            e.0 = e.0.max(o.req.qty);
            e.1.push(o.client_tag.clone());
        }
        let Some(newest) = v.keys().next_back().copied() else { return false };
        let mut left = now;
        for (g, (qty, tags)) in v {
            let to = if now < was { qty.min(left) } else if g == newest { qty + now - was } else { qty };
            left = left.saturating_sub(to);
            if to == qty { continue; }
            for t in tags { if to == 0 { self.cancel(&t); } else { self.modify(&t, None, Some(to)); } }
        }
        true
    }
    fn bracket(&mut self, sym: &str, side: Side, qty: u32, px: Ticks, att: &Attach) {
        let (out, k) = (side.opposite(), side.sign() as i64);
        for (n, target, stop) in att.parts(qty) {
            let g = self.group();
            for kind in [(target > 0).then_some(OrderKind::Limit(px + k * target)), (stop > 0).then_some(OrderKind::Stop(px - k * stop))].into_iter().flatten() {
                self.next += 1;
                let x = if matches!(kind, OrderKind::Stop(_)) { Extra { trail: att.trail, after: att.after, even: att.even, plus: att.plus, ..Default::default() } } else { Extra::default() };
                self.enter(OrderRequest { client_tag: format!("{}", self.next), account: ACCOUNT.into(), sym: sym.into(), side: out, qty: n, kind }, Attach::default(), g, x, px, true);
            }
        }
    }

    pub fn text(&self, sym: &str, px: Ticks) -> String {
        self.look.get(sym).map_or(px.to_string(), |l| show(px as f64 * l.0, l.1))
    }
    fn price_text(&self, r: &OrderRequest) -> String {
        match r.kind { OrderKind::Market => String::new(), OrderKind::Limit(p) | OrderKind::Stop(p) => self.text(&r.sym, p), OrderKind::StopLimit { stop, limit } => format!("{} / {}", self.text(&r.sym, stop), self.text(&r.sym, limit)) }
    }

    pub fn log_text(&self) -> String {
        std::iter::once("DateTime\tActivity\tSymbol\tOrder ID\tSide\tQuantity\tType\tInfo".to_string()).chain(self.log.iter().map(|r| r.join("\t"))).collect::<Vec<_>>().join("\n")
    }
}

pub fn status(o: &OrderState) -> String {
    match &o.status { OrderStatus::Working => "Open".into(), OrderStatus::PartFilled => "Partially Filled".into(), OrderStatus::Filled => "Filled".into(), OrderStatus::Cancelled => "Canceled".into(), OrderStatus::Rejected(r) => format!("Rejected: {r}"), OrderStatus::PendingNew => "Pending".into(), OrderStatus::Unknown => "Unknown".into() }
}
pub fn prices(o: &OrderState, tick: f64, fmt: usize) -> (String, String) {
    let p = |t: Ticks| show(t as f64 * tick, fmt);
    match o.req.kind { OrderKind::Market => (String::new(), String::new()), OrderKind::Limit(x) | OrderKind::Stop(x) => (p(x), String::new()), OrderKind::StopLimit { stop, limit } => (p(stop), p(limit)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t() -> (Trade, Settings) {
        let mut t = Trade::default();
        t.value("ES", (0.25, 13, 12.5), Some(100));
        t.quote("ES", 100, 101);
        (t, Settings::default())
    }
    const M: OrderKind = OrderKind::Market;

    #[test]
    fn open_lots_give_the_average_price() {
        let mut t = Trade::default();
        t.value("ES", (1.0, 0, 2.0), Some(103));
        for (side, px, qty) in [(Side::Buy, 100, 1), (Side::Buy, 110, 1), (Side::Sell, 106, 1)] { t.fills.push(Fill { ts: 0, sym: "ES".into(), side, px, qty, tag: String::new() }); }
        let p = Position { account: ACCOUNT.into(), sym: "ES".into(), net_qty: 1, avg_px: 105.0, open_pnl: (103.0 - 105.0) * 2.0, closed_pnl: 2.0 };
        let v = |k| { let q = t.valued(&p, k); (q.avg_px, q.open_pnl, q.open_pnl + q.closed_pnl) };
        assert_eq!((v(0), v(1), v(2)), ((100.0, 6.0, -2.0), (110.0, -14.0, -2.0), (105.0, -4.0, -2.0)));
        assert_eq!(t.valued(&Position { net_qty: 5, ..p.clone() }, 0).avg_px, 105.0);
    }
    #[test]
    fn fills_are_joined_to_the_entries_they_close() {
        let f = |side, qty| Fill { ts: 0, sym: "ES".into(), side, px: 100, qty, tag: String::new() };
        let v = [f(Side::Buy, 1), f(Side::Buy, 2), f(Side::Sell, 2), f(Side::Sell, 3)];
        let v: Vec<&Fill> = v.iter().collect();
        assert_eq!(matched(&v, false), (vec![false, false, true, false], vec![(0, 2), (1, 2), (1, 3)]));
        assert_eq!(matched(&v, true).1, vec![(1, 2), (0, 3)]);
    }
    #[test]
    fn an_order_belongs_to_the_chart_that_entered_it() {
        let (mut t, s) = t();
        t.chart = 7;
        let a = t.submit(&s, "ES", Side::Buy, 1, OrderKind::Limit(95), Attach::default()).unwrap();
        t.chart = 0;
        let b = t.submit(&s, "ES", Side::Buy, 1, OrderKind::Limit(94), Attach::default()).unwrap();
        assert_eq!((t.shows(&a, 7, true), t.shows(&b, 7, true), t.shows(&b, 7, false)), (true, false, true));
    }
    #[test]
    fn market_order_fills_and_profit_follows_the_market() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Buy, 2, M, Attach::default()).unwrap();
        assert_eq!((t.pos["ES"].net_qty, t.pos["ES"].avg_px), (2, 101.0));
        t.quote("ES", 105, 106);
        assert_eq!(t.pos["ES"].open_pnl, 4.0 * 2.0 * 12.5);
        t.flatten("ES");
        assert_eq!((t.pos["ES"].net_qty, t.pos["ES"].closed_pnl, t.fills.len()), (0, 100.0, 2));
    }
    #[test]
    fn attached_orders_cancel_each_other() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Buy, 1, M, Attach::one(4, 6)).unwrap();
        assert_eq!(t.working("ES").count(), 2);
        t.print("ES", 104);
        assert_eq!(t.working("ES").count(), 2, "touching a limit is not enough");
        t.print("ES", 106);
        assert_eq!((t.working("ES").count(), t.pos["ES"].net_qty, t.pos["ES"].closed_pnl), (0, 0, 50.0));
    }
    #[test]
    fn a_part_fill_is_logged_with_its_own_quantity() {
        let (mut t, s) = t();
        let l = t.submit(&s, "ES", Side::Buy, 5, OrderKind::Limit(95), Attach::default()).unwrap();
        t.orders.iter_mut().find(|o| o.client_tag == l).unwrap().filled = 3;
        t.print("ES", 90);
        let r = t.log.last().unwrap();
        assert_eq!((r[1].as_str(), r[5].as_str(), t.fills[0].qty), ("Fill", "2", 2));
    }
    #[test]
    fn stops_wait_for_a_trade_and_limits_rest() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Sell, 1, OrderKind::Stop(98), Attach::default()).unwrap();
        let l = t.submit(&s, "ES", Side::Buy, 1, OrderKind::Limit(95), Attach::default()).unwrap();
        t.quote("ES", 97, 98);
        assert_eq!(t.fills.len(), 0);
        t.print("ES", 98);
        assert_eq!((t.fills.len(), t.fills[0].px), (1, 97));
        t.modify(&l, Some(99), None);
        assert_eq!((t.fills.len(), t.pos["ES"].net_qty), (2, 0));
        assert_eq!(t.log.iter().rev().take(2).map(|l| l[7].as_str()).collect::<Vec<_>>(), ["24.50", "24.75"], "the log shows prices, not ticks");
    }
    #[test]
    fn the_loss_limit_locks_trading_and_the_set_time_flattens_once() {
        let (mut t, mut s) = t();
        t.submit(&s, "ES", Side::Buy, 1, M, Attach::default()).unwrap();
        (s.loss_limit, s.loss_flatten, s.flat_time) = (500.0, true, 3600.0);
        assert_eq!(t.guard(&mut s, 20261223, 100.0), None, "before the set time and the limit");
        t.quote("ES", 60, 61);
        assert!(t.guard(&mut s, 20261223, 100.0).is_some_and(|m| m.contains("loss limit")));
        assert!(s.locked && t.pos["ES"].net_qty == 0);
        assert_eq!(t.guard(&mut s, 20261223, 100.0), None, "only once");
        (s.locked, s.loss_limit) = (false, 0.0);
        t.submit(&s, "ES", Side::Buy, 1, M, Attach::default()).unwrap();
        assert!(t.guard(&mut s, 20261223, 3700.0).is_some());
        assert_eq!(t.pos["ES"].net_qty, 0);
        t.submit(&s, "ES", Side::Buy, 1, M, Attach::default()).unwrap();
        assert_eq!(t.guard(&mut s, 20261223, 3800.0), None, "once a day");
        assert!(t.guard(&mut s, 20261224, 3800.0).is_some(), "again on the next day");
        s.loss_limit = 500.0;
        assert!(t.today(&s).abs() < 500.0 && t.day_pl() < -500.0);
        t.guard(&mut s, 20261224, 100.0);
        assert!(!s.locked, "the loss of the day before does not count");
    }
    #[test]
    fn limits_of_the_settings_are_kept() {
        let (mut t, mut s) = t();
        assert!(t.submit(&s, "ES", Side::Buy, 11, M, Attach::default()).is_err());
        assert!(t.submit(&s, "NQ", Side::Buy, 1, M, Attach::default()).is_err(), "no price");
        t.submit(&s, "ES", Side::Buy, 10, M, Attach::default()).unwrap();
        t.submit(&s, "ES", Side::Buy, 10, M, Attach::default()).unwrap();
        assert!(t.submit(&s, "ES", Side::Buy, 1, M, Attach::default()).is_err(), "above the maximum position");
        s.locked = true;
        assert!(t.submit(&s, "ES", Side::Sell, 1, M, Attach::default()).is_err());
        t.flatten("");
        assert_eq!(t.pos["ES"].net_qty, 0);
    }
    #[test]
    fn a_stop_can_be_required_and_a_loss_may_not_grow() {
        let (mut t, mut s) = t();
        s.need_stop = true;
        assert!(t.submit(&s, "ES", Side::Buy, 1, M, Attach::one(20, 0)).unwrap_err().contains("stop"));
        t.submit(&s, "ES", Side::Buy, 1, M, Attach::one(0, 50)).unwrap();
        s.no_add_loss = true;
        t.quote("ES", 90, 91);
        assert!(t.submit(&s, "ES", Side::Buy, 1, M, Attach::one(0, 50)).unwrap_err().contains("open loss"));
        t.submit(&s, "ES", Side::Sell, 1, M, Attach::default()).unwrap();
        assert_eq!(t.pos["ES"].net_qty, 0);
    }
    #[test]
    fn a_symbol_has_limits_of_its_own() {
        let (mut t, mut s) = t();
        s.symbols = vec![crate::model::SymSet { pattern: "ES".into(), max_qty: 2.0, max_pos: 3.0, ..Default::default() }, crate::model::SymSet { pattern: "NQ".into(), ..Default::default() }];
        assert_eq!((s.limits("ES"), s.limits("NQ"), s.limits("CL")), ((2.0, 3.0), (10.0, 20.0), (10.0, 20.0)));
        assert_eq!(t.submit(&s, "ES", Side::Buy, 3, M, Attach::default()).unwrap_err(), "The quantity is above the maximum of 2 for ES");
        t.submit(&s, "ES", Side::Buy, 2, M, Attach::default()).unwrap();
        assert_eq!(t.submit(&s, "ES", Side::Buy, 2, M, Attach::default()).unwrap_err(), "The position in ES could reach 4, the maximum is 3");
        let id = t.submit(&s, "ES", Side::Buy, 1, OrderKind::Limit(90), Attach::default()).unwrap();
        assert!(t.change(&s, &id, None, Some(2)).is_err());
        assert_eq!(t.change(&s, &id, Some(91), Some(1)), Ok(()));
        assert_eq!(t.working("ES").map(|o| (o.req.qty, price(o))).collect::<Vec<_>>(), [(1, Some(91))]);
        s.symbols[0].max_qty = 1.0;
        t.submit(&s, "ES", Side::Sell, 2, M, Attach::default()).unwrap();
        (s.symbols[0].max_qty, s.symbols[0].max_pos) = (50.0, 50.0);
        t.submit(&s, "ES", Side::Buy, 30, M, Attach::default()).unwrap();
    }
    #[test]
    fn break_even_waits_for_the_market() {
        let (mut t, s) = t();
        assert!(t.break_even("ES", 1).is_err());
        t.submit(&s, "ES", Side::Buy, 2, M, Attach::one(20, 6)).unwrap();
        assert!(t.break_even("ES", 1).is_err(), "the bid is still below");
        t.quote("ES", 105, 106);
        assert_eq!(t.break_even("ES", 1), Ok("Stop at 25.50".into()));
        assert_eq!(t.working("ES").filter_map(|o| match o.req.kind { OrderKind::Stop(p) => Some(p), _ => None }).collect::<Vec<_>>(), [102]);
        t.cancel_all("ES");
        t.break_even("ES", 0).unwrap();
        t.print("ES", 101);
        assert_eq!(t.pos["ES"].net_qty, 0, "a new stop closes everything");
    }
    fn stops(t: &Trade) -> Vec<i64> {
        t.working("ES").filter_map(|o| match o.req.kind { OrderKind::Stop(p) => Some(p), OrderKind::StopLimit { stop, .. } => Some(stop), _ => None }).collect()
    }
    #[test]
    fn pairs_share_the_quantity_and_the_last_takes_the_rest() {
        let (mut t, s) = t();
        let a = Attach { legs: [(1, 4, 6), (1, 8, 6), (1, 12, 6)], ..Default::default() };
        assert_eq!((a.parts(5), a.parts(2), Attach::default().parts(3)), (vec![(1, 4, 6), (1, 8, 6), (3, 12, 6)], vec![(1, 4, 6), (1, 8, 6)], vec![]));
        t.submit(&s, "ES", Side::Buy, 3, M, a).unwrap();
        assert_eq!(t.working("ES").count(), 6);
        t.print("ES", 106);
        assert_eq!((t.pos["ES"].net_qty, stops(&t)), (2, vec![95, 95]));
        t.print("ES", 95);
        assert_eq!((t.pos["ES"].net_qty, t.working("ES").count()), (0, 0));
    }
    #[test]
    fn stops_trail_and_go_to_the_entry_price() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Buy, 1, M, Attach { trail: 5, after: 8, even: 4, plus: 1, ..Attach::one(0, 10) }).unwrap();
        for (px, stop) in [(103, 91), (105, 102), (104, 102), (108, 102), (109, 104), (107, 104), (112, 107), (108, 107)] {
            t.print("ES", px);
            assert_eq!(stops(&t), [stop], "at {px}");
        }
        t.print("ES", 107);
        assert_eq!(t.pos["ES"].net_qty, 0);
        t.print("ES", 100);
        t.place(&s, "ES", Side::Buy, 1, OrderKind::StopLimit { stop: 104, limit: 105 }, Attach::default(), Extra { trail: 4, ..Default::default() }, 0).unwrap();
        for px in [98, 95, 97] { t.print("ES", px); }
        assert_eq!(t.working("ES").map(|o| o.req.kind.clone()).collect::<Vec<_>>(), [OrderKind::StopLimit { stop: 99, limit: 100 }]);
    }
    #[test]
    fn touched_triggered_and_chasing_orders() {
        let (mut t, s) = t();
        t.print("ES", 100);
        let x = |f: fn(&mut Extra)| { let mut x = Extra::default(); f(&mut x); x };
        t.place(&s, "ES", Side::Buy, 1, OrderKind::Limit(97), Attach::default(), x(|x| x.touch = true), 0).unwrap();
        assert_eq!(t.kind(&t.orders[0]), "MIT");
        t.print("ES", 98);
        assert_eq!(t.fills.len(), 0);
        t.print("ES", 97);
        assert_eq!((t.fills.len(), t.fills[0].px), (1, 101));
        t.flatten("ES");
        t.place(&s, "ES", Side::Sell, 1, OrderKind::Stop(99), Attach::default(), x(|x| x.trigger = Some(105)), 0).unwrap();
        t.print("ES", 98);
        assert_eq!(t.working("ES").count(), 1);
        t.print("ES", 105);
        t.print("ES", 99);
        assert_eq!((t.working("ES").count(), t.pos["ES"].net_qty), (0, -1));
        t.flatten("ES");
        t.quote("ES", 100, 102);
        t.place(&s, "ES", Side::Buy, 1, OrderKind::Limit(99), Attach::default(), x(|x| x.chase = 3), 0).unwrap();
        t.print("ES", 101);
        assert_eq!(t.working("ES").next().map(|o| o.req.kind.clone()), Some(OrderKind::Limit(100)));
        t.quote("ES", 108, 109);
        t.print("ES", 109);
        assert_eq!(t.working("ES").next().map(|o| o.req.kind.clone()), Some(OrderKind::Limit(102)));
    }
    #[test]
    fn one_order_of_a_group_cancels_the_other() {
        let (mut t, s) = t();
        let g = t.group();
        let s = Settings { max_pos: 1.0, ..s };
        for (side, p) in [(Side::Buy, 104), (Side::Sell, 96)] { t.place(&s, "ES", side, 1, OrderKind::Stop(p), Attach::one(4, 4), Extra::default(), g).unwrap(); }
        t.print("ES", 96);
        assert_eq!((t.pos["ES"].net_qty, t.working("ES").count()), (-1, 2), "only the target and the stop are left");
        t.cancel_all("ES");
        assert!(t.protect("ES", Attach::default(), None).is_err());
        t.protect("ES", Attach::one(5, 7), Some(90)).unwrap();
        assert_eq!(stops(&t), [97]);
        assert_eq!((t.move_exits("ES", true, 98), t.nudge("ES", 2, 1), t.nudge("ES", 0, 1)), (1, 1, 0));
        assert_eq!(stops(&t), [99]);
        t.close_only("ES");
        assert_eq!((t.pos["ES"].net_qty, t.working("ES").count()), (0, 2));
        t.cancel_side("ES", Side::Buy);
        assert_eq!(t.working("ES").count(), 0);
    }
    #[test]
    fn attached_orders_go_with_the_position() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Buy, 2, M, Attach::one(4, 4)).unwrap();
        let own = t.submit(&s, "ES", Side::Buy, 1, OrderKind::Limit(90), Attach::default()).unwrap();
        assert_eq!(t.working("ES").count(), 3);
        t.submit(&s, "ES", Side::Sell, 1, M, Attach::one(4, 4)).unwrap();
        assert_eq!((t.pos["ES"].net_qty, t.working("ES").count()), (1, 3));
        t.submit(&s, "ES", Side::Sell, 1, M, Attach::one(4, 4)).unwrap();
        assert_eq!(t.working("ES").map(|o| o.client_tag.clone()).collect::<Vec<_>>(), [own.to_string()]);
        t.submit(&s, "ES", Side::Buy, 1, M, Attach::one(4, 4)).unwrap();
        t.submit(&s, "ES", Side::Sell, 3, M, Attach::one(4, 4)).unwrap();
        assert_eq!((t.pos["ES"].net_qty, t.working("ES").filter(|o| o.req.side == Side::Buy && o.client_tag != own.to_string()).map(|o| o.req.qty).collect::<Vec<_>>()), (-2, vec![2, 2]));
    }
    #[test]
    fn attached_orders_scale_with_the_position() {
        let (mut t, s) = t();
        t.rules = Rules { scale_in: true, scale_out: true, same: true, flat: true };
        let left = |t: &Trade| t.working("ES").map(|o| o.req.qty).collect::<Vec<_>>();
        t.submit(&s, "ES", Side::Buy, 2, M, Attach::one(4, 4)).unwrap();
        t.submit(&s, "ES", Side::Buy, 1, M, Attach::one(4, 4)).unwrap();
        assert_eq!(left(&t), [3, 3]);
        t.submit(&s, "ES", Side::Sell, 2, M, Attach::default()).unwrap();
        assert_eq!(left(&t), [1, 1]);
        let tag = t.working("ES").next().unwrap().client_tag.clone();
        t.modify(&tag, None, Some(5));
        assert_eq!(left(&t), [5, 5]);
        t.submit(&s, "ES", Side::Buy, 1, OrderKind::Limit(90), Attach::default()).unwrap();
        t.submit(&s, "ES", Side::Sell, 1, M, Attach::default()).unwrap();
        assert!(left(&t).is_empty());
    }
    #[test]
    fn a_stop_limit_fills_at_the_market_when_that_is_better() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Buy, 1, OrderKind::StopLimit { stop: 104, limit: 110 }, Attach::default()).unwrap();
        t.quote("ES", 104, 105);
        t.print("ES", 105);
        assert_eq!((t.pos["ES"].net_qty, t.pos["ES"].avg_px), (1, 105.0));
        t.submit(&s, "ES", Side::Buy, 1, OrderKind::StopLimit { stop: 108, limit: 109 }, Attach::default()).unwrap();
        t.quote("ES", 111, 112);
        t.print("ES", 112);
        assert_eq!((t.pos["ES"].net_qty, t.working("ES").next().map(|o| o.req.kind.clone())), (1, Some(OrderKind::Limit(109))));
    }
    #[test]
    fn the_account_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("af-account-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join(FILE);
        let (mut a, s) = t();
        a.chart = 7;
        a.rules.flat = true;
        let att = Attach { trail: 6, after: 3, ..Attach::one(20, 5) };
        a.submit(&s, "ES", Side::Buy, 2, M, att).unwrap();
        a.place(&s, "ES", Side::Buy, 1, OrderKind::StopLimit { stop: 130, limit: 131 }, Attach::one(4, 4), Extra { trigger: Some(125), ..Default::default() }, 0).unwrap();
        a.quote("ES", 103, 104);
        a.meet(&[(7, "book.afc|2".into())]);
        assert!(a.dirty);
        a.save(&f).unwrap();
        assert!(!a.dirty);

        let (mut b, say) = Trade::load(&f);
        assert!(say.contains("1 open positions, 3 working orders"), "{say}");
        assert_eq!((b.pos["ES"].net_qty, b.pos["ES"].avg_px, b.next, b.rules, &b.fills), (2, 101.0, a.next, a.rules, &a.fills));
        assert!(b.working("").eq(a.working("")));
        let extra = |t: &Trade| t.working("").map(|o| { let m = &t.more[&o.client_tag]; (m.entered, m.attach, m.group, m.x, m.from, m.best, m.child, m.up) }).collect::<Vec<_>>();
        assert_eq!(extra(&b), extra(&a));
        let tag = b.orders[0].client_tag.clone();
        assert!(!b.shows(&tag, 7, true));
        b.meet(&[(3, "book.afc|2".into())]);
        assert!(b.shows(&tag, 3, true));

        b.value("ES", (0.25, 13, 12.5), Some(50));
        assert!(b.waits("ES") && b.needs() == vec![("ES".to_string(), 0.25)]);
        assert_eq!((b.pos["ES"].open_pnl, b.pl_text(&b.pos["ES"], 1, 0.25, 12.5), b.day_pl()), (0.0, String::new(), a.day_pl()));
        assert!(b.submit(&s, "ES", Side::Sell, 1, M, Attach::default()).is_err());
        assert_eq!((b.pos["ES"].net_qty, b.fills.len()), (2, 1));
        b.save(&f).unwrap();
        b = Trade::load(&f).0;
        assert_eq!(b.day_pl(), a.day_pl());
        b.quote("ES", 0, 104);
        assert!(b.waits("ES"));
        b.quote("ES", 105, 106);
        assert_eq!((b.pos["ES"].open_pnl, b.day_pl(), b.fills.len()), (100.0, 100.0, 1));
        b.quote("ES", 80, 81);
        b.print("ES", 80);
        assert_eq!((b.pos["ES"].net_qty, b.fills.last().unwrap().px, b.pos["ES"].closed_pnl), (0, 80, -21.0 * 2.0 * 12.5));
        assert_eq!(b.working("").count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn closing_without_a_quote_waits_and_closes_once() {
        let dir = std::env::temp_dir().join(format!("af-close-{}", std::process::id()));
        let f = dir.join(FILE);
        let (mut a, s) = t();
        a.submit(&s, "ES", Side::Buy, 2, M, Attach::one(20, 5)).unwrap();
        a.save(&f).unwrap();
        let (mut b, _) = Trade::load(&f);
        b.close_only("ES");
        b.close_only("ES");
        b.save(&f).unwrap();
        let (mut b, _) = Trade::load(&f);
        let _ = std::fs::remove_dir_all(&dir);
        b.quote("ES", 100, 101);
        assert_eq!((b.pos["ES"].net_qty, b.working("").count()), (0, 2));
    }
    #[test]
    fn a_damaged_account_is_put_aside_and_a_replay_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("af-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join(FILE);
        for mut t in [Trade { replay: true, ..t().0 }, Trade { quiet: true, ..t().0 }] { t.save(&f).unwrap(); }
        assert!(!dir.exists());
        assert_eq!(Trade::load(&f).1, "");
        t().0.save(&f).unwrap();
        let half = std::fs::read(&f).unwrap();
        std::fs::write(&f, &half[..half.len() / 2]).unwrap();
        let (b, say) = Trade::load(&f);
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
        let kept = std::fs::read(&left[0]).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(say.contains("starts flat") && b.orders.is_empty() && b.pos.is_empty());
        assert_eq!((left.len(), kept.len()), (1, half.len() / 2));
        assert!(left[0] != f);
    }
    #[test]
    fn a_replay_trades_beside_the_real_account() {
        let (mut a, s) = t();
        let mut b = Trade::replays();
        let real = a.submit(&s, "ES", Side::Buy, 2, M, Attach::default()).unwrap();
        turn(&mut a, &mut b, true);
        a.value("ES", (0.25, 13, 12.5), Some(50));
        a.quote("ES", 50, 51);
        let id = a.submit(&s, "ES", Side::Sell, 1, M, Attach::one(4, 4)).unwrap();
        assert!(a.name() != b.name() && id != real);
        both(&mut a, &mut b).0.quote("ES", 104, 105);
        both(&mut a, &mut b).1.quote("ES", 48, 49);
        turn(&mut a, &mut b, true);
        assert_eq!((a.pos["ES"].net_qty, a.pos["ES"].avg_px, a.pos["ES"].open_pnl, a.working("ES").count()), (-1, 50.0, 12.5, 2));
        turn(&mut a, &mut b, false);
        assert_eq!((a.pos["ES"].net_qty, a.pos["ES"].avg_px, a.pos["ES"].open_pnl, a.working("ES").count()), (2, 101.0, 75.0, 0));
        a.flatten("");
        assert_eq!((a.pos["ES"].net_qty, b.pos["ES"].net_qty, b.working("ES").count()), (0, -1, 2));
    }
    #[test]
    fn reversing_keeps_the_limits() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Sell, 3, M, Attach::one(4, 6)).unwrap();
        for s in [Settings { locked: true, ..s.clone() }, Settings { need_stop: true, ..s.clone() }] {
            assert!(t.reverse(&s, "ES", Attach::default()).is_err());
            assert_eq!((t.pos["ES"].net_qty, t.working("ES").count()), (-3, 2), "position and its stops stay as they are");
        }
        t.reverse(&Settings { need_stop: true, ..s.clone() }, "ES", Attach::one(4, 6)).unwrap();
        assert_eq!(t.pos["ES"].net_qty, 3);
        assert!(t.submit(&s, "ES", Side::Buy, u32::MAX, M, Attach::default()).is_err() && t.submit(&s, "ES", Side::Sell, u32::MAX, M, Attach::default()).is_err());
    }
    #[test]
    fn reversing_turns_the_position_around() {
        let (mut t, s) = t();
        t.submit(&s, "ES", Side::Sell, 3, M, Attach::default()).unwrap();
        t.reverse(&s, "ES", Attach::default()).unwrap();
        assert_eq!((t.pos["ES"].net_qty, t.pos["ES"].avg_px, t.working("ES").count()), (3, 101.0, 0));
        t.reverse(&s, "ES", Attach::one(4, 6)).unwrap();
        assert_eq!((t.pos["ES"].net_qty, t.working("ES").map(|o| (o.req.side, o.req.qty)).collect::<Vec<_>>()), (-3, vec![(Side::Buy, 3); 2]));
    }
}
