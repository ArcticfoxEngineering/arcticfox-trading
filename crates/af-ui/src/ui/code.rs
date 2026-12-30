use super::*;

type At = (usize, usize);
type Lines = Vec<Vec<char>>;

#[derive(Default)]
pub struct Code {
    v: Lines,
    cur: At,
    from: At,
    want: usize,
    undo: Vec<(Lines, At)>,
    redo: Vec<(Lines, At)>,
    typing: bool,
    see: bool,
}

fn lines(t: &str) -> Lines {
    t.replace("\r\n", "\n").replace('\t', "    ").split('\n').map(|l| l.chars().filter(|c| !c.is_control()).collect()).collect()
}
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn blank(l: &[char]) -> usize {
    l.iter().take_while(|c| **c == ' ').count()
}

impl Code {
    pub fn new(t: &str) -> Code {
        Code { v: lines(t), see: true, ..Default::default() }
    }
    pub fn text(&self) -> String {
        self.v.iter().map(|l| l.iter().collect::<String>()).collect::<Vec<_>>().join("\n")
    }
    pub fn place(&self) -> (usize, usize) {
        self.cur
    }
    pub fn line(&self) -> String {
        self.v.get(self.cur.0).map_or(String::new(), |l| l.iter().collect())
    }
    pub fn go(&mut self, line: usize, letter: usize) {
        let l = line.min(self.v.len().saturating_sub(1));
        self.cur = (l, letter.min(self.v.get(l).map_or(0, Vec::len)));
        (self.from, self.want, self.see, self.typing) = (self.cur, self.cur.1, true, false);
    }
    pub fn word(&self) -> String {
        let Some(l) = self.v.get(self.cur.0).filter(|_| self.cur == self.from) else { return String::new() };
        let n = l[..self.cur.1].iter().rev().take_while(|c| word(**c)).count();
        if l.get(self.cur.1).is_some_and(|c| word(*c)) { String::new() } else { l[self.cur.1 - n..self.cur.1].iter().collect() }
    }
    pub fn complete(&mut self, w: &str) {
        let n = self.word().chars().count();
        self.from = (self.cur.0, self.cur.1 - n);
        self.insert(w);
    }
    pub fn insert(&mut self, t: &str) {
        self.keep(false);
        self.put(&lines(t));
    }
    pub fn find(&mut self, t: &str) -> bool {
        let t: Vec<char> = t.to_lowercase().chars().collect();
        if t.is_empty() { return false; }
        let n = self.v.len();
        let at = |l: &[char], from: usize| (from..(l.len() + 1).saturating_sub(t.len())).find(|k| l[*k..*k + t.len()].iter().zip(&t).all(|(a, b)| a.to_lowercase().eq(b.to_lowercase())));
        for k in 0..=n {
            let i = (self.cur.0 + k) % n;
            if let Some(j) = at(&self.v[i], if k == 0 { self.cur.1 } else { 0 }) {
                self.go(i, j + t.len());
                self.from = (i, j);
                return true;
            }
        }
        false
    }
    fn span(&self) -> (At, At) {
        (self.cur.min(self.from), self.cur.max(self.from))
    }
    fn chosen(&self) -> String {
        let (a, b) = self.span();
        (a.0..=b.0).map(|i| { let l = &self.v[i]; l[if i == a.0 { a.1 } else { 0 }..if i == b.0 { b.1 } else { l.len() }].iter().collect::<String>() }).collect::<Vec<_>>().join("\n")
    }
    fn keep(&mut self, letter: bool) {
        if !(letter && self.typing) {
            self.undo.push((self.v.clone(), self.cur));
            if self.undo.len() > 300 { self.undo.remove(0); }
        }
        self.redo.clear();
        self.typing = letter;
        self.see = true;
    }
    fn back(&mut self, redo: bool) -> bool {
        let (a, b) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let Some((v, at)) = a.pop() else { return false };
        b.push((std::mem::replace(&mut self.v, v), self.cur));
        self.go(at.0, at.1);
        true
    }
    fn cut(&mut self) -> bool {
        let (a, b) = self.span();
        if a == b { return false; }
        let rest = self.v[b.0].split_off(b.1);
        self.v.drain(a.0 + 1..=b.0);
        self.v[a.0].truncate(a.1);
        self.v[a.0].extend(rest);
        (self.cur, self.from, self.want) = (a, a, a.1);
        true
    }
    fn put(&mut self, t: &Lines) {
        self.cut();
        let (i, j) = self.cur;
        let rest = self.v[i].split_off(j);
        self.v[i].extend(&t[0]);
        for (k, l) in t[1..].iter().enumerate() { self.v.insert(i + 1 + k, l.clone()); }
        let i = i + t.len() - 1;
        self.cur = (i, self.v[i].len());
        self.v[i].extend(rest);
        (self.from, self.want, self.see) = (self.cur, self.cur.1, true);
    }
    fn letter(&mut self, c: char) {
        self.keep(c != ' ' && self.cur == self.from);
        let (i, j) = self.cur;
        if c == '}' && self.cur == self.from && j >= 4 && blank(&self.v[i]) == self.v[i].len() { self.from = (i, j - 4); }
        self.put(&vec![vec![c]]);
    }
    fn key(&mut self, k: u16, m: Mods, page: usize, w: Hwnd) -> bool {
        let (i, j) = self.cur;
        let n = self.v.len();
        let len = |s: &Self, i: usize| s.v[i].len();
        let row = |s: &Self, i: usize| (i, s.want.min(s.v[i].len()));
        let to = match k {
            0x25 if self.cur != self.from && !m.shift => self.span().0,
            0x27 if self.cur != self.from && !m.shift => self.span().1,
            0x25 if m.ctrl && j > 0 => { let l = &self.v[i]; let mut k = j; while k > 0 && !word(l[k - 1]) { k -= 1; } while k > 0 && word(l[k - 1]) { k -= 1; } (i, k) }
            0x27 if m.ctrl && j < len(self, i) => { let l = &self.v[i]; let mut k = j; while k < l.len() && word(l[k]) { k += 1; } while k < l.len() && !word(l[k]) { k += 1; } (i, k) }
            0x25 => if j > 0 { (i, j - 1) } else if i > 0 { (i - 1, len(self, i - 1)) } else { (0, 0) },
            0x27 => if j < len(self, i) { (i, j + 1) } else if i + 1 < n { (i + 1, 0) } else { (i, j) },
            0x26 => if i > 0 { row(self, i - 1) } else { (0, 0) },
            0x28 => if i + 1 < n { row(self, i + 1) } else { (i, len(self, i)) },
            0x21 => row(self, i.saturating_sub(page)),
            0x22 => row(self, (i + page).min(n - 1)),
            0x24 if m.ctrl => (0, 0),
            0x23 if m.ctrl => (n - 1, len(self, n - 1)),
            0x24 => { let b = blank(&self.v[i]); (i, if j == b { 0 } else { b }) }
            0x23 => (i, len(self, i)),
            0x41 if m.ctrl => { (self.from, self.cur) = ((0, 0), (n - 1, len(self, n - 1))); return false; }
            0x43 | 0x58 if m.ctrl => {
                if self.cur == self.from { return false; }
                sys::clip_text(w, &self.chosen().replace('\n', "\r\n"));
                if k == 0x43 { return false; }
                self.keep(false);
                return self.cut();
            }
            0x56 if m.ctrl => { let t = sys::clip_get(w); if !t.is_empty() { self.insert(&t); } return !t.is_empty(); }
            0x5a if m.ctrl => return self.back(m.shift),
            0x59 if m.ctrl => return self.back(true),
            0xbf | 0x6f if m.ctrl => {
                self.keep(false);
                let (a, b) = self.span();
                let is = |l: &Vec<char>| l[blank(l)..].starts_with(&['/', '/']);
                let on = self.v[a.0..=b.0].iter().all(|l| is(l) || blank(l) == l.len());
                for l in self.v[a.0..=b.0].iter_mut().filter(|l| blank(l) < l.len()) {
                    let p = blank(l);
                    if on { let e = p + 2 + (l.get(p + 2) == Some(&' ')) as usize; l.drain(p..e); } else { l.splice(p..p, "// ".chars()); }
                }
                let (c, f) = (self.cur, self.from);
                (self.cur.1, self.from.1) = (c.1.min(len(self, c.0)), f.1.min(len(self, f.0)));
                return true;
            }
            0x08 | 0x2e => {
                if self.cur == self.from {
                    self.from = if k == 8 && j > 0 && blank(&self.v[i]) >= j { (i, (j - 1) / 4 * 4) } else {
                        let (cur, want, see, typing) = (self.cur, self.want, self.see, self.typing);
                        self.key(if k == 8 { 0x25 } else { 0x27 }, Mods { shift: true, ..m }, page, w);
                        let to = std::mem::replace(&mut self.cur, cur);
                        (self.want, self.see, self.typing) = (want, see, typing);
                        to
                    };
                    if self.cur == self.from { return false; }
                }
                self.keep(false);
                return self.cut();
            }
            0x0d => {
                self.keep(false);
                self.cut();
                let (i, j) = self.cur;
                let l = &self.v[i];
                let p = blank(l).min(j);
                let open = l[..j].iter().rev().find(|c| **c != ' ') == Some(&'{');
                let mut t = vec![vec![], vec![' '; p + if open { 4 } else { 0 }]];
                let close = open && l.get(j) == Some(&'}');
                if close { t.push(vec![' '; p]); }
                self.put(&t);
                if close { self.go(i + 1, p + 4); }
                return true;
            }
            0x09 => {
                self.keep(false);
                let (a, b) = self.span();
                if a.0 == b.0 && !m.shift { self.put(&vec![vec![' '; 4 - a.1 % 4]]); return true; }
                let mut shift = |i: usize| { let l = &mut self.v[i]; if m.shift { let k = blank(l).min(4); l.drain(..k); -(k as i32) } else if l.is_empty() { 0 } else { l.splice(0..0, [' '; 4]); 4 } };
                let d: Vec<i32> = (a.0..=b.0).map(&mut shift).collect();
                for c in [&mut self.cur, &mut self.from] { c.1 = (c.1 as i32 + d[c.0 - a.0]).max(0) as usize; }
                return true;
            }
            _ => return false,
        };
        self.cur = to;
        if !matches!(k, 0x26 | 0x28 | 0x21 | 0x22) { self.want = to.1; }
        if !m.shift { self.from = to; }
        (self.see, self.typing) = (true, false);
        false
    }
}

