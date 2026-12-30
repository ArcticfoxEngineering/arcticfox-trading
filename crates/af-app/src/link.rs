use crate::data::now;
use crate::desk::text;
use crate::term::{facts, last, Line, Req, View};
use crate::App;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

pub const PORT: u16 = 8790;
const SEC: i64 = 1_000_000_000;
const FIELDS: [(&str, &str); 11] = [("LAST", "Last price, or the last close"), ("CHANGE", "Change since the close of the day before"), ("PERCENT", "The same in percent"), ("BID", "Best bid"), ("ASK", "Best ask"), ("OPEN", "Open of the day"), ("HIGH", "High of the day"), ("LOW", "Low of the day"), ("VOLUME", "Volume of the day"), ("BEFORE", "Close of the day before"), ("NAME", "Description")];

struct Job { path: String, back: mpsc::Sender<Option<String>>, began: i64 }
static JOBS: Mutex<Vec<Job>> = Mutex::new(vec![]);
static SEEN: Mutex<Option<HashMap<String, (i64, HashMap<&'static str, String>)>>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicUsize = AtomicUsize::new(0);
static WHY: Mutex<String> = Mutex::new(String::new());

fn asked(head: &str) -> Option<String> {
    let mut l = head.lines();
    let mut w = l.next()?.split(' ');
    if w.next()? != "GET" { return None; }
    let path = w.next()?.split('?').next()?;
    let l: Vec<(&str, &str)> = l.filter_map(|x| x.split_once(':')).collect();
    let head = |n: &str| l.iter().find(|h| h.0.eq_ignore_ascii_case(n)).map(|h| h.1.trim().to_lowercase());
    let host = head("host")?;
    if head("sec-fetch-site").is_some_and(|s| s != "none" && s != "same-origin") || head("origin").is_some() { return None; }
    if host != format!("127.0.0.1:{PORT}") && host != format!("localhost:{PORT}") { return None; }
    let b = path.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'%' { out.push(u8::from_str_radix(std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?, 16).ok()?); i += 3; } else { out.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1; }
    }
    String::from_utf8(out).ok().map(|s| s.to_uppercase())
}
fn answer(mut s: TcpStream) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
    let (mut b, mut n) = ([0u8; 4096], 0);
    while n < b.len() && !b[..n].windows(4).any(|w| w == b"\r\n\r\n") { match s.read(&mut b[n..]) { Ok(k) if k > 0 => n += k, _ => break } }
    let r = asked(&String::from_utf8_lossy(&b[..n])).filter(|_| ON.load(Ordering::Acquire)).and_then(|path| {
        let q: Vec<&str> = path.trim_matches('/').split('/').collect();
        if let [sym, field] = q[..] { if let Some(v) = SEEN.lock().unwrap().as_mut().and_then(|m| m.get_mut(sym)).and_then(|e| { e.0 = now(); e.1.get(field).cloned() }) { return Some(v); } }
        let (t, r) = mpsc::channel();
        JOBS.lock().unwrap().push(Job { path, back: t, began: now() });
        r.recv_timeout(Duration::from_secs(40)).ok().flatten()
    });
    let (code, body) = match r { Some(b) => ("200 OK", b), None => ("404 Not Found", text("not known")) };
    let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
    let _ = s.write_all(body.as_bytes());
}
fn start() {
    if ON.swap(true, Ordering::AcqRel) { return; }
    let l = match TcpListener::bind(("127.0.0.1", PORT)) { Ok(l) => l, Err(e) => { *WHY.lock().unwrap() = e.to_string(); ON.store(false, Ordering::Release); return; } };
    WHY.lock().unwrap().clear();
    std::thread::spawn(move || {
        let _ = l.set_nonblocking(true);
        while ON.load(Ordering::Acquire) {
            let Ok((s, _)) = l.accept() else { std::thread::sleep(Duration::from_millis(15)); continue };
            let _ = s.set_nonblocking(false);
            if OPEN.load(Ordering::Acquire) >= 64 { continue; }
            OPEN.fetch_add(1, Ordering::AcqRel);
            std::thread::spawn(move || { answer(s); OPEN.fetch_sub(1, Ordering::AcqRel); });
        }
    });
}
pub fn may(line: &str) -> bool {
    let mut w = line.split(' ').take(2).filter_map(crate::term::command);
    w.next().is_some_and(|c| !crate::term::GROUPS.iter().any(|g| matches!(g.0, "Terminal" | "Charts and Trading") && g.1.iter().any(|x| x.names == c.names)) && !matches!(c.names.split(' ').next(), Some("WATCH" | "EXCEL" | "ASK")))
}
fn quoted(c: &str) -> String { if c.contains([',', '"', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.into() } }
pub fn csv(v: &View) -> String {
    let mut s = String::new();
    if v.cols.iter().any(|c| !c.name.is_empty()) { s += &v.cols.iter().map(|c| quoted(&c.name)).collect::<Vec<_>>().join(","); s += "\r\n"; }
    for l in &v.rows { s += &l.cells.iter().map(|c| quoted(c)).collect::<Vec<_>>().join(","); s += "\r\n"; }
    s
}
fn values(a: &App, s: &str) -> HashMap<&'static str, String> {
    let n = |x: f64| af_ui::ui::num_text((x * 1e8).round() / 1e8);
    let mut m = HashMap::new();
    let l = last(a, s);
    if let Some(x) = l.map(|l| l.0).or_else(|| crate::desk::price(a, s)) { m.insert("LAST", n(x)); }
    if let Some((_, Some((d, p)))) = l { m.insert("CHANGE", n(d)); m.insert("PERCENT", format!("{p:.4}")); }
    if let Some(h) = a.data.hubs.get(s) {
        for (k, x) in [("BID", h.bid()), ("ASK", h.ask())] { if let Some(x) = x { m.insert(k, n(h.px(x.0))); } }
        if h.day.4 > 0 { for (k, x) in [("OPEN", h.day.1), ("HIGH", h.day.2), ("LOW", h.day.3)] { m.insert(k, n(h.px(x))); } m.insert("VOLUME", n(h.day.4 as f64 * h.unit)); }
        if let Some(x) = h.prev { m.insert("BEFORE", n(h.px(x))); }
    }
    m.insert("NAME", facts(a, s).2);
    m
}
impl App {
    pub fn link_tick(&mut self) -> Vec<String> {
        if !self.set.link { ON.store(false, Ordering::Release); return vec![]; }
        if !ON.load(Ordering::Acquire) && WHY.lock().unwrap().is_empty() { start(); }
        let t = now();
        let mut want = vec![];
        {
            let mut seen = SEEN.lock().unwrap();
            let seen = seen.get_or_insert_default();
            seen.retain(|_, e| t - e.0 < 600 * SEC);
            for (s, e) in seen.iter_mut() { let full = self.symbol_named(s); e.1 = values(self, &full); want.push(full); }
        }
        let jobs = std::mem::take(&mut *JOBS.lock().unwrap());
        let mut wait = vec![];
        for j in jobs {
            let (late, first) = (t - j.began > 30 * SEC, !j.path.ends_with('\u{1}'));
            let path = j.path.trim_end_matches('\u{1}').to_string();
            let q: Vec<&str> = path.trim_matches('/').splitn(2, '/').collect();
            let r = match q[..] {
                ["PAGE", line] if may(line) => {
                    let mut p = crate::term::Pane::default();
                    let quiet = line.contains("PORTFOLIO");
                    p.fill(self, line, first && !quiet);
                    if (p.view.every == 1 || first && !quiet) && !late { wait.push(Job { path: format!("{path}\u{1}"), ..j }); continue; }
                    Some(csv(&p.view))
                }
                [sym, field] if sym != "PAGE" && FIELDS.iter().any(|f| f.0 == field) && self.is_symbol(sym) => {
                    let full = self.symbol_named(sym);
                    let v = values(self, &full);
                    want.push(full);
                    if let Some(m) = SEEN.lock().unwrap().as_mut() { if m.len() < 500 { m.insert(sym.into(), (t, v.clone())); } }
                    match v.get(field) { Some(x) => Some(x.clone()), None if t - j.began < 3 * SEC => { wait.push(j); continue; } None => Some(text("-")) }
                }
                _ => None,
            };
            let _ = j.back.send(r);
        }
        JOBS.lock().unwrap().extend(wait);
        want
    }
}

