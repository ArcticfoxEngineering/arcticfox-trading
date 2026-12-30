#![allow(clippy::missing_transmute_annotations)]
use crate::gfx::{rect, wide, Canvas, Rect, Rgb};
use crate::theme::THEME;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub type Hwnd = isize;
pub type Hmenu = isize;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Btn {
    L,
    R,
    M,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Size(i32, i32),
    Moved,
    Close,
    Gone,
    End,
    Active(bool),
    Down(Btn, i32, i32, Mods),
    Up(Btn, i32, i32, Mods),
    Dbl(i32, i32, Mods),
    Move(i32, i32, Mods),
    Leave,
    Wheel(i32, i32, i32, Mods),
    Key(u16, Mods),
    KeyUp(u16),
    Char(char),
    Timer(usize),
    Frame,
    Cmd(u32),
    MenuInit(Hmenu),
    Popup(u64, usize),
    Color(u64, Rgb),
    Files(u64, Vec<PathBuf>),
    Answer(u64, bool),
    Choice(u64, Option<bool>),
}

pub trait App {
    fn paint(&mut self, w: Hwnd, c: &mut Canvas);
    fn event(&mut self, w: Hwnd, e: Ev) -> bool;
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Main,
    Dialog,
    Child,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Arrow,
    Cross,
    Hand,
    SizeWe,
    SizeNs,
    SizeAll,
    Text,
}

#[derive(Clone, Copy, Default)]
struct Hit {
    caption: Rect,
    border: i32,
}

type Later = Box<dyn FnOnce()>;
thread_local! {
    static APP: RefCell<Option<Box<dyn App>>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<(Hwnd, Ev)>> = const { RefCell::new(VecDeque::new()) };
    static LATER: RefCell<VecDeque<Later>> = const { RefCell::new(VecDeque::new()) };
    static CANVAS: RefCell<HashMap<Hwnd, Canvas>> = RefCell::new(HashMap::new());
    static DIRTY: RefCell<HashSet<Hwnd>> = RefCell::new(HashSet::new());
    static HITS: RefCell<HashMap<Hwnd, Hit>> = RefCell::new(HashMap::new());
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
    static TRACK: Cell<Hwnd> = const { Cell::new(0) };
}

const CLASS: &str = "ArcticfoxWindow";

fn h(w: Hwnd) -> HWND {
    w as HWND
}

fn send(w: Hwnd, e: Ev) -> bool {
    QUEUE.with_borrow_mut(|q| q.push_back((w, e)));
    pump()
}
fn pump() -> bool {
    let mut used = false;
    loop {
        let free = APP.with(|a| {
            let Ok(mut a) = a.try_borrow_mut() else { return false };
            let Some(app) = a.as_mut() else { return false };
            while let Some((w, e)) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
                used = guard(|| app.event(w, e)).unwrap_or(true);
            }
            true
        });
        if !free {
            return used;
        }
        match LATER.with_borrow_mut(|l| l.pop_front()) {
            Some(f) => f(),
            None => return used,
        }
    }
}
fn guard<R>(f: impl FnOnce() -> R) -> Option<R> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}
pub fn later(f: impl FnOnce() + 'static) {
    LATER.with_borrow_mut(|l| l.push_back(Box::new(f)));
}
pub fn post(w: Hwnd, e: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back((w, e)));
}

pub fn mods() -> Mods {
    let d = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
    Mods { ctrl: d(VK_CONTROL), shift: d(VK_SHIFT), alt: d(VK_MENU) }
}

