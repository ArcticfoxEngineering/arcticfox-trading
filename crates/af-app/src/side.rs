use crate::App;
use af_ui::{sys, Align, Canvas, Font, Rect, Rgb, Ui};

const TOOLS: [(u32, &str); 26] = [
    (32806, "P3,1.5,3,13,6,10.4,8,14.6,9.8,13.8,7.8,9.6,11.8,9.4"), (32808, "L8,1,8,15 L1,8,15,8"),
    (33749, "L8,1,8,15 L1,8,15,8 L8,1,6,3 L8,1,10,3 L8,15,6,13 L8,15,10,13 L1,8,3,6 L1,8,3,10 L15,8,13,6 L15,8,13,10"), (33720, "C6.5,6.5,5 L10.2,10.2,14.5,14.5 L4.5,6.5,8.5,6.5 L6.5,4.5,6.5,8.5"), (0, ""),
    (32809, "L3,13,13,3 D3,13 D13,3"), (32907, "L2,12.5,15,4 D2,12.5 D8.5,8.2"), (32916, "L1,8,15,8 D8,8"), (33166, "L8,1,8,15 D8,8"), (33932, "L2,11,11,2 L5,14,14,5"), (33547, "R2,4,12,8"), (33550, "C8,8,6"),
    (32932, "L3,3,13,3 L8,3,8,14 L3,3,3,5 L13,3,13,5"), (0, ""),
    (32911, "L2,3,14,3 L2,6.5,14,6.5 L2,9.5,14,9.5 L2,13,14,13"), (33159, "L2,14,14,2 L6,15,15,6 L1,10,10,1 L1,10,6,15"), (32807, "L2,11,11,2 L5,14,14,5 L2,11,5,14 L11,2,14,5 L5,8,7,10 L8,5,10,7"),
    (34245, "B3,2,10,6 R3,8,10,6"), (33117, "L3,2,3,14 B3,3,5,2 B3,6,10,2 B3,9,7,2 B3,12,3,2"), (59003, "L3,2,3,14 B3,3,4,2 B3,6,8,2 B3,9,5,2 C11.5,11.5,2.6"), (0, ""),
    (33975, "L3,2,3,8 L3,8,5,12 L5,12,8,13.5 L8,13.5,11,12 L11,12,13,8 L13,8,13,2 L1.5,4.5,4.5,4.5 L11.5,4.5,14.5,4.5"), (34006, "G\u{E890}"), (33576, "T$"), (32810, "P9.5,2,14,6.5,8,12.5,3.5,8 L3,14.5,14,14.5"), (33692, "G\u{E7A7}"),
];
const LOW: [(&str, &str); 2] = [("Display", "R1.5,2,13,12 L1.5,6,14.5,6 L7,6,7,14"), ("Templates (Colors and Themes)", "G\u{E790}")];
const KEYS: [&str; 10] = ["A", "", "G", "F", "B", "C", "E", "I", "H", "D"];
const TERM_KEYS: [&str; 4] = ["T1", "", "T2", "T3"];
pub const WIDTH: i32 = 32;

fn icon(c: &mut Canvas, r: Rect, d: &str, col: Rgb) {
    let k = r.w as f32 / 16.0;
    let (x, y) = (|v: f32| r.x as f32 + v * k, |v: f32| r.y as f32 + v * k);
    let w = 1.35 * k;
    for p in d.split(' ').filter(|p| !p.is_empty()) {
        let n: Vec<f32> = p[1..].split(',').filter_map(|v| v.parse().ok()).collect();
        let at = |q: &[f32]| af_ui::rect(x(q[0]) as i32, y(q[1]) as i32, (q[2] * k) as i32, ((q[3] * k) as i32).max(1));
        match &p[..1] {
            "L" => c.line(x(n[0]), y(n[1]), x(n[2]), y(n[3]), w, col, 1.0),
            "C" => c.circle(x(n[0]), y(n[1]), n[2] * k, w, col, 1.0),
            "D" => c.circle(x(n[0]), y(n[1]), 2.1 * k, 0.0, col, 1.0),
            "R" => for (a, b) in [((n[0], n[1]), (n[0] + n[2], n[1])), ((n[0] + n[2], n[1]), (n[0] + n[2], n[1] + n[3])), ((n[0] + n[2], n[1] + n[3]), (n[0], n[1] + n[3])), ((n[0], n[1] + n[3]), (n[0], n[1]))] { c.line(x(a.0), y(a.1), x(b.0), y(b.1), w, col, 1.0); },
            "B" => c.fill(at(&n), col),
            "P" => c.poly(&n.chunks(2).map(|q| (x(q[0]), y(q[1]))).collect::<Vec<_>>(), col, 1.0),
            t => c.text_in(r, &p[1..], Font { face: if t == "G" { "Segoe MDL2 Assets" } else { "Segoe UI Semibold" }, px: (r.w as f32 * if t == "G" { 0.95 } else { 1.1 }) as i32, weight: if t == "G" { 400 } else { 600 } }, col, Align::Center),
        }
    }
}

