use crate::gfx::lerp;
use crate::Rgb;
use std::sync::atomic::{AtomicPtr, Ordering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub bg: Rgb,
    pub panel: Rgb,
    pub raised: Rgb,
    pub hover: Rgb,
    pub line: Rgb,
    pub field: Rgb,
    pub sel: Rgb,
    pub text: Rgb,
    pub dim: Rgb,
    pub faint: Rgb,
    pub accent: Rgb,
    pub accent2: Rgb,
    pub up: Rgb,
    pub down: Rgb,
    pub warn: Rgb,
}
static FIRST: Theme = Theme {
    bg: 0x0b112c,
    panel: 0x171a45,
    raised: 0x272a5e,
    hover: 0x363a7c,
    line: 0x30346a,
    field: 0x0f1538,
    sel: 0x3f2c86,
    text: 0xeaedff,
    dim: 0xa2a8d8,
    faint: 0x60669e,
    accent: 0x39ff8f,
    accent2: 0xa66bff,
    up: 0x2bee8c,
    down: 0xff4272,
    warn: 0xffab3d,
};
static NOW: AtomicPtr<Theme> = AtomicPtr::new(&raw const FIRST as *mut Theme);

impl Theme {
    pub fn new(c: [Rgb; 15]) -> Theme {
        let [bg, panel, raised, hover, line, field, sel, text, dim, faint, accent, accent2, up, down, warn] = c;
        Theme { bg, panel, raised, hover, line, field, sel, text, dim, faint, accent, accent2, up, down, warn }
    }
    pub fn colors(&self) -> [Rgb; 15] {
        let t = self;
        [t.bg, t.panel, t.raised, t.hover, t.line, t.field, t.sel, t.text, t.dim, t.faint, t.accent, t.accent2, t.up, t.down, t.warn]
    }
    pub fn light(&self) -> bool {
        luma(self.panel) > 0.5
    }
}

#[derive(Clone, Copy)]
pub struct Now;
pub const THEME: Now = Now;
impl std::ops::Deref for Now {
    type Target = Theme;
    fn deref(&self) -> &Theme {
        unsafe { &*NOW.load(Ordering::Acquire) }
    }
}
pub fn set_theme(t: Theme) {
    if *THEME != t { NOW.store(Box::leak(Box::new(t)), Ordering::Release); }
}

pub fn luma(c: Rgb) -> f32 {
    ((c >> 16 & 255) as f32 * 0.299 + (c >> 8 & 255) as f32 * 0.587 + (c & 255) as f32 * 0.114) / 255.0
}
pub fn seen(c: Rgb, ground: Rgb) -> Rgb {
    let (a, b) = (luma(c), luma(ground));
    if (a - b).abs() >= 0.28 { return c; }
    let far = if b > 0.5 { 0 } else { 0xffffff };
    let need = if b > 0.5 { 1.0 - (b - 0.34).max(0.0) / a.max(0.01) } else { (b + 0.3 - a) / (1.0 - a).max(0.01) };
    lerp(c, far, need.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_stand_out_from_the_ground() {
        for (c, g) in [(0xffe066, 0xffffff), (0xd9e4f1, 0xf6f8fb), (0x101820, 0x0b112c), (0xffffff, 0xffffff), (0, 0)] { assert!((luma(seen(c, g)) - luma(g)).abs() > 0.27, "{c:06x} on {g:06x}: {:06x}", seen(c, g)); }
        assert_eq!((seen(0xffe066, 0x0b112c), seen(0x0f9d6a, 0xffffff)), (0xffe066, 0x0f9d6a));
    }
    #[test]
    fn a_new_theme_is_used_at_once() {
        let old = *THEME;
        assert_eq!((Theme::new(old.colors()), old.light()), (old, false));
        set_theme(Theme { bg: 1, ..old });
        assert_eq!(THEME.bg, 1);
        set_theme(old);
        assert_eq!(*THEME, old);
    }
}