unsafe extern "system" fn proc(hw: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let w = hw as Hwnd;
    let (x, y) = ((lp & 0xffff) as i16 as i32, (lp >> 16 & 0xffff) as i16 as i32);
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(w);
            return 0;
        }
        WM_SIZE => {
            if wp as u32 != SIZE_MINIMIZED {
                redraw(w);
                send(w, Ev::Size(x, y));
            }
            return 0;
        }
        WM_MOVE => {
            send(w, Ev::Moved);
        }
        WM_ENDSESSION if wp != 0 => {
            send(w, Ev::End);
            return 0;
        }
        WM_CLOSE => {
            send(w, Ev::Close);
            return 0;
        }
        WM_DESTROY => {
            CANVAS.with_borrow_mut(|c| c.remove(&w));
            DIRTY.with_borrow_mut(|c| c.remove(&w));
            HITS.with_borrow_mut(|c| c.remove(&w));
            send(w, Ev::Gone);
            return 0;
        }
        WM_ACTIVATE => {
            send(w, Ev::Active(wp & 0xffff != 0));
        }
        WM_MOUSEACTIVATE => {
            if GetWindowLongW(hw, GWL_STYLE) as u32 & WS_CHILD != 0 {
                SetFocus(hw);
            }
        }
        WM_MOUSEMOVE => {
            if TRACK.get() != w {
                TRACK.set(w);
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hw, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            send(w, Ev::Move(x, y, mods()));
            return 0;
        }
        WM_MOUSELEAVE => {
            TRACK.set(0);
            send(w, Ev::Leave);
            return 0;
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let b = if m == WM_LBUTTONDOWN { Btn::L } else if m == WM_RBUTTONDOWN { Btn::R } else { Btn::M };
            SetCapture(hw);
            send(w, Ev::Down(b, x, y, mods()));
            return 0;
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let b = if m == WM_LBUTTONUP { Btn::L } else if m == WM_RBUTTONUP { Btn::R } else { Btn::M };
            ReleaseCapture();
            send(w, Ev::Up(b, x, y, mods()));
            return 0;
        }
        WM_LBUTTONDBLCLK => {
            SetCapture(hw);
            send(w, Ev::Dbl(x, y, mods()));
            return 0;
        }
        WM_MOUSEWHEEL => {
            let mut p = POINT { x, y };
            ScreenToClient(hw, &mut p);
            send(w, Ev::Wheel((wp >> 16) as i16 as i32, p.x, p.y, mods()));
            return 0;
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if send(w, Ev::Key(wp as u16, mods())) || m == WM_KEYDOWN {
                return 0;
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            send(w, Ev::KeyUp(wp as u16));
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp as u32) {
                send(w, Ev::Char(c));
            }
            return 0;
        }
        PULSE => {
            PENDING.store(false, Ordering::Release);
            send(w, Ev::Frame);
            return 0;
        }
        WM_TIMER => {
            send(w, Ev::Timer(wp));
            return 0;
        }
        WM_COMMAND if lp == 0 => {
            send(w, Ev::Cmd((wp & 0xffff) as u32));
            return 0;
        }
        WM_INITMENUPOPUP if lp >> 16 == 0 => {
            send(w, Ev::MenuInit(wp as Hmenu));
            return 0;
        }
        WM_SETCURSOR if lp as u32 & 0xffff == HTCLIENT => {
            let id = match CURSOR.get() {
                Cursor::Arrow => IDC_ARROW,
                Cursor::Cross => IDC_CROSS,
                Cursor::Hand => IDC_HAND,
                Cursor::SizeWe => IDC_SIZEWE,
                Cursor::SizeNs => IDC_SIZENS,
                Cursor::SizeAll => IDC_SIZEALL,
                Cursor::Text => IDC_IBEAM,
            };
            SetCursor(LoadCursorW(null_mut(), id));
            return 1;
        }
        WM_NCHITTEST => {
            if let Some(ht) = HITS.with_borrow(|c| c.get(&w).copied()) {
                let mut p = POINT { x, y };
                ScreenToClient(hw, &mut p);
                let mut r: RECT = std::mem::zeroed();
                GetClientRect(hw, &mut r);
                let b = ht.border;
                let (l, t, rr, bb) = (p.x < b, p.y < b, p.x >= r.right - b, p.y >= r.bottom - b);
                let code = match (l, t, rr, bb) {
                    (true, true, ..) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, _, true, true) => HTBOTTOMRIGHT,
                    (true, ..) => HTLEFT,
                    (_, _, true, _) => HTRIGHT,
                    (_, true, ..) => HTTOP,
                    (_, _, _, true) => HTBOTTOM,
                    _ if ht.caption.has(p.x, p.y) => HTCAPTION,
                    _ => HTCLIENT,
                };
                return code as LRESULT;
            }
        }
        WM_NCLBUTTONDOWN if HITS.with_borrow(|c| c.contains_key(&w)) => {
            send(w, Ev::Active(true));
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(hw, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            return 0;
        }
        0x91 | 0x92 if menubar(hw, m, lp) => return 0,
        WM_NCPAINT | WM_NCACTIVATE => {
            let r = DefWindowProcW(hw, m, wp, lp);
            menubar_line(hw);
            return r;
        }
        _ => {}
    }
    DefWindowProcW(hw, m, wp, lp)
}

