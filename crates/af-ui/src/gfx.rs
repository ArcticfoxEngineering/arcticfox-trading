use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;

pub type Rgb = u32;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn r(&self) -> i32 {
        self.x + self.w
    }
    pub fn b(&self) -> i32 {
        self.y + self.h
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.r() && y >= self.y && y < self.b()
    }
    pub fn inset(&self, d: i32) -> Rect {
        rect(self.x + d, self.y + d, (self.w - 2 * d).max(0), (self.h - 2 * d).max(0))
    }
    pub fn top(&mut self, h: i32) -> Rect {
        let h = h.min(self.h).max(0);
        let r = rect(self.x, self.y, self.w, h);
        self.y += h;
        self.h -= h;
        r
    }
    pub fn bottom(&mut self, h: i32) -> Rect {
        let h = h.min(self.h).max(0);
        self.h -= h;
        rect(self.x, self.y + self.h, self.w, h)
    }
    pub fn left(&mut self, w: i32) -> Rect {
        let w = w.min(self.w).max(0);
        let r = rect(self.x, self.y, w, self.h);
        self.x += w;
        self.w -= w;
        r
    }
    pub fn right(&mut self, w: i32) -> Rect {
        let w = w.min(self.w).max(0);
        self.w -= w;
        rect(self.x + self.w, self.y, w, self.h)
    }
    pub fn and(&self, o: Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.r().min(o.r()) - x).max(0), (self.b().min(o.b()) - y).max(0))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Font {
    pub face: &'static str,
    pub px: i32,
    pub weight: i32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

struct FontInfo {
    h: HFONT,
    height: i32,
}
struct Glyphs {
    h: i32,
    at: Vec<(usize, i32)>,
    a: Vec<u8>,
}
thread_local! {
    static IMAGES: RefCell<HashMap<usize, *mut windows_sys::Win32::Graphics::GdiPlus::GpImage>> = RefCell::new(HashMap::new());
    static FONTS: RefCell<HashMap<Font, FontInfo>> = RefCell::new(HashMap::new());
    static GLYPHS: RefCell<HashMap<Font, std::rc::Rc<Glyphs>>> = RefCell::new(HashMap::new());
}

fn glyphs(f: Font) -> std::rc::Rc<Glyphs> {
    if let Some(g) = GLYPHS.with_borrow(|m| m.get(&f).cloned()) { return g; }
    let mut c = Canvas::new(1, 1);
    let h = c.text_h(f).max(1);
    let (mut at, mut a) = (vec![], vec![]);
    for k in 32u8..127 {
        let t = (k as char).to_string();
        let w = c.text_w(&t, f).max(1);
        let mut p = Canvas::new(w, h);
        p.text(0, 0, &t, f, 0xffffff);
        at.push((a.len(), w));
        a.extend(p.pixels().iter().map(|p| (((p >> 16 & 255) + (p >> 8 & 255) + (p & 255)) / 3) as u8));
    }
    let g = std::rc::Rc::new(Glyphs { h, at, a });
    GLYPHS.with_borrow_mut(|m| m.insert(f, g.clone()));
    g
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    px: *mut u32,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    clip: Rect,
    font: Option<Font>,
    color: Rgb,
    gdi: bool,
}

fn cref(c: Rgb) -> u32 {
    (c & 0xff) << 16 | (c & 0xff00) | (c >> 16) & 0xff
}

#[inline]
fn mix(d: u32, s: u32, a: u32) -> u32 {
    let ia = 256 - a;
    let rb = ((d & 0xff00ff) * ia + (s & 0xff00ff) * a) >> 8 & 0xff00ff;
    let g = ((d & 0x00ff00) * ia + (s & 0x00ff00) * a) >> 8 & 0x00ff00;
    rb | g
}
pub const NONE: Rgb = 0xff00_0000;
pub fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    if a == NONE || b == NONE { return NONE; }
    mix(a, b, (t.clamp(0.0, 1.0) * 256.0) as u32)
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bmp.is_null() && !bits.is_null(), "no memory for a {w}x{h} drawing surface");
            let old = SelectObject(dc, bmp as HGDIOBJ);
            SetBkMode(dc, TRANSPARENT as i32);
            Canvas { w, h, px: bits as *mut u32, dc, bmp, old, clip: rect(0, 0, w, h), font: None, color: u32::MAX, gdi: false }
        }
    }
    pub fn dc(&self) -> HDC {
        self.dc
    }
    pub fn bounds(&self) -> Rect {
        rect(0, 0, self.w, self.h)
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        self.sync();
        unsafe { std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize) }
    }
    fn sync(&mut self) {
        if self.gdi {
            unsafe { GdiFlush() };
            self.gdi = false;
        }
    }
    #[inline]
    fn row(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        debug_assert!(y >= 0 && y < self.h && x0 >= 0 && x1 <= self.w && x0 <= x1);
        unsafe { std::slice::from_raw_parts_mut(self.px.add((y * self.w + x0) as usize), (x1 - x0) as usize) }
    }

    pub fn clip(&mut self, r: Rect) -> Rect {
        let old = self.clip;
        self.set_clip(old.and(r));
        old
    }
    pub fn set_clip(&mut self, r: Rect) {
        self.clip = r.and(rect(0, 0, self.w, self.h));
        let c = self.clip;
        unsafe {
            let g = CreateRectRgn(c.x, c.y, c.r(), c.b());
            SelectClipRgn(self.dc, g);
            DeleteObject(g as HGDIOBJ);
        }
    }
    pub fn clip_rect(&self) -> Rect {
        self.clip
    }

    pub fn fill(&mut self, r: Rect, c: Rgb) {
        if c == NONE { return; }
        self.sync();
        let q = self.clip.and(r);
        for y in q.y..q.b() { self.row(y, q.x, q.r()).fill(c); }
    }
    pub fn fill_a(&mut self, r: Rect, c: Rgb, a: f32) {
        if a >= 1.0 || c == NONE { return self.fill(r, c); }
        self.sync();
        let (q, a) = (self.clip.and(r), (a.max(0.0) * 256.0) as u32);
        for y in q.y..q.b() { for p in self.row(y, q.x, q.r()) { *p = mix(*p, c, a); } }
    }
    pub fn gradient(&mut self, r: Rect, c0: Rgb, a0: f32, c1: Rgb, a1: f32) {
        if c0 == NONE || c1 == NONE { return; }
        self.sync();
        let q = self.clip.and(r);
        for y in q.y..q.b() {
            let t = (y - r.y) as f32 / (r.h - 1).max(1) as f32;
            let (c, a) = (lerp(c0, c1, t), ((a0 + (a1 - a0) * t).clamp(0.0, 1.0) * 256.0) as u32);
            for p in self.row(y, q.x, q.r()) { *p = mix(*p, c, a); }
        }
    }
    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, c: Rgb) {
        self.fill(rect(x0, y, x1 - x0, 1), c);
    }
    pub fn vline(&mut self, x: i32, y0: i32, y1: i32, c: Rgb) {
        self.fill(rect(x, y0, 1, y1 - y0), c);
    }
    pub fn dashes(&mut self, x0: i32, y0: i32, len: i32, vertical: bool, th: i32, on: i32, off: i32, c: Rgb, a: f32) {
        let mut k = 0;
        while k < len {
            let n = on.min(len - k);
            self.fill_a(if vertical { rect(x0, y0 + k, th, n) } else { rect(x0 + k, y0, n, th) }, c, a);
            k += on + off;
        }
    }
    pub fn frame(&mut self, r: Rect, c: Rgb) {
        self.hline(r.x, r.r(), r.y, c);
        self.hline(r.x, r.r(), r.b() - 1, c);
        self.vline(r.x, r.y, r.b(), c);
        self.vline(r.r() - 1, r.y, r.b(), c);
    }
    #[inline]
    pub fn dot(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if c != NONE && self.clip.has(x, y) {
            let p = &mut self.row(y, x, x + 1)[0];
            *p = mix(*p, c, (a.clamp(0.0, 1.0) * 256.0) as u32);
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb, a: f32) {
        if c == NONE || !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) { return; }
        self.sync();
        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        let (mut u0, mut v0, mut u1, mut v1) = if steep { (y0, x0, y1, x1) } else { (x0, y0, x1, y1) };
        if u0 > u1 { std::mem::swap(&mut u0, &mut u1); std::mem::swap(&mut v0, &mut v1); }
        let g = if u1 - u0 < 1e-3 { 0.0 } else { (v1 - v0) / (u1 - u0) };
        let half = w.max(1.0) * 0.5 * (1.0 + g * g).sqrt();
        let q = self.clip;
        let (ulo, uhi, vlo, vhi) = if steep { (q.y, q.b(), q.x, q.r()) } else { (q.x, q.r(), q.y, q.b()) };
        let (s, e) = ((u0.floor() as i32).max(ulo), (u1.ceil() as i32).max(u0.floor() as i32 + 1).min(uhi));
        for u in s..e {
            let um = (u as f32 + 0.5).clamp(u0, u1);
            let end = ((u as f32 + 1.0).min(u1.max(u0 + 1.0)) - (u as f32).max(u0)).clamp(0.0, 1.0);
            let m = v0 + g * (um - u0);
            let (t, b) = (m - half, m + half);
            for v in (t.floor() as i32).max(vlo)..(b.ceil() as i32).min(vhi) {
                let cov = ((v as f32 + 1.0).min(b) - (v as f32).max(t)).clamp(0.0, 1.0) * end * a;
                let (x, y) = if steep { (v, u) } else { (u, v) };
                let p = &mut self.row(y, x, x + 1)[0];
                *p = mix(*p, c, (cov * 256.0) as u32);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn styled(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, style: u32, c: Rgb, a: f32) {
        let k = w.max(1.0);
        let pat: &[f32] = match style { 1 => &[6.0, 4.0], 2 => &[1.5, 3.0], 3 => &[6.0, 3.0, 1.5, 3.0], 4 => &[6.0, 3.0, 1.5, 3.0, 1.5, 3.0], _ => return self.line(x0, y0, x1, y1, w, c, a) };
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if !len.is_finite() || len < 0.5 { return; }
        let (mut d, mut i) = (0.0, 0);
        let lim = len.min(60_000.0);
        while d < lim {
            let n = (d + pat[i % pat.len()] * k).min(len);
            if i % 2 == 0 { self.line(x0 + dx * d / len, y0 + dy * d / len, x0 + dx * n / len, y0 + dy * n / len, w, c, a); }
            d = n;
            i += 1;
        }
    }

    pub fn poly(&mut self, pts: &[(f32, f32)], c: Rgb, a: f32) {
        if c == NONE || pts.len() < 3 || pts.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) { return; }
        self.sync();
        let q = self.clip;
        let (lo, hi) = pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        let mut cov = vec![0f32; q.w.max(0) as usize];
        let mut xs: Vec<f32> = vec![];
        for y in (lo.floor() as i32).max(q.y)..(hi.ceil() as i32).min(q.b()) {
            cov.fill(0.0);
            for s in 0..4 {
                let yy = y as f32 + (s as f32 + 0.5) / 4.0;
                xs.clear();
                for i in 0..pts.len() {
                    let (p, r) = (pts[i], pts[(i + 1) % pts.len()]);
                    if (p.1 <= yy) != (r.1 <= yy) { xs.push(p.0 + (yy - p.1) / (r.1 - p.1) * (r.0 - p.0)); }
                }
                xs.sort_by(f32::total_cmp);
                for pr in xs.chunks_exact(2) {
                    let (x0, x1) = (pr[0].max(q.x as f32), pr[1].min(q.r() as f32));
                    if x1 <= x0 { continue; }
                    for x in x0.floor() as i32..(x1.ceil() as i32).min(q.r()) {
                        cov[(x - q.x) as usize] += ((x as f32 + 1.0).min(x1) - (x as f32).max(x0)) * 0.25;
                    }
                }
            }
            for (k, v) in cov.iter().enumerate() {
                if *v > 0.0 { self.dot(q.x + k as i32, y, c, v * a); }
            }
        }
    }
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, ring: f32, c: Rgb, a: f32) {
        if !cx.is_finite() || !cy.is_finite() || r > 5000.0 { return; }
        self.sync();
        let q = self.clip;
        for y in ((cy - r - 1.0) as i32).max(q.y)..((cy + r + 2.0) as i32).min(q.b()) {
            for x in ((cx - r - 1.0) as i32).max(q.x)..((cx + r + 2.0) as i32).min(q.r()) {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let mut v = (r + 0.5 - d).clamp(0.0, 1.0);
                if ring > 0.0 { v = v.min((d - (r - ring) + 0.5).clamp(0.0, 1.0)); }
                if v > 0.0 { self.dot(x, y, c, v * a); }
            }
        }
    }
    pub fn round(&mut self, r: Rect, rad: i32, fill: Option<Rgb>, line: Option<Rgb>) {
        let (fill, line) = (fill.filter(|c| *c != NONE), line.filter(|c| *c != NONE));
        self.sync();
        let q = self.clip.and(r);
        let rad = rad.min(r.w / 2).min(r.h / 2).max(0) as f32;
        for y in q.y..q.b() {
            let fy = y as f32 + 0.5;
            let dy = ((r.y as f32 + rad) - fy).max(fy - (r.b() as f32 - rad)).max(0.0);
            let edge_y = (y == r.y || y == r.b() - 1) as u8 as f32;
            let (mx0, mx1) = ((r.x + rad as i32 + 1).max(q.x), (r.r() - rad as i32 - 1).min(q.r()));
            let mid = if edge_y > 0.0 { line.or(fill) } else { fill };
            if let (Some(c), true) = (mid, mx0 < mx1) { self.row(y, mx0, mx1).fill(c); }
            for x in (q.x..mx0.min(q.r())).chain(mx1.max(q.x).max(mx0)..q.r()) {
                let fx = x as f32 + 0.5;
                let dx = ((r.x as f32 + rad) - fx).max(fx - (r.r() as f32 - rad)).max(0.0);
                let d = if dx > 0.0 && dy > 0.0 { (dx * dx + dy * dy).sqrt() } else { dx.max(dy) };
                let inside = (rad + 0.5 - d).clamp(0.0, 1.0);
                if inside <= 0.0 { continue; }
                if let Some(c) = fill { self.dot(x, y, c, inside); }
                if let Some(c) = line { self.dot(x, y, c, inside.min((d - rad + 1.5).clamp(0.0, 1.0))); }
            }
        }
    }
    pub fn image(&mut self, png: &'static [u8], r: Rect) {
        use windows_sys::Win32::Graphics::GdiPlus::*;
        use windows_sys::Win32::UI::Shell::SHCreateMemStream;
        let img = IMAGES.with_borrow_mut(|m| *m.entry(png.as_ptr() as usize).or_insert_with(|| {
            let (mut token, mut img) = (0, null_mut());
            let start = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
            unsafe {
                GdiplusStartup(&mut token, &start, null_mut());
                GdipLoadImageFromStream(SHCreateMemStream(png.as_ptr(), png.len() as u32), &mut img);
            }
            img
        }));
        if img.is_null() { return; }
        self.sync();
        let (q, mut g) = (self.clip.and(r), null_mut());
        unsafe {
            if GdipCreateFromHDC(self.dc, &mut g) != Ok { return; }
            GdipSetClipRectI(g, q.x, q.y, q.w, q.h, CombineModeReplace);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipDrawImageRectI(g, img, r.x, r.y, r.w, r.h);
            GdipDeleteGraphics(g);
        }
        self.gdi = true;
    }
    pub fn blit(&mut self, o: &Canvas, x: i32, y: i32) {
        self.sync();
        let q = self.clip.and(rect(x, y, o.w, o.h));
        for yy in q.y..q.b() {
            let src = unsafe { std::slice::from_raw_parts(o.px.add(((yy - y) * o.w + q.x - x) as usize), q.w as usize) };
            self.row(yy, q.x, q.r()).copy_from_slice(src);
        }
    }

    fn use_font(&mut self, f: Font) -> i32 {
        FONTS.with_borrow_mut(|m| {
            let i = m.entry(f).or_insert_with(|| unsafe {
                let h = CreateFontW(-f.px, 0, 0, 0, f.weight % 1000, (f.weight / 1000 & 1) as u32, (f.weight / 2000 & 1) as u32, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, 0, wide(f.face).as_ptr());
                let old = SelectObject(self.dc, h as HGDIOBJ);
                let mut metrics: TEXTMETRICW = std::mem::zeroed();
                GetTextMetricsW(self.dc, &mut metrics);
                SelectObject(self.dc, old);
                FontInfo { h, height: metrics.tmHeight }
            });
            if self.font != Some(f) {
                unsafe { SelectObject(self.dc, i.h as HGDIOBJ) };
                self.font = Some(f);
            }
            i.height
        })
    }
    pub fn text_h(&mut self, f: Font) -> i32 {
        self.use_font(f)
    }
    pub fn text_w(&mut self, s: &str, f: Font) -> i32 {
        if s.is_empty() { return 0; }
        self.use_font(f);
        let (w, mut z) = (s.encode_utf16().collect::<Vec<u16>>(), SIZE { cx: 0, cy: 0 });
        unsafe { GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut z) };
        z.cx
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, f: Font, c: Rgb) -> i32 {
        if s.is_empty() { return 0; }
        if c == NONE { return self.text_w(s, f); }
        self.use_font(f);
        if self.color != c {
            unsafe { SetTextColor(self.dc, cref(c)) };
            self.color = c;
        }
        let (w, mut z) = (s.encode_utf16().collect::<Vec<u16>>(), SIZE { cx: 0, cy: 0 });
        unsafe {
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut z);
            ExtTextOutW(self.dc, x, y, 0, null(), w.as_ptr(), w.len() as u32, null());
        }
        self.gdi = true;
        z.cx
    }
    pub fn quick_width(s: &str, f: Font) -> i32 {
        let g = glyphs(f);
        s.bytes().map(|b| g.at[(b.clamp(32, 126) - 32) as usize].1).sum()
    }
    pub fn quick(&mut self, x: i32, y: i32, s: &str, f: Font, c: Rgb) {
        if c == NONE { return; }
        let (g, clip) = (glyphs(f), self.clip);
        self.sync();
        let mut x = x;
        for b in s.bytes() {
            let (at, w) = g.at[(b.clamp(32, 126) - 32) as usize];
            let (x0, x1) = (x.max(clip.x), (x + w).min(clip.r()));
            if x0 < x1 {
                for j in (clip.y - y).max(0)..(clip.b() - y).min(g.h) {
                    let from = at + (j * w + x0 - x) as usize;
                    for (p, a) in self.row(y + j, x0, x1).iter_mut().zip(&g.a[from..]) { if *a > 0 { *p = mix(*p, c, *a as u32 + 1); } }
                }
            }
            x += w;
        }
    }
    pub fn text_in(&mut self, r: Rect, s: &str, f: Font, c: Rgb, al: Align) {
        let h = self.use_font(f);
        let mut w = self.text_w(s, f);
        let mut cut = String::new();
        if w > r.w {
            let v: Vec<char> = s.chars().collect();
            let (mut lo, mut hi) = (0, v.len());
            while lo < hi {
                let m = (lo + hi).div_ceil(2);
                let t: String = v[..m].iter().collect::<String>() + "...";
                if self.text_w(&t, f) <= r.w { lo = m } else { hi = m - 1 }
            }
            cut = v[..lo].iter().collect::<String>() + "...";
            w = self.text_w(&cut, f);
        }
        let s = if cut.is_empty() { s } else { &cut };
        let x = match al { Align::Left => r.x, Align::Center => r.x + (r.w - w) / 2, Align::Right => r.r() - w };
        let old = self.clip(r);
        self.text(x, r.y + (r.h - h) / 2, s, f, c);
        self.set_clip(old);
    }
    pub fn wrapped(&mut self, r: Rect, s: &str, f: Font, c: Rgb) -> i32 {
        self.use_font(f);
        let w: Vec<u16> = s.encode_utf16().collect();
        let mut q = RECT { left: r.x, top: r.y, right: r.r(), bottom: r.b() };
        unsafe {
            DrawTextW(self.dc, w.as_ptr(), w.len() as i32, &mut q, DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT);
            let h = q.bottom - q.top;
            q = RECT { left: r.x, top: r.y, right: r.r(), bottom: r.b() };
            SetTextColor(self.dc, cref(c));
            self.color = c;
            DrawTextW(self.dc, w.as_ptr(), w.len() as i32, &mut q, DT_WORDBREAK | DT_NOPREFIX);
            self.gdi = true;
            h
        }
    }

    pub fn bmp(&mut self) -> Vec<u8> {
        let (w, h) = (self.w as usize, self.h as usize);
        let line = (w * 3).div_ceil(4) * 4;
        let mut o = Vec::with_capacity(54 + line * h);
        o.extend(b"BM");
        o.extend(((54 + line * h) as u32).to_le_bytes());
        o.extend([0; 4]);
        o.extend(54u32.to_le_bytes());
        o.extend(40u32.to_le_bytes());
        o.extend((w as i32).to_le_bytes());
        o.extend((h as i32).to_le_bytes());
        o.extend([1, 0, 24, 0]);
        o.extend([0; 24]);
        let p = self.pixels();
        for y in (0..h).rev() {
            let s = o.len();
            for x in &p[y * w..(y + 1) * w] { o.extend([*x as u8, (*x >> 8) as u8, (*x >> 16) as u8]); }
            o.resize(s + line, 0);
        }
        o
    }

    pub fn png(&mut self) -> Vec<u8> {
        self.png_from(0)
    }
    pub fn png_from(&mut self, top: i32) -> Vec<u8> {
        let (w, top) = (self.w as usize, (top.max(0) as usize).min(self.h as usize - 1));
        let h = self.h as usize - top;
        let mut raw = Vec::with_capacity((w * 3 + 1) * h);
        let p = &self.pixels()[top * w..];
        for y in 0..h {
            raw.push(0);
            for x in &p[y * w..(y + 1) * w] { raw.extend([(*x >> 16) as u8, (*x >> 8) as u8, *x as u8]); }
        }
        let mut z = vec![0x78, 1];
        deflate(&raw, &mut z);
        let (mut a, mut b) = (1u32, 0u32);
        for c in raw.chunks(5552) {
            for x in c { a += *x as u32; b += a; }
            a %= 65_521;
            b %= 65_521;
        }
        z.extend((b << 16 | a).to_be_bytes());
        let table: Vec<u32> = (0..256u32).map(|n| (0..8).fold(n, |c, _| if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 })).collect();
        let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
        let mut chunk = |ty: &[u8; 4], d: &[u8]| {
            out.extend((d.len() as u32).to_be_bytes());
            let s = out.len();
            out.extend(ty);
            out.extend(d);
            let crc = !out[s..].iter().fold(u32::MAX, |c, x| table[((c ^ *x as u32) & 255) as usize] ^ (c >> 8));
            out.extend(crc.to_be_bytes());
        };
        let mut hd = vec![];
        hd.extend((w as u32).to_be_bytes());
        hd.extend((h as u32).to_be_bytes());
        hd.extend([8, 2, 0, 0, 0]);
        chunk(b"IHDR", &hd);
        chunk(b"IDAT", &z);
        chunk(b"IEND", &[]);
        out
    }
}

