use crate::chart::Study;
use crate::data::{now, Conn};
use crate::draw::{font, Geo};
use crate::model::{big, show, Sub};
use crate::App;
use crate::opt;
use af_chart::options::{exposure, held, years, Exposure, Field};
use af_core::store::DAY;
use af_core::{Bar, Hist, Nanos, Opt};
use af_options::{index_legs, index_part, Answer, Chain, MapJob, Src, TRADES};
pub use af_options::{base, Chains, Map};
use af_ui::{rect, Align, Canvas, THEME};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

pub const GEX: &str = "arcticfox.gex_dex_profile";
const SEC: Nanos = 1_000_000_000;

fn realized(b: &[Bar]) -> f64 {
    let b = &b[b.len().saturating_sub(5000)..];
    let (Some(a), Some(z)) = (b.first(), b.last()) else { return 0.3 };
    let s: f64 = b.windows(2).filter(|w| w[0].c > 0 && w[1].c > 0).map(|w| (w[1].c as f64 / w[0].c as f64).ln().powi(2)).sum();
    (s / years(a.ts, z.ts)).sqrt().clamp(0.05, 3.0)
}

#[derive(Default)]
pub struct Out {
    pub e: Exposure,
    pub map: Map,
    of: (String, Nanos),
    pub text: Vec<String>,
    pub show: opt::Show,
    last: Nanos,
    drawn: Nanos,
}

