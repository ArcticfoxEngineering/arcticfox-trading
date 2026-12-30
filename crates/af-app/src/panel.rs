use crate::chart::{Chart, Study};
use crate::data::{now, Conn, Hub};
use crate::dlg::{field, foot, strip, Dlg};
use crate::model::*;
use crate::orders::Send;
use crate::trade::{self, Extra, TYPES};
use crate::{audit, dlg, grid, prof, App};
use af_core::store::DAY;
use af_core::*;
use af_ui::gfx::lerp;
use af_ui::sys;
use af_ui::ui::num_text;
use af_ui::{col, rect, Align, Rgb, Row, Ui, THEME};

pub type Line = (String, String, Option<Rgb>, bool);

pub fn values(c: &Chart, hub: Option<&Hub>, at: Option<usize>) -> Vec<Line> {
    let mut v: Vec<Line> = vec![];
    if c.s.is_empty() { return v; }
    let head = |v: &mut Vec<Line>, s: String| v.push((s, String::new(), None, true));
    let i = at.unwrap_or(c.lay.end.max(1) - 1).min(c.s.len() - 1);
    head(&mut v, if at.is_some() { "Chart Values for Column Under Pointer" } else { "Chart Values for Last Displayed Column" }.into());
    let (t, f) = (c.set.tick, c.set.format);
    let p = |x: i64| show(x as f64 * t, f);
    let inputs = |s: &Study| if s.set.show_inputs || s.def.native && s.def.id != crate::foot::NB { let n: Vec<String> = (0..s.def.inputs.len().min(20)).map(|k| grid::in_text(s, k)).collect(); format!("{} ({})", s.name(), n.join(", ")) } else { s.name() };
    let when = |i: usize| crate::draw::date_time(c.s.local(i));
    let tpo = c.study(prof::TPO).filter(|_| c.is_tpo());
    let day = tpo.and_then(|k| { let o = &c.studies[k].out.tpo; o.iter().rposition(|x| x.p.bars.contains(&i)).or(o.len().checked_sub(1)).map(|n| (k, n)) });
    let b = match day {
        Some((k, n)) => { let r = c.studies[k].out.tpo[n].p.bars.clone(); let q = &c.s.bars[r.clone()]; Bar { ts: q[0].ts, o: q[0].o, h: q.iter().map(|b| b.h).max().unwrap(), l: q.iter().map(|b| b.l).min().unwrap(), c: q[q.len() - 1].c, vol: q.iter().map(|b| b.vol).sum(), bid_vol: q.iter().map(|b| b.bid_vol).sum(), ask_vol: q.iter().map(|b| b.ask_vol).sum(), trades: q.iter().map(|b| b.trades).sum(), near: [0; 2] } }
        None => c.s.bars[i].clone(),
    };
    let first = day.map_or(i, |(k, n)| c.studies[k].out.tpo[n].p.bars.start);
    head(&mut v, format!("{} Begin Time", when(first)));
    head(&mut v, c.title());
    let chg = if first > 0 { b.c - c.s.bars[first - 1].c } else { 0 };
    let sign = |x: i64| Some(if x >= 0 { THEME.up } else { THEME.down });
    if c.set.values_price {
    v.push(("Price Chg".into(), p(chg), sign(chg), false));
    for (n, x) in [("Open", b.o), ("High", b.h), ("Low", b.l), ("Last", b.c)] { v.push((n.into(), p(x), None, false)); }
    for (n, x) in [("Volume", b.vol), ("# Trades", b.trades as u64), ("BidVol", b.bid_vol), ("AskVol", b.ask_vol)] { v.push((n.into(), if n == "# Trades" { x.to_string() } else { vol(x as f64) }, None, false)); }
    let d = b.ask_vol as i64 - b.bid_vol as i64;
    v.push(("AskVol - BidVol".into(), vol(d as f64), sign(d), false));
    }
    if let (Some(h), None) = (hub, at) { if let (Some(b), Some(a)) = (h.bid(), h.ask()) { v.push(("Bid".into(), format!("{} x {}", p(b.0), vol(b.1 as f64)), None, false)); v.push(("Ask".into(), format!("{} x {}", p(a.0), vol(a.1 as f64)), None, false)); } }
    let mut regions: Vec<usize> = c.studies.iter().filter(|s| !s.set.hide).map(|s| s.set.region).collect();
    regions.sort_unstable();
    regions.dedup();
    for r in regions {
        head(&mut v, format!("Region {r}"));
        for s in c.studies.iter().filter(|s| s.set.region == r && !s.set.hide) {
            let names = dlg::profile_names(c, &s.def.id);
            let fm = crate::draw::fmt(c, s);
            if prof::is_vbp(&s.def.id) {
                if !s.ins().yes(93) { continue; }
                head(&mut v, format!("{} (ID:{})", inputs(s), s.set.id));
                let Some(x) = s.out.vbp.iter().rfind(|x| x.bars.contains(&i)).or(s.out.vbp.last()) else { continue };
                for (n, name) in names.iter().enumerate().skip(1).filter(|(n, _)| !matches!(n, 19 | 20)) { v.push((name.clone(), prof::vbp_value(n, x, &c.s, t, fm, &s.ins()), match n { 3 => Some(s.ins().sg(2).color), 4 => Some(s.ins().sg(5).color), 5 | 6 => Some(s.ins().sg(3).color), _ => None }, false)); }
            } else if s.def.id == prof::TPO {
                let Some((_, n)) = day else { continue };
                head(&mut v, format!("{} (ID:{})", inputs(s), s.set.id));
                for (k, name) in names.iter().enumerate().skip(1) { let x = prof::tpo_value(k, &s.out.tpo[n], &c.s, t, fm, &s.ins()); if !x.is_empty() { v.push((name.clone(), x, None, false)); } }
            } else {
                head(&mut v, format!("{} (ID:{})", inputs(s), s.set.id));
                for (k, q) in s.set.subs.iter().take(s.def.subs.len()).enumerate().filter(|(_, q)| q.in_values && q.style != 5) {
                    let x = s.arr(k).get(i).copied().filter(|x| x.is_finite());
                    v.push((if q.short.is_empty() { s.def.subs[k].1.clone() } else { q.short.clone() }, x.map_or(String::new(), |x| show(x, fm)), Some(q.color), false));
                }
            }
        }
    }
    v
}