fn paint(w: Hwnd) {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h(w), &mut r);
        let (cw, ch) = (r.right.max(1), r.bottom.max(1));
        let old = CANVAS.with_borrow_mut(|c| c.remove(&w));
        let same = old.as_ref().is_some_and(|c| c.w == cw && c.h == ch);
        let mut c = match old {
            Some(c) if same => c,
            _ => Canvas::new(cw, ch),
        };
        if !same || DIRTY.with_borrow(|d| d.contains(&w)) {
            APP.with(|a| {
                if let Ok(mut a) = a.try_borrow_mut() {
                    DIRTY.with_borrow_mut(|d| d.remove(&w));
                    if let Some(a) = a.as_mut() {
                        guard(|| a.paint(w, &mut c));
                    }
                }
            });
        }
        c.pixels();
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(h(w), &mut ps);
        let q = ps.rcPaint;
        BitBlt(dc, q.left, q.top, q.right - q.left, q.bottom - q.top, c.dc(), q.left, q.top, SRCCOPY);
        EndPaint(h(w), &ps);
        CANVAS.with_borrow_mut(|m| m.insert(w, c));
        if DIRTY.with_borrow(|d| d.contains(&w)) { InvalidateRect(h(w), null(), 0); }
    }
    pump();
}

pub fn compact() {
    unsafe { windows_sys::Win32::System::Memory::HeapCompact(windows_sys::Win32::System::Memory::GetProcessHeap(), 0) };
}
pub fn forget(w: Hwnd) {
    CANVAS.with_borrow_mut(|c| c.remove(&w));
}
pub fn sketch(root: Hwnd, put: &mut dyn FnMut(i32, i32, crate::gfx::Rgb), step: i32) {
    let (ox, oy) = to_screen(root, 0, 0);
    CANVAS.with_borrow_mut(|m| {
        let mut v: Vec<(&Hwnd, &mut Canvas)> = m.iter_mut().filter(|(w, _)| **w == root || unsafe { IsChild(h(root), h(**w)) != 0 && IsWindowVisible(h(**w)) != 0 }).collect();
        v.sort_by_key(|x| -(x.1.w as i64 * x.1.h as i64));
        for (w, c) in v {
            let (x, y) = to_screen(*w, 0, 0);
            let (x, y, cw, ch) = (x - ox, y - oy, c.w, c.h);
            let px = c.pixels();
            let up = |a: i32| (a + step - 1).div_euclid(step);
            for sy in up(y)..up(y + ch) {
                for sx in up(x)..up(x + cw) {
                    let mut s = [0u32; 3];
                    for (dx, dy) in [(0, 0), (step / 2, 1), (1, step / 2), (step / 2 + 1, step / 2 + 1)] {
                        let p = px[((sy * step - y + dy).min(ch - 1) * cw + (sx * step - x + dx).min(cw - 1)) as usize];
                        s = [s[0] + (p >> 16 & 255), s[1] + (p >> 8 & 255), s[2] + (p & 255)];
                    }
                    put(sx, sy, s[0] / 4 << 16 | s[1] / 4 << 8 | s[2] / 4);
                }
            }
        }
    });
}
pub fn redraw(w: Hwnd) {
    if w == 0 {
        return;
    }
    DIRTY.with_borrow_mut(|d| d.insert(w));
    unsafe { InvalidateRect(h(w), null(), 0) };
}


pub fn init() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        menu_mode();
        let cl = wide(CLASS);
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            hIcon: icon(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: cl.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
    }
}

fn menu_mode() {
    unsafe {
        let ux = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if let Some(f) = GetProcAddress(ux, 135 as *const u8) {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(if THEME.light() { 3 } else { 2 });
        }
        if let Some(f) = GetProcAddress(ux, 136 as *const u8) {
            let f: unsafe extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}
pub fn redress() {
    unsafe extern "system" fn one(w: HWND, _: LPARAM) -> i32 {
        frame_colors(w as Hwnd);
        let on = (GetActiveWindow() == w) as WPARAM;
        DefWindowProcW(w, WM_NCACTIVATE, 1 - on, 0);
        DefWindowProcW(w, WM_NCACTIVATE, on, 0);
        RedrawWindow(w, null(), null_mut(), RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
        1
    }
    menu_mode();
    let all: Vec<Hwnd> = CANVAS.with_borrow(|c| c.keys().copied().collect());
    DIRTY.with_borrow_mut(|d| d.extend(all));
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(one), 0) };
}

unsafe fn icon() -> HICON {
    let n = 64;
    let mut c = Canvas::new(n, n);
    c.fill(rect(0, 0, n, n), 0x0b1220);
    c.poly(&[(8.0, 10.0), (24.0, 22.0), (40.0, 22.0), (56.0, 10.0), (54.0, 36.0), (32.0, 58.0), (10.0, 36.0)], 0x22d3ee, 1.0);
    c.poly(&[(10.0, 36.0), (24.0, 34.0), (32.0, 58.0)], 0xe8f6fb, 1.0);
    c.poly(&[(54.0, 36.0), (40.0, 34.0), (32.0, 58.0)], 0xe8f6fb, 1.0);
    c.circle(23.0, 31.0, 2.6, 0.0, 0x0b1220, 1.0);
    c.circle(41.0, 31.0, 2.6, 0.0, 0x0b1220, 1.0);
    for p in c.pixels() {
        *p |= 0xff00_0000;
    }
    let mask = CreateBitmap(n, n, 1, 1, vec![0u8; (n * n / 8) as usize].as_ptr() as *const _);
    let col = CreateBitmap(n, n, 1, 32, c.pixels().as_ptr() as *const _);
    let i = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: col });
    DeleteObject(mask as HGDIOBJ);
    DeleteObject(col as HGDIOBJ);
    i
}