impl Ui<'_> {
    pub fn code(&mut self, id: u64, r: Rect, c: &mut Code, colors: &dyn Fn(&str) -> Vec<(usize, usize, Rgb)>, marks: &[(usize, Rgb)]) -> (bool, Rect) {
        self.fresh.push(id);
        if c.v.is_empty() { c.v.push(vec![]); }
        let (t, px) = (self.t, self.px(1).max(1));
        let f = Font { face: "Consolas", px: self.px(14), weight: 400 };
        let cw = self.c.text_w("0000000000", f) as f32 / 10.0;
        let lh = self.c.text_h(f) + 4 * px;
        let gutter = ((c.v.len().max(100).ilog10() + 1) as f32 * cw) as i32 + self.px(18);
        let body = rect(r.x + gutter, r.y + px, r.w - gutter - self.px(10), r.h - 2 * px);
        if self.clicked(r) && self.m.focus != id { self.take_focus(id); }
        let on = self.m.focus == id;
        self.c.round(r, self.px(4), Some(t.field), Some(if on { t.accent } else { t.line }));
        let mut changed = false;
        if on {
            let page = (body.h / lh).max(2) as usize - 1;
            for s in self.typed() { match s { Stroke::Key(k, md) => if !md.alt { changed |= c.key(k, md, page, self.w); }, Stroke::Char(q) => { c.letter(q); changed = true; } } }
            self.m.inp.keys.clear();
        }
        let total = c.v.len() as i32 * lh + body.h / 2;
        if std::mem::take(&mut c.see) {
            let (y, top) = (c.cur.0 as i32 * lh, self.m.scroll_at(id));
            if y < top + lh { self.m.scroll_to(id, y - lh); } else if y + 3 * lh > top + body.h { self.m.scroll_to(id, y + 3 * lh - body.h); }
        }
        let top = self.scroll(id, rect(r.x, r.y + px, r.w - px, r.h - 2 * px), total);
        let off = |j: usize| (j as f32 * cw).round() as i32;
        let left = (off(c.cur.1) - body.w + self.px(24)).max(0);
        let text = rect(r.x, r.y, r.w - self.px(10), r.h);
        if self.over(text) { sys::set_cursor(Cursor::Text); }
        let (press, dbl) = (self.clicked(text), self.m.inp.dbl);
        if press { self.m.active = id; }
        let (mx, my) = (self.m.inp.mx, self.m.inp.my);
        if press || on && self.m.active == id && self.m.inp.down && !dbl && (mx, my) != (-1, -1) {
            let i = (((my - body.y + top).max(0) / lh) as usize).min(c.v.len() - 1);
            let j = (((mx - body.x + left) as f32 / cw).round().max(0.0) as usize).min(c.v[i].len());
            let old = c.cur;
            (c.cur, c.want, c.typing) = ((i, j), j, false);
            if press && !self.m.inp.mods.shift { c.from = c.cur; }
            if press && dbl {
                let l = &c.v[i];
                let (a, b) = (l[..j].iter().rev().take_while(|q| word(**q)).count(), l[j..].iter().take_while(|q| word(**q)).count());
                (c.from, c.cur) = ((i, j - a), (i, j + b));
            }
            if !press && (my < body.y || my > body.b()) { c.see = true; self.again(); }
            if c.cur != old { self.again(); }
        }
        let clip = self.c.clip(rect(r.x + px, r.y + px, r.w - 2 * px - self.px(9), r.h - 2 * px));
        let (a, b) = c.span();
        let first = (top / lh) as usize;
        let seen = first..c.v.len().min(first + (body.h / lh) as usize + 2);
        let row = |i: usize| body.y + i as i32 * lh - top;
        for i in seen.clone() {
            let (whole, mark) = (rect(r.x, row(i), r.w, lh), marks.iter().find(|m| m.0 == i).map(|m| m.1));
            if let Some(m) = mark { self.c.fill_a(whole, m, 0.22); } else if on && i == c.cur.0 { self.c.fill_a(whole, t.hover, 0.35); }
            self.c.text_in(rect(r.x, row(i), gutter - self.px(12), lh), &(i + 1).to_string(), f, mark.unwrap_or(if i == c.cur.0 { t.dim } else { t.faint }), Align::Right);
        }
        self.c.clip(rect(body.x - px, body.y, body.w + px, body.h));
        for i in seen {
            let (l, y) = (&c.v[i], row(i));
            if a != b && i >= a.0 && i <= b.0 {
                let (p, q) = (if i == a.0 { off(a.1) } else { 0 }, if i == b.0 { off(b.1) } else { off(l.len() + 1) });
                self.c.fill(rect(body.x + p - left, y, q - p, lh), lerp(t.sel, t.accent, 0.2));
            }
            let mut part = |p: usize, q: usize, k: Rgb| {
                let s: String = l[p..q.max(p)].iter().collect();
                if !s.trim().is_empty() { self.c.text(body.x + off(p) - left, y + 2 * px, &s, f, k); }
            };
            let mut at = 0;
            for (p, q, k) in colors(&l.iter().collect::<String>()) {
                let (p, q) = (p.min(l.len()).max(at), q.min(l.len()));
                part(at, p, t.text);
                part(p, q, k);
                at = q.max(at);
            }
            part(at, l.len(), t.text);
        }
        let caret = rect(body.x + off(c.cur.1) - left, row(c.cur.0), 2 * px, lh);
        if on { self.c.fill(caret, t.accent); }
        self.c.set_clip(clip);
        (changed, caret)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NO: Mods = Mods { ctrl: false, shift: false, alt: false };
    const CTRL: Mods = Mods { ctrl: true, ..NO };
    const SHIFT: Mods = Mods { shift: true, ..NO };
    fn press(c: &mut Code, k: &[(u16, Mods)]) {
        for (k, m) in k { c.key(*k, *m, 10, 0); }
    }
    fn typed(c: &mut Code, t: &str) {
        for q in t.chars() { if q == '\n' { c.key(0x0d, NO, 10, 0); } else { c.letter(q); } }
    }

    #[test]
    fn typing_indents_blocks_and_undo_takes_it_back() {
        let mut c = Code::new("");
        typed(&mut c, "if a > b {\nx = 1\n}\ny");
        assert_eq!(c.text(), "if a > b {\n    x = 1\n}\ny");
        let all = c.text();
        press(&mut c, &[(0x5a, CTRL)]);
        assert_eq!(c.text(), "if a > b {\n    x = 1\n}\n");
        while c.back(false) {}
        assert_eq!(c.text(), "");
        while c.back(true) {}
        assert_eq!(c.text(), all);
        let mut c = Code::new("f {}");
        c.go(0, 3);
        typed(&mut c, "\nz");
        assert_eq!(c.text(), "f {\n    z\n}");
    }

    #[test]
    fn selections_over_lines_are_replaced_moved_and_made_remarks() {
        let mut c = Code::new("one\n  two\n\nthree");
        c.go(0, 2);
        c.from = (1, 3);
        assert_eq!(c.chosen(), "e\n  t");
        c.insert("X\nY");
        assert_eq!((c.text().as_str(), c.cur), ("onX\nYwo\n\nthree", (1, 1)));
        press(&mut c, &[(0x41, CTRL), (0x09, NO)]);
        assert_eq!(c.text(), "    onX\n    Ywo\n\n    three");
        press(&mut c, &[(0x09, SHIFT), (0xbf, CTRL)]);
        assert_eq!(c.text(), "// onX\n// Ywo\n\n// three");
        press(&mut c, &[(0xbf, CTRL), (0x2e, NO)]);
        assert_eq!((c.text().as_str(), c.cur, c.from), ("", (0, 0), (0, 0)));
    }

    #[test]
    fn the_caret_goes_by_letters_words_and_lines() {
        let mut c = Code::new("plot(close, 5)\nab\nhigh + low");
        press(&mut c, &[(0x27, CTRL), (0x27, CTRL)]);
        assert_eq!(c.cur, (0, 12));
        press(&mut c, &[(0x28, NO), (0x28, NO)]);
        assert_eq!(c.cur, (2, 10));
        press(&mut c, &[(0x25, CTRL), (0x24, NO), (0x25, NO), (0x08, NO)]);
        assert_eq!((c.cur, c.text().lines().nth(1)), ((1, 1), Some("a")));
        press(&mut c, &[(0x23, CTRL), (0x24, SHIFT)]);
        assert_eq!(c.chosen(), "high + low");
        c.go(0, 99);
        press(&mut c, &[(0x2e, NO)]);
        assert_eq!(c.text(), "plot(close, 5)a\nhigh + low");
    }

    #[test]
    fn words_are_completed_and_found() {
        let mut c = Code::new("x = hig\ny = High");
        c.go(0, 7);
        assert_eq!(c.word(), "hig");
        c.complete("highest");
        assert_eq!((c.line().as_str(), c.word().as_str()), ("x = highest", "highest"));
        assert!(c.find("high") && c.span() == ((1, 4), (1, 8)));
        assert!(c.find("HIGH") && c.span() == ((0, 4), (0, 8)));
        assert!(!c.find("nothing") && !c.find(""));
    }
}