pub struct Listed { pub opts: Vec<Opt>, pub spot: f64, pub note: String, pub syms: Vec<String> }
impl App {
    pub fn listed(&mut self, sym: &str, days: i64) -> Result<Listed, (String, Vec<String>)> {
        let t = now();
        let rithmic = if let Some(Conn::Rithmic(r)) = &self.data.conn { Some(r.clone()) } else { None };
        match self.chains.source(0, "", sym, rithmic.is_some(), t).map_err(|e| (e, vec![]))? {
            Src::Web(w) => {
                let every = if w.starts_with("COIN") { 30 * SEC } else { 3 * 3600 * SEC };
                if self.chains.asked.get(&w).is_none_or(|a| t - a > every) { self.chains.asked.insert(w.clone(), t); let _ = self.chains.jobs.send(w.clone()); }
                let own = vec![sym.to_string()];
                let near = crate::term::last(self, sym).map(|l| l.0);
                match self.chains.map.get(&w) {
                    None => Err(("Reading the options...".into(), own)),
                    Some(e) if e.opts.is_empty() => Err((e.from.clone(), own)),
                    Some(e) => match e.spot.or(near) { Some(spot) => Ok(Listed { opts: e.opts.clone(), spot, note: e.from.clone(), syms: own }), None => Err(("The price of the underlying is not known yet.".into(), own)) },
                }
            }
            Src::Cme(v, _) => {
                let mut best: Option<(f64, String, f64)> = None;
                for f in &v {
                    let Some(spot) = crate::term::last(self, f).map(|l| l.0).filter(|p| *p > 0.0) else { continue };
                    let oi = self.chains.of(rithmic.as_ref(), f, spot, days + 1, t);
                    if best.as_ref().is_none_or(|b| oi > b.0) { best = Some((oi, f.clone(), spot)); }
                }
                match best.filter(|b| b.0 > 0.0) { Some((_, f, spot)) => { let e = &self.chains.map[&f]; Ok(Listed { opts: e.opts.clone(), spot, note: e.from.clone(), syms: v }) } None => Err((format!("Reading the options on {}...", v.join(", ")), v)) }
            }
        }
    }
    pub fn options_tick(&mut self) {
        let t = now();
        while let Ok(a) = self.chains.done.try_recv() {
            let (k, r) = match a {
                Answer::Options(k, r) => (k, r),
                Answer::Trades(k, v) => { let l = self.chains.trades.entry(k).or_default(); opt::join(l, v); if l.len() > TRADES { let n = l.len() - TRADES * 9 / 10; l.drain(..n); } continue; }
            };
            let c = match r {
                Ok(c) => c,
                Err(e) => {
                    self.chains.asked.insert(k.clone(), t - 3 * 3600 * SEC + 60 * SEC);
                    self.note(format!("Options | {k} | {e}"));
                    Chain { from: e, ..Default::default() }
                }
            };
            self.chains.map.insert(k, c);
        }
        while let Ok(((k, id), f)) = self.chains.drawn.try_recv() {
            let Some(c) = self.charts.get_mut(&k) else { continue };
            let Some(n) = c.studies.iter().position(|s| s.set.id == id) else { continue };
            let map = c.studies[n].out.gex.map;
            let at = |t: Nanos| { let k = (t - f.t.0) as f64 / (f.t.1 - f.t.0).max(1) as f64 * (f.cols - 1) as f64; if k < 0.0 { f64::NAN } else { f.flip.get(k.round() as usize).copied().flatten().map_or(f64::NAN, |p| map.to(p)) } };
            let line = c.s.bars.iter().map(|b| at(b.ts)).collect();
            let s = &mut c.studies[n];
            s.out.arr.insert(3, line);
            s.out.gex.show.field = Some(Rc::new(f));
            c.dirty = true;
        }
        let keys: Vec<(u32, usize)> = self.charts.values().flat_map(|c| c.studies.iter().enumerate().filter(|(_, s)| (s.def.id == GEX || opt::text(&s.def.id).is_some()) && !s.set.hide).map(|(n, _)| (c.key, n))).collect();
        if keys.is_empty() && self.chains.futures.is_empty() || self.data.busy() { return; }
        let rithmic = if let Some(Conn::Rithmic(r)) = &self.data.conn { Some(r.clone()) } else { None };
        let (mut futures, mut daily) = (BTreeSet::new(), BTreeSet::new());
        for (k, n) in keys {
            let c = &self.charts[&k];
            let i = c.studies[n].ins();
            let id = c.studies[n].def.id.clone();
            let (d0, d1, reach, wait) = (i.v(4) as i64, i.v(5) as i64, i.v(6).clamp(0.5, 300.0) / 100.0, i.v(14).clamp(1.0, 3600.0) as i64);
            let src = self.chains.source(i.pick(1), i.text(15), &crate::multi::home(&c.set.symbol), rithmic.is_some(), t);
            if let Ok(Src::Cme(v, _)) = &src { futures.extend(v.iter().filter(|f| **f != c.set.symbol).cloned()); }
            let legs = if let Ok(Src::Web(w)) = &src { w.strip_prefix("OCC:").and_then(|x| index_legs(&crate::multi::home(&c.set.symbol), x, t.div_euclid(DAY))) } else { None };
            if let Some(l) = &legs { futures.extend(l.iter().map(|x| x.0.clone()).filter(|f| *f != c.set.symbol)); daily.extend(l.iter().map(|x| x.0.clone())); }
            let old = &c.studies[n].out.gex;
            let view = (id == opt::MAP && i.pick(20) == 0).then(|| {
                let (lo, hi) = c.lay.geos.first().map_or((0.0, 1.0), |g| (g.1.lo, g.1.hi));
                let secs = match c.s.period { af_chart::Period::Secs(x) if x < 86_400 => x, _ => 86_400 };
                (c.s.bars.get(c.lay.first).map_or(t, |b| b.ts).max(t - 5 * DAY).min(t), t + i.v(23).clamp(0.0, 500.0) as i64 * secs * SEC, lo, hi)
            });
            let left = |f: &Field, v: (Nanos, Nanos, f64, f64)| { let (a, b) = (old.map.back(v.2), old.map.back(v.3)); f.t.0 > v.0 || f.t.1 < v.1 - (v.1 - t) / 4 || f.p.0 > a.min(b) || f.p.1 < a.max(b) };
            let moved_away = view.is_some_and(|v| old.show.field.as_ref().is_some_and(|f| left(f, v)) && t - old.drawn > SEC);
            if t - old.last < wait * SEC && !moved_away { continue; }
            let live = self.data.hubs.get(&c.set.symbol).and_then(|h| h.last.as_ref()).map(|l| l.px as f64 * c.set.price_mult);
            let Some(last) = live.or(c.s.bars.last().map(|b| b.c as f64)).map(|p| p * c.set.tick).filter(|p| *p > 0.0) else { continue };
            let mut out = Out { last: t, map: old.map, of: old.of.clone(), drawn: old.drawn, ..Default::default() };
            let kept = old.show.field.clone();
            let mut found: Option<(String, f64)> = None;
            match src {
                Err(e) => out.text.push(e),
                Ok(Src::Web(w)) => {
                    let every = if w.starts_with("COIN") { 30 * SEC } else { 3 * 3600 * SEC };
                    if self.chains.asked.get(&w).is_none_or(|a| t - a > every) { self.chains.asked.insert(w.clone(), t); let _ = self.chains.jobs.send(w.clone()); }
                    if let (Some(coin), true) = (w.strip_prefix("COIN:"), id == opt::ORDERS || id == opt::VOLUME && i.pick(20) > 0) {
                        let key = format!("TRADES:{coin}");
                        if self.chains.asked.get(&key).is_none_or(|a| t - a > 10 * SEC) { self.chains.asked.insert(key.clone(), t); let _ = self.chains.jobs.send(format!("{key}|{}", i.v(27))); }
                    }
                    match self.chains.map.get(&w) {
                        None => out.text.push("Reading the options...".into()),
                        Some(e) if e.opts.is_empty() => out.text.push(e.from.clone()),
                        Some(e) => {
                            let of = (w.clone(), e.at);
                            let part = legs.and_then(|l| { let p = |k: usize| { let h = self.data.hubs.get(&l[k].0)?; Some((h.close? as f64 * h.tick, l[k].1)) }; index_part(p(0)?, p(1)?) });
                            if let Some(p) = part { out.map = Map::Shift(last * (1.0 - p)); } else if let Some(s) = e.spot { if out.of != of { out.map = Map::new(last, s, false); } } else { out.map = Map::Shift(0.0); }
                            out.of = of;
                            found = Some((w, match out.map { Map::Shift(d) => last - d, Map::Scale(r) => last / r, Map::Inverse(q) => q / last }));
                        }
                    }
                }
                Ok(Src::Cme(v, inverse)) => {
                    let mut best: Option<(f64, String, f64)> = None;
                    for f in &v {
                        let hub = self.data.hubs.get(f);
                        let there = hub.and_then(|h| h.last.as_ref().map(|l| l.px as f64).or(h.bid().zip(h.ask()).map(|(b, a)| (b.0 + a.0) as f64 / 2.0)).or(h.close.map(|p| p as f64)).map(|p| p * h.tick));
                        let Some(spot) = if *f == c.set.symbol { Some(last) } else { there }.filter(|p| *p > 0.0) else { continue };
                        let oi = self.chains.of(rithmic.as_ref(), f, spot, d1.clamp(1, 400) + 1, t);
                        if best.as_ref().is_none_or(|b| oi > b.0) { best = Some((oi, f.clone(), spot)); }
                    }
                    match best.filter(|b| b.0 > 0.0) {
                        Some((_, f, spot)) => { out.map = if f == c.set.symbol { Map::Shift(0.0) } else { Map::new(last, spot, inverse) }; found = Some((f, spot)); }
                        None => out.text.push(format!("Reading the options on {}...", v.join(", "))),
                    }
                }
            }
            if let Some((name, spot)) = found {
                let e = &self.chains.map[&name];
                let today = t.div_euclid(DAY);
                let mut v: Vec<Opt> = e.opts.iter().filter(|o| { let d = o.expiry.div_euclid(DAY) - today; d >= d0 && d <= d1 && o.expiry > t && (o.strike / spot - 1.0).abs() <= reach }).cloned().collect();
                let guess = i.pick(45) == 1 && !name.starts_with("COIN:") && v.iter().any(|o| o.vol > 0.0);
                if guess { for o in &mut v { o.oi += o.vol; } }
                let usual = if e.usual > 0.0 { e.usual } else { realized(&c.s.bars) };
                let fm = c.set.format;
                let moved = match out.map { Map::Shift(d) if d.abs() > c.set.tick => format!(", strikes moved by {}{}", if d > 0.0 { "+" } else { "" }, show(d, fm)), Map::Scale(_) => ", at the same distance in percent".into(), Map::Inverse(_) => ", turned round".into(), _ if name.strip_prefix("OCC:").is_some_and(|x| !c.set.symbol.contains(x)) => ", strikes taken as prices of the chart".into(), _ => String::new() };
                let days: BTreeSet<i64> = v.iter().map(|o| o.expiry.div_euclid(DAY)).collect();
                let source = format!("{}{}; {} contracts, {} days{moved}", e.from, if guess { ", volume of today added (estimate)" } else { "" }, big(v.iter().map(|o| o.oi).sum::<f64>()), days.len());
                if v.is_empty() && id != opt::ORDERS && !(id == opt::VOLUME && i.pick(20) > 0) { out.text.push(format!("{}: no open contracts within {:.1}% of the price in {d0} to {d1} days", e.from, reach * 100.0)); } else if id != GEX {
                    let trades = self.chains.trades.get(&name).map_or(&[][..], |v| &v[..]);
                    out.show = opt::work(&id, &i, &opt::Data { v: &v, trades, spot, now: t, usual, year: if name.starts_with("COIN:") { 365.0 } else { 252.0 }, map: out.map, s: &c.s, tick: c.set.tick, fmt: fm, zone: c.s.opts.sess.zone });
                    out.show.field = kept;
                    out.text.push(source);
                    if let Some(q) = view.filter(|_| t - out.drawn > SEC) {
                        let room = (q.3 - q.2) * 0.4;
                        let (a, b) = (out.map.back((q.2 - room).max(q.2 * 0.5)), out.map.back(q.3 + room));
                        out.drawn = t;
                        let _ = self.chains.maps.send(MapJob { of: (k, c.studies[n].set.id), v: held(&v, usual), t: (q.0 - (q.1 - q.0) / 4, q.1), p: (a.min(b), a.max(b)), size: (72, i.v(25).clamp(20.0, 600.0) as usize), spot });
                    }
                } else {
                    out.e = exposure(&v, spot, t, usual);
                    let money = |x: f64| format!("{}${}", if x < 0.0 { "-" } else { "+" }, big(x.abs()));
                    out.text.push(format!("GEX {} per 1%    DEX {}    Zero gamma {}", money(out.e.gex), money(out.e.dex), out.e.flip.map_or("-".into(), |p| show(out.map.to(p), fm))));
                    out.text.push(source);
                }
            }
            let c = self.charts.get_mut(&k).unwrap();
            let len = c.s.len();
            let s = &mut c.studies[n];
            let line = |p: Option<f64>| vec![p.map_or(f64::NAN, |p| out.map.to(p)); len];
            s.out.arr = if id == GEX { HashMap::from([(5, line(out.e.flip)), (6, line(out.e.walls.0)), (7, line(out.e.walls.1))]) } else {
                let mut a = std::mem::take(&mut out.show.arr);
                if let (opt::MAP, Some(old)) = (id.as_str(), s.out.arr.remove(&3)) { a.insert(3, old); }
                a
            };
            s.out.gex = out;
            c.dirty = true;
            if let Some(f) = &mut c.flow { f.touch(); }
        }
        if futures != self.chains.futures {
            for f in futures.difference(&self.chains.futures) { let tick = self.set.symbol(f).map_or(0.01, |s| s.tick); self.data.quote(f, tick); }
            self.chains.futures = futures;
            self.release();
        }
        for s in daily {
            if self.data.hubs.get(&s).is_none_or(|h| h.close.is_some()) { continue; }
            if let Some(t) = self.data.own_tick(&s, &self.set) { self.data.ask(&s, t, Hist::D1, now() - 10 * DAY, i64::MAX, false); }
        }
    }
}

