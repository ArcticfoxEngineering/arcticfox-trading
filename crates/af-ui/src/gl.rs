use crate::gfx::{rect, wide, Align, Canvas, Font, Rect, Rgb};
use crate::sys::Hwnd;
use std::collections::HashMap;
use std::ffi::{c_void, CStr};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{GetDC, ReleaseDC, ValidateRect, HDC};
use windows_sys::Win32::Graphics::OpenGL::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[repr(C)]
#[derive(Clone, Copy)]
struct V {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    c: [u8; 4],
    k: f32,
}

macro_rules! fns {
    ($($n:ident($($t:ty),*) $(-> $r:ty)? = $s:literal;)*) => {
        #[derive(Clone, Copy)]
        struct Fns { $($n: unsafe extern "system" fn($($t),*) $(-> $r)?,)* }
        unsafe fn load() -> Option<Fns> {
            Some(Fns { $($n: { let p = wglGetProcAddress(concat!($s, "\0").as_ptr())?; std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn($($t),*) $(-> $r)?>(p) },)* })
        }
    };
}
fns! {
    create_shader(u32) -> u32 = "glCreateShader";
    source(u32, i32, *const *const u8, *const i32) = "glShaderSource";
    compile(u32) = "glCompileShader";
    shader_iv(u32, u32, *mut i32) = "glGetShaderiv";
    create_program() -> u32 = "glCreateProgram";
    attach(u32, u32) = "glAttachShader";
    bind_attrib(u32, u32, *const u8) = "glBindAttribLocation";
    link(u32) = "glLinkProgram";
    program_iv(u32, u32, *mut i32) = "glGetProgramiv";
    use_program(u32) = "glUseProgram";
    location(u32, *const u8) -> i32 = "glGetUniformLocation";
    uniform1i(i32, i32) = "glUniform1i";
    uniform4f(i32, f32, f32, f32, f32) = "glUniform4f";
    active(u32) = "glActiveTexture";
    gen_buffers(i32, *mut u32) = "glGenBuffers";
    bind_buffer(u32, u32) = "glBindBuffer";
    buffer_data(u32, isize, *const c_void, u32) = "glBufferData";
    buffer_part(u32, isize, isize, *const c_void) = "glBufferSubData";
    attrib(u32, i32, u32, u8, i32, *const c_void) = "glVertexAttribPointer";
    enable(u32) = "glEnableVertexAttribArray";
}

const VERT: &str = "#version 120
attribute vec2 pos; attribute vec2 tex; attribute vec4 color; attribute float kind;
uniform vec4 view; varying vec2 uv; varying vec4 col; varying float k;
void main() { gl_Position = vec4(pos.x * view.x - 1.0, 1.0 - pos.y * view.y, 0.0, 1.0); uv = tex; col = color; k = kind; }\0";
const FRAG: &str = "#version 120
uniform sampler2D atlas; uniform sampler2D map; uniform sampler2D palette;
uniform vec4 size; uniform vec4 cut; uniform vec4 buy; uniform vec4 sell;
varying vec2 uv; varying vec4 col; varying float k;
void main() {
    if (k < 0.5) gl_FragColor = col;
    else if (k < 1.5) gl_FragColor = vec4(col.rgb, col.a * texture2D(atlas, uv).a);
    else if (k < 2.5) gl_FragColor = vec4(col.rgb, col.a * clamp(uv.y + 0.5 - abs(uv.x), 0.0, 1.0));
    else if (k < 3.5) {
        // rows and columns keep sharp edges when they are large and melt into each other when they are small
        vec2 p = uv - 0.5;
        vec2 i = floor(p);
        vec2 f = clamp((p - i - 0.5) / clamp(fwidth(uv), 0.0001, 1.0) + 0.5, 0.0, 1.0);
        float q = texture2D(map, (i + 0.5 + f) / size.xy).r;
        // little is still more than nothing
        float t = q > 0.0 ? clamp((q - cut.x) / (cut.y - cut.x), 0.03, 1.0) : 0.0;
        vec3 c = texture2D(palette, vec2((pow(t, cut.z) * 255.0 + 0.5) / 256.0, 0.5)).rgb;
        gl_FragColor = vec4(c, col.a);
    } else if (k > 5.5) {
        float r = length(uv);
        float f = fwidth(r);
        float a = clamp((1.0 - r) / f + 0.5, 0.0, 1.0);
        if (k > 6.001) a *= clamp((r - k + 6.0) / f + 0.5, 0.0, 1.0);
        gl_FragColor = vec4(col.rgb, col.a * a);
    } else {
        float r = length(uv);
        float a = clamp((1.0 - r) / fwidth(r) + 0.5, 0.0, 1.0);
        float turn = atan(-uv.x, uv.y) / 6.2831853 + 0.5;
        vec3 c = turn < (k - 4.0) * 1.001 ? buy.rgb : sell.rgb;
        // a ball lit from the upper left
        float l = max(dot(vec3(uv, sqrt(max(0.0, 1.0 - r * r))), vec3(-0.45, -0.55, 0.70)), 0.0);
        gl_FragColor = vec4(c * (0.40 + 0.75 * l) + vec3(0.5) * pow(l, 20.0), a * col.a);
    }
}\0";