pub fn excel(a: &mut App, r: &Req) -> View {
    let word = r.args.first().map_or("", String::as_str);
    let mut told = String::new();
    if r.first {
        match word {
            "ON" | "OFF" => { a.set.link = word == "ON"; WHY.lock().unwrap().clear(); a.save_settings(); a.link_tick(); }
            "BOOK" => told = match sample(a) { Ok(p) => format!("Saved {p}"), Err(e) => e },
            _ => {}
        }
    }
    let why = WHY.lock().unwrap().clone();
    let mut v = View::say("Prices in Excel", if told.is_empty() { text("EXCEL ON and EXCEL OFF turn it on and off, EXCEL BOOK writes a workbook with the prices of the portfolio. Only programs of this computer are answered, and nothing can be ordered or changed this way. Prices of an exchange are for your own use: do not hand them on.") } else { told }).cols(&[("", 150), ("", 560)]);
    v.big = text(if !a.set.link { "Off" } else if why.is_empty() { "On" } else { "Not running" });
    v.sub = if why.is_empty() { format!("http://127.0.0.1:{PORT}") } else { why };
    let l = |a: &str, b: String| Line::new(vec![a.into(), b]);
    v.rows.push(Line::head("In a cell"));
    v.rows.push(l("A price", format!("=NUMBERVALUE(WEBSERVICE(\"http://127.0.0.1:{PORT}/ES/LAST?\"&RAND()),\".\")")));
    v.rows.push(l("New prices", text("F9 asks for all of them again. With ; between the parts where Excel wants it so.")));
    v.rows.push(Line::head("As a table"));
    v.rows.push(l("A page", format!("Data >> From Web: http://127.0.0.1:{PORT}/PAGE/COT%20GC")));
    v.rows.push(l("", text("Every page of the Terminal that only shows something can be read this way, also by scripts.")));
    v.rows.push(l("What is shown", text("EXPORT saves the page in use as a workbook.")));
    v.rows.push(Line::head("Fields"));
    v.rows.extend(FIELDS.iter().map(|f| l(f.0, f.1.into())));
    v.live = true;
    v.every = 5;
    v
}

