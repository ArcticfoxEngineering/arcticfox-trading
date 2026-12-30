use crate::gfx::{Canvas, Rect, Rgb};
use crate::sys::{self, Hwnd};
use std::cell::RefCell;
use std::time::Instant;

const STEP: i32 = 8;
pub struct Soft {
    w: i32,
    h: i32,
    px: Vec<[i32; 3]>,
}
fn split(c: Rgb) -> [i32; 3] { [(c >> 16 & 255) as i32 * 256, (c >> 8 & 255) as i32 * 256, (c & 255) as i32 * 256] }
impl Soft {
    fn new(w: i32, h: i32, c: Rgb) -> Soft { let (w, h) = (w.clamp(1, 4096), h.clamp(1, 4096)); Soft { w, h, px: vec![split(c); (w * h) as usize] } }
    fn blur(&mut self, r: i32) {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut line = vec![[0; 3]; w.max(h)];
        for _ in 0..3 {
            for y in 0..h { smooth(&mut self.px[y * w..], 1, w, r, &mut line); }
            for x in 0..w { smooth(&mut self.px[x..], w, h, r, &mut line); }
        }
    }
    fn at(&self, x: i32, y: i32) -> [i32; 3] { self.px[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize] }
    fn spread(&self, c: &mut Canvas, r: Rect, off: (i32, i32), tint: Rgb, part: f32) {
        const DOTS: [[u16; 4]; 4] = [[0, 128, 32, 160], [192, 64, 224, 96], [48, 176, 16, 144], [240, 112, 208, 80]];
        let r = r.and(c.clip_rect()).and(c.bounds());
        if r.w <= 0 || r.h <= 0 { return; }
        let (k, base, cw) = ((part.clamp(0.0, 1.0) * 256.0) as i32, split(tint), c.w);
        let (x0, x1) = ((r.x + off.0).div_euclid(STEP), (r.r() - 1 + off.0).div_euclid(STEP) + 1);
        let mut cells = vec![[0; 3]; (x1 - x0 + 1) as usize];
        let mut line = vec![0u32; (cells.len() - 1) * STEP as usize];
        let px = c.pixels();
        for y in r.y..r.b() {
            let (cy, fy) = ((y + off.1).div_euclid(STEP), (y + off.1).rem_euclid(STEP));
            for (i, q) in cells.iter_mut().enumerate() {
                let (a, b) = (self.at(x0 + i as i32, cy), self.at(x0 + i as i32, cy + 1));
                for n in 0..3 { let v = a[n] + (b[n] - a[n]) * fy / STEP; q[n] = base[n] + (((v - base[n]) * k) >> 8); }
            }
            let dots: [u16; 8] = std::array::from_fn(|i| DOTS[((y + off.1) & 3) as usize][i & 3]);
            for (q, out) in cells.windows(2).zip(line.chunks_exact_mut(8)) {
                let (a, b) = (q[0], q[1]);
                let run = |n: usize| -> [u16; 8] { let (v, d) = (a[n] as u16, ((b[n] - a[n]) / STEP) as u16); std::array::from_fn(|i| v.wrapping_add(d.wrapping_mul(i as u16)).wrapping_add(dots[i]) >> 8) };
                let (r, g, b) = (run(0), run(1), run(2));
                for i in 0..8 { out[i] = (r[i] as u32) << 16 | (g[i] as u32) << 8 | b[i] as u32; }
            }
            let from = (r.x + off.0 - x0 * STEP) as usize;
            px[(y * cw + r.x) as usize..(y * cw + r.r()) as usize].copy_from_slice(&line[from..from + r.w as usize]);
        }
    }
}
fn smooth(px: &mut [[i32; 3]], step: usize, n: usize, r: i32, line: &mut [[i32; 3]]) {
    for i in 0..n { line[i] = px[i * step]; }
    let at = |i: i32| line[i.clamp(0, n as i32 - 1) as usize];
    let mut s = [0; 3];
    for i in -r..=r { let q = at(i); for c in 0..3 { s[c] += q[c]; } }
    for i in 0..n as i32 {
        px[i as usize * step] = s.map(|v| v / (2 * r + 1));
        let (a, b) = (at(i - r), at(i + r + 1));
        for c in 0..3 { s[c] += b[c] - a[c]; }
    }
}

#[derive(Default)]
struct State {
    mist: Option<((i32, i32), [Rgb; 3], Soft)>,
    view: Option<(Hwnd, Soft, Instant, Rgb)>,
    stale: bool,
}
thread_local! { static STATE: RefCell<State> = RefCell::default(); }