pub struct TradeUi {
    pub chart: u32,
    kind: usize,
    price: f64,
    limit: f64,
    pub side: bool,
    tall: i32,
}
fn side_room(w: i32, s: f32) -> i32 {
    let px = |v: f32| (v * s).round() as i32;
    let left = w - px(160.0);
    if left < px(300.0) { 0 } else { left.min(px(400.0)) }
}
fn page(u: &mut Ui, tall: i32) -> af_ui::Rect {
    let (all, id, d) = (u.c.bounds(), u.id("page"), u.px(12));
    let y = u.scroll(id, all, tall);
    rect(d, d - y, all.w - 2 * d, 1 << 20)
}
impl TradeUi {
    pub fn new(c: &Chart, side: bool) -> TradeUi {
        let p = c.s.bars.last().map_or(0.0, |b| b.c as f64 * c.set.tick);
        TradeUi { chart: c.key, kind: 0, price: p, limit: p, side, tall: 0 }
    }
    fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let k = self.chart;
        let c = &a.charts[&k];
        let (sym, tick, fmt, value) = (c.trade_symbol(), c.set.tick, c.set.format, c.set.tick_value);
        let (mut w, was) = (c.ticket, c.ticket);
        let hub = a.data.hubs.get(&sym).filter(|_| c.replay.is_none());
        let last = hub.and_then(|h| h.last.as_ref()).map(|l| l.px).or(c.s.bars.last().map(|b| b.c));
        let m = a.market(k);
        let of = |p: Option<Ticks>| p.filter(|_| c.replay.is_some()).map(|p| (p, 0));
        let (bid, ask) = (hub.and_then(|h| h.bid()).or(of(m.0)), hub.and_then(|h| h.ask()).or(of(m.1)));
        let px = |x: i64| show(x as f64 * tick, fmt);
        let mut r = page(u, self.tall);
        let begin = r.y;
        let t = u.t;
        let mut g = r.top(u.px(104));
        g = u.group(g, "");
        let mut q = g.top(u.px(24));
        let big = af_ui::Font { px: u.px(19), ..u.num_font() };
        let f = u.bold();
        u.c.text_in(q.left(q.w / 2), &sym, f, t.accent, Align::Left);
        u.c.text_in(q, &last.map_or(String::new(), px), big, t.text, Align::Right);
        let mut q = g.top(u.px(24));
        let f = u.num_font();
        u.c.text_in(q.left(q.w / 2), &format!("Bid {} x {}", bid.map_or("-".into(), |b| px(b.0)), bid.map_or("0".into(), |b| vol(b.1 as f64))), f, t.dim, Align::Left);
        u.c.text_in(q, &format!("Ask {} x {}", ask.map_or("-".into(), |b| px(b.0)), ask.map_or("0".into(), |b| vol(b.1 as f64))), f, t.dim, Align::Right);
        let pos = a.trade.position(&sym).cloned();
        let n = pos.as_ref().map_or(0, |p| p.net_qty);
        let mut q = g.top(u.px(26));
        u.c.text_in(q.left(q.w / 2), &if n == 0 { "Position 0".into() } else { format!("Position {n} @ {}", show(pos.as_ref().unwrap().avg_px * tick, fmt)) }, f, if n > 0 { t.up } else if n < 0 { t.down } else { t.text }, Align::Left);
        let (op, cl) = pos.as_ref().map_or((0.0, 0.0), |p| (p.open_pnl, p.closed_pnl));
        let open = if a.trade.waits(&sym) { "waits for a quote".into() } else { crate::model::cents(op) };
        let tint = |v: f64| if v > 0.004 { t.up } else if v < -0.004 { t.down } else { t.text };
        let closed = format!("   Closed {}", crate::model::cents(cl));
        u.c.text_in(q, &closed, f, tint(cl), Align::Right);
        let wide = u.c.text_w(&closed, f);
        q.right(wide);
        u.c.text_in(q, &format!("P/L {open}"), f, tint(op), Align::Right);
        r.top(u.px(10));
        let mut q = field(u, &mut r, "Quantity", 90);
        let id = u.id("qty");
        u.num(id, q.left(u.px(90)), &mut w.qty, 1.0, 1.0, 10_000.0);
        q.left(u.px(8));
        u.dim(q, "Right-click a button to change it");
        let mut q = r.top(u.px(26));
        r.top(u.px(8));
        let n = (q.w - 5 * u.px(5)) / 6;
        for b in &mut w.buttons {
            let z = q.left(n);
            q.left(u.px(5));
            if u.toggle(z, &af_ui::ui::num_text(*b), w.qty == *b) { w.qty = *b; }
            if u.inp().right && u.over(z) { *b = w.qty; u.again(); }
        }
        let q = field(u, &mut r, "Order Type", 90);
        let id = u.id("type");
        if u.combo(id, q, &mut self.kind, &TYPES.map(String::from)) { if let Some(l) = last { (self.price, self.limit) = (l as f64 * tick, l as f64 * tick); } }
        if self.kind > 0 { let q = field(u, &mut r, ["", "Limit Price", "Stop Price", "Stop Price", "Touch Price", "Stop Price", "Stop Price", "Limit Price"][self.kind], 90); let id = u.id("price"); u.num(id, q, &mut self.price, tick, -1e9, 1e9); }
        if matches!(self.kind, 3 | 6) { let q = field(u, &mut r, "Limit Price", 90); let id = u.id("limit"); u.num(id, q, &mut self.limit, tick, -1e9, 1e9); }
        if self.kind == 7 { let q = field(u, &mut r, "Goes (ticks)", 90); let id = u.id("chase"); u.num(id, q, &mut w.chase, 1.0, 1.0, 10_000.0); }
        let to = |v: f64| (v / tick).round() as i64;
        let far = last.map_or(0, |l| (to(self.price) - l).abs());
        let (kind, x) = match self.kind {
            1 => (OrderKind::Limit(to(self.price)), Extra::default()),
            2 => (OrderKind::Stop(to(self.price)), Extra::default()),
            3 => (OrderKind::StopLimit { stop: to(self.price), limit: to(self.limit) }, Extra::default()),
            4 => (OrderKind::Limit(to(self.price)), Extra { touch: true, ..Default::default() }),
            5 => (OrderKind::Stop(to(self.price)), Extra { trail: far, ..Default::default() }),
            6 => (OrderKind::StopLimit { stop: to(self.price), limit: to(self.limit) }, Extra { trail: far, ..Default::default() }),
            7 => (OrderKind::Limit(to(self.price)), Extra { chase: w.chase as i64, ..Default::default() }),
            _ => (OrderKind::Market, Extra::default()),
        };
        let mut go: Option<(Side, OrderKind, Extra)> = None;
        let pair = |u: &mut Ui, r: &mut af_ui::Rect, h: i32, l: &str, k: &str, on: bool| -> (bool, bool) {
            let mut q = r.top(u.px(h));
            r.top(u.px(7));
            let b = q.left(q.w / 2 - u.px(4));
            q.left(u.px(8));
            let one = |u: &mut Ui, z: af_ui::Rect, s: &str, c: Rgb| {
                let hot = u.over(z) && on;
                let f = u.bold();
                u.c.round(z, u.px(5), Some(lerp(t.panel, c, if hot { 0.5 } else { 0.28 })), Some(lerp(t.panel, c, 0.7)));
                u.c.text_in(z, s, f, if on { t.text } else { t.faint }, Align::Center);
                on && u.clicked(z)
            };
            (one(u, b, l, t.up), one(u, q, k, t.down))
        };
        let ready = last.is_some() && !(matches!(self.kind, 5 | 6) && far == 0);
        let (b, y) = pair(u, &mut r, 38, &format!("Buy {}", TYPES[self.kind]), &format!("Sell {}", TYPES[self.kind]), ready);
        if b || y { go = Some((if b { Side::Buy } else { Side::Sell }, kind, x)); }
        if let (Some(b), Some(s)) = (bid, ask) {
            let (x, y) = pair(u, &mut r, 28, "Buy Bid", "Sell Ask", true);
            if x { go = Some((Side::Buy, OrderKind::Limit(b.0), Extra::default())); }
            if y { go = Some((Side::Sell, OrderKind::Limit(s.0), Extra::default())); }
            let (x, y) = pair(u, &mut r, 28, "Buy Ask", "Sell Bid", true);
            if x { go = Some((Side::Buy, OrderKind::Limit(s.0), Extra::default())); }
            if y { go = Some((Side::Sell, OrderKind::Limit(b.0), Extra::default())); }
        }
        let q = r.top(u.px(24));
        u.check(q, "Use Attached Orders", &mut w.attach);
        r.top(u.px(4));
        let mut q = r.top(u.px(18));
        q.left(u.px(22));
        let n = (q.w - 2 * u.px(8)) / 3;
        for l in ["Quantity (0 = rest)", "Target (ticks)", "Stop (ticks)"] { let f = u.small(); u.c.text_in(q.left(n), l, f, t.dim, Align::Left); q.left(u.px(8)); }
        for (i, l) in w.legs.iter_mut().enumerate() {
            let mut q = r.top(u.px(26));
            r.top(u.px(5));
            u.dim(q.left(u.px(22)), &(i + 1).to_string());
            for (j, v) in l.iter_mut().enumerate() { let id = u.id("leg") ^ (i * 3 + j + 1) as u64; u.num(id, q.left(n), v, 1.0, 0.0, 10_000.0); q.left(u.px(8)); }
        }
        let two = |u: &mut Ui, r: &mut af_ui::Rect, l: &str, x: (&mut f64, f64), m: &str, y: (&mut f64, f64)| {
            let mut q = field(u, r, l, 130);
            let id = u.id(l);
            u.num(id, q.left(u.px(74)), x.0, 1.0, x.1, 10_000.0);
            q.left(u.px(8));
            u.dim(q.left(u.px(38)), m);
            u.num(id ^ 1, q.left(u.px(74)), y.0, 1.0, y.1, 10_000.0);
        };
        two(u, &mut r, "Stops Trail By", (&mut w.trail, 0.0), "after", (&mut w.after, 0.0));
        two(u, &mut r, "To Break Even At", (&mut w.even, 0.0), "plus", (&mut w.plus, -10_000.0));
        let mut q = field(u, &mut r, "Stop Limit Offset", 130);
        let id = u.id("offset");
        u.num(id, q.left(u.px(74)), &mut w.limit, 1.0, 0.0, 10_000.0);
        q.left(u.px(8));
        let (tg, st) = w.legs.iter().fold((0.0f64, 0.0f64), |m, l| (m.0.max(l[1]), m.1.max(l[2])));
        u.dim(q, &format!("{:.2} / {:.2} each", tg * value, st * value));
        for (x, y) in [(("Support Scale In", &mut w.rules.scale_in), ("Support Scale Out", &mut w.rules.scale_out)), (("Same Quantity in OCA Group", &mut w.rules.same), ("Cancel Orders on Flat", &mut w.rules.flat))] {
            let mut q = r.top(u.px(24));
            let z = q.left(q.w / 2);
            u.check(z, x.0, x.1);
            u.check(q, y.0, y.1);
        }
        r.top(u.px(5));
        let mut q = field(u, &mut r, "DOM Click", 74);
        let (id, wide) = (u.id("dom_near"), (q.w - u.px(66)) / 2);
        (w.dom_near, w.dom_far) = (w.dom_near.min(2), w.dom_far.min(3));
        u.combo(id, q.left(wide), &mut w.dom_near, &["Limit", "Market if Touched", "Limit Chase"].map(String::from));
        q.left(u.px(8));
        u.dim(q.left(u.px(58)), "with Shift");
        u.combo(id ^ 1, q, &mut w.dom_far, &["Stop", "Stop-Limit", "Trailing Stop", "Trailing Stop-Limit"].map(String::from));
        let working = a.trade.working(&sym).count();
        let b = r.top(u.px(30));
        let hit = strip(u, b, &[("Flatten", n != 0 || working > 0), ("Reverse", n != 0), (&format!("Cancel All ({working})"), working > 0), ("Orders", true)]);
        r.top(u.px(8));
        u.dim(rect(r.x, r.y, r.w, u.px(20)), if a.set.locked { "Trading is locked" } else { "Orders are simulated: nothing is sent to a broker." });
        if a.set.trade_account { u.dim(rect(r.x, r.y + u.px(20), r.w, u.px(20)), &format!("Trade Account: {}", a.trade.name())); }
        let tall = r.y - begin + u.px(if a.set.trade_account { 64 } else { 44 });
        if tall != self.tall { self.tall = tall; u.again(); }
        match hit { Some(0) => a.trade.flatten(&sym), Some(1) => { let att = a.charts[&self.chart].ticket.attached(); a.reverse(&sym, att) } Some(2) => a.work(crate::orders::Work::CancelAll(sym)), Some(_) => a.open_dlg(Dlg::Orders(0, None, 0.0, 0.0, Default::default())), None => {} }
        if hit.is_some() { a.redraw_all(); u.again(); }
        if w.rules != was.rules { a.trade.rules = w.rules; }
        if w != was { if let Some(c) = a.charts.get_mut(&k) { c.ticket = w; } u.again(); }
        if let Some((side, kind, x)) = go { a.send(vec![Send { chart: k, side, qty: w.qty.max(1.0) as u32, kind, att: w.attached(), x }], false); u.again(); }
        true
    }
}