pub fn create(kind: Kind, title: &str, r: Rect, parent: Hwnd) -> Hwnd {
    let st = match kind {
        Kind::Main => WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        Kind::Dialog => WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
        Kind::Child => WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
    };
    unsafe {
        let w = CreateWindowExW(0, wide(CLASS).as_ptr(), wide(title).as_ptr(), st, r.x, r.y, r.w, r.h, h(parent), null_mut(), GetModuleHandleW(null()), null());
        if kind != Kind::Child {
            frame_colors(w as Hwnd);
        }
        w as Hwnd
    }
}
fn frame_colors(w: Hwnd) {
    for (no, v) in [(20, !THEME.light() as u32), (35, cref(THEME.panel)), (36, cref(THEME.text))] {
        unsafe { DwmSetWindowAttribute(h(w), no, &v as *const u32 as *const _, 4) };
    }
}
pub fn hand_over(w: Hwnd, from: Hwnd, to: Hwnd) {
    unsafe {
        if GetWindow(h(w), GW_OWNER) == h(from) {
            SetWindowLongPtrW(h(w), GWLP_HWNDPARENT, to as _);
        }
    }
}
pub fn destroy(w: Hwnd) {
    unsafe { DestroyWindow(h(w)) };
}
#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    Hide,
    Normal,
    NoActivate,
    Max,
    Min,
    Restore,
}
pub fn show(w: Hwnd, s: Show) {
    let c = match s {
        Show::Hide => SW_HIDE,
        Show::Normal => SW_SHOW,
        Show::NoActivate => SW_SHOWNA,
        Show::Max => SW_SHOWMAXIMIZED,
        Show::Min => SW_MINIMIZE,
        Show::Restore => SW_RESTORE,
    };
    unsafe { ShowWindow(h(w), c) };
}
pub fn visible(w: Hwnd) -> bool {
    unsafe { IsWindowVisible(h(w)) != 0 }
}
pub fn is_max(w: Hwnd) -> bool {
    unsafe { IsZoomed(h(w)) != 0 }
}
pub fn is_min(w: Hwnd) -> bool {
    unsafe { IsIconic(h(w)) != 0 }
}
pub fn front(w: Hwnd) {
    unsafe {
        if IsIconic(h(w)) != 0 {
            ShowWindow(h(w), SW_RESTORE);
        }
        SetForegroundWindow(h(w));
        BringWindowToTop(h(w));
    }
}
pub fn raise(w: Hwnd) {
    unsafe {
        SetWindowPos(h(w), HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        SetFocus(h(w));
    }
}
pub fn focus(w: Hwnd) {
    unsafe { SetFocus(h(w)) };
}
pub fn set_title(w: Hwnd, t: &str) {
    unsafe { SetWindowTextW(h(w), wide(t).as_ptr()) };
}
pub fn topmost(w: Hwnd, on: bool) {
    unsafe { SetWindowPos(h(w), if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}
pub fn get_rect(w: Hwnd) -> Rect {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h(w), &mut r);
        let mut p = POINT { x: r.left, y: r.top };
        if GetWindowLongW(h(w), GWL_STYLE) as u32 & WS_CHILD != 0 {
            ScreenToClient(GetParent(h(w)), &mut p);
        }
        rect(p.x, p.y, r.right - r.left, r.bottom - r.top)
    }
}
pub fn normal_rect(w: Hwnd) -> Rect {
    unsafe {
        let mut p: WINDOWPLACEMENT = std::mem::zeroed();
        p.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        GetWindowPlacement(h(w), &mut p);
        let r = p.rcNormalPosition;
        rect(r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}
pub fn client(w: Hwnd) -> (i32, i32) {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h(w), &mut r);
        (r.right, r.bottom)
    }
}
pub fn set_rect(w: Hwnd, r: Rect) {
    unsafe { SetWindowPos(h(w), null_mut(), r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE) };
}
pub fn outer(wd: Hwnd, w: i32, ht: i32) -> (i32, i32) {
    unsafe {
        let mut r = RECT { left: 0, top: 0, right: w, bottom: ht };
        AdjustWindowRectExForDpi(&mut r, GetWindowLongW(h(wd), GWL_STYLE) as u32, 0, 0, GetDpiForWindow(h(wd)));
        (r.right - r.left, r.bottom - r.top)
    }
}
pub fn scale(w: Hwnd) -> f32 {
    let d = unsafe { GetDpiForWindow(h(w)) };
    if d == 0 { 1.0 } else { d as f32 / 96.0 }
}
pub fn work_area(w: Hwnd) -> Rect {
    unsafe {
        let mut i: MONITORINFO = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(h(w), MONITOR_DEFAULTTONEAREST), &mut i);
        let r = i.rcWork;
        rect(r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}
pub fn on_screen(r: Rect) -> bool {
    unsafe { !MonitorFromPoint(POINT { x: r.x + r.w / 2, y: r.y + 10 }, MONITOR_DEFAULTTONULL).is_null() }
}
pub fn foreground() -> Hwnd {
    unsafe { GetForegroundWindow() as Hwnd }
}
/// A window of this program is in front, and the mouse or keyboard was used in the last five minutes.
pub fn in_use() -> bool {
    use windows_sys::Win32::System::{SystemInformation::GetTickCount, Threading::GetCurrentProcessId};
    let (mut p, mut l) = (0, LASTINPUTINFO { cbSize: 8, dwTime: 0 });
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut p);
        p == GetCurrentProcessId() && GetLastInputInfo(&mut l) != 0 && GetTickCount().wrapping_sub(l.dwTime) < 300_000
    }
}
/// The country set in Windows, two letters.
pub fn region() -> String {
    use windows_sys::Win32::Globalization::*;
    let mut b = [0u16; 8];
    let n = unsafe { GetGeoInfoW(GetUserGeoID(GEOCLASS_NATION), GEO_ISO2, b.as_mut_ptr(), 8, 0) };
    String::from_utf16_lossy(&b[..(n - 1).clamp(0, 7) as usize])
}
pub fn detach(w: Hwnd, parent: Option<Hwnd>, r: Rect) {
    unsafe {
        match parent {
            None => {
                SetWindowLongW(h(w), GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE) as i32);
                SetParent(h(w), null_mut());
                frame_colors(w);
            }
            Some(p) => {
                ShowWindow(h(w), SW_RESTORE);
                SetParent(h(w), h(p));
                SetWindowLongW(h(w), GWL_STYLE, (WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VISIBLE) as i32);
            }
        }
        SetWindowPos(h(w), null_mut(), r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW);
        if parent.is_none() {
            DefWindowProcW(h(w), WM_NCACTIVATE, 0, 0);
            DefWindowProcW(h(w), WM_NCACTIVATE, 1, 0);
        }
    }
}
pub fn set_hit(w: Hwnd, hit: Option<(Rect, i32)>) {
    HITS.with_borrow_mut(|m| match hit {
        Some((caption, border)) => {
            m.insert(w, Hit { caption, border });
        }
        None => {
            m.remove(&w);
        }
    });
}
pub fn set_cursor(c: Cursor) {
    CURSOR.set(c);
}
pub fn timer(w: Hwnd, id: usize, ms: u32) {
    unsafe {
        if ms == 0 {
            KillTimer(h(w), id);
        } else {
            SetTimer(h(w), id, ms, None);
        }
    }
}
const PULSE: u32 = WM_APP + 71;
static PULSED: AtomicIsize = AtomicIsize::new(0);
static PENDING: AtomicBool = AtomicBool::new(false);
pub fn pulse(w: Hwnd) {
    static START: std::sync::Once = std::sync::Once::new();
    PULSED.store(w, Ordering::Release);
    if w == 0 { return; }
    START.call_once(|| {
        let _ = std::thread::Builder::new().name("pulse".into()).spawn(|| loop {
            let (t, w) = (std::time::Instant::now(), PULSED.load(Ordering::Acquire));
            if w == 0 { std::thread::sleep(std::time::Duration::from_millis(50)); continue; }
            unsafe {
                DwmFlush();
                if t.elapsed().as_millis() < 3 { std::thread::sleep(std::time::Duration::from_millis(13)); }
                if !PENDING.swap(true, Ordering::AcqRel) && PostMessageW(h(w), PULSE, 0, 0) == 0 { PENDING.store(false, Ordering::Release); }
            }
        });
    });
}
pub fn to_screen(w: Hwnd, x: i32, y: i32) -> (i32, i32) {
    let mut p = POINT { x, y };
    unsafe { ClientToScreen(h(w), &mut p) };
    (p.x, p.y)
}
pub fn quit() {
    unsafe { PostQuitMessage(0) };
}

