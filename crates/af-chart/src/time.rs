use af_core::store::{civil, days_from_civil};
use af_core::Nanos;

pub const SEC: i64 = 1_000_000_000;

static SUNDAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn weeks_from_sunday(on: bool) {
    SUNDAY.store(on, std::sync::atomic::Ordering::Relaxed);
}
pub fn week(day: i64) -> (i64, i64) {
    week_from(day, SUNDAY.load(std::sync::atomic::Ordering::Relaxed))
}
fn week_from(day: i64, sunday: bool) -> (i64, i64) {
    let back = if sunday { 4 } else { 3 };
    let n = (day + back).div_euclid(7);
    (n, n * 7 - back)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Dst { None, Us, Eu, Au, Nz }

const ZONES: [(&str, i32, Dst); 27] = [
    ("Honolulu (-10 HST)", -600, Dst::None),
    ("Anchorage (-9 AKST/-8 AKDT)", -540, Dst::Us),
    ("Los Angeles (-8 PST/-7 PDT)", -480, Dst::Us),
    ("Phoenix (-7 MST)", -420, Dst::None),
    ("Denver (-7 MST/-6 MDT)", -420, Dst::Us),
    ("Chicago (-6 CST/-5 CDT)", -360, Dst::Us),
    ("New York (-5 EST/-4 EDT)", -300, Dst::Us),
    ("Halifax (-4 AST/-3 ADT)", -240, Dst::Us),
    ("UTC (+0 UTC)", 0, Dst::None),
    ("London (+0 GMT/+1 BST)", 0, Dst::Eu),
    ("Brussels (+1 CET/+2 CEST)", 60, Dst::Eu),
    ("Cape Town (+2 SAST)", 120, Dst::None),
    ("Athens (+2 EET/+3 EEST)", 120, Dst::Eu),
    ("Baghdad (+3 AST)", 180, Dst::None),
    ("Moscow (+3 MSK)", 180, Dst::None),
    ("Dubai (+4 GST)", 240, Dst::None),
    ("Islamabad (+5 PKT)", 300, Dst::None),
    ("New Delhi (+5:30 IST)", 330, Dst::None),
    ("Dhaka (+6 BDT)", 360, Dst::None),
    ("Jakarta (+7 WIB)", 420, Dst::None),
    ("Hong Kong (+8 HKT)", 480, Dst::None),
    ("Jayapura (+9 WIT)", 540, Dst::None),
    ("Tokyo (+9 JST)", 540, Dst::None),
    ("Brisbane (+10 AEST)", 600, Dst::None),
    ("Sydney (+10 AEST/+11 AEDT)", 600, Dst::Au),
    ("UTC +12 (+12 UTC)", 720, Dst::None),
    ("Auckland (+12 NZST/+13 NZDT)", 720, Dst::Nz),
];
pub const UTC: usize = 8;

pub fn zone_names() -> impl Iterator<Item = &'static str> {
    ZONES.iter().map(|z| z.0)
}

fn sunday(y: i64, m: u32, n: i64) -> i64 {
    let first = days_from_civil(y, m, 1);
    let s = first + (3 - first).rem_euclid(7);
    if n > 0 { return s + (n - 1) * 7; }
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    let mut d = s;
    while d + 7 < next { d += 7; }
    d
}