pub fn stale() { STATE.with_borrow_mut(|s| s.stale = true); }
pub fn drop(charts: bool, windows: bool) {
    STATE.with_borrow_mut(|s| { if charts { s.mist = None; } if windows { s.view = None; } });
}
pub fn mist(c: &mut Canvas, r: Rect, off: (i32, i32), size: (i32, i32), ground: Rgb, spots: [Rgb; 3]) {
    STATE.with_borrow_mut(|s| {
        if s.mist.as_ref().is_none_or(|m| m.0 != size || m.1 != spots) {
            let (w, h) = (size.0 / STEP + 2, size.1 / STEP + 2);
            let mut q = Soft::new(w, h, spots[0]);
            let (w, h) = (q.w, q.h);
            const SPOTS: [(f32, f32, f32, usize); 5] = [(0.12, 0.18, 0.34, 1), (0.80, 0.10, 0.30, 2), (0.55, 0.62, 0.36, 1), (0.95, 0.90, 0.34, 2), (0.10, 0.95, 0.28, 2)];
            for (x, y, size, n) in SPOTS {
                let col = split(spots[n]);
                for py in 0..h {
                    for px in 0..w {
                        let (dx, dy) = ((px as f32 / w as f32 - x) / size, (py as f32 / h as f32 - y) / size);
                        let a = (0.6 * (-(dx * dx + dy * dy) * 1.8).exp() * 256.0) as i32;
                        let p = &mut q.px[(py * w + px) as usize];
                        for i in 0..3 { p[i] += ((col[i] - p[i]) * a) >> 8; }
                    }
                }
            }
            s.mist = Some((size, spots, q));
        }
        if let Some(m) = &s.mist { m.2.spread(c, r, off, ground, 0.34); }
    });
}
pub fn view(c: &mut Canvas, r: Rect, root: Hwnd, off: (i32, i32), tint: Rgb) {
    STATE.with_borrow_mut(|s| {
        let dyed = s.view.as_ref().is_some_and(|v| v.3 != tint);
        if s.view.as_ref().is_none_or(|v| v.0 != root || dyed || s.stale && v.2.elapsed().as_millis() >= 100) {
            let (w, h) = sys::client(root);
            let mut q = Soft::new(w / STEP + 2, h / STEP + 2, tint);
            sys::sketch(root, &mut |x, y, c| if x >= 0 && y >= 0 && x < q.w && y < q.h { q.px[(y * q.w + x) as usize] = split(c); }, STEP);
            q.blur(3);
            s.view = Some((root, q, Instant::now(), tint));
            s.stale = dyed;
        }
        if let Some(v) = &s.view { v.1.spread(c, r, off, tint, 0.34); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::rect;
    #[test]
    fn a_plain_picture_stays_plain_and_the_clip_is_kept() {
        let mut q = Soft::new(20, 10, 0x405060);
        q.blur(3);
        assert!(q.px.iter().all(|p| *p == split(0x405060)));
        let mut c = Canvas::new(90, 50);
        c.fill(c.bounds(), 0xffffff);
        c.set_clip(rect(3, 5, 70, 30));
        q.spread(&mut c, rect(0, 0, 90, 50), (-40, 60), 0x405060, 0.5);
        let px = c.pixels();
        for y in 0..50 { for x in 0..90 { assert_eq!(px[y * 90 + x] & 0xffffff, if (3..73).contains(&x) && (5..35).contains(&y) { 0x405060 } else { 0xffffff }, "{x} {y}"); } }
    }
    #[test]
    fn neighbours_go_on_in_the_same_picture() {
        let spots = [0x0a0f2a, 0x39ff88, 0xb45cff];
        let (mut one, mut two) = (Canvas::new(200, 60), Canvas::new(120, 60));
        mist(&mut one, rect(0, 0, 200, 60), (0, 0), (200, 60), 0x0a0f2a, spots);
        mist(&mut two, rect(0, 0, 120, 60), (80, 0), (200, 60), 0x0a0f2a, spots);
        let (a, b) = (one.pixels().to_vec(), two.pixels());
        for y in 0..60 { for x in 0..120 { assert_eq!(a[y * 200 + x + 80], b[y * 120 + x]); } }
        assert!(a.iter().all(|p| crate::theme::luma(*p & 0xffffff) < 0.2));
        drop(true, true);
    }
    #[test]
    #[ignore]
    fn how_long_it_takes() {
        let (mut c, spots) = (Canvas::new(2560, 1400), [0x0a0f2a, 0x39ff88, 0xb45cff]);
        let ms = |n: u32, f: &mut dyn FnMut()| { let t = Instant::now(); for _ in 0..n { f(); } t.elapsed().as_secs_f32() * 1000.0 / n as f32 };
        let all = c.bounds();
        let made = ms(1, &mut || mist(&mut c, rect(0, 0, 1, 1), (0, 0), (2560, 1400), 0, spots));
        let glass = ms(50, &mut || mist(&mut c, all, (0, 0), (2560, 1400), 0, spots));
        let plain = ms(50, &mut || { c.fill(all, 0x0a0f2a); c.pixels(); });
        let mut q = Soft::new(322, 177, 0);
        println!("whole screen of 2560 x 1400: glass {glass:.2} ms, plain {plain:.2} ms; picture made {made:.2} ms, blurred {:.2} ms, {} KB", ms(20, &mut || q.blur(3)), q.px.len() * 12 / 1024);
    }
}
