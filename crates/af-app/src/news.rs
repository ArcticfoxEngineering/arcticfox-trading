use crate::chart::Chart;
use crate::draw::Geo;
use crate::prof::In;
use crate::tools::Paint;
use af_core::store::{civil, days_from_civil};
use af_core::Nanos;
use af_ui::{rect, sys, Align, Font, Rect, THEME};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const NEWS: &str = "arcticfox.news";
const URL: &str = "https://nfs.faireconomy.media/ff_calendar_thisweek.json";
const SEC: i64 = 1_000_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub ts: Nanos,
    pub title: String,
    pub cur: String,
    pub impact: u32,
    pub forecast: String,
    pub previous: String,
}
struct Feed { v: Vec<News>, why: String, next: Nanos, busy: bool, fresh: bool, minute: i64, started: bool }
static FEED: Mutex<Feed> = Mutex::new(Feed { v: vec![], why: String::new(), next: 0, busy: false, fresh: false, minute: 0, started: false });

pub fn when(s: &str) -> Option<Nanos> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let zone = match s.get(19..20)? { "Z" => 0, c => { let v = n(20..22)? * 3600 + n(23..25)? * 60; if c == "-" { -v } else { v } } };
    Some((days_from_civil(n(0..4)?, n(5..7)? as u32, n(8..10)? as u32) * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)? - zone) * SEC)
}
fn read(text: &str) -> Result<Vec<News>, String> {
    let j: Vec<serde_json::Value> = serde_json::from_str(text).map_err(|e| format!("the calendar cannot be read: {e}"))?;
    let mut v: Vec<News> = j.iter().filter_map(|x| {
        let t = |k: &str| x[k].as_str().unwrap_or("").trim().to_string();
        Some(News { ts: when(&t("date"))?, title: t("title"), cur: t("country"), impact: match t("impact").as_str() { "High" => 1, "Medium" => 2, "Holiday" => 4, _ => 3 }, forecast: t("forecast"), previous: t("previous") })
    }).collect();
    v.sort_by_key(|n| n.ts);
    Ok(v)
}
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
pub fn use_dir(dir: &Path) { let mut d = DIR.lock().unwrap(); if d.is_none() { *d = Some(dir.into()); } }
pub fn week() -> (Vec<News>, String) { let f = FEED.lock().unwrap(); (f.v.clone(), f.why.clone()) }
pub fn busy() -> bool { FEED.lock().unwrap().busy }
pub fn tick(now: Nanos) -> bool {
    let fresh = keep(now);
    let card = CARD.lock().unwrap().until > now;
    fresh | card
}
pub fn keep(now: Nanos) -> bool {
    let Some(file) = DIR.lock().unwrap().as_ref().map(|d| d.join("news.json")) else { return false };
    let mut f = FEED.lock().unwrap();
    if !std::mem::replace(&mut f.started, true) {
        if let Ok(v) = std::fs::read_to_string(&file).map_err(|e| e.to_string()).and_then(|t| read(&t)) {
            let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(i64::MAX / 2, |d| d.as_nanos() as i64);
            (f.v, f.next, f.fresh) = (v, now + (3600 * SEC - age).max(0), true);
        }
    }
    if !f.busy && now >= f.next {
        f.busy = true;
        std::thread::spawn(move || {
            let r = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())
                .and_then(|rt| rt.block_on(async { af_free::http::Http::default().get(URL, None).await }))
                .and_then(|b| { let t = String::from_utf8_lossy(&b).into_owned(); read(&t).map(|v| (v, t)) });
            let mut f = FEED.lock().unwrap();
            f.busy = false;
            f.fresh = true;
            match r {
                Ok((v, t)) => { (f.v, f.why, f.next) = (v, String::new(), now + 3600 * SEC); let _ = crate::model::write_safe(&file, &t); }
                Err(e) => (f.why, f.next) = (e, now + 600 * SEC),
            }
        });
    }
    let minute = now.div_euclid(60 * SEC);
    std::mem::replace(&mut f.fresh, false) | (std::mem::replace(&mut f.minute, minute) != minute)
}
fn shown(i: &In, v: &[News]) -> Vec<News> {
    let cur = i.text(2).to_uppercase();
    let cur: Vec<&str> = cur.split([',', ';', ' ']).filter(|c| !c.is_empty()).collect();
    v.iter().filter(|n| (if n.impact == 4 { i.yes(13) } else { n.impact as usize <= i.pick(1) + 1 }) && (cur.is_empty() || n.cur == "All" || cur.contains(&n.cur.as_str()))).cloned().collect()
}
struct Card { chart: isize, x: Rect, shut: Nanos, showing: Nanos, until: Nanos }
static CARD: Mutex<Card> = Mutex::new(Card { chart: 0, x: Rect { x: 0, y: 0, w: 0, h: 0 }, shut: 0, showing: 0, until: 0 });
pub fn used(w: af_ui::Hwnd) { let mut c = CARD.lock().unwrap(); if c.chart != w as isize { (c.chart, c.x) = (w as isize, rect(0, 0, 0, 0)); } }
pub fn click(w: af_ui::Hwnd, x: i32, y: i32) -> bool {
    let mut c = CARD.lock().unwrap();
    let hit = c.chart == w as isize && c.until > crate::data::now() && c.x.has(x, y);
    if hit { c.shut = c.showing; sys::redraw(w); }
    hit
}
fn due(v: &[News], now: Nanos, before: i64, after: i64, shut: Nanos) -> Vec<News> {
    let Some(ts) = v.iter().filter(|n| n.impact != 4 && n.ts != shut && now >= n.ts - before * 60 * SEC && now < n.ts + after * 60 * SEC).map(|n| n.ts).max_by_key(|t| (*t <= now, if *t <= now { *t } else { -*t })) else { return vec![] };
    v.iter().filter(|n| n.ts == ts && n.impact != 4).cloned().collect()
}
fn against(r: &(String, f64), forecast: &str) -> String {
    let Some(f) = crate::web::number(forecast) else { return String::new() };
    let unit: String = forecast.trim().chars().rev().take_while(|c| !c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    let d = r.1 - f;
    if d.abs() < 1e-9 { return "as forecast".into(); }
    format!("{}{unit} {} forecast", crate::term::big(d.abs()), if d > 0.0 { "above" } else { "below" })
}
fn card(c: &mut impl Paint, r: Rect, s: f32, i: &In, all: &[News], now: Nanos, zone: usize) {
    let (before, after) = (i.v(15).clamp(0.0, 120.0) as i64, i.v(16).clamp(0.0, 120.0) as i64);
    let shut = CARD.lock().unwrap().shut;
    let v = due(all, now, before, after, shut);
    let Some(ts) = v.first().map(|n| n.ts) else { return };
    let px = |k: f32| (k * s) as i32;
    let f = Font { face: "Segoe UI", px: px(13.0), weight: 400 };
    let (bold, small) = (Font { face: "Segoe UI Semibold", weight: 600, ..f }, Font { px: px(11.0), ..f });
    let got = crate::web::results(&v, now);
    let most = i.v(17).clamp(0.0, 8.0) as usize;
    let mut heads: Vec<crate::web::Head> = vec![];
    if most > 0 { let due = if now >= ts { ts + (now - ts) / (60 * SEC) * 60 * SEC } else { 0 }; let (all, _) = crate::web::heads(due); for n in &v { for h in crate::web::related(&all, n, now, most) { if heads.len() < most && !heads.contains(&h) { heads.push(h); } } } }
    let (line, pad) = (px(19.0), px(12.0));
    let shown = v.len().min(5);
    let wide = px(330.0).min(r.w - px(16.0));
    let high = pad * 2 + line + shown as i32 * line * 2 + if v.len() > shown { line } else { 0 } + if heads.is_empty() { 0 } else { px(8.0) + line * heads.len() as i32 };
    if wide < px(160.0) || high > r.h { return; }
    let t = |a: Nanos| (a as f64 / (0.5 * SEC as f64)).clamp(0.0, 1.0);
    let k = t(now - (ts - before * 60 * SEC)).min(t(ts + after * 60 * SEC - now));
    let out = ((1.0 - k * (2.0 - k)) * (high + px(12.0)) as f64) as i32;
    let q = rect(r.r() - wide - px(12.0), r.b() - high - px(12.0) + out, wide, high);
    let look = i.sg(v.iter().map(|n| n.impact).min().unwrap_or(1)).color;
    c.fill_a(q, THEME.raised, 1.0);
    c.round(q, 0, None, Some(THEME.line));
    c.fill_a(rect(q.x, q.y, q.w, px(3.0)), look, 1.0);
    let (x, w, mut y) = (q.x + pad, q.w - pad * 2, q.y + pad);
    let d = ts - now;
    let left = if d <= 0 { "now".into() } else if d < 60 * SEC { format!("in {} s", d / SEC + 1) } else { format!("in {}:{:02}", d / (60 * SEC), d / SEC % 60) };
    c.text_in(rect(x, y, w - px(24.0), line), &format!("{}   {left}", clock(ts, zone, now)), bold, look, Align::Left);
    let shut = rect(q.r() - px(28.0), q.y + px(6.0), px(24.0), px(24.0));
    c.text_in(shut, "\u{d7}", Font { px: px(17.0), ..f }, THEME.dim, Align::Center);
    y += line;
    for (n, g) in v.iter().zip(&got).take(shown) {
        c.text_in(rect(x, y, w, line), &format!("{}  {}", n.cur, n.title), bold, THEME.text, Align::Left);
        y += line;
        let told = format!("Forecast: {}   Previous: {}", if n.forecast.is_empty() { "none" } else { &n.forecast }, if n.previous.is_empty() { "none" } else { &n.previous });
        let said = match g { Some(g) => { let a = against(g, &n.forecast); if a.is_empty() { g.0.clone() } else { format!("{}, {a}", g.0) } } None if now < ts => String::new(), None if crate::web::source(&n.cur, &n.title).is_some() => "waiting for the number".into(), None => "no official source is read".into() };
        if said.is_empty() { c.text_in(rect(x, y, w, line), &told, f, THEME.dim, Align::Left); } else {
            let a = c.text_w(&said, bold) + px(10.0);
            c.text_in(rect(x, y, w, line), &said, bold, if g.is_some() { THEME.text } else { THEME.warn }, Align::Left);
            c.text_in(rect(x + a, y, w - a, line), &format!("F {}  P {}", if n.forecast.is_empty() { "none" } else { &n.forecast }, if n.previous.is_empty() { "none" } else { &n.previous }), small, THEME.dim, Align::Left);
        }
        y += line;
    }
    if v.len() > shown { c.text_in(rect(x, y, w, line), &format!("and {} more", v.len() - shown), small, THEME.dim, Align::Left); y += line; }
    if !heads.is_empty() {
        y += px(4.0);
        c.fill_a(rect(x, y, w, 1), THEME.line, 1.0);
        y += px(4.0);
        for h in &heads { c.text_in(rect(x, y, w, line), &format!("{}  {}", h.from, h.title), small, THEME.dim, Align::Left); y += line; }
    }
    let mut m = CARD.lock().unwrap();
    (m.x, m.showing, m.until) = (shut, ts, now + SEC);
}
fn left(d: Nanos) -> String {
    let m = d.div_euclid(60 * SEC);
    if m < 0 { return format!("{} min ago", -m); }
    if m < 60 { format!("in {m} min") } else if m < 1440 { format!("in {} h {:02} min", m / 60, m % 60) } else { format!("in {} d {} h", m / 1440, m % 1440 / 60) }
}
pub fn clock(ts: Nanos, zone: usize, now: Nanos) -> String {
    let at = |t: Nanos| t.div_euclid(SEC) + af_chart::time::offset(zone, t);
    let (l, day) = (at(ts), at(ts).div_euclid(86_400));
    let hm = format!("{:02}:{:02}", l.rem_euclid(86_400) / 3600, l.rem_euclid(3600) / 60);
    if day == at(now).div_euclid(86_400) { return hm; }
    let (_, m, d) = civil(day);
    format!("{} {d:02}/{m:02} {hm}", ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][day.rem_euclid(7) as usize])
}

