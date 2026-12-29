//! The plugin's window, in the plugin's own process. On Windows it has no frame and no title: it lies exactly over the
//! place that Musi-Co leaves for it in one of its own windows, follows it, and is cut where something of Musi-Co's is
//! in front, so it looks and feels like a part of the program.
//! It is not made a child of Musi-Co's window, nor owned by it: Windows would then tie the input of the two programs
//! together, and a plugin that hangs would hang Musi-Co.
use serde_json::Value;
use std::sync::{Arc, Mutex};
use vst3_host::Plugin;
use vst3_host::plugin::ControlLink;

#[cfg_attr(not(windows), allow(dead_code))]
pub enum News {
    /// It has another size now; `true` when the plugin wanted it, not the person.
    Size(i32, i32, bool),
    /// A key for Musi-Co: the place of the key, down, and whether it repeats.
    Key(u32, bool, bool),
    #[cfg_attr(windows, allow(dead_code))]
    Closed,
}

/// Where the window goes, in pixels from the corner of Musi-Co's window.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Place { pub x: i32, pub y: i32, pub show: bool, /// The part of it that can be seen, and what lies over that: left, top, right, bottom.
    pub clip: [i32; 4], pub cuts: Vec<[i32; 4]> }
impl Place {
    pub fn read(v: &Value) -> Place {
        let n = |v: &Value, i: usize| v[i].as_i64().unwrap_or(0) as i32;
        let r = |v: &Value| [n(v, 0), n(v, 1), n(v, 2), n(v, 3)];
        Place { x: n(&v["at"], 0), y: n(&v["at"], 1), show: v["show"] == true, clip: r(&v["clip"]), cuts: v["cuts"].as_array().into_iter().flatten().map(r).collect() }
    }
}

