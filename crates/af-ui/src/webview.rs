use crate::gfx::wide;
use crate::sys::{client, Hwnd};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, Result, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

#[derive(Debug, PartialEq)]
pub enum News {
    Shown,
    Unreachable,
    Missing,
    Broken(String),
    Message(String),
}
#[derive(Default)]
struct State {
    controller: Option<ICoreWebView2Controller>,
    news: Vec<News>,
    closed: bool,
}
type Shared = Rc<RefCell<State>>;
pub struct WebView {
    w: Hwnd,
    s: Shared,
}

pub fn origin(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    Some(&url[..scheme.len() + 3 + rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len())])
}
fn own(url: &str, home: &str) -> bool {
    origin(url) == Some(home)
}
fn text(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> Result<String> {
    let mut p = PWSTR::null();
    f(&mut p)?;
    Ok(take_pwstr(p))
}
fn tell(s: &Shared, n: News) {
    s.borrow_mut().news.push(n);
}

impl WebView {
    pub fn open(w: Hwnd, url: &str, frames: &str, data: &Path) -> WebView {
        let v = WebView { w, s: Shared::default() };
        let mut version = PWSTR::null();
        let there = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version).is_ok() && !version.is_null()
        };
        take_pwstr(version);
        if !there {
            tell(&v.s, News::Missing);
            return v;
        }
        let (s, url, frames) = (v.s.clone(), url.to_string(), frames.to_string());
        let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |code, env| {
            let made = code.and_then(|_| env.ok_or_else(|| E_POINTER.into())).and_then(|env| {
                let s = s.clone();
                let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |code, c| {
                    let made = code.and_then(|_| c.ok_or_else(|| E_POINTER.into())).and_then(|c| unsafe { begin(w, &s, c, &url, &frames) });
                    if let Err(e) = made { tell(&s, News::Broken(e.message())); }
                    Ok(())
                }));
                unsafe { env.CreateCoreWebView2Controller(HWND(w as _), &done) }
            });
            if let Err(e) = made { tell(&s, News::Broken(e.message())); }
            Ok(())
        }));
        let dir = wide(&data.to_string_lossy());
        if let Err(e) = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), PCWSTR(dir.as_ptr()), None::<&ICoreWebView2EnvironmentOptions>, &done) } { tell(&v.s, News::Broken(e.message())); }
        v
    }
    pub fn news(&self) -> Vec<News> {
        std::mem::take(&mut self.s.borrow_mut().news)
    }
    fn controller(&self) -> Option<ICoreWebView2Controller> {
        self.s.borrow().controller.clone()
    }
    pub fn go(&self, url: &str) {
        let Some(c) = self.controller() else { return };
        let gone = unsafe { c.CoreWebView2().and_then(|v| v.Navigate(PCWSTR(wide(url).as_ptr()))) };
        if gone.is_err() { tell(&self.s, News::Unreachable); }
    }
    pub fn fit(&self) {
        if let Some(c) = self.controller() { let _ = unsafe { c.SetBounds(area(self.w)) }; }
    }
    pub fn moved(&self) {
        if let Some(c) = self.controller() { let _ = unsafe { c.NotifyParentWindowPositionChanged() }; }
    }
    pub fn focus(&self) {
        if let Some(c) = self.controller() { let _ = unsafe { c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) }; }
    }
    pub fn close(&self) {
        let c = { let mut s = self.s.borrow_mut(); s.closed = true; s.controller.take() };
        if let Some(c) = c { let _ = unsafe { c.Close() }; }
    }
}
fn area(w: Hwnd) -> RECT {
    let (right, bottom) = client(w);
    RECT { left: 0, top: 0, right, bottom }
}

unsafe fn begin(w: Hwnd, s: &Shared, c: ICoreWebView2Controller, url: &str, frames: &str) -> Result<()> {
    if s.borrow().closed { return c.Close(); }
    s.borrow_mut().controller = Some(c.clone());
    c.SetIsVisible(false)?;
    c.SetBounds(area(w))?;
    let v = c.CoreWebView2()?;
    let set = v.Settings()?;
    set.SetAreDevToolsEnabled(false)?;
    set.SetAreDefaultContextMenusEnabled(false)?;
    set.SetIsStatusBarEnabled(false)?;
    set.SetAreHostObjectsAllowed(false)?;
    let home = origin(url).unwrap_or_default().to_string();
    let mut token = 0;

    let only = home.clone();
    v.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        if !own(&text(|p| a.Uri(p))?, &only) { a.SetCancel(true)?; }
        Ok(())
    })), &mut token)?;
    let (only, frames) = (home.clone(), frames.to_string());
    v.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        let u = text(|p| a.Uri(p))?;
        if !(own(&u, &only) || own(&u, &frames) || u == "about:blank" || u == "about:srcdoc") { a.SetCancel(true)?; }
        Ok(())
    })), &mut token)?;
    v.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, a| match a { Some(a) => a.SetHandled(true), None => Ok(()) })), &mut token)?;
    let (own_s, only) = (s.clone(), home.clone());
    v.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        if own(&text(|p| a.Source(p))?, &only) { tell(&own_s, News::Message(text(|p| a.WebMessageAsJson(p))?)); }
        Ok(())
    })), &mut token)?;
    let own_s = s.clone();
    v.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, a| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(a) = a { a.ProcessFailedKind(&mut kind)?; }
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED { tell(&own_s, News::Broken("The browser part ended unexpectedly".into())); }
        Ok(())
    })), &mut token)?;
    let (own_s, own_c) = (s.clone(), c.clone());
    v.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        let (mut good, mut why, mut code) = (BOOL(0), COREWEBVIEW2_WEB_ERROR_STATUS::default(), 0);
        a.IsSuccess(&mut good)?;
        a.WebErrorStatus(&mut why)?;
        if why == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED { return Ok(()); }
        if let Ok(b) = a.cast::<ICoreWebView2NavigationCompletedEventArgs2>() { b.HttpStatusCode(&mut code)?; }
        let good = good.as_bool() && code < 400;
        own_c.SetIsVisible(good)?;
        tell(&own_s, if good { News::Shown } else { News::Unreachable });
        if good { own_c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?; }
        Ok(())
    })), &mut token)?;
    v.Navigate(PCWSTR(wide(url).as_ptr()))
}

#[cfg(test)]
#[test]
fn only_the_same_scheme_host_and_port_are_the_same_place() {
    let home = "https://api.arcticfox.engineer";
    for u in ["https://api.arcticfox.engineer", "https://api.arcticfox.engineer/app?device_id=1", "https://api.arcticfox.engineer#x"] { assert!(own(u, home), "{u}"); }
    for u in ["http://api.arcticfox.engineer/app", "https://api.arcticfox.engineer.evil.test/", "https://api.arcticfox.engineer@evil.test/", "https://api.arcticfox.engineer:444/", "https://evil.test/https://api.arcticfox.engineer/", "about:blank", "data:text/html,https://api.arcticfox.engineer", ""] { assert!(!own(u, home), "{u}"); }
}
