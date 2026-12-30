use crate::{feed::*, gateway::*, types::*};
use std::collections::BTreeMap;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next() % (hi - lo + 1)
    }
}

const LEVELS: i64 = 12;

pub struct MockFeed {
    rng: Rng,
    sym: SymbolId,
    ts: Nanos,
    mid: Ticks,
    bids: BTreeMap<Ticks, u32>,
    asks: BTreeMap<Ticks, u32>,
    tx: UnboundedSender<MdEvent>,
    rx: Option<UnboundedReceiver<MdEvent>>,
    subscribed: bool,
    depth: bool,
}

impl MockFeed {
    pub fn new(seed: u64, sym: &str, start: Ticks) -> Self {
        let (tx, rx) = unbounded_channel();
        MockFeed {
            rng: Rng(seed),
            sym: sym.into(),
            ts: 1_700_000_000_000_000_000,
            mid: start,
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            tx,
            rx: Some(rx),
            subscribed: false,
            depth: false,
        }
    }

    fn best(&self) -> (Ticks, Ticks) {
        let bid = self.bids.keys().next_back().copied().unwrap_or(self.mid - 1);
        let ask = self.asks.keys().next().copied().unwrap_or(self.mid + 1);
        (bid, ask)
    }

    fn set_level(&mut self, side: Side, px: Ticks, qty: u32) {
        let book = if side == Side::Buy { &mut self.bids } else { &mut self.asks };
        if qty == 0 { book.remove(&px); } else { book.insert(px, qty); }
        if self.depth {
            let _ = self.tx.send(MdEvent::Depth(DepthUpdate { sym: self.sym.clone(), ts: self.ts, side, px, qty }));
        }
    }

    pub fn pump(&mut self) {
        if !self.subscribed {
            return;
        }
        self.ts += 50_000_000;
        if self.bids.is_empty() {
            for i in 1..=LEVELS {
                let (b, a) = (self.rng.range(5, 40) as u32, self.rng.range(5, 40) as u32);
                self.set_level(Side::Buy, self.mid - i, b);
                self.set_level(Side::Sell, self.mid + i, a);
            }
            let _ = self.tx.send(MdEvent::DepthSnapshotEnd(self.sym.clone()));
        }
        for _ in 0..3 {
            let off = self.rng.range(1, LEVELS as u64) as i64;
            let side = if self.rng.next() & 1 == 0 { Side::Buy } else { Side::Sell };
            let px = if side == Side::Buy { self.mid - off } else { self.mid + off };
            let book = if side == Side::Buy { &self.bids } else { &self.asks };
            if book.get(&px).is_some_and(|&q| q >= 200) && self.rng.range(0, 99) < 97 {
                continue;
            }
            let qty = if self.rng.range(0, 99) < 3 { self.rng.range(200, 600) } else { self.rng.range(1, 40) } as u32;
            self.set_level(side, px, qty);
        }
        if self.rng.range(0, 99) < 60 {
            let buy = self.rng.next() & 1 == 0;
            let (bid, ask) = self.best();
            let (px, aggressor) = if buy { (ask, Side::Buy) } else { (bid, Side::Sell) };
            let qty = self.rng.range(1, 12) as u32;
            let _ = self.tx.send(MdEvent::Trade(Trade { sym: self.sym.clone(), ts: self.ts, px, qty, aggressor }));
            if self.rng.range(0, 99) < 15 {
                let d = if buy { 1 } else { -1 };
                self.shift_book(d);
            }
        }
        let (bid, ask) = self.best();
        let _ = self.tx.send(MdEvent::Bbo(Bbo {
            sym: self.sym.clone(), ts: self.ts, bid, bid_qty: self.bids[&bid], ask, ask_qty: self.asks[&ask],
        }));
    }

    fn shift_book(&mut self, d: Ticks) {
        self.mid += d;
        let lo = self.mid - LEVELS;
        let hi = self.mid + LEVELS;
        let stale: Vec<(Side, Ticks)> = self.bids.keys().filter(|&&p| p < lo || p >= self.mid).map(|&p| (Side::Buy, p))
            .chain(self.asks.keys().filter(|&&p| p > hi || p <= self.mid).map(|&p| (Side::Sell, p))).collect();
        for (s, p) in stale {
            self.set_level(s, p, 0);
        }
        for i in 1..=LEVELS {
            if !self.bids.contains_key(&(self.mid - i)) {
                let q = self.rng.range(5, 40) as u32;
                self.set_level(Side::Buy, self.mid - i, q);
            }
            if !self.asks.contains_key(&(self.mid + i)) {
                let q = self.rng.range(5, 40) as u32;
                self.set_level(Side::Sell, self.mid + i, q);
            }
        }
    }
}