pub fn run(app: Box<dyn App>) {
    APP.with_borrow_mut(|a| *a = Some(app));
    pump();
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    let a = APP.with_borrow_mut(|a| a.take());
    drop(a);
}


#[repr(C)]
struct UahMenu {
    menu: HMENU,
    dc: HDC,
    flags: u32,
}
#[repr(C)]
struct UahItem {
    dis: windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT,
    um: UahMenu,
    pos: i32,
}
fn cref(c: Rgb) -> u32 {
    (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff
}
unsafe fn solid(dc: HDC, r: &RECT, c: Rgb) {
    let b = CreateSolidBrush(cref(c));
    FillRect(dc, r, b);
    DeleteObject(b as HGDIOBJ);
}
unsafe fn menubar(hw: HWND, m: u32, lp: LPARAM) -> bool {
    let (bg, fg, hot) = (THEME.panel, THEME.text, THEME.hover);
    if m == 0x91 {
        let u = &*(lp as *const UahMenu);
        let mut i: MENUBARINFO = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<MENUBARINFO>() as u32;
        if GetMenuBarInfo(hw, OBJID_MENU, 0, &mut i) == 0 {
            return false;
        }
        let mut wr: RECT = std::mem::zeroed();
        GetWindowRect(hw, &mut wr);
        let r = RECT { left: i.rcBar.left - wr.left, top: i.rcBar.top - wr.top - 1, right: i.rcBar.right - wr.left, bottom: i.rcBar.bottom - wr.top };
        solid(u.dc, &r, bg);
        return true;
    }
    let u = &*(lp as *const UahItem);
    let mut buf = [0u16; 128];
    let n = GetMenuStringW(u.um.menu, u.pos as u32, buf.as_mut_ptr(), 128, MF_BYPOSITION);
    solid(u.dis.hDC, &u.dis.rcItem, if u.dis.itemState & 0x41 != 0 { hot } else { bg });
    SetBkMode(u.dis.hDC, TRANSPARENT as i32);
    SetTextColor(u.dis.hDC, cref(fg));
    let mut r = u.dis.rcItem;
    DrawTextW(u.dis.hDC, buf.as_ptr(), n, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | if u.dis.itemState & 0x100 != 0 { DT_HIDEPREFIX } else { 0 });
    true
}
unsafe fn menubar_line(hw: HWND) {
    if GetMenu(hw).is_null() {
        return;
    }
    let mut c: RECT = std::mem::zeroed();
    GetClientRect(hw, &mut c);
    MapWindowPoints(hw, null_mut(), &mut c as *mut RECT as *mut POINT, 2);
    let mut w: RECT = std::mem::zeroed();
    GetWindowRect(hw, &mut w);
    let r = RECT { left: c.left - w.left, right: c.right - w.left, top: c.top - w.top - 1, bottom: c.top - w.top };
    let dc = GetWindowDC(hw);
    solid(dc, &r, THEME.line);
    ReleaseDC(hw, dc);
}

pub fn menu_bar() -> Hmenu {
    unsafe { CreateMenu() as Hmenu }
}
pub fn menu_popup() -> Hmenu {
    unsafe { CreatePopupMenu() as Hmenu }
}
pub fn menu_add(m: Hmenu, id: u32, text: &str, on: bool, checked: bool) {
    let fl = if text == "---" { MF_SEPARATOR } else { MF_STRING | if on { 0 } else { MF_GRAYED } | if checked { MF_CHECKED } else { 0 } };
    unsafe { AppendMenuW(m as HMENU, fl, id as usize, wide(text).as_ptr()) };
}
pub fn menu_sub(m: Hmenu, sub: Hmenu, text: &str) {
    unsafe { AppendMenuW(m as HMENU, MF_POPUP | MF_STRING, sub as usize, wide(text).as_ptr()) };
}
pub fn menu_cut(m: Hmenu, from: i32) {
    unsafe { while GetMenuItemCount(m as HMENU) > from && DeleteMenu(m as HMENU, from as u32, MF_BYPOSITION) != 0 {} }
}
pub fn menu_ids(m: Hmenu) -> Vec<u32> {
    unsafe {
        (0..GetMenuItemCount(m as HMENU))
            .map(|i| match GetMenuItemID(m as HMENU, i) {
                u32::MAX => 0,
                x => x,
            })
            .collect()
    }
}
pub fn menu_popups(m: Hmenu) -> Vec<Hmenu> {
    unsafe { (0..GetMenuItemCount(m as HMENU)).map(|i| GetSubMenu(m as HMENU, i) as Hmenu).collect() }
}
pub fn menu_state(m: Hmenu, id: u32, on: bool, checked: bool) {
    unsafe {
        EnableMenuItem(m as HMENU, id, MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED });
        CheckMenuItem(m as HMENU, id, MF_BYCOMMAND | if checked { MF_CHECKED } else { MF_UNCHECKED });
    }
}
pub fn menu_free(m: Hmenu) {
    unsafe { DestroyMenu(m as HMENU) };
}
pub fn has_menu(w: Hwnd) -> bool {
    unsafe { !GetMenu(h(w)).is_null() }
}
pub fn mouse() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}
pub fn set_menu(w: Hwnd, m: Hmenu) {
    unsafe { SetMenu(h(w), m as HMENU) };
}
pub fn track(w: Hwnd, m: Hmenu, x: i32, y: i32) {
    later(move || {
        let id = unsafe {
            let id = TrackPopupMenu(m as HMENU, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_TOPALIGN, x, y, 0, h(w), null());
            DestroyMenu(m as HMENU);
            id
        };
        if id != 0 {
            send(w, Ev::Cmd(id as u32));
        }
    });
}
pub fn track_kept(w: Hwnd, m: Hmenu, x: i32, y: i32) {
    later(move || {
        let id = unsafe { TrackPopupMenu(m as HMENU, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_TOPALIGN, x, y, 0, h(w), null()) };
        if id != 0 { send(w, Ev::Cmd(id as u32)); }
    });
}
pub fn popup_list(w: Hwnd, tag: u64, x: i32, y: i32, items: &[String], cur: Option<usize>) {
    let items = items.to_vec();
    later(move || {
        let id = unsafe {
            let m = CreatePopupMenu();
            for (i, t) in items.iter().enumerate() {
                let t = if t.is_empty() { " ".to_string() } else { t.replace('&', "&&") };
                AppendMenuW(m, MF_STRING | if cur == Some(i) { MF_CHECKED } else { 0 }, i + 1, wide(&t).as_ptr());
            }
            let (sx, sy) = to_screen(w, x, y);
            let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN, sx, sy, 0, h(w), null());
            DestroyMenu(m);
            id
        };
        if id > 0 {
            send(w, Ev::Popup(tag, id as usize - 1));
        }
    });
}