const ATLAS: i32 = 1024;
#[derive(Clone, Copy)]
struct Glyph {
    uv: [f32; 4],
    w: f32,
    h: f32,
    adv: f32,
}

pub struct Gl {
    pub win: Hwnd,
    pub taken: Vec<Rect>,
    pub fixed: Vec<Rect>,
    pub panels: Vec<Rect>,
    pub old: Vec<Rect>,
    pub late: Vec<(Rect, String, Font, Rgb, f32)>,
    dc: HDC,
    rc: HGLRC,
    f: Fns,
    tex: [u32; 3],
    loc: [i32; 5],
    q: Vec<V>,
    limits: Vec<(usize, Rect)>,
    room: usize,
    fonts: Vec<(Font, Vec<Option<Glyph>>, HashMap<char, Glyph>)>,
    font: usize,
    ink: Canvas,
    pen: (i32, i32, i32),
    pub w: i32,
    pub h: i32,
    clip: Rect,
    size: (i32, i32),
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => { ValidateRect(h, null()); 0 }
        _ => DefWindowProcW(h, m, w, l),
    }
}

impl Gl {
    pub fn new(parent: Hwnd) -> Option<Gl> {
        static CLASS: std::sync::Once = std::sync::Once::new();
        let name = wide("ArcticfoxPicture");
        unsafe {
            CLASS.call_once(|| {
                RegisterClassW(&WNDCLASSW { style: CS_OWNDC, lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: name.as_ptr(), ..std::mem::zeroed() });
            });
            let win = CreateWindowExW(0, name.as_ptr(), null(), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 0, 0, 16, 16, parent as HWND, null_mut(), GetModuleHandleW(null()), null());
            if win.is_null() { return None; }
            let dc = GetDC(win);
            let p = PIXELFORMATDESCRIPTOR { nSize: std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u16, nVersion: 1, dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER, iPixelType: PFD_TYPE_RGBA, cColorBits: 24, ..std::mem::zeroed() };
            let k = ChoosePixelFormat(dc, &p);
            let rc = if k != 0 && SetPixelFormat(dc, k, &p) != 0 { wglCreateContext(dc) } else { null_mut() };
            let none = || { wglMakeCurrent(null_mut(), null_mut()); if !rc.is_null() { wglDeleteContext(rc); } ReleaseDC(win, dc); DestroyWindow(win); None };
            if rc.is_null() || wglMakeCurrent(dc, rc) == 0 { return none(); }
            let r = glGetString(GL_RENDERER);
            if r.is_null() || CStr::from_ptr(r as *const _).to_bytes().starts_with(b"GDI Generic") { return none(); }
            let Some(f) = load() else { return none() };
            if let Some(s) = wglGetProcAddress(c"wglSwapIntervalEXT".as_ptr() as *const u8) { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32) -> i32>(s)(0); }
            let prog = (f.create_program)();
            for (ty, src) in [(0x8B31, VERT), (0x8B30, FRAG)] {
                let (s, mut ok) = ((f.create_shader)(ty), 0);
                (f.source)(s, 1, &src.as_ptr(), null());
                (f.compile)(s);
                (f.shader_iv)(s, 0x8B81, &mut ok);
                if ok == 0 { return none(); }
                (f.attach)(prog, s);
            }
            for (i, n) in [c"pos", c"tex", c"color", c"kind"].iter().enumerate() { (f.bind_attrib)(prog, i as u32, n.as_ptr() as *const u8); }
            (f.link)(prog);
            let mut ok = 0;
            (f.program_iv)(prog, 0x8B82, &mut ok);
            if ok == 0 { return none(); }
            (f.use_program)(prog);
            let at = |n: &CStr| (f.location)(prog, n.as_ptr() as *const u8);
            for (i, n) in [c"atlas", c"map", c"palette"].iter().enumerate() { (f.uniform1i)(at(n), i as i32); }
            let loc = [at(c"view"), at(c"size"), at(c"cut"), at(c"buy"), at(c"sell")];
            let mut buf = 0;
            (f.gen_buffers)(1, &mut buf);
            (f.bind_buffer)(0x8892, buf);
            let st = std::mem::size_of::<V>() as i32;
            for (i, n, ty, norm, off) in [(0, 2, GL_FLOAT, 0, 0), (1, 2, GL_FLOAT, 0, 8), (2, 4, GL_UNSIGNED_BYTE, 1, 16), (3, 1, GL_FLOAT, 0, 20)] {
                (f.attrib)(i, n, ty, norm, st, off as *const c_void);
                (f.enable)(i);
            }
            let mut tex = [0u32; 3];
            glGenTextures(3, tex.as_mut_ptr());
            for (i, (min, wrap_s, wrap_t)) in [(GL_NEAREST, GL_CLAMP, GL_CLAMP), (GL_LINEAR, 0x812F, GL_REPEAT), (GL_LINEAR, 0x812F, 0x812F)].into_iter().enumerate() {
                (f.active)(0x84C0 + i as u32);
                glBindTexture(GL_TEXTURE_2D, tex[i]);
                for (p, v) in [(GL_TEXTURE_MIN_FILTER, min), (GL_TEXTURE_MAG_FILTER, min), (GL_TEXTURE_WRAP_S, wrap_s), (GL_TEXTURE_WRAP_T, wrap_t)] { glTexParameteri(GL_TEXTURE_2D, p, v as i32); }
            }
            glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glEnable(GL_SCISSOR_TEST);
            let mut g = Gl { win: win as Hwnd, taken: vec![], fixed: vec![], panels: vec![], old: vec![], late: vec![], dc, rc, f, tex, loc, q: vec![], limits: vec![], room: 0, fonts: vec![], font: 0, ink: Canvas::new(ATLAS, 128), pen: (0, 0, 0), w: 16, h: 16, clip: rect(0, 0, 16, 16), size: (0, 0) };
            g.new_atlas();
            Some(g)
        }
    }
    fn on(&self, unit: u32) {
        unsafe { (self.f.active)(0x84C0 + unit); glBindTexture(GL_TEXTURE_2D, self.tex[unit as usize]); }
    }
    fn new_atlas(&mut self) {
        self.fonts.clear();
        self.pen = (0, 0, 0);
        self.on(0);
        let z = vec![0u8; (ATLAS * ATLAS) as usize];
        unsafe { glTexImage2D(GL_TEXTURE_2D, 0, 0x803C, ATLAS, ATLAS, 0, GL_ALPHA, GL_UNSIGNED_BYTE, z.as_ptr() as *const _) };
    }

    pub fn begin(&mut self, r: Rect, back: Rgb) {
        self.old = std::mem::take(&mut self.panels);
        self.taken = std::mem::take(&mut self.fixed);
        self.taken.extend(&self.old);
        unsafe {
            if (r.w, r.h) != (self.w, self.h) || crate::sys::get_rect(self.win) != r { SetWindowPos(self.win as HWND, null_mut(), r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE); }
            (self.w, self.h) = (r.w.max(1), r.h.max(1));
            wglMakeCurrent(self.dc, self.rc);
            glViewport(0, 0, self.w, self.h);
            (self.f.uniform4f)(self.loc[0], 2.0 / self.w as f32, 2.0 / self.h as f32, 0.0, 0.0);
            self.clip = rect(0, 0, self.w, self.h);
            glScissor(0, 0, self.w, self.h);
            let c = |s: u32| (back >> s & 255) as f32 / 255.0;
            glClearColor(c(16), c(8), c(0), 1.0);
            glClear(GL_COLOR_BUFFER_BIT);
        }
        self.q.clear();
        self.limits.clear();
        self.limits.push((0, self.clip));
    }
    fn flush(&mut self) {
        if self.q.is_empty() { return; }
        let n = std::mem::size_of_val(&self.q[..]);
        if n > self.room { self.room = n.next_power_of_two().max(1 << 18); }
        unsafe {
            (self.f.buffer_data)(0x8892, self.room as isize, null(), 0x88E0);
            (self.f.buffer_part)(0x8892, 0, n as isize, self.q.as_ptr() as *const _);
            for (k, (a, r)) in self.limits.iter().enumerate() {
                let b = self.limits.get(k + 1).map_or(self.q.len(), |x| x.0);
                if b == *a { continue; }
                glScissor(r.x, self.h - r.b(), r.w, r.h);
                glDrawArrays(GL_QUADS, *a as i32, (b - a) as i32);
            }
        }
        self.q.clear();
        self.limits.clear();
        self.limits.push((0, self.clip));
    }
    pub fn end(&mut self) {
        self.flush();
        unsafe { SwapBuffers(self.dc) };
    }
    pub fn clip(&mut self, r: Rect) -> Rect {
        let r = r.and(rect(0, 0, self.w, self.h));
        let r = rect(r.x, r.y, r.w.max(0), r.h.max(0));
        match self.limits.last_mut() { Some(l) if l.0 == self.q.len() => l.1 = r, _ => self.limits.push((self.q.len(), r)) }
        std::mem::replace(&mut self.clip, r)
    }
    pub fn read(&mut self) -> Canvas {
        self.flush();
        let mut c = Canvas::new(self.w, self.h);
        let (w, h) = (self.w as usize, self.h as usize);
        let mut b = vec![0u32; w * h];
        unsafe { glReadPixels(0, 0, self.w, self.h, 0x80E1, GL_UNSIGNED_BYTE, b.as_mut_ptr() as *mut _) };
        let p = c.pixels();
        for y in 0..h { for x in 0..w { p[y * w + x] = b[(h - 1 - y) * w + x] & 0xffffff; } }
        c
    }

    fn quad(&mut self, p: [(f32, f32); 4], uv: [(f32, f32); 4], c: Rgb, a: f32, k: f32) {
        if c == crate::NONE { return; }
        let c = [(c >> 16) as u8, (c >> 8) as u8, c as u8, (a.clamp(0.0, 1.0) * 255.0) as u8];
        for i in 0..4 { self.q.push(V { x: p[i].0, y: p[i].1, u: uv[i].0, v: uv[i].1, c, k }); }
        if self.q.len() >= 200_000 { self.flush(); }
    }
    #[allow(clippy::too_many_arguments)]
    fn boxed(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], c: Rgb, a: f32, k: f32) {
        self.quad([(x, y), (x + w, y), (x + w, y + h), (x, y + h)], [(uv[0], uv[1]), (uv[2], uv[1]), (uv[2], uv[3]), (uv[0], uv[3])], c, a, k);
    }
    pub fn fill(&mut self, r: Rect, c: Rgb, a: f32) {
        self.area(r.x as f32, r.y as f32, r.w as f32, r.h as f32, c, a);
    }
    pub fn area(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        self.boxed(x, y, w, h, [0.0; 4], c, a, 0.0);
    }
    pub fn blend(&mut self, r: Rect, c0: (Rgb, f32), c1: (Rgb, f32)) {
        if c0.0 == crate::NONE || c1.0 == crate::NONE { return; }
        self.fill(r, c0.0, c0.1);
        let n = self.q.len();
        if n < 4 { return; }
        for i in [n - 3, n - 2] { self.q[i].c = [(c1.0 >> 16) as u8, (c1.0 >> 8) as u8, c1.0 as u8, (c1.1 * 255.0) as u8]; }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb, a: f32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let l = (dx * dx + dy * dy).sqrt();
        if !(l > 1e-3) || !l.is_finite() { return; }
        let h = w * 0.5;
        let d = h + 1.0;
        let (nx, ny) = (-dy / l * d, dx / l * d);
        self.quad([(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)], [(d, h), (d, h), (-d, h), (-d, h)], c, a, 2.0);
    }
    pub fn frame(&mut self, r: Rect, c: Rgb, a: f32) {
        for q in [rect(r.x, r.y, r.w, 1), rect(r.x, r.b() - 1, r.w, 1), rect(r.x, r.y + 1, 1, r.h - 2), rect(r.r() - 1, r.y + 1, 1, r.h - 2)] { self.fill(q, c, a); }
    }
    pub fn dot(&mut self, x: f32, y: f32, r: f32, share: f32, a: f32) {
        let (d, e) = (r + 1.0, (r + 1.0) / r.max(0.1));
        self.boxed(x - d, y - d, 2.0 * d, 2.0 * d, [-e, -e, e, e], 0, a, 4.0 + share.clamp(0.0, 0.9985));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn disc(&mut self, x: f32, y: f32, r: f32, th: f32, c: Rgb, a: f32) {
        let (d, e) = (r + 1.0, (r + 1.0) / r.max(0.1));
        let hole = if th > 0.0 && th < r { (1.0 - th / r).clamp(0.002, 0.998) } else { 0.0 };
        self.boxed(x - d, y - d, 2.0 * d, 2.0 * d, [-e, -e, e, e], c, a, 6.0 + hole);
    }
    pub fn poly(&mut self, p: &[(f32, f32)], c: Rgb, a: f32) {
        let q = match *p { [a, b, c] => [a, b, c, c], [a, b, c, d, ..] => [a, b, c, d], _ => return };
        self.quad(q, [(0.0, 0.0); 4], c, a, 0.0);
        for k in 0..p.len().min(4) { let (s, e) = (p[k], p[(k + 1) % p.len().min(4)]); self.line(s.0, s.1, e.0, e.1, 0.8, c, a * 0.6); }
    }
    pub fn fan(&mut self, p: &[(f32, f32)], c: Rgb, a: f32) {
        for i in 1..p.len().saturating_sub(1) { self.quad([p[0], p[i], p[i + 1], p[i + 1]], [(0.0, 0.0); 4], c, a, 0.0); }
    }
    pub fn dot_colors(&mut self, buy: Rgb, sell: Rgb) {
        for (l, c) in [(self.loc[3], buy), (self.loc[4], sell)] { let p = |s: u32| (c >> s & 255) as f32 / 255.0; unsafe { (self.f.uniform4f)(l, p(16), p(8), p(0), 1.0) }; }
    }

    fn glyph(&mut self, f: Font, ch: char) -> Glyph {
        if self.fonts.get(self.font).is_none_or(|x| x.0 != f) {
            self.font = self.fonts.iter().position(|x| x.0 == f).unwrap_or_else(|| { self.fonts.push((f, vec![None; 128], HashMap::new())); self.fonts.len() - 1 });
        }
        let (n, o) = (ch as usize, &self.fonts[self.font]);
        if let Some(g) = if n < 128 { o.1[n] } else { o.2.get(&ch).copied() } { return g; }
        let s = ch.to_string();
        let (adv, h) = (self.ink.text_w(&s, f), self.ink.text_h(f).min(128));
        let w = (adv + 4).min(ATLAS);
        if self.pen.0 + w > ATLAS { self.pen = (0, self.pen.1 + self.pen.2 + 1, 0); }
        if self.pen.1 + h > ATLAS {
            self.flush();
            self.new_atlas();
            self.font = 0;
            self.fonts.push((f, vec![None; 128], HashMap::new()));
        }
        self.ink.fill(rect(0, 0, w, h), 0);
        self.ink.text(2, 0, &s, f, 0xffffff);
        let stride = self.ink.w as usize;
        let p = self.ink.pixels();
        let b: Vec<u8> = (0..h as usize).flat_map(|y| p[y * stride..y * stride + w as usize].iter().map(|c| (((c >> 16 & 255) + (c >> 8 & 255) + (c & 255)) / 3) as u8)).collect();
        self.on(0);
        unsafe { glTexSubImage2D(GL_TEXTURE_2D, 0, self.pen.0, self.pen.1, w, h, GL_ALPHA, GL_UNSIGNED_BYTE, b.as_ptr() as *const _) };
        let z = ATLAS as f32;
        let (x, y) = (self.pen.0 as f32, self.pen.1 as f32);
        let g = Glyph { uv: [x / z, y / z, (x + w as f32) / z, (y + h as f32) / z], w: w as f32, h: h as f32, adv: adv as f32 };
        let o = &mut self.fonts[self.font];
        if n < 128 { o.1[n] = Some(g); } else { o.2.insert(ch, g); }
        self.pen = (self.pen.0 + w + 1, self.pen.1, self.pen.2.max(h));
        g
    }
    pub fn text_w(&mut self, s: &str, f: Font) -> i32 {
        s.chars().map(|c| self.glyph(f, c).adv).sum::<f32>() as i32
    }
    pub fn text_h(&mut self, f: Font) -> i32 {
        self.ink.text_h(f)
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, f: Font, c: Rgb) -> i32 {
        let mut px = x as f32;
        for ch in s.chars() {
            let g = self.glyph(f, ch);
            if ch != ' ' { self.boxed(px - 2.0, y as f32, g.w, g.h, g.uv, c, 1.0, 1.0); }
            px += g.adv;
        }
        px as i32 - x
    }
    pub fn texts(&mut self) {
        for (r, t, f, c, a) in std::mem::take(&mut self.late) {
            self.fill(r, 0x0b1118, a);
            self.text_in(r, &t, f, c, Align::Center);
        }
    }
    pub fn text_in(&mut self, r: Rect, s: &str, f: Font, c: Rgb, al: Align) {
        let (w, h) = (self.text_w(s, f), self.text_h(f));
        let x = match al { Align::Left => r.x, Align::Center => r.x + (r.w - w) / 2, Align::Right => r.r() - w };
        self.text(x, r.y + (r.h - h) / 2, s, f, c);
    }

    pub fn map_size(&mut self, rows: usize, cols: usize) {
        self.size = (rows as i32, cols as i32);
        self.on(1);
        unsafe {
            glTexImage2D(GL_TEXTURE_2D, 0, 0x8818, rows as i32, cols as i32, 0, GL_LUMINANCE, GL_FLOAT, null());
            (self.f.uniform4f)(self.loc[1], rows as f32, cols as f32, 0.0, 0.0);
        }
    }
    pub fn map_cols(&mut self, at: usize, v: &[f32]) {
        let n = v.len() as i32 / self.size.0.max(1);
        assert!(at as i32 + n <= self.size.1 && n * self.size.0 == v.len() as i32, "columns outside the table");
        self.on(1);
        unsafe { glTexSubImage2D(GL_TEXTURE_2D, 0, 0, at as i32, self.size.0, n, GL_LUMINANCE, GL_FLOAT, v.as_ptr() as *const _) };
    }
    pub fn palette(&mut self, p: &[Rgb; 256]) {
        let b: Vec<u8> = p.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect();
        self.on(2);
        unsafe { glTexImage2D(GL_TEXTURE_2D, 0, 0x8058, 256, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, b.as_ptr() as *const _) };
    }
    pub fn cut(&mut self, low: f32, high: f32, bend: f32) {
        unsafe { (self.f.uniform4f)(self.loc[2], low, high.max(low + 1e-3), bend, 0.0) };
    }
    #[allow(clippy::too_many_arguments)]
    pub fn map(&mut self, x: f32, y: f32, w: f32, h: f32, c0: f32, c1: f32, r0: f32, r1: f32, a: f32) {
        self.quad([(x, y), (x + w, y), (x + w, y + h), (x, y + h)], [(r1, c0), (r1, c1), (r0, c1), (r0, c0)], 0, a, 3.0);
    }
}