pub fn draw(c: &mut impl Paint, g: &Geo, ch: &Chart, names: Rect, now: Nanos, x: &dyn Fn(Nanos) -> f32) {
    if ch.set.hide_studies { return; }
    let (r, s, zone) = (g.r, g.s, ch.s.opts.sess.zone);
    for st in ch.studies.iter().filter(|q| q.def.id == NEWS && !q.set.hide) {
        let i = st.ins();
        let (all, why) = { let f = FEED.lock().unwrap(); (shown(&i, &f.v), if !f.why.is_empty() { f.why.clone() } else if f.v.is_empty() { "Reading the calendar...".into() } else { String::new() }) };
        let f = Font { face: "Segoe UI", px: (i.v(12).clamp(7.0, 40.0) as f32 * s) as i32, weight: 400 };
        let old = c.clip(r);
        if i.yes(8) && !ch.is_tpo() {
            let mut k = 0;
            while k < all.len() {
                let n = all[k..].iter().take_while(|n| n.ts == all[k].ts).count();
                let v = &all[k..k + n];
                k += n;
                let (n, xx) = (v.iter().min_by_key(|n| n.impact).unwrap(), x(v[0].ts));
                let look = i.sg(n.impact);
                if look.style == 5 || !(r.x as f32..r.r() as f32).contains(&xx) || n.ts < now && !i.yes(9) { continue; }
                c.styled(xx, r.y as f32, xx, r.b() as f32, (look.width as f32 * s).max(1.0), look.line as u32, look.color, if n.ts < now { 0.45 } else { 0.9 });
                if i.yes(10) {
                    let more = if v.len() > 1 { format!(" +{}", v.len() - 1) } else { String::new() };
                    let t = format!("{} {} {}{more}", clock(n.ts, zone, now), n.cur, n.title);
                    let w = c.text_w(&t, f);
                    let tx = if xx as i32 + 5 + w < r.r() { xx as i32 + 5 } else { xx as i32 - 5 - w };
                    c.text(tx, r.b() - f.px - (8.0 * s) as i32, &t, f, look.color);
                }
            }
        }
        if i.yes(3) {
            let next: Vec<&News> = all.iter().filter(|n| n.ts >= now - i.v(6).max(0.0) as i64 * 60 * SEC).take(i.v(5).clamp(1.0, 50.0) as usize).collect();
            let mut rows: Vec<([String; 5], u32)> = next.iter().map(|n| ([clock(n.ts, zone, now), n.cur.clone(), n.title.clone(), if i.yes(7) { match (n.forecast.as_str(), n.previous.as_str()) { ("", "") => String::new(), (a, b) => format!("F {}  P {}", if a.is_empty() { "-" } else { a }, if b.is_empty() { "-" } else { b }) } } else { String::new() }, left(n.ts - now)], i.sg(n.impact).color)).collect();
            if rows.is_empty() { rows.push(([String::new(), String::new(), if why.is_empty() { "No more news of this choice this week".into() } else { why.chars().take(90).collect() }, String::new(), String::new()], THEME.dim)); }
            let (line, pad) = (f.px + (6.0 * s) as i32, (7.0 * s) as i32);
            let w: Vec<i32> = (0..5).map(|k| rows.iter().map(|q| c.text_w(&q.0[k], f)).max().unwrap_or(0)).map(|w| if w > 0 { w + (12.0 * s) as i32 } else { 0 }).collect();
            let (wide, high) = (w.iter().sum::<i32>() + pad * 2, line * (rows.len() as i32 + 1) + pad);
            let gap = (8.0 * s) as i32;
            let (bx, by) = match i.pick(4) {
                0 if names.r() + gap + wide <= r.r() => (names.r().max(r.x) + gap, names.y.max(r.y + 2)),
                0 => (r.x + gap, names.b().max(r.y) + gap),
                1 => (r.r() - wide - gap, r.y + gap),
                2 => (r.x + gap, r.b() - high - gap),
                _ => (r.r() - wide - gap, r.b() - high - gap),
            };
            let q = rect(bx, by, wide, high);
            c.fill_a(q, THEME.raised, 1.0 - i.v(11).clamp(0.0, 95.0) as f32 / 100.0);
            c.round(q, 0, None, Some(THEME.line));
            let bold = Font { face: "Segoe UI Semibold", weight: 600, ..f };
            c.text_in(rect(bx + pad, by + pad / 2, wide - pad * 2, line), &if why.is_empty() || all.is_empty() { "Economic Calendar".to_string() } else { "Economic Calendar (not up to date)".into() }, bold, THEME.dim, Align::Left);
            for (k, (cells, col)) in rows.iter().enumerate() {
                let y = by + pad / 2 + line * (k as i32 + 1);
                c.fill_a(rect(bx, y + 2, (3.0 * s) as i32, line - 4), *col, 1.0);
                let mut x = bx + pad;
                for (n, t) in cells.iter().enumerate() { c.text_in(rect(x, y, w[n], line), t, f, match n { 1 => *col, 2 => THEME.text, 4 if next.get(k).is_some_and(|n| (0..15 * 60 * SEC).contains(&(n.ts - now))) => THEME.warn, _ => THEME.dim }, Align::Left); x += w[n]; }
            }
        }
        if i.yes(14) && ch.replay.is_none() && CARD.lock().unwrap().chart == ch.win as isize { card(c, r, s, &i, &all, now, zone); }
        c.set_clip(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_is_read_and_chosen() {
        let v = read(r#"[{"title":"CPI m\/m","country":"USD","date":"2026-12-23T08:30:00-05:00","impact":"High","forecast":"0.3%","previous":"0.2%"},
            {"title":"Loan Rate","country":"CNY","date":"2026-12-20T20:00:00-05:00","impact":"Low","forecast":"","previous":""},{"title":"no time","country":"USD","date":""},
            {"title":"Bank Holiday","country":"USD","date":"2026-12-25T00:00:00+01:00","impact":"Holiday"}]"#).unwrap();
        let at = |d, h| (days_from_civil(2026, 12, d) * 24 + h) * 3600 * SEC;
        assert_eq!(v.iter().map(|n| (n.ts, n.impact)).collect::<Vec<_>>(), [(at(21, 1), 3), (at(23, 13) + 1800 * SEC, 1), (at(24, 23), 4)]);
        let d = crate::prof::def(NEWS);
        let set = crate::model::StudySet { inputs: d.inputs.iter().map(|i| i.def).collect(), texts: [(1, "usd".to_string())].into(), ..Default::default() };
        assert_eq!(shown(&In { d: &d, s: &set }, &v).len(), 2);
        assert_eq!((left(90 * 60 * SEC), left(-60 * SEC)), ("in 1 h 30 min".into(), "1 min ago".into()));
        assert_eq!(clock(at(23, 13), af_chart::time::UTC, at(23, 1)), "13:00");
        assert_eq!(clock(at(23, 13), af_chart::time::UTC, at(22, 1)), "Wed 23/12 13:00");
        assert!(read("<html>").is_err());
        let n = |ts: Nanos, impact| News { ts, title: "x".into(), cur: "USD".into(), impact, forecast: String::new(), previous: String::new() };
        let (v, m) = (vec![n(at(1, 1), 1), n(at(1, 1), 3), n(at(1, 1), 4), n(at(1, 1) + 240 * SEC, 1)], at(1, 1));
        let k = |now, shut| due(&v, now, 5, 2, shut).iter().map(|n| (n.ts - m) / SEC).collect::<Vec<_>>();
        assert_eq!((k(m - 301 * SEC, 0), k(m - 300 * SEC, 0), k(m + 60 * SEC, 0)), (vec![], vec![0, 0], vec![0, 0]));
        assert_eq!((k(m + 60 * SEC, m), k(m + 130 * SEC, 0), k(m + 400 * SEC, 0)), (vec![240], vec![240], vec![]));
        assert_eq!((against(&("0.4%".into(), 0.4), "0.3%"), against(&("-101B".into(), -101.0), "-98B"), against(&("1".into(), 1.0), "")), ("0.1% above forecast".into(), "3B below forecast".into(), String::new()));
    }
}
