
use std::collections::{BTreeMap, HashSet};

use crate::heat::explorer::Exec;
use crate::heat::host::{point, Mbo, Module, Out};
use crate::heat::iceberg::{Event, Kind, Stop, StopsIcebergs};

const MINUTE: i64 = 60_000_000_000;


pub fn auto_threshold(values: &[i32], multiplier: f64) -> Option<i32> {
    if values.is_empty() {
        return None;
    }
    let (mut sum, mut max) = (0i32, 0i32);
    for &v in values {
        sum = sum.wrapping_add(v);
        max = max.max(v);
    }
    let mean = f64::from(sum) / values.len() as f64;
    let mut squares = 0.0;
    for &v in values {
        squares += (f64::from(v) - mean) * (f64::from(v) - mean);
    }
    let sd = (squares / values.len() as f64).sqrt();
    Some(((mean + sd * multiplier) as i32).min(max))
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub show_icebergs: bool,
    pub show_execution: bool,
    pub show_cancellation: bool,
    pub icebergs_auto: bool,
    pub icebergs_threshold: i32,
    pub icebergs_interval_min: i64,
    pub icebergs_multiplier: f64,
    pub icebergs_alert: bool,
    pub icebergs_alert_auto: bool,
    pub icebergs_alert_threshold: i32,
    pub icebergs_alert_interval_min: i64,
    pub icebergs_alert_multiplier: f64,
    pub icebergs_template: String,
    pub show_stops: bool,
    pub stops_auto: bool,
    pub stops_threshold: i32,
    pub stops_interval_min: i64,
    pub stops_multiplier: f64,
    pub stops_alert: bool,
    pub stops_alert_auto: bool,
    pub stops_alert_threshold: i32,
    pub stops_alert_interval_min: i64,
    pub stops_alert_multiplier: f64,
    pub stops_template: String,
    pub empty_stops_like_0_29: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_icebergs: true,
            show_execution: true,
            show_cancellation: true,
            icebergs_auto: false,
            icebergs_threshold: 0,
            icebergs_interval_min: 60,
            icebergs_multiplier: 1.0,
            icebergs_alert: false,
            icebergs_alert_auto: false,
            icebergs_alert_threshold: 10,
            icebergs_alert_interval_min: 60,
            icebergs_alert_multiplier: 1.0,
            icebergs_template: "Iceberg $INSTR $SIDE at $PRICE crossed $THRESHOLD".into(),
            show_stops: true,
            stops_auto: false,
            stops_threshold: 0,
            stops_interval_min: 60,
            stops_multiplier: 1.0,
            stops_alert: false,
            stops_alert_auto: false,
            stops_alert_threshold: 10,
            stops_alert_interval_min: 60,
            stops_alert_multiplier: 1.0,
            stops_template: "Stop $INSTR $SIDE at $PRICE volume $VOLUME".into(),
            empty_stops_like_0_29: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IcebergRecord {
    pub first_ns: i64,
    pub total: i32,
    pub last: Kind,
}

#[derive(Debug, Default)]
pub struct Recalc {
    stops_at: i64,
    icebergs_at: i64,
}

impl Recalc {
    pub fn stops(&mut self, s: &mut Settings, stops: &[(i64, i32)], now: i64, force: bool) {
        if !(s.show_stops || s.stops_alert) || !(force || now.wrapping_sub(self.stops_at) > MINUTE) {
            return;
        }
        if stops.is_empty() {
            if s.stops_auto || s.empty_stops_like_0_29 {
                s.stops_threshold = 0;
            }
            if s.stops_alert_auto && !s.empty_stops_like_0_29 {
                s.stops_alert_threshold = 0;
            }
            return;
        }
        self.stops_at = now;
        let shown = s.show_stops && s.stops_auto;
        let alert = s.stops_alert && s.stops_alert_auto;
        let since = |minutes: i64| now.wrapping_sub(minutes.wrapping_mul(MINUTE));
        let compute = |from: i64, multiplier: f64| {
            let v: Vec<i32> = stops.iter().filter(|r| r.0 >= from).map(|r| r.1).collect();
            auto_threshold(&v, multiplier).unwrap_or(0)
        };
        if shown {
            s.stops_threshold = compute(since(s.stops_interval_min), s.stops_multiplier);
        }
        if alert {
            s.stops_alert_threshold = compute(since(s.stops_alert_interval_min), s.stops_alert_multiplier);
        }
    }

    pub fn icebergs(&mut self, s: &mut Settings, icebergs: &[IcebergRecord], now: i64, force: bool) {
        if !(s.show_icebergs || s.icebergs_alert) || !(force || now.wrapping_sub(self.icebergs_at) > MINUTE) {
            return;
        }
        if icebergs.is_empty() {
            s.icebergs_threshold = 0;
            return;
        }
        self.icebergs_at = now;
        let shown = s.show_icebergs && s.icebergs_auto;
        let alert = s.icebergs_alert && s.icebergs_alert_auto;
        let (execution, cancellation) = (s.show_execution, s.show_cancellation);
        let compute = |minutes: i64, multiplier: f64| {
            let from = now.wrapping_sub(minutes.wrapping_mul(MINUTE));
            let v: Vec<i32> = icebergs
                .iter()
                .filter(|r| {
                    r.first_ns >= from
                        && (execution && r.last == Kind::Executed || cancellation && r.last == Kind::Canceled)
                })
                .map(|r| r.total)
                .collect();
            auto_threshold(&v, multiplier).unwrap_or(0)
        };
        if shown {
            s.icebergs_threshold = compute(s.icebergs_interval_min, s.icebergs_multiplier);
        }
        if alert {
            s.icebergs_alert_threshold = compute(s.icebergs_alert_interval_min, s.icebergs_alert_multiplier);
        }
    }
}


fn plain_price(value: f64, scale: usize) -> String {
    let text = format!("{}", value.abs());
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes().chain(std::iter::repeat(b'0')).take(scale)).collect();
    if frac.as_bytes().get(scale).is_some_and(|&d| d >= b'5') {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let point = digits.len() - scale;
    let mut out = String::from_utf8_lossy(&digits[..point]).into_owned();
    let frac = String::from_utf8_lossy(&digits[point..]).trim_end_matches('0').to_string();
    if !frac.is_empty() {
        out = out + "." + &frac;
    }
    if value < 0.0 && out != "0" {
        out.insert(0, '-');
    }
    out
}

pub fn price_scale(pips: f64) -> usize {
    if pips < 1.0 { format!("{pips}").split_once('.').map_or(0, |(_, f)| f.len()) } else { 0 }
}

pub fn alert_text(template: &str, instrument: Option<&str>, price: f64, volume: i32, threshold: i32, pips: f64, buy: bool) -> String {
    let mut s = template
        .replace("$PRICE", &plain_price(price, price_scale(pips)))
        .replace("$VOLUME", &volume.to_string())
        .replace("$THRESHOLD", &threshold.to_string())
        .replace("$SIDE", if buy { "buy" } else { "sell" });
    if let Some(name) = instrument {
        let short = match name.find('@') {
            Some(at) if at > 0 => &name[..at],
            _ => name,
        };
        s = s.replace("$INSTR", short).replace("$INSTRUMENT", name);
    }
    s
}


pub fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

pub fn telegram_url(token: &str, chat_id: &str, text: &str) -> String {
    format!(
        "https://api.telegram.org/bot{}/sendMessage?text={}&chat_id={}",
        url_encode(token),
        url_encode(text),
        url_encode(chat_id)
    )
}

pub fn telegram_send(token: &str, chat_id: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let url = telegram_url(token, chat_id, text);
    let mut child = Command::new("curl")
        .args(["-sS", "--max-time", "10", "-o"])
        .arg(if cfg!(windows) { "NUL" } else { "/dev/null" })
        .args(["-K", "-"])
        .stdin(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        writeln!(stdin, "url = \"{url}\"")?;
    }
    std::thread::spawn(move || child.wait());
    Ok(())
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tag {
    Detection,
    Trade,
    Movement,
    Execution,
    Cancellation,
    Active,
    Stop,
}

impl Tag {
    fn counted(self) -> bool {
        matches!(self, Tag::Execution | Tag::Cancellation | Tag::Active | Tag::Stop)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IconSettings {
    pub show_letters: bool,
    pub show_totals: bool,
    pub show_stops_totals: bool,
    pub show_event_volumes: bool,
    pub aggregate_ec: bool,
    pub show_icebergs_number: bool,
    pub show_stops_number: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Cluster {
    pub time: i64,
    pub price: i32,
    pub size: i32,
    pub buy: bool,
    pub hidden: bool,
    pub width: i64,
    pub tags: Vec<Tag>,
    totals: BTreeMap<Tag, i32>,
    pub class: Option<Tag>,
    pub orders: HashSet<usize>,
    pub stops: Vec<usize>,
}

#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub tag: Tag,
    pub time: i64,
    pub price: i32,
    pub volume: i32,
    pub total: i32,
    pub order: usize,
}

fn step(from: i64, to: i64, weight: i32, divisor: i32) -> i64 {
    to.wrapping_sub(from).checked_mul(i64::from(weight)).map_or(0, |v| v / i64::from(divisor))
}

fn mix(a: i32, aw: i32, b: i32, bw: i32, divisor: i32) -> i32 {
    a.wrapping_mul(aw).wrapping_add(b.wrapping_mul(bw)) / divisor
}

impl Cluster {
    pub fn new(spot: &Spot, buy: bool, hidden: bool) -> Self {
        let mut c = Cluster { time: spot.time, price: spot.price, size: spot.volume, buy, hidden, ..Cluster::default() };
        c.tags.push(spot.tag);
        if spot.tag.counted() {
            c.totals.insert(spot.tag, spot.total);
        }
        c.class = Some(if matches!(spot.tag, Tag::Active | Tag::Stop) { spot.tag } else { Tag::Execution });
        c.orders.insert(spot.order);
        c
    }

    fn tag(&mut self, tag: Tag) {
        if !self.tags.contains(&tag) {
            self.tags.push(tag);
        }
    }

    fn total(&self, tag: Tag) -> i32 {
        self.totals.get(&tag).copied().unwrap_or(0)
    }

    pub fn volume(&self) -> i32 {
        self.totals.values().fold(0, |a, &b| a.wrapping_add(b))
    }

    pub fn add_spot(&mut self, s: &Spot, hidden: bool) {
        if hidden && !self.hidden {
            return;
        }
        if self.hidden && !hidden {
            self.hidden = false;
            (self.size, self.time, self.price) = (s.volume, s.time, s.price);
            self.tags.clear();
            self.totals.clear();
            self.orders.clear();
        } else if s.volume != 0 {
            let sum = self.size.wrapping_add(s.volume);
            if !matches!(s.tag, Tag::Active | Tag::Stop) {
                if sum != 0 {
                    self.price = mix(self.price, self.size, s.price, s.volume, sum);
                    self.time = self.time.wrapping_add(step(self.time, s.time, s.volume, sum));
                }
            } else {
                let had = self.total(s.tag);
                let all = had.wrapping_add(s.total);
                if all != 0 {
                    self.price = mix(self.price, had, s.price, s.total, all);
                    if s.tag == Tag::Stop {
                        self.time = self.time.wrapping_add(step(self.time, s.time, s.total, all));
                    }
                }
            }
            self.size = sum;
        }
        if s.tag.counted() {
            let v = self.total(s.tag).wrapping_add(s.total);
            self.totals.insert(s.tag, v);
        }
        self.orders.insert(s.order);
        self.tag(s.tag);
    }

    pub fn merge(&mut self, other: Cluster) {
        if other.hidden && !self.hidden {
            return;
        }
        if self.hidden && !other.hidden {
            self.hidden = false;
            (self.time, self.price, self.size) = (other.time, other.price, other.size);
            (self.tags, self.totals, self.orders) = (other.tags, other.totals, other.orders);
            return;
        }
        match self.class {
            Some(class @ (Tag::Active | Tag::Stop)) => {
                let (mine, theirs) = (self.total(class), other.total(class));
                let all = mine.wrapping_add(theirs);
                if all != 0 {
                    self.price = mix(self.price, mine, other.price, theirs, all);
                    if class == Tag::Stop {
                        self.time = self.time.wrapping_add(step(self.time, other.time, theirs, all));
                    }
                }
            }
            _ => {
                for &t in &other.tags {
                    self.tag(t);
                }
                let sum = self.size.wrapping_add(other.size);
                if sum > 0 {
                    self.price = mix(self.price, self.size, other.price, other.size, sum);
                    self.time = self.time.wrapping_add(step(self.time, other.time, other.size, sum));
                }
            }
        }
        self.size = self.size.wrapping_add(other.size);
        for &t in &self.tags {
            let v = self.totals.get(&t).copied().unwrap_or(0).wrapping_add(other.total(t));
            self.totals.insert(t, v);
        }
        self.orders.extend(other.orders);
        self.stops.extend(other.stops);
    }

    pub fn label(&self, s: &IconSettings) -> String {
        use Tag::*;
        let has = |t| self.tags.contains(&t);
        let pair = |letter: &str, total: i32| {
            let mut out = String::new();
            if s.show_letters {
                out += letter;
            }
            if s.show_totals {
                if s.show_letters {
                    out.push(':');
                }
                out += &total.to_string();
            }
            out
        };
        let mut out = String::new();
        if let [t] = self.tags[..] {
            if s.show_letters {
                out += match t {
                    Trade => "T",
                    Detection => "D",
                    Execution => "E",
                    Cancellation => "C",
                    Active | Stop => "",
                    Movement => return String::new(),
                };
            }
            if s.show_totals && !matches!(t, Trade | Detection | Stop) {
                if s.show_letters && t != Active {
                    out.push(':');
                }
                out += &self.total(t).to_string();
            } else if s.show_stops_totals && t == Stop {
                out += &self.total(t).to_string();
            }
        } else if has(Execution) && !has(Cancellation) {
            out += &pair("E", self.total(Execution));
        } else if s.aggregate_ec && has(Execution) {
            out += &pair("E", self.total(Execution).wrapping_add(self.total(Cancellation)));
        } else if has(Execution) {
            out += &pair("E", self.total(Execution));
            if s.show_letters || s.show_totals {
                out.push('/');
            }
            out += &pair("C", self.total(Cancellation));
        } else if has(Cancellation) {
            out += &pair("C", self.total(Cancellation));
        } else if has(Trade) && s.show_letters {
            out.push('T');
        } else if has(Detection) && s.show_letters {
            out.push('D');
        } else if has(Stop) {
            out += &self.total(Stop).to_string();
        }
        if s.show_event_volumes && !has(Execution) && !has(Cancellation) && !has(Stop) && self.size != 0 {
            out += &format!("({})", self.size);
        }
        let number = if self.class == Some(Stop) { s.show_stops_number } else { s.show_icebergs_number };
        if number && self.orders.len() > 1 {
            out += &format!("/{}", self.orders.len());
        }
        out
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub height: i32,
    pub price: i32,
    pub time: i64,
}

impl Area {
    fn price_near(&self, a: i32, b: i32) -> bool {
        a.wrapping_sub(b).wrapping_abs() < self.height.wrapping_mul(self.price) / 10
    }

    fn near(&self, new: &Cluster, old: &Cluster) -> bool {
        let limit = old.width.wrapping_add(new.width) / 2;
        new.time.wrapping_sub(old.time) < limit.wrapping_mul(self.time) / 10 && self.price_near(new.price, old.price)
    }
}

fn absorb(list: &mut Vec<Cluster>, mut i: usize, near: impl Fn(&Cluster, &Cluster) -> bool, width: &dyn Fn(&Cluster) -> i64) -> usize {
    while let Some(j) = (0..list.len()).find(|&j| j != i && near(&list[i], &list[j])) {
        let moved = list.remove(i);
        let j = if j > i { j - 1 } else { j };
        list[j].merge(moved);
        list[j].width = width(&list[j]);
        i = j;
    }
    i
}

pub fn event_icons(spots: &[(Spot, bool)], buy: bool, area: Area, not_aggregated: bool, width: &dyn Fn(&Cluster) -> i64) -> Vec<Cluster> {
    let mut list: Vec<Cluster> = Vec::new();
    for (spot, hidden) in spots {
        let mut c = Cluster::new(spot, buy, *hidden);
        c.width = width(&c);
        list.push(c);
        if !not_aggregated {
            let last = list.len() - 1;
            absorb(&mut list, last, |a, b| area.near(a, b), width);
        }
    }
    list
}

#[derive(Debug, Clone)]
pub struct Run {
    pub buy: bool,
    pub fills: Vec<Spot>,
}

impl Run {
    fn total(&self) -> i32 {
        self.fills.iter().fold(0, |a, f| a.wrapping_add(f.volume))
    }
    fn levels(&self) -> bool {
        self.fills.len() > 1 && self.fills[0].price != self.fills[self.fills.len() - 1].price
    }
}

pub fn stop_icons(
    runs: &[Run],
    window: (i64, i64),
    threshold: i32,
    only_broke_level: bool,
    area: Area,
    not_aggregated: bool,
    width: &dyn Fn(&Cluster) -> i64,
) -> Vec<Cluster> {
    let mut list: Vec<Cluster> = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let Some(last) = run.fills.last() else { continue };
        if last.time < window.0 || last.time > window.0.wrapping_add(window.1) {
            continue;
        }
        let hidden = run.total() < threshold || only_broke_level && !run.levels();
        let spot = Spot { tag: Tag::Stop, total: run.total(), ..*last };
        let mut c = Cluster::new(&spot, run.buy, hidden);
        c.stops.push(i);
        c.width = width(&c);
        list.push(c);
        if !not_aggregated {
            let at = list.len() - 1;
            absorb(&mut list, at, |a, b| a.buy == b.buy && area.near(a, b), width);
        }
    }
    list
}

#[derive(Debug, Clone, Copy)]
pub struct Resting {
    pub order: usize,
    pub buy: bool,
    pub price: i32,
    pub total: i32,
    pub last_size: i32,
}

impl Resting {
    fn spot(&self) -> Spot {
        Spot { tag: Tag::Active, time: 0, price: self.price, volume: self.last_size, total: self.total, order: self.order }
    }
}

pub fn active_icons(
    orders: &[Resting],
    apply_threshold: bool,
    threshold: i32,
    height: i32,
    not_aggregated: bool,
    width: &dyn Fn(&Cluster) -> i64,
) -> Vec<Cluster> {
    let mut list: Vec<Cluster> = Vec::new();
    for o in orders {
        let mut c = Cluster::new(&o.spot(), o.buy, apply_threshold && o.total < threshold);
        c.width = width(&c);
        list.push(c);
        if !not_aggregated {
            let at = list.len() - 1;
            absorb(&mut list, at, |a, b| a.buy == b.buy && a.price.wrapping_sub(b.price).wrapping_abs() < height, width);
        }
    }
    list
}

pub fn apply_aggregate_threshold(mut icons: Vec<Cluster>, threshold: i32, show_hidden: bool) -> Vec<Cluster> {
    icons.retain_mut(|c| {
        if !c.hidden && threshold > 0 {
            let v = c.volume();
            c.hidden = 0 < v && v < threshold || v == 0 && c.size < threshold;
        }
        !c.hidden || show_hidden
    });
    icons
}

pub fn active_icons_old(orders: &[Resting], height: i32, width: &dyn Fn(&Cluster) -> i64) -> Vec<Cluster> {
    let mut list: Vec<Cluster> = Vec::new();
    for o in orders {
        let spot = o.spot();
        match list.iter_mut().find(|c| c.buy == o.buy && o.price.wrapping_sub(c.price).wrapping_abs() < height) {
            Some(c) => {
                c.add_spot(&spot, false);
                c.width = width(c);
            }
            None => {
                let mut c = Cluster::new(&spot, o.buy, false);
                c.width = width(&c);
                list.push(c);
            }
        }
    }
    list
}

pub fn icons_old(spots: &[(Spot, bool)], stops: bool, area: Area, width: &dyn Fn(&Cluster) -> i64) -> Vec<Cluster> {
    let mut list: Vec<Cluster> = Vec::new();
    for &(spot, buy) in spots {
        let found = list.iter().position(|c| {
            let limit = if stops { c.width } else { c.width / 2 };
            (!stops || c.buy == buy)
                && spot.time.wrapping_sub(c.time) < limit.wrapping_mul(area.time) / 10
                && area.price_near(spot.price, c.price)
        });
        let at = match found {
            Some(i) => {
                list[i].add_spot(&spot, false);
                list[i].width = width(&list[i]);
                i
            }
            None => {
                let mut c = Cluster::new(&spot, buy, false);
                c.width = width(&c);
                list.push(c);
                list.len() - 1
            }
        };
        absorb(&mut list, at, |a, b| (!stops || a.buy == buy && b.buy == buy) && area.near(a, b), width);
    }
    list
}


pub struct SitAlerts {
    detector: StopsIcebergs,
    pub settings: Settings,
    recalc: Recalc,
    pips: f64,
    instrument: Option<String>,
    telegram: Option<(String, String)>,
    now: i64,
    icebergs: BTreeMap<String, (IcebergRecord, bool)>,
    stops: Vec<(i64, i32)>,
    run_start: Option<i64>,
    pub alerts: Vec<String>,
}

impl SitAlerts {
    pub fn new(pips: f64, settings: Settings) -> Self {
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        SitAlerts {
            detector: StopsIcebergs::new(true),
            settings,
            recalc: Recalc::default(),
            pips,
            instrument: env("ALERT_INSTRUMENT"),
            telegram: env("TELEGRAM_BOT_TOKEN").zip(env("TELEGRAM_CHAT_ID")),
            now: 0,
            icebergs: BTreeMap::new(),
            stops: Vec::new(),
            run_start: None,
            alerts: Vec::new(),
        }
    }

    fn raise(&mut self, text: String) {
        eprintln!("ALERT: {text}");
        if let Some((token, chat)) = &self.telegram {
            if let Err(e) = telegram_send(token, chat, &text) {
                eprintln!("Telegram: {e}");
            }
        }
        self.alerts.push(text);
    }

    fn recalculate(&mut self) {
        if self.settings.stops_auto || self.settings.stops_alert_auto {
            self.recalc.stops(&mut self.settings, &self.stops, self.now, false);
        }
        if self.settings.icebergs_auto || self.settings.icebergs_alert_auto {
            let records: Vec<IcebergRecord> = self.icebergs.values().map(|v| v.0).collect();
            self.recalc.icebergs(&mut self.settings, &records, self.now, false);
        }
    }

    fn consume(&mut self, events: &[Event], stops: &[Stop], out: &mut Out) {
        let ids = std::mem::take(&mut self.detector.touched);
        for (e, id) in events.iter().zip(ids) {
            let entry = self.icebergs.entry(id).or_insert((
                IcebergRecord { first_ns: self.now, total: 0, last: e.kind },
                false,
            ));
            entry.0.total = e.total;
            entry.0.last = e.kind;
            let s = &self.settings;
            if !entry.1 && s.icebergs_alert && matches!(e.kind, Kind::Detected | Kind::Trade) && e.total >= s.icebergs_alert_threshold {
                entry.1 = true;
                let text = alert_text(
                    &s.icebergs_template,
                    self.instrument.as_deref(),
                    f64::from(e.price) * self.pips,
                    e.total,
                    s.icebergs_alert_threshold,
                    self.pips,
                    e.buy,
                );
                point(out, "alert.iceberg.volume", f64::from(e.total));
                self.raise(text);
            }
        }
        for stop in stops {
            match *stop {
                Stop::Fill { .. } => {
                    self.run_start.get_or_insert(self.now);
                }
                Stop::Cancel => self.run_start = None,
                Stop::End { price, total, buy } => {
                    let Some(start) = self.run_start.take() else { continue };
                    self.stops.push((start, total));
                    let s = &self.settings;
                    if s.stops_alert && total >= s.stops_alert_threshold {
                        let text = alert_text(
                            &s.stops_template,
                            self.instrument.as_deref(),
                            price * self.pips,
                            total,
                            s.stops_alert_threshold,
                            self.pips,
                            buy,
                        );
                        point(out, "alert.stop.volume", f64::from(total));
                        self.raise(text);
                    }
                }
            }
        }
    }
}

impl Module for SitAlerts {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn needs_mbo(&self) -> bool {
        true
    }
    fn on_time(&mut self, ns: i64) {
        self.now = ns;
        self.recalculate();
    }
    fn on_depth_event(&mut self, out: &mut Out) {
        let mut stops = Vec::new();
        self.detector.book_event(&mut stops);
        self.detector.touched.clear();
        self.consume(&[], &stops, out);
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        let (mut events, mut stops) = (Vec::new(), Vec::new());
        match *event {
            Mbo::Send { id, is_bid, price, size } => self.detector.send(id, is_bid, price, size, &mut stops),
            Mbo::Replace { id, price, size } => self.detector.replace(id, price, size, &mut events, &mut stops),
            Mbo::Cancel { id } => self.detector.cancel(id, &mut events, &mut stops),
        }
        self.consume(&events, &stops, out);
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let (mut events, mut stops) = (Vec::new(), Vec::new());
        self.detector.trade(e.price, e.size, e.bid_aggressor, e.aggressor_id, e.passive_id, &mut events, &mut stops);
        self.consume(&events, &stops, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_module_alerts_once_per_iceberg() {
        let s = Settings { icebergs_alert: true, icebergs_alert_threshold: 5, ..Settings::default() };
        let mut m = SitAlerts::new(0.25, s);
        (m.telegram, m.instrument) = (None, Some("ESZ6@CME".into()));
        let mut out = Out::new();
        m.on_time(1);
        m.on_depth_event(&mut out);
        m.on_mbo(&Mbo::Send { id: "r", is_bid: true, price: 100, size: 3 }, &mut out);
        m.on_depth_event(&mut out);
        for i in 0..4 {
            let exec = Exec {
                price: 100,
                size: 3,
                bid_aggressor: false,
                aggressor_id: "a",
                passive_id: "r",
                execution_start: i == 0,
                execution_end: i == 3,
            };
            m.on_exec(&exec, &mut out);
        }
        assert_eq!(m.alerts, ["Iceberg ESZ6 buy at 25 crossed 5"]);
    }
}