pub fn offset(z: usize, ts: Nanos) -> i64 {
    let (_, min, rule) = ZONES[z.min(ZONES.len() - 1)];
    let (std, t) = (min as i64 * 60, ts.div_euclid(SEC));
    let y = civil((t + std).div_euclid(86_400)).0;
    let at = |day: i64, local_secs: i64, off: i64| day * 86_400 + local_secs - off;
    let on = match rule {
        Dst::None => false,
        Dst::Us => t >= at(sunday(y, 3, 2), 7200, std) && t < at(sunday(y, 11, 1), 7200, std + 3600),
        Dst::Eu => t >= at(sunday(y, 3, 0), 3600, 0) && t < at(sunday(y, 10, 0), 3600, 0),
        Dst::Au => !(t >= at(sunday(y, 4, 1), 10_800, std + 3600) && t < at(sunday(y, 10, 1), 7200, std)),
        Dst::Nz => !(t >= at(sunday(y, 4, 1), 10_800, std + 3600) && t < at(sunday(y, 9, 0), 7200, std)),
    };
    std + if on { 3600 } else { 0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Session {
    pub zone: usize,
    pub start: i64,
    pub end: i64,
    pub eve: Option<(i64, i64)>,
    pub weekend: u8,
}
impl Default for Session {
    fn default() -> Self {
        Session { zone: UTC, start: 0, end: 86_399, eve: None, weekend: 3 }
    }
}

fn inside(t: i64, a: i64, b: i64) -> bool {
    if a <= b { t >= a && t <= b } else { t >= a || t <= b }
}

impl Session {
    pub fn open(&self) -> i64 {
        self.eve.map_or(self.start, |e| e.0)
    }
    fn crosses(&self) -> bool {
        match self.eve { Some((a, _)) => a > self.end, None => self.start > self.end }
    }
    pub fn contains(&self, local: i64) -> bool {
        let t = local.rem_euclid(86_400);
        let wd = (local.div_euclid(86_400) + 4).rem_euclid(7);
        if wd == 6 && self.weekend & 1 == 0 || wd == 0 && self.weekend & 2 == 0 { return false; }
        inside(t, self.start, self.end) || self.eve.is_some_and(|(a, b)| inside(t, a, b))
    }
    pub fn day(&self, local: i64) -> i64 {
        let d = local.div_euclid(86_400);
        if self.crosses() && local.rem_euclid(86_400) >= self.open() { d + 1 } else { d }
    }
    pub fn day_open(&self, day: i64) -> i64 {
        (if self.crosses() { day - 1 } else { day }) * 86_400 + self.open()
    }
    pub fn at(&self, day: i64, time: i64) -> i64 {
        (day - i64::from(self.crosses() && time >= self.open())) * 86_400 + time
    }
    pub fn is_evening(&self, local: i64) -> bool {
        self.eve.is_some() && !inside(local.rem_euclid(86_400), self.start, self.end)
    }
}

#[derive(Clone, Copy)]
pub struct Clock {
    zone: usize,
    hour: i64,
    off: i64,
}
impl Clock {
    pub fn new(zone: usize) -> Clock {
        Clock { zone, hour: i64::MIN, off: 0 }
    }
    pub fn off(&mut self, ts: Nanos) -> i64 {
        let h = ts.div_euclid(3600 * SEC);
        if h != self.hour {
            self.hour = h;
            self.off = offset(self.zone, ts);
        }
        self.off
    }
    pub fn local(&mut self, ts: Nanos) -> i64 {
        ts.div_euclid(SEC) + self.off(ts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_begin_on_sunday_or_monday() {
        assert_eq!([3, 4, 9, 10, 11].map(|d| week_from(d, true)), [(1, 3), (1, 3), (1, 3), (2, 10), (2, 10)]);
        assert_eq!([3, 4, 9, 10, 11].map(|d| week_from(d, false)), [(0, -3), (1, 4), (1, 4), (1, 4), (2, 11)]);
        assert_eq!(week_from(-4, true), (0, -4));
    }
    fn utc(y: i64, m: u32, d: u32, h: i64) -> Nanos {
        (days_from_civil(y, m, d) * 86_400 + h * 3600) * SEC
    }
    #[test]
    fn dst_switches_on_the_right_hour() {
        let ny = 6;
        assert_eq!(zone_names().nth(ny).unwrap().split(' ').next(), Some("New"));
        assert_eq!(offset(ny, utc(2026, 3, 8, 6)), -5 * 3600);
        assert_eq!(offset(ny, utc(2026, 3, 8, 7)), -4 * 3600);
        assert_eq!(offset(ny, utc(2026, 11, 1, 5)), -4 * 3600);
        assert_eq!(offset(ny, utc(2026, 11, 1, 6)), -5 * 3600);
        assert_eq!((offset(9, utc(2026, 3, 29, 0)), offset(9, utc(2026, 3, 29, 1))), (0, 3600));
        assert_eq!((offset(24, utc(2026, 1, 1, 0)), offset(24, utc(2026, 7, 1, 0))), (11 * 3600, 10 * 3600));
        assert_eq!(offset(UTC, utc(2026, 7, 1, 0)), 0);
    }
    #[test]
    fn evening_session_belongs_to_the_next_date() {
        let s = Session { zone: 5, start: 8 * 3600 + 1800, end: 15 * 3600 + 900, eve: Some((17 * 3600, 16 * 3600)), weekend: 3 };
        let at = |d: i64, h: i64| d * 86_400 + h * 3600;
        assert_eq!((s.day(at(100, 18)), s.day(at(101, 9))), (101, 101));
        assert_eq!(s.day_open(101), at(100, 17));
        assert_eq!((s.at(101, 18 * 3600), s.at(101, 9 * 3600)), (at(100, 18), at(101, 9)));
        assert!(s.contains(at(101, 9)) && s.contains(at(100, 18)) && !s.contains(at(101, 16) + 1800));
        assert!(s.is_evening(at(100, 18)) && !s.is_evening(at(101, 9)));
    }
}
