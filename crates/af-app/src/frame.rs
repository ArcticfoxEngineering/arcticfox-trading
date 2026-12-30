use crate::{cmd, App};
use af_ui::sys::{self, Kind, Show};
use af_ui::ui::Mem;
use af_ui::{rect, Canvas, Ev, Hwnd, Ui, THEME};

pub const MENUS: [&str; 9] = ["Edit", "Chart", "Analysis", "Tools", "Trade", "Window", "CB", "CW", "Help"];

impl App {
    pub fn framed(&self, w: Hwnd) -> Option<u32> {
        self.charts.values().find(|c| c.frame != 0 && c.frame == w).map(|c| c.key)
    }
    pub fn detach(&mut self, key: u32) {
        let mdi = self.mdi;
        let menu = if self.charts.get(&key).is_some_and(|c| c.frame == 0) { self.build_menu(&MENUS) } else { 0 };
        let Some(c) = self.charts.get_mut(&key) else { return };
        sys::set_hit(c.win, None);
        let old = std::mem::take(&mut c.frame);
        c.detached = old == 0;
        if c.detached {
            let [x, y, w, h] = c.place;
            let r = if w > 100 && sys::on_screen(rect(x, y, w, h)) { rect(x, y, w, h) } else { let (x, y) = sys::to_screen(mdi, c.rect[0] + 40, c.rect[1] + 40); rect(x, y, c.rect[2].max(700), c.rect[3].max(450)) };
            (c.frame, c.menu) = (sys::create(Kind::Main, &c.title(), r, 0), menu);
            let shown = self.lead_menu || self.set.look == 1;
            sys::set_menu(c.frame, if shown { menu } else { 0 });
            sys::detach(c.win, Some(c.frame), rect(0, 0, 100, 100));
            sys::show(c.frame, Show::Normal);
            self.lay_frame(key);
        } else {
            let r = sys::normal_rect(old);
            c.place = [r.x, r.y, r.w, r.h];
            sys::detach(c.win, Some(mdi), rect(c.rect[0], c.rect[1], c.rect[2], c.rect[3]));
            self.keep_dlgs(old);
            let c = self.charts.get_mut(&key).unwrap();
            sys::destroy(old);
            (c.menu, c.top) = (0, false);
            self.outs.remove(&old);
        }
        self.layout();
        self.title();
        self.redraw(key);
    }
    pub fn lay_frame(&mut self, key: u32) {
        let Some(c) = self.charts.get(&key).filter(|c| c.frame != 0) else { return };
        let ((w, h), s) = (sys::client(c.frame), sys::scale(c.frame));
        let (top, left) = (if self.lead() { (crate::lead::BAR as f32 * s) as i32 } else { self.bars_h(s) }, self.bar_w(c.frame));
        sys::set_rect(c.win, rect(left, top, (w - left).max(10), (h - top - if c.credit { (crate::dlg::CREDIT as f32 * s) as i32 } else { 0 }).max(10)));
        sys::redraw(c.frame);
    }
    pub fn paint_frame(&mut self, key: u32, c: &mut Canvas) {
        let w = self.charts[&key].frame;
        let mut mem = self.outs.remove(&w).unwrap_or_default();
        let mut u = Ui::new(c, &mut mem, w);
        let mut a = u.c.bounds();
        u.fill(a, THEME.bg);
        self.only = Some(key);
        let lead = self.lead();
        let run = if lead { self.paint_lead(&mut u, &mut a, Some(key)) } else { self.paint_bars(&mut u, &mut a) };
        let bar = a.left(self.bar_w(w));
        self.run_bar(&mut u, bar);
        self.only = None;
        if self.charts[&key].credit {
            let st = a.bottom(u.px(crate::dlg::CREDIT));
            crate::dlg::credit(&mut u, st);
        }
        u.finish();
        self.outs.insert(w, mem);
        if lead { self.go_lead(run); } else if run > 0 { sys::post(w, Ev::Cmd(run)); }
    }
    pub fn frame_event(&mut self, key: u32, w: Hwnd, e: Ev) -> bool {
        let first = |a: &mut App| if a.active() != Some(key) { a.activate(key); };
        match e {
            Ev::Cmd(id) => { first(self); self.cmd(id); }
            Ev::MenuInit(m) => { first(self); self.menu_init(m); }
            Ev::Size(..) => self.lay_frame(key),
            Ev::Close => self.detach(key),
            Ev::Active(true) => { first(self); if let Some(c) = self.charts.get(&key) { sys::focus(c.win); } }
            Ev::Key(vk, m) => return self.key(vk, m),
            Ev::Files(tag, v) => self.files(tag, v),
            Ev::Answer(tag, yes) => self.answer(tag, yes),
            Ev::Frame | Ev::Timer(_) | Ev::Gone | Ev::Moved | Ev::Active(false) => {}
            e => if self.outs.entry(w).or_insert_with(Mem::default).feed(&e) { sys::redraw(w); },
        }
        true
    }
    pub fn home(&self) -> Hwnd {
        self.active().and_then(|k| self.charts.get(&k)).map(|c| c.frame).filter(|f| *f != 0 && sys::foreground() == *f).unwrap_or(self.main)
    }
    pub fn keep_dlgs(&self, frame: Hwnd) {
        if frame != 0 { for w in self.dlgs.keys() { sys::hand_over(*w, frame, self.main); } }
    }
    pub fn frame_menus(&mut self) {
        let all: Vec<u32> = self.charts.values().filter(|c| c.frame != 0).map(|c| c.key).collect();
        for k in all {
            let m = self.build_menu(&MENUS);
            let c = self.charts.get_mut(&k).unwrap();
            let old = std::mem::replace(&mut c.menu, m);
            if sys::has_menu(c.frame) { sys::set_menu(c.frame, m); }
            sys::menu_free(old);
        }
    }
    pub fn cw_menu(&self, m: sys::Hmenu) -> bool {
        let of = |bar: sys::Hmenu, names: &[&str]| sys::menu_popups(bar).iter().position(|x| *x == m).is_some_and(|i| names.get(i) == Some(&"CW"));
        of(self.menu, &cmd::items_top()) || self.charts.values().any(|c| c.menu != 0 && of(c.menu, &MENUS))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_menus_exist_in_this_order() {
        let all = crate::cmd::items_top();
        let at: Vec<usize> = super::MENUS.iter().map(|m| all.iter().position(|x| x.replace('&', "") == *m).unwrap_or_else(|| panic!("no menu {m} in {all:?}"))).collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]));
    }
}
