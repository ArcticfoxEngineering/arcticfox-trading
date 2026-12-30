use crate::gfx::{lerp, rect, Align, Canvas, Font, Rect, Rgb};
use crate::sys::{self, Btn, Cursor, Ev, Hwnd, Mods};
use crate::theme::{Theme, THEME};
use std::collections::HashMap;
mod code;
pub use code::Code;

#[derive(Default, Clone)]
pub struct In {
    pub mx: i32,
    pub my: i32,
    pub down: bool,
    pub press: bool,
    pub release: bool,
    pub right: bool,
    pub dbl: bool,
    pub wheel: i32,
    pub keys: Vec<(u16, Mods)>,
    pub chars: Vec<char>,
    strokes: Vec<Stroke>,
    pub mods: Mods,
    pub popup: Option<(u64, usize)>,
    pub color: Option<(u64, Rgb)>,
    then: Option<(i32, i32)>,
}

#[derive(Clone, Copy)]
enum Stroke {
    Key(u16, Mods),
    Char(char),
}
#[derive(Default)]
pub struct Mem {
    inp: In,
    active: u64,
    pub focus: u64,
    caret: usize,
    anchor: usize,
    buf: String,
    scroll: HashMap<u64, i32>,
    grab: i32,
    x0: i32,
    cols: HashMap<u64, Vec<i32>>,
}

impl Mem {
    pub fn feed(&mut self, e: &Ev) -> bool {
        let i = &mut self.inp;
        match e {
            Ev::Move(x, y, _) if i.press || i.release => i.then = Some((*x, *y)),
            Ev::Leave if i.down => {}
            Ev::Leave if i.press || i.release => i.then = Some((-1, -1)),
            Ev::Move(x, y, m) => (i.mx, i.my, i.mods) = (*x, *y, *m),
            Ev::Leave => (i.mx, i.my) = (-1, -1),
            Ev::Down(b, x, y, m) => {
                (i.mx, i.my, i.mods) = (*x, *y, *m);
                match b {
                    Btn::L => (i.down, i.press) = (true, true),
                    Btn::R => i.right = true,
                    Btn::M => {}
                }
            }
            Ev::Dbl(x, y, m) => (i.mx, i.my, i.mods, i.down, i.press, i.dbl) = (*x, *y, *m, true, true, true),
            Ev::Up(Btn::L, x, y, _) => (i.mx, i.my, i.down, i.release) = (*x, *y, false, true),
            Ev::Wheel(d, x, y, m) => (i.wheel, i.mx, i.my, i.mods) = (*d, *x, *y, *m),
            Ev::Key(k, m) => { i.keys.push((*k, *m)); i.strokes.push(Stroke::Key(*k, *m)); }
            Ev::Char(c) => { i.chars.push(*c); i.strokes.push(Stroke::Char(*c)); }
            Ev::Popup(id, n) => i.popup = Some((*id, *n)),
            Ev::Color(id, c) => i.color = Some((*id, *c)),
            _ => return false,
        }
        true
    }
    pub fn shift(&mut self, dx: i32) {
        self.x0 += dx;
        self.inp.mx -= dx;
        if let Some(t) = &mut self.inp.then { t.0 -= dx; }
    }
    pub fn scroll_to(&mut self, id: u64, y: i32) {
        self.scroll.insert(id, y);
    }
    pub fn scroll_at(&self, id: u64) -> i32 {
        self.scroll.get(&id).copied().unwrap_or(0).max(0)
    }
    fn end(&mut self) -> bool {
        let i = &mut self.inp;
        if i.release {
            self.active = 0;
        }
        let moved = i.then.is_some();
        let ((mx, my), down, mods) = (i.then.unwrap_or((i.mx, i.my)), i.down, i.mods);
        *i = In { mx, my, down, mods, ..Default::default() };
        moved
    }
}

pub fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[derive(Clone, PartialEq)]
pub struct Col {
    pub name: String,
    pub w: i32,
    pub al: Align,
}
pub fn col(name: &str, w: i32, al: Align) -> Col {
    Col { name: name.into(), w, al }
}
#[derive(Default)]
pub struct Row {
    pub cells: Vec<String>,
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub tile: Option<(Rgb, Option<Rgb>)>,
    pub tint: Vec<(usize, Rgb)>,
    pub span: bool,
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub click: Option<usize>,
    pub dbl: Option<usize>,
    pub right: Option<usize>,
}

pub struct Ui<'a> {
    pub c: &'a mut Canvas,
    pub m: &'a mut Mem,
    pub t: Theme,
    pub w: Hwnd,
    pub s: f32,
    pub table_font: Option<Font>,
    seed: u64,
    fresh: Vec<u64>,
}