fn joined(text: &str, name: &str, price: &str) -> String { format!("{} And {name} {price}", text.strip_suffix(price).unwrap_or(text).trim_end()) }
#[cfg(test)]
#[test]
fn levels_at_one_price_keep_their_names() {
    assert_eq!(joined(&joined("Put Wall 6900", "Zero Gamma", "6900"), "X", "6900"), "Put Wall And Zero Gamma And X 6900");
}


pub fn lines(st: &Study, format: usize) -> Vec<(f64, Sub, String)> {
    let (i, o) = (st.ins(), &st.out.gex);
    let mut v: Vec<(f64, Sub, String)> = vec![];
    for (on, p, sg, name) in [(i.yes(12), o.e.walls.0, 6, "Call Wall"), (i.yes(12), o.e.walls.1, 7, "Put Wall"), (i.yes(11), o.e.flip, 5, "Zero Gamma")] {
        let (Some(p), sb) = (p.filter(|_| on).map(|p| o.map.to(p)), i.sg(sg)) else { continue };
        if sb.style == 5 { continue; }
        match v.iter_mut().find(|x| x.0 == p) { Some(x) => x.2 = joined(&x.2, name, &show(p, format)), None => v.push((p, sb, format!("{name} {}", show(p, format)))) }
    }
    v
}