const ORDER_STATES: [&str; 6] = ["All States", "Open", "Partially Filled", "Filled", "Canceled", "Rejected"];
fn cells(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

impl App {
    pub fn docks(&mut self) {
        if self.set.trade_side {
            let v: Vec<_> = self.dlgs.iter().filter_map(|(w, d)| match &d.0 { Dlg::Trade(t) if !t.side => Some((*w, t.chart)), _ => None }).collect();
            for (w, k) in v {
                if let Some(c) = self.charts.get_mut(&k) { c.set.trade_open = true; }
                self.dlgs.remove(&w);
                sys::destroy(w);
            }
        }
        for k in self.charts.keys().copied().collect::<Vec<_>>() {
            let have = self.dlgs.iter().find(|d| matches!(&d.1 .0, Dlg::Trade(t) if t.side && t.chart == k)).map(|d| *d.0);
            let c = self.charts.get_mut(&k).unwrap();
            let on = self.set.trade_side && c.set.trade_open && !self.side_off;
            let room = if on { side_room(sys::client(c.win).0, sys::scale(c.win)) } else { 0 };
            if c.room != room { c.room = room; c.dirty = true; sys::redraw(c.win); }
            let at = c.lay.side;
            match have {
                Some(w) if !on => {
                    self.dlgs.remove(&w);
                    sys::destroy(w);
                    if !self.set.trade_side { c.set.trade_open = false; let d = Dlg::Trade(TradeUi::new(c, false)); self.open_dlg(d); }
                }
                Some(w) if at.w == 0 => sys::show(w, sys::Show::Hide),
                Some(w) => {
                    if sys::get_rect(w) != at { sys::set_rect(w, at); }
                    sys::show(w, sys::Show::NoActivate);
                }
                None if on && at.w > 0 => {
                    let w = sys::create(sys::Kind::Child, "", at, c.win);
                    self.dlgs.insert(w, (Dlg::Trade(TradeUi::new(c, true)), Default::default()));
                    sys::show(w, sys::Show::NoActivate);
                }
                None => {}
            }
        }
    }
    pub fn panel(&mut self, d: &mut Dlg, u: &mut Ui) -> bool {
        set_unit(d.chart().and_then(|k| self.charts.get(&k)).map_or(1.0, |c| c.set.vol_unit));
        let t = u.t;
        let mut r = u.c.bounds();
        let fonts = &self.set.gfx.fonts;
        let face = match d { Dlg::Values(_) | Dlg::Quote(_) => Some(&fonts.values), Dlg::Tns(..) => Some(&fonts.tns), Dlg::Depth(_) => Some(&fonts.depth), Dlg::Summary => Some(&fonts.summary), _ => None };
        u.table_font = face.map(|f| f.on(u.font(), u.s));
        match d {
            Dlg::Trade(x) => return x.run(u, self),
            Dlg::Values(k) => {
                let c = &self.charts[k];
                let at = c.view.at.filter(|p| c.lay.plot.has(p.0, p.1)).and_then(|p| if c.is_tpo() { let k = c.study(prof::TPO)?; let n = prof::tpo_at(c.lay.cols.as_ref()?, p.0 as f32)?; Some(c.studies[k].out.tpo.get(n)?.p.bars.start) } else { let i = c.lay.geos.first()?.1.bar(p.0 as f32).round(); (i >= 0.0 && (i as usize) < c.s.len()).then_some(i as usize) });
                let v = values(c, self.data.hubs.get(&c.set.symbol), at);
                let id = u.id("values");
                let cols = [col("Name", 215, Align::Left), col("Value", 180, Align::Left)];
                u.table(id, r, &cols, v.len(), &mut None, &mut |i| { let x = &v[i]; Row { cells: vec![x.0.clone(), x.1.clone()], fg: if x.3 { Some(t.accent) } else { x.2 }, bg: x.3.then_some(t.raised), span: x.3, ..Default::default() } });
            }
            Dlg::Quote(k) => {
                let c = &self.charts[k];
                let (t0, f) = (c.set.tick, c.set.format);
                let h = self.data.hubs.get(&c.set.symbol);
                let p = |x: i64| show(x as f64 * t0, f);
                let mut v: Vec<(&str, String, Option<Rgb>)> = vec![("Symbol", c.set.symbol.clone(), Some(t.accent)), ("Description", c.set.desc.clone(), None)];
                let day = day_of(c);
                let last = h.and_then(|h| h.last.as_ref());
                if let Some(l) = last.map(|l| l.px).or(c.s.bars.last().map(|b| b.c)) {
                    v.push(("Last", p(l), None));
                    if let Some(q) = last { v.push(("Last Size", vol(q.qty as f64), None)); v.push(("Last Trade", if q.aggressor == Side::Sell { "At Bid" } else { "At Ask" }.into(), Some(if q.aggressor == Side::Sell { t.down } else { t.up }))); }
                    if let Some(z) = day.as_ref().and_then(|d| d.1).or(h.and_then(|h| h.prev)) { let d = l - z; let w = Some(if d >= 0 { t.up } else { t.down }); v.push(("Net Change", p(d), w)); v.push(("Percent Change", format!("{:.2}%", d as f64 / z as f64 * 100.0), w)); v.push(("Prior Last", p(z), None)); }
                }
                if let Some(h) = h { if let (Some(b), Some(a)) = (h.bid(), h.ask()) { for (n, x) in [("Bid", p(b.0)), ("Bid Size", vol(b.1 as f64)), ("Ask", p(a.0)), ("Ask Size", vol(a.1 as f64)), ("Spread", p(a.0 - b.0))] { v.push((n, x, None)); } } }
                if let Some((b, _)) = day { for (n, x) in [("Daily Open", p(b.o)), ("Daily High", p(b.h)), ("Daily Low", p(b.l)), ("Daily Volume", vol(b.vol as f64)), ("Daily Number of Trades", b.trades.to_string()), ("Daily Bid Volume", vol(b.bid_vol as f64)), ("Daily Ask Volume", vol(b.ask_vol as f64))] { v.push((n, x, None)); } }
                v.push(("Tick Size", num_text(t0), None));
                v.push(("Currency Value Per Tick", num_text(c.set.tick_value), None));
                if let Some(l) = last { v.push(("Last Trade Time (UTC)", crate::draw::date_time(l.ts.div_euclid(1_000_000_000)), None)); }
                let id = u.id("quote");
                u.table(id, r, &[col("Field", 170, Align::Left), col("Value", 150, Align::Left)], v.len(), &mut None, &mut |i| Row { cells: vec![v[i].0.into(), v[i].1.clone()], tint: v[i].2.map(|c| (1, c)).into_iter().collect(), ..Default::default() });
            }
            Dlg::Tns(k, min) => {
                let c = &self.charts[k];
                let (t0, f, sym) = (c.set.tick, c.set.format, c.set.symbol.clone());
                let zone = c.set.zone(self.set.zone);
                let g = self.set.gfx_of(&c.set);
                let mut b = r.top(u.px(38)).inset(u.px(6));
                let clear = u.button(b.left(u.px(70)), "Clear");
                b.left(u.px(14));
                u.dim(b.left(u.px(110)), "Minimum Volume");
                let id = u.id("min");
                u.num(id, b.left(u.px(80)), min, 1.0, 0.0, 1e6);
                if clear { if let Some(h) = self.data.hubs.get_mut(&sym) { h.tns.clear(); } }
                let Some(h) = self.data.hubs.get(&sym) else { return true };
                let v: Vec<&crate::data::Tns> = h.tns.iter().rev().filter(|x| x.qty as f64 >= *min).collect();
                let cols = [col("Month-Day", 72, Align::Left), col("Time", 112, Align::Left), col("Price", 76, Align::Right), col("Volume", 60, Align::Right), col("Type", 76, Align::Left), col("Bid x Ask", 120, Align::Left)];
                let id = u.id("tns");
                u.table(id, r, &cols, v.len(), &mut None, &mut |i| {
                    let x = v[i];
                    let l = x.ts.div_euclid(1_000_000_000) + af_chart::time::offset(zone, x.ts);
                    let w = crate::draw::date_time(l);
                    let (whole, k) = if x.sell { ("tns_bid_back", if x.bid != 0 && x.px < x.bid { ["tns_below_back", "tns_below_text"] } else { ["tns_bid_back", "tns_bid_text"] }) } else { ("tns_ask_back", if x.ask != 0 && x.px > x.ask { ["tns_above_back", "tns_above_text"] } else { ["tns_ask_back", "tns_ask_text"] }) };
                    let (back, q) = (g.tint(k[0]), g.tint(k[1]));
                    let bg = if back == af_ui::NONE { t.field } else if g.own(k[0]).or(g.own(whole)).is_some() { back } else { lerp(t.field, back, if x.qty >= 20 { 0.30 } else { 0.10 }) };
                    Row { cells: vec![w[5..10].into(), format!("{}.{:06}", &w[12..], x.ts.rem_euclid(1_000_000_000) / 1000), show(x.px as f64 * t0, f), vol(x.qty as f64), if x.sell { "Bid Trade" } else { "Ask Trade" }.into(), format!("{} x {}", show(x.bid as f64 * t0, f), show(x.ask as f64 * t0, f))], bg: Some(bg), tint: vec![(2, q), (4, q)], ..Default::default() }
                });
            }
            Dlg::Depth(k) => {
                let c = &self.charts[k];
                let (t0, f, sym) = (c.set.tick, c.set.format, c.set.symbol.clone());
                let mut b = r.top(u.px(38)).inset(u.px(6));
                let (mut on, mut heat) = (self.set.record_depth, c.set.heat);
                let q = b.left(u.px(220));
                if u.check(q, "Record Market Depth Data", &mut on) { self.set.record_depth = on; self.save_settings(); }
                let q = b.left(u.px(220));
                if u.check(q, "Market Heatmap", &mut heat) { self.charts.get_mut(k).unwrap().set.heat = heat; self.load_heat(&sym); self.redraw(*k); }
                let Some(h) = self.data.hubs.get(&sym) else { return true };
                let n = self.set.depth_levels.max(1.0) as usize;
                let (bids, asks): (Vec<_>, Vec<_>) = (h.bids.iter().rev().take(n).collect(), h.asks.iter().take(n).collect());
                let sum = |v: &[(&Ticks, &u32)]| v.iter().map(|x| *x.1 as u64).sum::<u64>();
                let (sb, sa) = (sum(&bids), sum(&asks));
                let max = bids.iter().chain(&asks).map(|x| *x.1).max().unwrap_or(1).max(1) as f32;
                let mut s = r.bottom(u.px(26)).inset(u.px(4));
                let font = u.num_font();
                u.c.text_in(s.left(s.w / 2), &format!("Bid total {}", bigv(sb as f64)), font, t.up, Align::Left);
                u.c.text_in(s, &format!("Ask total {}", bigv(sa as f64)), font, t.down, Align::Right);
                let cols = [col("Total", 60, Align::Right), col("Bid Size", 74, Align::Right), col("Bid", 100, Align::Right), col("Ask", 100, Align::Left), col("Ask Size", 74, Align::Left), col("Total", 60, Align::Left)];
                let id = u.id("depth");
                let (mut tb, mut ta) = (vec![], vec![]);
                for (v, o) in [(&bids, &mut tb), (&asks, &mut ta)] { let mut s = 0u64; for x in v { s += *x.1 as u64; o.push(s); } }
                let p = |x: i64| show(x as f64 * t0, f);
                u.table(id, r, &cols, bids.len().max(asks.len()), &mut None, &mut |i| {
                    let (b, a) = (bids.get(i), asks.get(i));
                    let e = String::new;
                    let k = |x: Option<&(&Ticks, &u32)>| x.map_or(0.0, |x| *x.1 as f32 / max);
                    let (x, y) = (k(b), k(a));
                    let bg = lerp(t.field, if x >= y { t.up } else { t.down }, x.max(y) * 0.28);
                    Row { cells: vec![tb.get(i).map_or(e(), |x| vol(*x as f64)), b.map_or(e(), |x| vol(*x.1 as f64)), b.map_or(e(), |x| p(*x.0)), a.map_or(e(), |x| p(*x.0)), a.map_or(e(), |x| vol(*x.1 as f64)), ta.get(i).map_or(e(), |x| vol(*x as f64))], bg: Some(bg), tint: vec![(0, t.dim), (2, t.up), (3, t.down), (5, t.dim)], ..Default::default() }
                });
            }
            Dlg::Summary => {
                let mut v = vec![];
                for k in self.books.get(self.cur).map_or(vec![], |b| b.charts.clone()) {
                    let c = &self.charts[&k];
                    let last = c.s.bars.last().map_or(String::new(), |b| show(b.c as f64 * c.set.tick, c.set.format));
                    for s in c.studies.iter().filter(|s| !s.set.hide) {
                        for (j, q) in s.set.subs.iter().take(s.def.subs.len()).enumerate().filter(|(_, q)| q.in_values && q.style != 5) {
                            if let Some(x) = s.arr(j).get(..c.s.len()).and_then(|a| a.last()).filter(|x| x.is_finite()) { v.push((vec![format!("#{}", c.num), c.set.symbol.clone(), c.set.period().name(), last.clone(), s.name(), s.def.subs[j].1.clone(), show(*x, crate::draw::fmt(c, s))], q.color)); }
                        }
                    }
                }
                let id = u.id("summary");
                let cols = [col("Chart", 46, Align::Left), col("Symbol", 100, Align::Left), col("Period", 90, Align::Left), col("Last", 80, Align::Right), col("Indicator", 210, Align::Left), col("Subgraph", 160, Align::Left), col("Value", 90, Align::Right)];
                u.table(id, r, &cols, v.len(), &mut None, &mut |i| Row { cells: v[i].0.clone(), tint: vec![(6, v[i].1)], ..Default::default() });
            }
            Dlg::Files => {
                let v: Vec<(String, String)> = self.data.loading.iter().map(|(s, h)| (s.clone(), format!("{h:?}"))).collect();
                if v.is_empty() { u.dim(r.inset(u.px(12)), "No download is running."); return true; }
                let id = u.id("files");
                u.table(id, r, &[col("Symbol", 260, Align::Left), col("Data", 200, Align::Left)], v.len(), &mut None, &mut |i| Row { cells: vec![v[i].0.clone(), v[i].1.clone()], ..Default::default() });
            }
            Dlg::Status => {
                let st = if self.data.busy() { "Connecting" } else if self.data.conn.is_some() { "Connected" } else { "Not connected" };
                let mut v = vec![("Data/Trade Service".to_string(), if self.data.conn_name.is_empty() { SERVICES[self.set.svc.service.min(4)].split("    ").next().unwrap().into() } else { self.data.conn_name.clone() }), ("State".into(), st.into()), ("Messages Received".into(), self.data.msgs.to_string()), ("Open Symbols".into(), self.data.hubs.len().to_string()), ("Historical Data Requests Running".into(), self.data.loading.len().to_string())];
                if let Some(Conn::Rithmic(_)) = &self.data.conn { v.push(("Orders".into(), "simulated; the order server of the service is not logged in to".into())); }
                for h in self.data.hubs.values() {
                    let age = h.last.as_ref().map_or("no trade yet".into(), |l| format!("last trade {} s ago", ((now() - l.ts) / 1_000_000_000).max(0)));
                    let p = store::intraday_path(std::path::Path::new(&self.set.data_dir), &h.sym);
                    let mb = std::fs::metadata(p).map_or(0.0, |m| m.len() as f64 / 1e6);
                    v.push((h.sym.clone(), format!("{}, {age}, data file {mb:.1} MB", if h.live { "receiving" } else { "not subscribed" })));
                }
                let id = u.id("status");
                u.table(id, r, &[col("Item", 210, Align::Left), col("Value", 380, Align::Left)], v.len(), &mut None, &mut |i| Row { cells: vec![v[i].0.clone(), v[i].1.clone()], ..Default::default() });
            }
            Dlg::Log(f) => {
                let mut b = r.top(u.px(38)).inset(u.px(6));
                u.dim(b.left(u.px(50)), "Filter");
                let id = u.id("filter");
                u.edit(id, b.left(u.px(240)), f);
                b.left(u.px(10));
                let hit = strip(u, b, &[("Copy", true), ("Clear", true)]);
                let w = f.to_lowercase();
                let v: Vec<&String> = self.log.iter().rev().filter(|l| l.to_lowercase().contains(&w)).collect();
                let id = u.id("log");
                u.table(id, r, &[col("", 800, Align::Left)], v.len(), &mut None, &mut |i| Row { cells: vec![v[i].clone()], ..Default::default() });
                match hit { Some(0) => sys::clip_text(u.w, &v.iter().rev().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")), Some(_) => { self.log.clear(); u.again(); } None => {} }
            }
            Dlg::Orders(page, sel, px, qty, view) => {
                let mut r = r.inset(u.px(8));
                let h = r.top(u.px(29));
                r.top(u.px(6));
                if u.tabs(h, page, &["Open Orders", "All Orders"]) { *sel = None; u.again(); }
                let mut b = r.bottom(u.px(29));
                r.bottom(u.px(8));
                let mut f = r.top(u.px(28));
                r.top(u.px(4));
                u.dim(f.left(u.px(48)), "Symbol");
                let (e, id) = (f.left(u.px(110)), u.id("ord_sym"));
                if u.edit(id, e, &mut view.sym) { *sel = None; }
                f.left(u.px(12));
                u.dim(f.left(u.px(40)), "State");
                let (id, names) = (u.id("ord_state"), ORDER_STATES.map(String::from));
                if u.combo(id, f.left(u.px(140)), &mut view.state, &names) { *sel = None; }
                let word = view.sym.to_lowercase();
                let look = |s: &str| { let x = self.charts.values().find(|c| c.trade_symbol() == s).map(|c| (c.set.tick, c.set.format)); x.or(self.set.symbol(s).map(|x| (x.tick, x.format))).unwrap_or((1.0, 11)) };
                let from: Vec<OrderState> = if *page == 0 { self.trade.working("").cloned().collect() } else { self.trade.orders.iter().rev().cloned().collect() };
                let mut rows: Vec<(OrderState, Vec<String>)> = from.into_iter().filter(|o| (word.is_empty() || o.req.sym.to_lowercase().contains(&word)) && (view.state == 0 || trade::status(o).starts_with(ORDER_STATES[view.state]))).map(|o| {
                    let (tick, f) = look(&o.req.sym);
                    let (p1, p2) = trade::prices(&o, tick, f);
                    let c = vec![o.client_tag.clone(), o.req.sym.clone(), if o.req.side == Side::Buy { "Buy" } else { "Sell" }.into(), self.trade.kind(&o).into(), o.req.qty.to_string(), o.filled.to_string(), p1, p2, o.avg_px.map_or(String::new(), |p| show(p * tick, f)), trade::status(&o), crate::draw::date_time(self.trade.times(&o.client_tag).0.div_euclid(1_000_000_000))];
                    (o, c)
                }).collect();
                if let Some((c, down)) = view.sort {
                    let money = |x: &OrderState, p: Option<f64>| Some(p.map_or(f64::MIN, |p| p * look(&x.req.sym).0));
                    let key = |x: &(OrderState, Vec<String>)| match c {
                        6 => money(&x.0, trade::price(&x.0).map(|p| p as f64)),
                        7 => money(&x.0, if let OrderKind::StopLimit { limit, .. } = x.0.req.kind { Some(limit as f64) } else { None }),
                        8 => money(&x.0, x.0.avg_px),
                        10 => Some(self.trade.times(&x.0.client_tag).0 as f64), 0 | 4 | 5 => x.1[c].parse().ok(), _ => None,
                    };
                    rows.sort_by(|x, y| { let o = match (key(x), key(y)) { (Some(a), Some(b)) => a.total_cmp(&b), _ => x.1[c].cmp(&y.1[c]) }; if down { o.reverse() } else { o } });
                }
                let heads = ["Order ID", "Symbol", "Side", "Type", "Quantity", "Filled", "Price 1", "Price 2", "Avg Fill", "Status", "Entry Time (UTC)"];
                let al = |k: usize| if matches!(k, 4..=8) { Align::Right } else { Align::Left };
                let cols: Vec<_> = heads.iter().enumerate().map(|(k, n)| col(&format!("{n}{}", match view.sort { Some((c, d)) if c == k => if d { " v" } else { " ^" }, _ => "" }), [60, 100, 46, 60, 60, 50, 80, 80, 80, 150, 140][k], al(k))).collect();
                let id = u.id("orders");
                if let Some(c) = u.header_click(id, r, &cols) { view.sort = match view.sort { Some((k, d)) if k == c => Some((c, !d)), _ => Some((c, false)) }; }
                let v: Vec<OrderState> = rows.iter().map(|x| x.0.clone()).collect();
                let mut at = sel.as_ref().and_then(|t| v.iter().position(|o| o.client_tag == *t));
                let hit = u.table(id, r, &cols, v.len(), &mut at, &mut |i| {
                    let o = &v[i];
                    let state = match &o.status { OrderStatus::Filled => t.up, OrderStatus::Cancelled => t.dim, OrderStatus::Rejected(_) => t.down, OrderStatus::PartFilled => t.warn, _ => t.text };
                    Row { cells: rows[i].1.clone(), tint: vec![(2, if o.req.side == Side::Buy { t.up } else { t.down }), (9, state)], ..Default::default() }
                });
                let ctx = u.id("orders_ctx");
                if let Some(i) = hit.right { at = Some(i); u.pop(ctx, &["Modify Order", "Cancel Order", "Cancel All Orders Of Symbol", "Flatten Position Of Symbol"].map(String::from)); }
                let o = at.and_then(|i| v.get(i));
                *sel = o.map(|o| o.client_tag.clone());
                let live = o.is_some_and(|o| self.trade.working("").any(|w| w.client_tag == o.client_tag));
                if let (Some(_), Some(o)) = (hit.click, o) { let (tick, _) = look(&o.req.sym); (*px, *qty) = (trade::price(o).map_or(0.0, |p| p as f64 * tick), o.req.qty as f64); u.again(); }
                let tick = o.map_or(0.25, |o| look(&o.req.sym).0);
                u.dim(b.left(u.px(40)), "Price");
                let id = u.id("px");
                u.num(id, b.left(u.px(100)), px, tick, -1e9, 1e9);
                b.left(u.px(10));
                u.dim(b.left(u.px(58)), "Quantity");
                let id = u.id("qty");
                u.num(id, b.left(u.px(74)), qty, 1.0, 1.0, 10_000.0);
                b.left(u.px(10));
                let tag = o.map(|o| o.client_tag.clone()).unwrap_or_default();
                let sym = o.map(|o| o.req.sym.clone()).unwrap_or_default();
                match u.picked(ctx) {
                    Some(0) if live => { let p = o.and_then(trade::price).map(|_| (*px / tick).round() as i64); self.work(Work::Change(tag.clone(), p, Some(*qty as u32))); }
                    Some(1) if live => self.work(Work::Cancel(tag.clone())),
                    Some(2) if !sym.is_empty() => self.work(Work::CancelAll(sym)),
                    Some(3) if !sym.is_empty() => self.trade.flatten(&sym),
                    _ => {}
                }
                let any = self.trade.working("").next().is_some();
                use crate::orders::Work;
                match strip(u, b, &[("Modify", live), ("Cancel Order", live), ("Cancel All Orders", any)]) {
                    Some(0) => { let p = o.and_then(trade::price).map(|_| (*px / tick).round() as i64); self.work(Work::Change(tag, p, Some(*qty as u32))); }
                    Some(1) => self.work(Work::Cancel(tag)),
                    Some(_) => self.work(Work::CancelAll(String::new())),
                    None => return true,
                }
                self.redraw_all();
                u.again();
            }
            Dlg::Positions(sel) => {
                let mut r = r.inset(u.px(8));
                let b = r.bottom(u.px(29));
                r.bottom(u.px(8));
                let v: Vec<Position> = self.trade.pos.values().cloned().collect();
                let look = |s: &str| self.set.symbol(s).map_or((1.0, 11), |x| (x.tick, x.format));
                let look = |s: &str| self.charts.values().find(|c| c.trade_symbol() == s).map_or_else(|| look(s), |c| (c.set.tick, c.set.format));
                let cols = [col("Symbol", 150, Align::Left), col("Account", 70, Align::Left), col("Position", 64, Align::Right), col("Avg Price", 90, Align::Right), col("Open P/L", 90, Align::Right), col("Closed P/L", 90, Align::Right), col("Commissions", 80, Align::Right), col("Daily Net P/L", 90, Align::Right)];
                let fee = |sym: &str| self.trade.fills.iter().filter(|f| f.sym == sym).fold(0.0, |t, f| t + f.qty as f64 * self.set.symbol(sym).map_or(0.0, |x| x.commission));
                let id = u.id("positions");
                let sign = |x: f64| if x > 0.004 { t.up } else if x < -0.004 { t.down } else { t.text };
                let mut at = sel.as_ref().and_then(|s| v.iter().position(|p| p.sym == *s));
                u.table(id, r, &cols, v.len(), &mut at, &mut |i| { let p = &v[i]; let (tick, f) = look(&p.sym); Row { cells: vec![p.sym.clone(), self.trade.name(), p.net_qty.to_string(), if p.net_qty == 0 { String::new() } else { show(p.avg_px * tick, f) }, if self.trade.waits(&p.sym) { String::new() } else { crate::model::cents(p.open_pnl) }, crate::model::cents(p.closed_pnl), crate::model::cents(fee(&p.sym)), crate::model::cents(p.open_pnl + p.closed_pnl - fee(&p.sym))], tint: vec![(2, sign(p.net_qty as f64)), (4, sign(p.open_pnl)), (5, sign(p.closed_pnl)), (7, sign(p.open_pnl + p.closed_pnl - fee(&p.sym)))], ..Default::default() } });
                let s = at.and_then(|i| v.get(i)).map(|p| p.sym.clone());
                *sel = s.clone();
                let on = s.is_some();
                match strip(u, b, &[("Flatten Position", on), ("Reverse Position", on), ("Flatten All", v.iter().any(|p| p.net_qty != 0))]) { Some(0) => self.trade.flatten(&s.unwrap()), Some(1) => {
                    let s = s.unwrap();
                    let att = self.charts.values().find(|c| c.trade_symbol() == s).map_or(Default::default(), |c| c.ticket.attached());
                    self.reverse(&s, att)
                } Some(_) => self.trade.flatten(""), None => return true }
                self.redraw_all();
                u.again();
            }
            Dlg::Balance => {
                let (o, c) = self.trade.pos.values().fold((0.0, 0.0), |s, p| (s.0 + p.open_pnl, s.1 + p.closed_pnl));
                let fees = self.trade.fees(&self.set);
                let lim = if self.set.loss_limit > 0.0 { format!("{:.2}", self.set.loss_limit) } else { "none".into() };
                let v: Vec<(&str, String)> = vec![("Trade Account", format!("{} (simulated)", self.trade.name())), ("Open Positions Profit/Loss", crate::model::cents(o)), ("Closed Profit/Loss", crate::model::cents(c)), ("Commissions", crate::model::cents(fees)), ("Daily Profit/Loss", crate::model::cents(self.trade.today(&self.set))), ("Daily Loss Limit", lim), ("Loss Limit Left", if self.set.loss_limit > 0.0 { format!("{:.2}", (self.set.loss_limit + self.trade.today(&self.set)).max(0.0)) } else { "none".into() }), ("Flatten Positions At", if self.set.flat_time > 0.0 { grid::hms(self.set.flat_time) } else { "off".into() }), ("Open Positions", self.trade.pos.values().filter(|p| p.net_qty != 0).count().to_string()), ("Fills", self.trade.fills.len().to_string()), ("Contracts Traded", self.trade.fills.iter().map(|f| f.qty as u64).sum::<u64>().to_string()), ("Working Orders", self.trade.working("").count().to_string()), ("Trading Locked", if self.set.locked { "Yes" } else { "No" }.into())];
                let id = u.id("balance");
                u.table(id, r, &[col("Item", 210, Align::Left), col("Value", 180, Align::Right)], v.len(), &mut None, &mut |i| Row { cells: vec![v[i].0.into(), v[i].1.clone()], ..Default::default() });
            }
            Dlg::Activity(a) => {
                let mut b = r.top(u.px(38)).inset(u.px(6));
                let hit = strip(u, b.left(u.px(400)), &[("Copy", true), ("Save To File", true), ("Clear", true)]);
                b.left(u.px(14));
                for (name, w, v) in [("Symbol", 100, 0), ("From", 100, 1), ("To", 100, 2)] {
                    u.dim(b.left(u.px(48)), name);
                    let id = u.id(name) ^ 0x4143;
                    let e = b.left(u.px(w));
                    u.edit(id, e, match v { 0 => &mut a.sym, 1 => &mut a.from, _ => &mut a.to });
                    b.left(u.px(8));
                }
                let h = r.top(u.px(29));
                if u.tabs(h, &mut a.page, &["Activity", "Trades", "Statistics"]) { a.sel = None; u.again(); }
                let (heads, rows, tint) = self.activity_rows(a);
                let cols: Vec<_> = heads.iter().map(|&(n, w, al)| col(n, w, al)).collect();
                let id = u.id("activity") ^ a.page as u64;
                let n = rows.len();
                u.table(id, r, &cols, n, &mut a.sel, &mut |i| { let x = &rows[i]; Row { cells: x.clone(), tint: tint.map_or(vec![], |c| vec![(c, if x[c].starts_with('-') { t.down } else { t.up })]), ..Default::default() } });
                let text = std::iter::once(heads.iter().map(|h| h.0).collect::<Vec<_>>().join("\t")).chain(rows.iter().map(|r| r.join("\t"))).collect::<Vec<_>>().join("\n");
                match hit {
                    Some(0) => sys::clip_text(u.w, &text),
                    Some(1) => { let r = std::fs::write("TradeActivityLog.txt", text); self.say(match r { Ok(()) => "Saved TradeActivityLog.txt".into(), Err(e) => format!("TradeActivityLog.txt: {e}") }); }
                    Some(_) => { self.trade.log.clear(); audit::clear(now()); a.read = None; u.again(); }
                    None => {}
                }
            }
            Dlg::Alerts(sel, page) => {
                let mut r = r.inset(u.px(8));
                let h = r.top(u.px(29));
                r.top(u.px(6));
                if u.tabs(h, page, &["Alerts Log", "Symbol Alerts", "Chart and Indicator Alerts"]) { *sel = None; u.again(); }
                let b = r.bottom(u.px(29));
                r.bottom(u.px(8));
                let id = u.id("alerts") ^ *page as u64;
                match *page {
                    0 => {
                        let v = &self.alerts;
                        u.table(id, r, &[col("Time", 150, Align::Left), col("Source", 260, Align::Left), col("Alert", 360, Align::Left)], v.len(), sel, &mut |i| { let x = &v[v.len() - 1 - i]; Row { cells: cells(&[&x[3], &x[1], &x[2]]), ..Default::default() } });
                        if strip(u, b, &[("Clear", !v.is_empty())]).is_some() { self.alerts.clear(); u.again(); }
                    }
                    1 => {
                        let v = &self.set.alerts;
                        u.table(id, r, &[col("Symbol", 110, Align::Left), col("Condition", 230, Align::Left), col("Option", 80, Align::Left), col("Triggered", 200, Align::Left), col("Comment", 150, Align::Left)], v.len(), sel, &mut |i| { let x = &v[i]; Row { cells: vec![x.symbol.clone(), format!("{} {} {}", FIELDS[x.field.min(8)], CMPS[x.cmp.min(6)], num_text(x.value)), if x.again { "Continuous" } else { "One Time" }.into(), x.hit.as_ref().map_or(String::new(), |h| format!("{} at {}", num_text(h.1), h.0)), x.comment.clone()], ..Default::default() } });
                        let i = sel.filter(|i| *i < v.len());
                        match (strip(u, b, &[("Add", true), ("Set Again", i.is_some()), ("Remove", i.is_some()), ("Remove All", !v.is_empty())]), i) {
                            (Some(0), _) => { let s = self.active().map(|k| self.charts[&k].set.clone()).unwrap_or_default(); self.open_dlg(Dlg::AddAlert(SymAlert { symbol: s.symbol, tick: s.tick, sound: 1, field: 3, cmp: 4, ..Default::default() })); return true; }
                            (Some(1), Some(i)) => { let x = &mut self.set.alerts[i]; (x.hit, x.was) = (None, None); }
                            (Some(2), Some(i)) => { self.set.alerts.remove(i); *sel = None; }
                            (Some(3), _) => self.set.alerts.clear(),
                            _ => return true,
                        }
                        self.save_settings();
                        u.again();
                    }
                    _ => {
                        let v: Vec<(u32, Option<usize>, Vec<String>)> = self.chart_list().into_iter().flat_map(|k| { let c = &self.charts[&k]; std::iter::once((k, None, &c.set.alert, String::new())).chain(c.studies.iter().enumerate().map(move |(i, s)| (k, Some(i), &s.set.alert, s.name()))).filter(|x| !x.2.formula.trim().is_empty()).map(|x| (x.0, x.1, vec![c.title(), x.3, x.2.formula.clone(), if x.2.enabled { "On" } else { "Off" }.into()])).collect::<Vec<_>>() }).collect();
                        let h = u.table(id, r, &[col("Chart", 220, Align::Left), col("Indicator", 160, Align::Left), col("Alert Condition", 320, Align::Left), col("State", 50, Align::Left)], v.len(), sel, &mut |i| Row { cells: v[i].2.clone(), ..Default::default() });
                        let x = sel.and_then(|i| v.get(i));
                        let on = x.is_some();
                        let hit = strip(u, b, &[("Settings", on), ("On/Off", on)]).or(h.dbl.map(|_| 0));
                        if let (Some(m), Some((k, i, _))) = (hit, x) {
                            if m == 0 { match i { Some(i) => { let d = Dlg::study(*k, &self.charts[k], *i); self.open_dlg(d); } None => self.open_grid(grid::Target::Chart(*k), 4) } } else { let c = self.charts.get_mut(k).unwrap(); let a = match i { Some(i) => &mut c.studies[*i].set.alert, None => &mut c.set.alert }; a.enabled ^= true; }
                            u.again();
                        }
                    }
                }
            }
            _ => { let b = r.bottom(u.px(50)).inset(u.px(9)); return foot(u, b, &["Close"]).is_none(); }
        }
        true
    }

    pub fn check_symbol_alerts(&mut self) {
        let mut out = vec![];
        for i in 0..self.set.alerts.len() {
            let x = &self.set.alerts[i];
            if x.hit.is_some() && !x.again { continue; }
            if !self.data.hubs.contains_key(&x.symbol) { let (s, t) = (x.symbol.clone(), x.tick.max(1e-9)); self.data.open(&s, t, ""); continue; }
            let h = &self.data.hubs[&x.symbol];
            let Some(l) = h.last.as_ref() else { continue };
            let (_, o, hi, lo, vol, n) = h.day;
            let p = |v: i64| h.px(v);
            let v = match x.field { 0 => p(o), 1 => p(hi), 2 => p(lo), 4 => vol as f64, 5 => n as f64, 6 => (p(o) + p(hi) + p(lo) + p(l.px)) / 4.0, 7 => (p(hi) + p(lo) + p(l.px)) / 3.0, 8 => (p(hi) + p(lo)) / 2.0, _ => p(l.px) };
            let x = &mut self.set.alerts[i];
            if x.check(v) { x.hit = Some((audit::stamp(), v)); out.push((x.symbol.clone(), format!("{} {} {} | now {} {}", FIELDS[x.field.min(8)], CMPS[x.cmp.min(6)], num_text(x.value), num_text(v), x.comment), x.sound, x.show_log, x.popup)); }
        }
        if out.is_empty() { return; }
        for (s, t, n, log, popup) in out {
            if log && !self.set.alert_log { self.open_dlg(Dlg::Alerts(None, 0)); }
            if popup && !self.set.alert_popup { self.open_dlg(Dlg::Message("Alert".into(), format!("{s}\n\n{}", self.set.alert_text(t.clone(), n)))); }
            self.alarm(s, t, n);
        }
        self.save_settings();
    }
    pub fn prompt_done(&mut self, id: u32, text: &str) {
        if id & crate::cmd::SYMBOL_ENTRY != 0 && id & crate::cmd::CHART_NAME == 0 {
            let k = id & !crate::cmd::SYMBOL_ENTRY;
            if self.charts.contains_key(&k) && !text.trim().is_empty() { self.set_symbol(k, text.trim(), "", 0.0); }
            return;
        }
        if id & crate::cmd::CHART_NAME != 0 {
            let k = id & !crate::cmd::CHART_NAME;
            if let Some(c) = self.charts.get_mut(&k) { c.set.title = text.into(); }
            self.title();
            return self.redraw(k);
        }
        if id != 0 { return self.sheet_text(id, text); }
        let c = self.cur;
        if let (Some(b), false) = (self.books.get_mut(c), text.is_empty()) {
            let n = store::file_stem(text);
            if n != b.name && std::path::Path::new(&format!("{n}.afc")).exists() { self.say(format!("There is a chartbook {n} already")); } else { b.name = n; b.path = None; }
        }
        self.show_book(c);
    }
    fn activity_rows(&self, a: &mut dlg::Act) -> (Vec<(&'static str, i32, Align)>, Vec<Vec<String>>, Option<usize>) {
        let n = self.trade.log.len() * 2 + self.trade.replay as usize;
        if a.read.as_ref().is_none_or(|x| x.0 != n) { a.read = Some((n, audit::read(std::path::Path::new(audit::DIR), 0, i64::MAX).0)); }
        let all = &a.read.as_ref().unwrap().1;
        let (from, to) = (grid::parse_ymd(&a.from).unwrap_or(0.0) as i64 * DAY, grid::parse_ymd(&a.to).filter(|d| *d > 0.0).map_or(i64::MAX, |d| (d as i64 + 1) * DAY - 1));
        let sym = a.sym.to_lowercase();
        let (inr, hit) = (|t: i64| t >= from && t <= to, |s: &str| s.to_lowercase().contains(&sym));
        let (l, r) = (Align::Left, Align::Right);
        match a.page {
            0 => (vec![("Date-Time (UTC)", 140, l), ("Activity", 110, l), ("Symbol", 90, l), ("Order ID", 60, l), ("Side", 46, l), ("Quantity", 60, r), ("Type", 60, l), ("Information", 260, l)],
                all.iter().rev().filter(|e| !e.sym.is_empty() && inr(e.ts) && hit(&e.sym)).map(|e| vec![audit::utc(e.ts), e.what.clone(), e.sym.clone(), e.id.clone(), format!("{:?}", e.side), e.qty.to_string(), e.kind.clone(), e.info.clone()]).collect(), None),
            1 => (vec![("Symbol", 100, l), ("Trade Type", 70, l), ("Entry Time (UTC)", 140, l), ("Exit Time (UTC)", 140, l), ("Entry Price", 80, r), ("Exit Price", 80, r), ("Quantity", 60, r), ("Profit/Loss (C)", 90, r), ("Cumulative P/L (C)", 110, r), ("Commission (C)", 96, r), ("Duration", 90, r)], {
                let mut sum = 0.0;
                let mut v: Vec<Vec<String>> = self.trade_pairs(all, &inr, &hit).iter().map(|p| {
                    sum += p.pl;
                    let f = self.charts.values().find(|c| c.trade_symbol() == p.sym).map(|c| c.set.format).or(self.set.symbol(&p.sym).map(|x| x.format));
                    let px = |v: f64| f.map_or_else(|| num_text(v), |f| show(v, f));
                    let secs = (p.t_out - p.t_in) / 1_000_000_000;
                    vec![p.sym.clone(), if p.long { "Long" } else { "Short" }.into(), audit::utc(p.t_in), audit::utc(p.t_out), px(p.p_in), px(p.p_out), p.qty.to_string(), crate::model::cents(p.pl), crate::model::cents(sum), format!("{:.2}", p.fee), format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)]
                }).collect();
                v.reverse();
                v
            }, Some(7)),
            _ => (vec![("All / Symbol / Day", 150, l), ("Trades", 60, r), ("Winners %", 70, r), ("Net P/L", 90, r), ("Average", 80, r), ("Gross Profit", 90, r), ("Gross Loss", 90, r), ("Profit Factor", 80, r), ("Largest Win", 90, r), ("Largest Loss", 90, r)],
                audit::stats(&self.trade_pairs(all, &inr, &hit)).iter().map(|s| s.cells()).collect(), Some(3)),
        }
    }
    fn trade_pairs(&self, all: &[audit::Entry], inr: &dyn Fn(i64) -> bool, hit: &dyn Fn(&str) -> bool) -> Vec<audit::Pair> {
        let g = &self.set;
        let fee = |s: &str| if g.list_fees { g.symbol(s).map_or(0.0, |x| x.commission) } else { 0.0 };
        let start = if g.list_day > 0.0 { (g.list_day * 86_400.0 + g.list_time) as i64 * 1_000_000_000 } else { 0 };
        audit::pairs(all, &audit::How { lifo: g.list_lifo, filter: g.list_filter, start, fee: &fee }).into_iter().filter(|p| inr(p.t_out) && hit(&p.sym)).collect()
    }
    pub fn new_menu(&mut self) {
        let old = std::mem::replace(&mut self.menu, 0);
        self.menu = self.build_menu(&[]);
        if self.menu_on() { sys::set_menu(self.main, self.menu); }
        sys::menu_free(old);
    }
    pub fn rebuild_menu(&mut self) {
        self.keys = crate::cmd::shortcuts(&self.set);
        self.new_menu();
        self.frame_menus();
        self.save_settings();
        self.layout();
    }
}

pub fn day_of(c: &Chart) -> Option<(Bar, Option<i64>)> {
    let n = c.s.len().checked_sub(1)?;
    let d = c.s.day[n];
    let i = c.s.day.partition_point(|x| *x < d);
    let q = &c.s.bars[i..];
    let mut b = q[0].clone();
    for x in &q[1..] { b.h = b.h.max(x.h); b.l = b.l.min(x.l); b.c = x.c; b.vol += x.vol; b.trades += x.trades; b.bid_vol += x.bid_vol; b.ask_vol += x.ask_vol; }
    let _ = DAY;
    Some((b, i.checked_sub(1).map(|k| c.s.bars[k].c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_the_trade_window_can_be_reached() {
        let (mut c, mut m) = (af_ui::Canvas::new(400, 300), af_ui::ui::Mem::default());
        m.feed(&sys::Ev::Wheel(-120_000, 50, 50, Default::default()));
        let mut u = Ui::new(&mut c, &mut m, 0);
        assert_eq!(page(&mut u, 0).y, 12);
        m.feed(&sys::Ev::Wheel(-120_000, 50, 50, Default::default()));
        let mut u = Ui::new(&mut c, &mut m, 0);
        assert_eq!(page(&mut u, 840).y + 840 - 12, 300);
    }
    #[test]
    fn a_chart_keeps_a_part_of_its_width() {
        assert_eq!([400, 459, 460, 560, 900].map(|w| side_room(w, 1.0)), [0, 0, 300, 400, 400]);
        assert_eq!([600, 690, 1350].map(|w| side_room(w, 1.5)), [0, 450, 600]);
    }
}