fn places(r: Rect, px: impl Fn(i32) -> i32) -> (Vec<(usize, Rect)>, [Rect; 2]) {
    let row = |y: i32, h: i32| af_ui::rect(r.x + px(3), y, r.w - px(7), h);
    let low = px(27).min(r.h / 2);
    let ends = [row(r.b() - 2 * low, low), row(r.b() - low, low)];
    let gaps = TOOLS.iter().filter(|x| x.0 == 0).count() as i32;
    let end = ends[0].y - px(7);
    let h = ((end - r.y - gaps * px(7) - px(3)) / (TOOLS.len() as i32 - gaps)).clamp(px(17), px(27));
    let (mut y, mut v) = (r.y + px(3), vec![]);
    for (k, t) in TOOLS.iter().enumerate() {
        let h = if t.0 == 0 { px(7) } else { h };
        if y + h > end { break; }
        v.push((k, row(y, h)));
        y += h;
    }
    (v, ends)
}
fn list(a: &App, n: usize) -> sys::Hmenu {
    let m = sys::menu_popup();
    let add = |id: u32, name: String| { let (on, chk) = a.state(id); sys::menu_add(m, id, &name, on, chk); };
    if n == 0 {
        for (k, s) in crate::lead::LOOKS.iter().enumerate() { add(59080 + k as u32, format!("{s}\t{}", KEYS[k])); }
        sys::menu_add(m, 0, "---", true, false);
        for (k, s) in crate::term::LOOKS.iter().enumerate() { add(59070 + k as u32, format!("Terminal, {s}\t{}", TERM_KEYS[k])); }
    } else {
        for (k, t) in a.templates().iter().enumerate().take(300) { add(59100 + k as u32, t.name.replace('&', "&&")); }
        sys::menu_add(m, 0, "---", true, false);
        add(59006, "Change Colors...".into());
    }
    m
}

pub fn run(u: &mut Ui, a: &App, r: Rect) -> (Option<u32>, Option<String>) {
    let t = u.t;
    u.fill(r, t.panel);
    u.c.vline(r.r() - 1, r.y, r.b(), t.line);
    let (tools, ends) = places(r, |v| u.px(v));
    let (mut hit, mut name) = (None, None);
    let button = |u: &mut Ui, q: Rect, d: &str, on: bool, chk: bool| {
        let hot = u.over(q) && on;
        if chk || hot { u.c.round(q.inset(1), u.px(5), Some(if chk { t.sel } else { t.hover }), None); }
        let k = u.px(16).min(q.h - u.px(5));
        icon(u.c, af_ui::rect(q.x + (q.w - k) / 2, q.y + (q.h - k) / 2, k, k), d, if !on { t.faint } else if chk { t.accent } else if hot { t.text } else { t.dim });
    };
    for (k, q) in tools {
        let (id, d) = TOOLS[k];
        if id == 0 { u.c.hline(r.x + u.px(7), r.r() - u.px(8), q.y + u.px(3), t.line); continue; }
        let (on, chk) = a.state(id);
        button(u, q, d, on, chk);
        if u.over(q) { name = Some(crate::cmd::label(id)); }
        if u.clicked(q) && on { hit = Some(id); }
    }
    u.c.hline(r.x + u.px(7), r.r() - u.px(8), ends[0].y - u.px(4), t.line);
    for (n, q) in ends.into_iter().enumerate() {
        button(u, q, LOW[n].1, true, false);
        if u.over(q) { name = Some(LOW[n].0.into()); }
        if u.clicked(q) { let (x, y) = sys::to_screen(u.w, q.r(), q.y); sys::track(u.w, list(a, n), x, y); }
    }
    (hit, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_tool_has_a_command_and_a_picture() {
        let mut c = Canvas::new(32, 32);
        let mut seen: Vec<Vec<u32>> = vec![];
        for (id, d) in TOOLS.iter().filter(|t| t.0 != 0).chain(&LOW.map(|l| (0, l.1))) {
            assert!(*id == 0 || !crate::cmd::label(*id).is_empty(), "{id}");
            c.fill(af_ui::rect(0, 0, 32, 32), 0);
            icon(&mut c, af_ui::rect(0, 0, 32, 32), d, 0xffffff);
            let p = c.pixels().to_vec();
            assert!(p.iter().filter(|x| **x & 0xffffff != 0).count() > 30, "{id}");
            assert!(!seen.contains(&p), "{id} looks like another one");
            seen.push(p);
        }
    }
    #[test]
    fn a_low_window_loses_tools_but_not_the_two_buttons_at_the_end() {
        for s in [1, 2] {
            for h in [30, 60, 200, 420, 700, 1400] {
                let r = af_ui::rect(0, 40, WIDTH * s, h * s);
                let (v, ends) = places(r, |x| x * s);
                assert!(ends[1].b() == r.b() && ends[0].b() == ends[1].y && ends[0].y >= r.y && ends[0].h >= 15 * s, "{h}");
                assert!(v.windows(2).all(|p| p[0].1.b() == p[1].1.y) && v.last().is_none_or(|q| q.1.b() <= ends[0].y), "{h}");
                assert_eq!(v.len() == TOOLS.len(), h >= 700, "{h}");
            }
        }
        assert_eq!((KEYS.len(), TERM_KEYS.len()), (crate::lead::LOOKS.len(), crate::term::LOOKS.len()));
    }
}