impl<'a> Ui<'a> {
    pub fn new(c: &'a mut Canvas, m: &'a mut Mem, w: Hwnd) -> Ui<'a> {
        sys::set_cursor(Cursor::Arrow);
        let s = sys::scale(w);
        c.set_clip(rect(0, 0, i32::MAX / 2, i32::MAX / 2));
        Ui { c, m, t: *THEME, w, s, table_font: None, seed: 0, fresh: vec![] }
    }
    pub fn finish(mut self) {
        let tab = self.m.inp.keys.iter().find(|k| k.0 == 9).copied();
        let order = std::mem::take(&mut self.fresh);
        if let (Some((_, md)), false) = (tab, order.is_empty()) {
            let n = order.len();
            let k = match order.iter().position(|x| *x == self.m.focus) {
                Some(i) => (i + if md.shift { n - 1 } else { 1 }) % n,
                None => 0,
            };
            self.m.focus = order[k];
            (self.m.caret, self.m.anchor) = (usize::MAX, 0);
            self.m.buf.clear();
            sys::redraw(self.w);
        }
        if self.m.inp.press && !order.contains(&self.m.focus) {
            self.m.focus = 0;
        }
        if self.m.end() {
            sys::redraw(self.w);
        }
    }
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.s).round() as i32
    }
    pub fn inp(&self) -> &In {
        &self.m.inp
    }
    pub fn font(&self) -> Font {
        Font { face: "Segoe UI", px: self.px(13), weight: 400 }
    }
    pub fn small(&self) -> Font {
        Font { face: "Segoe UI", px: self.px(11), weight: 400 }
    }
    pub fn bold(&self) -> Font {
        Font { face: "Segoe UI Semibold", px: self.px(13), weight: 600 }
    }
    pub fn num_font(&self) -> Font {
        Font { face: "Bahnschrift", px: self.px(13), weight: 400 }
    }
    pub fn id(&self, name: &str) -> u64 {
        hash(name) ^ self.seed
    }
    pub fn scope<R>(&mut self, name: u64, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.seed;
        self.seed = old.rotate_left(17) ^ (name + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let r = f(self);
        self.seed = old;
        r
    }
    pub fn over(&self, r: Rect) -> bool {
        let i = &self.m.inp;
        r.and(self.c.clip_rect()).has(i.mx, i.my) && (self.m.active == 0 || i.press)
    }
    pub fn to_screen(&self, x: i32, y: i32) -> (i32, i32) {
        sys::to_screen(self.w, x + self.m.x0, y)
    }
    pub fn clicked(&self, r: Rect) -> bool {
        self.m.inp.press && self.over(r)
    }
    pub fn key(&self, vk: u16) -> bool {
        self.m.inp.keys.iter().any(|k| k.0 == vk)
    }
    fn typed(&mut self) -> Vec<Stroke> {
        let i = &mut self.m.inp;
        let chars = std::mem::take(&mut i.chars);
        i.strokes.iter().copied().filter(|s| match s { Stroke::Key(k, m) => i.keys.contains(&(*k, *m)), Stroke::Char(c) => !c.is_control() && !chars.is_empty() }).collect()
    }
    pub fn eat(&mut self, vk: u16) -> bool {
        let n = self.m.inp.keys.len();
        self.m.inp.keys.retain(|k| k.0 != vk);
        n != self.m.inp.keys.len()
    }
    pub fn focus(&mut self, id: u64) {
        self.take_focus(id);
        (self.m.caret, self.m.anchor) = (usize::MAX, 0);
    }
    pub fn focus_end(&mut self, id: u64) {
        self.take_focus(id);
        (self.m.caret, self.m.anchor) = (usize::MAX, usize::MAX);
    }
    pub fn again(&self) {
        sys::redraw(self.w);
    }

    pub fn fill(&mut self, r: Rect, c: Rgb) {
        self.c.fill(r, c);
    }
    pub fn label(&mut self, r: Rect, s: &str) {
        let (f, c) = (self.font(), self.t.text);
        self.c.text_in(r, s, f, c, Align::Left);
    }
    pub fn dim(&mut self, r: Rect, s: &str) {
        let (f, c) = (self.font(), self.t.dim);
        self.c.text_in(r, s, f, c, Align::Left);
    }
    pub fn group(&mut self, r: Rect, title: &str) -> Rect {
        self.c.round(r, self.px(6), Some(lerp(self.t.panel, self.t.raised, 0.35)), Some(self.t.line));
        let mut q = r.inset(self.px(10));
        if !title.is_empty() {
            let (h, f, c) = (q.top(self.px(20)), self.small(), self.t.accent);
            self.c.text_in(h, &title.to_uppercase(), f, c, Align::Left);
        }
        q
    }

    fn press(&mut self, id: u64, r: Rect) -> (bool, bool, bool) {
        let hot = self.over(r) || self.m.active == id && r.has(self.m.inp.mx, self.m.inp.my);
        if self.m.inp.press && self.over(r) {
            self.m.active = id;
        }
        let held = self.m.active == id && self.m.inp.down;
        (hot, held, self.m.active == id && self.m.inp.release && hot)
    }
    fn button_face(&mut self, r: Rect, s: &str, hot: bool, held: bool, on: bool, main: bool) {
        let t = self.t;
        let (bg, line, fg) = if !on {
            (t.panel, t.line, t.faint)
        } else if main {
            (if held { lerp(t.accent, t.bg, 0.35) } else if hot { lerp(t.accent, 0xffffff, 0.15) } else { t.accent }, t.accent, t.bg)
        } else {
            (if held { t.sel } else if hot { t.hover } else { t.raised }, if hot { lerp(t.line, t.accent, 0.5) } else { t.line }, t.text)
        };
        self.c.round(r, self.px(5), Some(bg), Some(line));
        let f = if main { self.bold() } else { self.font() };
        self.c.text_in(r, s, f, fg, Align::Center);
    }
    pub fn button(&mut self, r: Rect, s: &str) -> bool {
        self.button_on(r, s, true)
    }
    pub fn button_on(&mut self, r: Rect, s: &str, on: bool) -> bool {
        let id = self.id(s);
        let (hot, held, hit) = self.press(id, r);
        self.button_face(r, s, hot && on, held && on, on, false);
        hit && on
    }
    pub fn button_main(&mut self, r: Rect, s: &str) -> bool {
        let id = self.id(s);
        let (hot, held, hit) = self.press(id, r);
        self.button_face(r, s, hot, held, true, true);
        hit
    }
    pub fn toggle(&mut self, r: Rect, s: &str, on: bool) -> bool {
        let id = self.id(s);
        let (hot, _, hit) = self.press(id, r);
        let t = self.t;
        self.c.round(r, self.px(5), Some(if on { t.sel } else if hot { t.hover } else { t.raised }), Some(if on { t.accent } else { t.line }));
        let f = self.font();
        self.c.text_in(r, s, f, if on { t.accent } else { t.text }, Align::Center);
        hit
    }
    pub fn check(&mut self, r: Rect, s: &str, v: &mut bool) -> bool {
        let id = self.id(s);
        let (hot, _, hit) = self.press(id, r);
        if hit {
            *v = !*v;
            self.again();
        }
        let b = self.px(15);
        let q = rect(r.x, r.y + (r.h - b) / 2, b, b);
        let t = self.t;
        self.c.round(q, self.px(3), Some(if *v { t.accent } else { t.field }), Some(if *v || hot { t.accent } else { t.faint }));
        if *v {
            let (x, y, k) = (q.x as f32, q.y as f32, b as f32 / 15.0);
            let w = 1.8 * k;
            self.c.line(x + 3.5 * k, y + 7.5 * k, x + 6.5 * k, y + 10.5 * k, w, t.bg, 1.0);
            self.c.line(x + 6.5 * k, y + 10.5 * k, x + 11.5 * k, y + 4.5 * k, w, t.bg, 1.0);
        }
        let mut l = r;
        l.left(b + self.px(7));
        self.label(l, s);
        hit
    }
    pub fn radio(&mut self, r: Rect, s: &str, on: bool) -> bool {
        let id = self.id(s);
        let (hot, _, hit) = self.press(id, r);
        let k = self.px(7) as f32;
        let (cx, cy, t) = (r.x as f32 + k, r.y as f32 + r.h as f32 / 2.0, self.t);
        self.c.circle(cx, cy, k, 0.0, t.field, 1.0);
        self.c.circle(cx, cy, k, 1.2, if on || hot { t.accent } else { t.faint }, 1.0);
        if on {
            self.c.circle(cx, cy, k * 0.5, 0.0, t.accent, 1.0);
        }
        let mut l = r;
        l.left(self.px(21));
        self.label(l, s);
        hit && !on
    }
    pub fn combo(&mut self, id: u64, r: Rect, v: &mut usize, items: &[String]) -> bool {
        let (hot, _, hit) = self.press(id, r);
        let t = self.t;
        self.c.round(r, self.px(4), Some(t.field), Some(if hot { t.accent } else { t.line }));
        let mut q = r.inset(self.px(2));
        let a = q.right(self.px(18));
        q.left(self.px(5));
        let s = items.get(*v).cloned().unwrap_or_default();
        self.label(q, &s);
        let (x, y, k) = ((a.x + a.w / 2) as f32, (a.y + a.h / 2) as f32, self.s);
        self.c.poly(&[(x - 4.0 * k, y - 2.0 * k), (x + 4.0 * k, y - 2.0 * k), (x, y + 3.0 * k)], if hot { t.accent } else { t.dim }, 1.0);
        if hit {
            sys::popup_list(self.w, id, r.x + self.m.x0, r.b(), items, Some(*v));
        }
        self.picked(id).map(|n| *v = n).is_some()
    }
    pub fn header_click(&self, id: u64, r: Rect, cols: &[Col]) -> Option<usize> {
        let h = rect(r.x + 1, r.y + 1, r.w - 2, self.px(23));
        if !self.clicked(h) { return None; }
        let ws: Vec<i32> = self.m.cols.get(&id).filter(|w| w.len() == cols.len()).cloned().unwrap_or_else(|| cols.iter().map(|c| self.px(c.w)).collect());
        let mut x = h.x;
        for (i, w) in ws.iter().enumerate() {
            x += w;
            if i + 1 == ws.len() || self.m.inp.mx < x { return if (self.m.inp.mx - x).abs() < self.px(4) && i + 1 < ws.len() { None } else { Some(i) }; }
        }
        None
    }
    pub fn pop(&self, tag: u64, items: &[String]) { sys::popup_list(self.w, tag, self.m.inp.mx + self.m.x0, self.m.inp.my, items, None); }
    pub fn picked(&mut self, id: u64) -> Option<usize> {
        let p = self.m.inp.popup.filter(|p| p.0 == id)?;
        self.m.inp.popup = None;
        Some(p.1)
    }
    pub fn menu(&mut self, r: Rect, s: &str, items: &[String]) -> Option<usize> {
        let id = self.id(s);
        let (hot, _, hit) = self.press(id, r);
        if hot {
            self.c.round(r, self.px(4), Some(self.t.hover), None);
        }
        let (f, c) = (self.font(), self.t.text);
        self.c.text_in(r, s, f, c, Align::Center);
        if hit {
            sys::popup_list(self.w, id, r.x + self.m.x0, r.b(), items, None);
        }
        self.picked(id)
    }
    pub fn color(&mut self, id: u64, r: Rect, v: &mut Rgb) -> bool {
        let (hot, _, hit) = self.press(id, r);
        self.c.round(r, self.px(4), Some(*v), Some(if hot { self.t.accent } else { self.t.line }));
        if hit {
            sys::color_dialog(self.w, id, *v);
        }
        match self.m.inp.color {
            Some((i, c)) if i == id => {
                self.m.inp.color = None;
                *v = c;
                true
            }
            _ => false,
        }
    }

    fn take_focus(&mut self, id: u64) {
        self.m.focus = id;
        self.m.buf.clear();
    }
    pub fn m_focus(&self) -> u64 { self.m.focus }
    pub fn edit(&mut self, id: u64, r: Rect, v: &mut String) -> bool {
        self.edit_as(id, r, v, false)
    }
    pub fn password(&mut self, id: u64, r: Rect, v: &mut String) -> bool {
        self.edit_as(id, r, v, true)
    }
    fn edit_as(&mut self, id: u64, r: Rect, v: &mut String, hide: bool) -> bool {
        self.fresh.push(id);
        let hot = self.over(r);
        if hot {
            sys::set_cursor(Cursor::Text);
        }
        let mut ch: Vec<char> = v.chars().collect();
        let f = self.font();
        let shown = |c: &[char]| -> String { if hide { "\u{2022}".repeat(c.len()) } else { c.iter().collect() } };
        let q = rect(r.x + self.px(6), r.y, r.w - self.px(12), r.h);
        let mut changed = false;
        let new = self.clicked(r) && self.m.focus != id;
        if new {
            self.take_focus(id);
        }
        let on = self.m.focus == id;
        if on {
            self.m.caret = self.m.caret.min(ch.len());
            self.m.anchor = self.m.anchor.min(ch.len());
        }
        let mut off = 0;
        if on {
            let cx = self.c.text_w(&shown(&ch[..self.m.caret]), f);
            off = (cx - q.w + self.px(2)).max(0);
        }
        let mx = self.m.inp.mx - q.x + off;
        let press = self.clicked(r);
        if press || self.m.active == id && self.m.inp.down && on && !self.m.inp.dbl {
            let p = (0..=ch.len()).min_by_key(|&i| (self.c.text_w(&shown(&ch[..i]), f) - mx).abs()).unwrap_or(0);
            self.m.caret = p;
            if press {
                self.m.active = id;
                if !self.m.inp.mods.shift {
                    self.m.anchor = p;
                }
                if self.m.inp.dbl {
                    (self.m.anchor, self.m.caret) = (0, ch.len());
                }
            }
        }
        if on {
            for s in self.typed() {
                let c = match s { Stroke::Key(k, md) => { changed |= self.edit_key(k, md, &mut ch, hide); continue; } Stroke::Char(c) => c };
                self.cut(&mut ch);
                ch.insert(self.m.caret, c);
                self.m.caret += 1;
                self.m.anchor = self.m.caret;
                changed = true;
            }
        }
        let t = self.t;
        self.c.round(r, self.px(4), Some(t.field), Some(if on { t.accent } else if hot { lerp(t.line, t.accent, 0.4) } else { t.line }));
        let old = self.c.clip(rect(q.x - 1, r.y + 1, q.w + 2, r.h - 2));
        let h = self.c.text_h(f);
        let y = r.y + (r.h - h) / 2;
        if on {
            let (a, b) = (self.m.caret.min(self.m.anchor), self.m.caret.max(self.m.anchor));
            if a != b {
                let (xa, xb) = (self.c.text_w(&shown(&ch[..a]), f), self.c.text_w(&shown(&ch[..b]), f));
                self.c.fill(rect(q.x + xa - off, y, xb - xa, h), lerp(t.sel, t.accent, 0.25));
            }
        }
        self.c.text(q.x - off, y, &shown(&ch), f, t.text);
        if on {
            let x = self.c.text_w(&shown(&ch[..self.m.caret]), f);
            self.c.fill(rect(q.x + x - off, y, self.px(1).max(1), h), t.accent);
        }
        self.c.set_clip(old);
        if changed {
            *v = ch.into_iter().collect();
        }
        changed
    }
    fn cut(&mut self, ch: &mut Vec<char>) -> bool {
        let m = &mut *self.m;
        let (a, b) = (m.caret.min(m.anchor), m.caret.max(m.anchor));
        ch.drain(a..b);
        (m.caret, m.anchor) = (a, a);
        a != b
    }
    fn edit_key(&mut self, k: u16, md: Mods, ch: &mut Vec<char>, hide: bool) -> bool {
        let n = ch.len();
        let (c, a) = (self.m.caret, self.m.anchor);
        let edge = |i: usize| i == 0 || i == n || !ch[i - 1].is_alphanumeric() && ch[i].is_alphanumeric();
        let to = match k {
            0x25 if md.ctrl => (0..c).rev().find(|&i| edge(i)).unwrap_or(0),
            0x27 if md.ctrl => (c + 1..=n).find(|&i| edge(i)).unwrap_or(n),
            0x25 => if !md.shift && c != a { c.min(a) } else { c.saturating_sub(1) },
            0x27 => if !md.shift && c != a { c.max(a) } else { (c + 1).min(n) },
            0x24 => 0,
            0x23 => n,
            0x08 | 0x2e if !md.alt => {
                if c == a {
                    self.m.caret = if k == 8 { c.saturating_sub(1) } else { (c + 1).min(n) };
                }
                return self.cut(ch);
            }
            0x41 if md.ctrl => {
                (self.m.anchor, self.m.caret) = (0, n);
                return false;
            }
            0x43 | 0x58 if md.ctrl && a != c && !hide => {
                sys::clip_text(self.w, &ch[c.min(a)..c.max(a)].iter().collect::<String>());
                return k == 0x58 && self.cut(ch);
            }
            0x56 if md.ctrl => {
                let s: Vec<char> = sys::clip_get(self.w).chars().filter(|c| !c.is_control()).collect();
                self.cut(ch);
                let at = self.m.caret;
                self.m.caret += s.len();
                self.m.anchor = self.m.caret;
                ch.splice(at..at, s);
                return true;
            }
            _ => return false,
        };
        self.m.caret = to;
        if !md.shift {
            self.m.anchor = to;
        }
        false
    }
    pub fn num(&mut self, id: u64, r: Rect, v: &mut f64, step: f64, lo: f64, hi: f64) -> bool {
        let mut e = r;
        let a = e.right(self.px(16));
        let had = self.m.focus == id;
        let mut s = if had && !self.m.buf.is_empty() { self.m.buf.trim().to_string() } else { num_text(*v) };
        if self.edit(id, e, &mut s) {
            self.m.buf = if s.is_empty() { " ".into() } else { s.clone() };
        }
        let typed = || s.trim().replace(',', ".").parse::<f64>().ok();
        let mut new = None;
        if had && (self.key(13) || self.key(9) || self.m.inp.press && !self.over(e)) {
            new = typed();
        }
        let t = self.t;
        for (k, up) in [(0, true), (1, false)] {
            let q = rect(a.x, a.y + k * a.h / 2, a.w, a.h / 2);
            let (hot, _, hit) = self.press(id.wrapping_add(1 + k as u64), q);
            let (x, y, d) = ((q.x + q.w / 2) as f32, (q.y + q.h / 2) as f32, 3.0 * self.s);
            let k = if up { d * 0.6 } else { -d * 0.6 };
            self.c.poly(&[(x - d, y + k), (x + d, y + k), (x, y - k)], if hot { t.accent } else { t.dim }, 1.0);
            if hit {
                new = Some(typed().unwrap_or(*v) + if up { step } else { -step });
            }
        }
        if had && (self.key(0x26) || self.key(0x28)) {
            new = Some(typed().unwrap_or(*v) + if self.key(0x26) { step } else { -step });
        }
        let Some(n) = new else { return false };
        self.m.buf.clear();
        let n = (n.clamp(lo, hi) * 1e9).round() / 1e9;
        let changed = n != *v;
        *v = n;
        changed
    }

    pub fn tab_rows(&mut self, r: Rect, v: &mut usize, names: &[&str]) -> i32 {
        let (f, h) = (self.font(), self.px(30));
        let (mut from, mut y) = (0, r.y);
        while from < names.len() {
            let mut w = 0;
            let n = names[from..].iter().take_while(|n| { w += self.c.text_w(n, f) + self.px(24); w <= r.w }).count().max(1);
            let mut on = v.checked_sub(from).filter(|k| *k < n).unwrap_or(usize::MAX);
            if self.scope(from as u64, |u| u.tabs(rect(r.x, y, r.w, h), &mut on, &names[from..from + n])) { *v = from + on; }
            from += n;
            y += h;
        }
        y - r.y
    }
    pub fn tabs(&mut self, r: Rect, v: &mut usize, names: &[&str]) -> bool {
        let t = self.t;
        self.c.hline(r.x, r.r(), r.b() - 1, t.line);
        let (mut x, f, mut changed) = (r.x, self.font(), false);
        for (i, n) in names.iter().enumerate() {
            let w = self.c.text_w(n, f) + self.px(24);
            let q = rect(x, r.y, w, r.h);
            let id = self.id("tab") ^ (i as u64 + 1);
            let (hot, _, hit) = self.press(id, q);
            if hot && *v != i {
                self.c.fill(rect(q.x, q.y, q.w, q.h - 1), lerp(t.panel, t.hover, 0.6));
            }
            self.c.text_in(q, n, f, if *v == i { t.accent } else { t.dim }, Align::Center);
            if *v == i {
                self.c.fill(rect(q.x + self.px(8), q.b() - self.px(2), q.w - self.px(16), self.px(2)), t.accent);
            }
            if hit && *v != i {
                *v = i;
                changed = true;
            }
            x += w;
        }
        changed
    }

    pub fn scroll(&mut self, id: u64, r: Rect, total: i32) -> i32 {
        let max = (total - r.h).max(0);
        let mut y = self.m.scroll.get(&id).copied().unwrap_or(0).clamp(0, max);
        if self.m.inp.wheel != 0 && self.over(r) {
            y -= self.m.inp.wheel * self.px(60) / 120;
            self.m.inp.wheel = 0;
        }
        if max > 0 {
            let bar = rect(r.r() - self.px(9), r.y, self.px(9), r.h);
            let len = (r.h as i64 * r.h as i64 / total as i64).max(self.px(24) as i64) as i32;
            let span = (r.h - len).max(1) as i64;
            let at = |y: i32| r.y + (y.clamp(0, max) as i64 * span / max as i64) as i32;
            let bid = id ^ 0x5c;
            if self.clicked(bar) {
                self.m.active = bid;
                self.m.grab = if (at(y)..at(y) + len).contains(&self.m.inp.my) { self.m.inp.my - at(y) } else { len / 2 };
            }
            let held = self.m.active == bid && self.m.inp.down;
            if held {
                y = ((self.m.inp.my - self.m.grab - r.y) as i64 * max as i64 / span) as i32;
            }
            let hot = held || self.over(bar);
            let w = if hot { self.px(7) } else { self.px(4) };
            let c = if held { self.t.accent } else if hot { self.t.dim } else { self.t.faint };
            self.c.round(rect(r.r() - w - self.px(1), at(y), w, len), w / 2, Some(c), None);
        }
        let y = y.clamp(0, max);
        self.m.scroll.insert(id, y);
        y
    }

    pub fn table(&mut self, id: u64, r: Rect, cols: &[Col], n: usize, sel: &mut Option<usize>, row: &mut dyn FnMut(usize) -> Row) -> Hit {
        let t = self.t;
        self.c.fill(r, t.field);
        let f = self.table_font.unwrap_or(self.font());
        let rh = self.px(21).max(f.px * 8 / 5);
        let mut body = r.inset(1);
        let mut ws: Vec<i32> = self.m.cols.get(&id).filter(|w| w.len() == cols.len()).cloned().unwrap_or_else(|| cols.iter().map(|c| self.px(c.w)).collect());
        let last = ws.len() - 1;
        let spare = (body.w - self.px(10) - ws.iter().sum::<i32>()).max(0);
        if cols.iter().any(|c| !c.name.is_empty()) {
            let h = body.top(self.px(23).max(rh));
            self.c.fill(h, t.raised);
            let mut x = h.x;
            for (i, c) in cols.iter().enumerate() {
                let w = ws[i] + if i == last { spare } else { 0 };
                let q = rect(x + self.px(6), h.y, w - self.px(12), h.h).and(h);
                self.c.text_in(q, &c.name, f, t.dim, c.al);
                if i != last {
                    self.c.vline(x + w - 1, h.y + self.px(5), h.b() - self.px(5), t.line);
                    let grip = rect(x + w - self.px(3), h.y, self.px(6), h.h);
                    if self.over(grip) {
                        sys::set_cursor(Cursor::SizeWe);
                    }
                    let gid = id ^ (0x900 + i as u64);
                    if self.clicked(grip) {
                        self.m.active = gid;
                        self.m.grab = self.m.inp.mx - ws[i];
                    }
                    if self.m.active == gid && self.m.inp.down {
                        ws[i] = (self.m.inp.mx - self.m.grab).max(self.px(20));
                        self.m.cols.insert(id, ws.clone());
                    }
                }
                x += w;
            }
        }
        self.fresh.push(id);
        if self.clicked(body) {
            self.take_focus(id);
        }
        if self.m.focus == id && n > 0 {
            let page = (body.h / rh).max(1) as i64;
            let cur = sel.map_or(-1, |s| s as i64);
            let step = |c: i64, k: u16| match k { 0x26 => c - 1, 0x28 => c + 1, 0x21 => c - page, 0x22 => c + page, 0x24 => 0, 0x23 => n as i64 - 1, _ => c };
            let to = self.m.inp.keys.iter().fold(cur, |c, k| step(c, k.0)).clamp(if cur < 0 { -1 } else { 0 }, n as i64 - 1);
            if to != cur && to >= 0 {
                *sel = Some(to as usize);
                let y = self.m.scroll.entry(id).or_insert(0);
                let top = to as i32 * rh;
                *y = if top < *y { top } else if top + rh > *y + body.h { top + rh - body.h } else { *y };
            }
        }
        let y0 = self.scroll(id, body, n as i32 * rh);
        let mut hit = Hit::default();
        let old = self.c.clip(body);
        let first = (y0 / rh) as usize;
        for i in first..n.min(first + (body.h / rh) as usize + 2) {
            let q = rect(body.x, body.y + i as i32 * rh - y0, body.w, rh);
            let d = row(i);
            let on = *sel == Some(i);
            let hot = self.over(rect(q.x, q.y, q.w - self.px(10), q.h));
            if let Some(b) = d.bg {
                self.c.fill(q, b);
            }
            if on {
                self.c.fill(q, t.sel);
                self.c.fill(rect(q.x, q.y, self.px(2), q.h), t.accent);
            } else if hot && d.bg.is_none() {
                self.c.fill(q, lerp(t.field, t.hover, 0.5));
            }
            let mut x = q.x;
            for (k, c) in cols.iter().enumerate() {
                let w = ws[k] + if k == last { spare } else { 0 };
                let mut z = rect(x + self.px(6), q.y, if d.span { q.r() - x } else { w } - self.px(12), q.h);
                if let (0, Some((a, b))) = (k, d.tile) {
                    let tl = z.left(self.px(20));
                    let s = rect(tl.x, tl.y + self.px(5), self.px(14), tl.h - self.px(10));
                    self.c.fill(s, a);
                    if let Some(b) = b {
                        self.c.fill(rect(s.x + s.w / 2, s.y, s.w - s.w / 2, s.h), b);
                    }
                }
                let fg = d.tint.iter().find(|x| x.0 == k).map(|x| x.1).or(d.fg).unwrap_or(t.text);
                if let Some(s) = d.cells.get(k) {
                    self.c.text_in(z, s, f, fg, c.al);
                }
                x += w;
            }
            if hot && (self.m.inp.press || self.m.inp.right) {
                *sel = Some(i);
                if self.m.inp.right {
                    hit.right = Some(i);
                } else {
                    hit.click = Some(i);
                    hit.dbl = self.m.inp.dbl.then_some(i);
                }
            }
        }
        self.c.set_clip(old);
        self.c.frame(r, t.line);
        if self.m.focus == id && self.key(13) {
            hit.dbl = *sel;
        }
        hit
    }
    pub fn list(&mut self, id: u64, r: Rect, items: &[String], sel: &mut Option<usize>) -> Hit {
        let c = [col("", 60, Align::Left)];
        self.table(id, r, &c, items.len(), sel, &mut |i| Row { cells: vec![items[i].clone()], ..Default::default() })
    }
    pub fn to_end(&mut self, id: u64) {
        self.m.scroll.insert(id, i32::MAX / 4);
    }
}