pub fn draw(c: &mut Canvas, g: &Geo, ch: &crate::chart::Chart, st: &Study, format: usize) {
    let (i, o, s) = (st.ins(), &st.out.gex, g.s);
    let f = font(g, 11);
    let top = opt::first_line(ch, GEX, f, s);
    let r = g.r;
    let left = i.pick(8) == 1;
    strikes(c, g, st);
    for (p, sb, t) in lines(st, format) {
        let y = g.y(p);
        if y < r.y as f32 || y > r.b() as f32 { continue; }
        c.styled(r.x as f32, y, r.r() as f32, y, (sb.width as f32 * s).max(1.0), sb.line as u32, sb.color, 0.9);
        let w = c.text_w(&t, f);
        let table = ch.studies.iter().any(|q| q.def.id == opt::SUMMARY && !q.set.hide);
        let high = i.yes(13) as i32 * o.text.len() as i32 * (f.px + 6) + top + r.y;
        c.text(if left { r.r() - w - 8 } else if table || y as i32 - f.px - 4 < high { r.x + (r.w - w) / 2 } else { r.x + 8 }, y as i32 - f.px - 4, &t, f, sb.color);
    }
    if i.yes(13) {
        for (n, t) in o.text.iter().enumerate() {
            let (w, y) = (c.text_w(t, f), r.y + top + n as i32 * (f.px + 6));
            c.fill_a(rect(r.x + 4, y, w + 10, f.px + 5), g.back, 0.8);
            c.text(r.x + 9, y + 1, t, f, af_ui::seen(if n == 0 { THEME.text } else { THEME.dim }, g.back));
        }
    }
}

