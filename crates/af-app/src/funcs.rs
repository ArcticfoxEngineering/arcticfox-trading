use crate::{cmd, App};
use af_ui::{rect, Align, Rect, Ui};

pub const LINE: u32 = 3_000_000;
pub const EDGES: u32 = 4_000_001;
pub const PEEK: u32 = 4_000_002;
pub const NO_TERM: u32 = 4_000_003;
pub const TERM: u32 = 4_000_100;

pub const GROUPS: [(&str, &[(u32, &str)]); 7] = [
    ("Drawing", &[(32806, ""), (32808, "Crosshair and Values"), (33749, "Hand"), (32809, "Line"), (32907, "Ray"), (33115, "Extended Line"), (32916, "Horizontal Line"), (33166, "Vertical Line"), (33932, "Parallel Lines"), (33547, "Rectangle"), (33550, "Ellipse"), (32932, "Text"), (32911, "Price Retracement"), (33116, "Price Expansion"), (33159, "Pitchfork"), (33837, "Gann Fan"), (34245, "Reward and Risk"), (59044, "Anchored VWAP"), (33117, "Volume Profile Drawing"), (59003, "Anchored Profile"), (34064, "Marker"), (32807, ""), (32810, "Eraser"), (33692, "Undo Drawing"), (33693, "Redo Drawing"), (34049, "Manage Drawings"), (33150, "Drawing Tool Settings")]),
    ("Chart", &[(32929, "New Intraday Chart"), (32779, "New Historical Chart"), (59001, ""), (32983, "Replay Chart"), (32794, ""), (33560, "Bar Period"), (33593, "Go to Date and Time"), (33529, ""), (33658, "Detach Chart"), (33186, ""), (32895, ""), (32908, ""), (33088, "Global Crosshair"), (33498, ""), (32893, ""), (33047, "Go to Last Bar"), (34006, ""), (32999, "Close Chart")]),
    ("Symbol And Data", &[(33142, ""), (34300, ""), (33538, "Time and Sales"), (33810, "Market Depth"), (59061, ""), (32785, ""), (32786, ""), (32793, "Data Service Settings"), (33841, ""), (33807, "Futures Rollover"), (33495, "Edit Data"), (33788, "Delete Data and Download"), (33492, "Export Data")]),
    ("Indicators", &[(32804, ""), (35608, "Indicator Summary"), (59008, ""), (33535, "Build Custom Indicators"), (35019, ""), (35020, ""), (33571, "Alert Manager"), (34507, "Add Alert")]),
    ("Files", &[(32778, ""), (32817, ""), (35692, ""), (32869, "Save Chartbook"), (32782, "Save Chartbook As"), (32870, "Save All Chartbooks"), (32784, ""), (32803, ""), (32812, ""), (57607, "Print Chart"), (34005, ""), (34232, "")]),
    ("App And Windows", &[(32790, ""), (59006, "Colors and Themes"), (32792, "Graphics Colors"), (34269, "Keyboard Shortcuts"), (34502, ""), (32791, ""), (59058, "")]),
    ("Orders And Account", &[(33857, ""), (33574, "DOM On Chart"), (33564, "Trade Window"), (33576, "Chart Trade Mode"), (33956, "DOM Columns"), (60147, "Attached Orders"), (60100, ""), (60101, ""), (60109, "Reverse Position"), (60112, "Cancel All Orders"), (60106, ""), (33602, "Trade Simulation"), (34976, ""), (35766, "Positions"), (35765, "Orders"), (35767, "Account Balances"), (33649, ""), (33745, "Show Fills"), (33168, ""), (33954, ""), (34969, "Profit and Loss Limits"), (34003, "Back Test"), (33811, "Replay Back Test")]),
];
pub fn label(id: u32, own: &str) -> String { if own.is_empty() { cmd::label(id) } else { own.into() } }

pub fn columns(u: &mut Ui, a: &App, r: Rect, groups: &[usize], wide: i32) -> u32 {
    let t = u.t;
    let rows: Vec<(u32, String)> = groups.iter().flat_map(|g| std::iter::once((0, GROUPS[*g].0.to_string())).chain(GROUPS[*g].1.iter().map(|f| (f.0, label(f.0, f.1))))).collect();
    let n = (r.w / u.px(wide)).max(1);
    let per = (rows.len() as i32 + n - 1) / n;
    let rh = (r.h / per.max(1)).clamp(u.px(19), u.px(29));
    let per = (r.h / rh).max(2) as usize;
    let (room, w) = (per * n as usize, r.w / n);
    let (f, b, small) = (u.font(), u.bold(), u.small());
    let keys: std::collections::HashMap<u32, &str> = cmd::items().filter(|i| i.id > 0 && !i.key.is_empty()).map(|i| (i.id, i.key)).collect();
    let shown = if rows.len() > room { room - 1 } else { rows.len() };
    let mut run = 0;
    let gap = u.px(14);
    let at = |k: usize| rect(r.x + (k / per) as i32 * w, r.y + (k % per) as i32 * rh, w - gap, rh);
    for (k, (id, name)) in rows.iter().take(shown).enumerate() {
        let q = at(k);
        if *id == 0 { u.c.text_in(q, name, b, t.accent, Align::Left); continue; }
        let (can, on) = a.state(*id);
        if can && u.over(q) { u.c.round(rect(q.x - u.px(5), q.y, q.w + u.px(8), q.h), u.px(4), Some(t.hover), None); }
        let key = a.set.keys.get(id).map(String::as_str).or(keys.get(id).copied()).unwrap_or("");
        let kw = u.c.text_w(key, small);
        u.c.text_in(rect(q.x, q.y, q.w - kw - u.px(4), q.h), name, f, if !can { t.faint } else if on { t.accent } else { t.text }, Align::Left);
        u.c.text_in(q, key, small, t.faint, Align::Right);
        if can && u.clicked(q) { run = *id; }
    }
    if shown < rows.len() {
        let rest: Vec<&(u32, String)> = rows[shown..].iter().filter(|x| x.0 > 0).collect();
        let names: Vec<String> = rest.iter().map(|x| x.1.clone()).collect();
        let q = at(shown);
        if let Some(i) = u.menu(q, &format!("{} more", rest.len()), &names) { run = rest[i].0; }
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_menu_lists_every_display() {
        for (k, n) in crate::lead::LOOKS.iter().enumerate() { assert_eq!(cmd::label(59_080 + k as u32), *n); }
    }
    #[test]
    fn every_function_has_a_command_and_stands_once() {
        let known: std::collections::HashSet<u32> = cmd::paths().into_iter().map(|p| p.0).collect();
        let mut seen = std::collections::HashSet::new();
        for (g, v) in GROUPS { for (id, own) in v { assert!(known.contains(id), "{g}: {id} {own}"); assert!(seen.insert(*id), "{id} twice"); assert!(!label(*id, own).is_empty()); } }
    }
}