pub fn num_text(v: f64) -> String {
    let s = format!("{v:.8}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(m: &mut Mem, ev: &[Ev], f: &mut dyn FnMut(&mut Ui)) {
        let mut c = Canvas::new(300, 200);
        for e in ev {
            m.feed(e);
            let mut u = Ui::new(&mut c, m, 0);
            f(&mut u);
            u.finish();
        }
    }
    fn click(x: i32, y: i32) -> [Ev; 2] {
        [Ev::Down(Btn::L, x, y, Mods::default()), Ev::Up(Btn::L, x, y, Mods::default())]
    }

    #[test]
    fn typing_selecting_and_deleting_text() {
        let (mut m, mut v) = (Mem::default(), "abc def".to_string());
        let r = rect(0, 0, 200, 24);
        let mut f = |u: &mut Ui| { u.edit(7, r, &mut v); };
        run(&mut m, &click(190, 10), &mut f);
        let sh = Mods { shift: true, ..Default::default() };
        run(&mut m, &[Ev::Char('!'), Ev::Key(0x24, Mods::default()), Ev::Key(0x27, sh), Ev::Key(0x27, sh), Ev::Char('X')], &mut f);
        assert_eq!(v, "Xc def!");
    }
    #[test]
    fn number_fields_take_text_arrows_and_limits() {
        let (mut m, mut v) = (Mem::default(), 5.0);
        let r = rect(0, 0, 100, 24);
        run(&mut m, &click(10, 10), &mut |u| { u.num(9, r, &mut v, 1.0, 0.0, 50.0); });
        let all = Ev::Key(0x41, Mods { ctrl: true, ..Default::default() });
        run(&mut m, &[all, Ev::Char('7'), Ev::Char('0'), Ev::Key(13, Mods::default())], &mut |u| { u.num(9, r, &mut v, 1.0, 0.0, 50.0); });
        assert_eq!(v, 50.0);
        run(&mut m, &click(92, 20), &mut |u| { u.num(9, r, &mut v, 1.0, 0.0, 50.0); });
        assert_eq!(v, 49.0);
    }
    #[test]
    fn buttons_need_press_and_release_on_them() {
        let (mut m, mut n) = (Mem::default(), 0);
        let r = rect(10, 10, 60, 24);
        run(&mut m, &click(20, 20), &mut |u| n += u.button(r, "OK") as i32);
        let away = [Ev::Down(Btn::L, 20, 20, Mods::default()), Ev::Up(Btn::L, 200, 100, Mods::default())];
        run(&mut m, &away, &mut |u| n += u.button(r, "OK") as i32);
        assert_eq!(n, 1);
    }
    #[test]
    fn a_click_counts_where_it_was_made() {
        let (mut m, mut n) = (Mem::default(), 0);
        let r = rect(10, 10, 60, 24);
        for e in [Ev::Down(Btn::L, 20, 20, Mods::default()), Ev::Up(Btn::L, 20, 20, Mods::default()), Ev::Move(200, 150, Mods::default()), Ev::Leave] { m.feed(&e); }
        let mut c = Canvas::new(300, 200);
        for _ in 0..2 { let mut u = Ui::new(&mut c, &mut m, 0); n += u.button(r, "OK") as i32; u.finish(); }
        assert_eq!((n, m.inp.mx), (1, -1));
    }
    #[test]
    fn table_selects_rows_and_moves_with_the_keys() {
        let (mut m, mut sel, mut dbl) = (Mem::default(), None, None);
        let cols = [col("A", 50, Align::Left), col("B", 50, Align::Right)];
        let ev = [Ev::Down(Btn::L, 20, 23 + 21 + 5, Mods::default()), Ev::Up(Btn::L, 20, 49, Mods::default()), Ev::Key(0x28, Mods::default()), Ev::Key(13, Mods::default())];
        run(&mut m, &ev, &mut |u| {
            let h = u.table(3, rect(0, 0, 200, 150), &cols, 100, &mut sel, &mut |i| Row { cells: vec![i.to_string(), "x".into()], ..Default::default() });
            dbl = h.dbl.or(dbl);
        });
        assert_eq!((sel, dbl), (Some(2), Some(2)));
    }
}
