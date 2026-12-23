//! The Windows sidebar's glass. Windows' own glass (acrylic) fills a whole window rectangle, so
//! on the main window it would show outside the Mac-like round corners. Instead a second,
//! frameless window made of nothing but glass sits exactly behind the sidebar; the main window
//! is see-through only there. It is never focused, listed in the taskbar or clicked.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::Relaxed};

use windows_sys::core::{w, BOOL};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetStockObject, BLACK_BRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static GLASS: AtomicIsize = AtomicIsize::new(0);
static MAIN: AtomicIsize = AtomicIsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
/// The sidebar inside the main window, in physical pixels: left, top, width, and its gap below.
static PANEL: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];

unsafe fn set_attribute(hwnd: HWND, attribute: i32, value: u32) -> bool {
    DwmSetWindowAttribute(hwnd, attribute as u32, (&value as *const u32).cast(), 4) == 0
}

/// Another program asking the app to close (an installer, Task Manager) picks one of its windows,
/// and with the app minimised that can be the hidden one Tauri's toolkit runs on. Closing that
/// leaves an app that no longer answers and cannot be closed. Send such requests to `main`,
/// which asks about unsaved work first.
pub fn guard_closing(main: *mut c_void) {
    MAIN.store(main as isize, Relaxed);
    // SAFETY: called on the main window's own thread, whose windows these are.
    unsafe {
        EnumThreadWindows(GetCurrentThreadId(), Some(guard), 0);
    }
}

unsafe extern "system" fn guard(hwnd: HWND, _: LPARAM) -> BOOL {
    let mut name = [0u16; 64];
    let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
    if String::from_utf16_lossy(&name[..n]) == "Tao Thread Event Target" {
        SetWindowSubclass(hwnd, Some(helper_proc), 2, 0);
    }
    1 // go on to the next window
}

unsafe extern "system" fn helper_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_CLOSE {
        return close_main();
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

unsafe fn close_main() -> LRESULT {
    PostMessageW(MAIN.load(Relaxed) as HWND, WM_CLOSE, 0, 0);
    0
}

/// Make the glass window behind `main`. False when this Windows has no such glass.
pub fn create(main: *mut c_void) -> bool {
    // SAFETY: called on the main window's own thread with its live handle; every pointer passed
    // is valid for the call.
    unsafe {
        let class = w!("CVBuilderGlass");
        let instance = GetModuleHandleW(std::ptr::null());
        let info = WNDCLASSW { lpfnWndProc: Some(glass_proc), hInstance: instance, lpszClassName: class, hbrBackground: GetStockObject(BLACK_BRUSH), ..std::mem::zeroed() };
        RegisterClassW(&info);
        let glass = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, class, std::ptr::null(), WS_POPUP, 0, 0, 1, 1,
                                    std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null());
        if glass.is_null() {
            return false;
        }
        const SQUARE: u32 = 1; // DWMWCP_DONOTROUND: the main window draws the round edge over it
        const NO_BORDER: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
        set_attribute(glass, DWMWA_WINDOW_CORNER_PREFERENCE, SQUARE);
        set_attribute(glass, DWMWA_BORDER_COLOR, NO_BORDER);
        DwmExtendFrameIntoClientArea(glass, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
        const ACRYLIC: u32 = 3; // DWMSBT_TRANSIENTWINDOW, from Windows 11 22H2
        let ok = set_attribute(glass, DWMWA_SYSTEMBACKDROP_TYPE, ACRYLIC);
        SendMessageW(glass, WM_NCACTIVATE, 1, 0); // glass turns plain on inactive windows, and this one never is active
        if !ok || SetWindowSubclass(main, Some(main_proc), 1, 0) == 0 {
            DestroyWindow(glass);
            return false;
        }
        GLASS.store(glass as isize, Relaxed);
        true
    }
}

/// Whether there is glass: the page is see-through at the sidebar only then.
pub fn exists() -> bool {
    GLASS.load(Relaxed) != 0
}

/// Where the sidebar is now (no width: there is none), and the window's appearance.
/// With transparency effects off in Windows, it draws the glass as a plain colour itself.
pub fn update(main: *mut c_void, panel: [i32; 4], dark: bool) {
    let glass = GLASS.load(Relaxed) as HWND;
    if glass.is_null() {
        return;
    }
    PANEL.iter().zip(panel).for_each(|(a, v)| a.store(v, Relaxed));
    ON.store(panel[2] > 0, Relaxed);
    // SAFETY: both windows are alive; on their thread.
    unsafe {
        set_attribute(glass, DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32);
        follow(main, glass);
    }
}

/// Put the glass right behind the main window, under its sidebar.
unsafe fn follow(main: HWND, glass: HWND) {
    if !ON.load(Relaxed) || IsWindowVisible(main) == 0 || IsIconic(main) != 0 {
        ShowWindow(glass, SW_HIDE);
        return;
    }
    let (mut at, mut size) = (POINT { x: 0, y: 0 }, RECT { left: 0, top: 0, right: 0, bottom: 0 });
    ClientToScreen(main, &mut at);
    GetClientRect(main, &mut size);
    let [x, y, w, below] = [0, 1, 2, 3].map(|i| PANEL[i].load(Relaxed));
    SetWindowPos(glass, main, at.x + x, at.y + y, w, (size.bottom - y - below).max(0), SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER);
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let out = DefSubclassProc(hwnd, msg, wp, lp);
    let glass = GLASS.load(Relaxed) as HWND;
    if !glass.is_null() {
        match msg {
            WM_WINDOWPOSCHANGED | WM_SHOWWINDOW => follow(hwnd, glass),
            WM_DESTROY => {
                GLASS.store(0, Relaxed);
                DestroyWindow(glass);
            }
            _ => {}
        }
    }
    out
}

unsafe extern "system" fn glass_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCACTIVATE => DefWindowProcW(hwnd, msg, 1, lp),
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_CLOSE => close_main(),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