impl MarketDataFeed for MockFeed {
    fn subscribe(&mut self, sym: &SymbolId, depth: bool) -> Result<(), FeedError> {
        if *sym != self.sym {
            return Err(FeedError::Other(format!("mock only serves {}", self.sym)));
        }
        self.subscribed = true;
        self.depth = depth;
        Ok(())
    }
    fn unsubscribe(&mut self, _: &SymbolId) -> Result<(), FeedError> {
        self.subscribed = false;
        Ok(())
    }
    fn request_history(&mut self, sym: &SymbolId, kind: Hist, from: Nanos, to: Nanos) -> Result<(), FeedError> {
        let step = if kind == Hist::D1 { 86_400 } else { 60 } * 1_000_000_000;
        let mut bars = vec![];
        let mut t = from - from.rem_euclid(step);
        let mut px = self.mid;
        while t < to && bars.len() < 100_000 {
            let (o, c) = (px, px + self.rng.range(0, 8) as i64 - 4);
            let (h, l) = (o.max(c) + self.rng.range(0, 3) as i64, o.min(c) - self.rng.range(0, 3) as i64);
            let vol = self.rng.range(100, 5000);
            bars.push(Bar { ts: t, o, h, l, c, vol, bid_vol: vol / 2, ask_vol: vol - vol / 2, trades: (vol / 3) as u32, near: [0; 2] });
            px = c;
            t += step;
        }
        if let Some(last) = bars.last() {
            let d = self.mid - last.c;
            for b in &mut bars {
                b.o += d; b.h += d; b.l += d; b.c += d;
            }
        }
        let _ = self.tx.send(MdEvent::History { sym: sym.clone(), kind: if kind == Hist::Ticks { Hist::M1 } else { kind }, bars, last: true });
        Ok(())
    }
    fn events(&mut self) -> Option<UnboundedReceiver<MdEvent>> {
        self.rx.take()
    }
    fn pump(&mut self) {
        MockFeed::pump(self)
    }
}


pub struct MockGateway {
    sym: Symbol,
    tx: UnboundedSender<GwEvent>,
    rx: Option<UnboundedReceiver<GwEvent>>,
    orders: Vec<OrderState>,
    next_id: u64,
    bid: Ticks,
    ask: Ticks,
    pos: BTreeMap<String, Position>,
}

impl MockGateway {
    pub fn new(sym: Symbol) -> Self {
        let (tx, rx) = unbounded_channel();
        MockGateway { sym, tx, rx: Some(rx), orders: vec![], next_id: 1, bid: 0, ask: 0, pos: BTreeMap::new() }
    }

    pub fn on_md(&mut self, ev: &MdEvent) {
        match ev {
            MdEvent::Bbo(b) => {
                self.bid = b.bid;
                self.ask = b.ask;
                self.mark();
            }
            MdEvent::Trade(t) => {
                let hits: Vec<usize> = self.orders.iter().enumerate().filter(|(_, o)| {
                    matches!(o.status, OrderStatus::Working | OrderStatus::PartFilled) && Self::crosses(&o.req, t.px)
                }).map(|(i, _)| i).collect();
                for i in hits {
                    let px = match self.orders[i].req.kind {
                        OrderKind::Limit(l) => l,
                        _ => t.px,
                    };
                    self.fill(i, px);
                }
            }
            _ => {}
        }
    }

    fn crosses(r: &OrderRequest, last: Ticks) -> bool {
        match (&r.kind, r.side) {
            (OrderKind::Limit(l), Side::Buy) => last <= *l,
            (OrderKind::Limit(l), Side::Sell) => last >= *l,
            (OrderKind::Stop(s), Side::Buy) => last >= *s,
            (OrderKind::Stop(s), Side::Sell) => last <= *s,
            (OrderKind::StopLimit { stop, limit }, Side::Buy) => last >= *stop && last <= *limit,
            (OrderKind::StopLimit { stop, limit }, Side::Sell) => last <= *stop && last >= *limit,
            (OrderKind::Market, _) => true,
        }
    }