#[cfg(windows)]
pub use win::Frame;
#[cfg(windows)]
mod win {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering::*};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::Accessibility::*;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use vst3_host::plugin::WindowHandle;

    static DPI: AtomicBool = AtomicBool::new(false);
    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            // Musi-Co closes it
            WM_CLOSE => 0,
            WM_DPICHANGED => { DPI.store(true, Relaxed); 0 }
            // SAFETY: passes on what Windows sent.
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        }
    }
    /// Nothing to do: that it was called has woken the loop, which then looks where Musi-Co's window is.
    unsafe extern "system" fn moved(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {}

    pub struct Frame { h: HWND, main: HWND, link: ControlLink, size: (i32, i32), at: Place, set: Option<(i32, i32, i32, i32, bool)>, cut: Option<(Place, (i32, i32))>, hooks: [HWINEVENTHOOK; 2], down: Vec<u32>, news: Vec<News>, /// The window in use, last time.
        front: HWND }

    impl Frame {
        pub fn open(plug: &Arc<Mutex<Plugin>>, link: &ControlLink, name: &str, main: i64) -> Result<Frame, String> {
            let main = main as usize as HWND;
            // SAFETY: plain window calls on this thread's own new window. `main` is only a number to Windows: a wrong one makes the calls fail.
            unsafe {
                let class = wide("MusicoPlugin");
                let inst = GetModuleHandleW(std::ptr::null());
                let mut c: WNDCLASSEXW = std::mem::zeroed();
                (c.cbSize, c.hInstance, c.lpszClassName) = (size_of::<WNDCLASSEXW>() as u32, inst, class.as_ptr());
                c.lpfnWndProc = Some(proc);
                c.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
                c.hbrBackground = GetStockObject(BLACK_BRUSH) as _;
                RegisterClassExW(&c); // fails when it is there already
                let mut o = POINT { x: 0, y: 0 };
                ClientToScreen(main, &mut o);
                // made on the screen Musi-Co is on, so that the scale is right from the start
                let h = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), wide(name).as_ptr(), WS_POPUP | WS_CLIPCHILDREN, o.x, o.y, 800, 600, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
                if h.is_null() { return Err(format!("Windows error {}", GetLastError())); }
                let _ = link.set_editor_scale_factor(GetDpiForWindow(h).max(96) as f32 / 96.0);
                // Windows plugins open their window while no sound runs through them
                let r = hold(plug).open_editor(WindowHandle::from_hwnd(h));
                if let Err(e) = r { DestroyWindow(h); return Err(e.to_string()); }
                let mut pid = 0;
                let tid = GetWindowThreadProcessId(main, &mut pid);
                let hook = |e, pid, tid| SetWinEventHook(e, e, std::ptr::null_mut(), Some(moved), pid, tid, WINEVENT_OUTOFCONTEXT);
                let hooks = [hook(EVENT_OBJECT_LOCATIONCHANGE, pid, tid), hook(EVENT_SYSTEM_FOREGROUND, 0, 0)];
                let mut f = Frame { h, main, link: link.clone(), size: (0, 0), at: Place::default(), set: None, cut: None, hooks, down: vec![], news: vec![], front: std::ptr::null_mut() };
                let size = f.scale().unwrap_or((800, 600));
                f.sized(size, true);
                Ok(f)
            }
        }
        /// Gives the plugin the scale of the screen, and returns its size then.
        fn scale(&self) -> Option<(i32, i32)> {
            // SAFETY: asks about this thread's own window.
            let d = unsafe { GetDpiForWindow(self.h) };
            let _ = self.link.set_editor_scale_factor(d.max(96) as f32 / 96.0);
            self.link.editor_size().and_then(Result::ok)
        }
        fn sized(&mut self, s: (i32, i32), own: bool) {
            if s == self.size || s.0 < 1 || s.1 < 1 { return; }
            self.size = s;
            self.news.push(News::Size(s.0, s.1, own));
            self.follow();
        }
        pub fn can_size(&self, plug: &Mutex<Plugin>) -> bool { hold(plug).attached_editor_can_resize() == Some(true) }
        /// The person made room for another size. The plugin has the last word.
        pub fn resize(&mut self, plug: &Mutex<Plugin>, w: i32, h: i32) {
            if !self.can_size(plug) { return; }
            let r = hold(plug).resize_editor(w, h);
            let _ = self.link.take_editor_resize_request();
            if let Ok(s) = r { self.sized(s, false); }
        }
        pub fn place(&mut self, p: Place) { self.at = p; self.follow(); }

        /// Every turn of the loop.
        pub fn tick(&mut self) -> Vec<News> {
            if DPI.swap(false, Relaxed) {
                if let Some(s) = self.scale() { let _ = self.link.take_editor_resize_request(); self.sized(s, true); }
            }
            if let Some(s) = self.link.take_editor_resize_request() { self.sized(s, true); }
            self.follow();
            // SAFETY: asks only.
            if !self.down.is_empty() && unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) } != self.h { for k in std::mem::take(&mut self.down) { self.news.push(News::Key(k, false, false)); } }
            std::mem::take(&mut self.news)
        }

        fn follow(&mut self) {
            // SAFETY: plain window calls on this thread's own window, and questions about Musi-Co's.
            unsafe {
                let show = self.at.show && IsWindowVisible(self.main) != 0 && IsIconic(self.main) == 0;
                let mut o = POINT { x: 0, y: 0 };
                ClientToScreen(self.main, &mut o);
                if show { self.shape(); self.stack(); } else if GetForegroundWindow() == self.h { SetForegroundWindow(self.main); }
                let to = (o.x + self.at.x, o.y + self.at.y, self.size.0, self.size.1, show);
                if !show && self.set.is_none_or(|s| !s.4) { return; }
                if self.set != Some(to) {
                    let back = show && self.set.is_none_or(|s| !s.4);
                    self.set = Some(to);
                    if show { SetWindowPos(self.h, std::ptr::null_mut(), to.0, to.1, to.2, to.3, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW); } else { SetWindowPos(self.h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_HIDEWINDOW); }
                    // Musi-Co may have come to the front while this one was hidden
                    if back { self.front = std::ptr::null_mut(); self.stack(); }
                }
            }
        }
        /// Cuts away what is outside its place, and what something of Musi-Co's covers.
        unsafe fn shape(&mut self) {
            let same = self.cut.as_ref().is_some_and(|(p, s)| *s == self.size && p.clip == self.at.clip && p.cuts == self.at.cuts && (p.x, p.y) == (self.at.x, self.at.y));
            if same { return; }
            let before = self.cut.replace((self.at.clone(), self.size));
            let (x, y) = (self.at.x, self.at.y);
            let rel = |r: &[i32; 4], x: i32, y: i32| [r[0] - x, r[1] - y, r[2] - x, r[3] - y];
            // moving all of it changes nothing
            if before.is_some_and(|(p, s)| s == self.size && rel(&p.clip, p.x, p.y) == rel(&self.at.clip, x, y) && p.cuts.len() == self.at.cuts.len() && p.cuts.iter().zip(&self.at.cuts).all(|(a, b)| rel(a, p.x, p.y) == rel(b, x, y))) { return; }
            // SAFETY: the regions are made here; Windows owns the first one after SetWindowRgn.
            unsafe {
                let c = rel(&self.at.clip, x, y);
                let whole = CreateRectRgn(c[0].max(0), c[1].max(0), c[2].min(self.size.0).max(0), c[3].min(self.size.1).max(0));
                for r in &self.at.cuts { let r = rel(r, x, y); let k = CreateRectRgn(r[0], r[1], r[2], r[3]); CombineRgn(whole, whole, k, RGN_DIFF); DeleteObject(k); }
                if SetWindowRgn(self.h, whole, 1) == 0 { DeleteObject(whole); }
            }
        }
        /// Right above Musi-Co's window, and below everything that is above that.
        unsafe fn stack(&mut self) {
            const STILL: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            // SAFETY: as in follow.
            unsafe {
                let f = GetForegroundWindow();
                if f.is_null() { return; } // changing hands
                let top = |h| GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
                // while one of the two is in use it stays in front, or a click on Musi-Co would hide it for a moment
                let new = std::mem::replace(&mut self.front, f) != f;
                if f == self.main || f == self.h { // (said again when Musi-Co comes to the front: Wine keeps an order of its own)
                    if new && f == self.main { SetWindowPos(self.h, HWND_NOTOPMOST, 0, 0, 0, 0, STILL); }
                    if !top(self.h) { SetWindowPos(self.h, HWND_TOPMOST, 0, 0, 0, 0, STILL); } return; }
                let mut pid = 0;
                GetWindowThreadProcessId(f, &mut pid);
                // a menu of the plugin's own is already in front of it
                if pid == GetCurrentProcessId() && top(f) { return; }
                // other programs, and the messages and file choosers of both, go in front
                if top(self.h) { SetWindowPos(self.h, HWND_NOTOPMOST, 0, 0, 0, 0, STILL); }
                let above = GetWindow(self.main, GW_HWNDPREV);
                if above != self.h { SetWindowPos(self.h, if above.is_null() || top(above) { HWND_TOP } else { above }, 0, 0, 0, 0, STILL); }
            }
        }
        /// Keys that play notes and start the song go to Musi-Co, unless something is being typed into the plugin.
        /// Returns whether the message is used up.
        pub fn key(&mut self, m: &MSG) -> bool {
            let f10 = matches!(m.message, WM_SYSKEYDOWN | WM_SYSKEYUP) && m.wParam == VK_F10 as usize;
            let up = matches!(m.message, WM_KEYUP | WM_SYSKEYUP);
            if !f10 && m.message != WM_KEYDOWN && m.message != WM_KEYUP { return false; }
            let k = (m.lParam >> 16) as u32 & 0xFF;
            // SAFETY: asks only.
            unsafe {
                if m.lParam >> 24 & 1 != 0 || GetAncestor(m.hwnd, GA_ROOT) != self.h || crate::vst::key(k).is_none() { return false; }
                if up { if let Some(i) = self.down.iter().position(|d| *d == k) { self.down.swap_remove(i); self.news.push(News::Key(k, false, false)); return true; }
                    // pressed while Musi-Co had the keyboard
                    self.news.push(News::Key(k, false, false)); return false; }
                let held = |v: u16| GetKeyState(i32::from(v)) < 0;
                if held(VK_CONTROL) || held(VK_MENU) || held(VK_LWIN) || held(VK_RWIN) { return false; }
                let mut g: GUITHREADINFO = std::mem::zeroed();
                g.cbSize = size_of::<GUITHREADINFO>() as u32;
                let mut n = [0u16; 32];
                let c = GetClassNameW(m.hwnd, n.as_mut_ptr(), 32) as usize;
                if (GetGUIThreadInfo(GetCurrentThreadId(), &mut g) != 0 && !g.hwndCaret.is_null()) || String::from_utf16_lossy(&n[..c]).to_lowercase().contains("edit") { return false; }
            }
            let again = m.lParam >> 30 & 1 != 0;
            if !self.down.contains(&k) { self.down.push(k); }
            self.news.push(News::Key(k, true, again));
            true
        }
        pub fn close(self) {
            let _ = self.link.close_editor();
            // SAFETY: takes away what open made, once.
            unsafe { if GetAncestor(GetForegroundWindow(), GA_ROOT) == self.h { SetForegroundWindow(self.main); } for k in self.hooks { UnhookWinEvent(k); } DestroyWindow(self.h); }
        }
    }
    fn hold<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|p| p.into_inner()) }
}

/// Elsewhere, where Musi-Co is only built and tested, a window of its own.
#[cfg(not(windows))]
pub struct Frame(vst3_host::window::PluginWindow);
#[cfg(not(windows))]
impl Frame {
    pub fn open(plug: &Arc<Mutex<Plugin>>, link: &ControlLink, name: &str, _: i64) -> Result<Frame, String> {
        let mut w = vst3_host::window::PluginWindow::with_link(plug.clone(), Some((link.clone(), name.into())));
        w.open().map_err(|e| e.to_string())?;
        Ok(Frame(w))
    }
    pub fn can_size(&self, _: &Mutex<Plugin>) -> bool { false }
    pub fn resize(&mut self, _: &Mutex<Plugin>, _: i32, _: i32) {}
    pub fn place(&mut self, _: Place) {}
    pub fn tick(&mut self) -> Vec<News> { let _ = self.0.service_platform_events(); if self.0.closed_by_user() { vec![News::Closed] } else { vec![] } }
    pub fn close(mut self) { self.0.close(); }
}