impl Drop for Gl {
    fn drop(&mut self) {
        unsafe {
            wglMakeCurrent(null_mut(), null_mut());
            wglDeleteContext(self.rc);
            ReleaseDC(self.win as HWND, self.dc);
            DestroyWindow(self.win as HWND);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_dots_and_text_reach_the_picture() {
        crate::sys::init();
        let main = crate::sys::create(crate::sys::Kind::Dialog, "", rect(0, 0, 300, 200), 0);
        let Some(mut g) = Gl::new(main) else { return };
        let ramp: [Rgb; 256] = std::array::from_fn(|i| (i as u32) << 8);
        g.palette(&ramp);
        g.map_size(4, 8);
        let v: Vec<f32> = (0..32).map(|i| if i % 4 == 2 { 100.0 } else { 0.0 }).collect();
        g.map_cols(0, &v);
        g.begin(rect(0, 0, 200, 100), 0x000040);
        g.dot_colors(0x00ff00, 0xff0000);
        g.cut(0.0, 100.0, 1.0);
        g.map(0.0, 0.0, 80.0, 40.0, 0.0, 8.0, 0.0, 4.0, 1.0);
        g.dot(150.0, 50.0, 20.0, 1.0, 1.0);
        let w = g.text(100, 0, "88", Font { face: "Segoe UI", px: 20, weight: 700 }, 0xffffff);
        g.disc(30.0, 80.0, 12.0, 3.0, 0xff00ff, 1.0);
        g.poly(&[(60.0, 90.0), (80.0, 90.0), (70.0, 70.0)], 0xffff00, 1.0);
        let old = g.clip(rect(0, 60, 10, 10));
        g.fill(rect(0, 0, 200, 100), 0x123456, 1.0);
        g.clip(old);
        let mut c = g.read();
        let p = c.pixels();
        let at = |x: usize, y: usize| p[y * 200 + x];
        assert_eq!((at(40, 5), at(40, 15), at(40, 25), at(5, 65), at(5, 75)), (0, 0x00ff00, 0, 0x123456, 0x000040));
        assert!(at(150, 50) >> 8 & 255 > 100 && at(150, 50) >> 16 & 255 < 140);
        assert_eq!((at(30, 80), at(30, 69), at(70, 85)), (0x000040, 0xff00ff, 0xffff00));
        assert!(w > 10 && (0..20).any(|y| (100..100 + w as usize).any(|x| at(x, y) & 255 > 200)));
        g.end();
        drop(g);
        crate::sys::destroy(main);
    }
}
