use crate::account;
use af_ui::sys::{self, Kind};
use af_ui::webview::{News, WebView};
use af_ui::{rect, Align, Canvas, Ev, Font, Hwnd, THEME};
use std::cell::Cell;
use std::rc::Rc;

const TITLE: &str = "Arcticfox Trading - Sign In";
const TURNSTILE: &str = "https://challenges.cloudflare.com";
const RUNTIME: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

struct Gate {
    w: Hwnd,
    url: String,
    view: WebView,
    text: &'static str,
    open: Rc<Cell<bool>>,
}

fn address(device: &str, name: &str) -> String {
    let name: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("{}/app?device_id={device}&device_name={name}", account::api())
}

pub fn pass() -> Result<Hwnd, ()> {
    if account::saved() || ["AF_PLAY", "AF_METER"].iter().any(|v| std::env::var_os(v).is_some()) { return Ok(0); }
    let w = sys::create(Kind::Main, TITLE, rect(100, 100, 480, 720), 0);
    let (s, a) = (sys::scale(w), sys::work_area(w));
    let (cw, ch) = sys::outer(w, (480.0 * s) as i32, (720.0 * s) as i32);
    let (cw, ch) = (cw.min(a.w), ch.min(a.h));
    sys::set_rect(w, rect(a.x + (a.w - cw) / 2, a.y + (a.h - ch) / 2, cw, ch));
    sys::show(w, sys::Show::Normal);
    let open = Rc::new(Cell::new(false));
    let url = address(&account::device(), &std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into()));
    let view = WebView::open(w, &url, TURNSTILE, &account::home().join("WebView2"));
    sys::timer(w, 1, 50);
    sys::run(Box::new(Gate { w, url, view, text: "Connecting to the Arcticfox server...", open: open.clone() }));
    if open.get() { Ok(w) } else { sys::destroy(w); Err(()) }
}

impl Gate {
    fn end(&self, open: bool) {
        self.open.set(open);
        sys::timer(self.w, 1, 0);
        self.view.close();
        sys::quit();
    }
    fn say(&mut self, t: &'static str) {
        self.text = t;
        sys::redraw(self.w);
    }
    fn look(&mut self) {
        for n in self.view.news() {
            match n {
                News::Shown => {}
                News::Message(t) => if account::enter(&t) { self.say("Signed in. Opening..."); return self.end(true); },
                News::Missing => {
                    self.say("The Microsoft Edge WebView2 Runtime is missing");
                    sys::ask(self.w, 1, TITLE, &format!("The sign-in page needs the Microsoft Edge WebView2 Runtime, which is not installed on this PC.\n\nIt is free: download the Evergreen Bootstrapper at\n{RUNTIME}\ninstall it, then start Arcticfox Trading again.\n\nOpen the download page now?"));
                }
                News::Unreachable => {
                    self.say("The Arcticfox server cannot be reached");
                    sys::ask(self.w, 2, TITLE, "The Arcticfox server cannot be reached, and the first start on this PC needs a sign-in. Check the internet connection.\n\nTry again? No closes the program.");
                }
                News::Broken(e) => {
                    self.say("The sign-in page could not open");
                    sys::ask(self.w, 3, TITLE, &format!("The sign-in page could not open: {e}\n\nTry again? No closes the program."));
                }
            }
        }
    }
}
impl sys::App for Gate {
    fn paint(&mut self, _: Hwnd, c: &mut Canvas) {
        let (w, h, s) = (c.w, c.h, sys::scale(self.w));
        c.fill(rect(0, 0, w, h), THEME.bg);
        c.text_in(rect(0, 0, w, h), self.text, Font { face: "Segoe UI", px: (15.0 * s) as i32, weight: 400 }, THEME.text, Align::Center);
    }
    fn event(&mut self, w: Hwnd, e: Ev) -> bool {
        if w != self.w { return false; }
        match e {
            Ev::Timer(_) => self.look(),
            Ev::Size(..) => self.view.fit(),
            Ev::Moved => self.view.moved(),
            Ev::Active(true) => self.view.focus(),
            Ev::Answer(1, yes) => { if yes { sys::shell("open", RUNTIME, ""); } self.end(false); }
            Ev::Answer(_, false) | Ev::Close | Ev::End => self.end(false),
            Ev::Answer(2, true) => { self.say("Connecting to the Arcticfox server..."); self.view.go(&self.url); }
            Ev::Answer(_, true) => {
                self.view.close();
                self.view = WebView::open(w, &self.url, TURNSTILE, &account::home().join("WebView2"));
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
#[test]
fn the_name_of_the_pc_is_safe_in_the_address() {
    assert!(address("0123", "MY PC&x=\u{e9}#").ends_with("/app?device_id=0123&device_name=MY%20PC%26x%3D%C3%A9%23"));
}