fn clip_set(w: Hwnd, fmt: u32, b: &[u8]) {
    unsafe {
        if OpenClipboard(h(w)) == 0 {
            return;
        }
        EmptyClipboard();
        let g = GlobalAlloc(GMEM_MOVEABLE, b.len());
        let p = GlobalLock(g) as *mut u8;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
            GlobalUnlock(g);
            SetClipboardData(fmt, g);
        }
        CloseClipboard();
    }
}
pub fn clip_text(w: Hwnd, s: &str) {
    let b: Vec<u8> = wide(&s.replace('\n', "\r\n")).iter().flat_map(|c| c.to_le_bytes()).collect();
    clip_set(w, 13, &b);
}
pub fn clip_image(w: Hwnd, c: &mut Canvas) {
    clip_set(w, 8, &c.bmp()[14..]);
}
pub fn clip_get(w: Hwnd) -> String {
    unsafe {
        if OpenClipboard(h(w)) == 0 {
            return String::new();
        }
        let mut out = String::new();
        let g = GetClipboardData(13);
        if !g.is_null() {
            let p = GlobalLock(g) as *const u16;
            if !p.is_null() {
                let n = (0..).take_while(|i| *p.add(*i) != 0).count();
                out = String::from_utf16_lossy(std::slice::from_raw_parts(p, n)).replace("\r\n", "\n");
                GlobalUnlock(g);
            }
        }
        CloseClipboard();
        out
    }
}
pub fn capture(w: Hwnd) -> Canvas {
    let r = get_rect(w);
    let mut c = Canvas::new(r.w, r.h);
    unsafe { windows_sys::Win32::Storage::Xps::PrintWindow(h(w), c.dc(), 2) };
    c.pixels();
    c
}
#[allow(clippy::too_many_arguments)]
pub fn file_dialog(w: Hwnd, tag: u64, save: bool, title: &str, filter: &str, dir: &std::path::Path, name: &str, multi: bool) {
    let mut f: Vec<u16> = filter.replace('|', "\0").encode_utf16().collect();
    f.extend([0, 0]);
    let (title, dir, mut buf) = (wide(title), wide(&dir.to_string_lossy()), vec![0u16; 32_768]);
    for (i, c) in name.encode_utf16().take(260).enumerate() {
        buf[i] = c;
    }
    let ext = wide(filter.split("*.").nth(1).map_or("", |e| e.split(['|', ';']).next().unwrap_or("")));
    later(move || {
        let ok = unsafe {
            let mut o: OPENFILENAMEW = std::mem::zeroed();
            o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            o.hwndOwner = h(w);
            o.lpstrFilter = f.as_ptr();
            o.lpstrFile = buf.as_mut_ptr();
            o.nMaxFile = buf.len() as u32;
            o.lpstrInitialDir = dir.as_ptr();
            o.lpstrTitle = title.as_ptr();
            o.lpstrDefExt = ext.as_ptr();
            o.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if save { OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST } else { OFN_FILEMUSTEXIST } | if multi { OFN_ALLOWMULTISELECT } else { 0 };
            if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) }
        };
        if ok == 0 {
            return;
        }
        let parts: Vec<String> = buf.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy).collect();
        let v = if parts.len() == 1 { vec![PathBuf::from(&parts[0])] } else { parts[1..].iter().map(|p| PathBuf::from(&parts[0]).join(p)).collect() };
        send(w, Ev::Files(tag, v));
    });
}
pub fn color_dialog(w: Hwnd, tag: u64, cur: Rgb) {
    thread_local!(static CUST: RefCell<[u32; 16]> = const { RefCell::new([0xffffff; 16]) });
    later(move || {
        let mut cust = CUST.with_borrow(|c| *c);
        let r = unsafe {
            let mut o: CHOOSECOLORW = std::mem::zeroed();
            o.lStructSize = std::mem::size_of::<CHOOSECOLORW>() as u32;
            o.hwndOwner = h(w);
            o.rgbResult = cref(cur);
            o.lpCustColors = cust.as_mut_ptr();
            o.Flags = CC_RGBINIT | CC_FULLOPEN;
            (ChooseColorW(&mut o) != 0).then_some(o.rgbResult)
        };
        CUST.with_borrow_mut(|c| *c = cust);
        if let Some(c) = r {
            send(w, Ev::Color(tag, cref(c)));
        }
    });
}
pub fn shell(verb: &str, what: &str, args: &str) {
    let (v, f, a) = (wide(verb), wide(what), wide(args));
    later(move || {
        unsafe { ShellExecuteW(null_mut(), v.as_ptr(), f.as_ptr(), if a.len() > 1 { a.as_ptr() } else { null() }, null(), SW_SHOWNORMAL) };
    });
}
pub fn sound(file: &str) {
    ROUND.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    play(file, false);
}
static ROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn sound_times(file: &str, n: u32) {
    use std::sync::atomic::Ordering::SeqCst;
    if n <= 1 { return sound(file); }
    let (me, file) = (ROUND.fetch_add(1, SeqCst) + 1, file.to_string());
    std::thread::spawn(move || for _ in 0..n { if ROUND.load(SeqCst) != me { break; } play(&file, true); });
}
fn play(file: &str, wait: bool) {
    use windows_sys::Win32::Media::Audio::*;
    let how = if wait { SND_SYNC } else { SND_ASYNC };
    unsafe {
        if file.is_empty() {
            PlaySoundW(null(), null_mut(), 0);
        } else if std::path::Path::new(file).exists() {
            PlaySoundW(wide(file).as_ptr(), null_mut(), SND_FILENAME | how | SND_NODEFAULT);
        } else {
            PlaySoundW(wide("SystemExclamation").as_ptr(), null_mut(), SND_ALIAS | how);
        }
    }
}
pub fn choose(w: Hwnd, tag: u64, title: &str, text: &str) {
    let (t, m) = (wide(title), wide(text));
    later(move || {
        let r = unsafe { MessageBoxW(h(w), m.as_ptr(), t.as_ptr(), MB_YESNOCANCEL | MB_ICONQUESTION) };
        send(w, Ev::Choice(tag, match r { IDYES => Some(true), IDNO => Some(false), _ => None }));
    });
}
pub fn ask(w: Hwnd, tag: u64, title: &str, text: &str) {
    let (t, m) = (wide(title), wide(text));
    later(move || {
        let r = unsafe { MessageBoxW(h(w), m.as_ptr(), t.as_ptr(), MB_YESNO | MB_ICONQUESTION) };
        send(w, Ev::Answer(tag, r == IDYES));
    });
}
/// An informational notice with a single OK button; nothing is reported back.
pub fn note(w: Hwnd, title: &str, text: &str) {
    let (t, m) = (wide(title), wide(text));
    later(move || { unsafe { MessageBoxW(h(w), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONINFORMATION) }; });
}
/// A message that waits, for when no window of the program is left.
pub fn alert(title: &str, text: &str) {
    let (t, m) = (wide(title), wide(text));
    unsafe { MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR) };
}
pub fn local_time() -> [u16; 7] {
    unsafe {
        let mut s: SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut s);
        [s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond, s.wMilliseconds]
    }
}

pub fn protect(data: &[u8], on: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::*;
    unsafe {
        let i = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut o = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        let ok = if on { CryptProtectData(&i, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) } else { CryptUnprotectData(&i, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) };
        if ok == 0 || o.pbData.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
        LocalFree(o.pbData as _);
        Some(v)
    }
}