    fn mark(&mut self) {
        let mid = (self.bid + self.ask) as f64 / 2.0;
        let f = self.sym.tick_size * self.sym.point_value;
        for p in self.pos.values_mut() {
            p.open_pnl = if p.net_qty == 0 { 0.0 } else { (mid - p.avg_px) * p.net_qty as f64 * f };
        }
    }

    fn fill(&mut self, i: usize, px: Ticks) {
        let o = &mut self.orders[i];
        let qty = o.req.qty - o.filled;
        o.avg_px = Some((o.avg_px.unwrap_or(0.0) * o.filled as f64 + px as f64 * qty as f64) / (o.filled + qty) as f64);
        o.filled += qty;
        o.status = OrderStatus::Filled;
        let (tag, acct, side, snap) = (o.client_tag.clone(), o.req.account.clone(), o.req.side, o.clone());
        let _ = self.tx.send(GwEvent::Fill { client_tag: tag, px, qty });
        let _ = self.tx.send(GwEvent::Order(snap));
        self.apply_fill(&acct, side, px, qty);
    }

    fn apply_fill(&mut self, acct: &str, side: Side, px: Ticks, qty: u32) {
        let f = self.sym.tick_size * self.sym.point_value;
        let p = self.pos.entry(acct.to_string()).or_insert_with(|| Position {
            account: acct.into(), sym: self.sym.id.clone(), net_qty: 0, avg_px: 0.0, open_pnl: 0.0, closed_pnl: 0.0,
        });
        let signed = side.sign() * qty as i32;
        if p.net_qty == 0 || p.net_qty.signum() == signed.signum() {
            let tot = p.net_qty.abs() + signed.abs();
            p.avg_px = (p.avg_px * p.net_qty.abs() as f64 + px as f64 * signed.abs() as f64) / tot as f64;
            p.net_qty += signed;
        } else {
            let closing = signed.abs().min(p.net_qty.abs());
            p.closed_pnl += (px as f64 - p.avg_px) * p.net_qty.signum() as f64 * closing as f64 * f;
            p.net_qty += signed;
            if p.net_qty == 0 {
                p.avg_px = 0.0;
            } else if p.net_qty.signum() == signed.signum() {
                p.avg_px = px as f64;
            }
        }
        let snap = p.clone();
        let _ = self.tx.send(GwEvent::Position(snap));
    }

    pub fn position(&self, acct: &str) -> Option<&Position> {
        self.pos.get(acct)
    }
    pub fn orders(&self) -> &[OrderState] {
        &self.orders
    }
}

impl OrderGateway for MockGateway {
    fn submit(&mut self, req: OrderRequest) -> Result<(), GwError> {
        if self.bid == 0 && self.ask == 0 {
            return Err(GwError::Other("no market data yet".into()));
        }
        let basket = format!("B{}", self.next_id);
        self.next_id += 1;
        let market = matches!(req.kind, OrderKind::Market);
        let side = req.side;
        self.orders.push(OrderState {
            client_tag: req.client_tag.clone(), basket_id: Some(basket), req, status: OrderStatus::Working, filled: 0, avg_px: None,
        });
        let i = self.orders.len() - 1;
        if market {
            let px = if side == Side::Buy { self.ask } else { self.bid };
            self.fill(i, px);
        } else {
            let _ = self.tx.send(GwEvent::Order(self.orders[i].clone()));
        }
        Ok(())
    }

    fn modify(&mut self, basket_id: &str, qty: u32, kind: OrderKind) -> Result<(), GwError> {
        let o = self.orders.iter_mut().find(|o| o.basket_id.as_deref() == Some(basket_id) && o.status == OrderStatus::Working)
            .ok_or_else(|| GwError::UnknownOrder(basket_id.into()))?;
        o.req.qty = qty;
        o.req.kind = kind;
        let _ = self.tx.send(GwEvent::Order(o.clone()));
        Ok(())
    }

    fn cancel(&mut self, basket_id: &str) -> Result<(), GwError> {
        let o = self.orders.iter_mut().find(|o| o.basket_id.as_deref() == Some(basket_id) && o.status == OrderStatus::Working)
            .ok_or_else(|| GwError::UnknownOrder(basket_id.into()))?;
        o.status = OrderStatus::Cancelled;
        let _ = self.tx.send(GwEvent::Order(o.clone()));
        Ok(())
    }