pub enum Cell { Text(String), Num(f64),  Sum(String) }
fn crc(b: &[u8]) -> u32 { !b.iter().fold(u32::MAX, |c, x| (0..8).fold(c ^ *x as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 })) }
fn zip(files: &[(String, String)]) -> Vec<u8> {
    let (mut out, mut dir) = (vec![], vec![]);
    for (name, t) in files {
        let mut h = vec![];
        for x in [20u16, 0x800, 0, 0, 33] { h.extend(x.to_le_bytes()); }
        for x in [crc(t.as_bytes()), t.len() as u32, t.len() as u32] { h.extend(x.to_le_bytes()); }
        for x in [name.len() as u16, 0] { h.extend(x.to_le_bytes()); }
        let at = out.len() as u32;
        out.extend(b"PK\x03\x04"); out.extend(&h); out.extend(name.as_bytes()); out.extend(t.as_bytes());
        dir.extend(b"PK\x01\x02\x14\0"); dir.extend(&h); dir.extend([0u8; 10]); dir.extend(at.to_le_bytes()); dir.extend(name.as_bytes());
    }
    let (at, n) = (out.len() as u32, files.len() as u16);
    out.extend(&dir); out.extend(b"PK\x05\x06\0\0\0\0"); out.extend(n.to_le_bytes()); out.extend(n.to_le_bytes()); out.extend((dir.len() as u32).to_le_bytes()); out.extend(at.to_le_bytes()); out.extend([0, 0]);
    out
}
fn safe(t: &str) -> String { t.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn column(mut k: usize) -> String { let mut s = String::new(); loop { s.insert(0, (b'A' + (k % 26) as u8) as char); if k < 26 { return s; } k = k / 26 - 1; } }
pub fn workbook(sheets: &[(&str, Vec<Vec<Cell>>)]) -> Vec<u8> {
    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    const NS: &str = "http://schemas.openxmlformats.org";
    let each = |f: &dyn Fn(usize, &str) -> String| sheets.iter().enumerate().map(|(k, s)| f(k + 1, s.0)).collect::<String>();
    let mut v = vec![
        ("[Content_Types].xml".to_string(), format!(r#"{HEAD}<Types xmlns="{NS}/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>{}</Types>"#, each(&|k, _| format!(r#"<Override PartName="/xl/worksheets/sheet{k}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#)))),
        ("_rels/.rels".into(), format!(r#"{HEAD}<Relationships xmlns="{NS}/package/2006/relationships"><Relationship Id="rId1" Type="{NS}/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#)),
        ("xl/workbook.xml".into(), format!(r#"{HEAD}<workbook xmlns="{NS}/spreadsheetml/2006/main" xmlns:r="{NS}/officeDocument/2006/relationships"><sheets>{}</sheets><calcPr calcId="0" fullCalcOnLoad="1"/></workbook>"#, each(&|k, n| format!(r#"<sheet name="{}" sheetId="{k}" r:id="rId{k}"/>"#, safe(n))))),
        ("xl/_rels/workbook.xml.rels".into(), format!(r#"{HEAD}<Relationships xmlns="{NS}/package/2006/relationships">{}</Relationships>"#, each(&|k, _| format!(r#"<Relationship Id="rId{k}" Type="{NS}/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{k}.xml"/>"#)))),
    ];
    for (k, (_, rows)) in sheets.iter().enumerate() {
        let n = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let wide: String = (0..n).map(|c| { let w = rows.iter().filter_map(|r| match r.get(c) { Some(Cell::Text(t)) if r.len() > 1 => Some(t.chars().count()), _ => None }).max().unwrap_or(0).clamp(10, 60); format!(r#"<col min="{0}" max="{0}" width="{1}" customWidth="1"/>"#, c + 1, w + 2) }).collect();
        let body: String = rows.iter().enumerate().map(|(y, r)| format!(r#"<row r="{}">{}</row>"#, y + 1, r.iter().enumerate().map(|(x, c)| { let at = format!("{}{}", column(x), y + 1); match c { Cell::Num(n) if n.is_finite() => format!(r#"<c r="{at}"><v>{n}</v></c>"#), Cell::Num(_) => String::new(), Cell::Sum(f) => format!(r#"<c r="{at}"><f>{}</f></c>"#, safe(f)), Cell::Text(t) if t.is_empty() => String::new(), Cell::Text(t) => format!(r#"<c r="{at}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, safe(t)) } }).collect::<String>())).collect();
        v.push((format!("xl/worksheets/sheet{}.xml", k + 1), format!(r#"{HEAD}<worksheet xmlns="{NS}/spreadsheetml/2006/main"><cols>{wide}</cols><sheetData>{body}</sheetData></worksheet>"#)));
    }
    zip(&v)
}
fn cell(t: &str) -> Cell { match t.trim_start_matches('+').parse::<f64>() { Ok(x) if x.is_finite() && !(t.len() > 1 && t.starts_with('0') && !t.starts_with("0.")) && t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-')) => Cell::Num(x), _ => Cell::Text(t.into()) } }
fn save(a: &App, name: &str, b: Vec<u8>) -> Result<String, String> {
    let dir = std::path::Path::new(&a.set.data_dir).join("Exports");
    let t = af_ui::sys::local_time();
    let p = dir.join(format!("{}_{:04}-{:02}-{:02}_{:02}_{:02}_{:02}.xlsx", af_core::store::file_stem(name), t[0], t[1], t[2], t[3], t[4], t[5]));
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&p, b)).map_err(|e| format!("{}: {e}", p.display()))?;
    af_ui::sys::shell("open", &dir.display().to_string(), "");
    Ok(p.display().to_string())
}
pub fn export(a: &App, v: &View) -> String {
    let t = |s: &str| vec![Cell::Text(s.into())];
    let mut rows = vec![t(&v.title)];
    if !v.big.is_empty() { rows.push(t(&format!("{}  {}", v.big, v.sub))); }
    rows.push(v.cols.iter().map(|c| Cell::Text(c.name.clone())).collect());
    rows.extend(v.rows.iter().map(|l| l.cells.iter().map(|c| cell(c)).collect()));
    rows.push(t(&v.note));
    let mut all = vec![("Page", rows)];
    if let Some(g) = &v.graph { let mut r = vec![vec![Cell::Text("Line".into()), Cell::Text("X".into()), Cell::Text("Y".into())]]; for (n, l) in g.lines.iter().enumerate() { let name = g.names.get(n).cloned().unwrap_or_default(); r.extend(l.iter().map(|p| vec![Cell::Text(name.clone()), Cell::Num(p.0), Cell::Num(p.1)])); } all.push(("Graph", r)); }
    match save(a, &v.title, workbook(&all)) { Ok(p) => format!("Saved {p}"), Err(e) => e }
}
fn sample(a: &mut App) -> Result<String, String> {
    let ask = |at: &str, f: &str| Cell::Sum(format!("_xlfn.NUMBERVALUE(_xlfn.WEBSERVICE(\"http://127.0.0.1:{PORT}/\"&{at}&\"/{f}?\"&RAND()),\".\")"));
    let t = |s: &str| Cell::Text(s.into());
    let mut held: Vec<(String, f64, Option<f64>, f64)> = crate::folio::plain(a).into_iter().filter(|h| a.is_symbol(&h.0)).collect();
    if held.is_empty() { held = ["ES", "NQ", "GC", "CL", "ZN", "6E"].map(|s| (a.symbol_named(s), 0.0, None, 1.0)).into(); }
    let f = ["LAST", "CHANGE", "PERCENT", "BID", "ASK", "HIGH", "LOW", "VOLUME"];
    let mut quotes = vec![std::iter::once(t("Symbol")).chain(f.iter().map(|x| t(x))).collect::<Vec<_>>()];
    let mut own = vec![["Symbol", "Number", "Paid", "Worth of a Point", "Last", "Profit", "Worth"].map(t).into_iter().collect::<Vec<_>>()];
    for (k, h) in held.iter().enumerate() {
        let y = k + 2;
        quotes.push(std::iter::once(t(&h.0)).chain(f.iter().map(|x| ask(&format!("$A{y}"), x))).collect());
        own.push(vec![t(&h.0), Cell::Num(h.1), h.2.map_or(t(""), Cell::Num), Cell::Num(h.3), Cell::Sum(format!("Quotes!B{y}")), Cell::Sum(format!("IF(C{y}=\"\",\"\",(E{y}-C{y})*B{y}*D{y})")), Cell::Sum(format!("E{y}*B{y}*D{y}"))]);
    }
    let how = ["Prices come from Arcticfox Trading while it runs on this computer and EXCEL ON has been entered in its Terminal.", "F9 asks for new ones. Write another symbol into column A of Quotes for another price.", "Excel may ask first whether the formulas may read from a web address: it is this computer."].map(|s| vec![t(s)]).into_iter().collect();
    save(a, "Quotes", workbook(&[("Quotes", quotes), ("Portfolio", own), ("How", how)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_questions_to_this_computer_are_answered() {
        let q = |l: &str, h: &str| asked(&format!("{l} HTTP/1.1\r\nHost: {h}\r\n\r\n"));
        assert_eq!(q("GET /es/last?0.5", "127.0.0.1:8790").as_deref(), Some("/ES/LAST"));
        assert_eq!(q("GET /page/cot%20gc", "localhost:8790").as_deref(), Some("/PAGE/COT GC"));
        assert_eq!((q("POST /es/last", "127.0.0.1:8790"), q("GET /es/last", "evil.example:8790"), q("GET /%f", "127.0.0.1:8790")), (None, None, None));
        for (more, yes) in [("Sec-Fetch-Site: none", true), ("Sec-Fetch-Site: cross-site", false), ("sec-fetch-site: same-site", false), ("Origin: https://evil.example", false)] { assert_eq!(q("GET /es/last", &format!("127.0.0.1:8790\r\n{more}")).is_some(), yes, "{more}"); }
    }
    #[test]
    fn pages_that_do_something_stay_closed() {
        assert_eq!(["COT GC", "ES PRICES", "PORTFOLIO", "ES ALERT 6900", "FAV ADD X", "WATCH ADD X", "EXCEL OFF", "ES CHART 5M", "PICTURE", "NOSUCH"].map(may), [true, true, true, false, false, false, false, false, false, false]);
    }
    #[test]
    fn cells_and_checksums() {
        assert_eq!((crc(b"123456789"), column(0), column(25), column(26), column(701)), (0xCBF4_3926, "A".into(), "Z".into(), "AA".into(), "ZZ".into()));
        assert!(matches!(cell("+12.5"), Cell::Num(x) if x == 12.5) && matches!(cell("007"), Cell::Text(_)) && matches!(cell("inf"), Cell::Text(_)) && matches!(cell("1.2B"), Cell::Text(_)));
        assert_eq!(quoted("a, \"b\""), "\"a, \"\"b\"\"\"");
        if let Ok(p) = std::env::var("AF_XLSX") { std::fs::write(p, workbook(&[("A & B", vec![vec![Cell::Text("x < y".into()), Cell::Num(1.5), Cell::Sum("B1*2".into())]])])).unwrap(); }
    }
}