pub fn strikes(c: &mut impl crate::tools::Paint, g: &Geo, st: &Study) {
    let (i, o, s) = (st.ins(), &st.out.gex, g.s);
    let f = font(g, 11);
    let r = g.r;
    let (mode, split, left, values) = (i.pick(2), i.pick(3) == 1, i.pick(8) == 1, i.yes(9));
    let strikes: Vec<f64> = o.e.levels.iter().map(|l| l.strike).collect();
    let gap = strikes.windows(2).map(|w| w[1] - w[0]).fold(f64::MAX, f64::min);
    if gap < f64::MAX && gap > 0.0 {
        let least = if values { 12.0 * s } else { 3.0 * s } as f64;
        let mid = strikes[strikes.len() / 2];
        let px = ((g.y(o.map.to(mid + gap)) - g.y(o.map.to(mid))).abs() as f64).max(1e-6);
        let join = if i.v(10) > 0.0 { i.v(10) } else { gap * [1.0, 2.0, 4.0, 5.0, 10.0, 20.0, 40.0, 50.0, 100.0, 200.0, 500.0].into_iter().find(|m| m * px >= least).unwrap_or(1000.0) };
        let mut rows = BTreeMap::<i64, [f64; 6]>::new();
        for l in &o.e.levels { let q = rows.entry((l.strike / join).round() as i64).or_default(); for k in 0..2 { q[k] += l.gex[k]; q[2 + k] += l.dex[k]; q[4 + k] += l.oi[k] * if k == 0 { 1.0 } else { -1.0 }; } }
        let sets: &[(usize, u32)] = match mode { 0 => &[(0, 1)], 1 => &[(2, 3)], 2 => &[(0, 1), (2, 3)], _ => &[(4, 1)] };
        let full = r.w as f32 * (i.v(7) as f32 / 100.0).clamp(0.02, 1.0) / sets.len() as f32;
        let h = ((px * join / gap) as f32 - 1.0).clamp(1.0, 60.0 * s);
        for (n, (k, sg)) in sets.iter().enumerate() {
            let (up, down) = (i.sg(*sg), i.sg(sg + 1));
            let top = rows.values().map(|q| if split { q[*k].abs().max(q[k + 1].abs()) } else { (q[*k] + q[k + 1]).abs() }).fold(0.0, f64::max);
            if top <= 0.0 { continue; }
            let base = if left { r.x as f32 + full * n as f32 } else { r.r() as f32 - full * n as f32 };
            for (row, q) in &rows {
                let y = g.y(o.map.to(*row as f64 * join));
                if y < r.y as f32 - h || y > r.b() as f32 + h { continue; }
                let parts: &[(f64, f32, f32)] = &if split { [(q[*k], -h / 2.0, h / 2.0), (q[k + 1], 0.0, h / 2.0)] } else { [(q[*k] + q[k + 1], -h / 2.0, h), (0.0, 0.0, 0.0)] };
                for (v, dy, hh) in parts.iter().filter(|p| p.0 != 0.0) {
                    let sb = if *v > 0.0 { &up } else { &down };
                    if sb.style == 5 { continue; }
                    let w = (v.abs() / top) as f32 * full * 0.94;
                    let z = rect(if left { base as i32 } else { (base - w) as i32 }, (y + dy).round() as i32, (w as i32).max(1), (*hh as i32).max(1));
                    c.fill_a(z, sb.color, if v.abs() == top { 0.85 } else { 0.5 });
                    if values && *hh >= f.px as f32 * 0.85 {
                        let t = big(*v);
                        let tw = c.text_w(&t, f) + 8;
                        let x = match (left, z.w > tw) { (true, true) => z.x + 4, (true, false) => z.r() + 4, (false, true) => z.r() - tw + 4, _ => z.x - tw + 4 };
                        c.text_in(rect(x, z.y, tw, z.h), &t, f, af_ui::seen(THEME.text, g.back), Align::Left);
                    }
                }
            }
        }
    }
}