    fn cancel_all(&mut self, account: &str) -> Result<(), GwError> {
        for o in self.orders.iter_mut().filter(|o| o.req.account == account && o.status == OrderStatus::Working) {
            o.status = OrderStatus::Cancelled;
            let _ = self.tx.send(GwEvent::Order(o.clone()));
        }
        Ok(())
    }

    fn flatten(&mut self, account: &str, sym: &SymbolId) -> Result<(), GwError> {
        self.cancel_all(account)?;
        let net = self.pos.get(account).map(|p| p.net_qty).unwrap_or(0);
        if net == 0 {
            return Ok(());
        }
        self.submit(OrderRequest {
            client_tag: format!("flatten-{}", self.next_id), account: account.into(), sym: sym.clone(),
            side: if net > 0 { Side::Sell } else { Side::Buy }, qty: net.unsigned_abs(), kind: OrderKind::Market,
        })
    }

    fn events(&mut self) -> Option<UnboundedReceiver<GwEvent>> {
        self.rx.take()
    }
    fn on_md(&mut self, ev: &MdEvent) {
        MockGateway::on_md(self, ev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trades(seed: u64, n: usize) -> Vec<Trade> {
        let mut f = MockFeed::new(seed, "ES", 20_000);
        f.subscribe(&"ES".into(), false).unwrap();
        let mut rx = f.events().unwrap();
        let mut out = vec![];
        while out.len() < n {
            f.pump();
            while let Ok(e) = rx.try_recv() {
                if let MdEvent::Trade(t) = e { out.push(t); }
            }
        }
        out.truncate(n);
        out
    }

    #[test]
    fn same_seed_same_trades() {
        assert_eq!(trades(42, 100), trades(42, 100));
        assert_ne!(trades(42, 100), trades(43, 100));
    }

    fn gw() -> MockGateway {
        let mut g = MockGateway::new(Symbol { id: "ES".into(), exchange: "CME".into(), tick_size: 0.25, point_value: 50.0 });
        g.on_md(&MdEvent::Bbo(Bbo { sym: "ES".into(), ts: 0, bid: 100, bid_qty: 5, ask: 101, ask_qty: 5 }));
        g
    }
    fn req(tag: &str, side: Side, kind: OrderKind) -> OrderRequest {
        OrderRequest { client_tag: tag.into(), account: "A".into(), sym: "ES".into(), side, qty: 1, kind }
    }

    #[test]
    fn market_buy_fills_at_ask_and_sell_at_bid() {
        let mut g = gw();
        g.submit(req("m1", Side::Buy, OrderKind::Market)).unwrap();
        assert_eq!(g.orders()[0].avg_px, Some(101.0));
        assert_eq!(g.position("A").unwrap().net_qty, 1);
        g.submit(req("m2", Side::Sell, OrderKind::Market)).unwrap();
        let p = g.position("A").unwrap();
        assert_eq!(p.net_qty, 0);
        assert_eq!(p.closed_pnl, (100.0 - 101.0) * 0.25 * 50.0);
    }

    #[test]
    fn limit_fills_only_when_price_trades_through() {
        let mut g = gw();
        g.submit(req("l1", Side::Buy, OrderKind::Limit(98))).unwrap();
        let t = |px| MdEvent::Trade(Trade { sym: "ES".into(), ts: 0, px, qty: 1, aggressor: Side::Sell });
        g.on_md(&t(99));
        assert_eq!(g.orders()[0].status, OrderStatus::Working);
        g.on_md(&t(98));
        assert_eq!(g.orders()[0].status, OrderStatus::Filled);
        assert_eq!(g.orders()[0].avg_px, Some(98.0));
    }

    #[test]
    fn cancel_and_flatten() {
        let mut g = gw();
        g.submit(req("l1", Side::Buy, OrderKind::Limit(90))).unwrap();
        let b = g.orders()[0].basket_id.clone().unwrap();
        g.cancel(&b).unwrap();
        assert_eq!(g.orders()[0].status, OrderStatus::Cancelled);
        assert!(g.cancel(&b).is_err());
        g.submit(req("m1", Side::Buy, OrderKind::Market)).unwrap();
        g.flatten("A", &"ES".into()).unwrap();
        assert_eq!(g.position("A").unwrap().net_qty, 0);
    }
}