const LEN: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const DIST: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
fn more(k: usize, dist: bool) -> u32 {
    if dist { if k < 4 { 0 } else { (k as u32 - 2) / 2 } } else if k < 8 || k == 28 { 0 } else { (k as u32 - 4) / 4 }
}
fn deflate(d: &[u8], out: &mut Vec<u8>) {
    let (mut acc, mut n) = (0u64, 0u32);
    let mut put = |v: u32, bits: u32| {
        acc |= (v as u64) << n;
        n += bits;
        while n >= 8 { out.push(acc as u8); (acc, n) = (acc >> 8, n - 8); }
    };
    let code = |s: u32| { let (c, b) = match s { 0..=143 => (0x30 + s, 8), 144..=255 => (0x190 + s - 144, 9), 256..=279 => (s - 256, 7), _ => (0xC0 + s - 280, 8) }; (c.reverse_bits() >> (32 - b), b) };
    put(0b011, 3);
    let (mut seen, mut i) = (vec![usize::MAX; 1 << 15], 0);
    while i < d.len() {
        let mut hit = (0, 0);
        if i + 3 <= d.len() {
            let h = (u32::from_le_bytes([d[i], d[i + 1], d[i + 2], 0]).wrapping_mul(0x9E37_79B1) >> 17) as usize;
            let j = std::mem::replace(&mut seen[h], i);
            if j != usize::MAX && i - j <= 32_768 { hit = (d[i..].iter().zip(&d[j..]).take(258).take_while(|(a, b)| a == b).count(), i - j); }
        }
        if hit.0 >= 3 {
            let (l, f) = (LEN.partition_point(|x| *x as usize <= hit.0) - 1, DIST.partition_point(|x| *x as usize <= hit.1) - 1);
            let (c, b) = code(257 + l as u32);
            put(c, b);
            put((hit.0 - LEN[l] as usize) as u32, more(l, false));
            put((f as u32).reverse_bits() >> 27, 5);
            put((hit.1 - DIST[f] as usize) as u32, more(f, true));
            i += hit.0;
        } else {
            let (c, b) = code(d[i] as u32);
            put(c, b);
            i += 1;
        }
    }
    let (c, b) = code(256);
    put(c, b);
    put(0, 7);
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_stay_inside_the_clip() {
        let mut c = Canvas::new(40, 30);
        c.fill(rect(-5, -5, 100, 100), 0);
        let old = c.clip(rect(10, 10, 5, 5));
        c.fill(rect(0, 0, 40, 30), 0xffffff);
        c.line(-100.0, -50.0, 200.0, 90.0, 3.0, 0xff0000, 1.0);
        c.circle(12.0, 12.0, 30.0, 0.0, 0x00ff00, 1.0);
        c.poly(&[(-50.0, -50.0), (100.0, 0.0), (20.0, 80.0)], 0x0000ff, 1.0);
        c.round(rect(-10, -10, 100, 100), 8, Some(0x123456), Some(0x654321));
        c.set_clip(old);
        let p = c.pixels();
        assert!(p.iter().enumerate().all(|(i, v)| { let (x, y) = (i % 40, i / 40); *v == 0 || (10..15).contains(&x) && (10..15).contains(&y) }));
        assert_eq!(p.iter().filter(|v| **v & 0xffffff != 0).count(), 25);
    }
    #[test]
    fn horizontal_line_is_sharp_and_full() {
        let mut c = Canvas::new(20, 9);
        c.fill(rect(0, 0, 20, 9), 0);
        c.line(2.0, 4.5, 12.0, 4.5, 1.0, 0xffffff, 1.0);
        let p = c.pixels();
        assert_eq!((p[4 * 20 + 1], p[4 * 20 + 2], p[4 * 20 + 11], p[4 * 20 + 12]), (0, 0xffffff, 0xffffff, 0));
        assert!(p[3 * 20..4 * 20].iter().all(|x| *x == 0));
    }
    fn inflate(z: &[u8]) -> Vec<u8> {
        let mut at = 0;
        let mut bit = || { let b = z[at / 8] >> (at % 8) & 1; at += 1; b as u32 };
        assert_eq!((bit(), bit(), bit()), (1, 1, 0));
        let mut out: Vec<u8> = vec![];
        loop {
            let mut c = (0..7).fold(0, |c, _| c << 1 | bit());
            let s = if c < 24 { 256 + c } else { c = c << 1 | bit(); if (0x30..0xC0).contains(&c) { c - 0x30 } else if (0xC0..0xC8).contains(&c) { 280 + c - 0xC0 } else { 144 + (c << 1 | bit()) - 0x190 } };
            if s < 256 { out.push(s as u8); continue; }
            if s == 256 { return out; }
            let mut num = |n: u32| (0..n).fold(0usize, |v, k| v | (bit() as usize) << k);
            let l = LEN[s as usize - 257] as usize + num(more(s as usize - 257, false));
            let f = (0..5).fold(0usize, |c, _| c << 1 | num(1));
            let d = DIST[f] as usize + num(more(f, true));
            for _ in 0..l { out.push(out[out.len() - d]); }
        }
    }
    #[test]
    fn packed_bytes_come_back() {
        let mut x = 1u32;
        let noise: Vec<u8> = (0..5000).map(|_| { x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (x >> 24) as u8 }).collect();
        let far: Vec<u8> = noise[..300].iter().copied().chain([7; 32_000]).chain(noise[..300].iter().copied()).collect();
        for d in [vec![], vec![5], vec![9; 100_000], noise.clone(), far, (0..=255).cycle().take(3000).collect(), [1, 2, 3].repeat(259)] {
            let mut z = vec![];
            deflate(&d, &mut z);
            assert!(inflate(&z) == d, "{} bytes", d.len());
        }
        let mut z = vec![];
        deflate(&[9; 100_000], &mut z);
        assert!(z.len() < 1000, "{}", z.len());
    }
    #[test]
    fn png_has_valid_checksums() {
        let mut c = Canvas::new(3, 2);
        c.fill(rect(0, 0, 3, 2), 0x102030);
        let p = c.png();
        assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 13, 10, 26, 10]);
        assert_eq!(&p[p.len() - 4..], &0xAE42_6082u32.to_be_bytes());
        assert_eq!(c.bmp().len(), 54 + 12 * 2);
    }
}
