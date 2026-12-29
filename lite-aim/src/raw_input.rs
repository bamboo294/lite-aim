//! Aimlabs-style dedicated Win32 Raw Input engine.
//!
//! Runs a high-priority message-only window (`HWND_MESSAGE`) thread that consumes
//! `WM_INPUT` HID mouse packets directly via `GetRawInputData`, accumulating integer
//! raw counts into lock-free `AtomicI64` counters. This bypasses:
//! - Windows "Enhance pointer precision" (mouse acceleration)
//! - DPI scaling / `mouse_scale` rounding bugs in `miniquad`
//! - `f32` position accumulation drift during long sessions
//! - `Alt+Tab` / cursor-boundary jump spikes

#[cfg(windows)]
mod imp {
    use std::cell::Cell;
    use std::mem::size_of;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::thread::{self, JoinHandle};

    use winapi::shared::hidusage::{HID_USAGE_GENERIC_MOUSE, HID_USAGE_PAGE_GENERIC};
    use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM};
    use winapi::shared::windef::{HWND, POINT, RECT};
    use winapi::um::libloaderapi::GetModuleHandleW;
    use winapi::um::processthreadsapi::{GetCurrentThread, SetThreadPriority};
    use winapi::um::winbase::THREAD_PRIORITY_HIGHEST;
    use winapi::um::winuser::{
        ClientToScreen, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GetActiveWindow, GetClientRect, GetMessageW, GetRawInputData, GetSystemMetrics, IsIconic,
        PostMessageW, PostQuitMessage, RegisterClassExW, RegisterRawInputDevices, SetCursorPos,
        ShowWindow, TranslateMessage, HRAWINPUT, HWND_MESSAGE, MOUSE_MOVE_ABSOLUTE,
        MOUSE_VIRTUAL_DESKTOP, MSG, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK,
        RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
        SM_CYVIRTUALSCREEN, SW_MINIMIZE, WM_CLOSE, WM_DESTROY, WM_INPUT, WNDCLASSEXW,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn SetProcessWorkingSetSize(
            h_process: *mut core::ffi::c_void,
            dw_minimum_working_set_size: usize,
            dw_maximum_working_set_size: usize,
        ) -> i32;
    }

    static ACCUM_DX: AtomicI64 = AtomicI64::new(0);
    static ACCUM_DY: AtomicI64 = AtomicI64::new(0);
    static PACKET_COUNT: AtomicU64 = AtomicU64::new(0);
    static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
    static RESET_ABS: AtomicBool = AtomicBool::new(true);
    static GAME_HWND: AtomicIsize = AtomicIsize::new(0);

    thread_local! {
        static LAST_ABS: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    }

    fn utf16_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn raw_input_wndproc(
        hwnd: HWND,
        msg: UINT,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_INPUT => {
                let mut raw: RAWINPUT = std::mem::zeroed();
                let mut size = size_of::<RAWINPUT>() as UINT;
                let res = GetRawInputData(
                    lparam as HRAWINPUT,
                    RID_INPUT,
                    &mut raw as *mut _ as _,
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as UINT,
                );

                if res != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE {
                    if !CAPTURE_ACTIVE.load(Ordering::Acquire) {
                        LAST_ABS.with(|c| c.set(None));
                        return 0;
                    }

                    let mouse = raw.data.mouse();
                    if (mouse.usFlags & MOUSE_MOVE_ABSOLUTE) == 0 {
                        let dx = mouse.lLastX as i64;
                        let dy = mouse.lLastY as i64;
                        if dx != 0 || dy != 0 {
                            ACCUM_DX.fetch_add(dx, Ordering::Relaxed);
                            ACCUM_DY.fetch_add(dy, Ordering::Relaxed);
                            PACKET_COUNT.fetch_add(1, Ordering::Relaxed);
                        }
                    } else {
                        // Virtual desktop / absolute pointing devices (e.g., RDP / tablet / VM)
                        let (metric_w, metric_h) = if (mouse.usFlags & MOUSE_VIRTUAL_DESKTOP) != 0 {
                            (SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN)
                        } else {
                            (SM_CXSCREEN, SM_CYSCREEN)
                        };
                        let w = GetSystemMetrics(metric_w).max(1) as f64;
                        let h = GetSystemMetrics(metric_h).max(1) as f64;
                        let ax = ((mouse.lLastX as f64 / 65535.0) * w).round() as i32;
                        let ay = ((mouse.lLastY as f64 / 65535.0) * h).round() as i32;

                        if RESET_ABS.swap(false, Ordering::AcqRel) {
                            LAST_ABS.with(|c| c.set(Some((ax, ay))));
                        } else {
                            LAST_ABS.with(|c| {
                                if let Some((px, py)) = c.get() {
                                    let dx = (ax - px) as i64;
                                    let dy = (ay - py) as i64;
                                    if dx != 0 || dy != 0 {
                                        ACCUM_DX.fetch_add(dx, Ordering::Relaxed);
                                        ACCUM_DY.fetch_add(dy, Ordering::Relaxed);
                                        PACKET_COUNT.fetch_add(1, Ordering::Relaxed);
                                    }
                                }
                                c.set(Some((ax, ay)));
                            });
                        }
                    }
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub struct RawInputEngine {
        active: bool,
        msg_hwnd: isize,
        thread: Option<JoinHandle<()>>,
    }

    impl RawInputEngine {
        pub fn start() -> Self {
            CAPTURE_ACTIVE.store(false, Ordering::Release);
            ACCUM_DX.store(0, Ordering::Release);
            ACCUM_DY.store(0, Ordering::Release);
            PACKET_COUNT.store(0, Ordering::Release);
            RESET_ABS.store(true, Ordering::Release);

            let (tx, rx) = mpsc::sync_channel::<(bool, isize)>(1);
            let thread = thread::Builder::new()
                .name("lite-aim-raw-input".to_string())
                .spawn(move || unsafe {
                    // Elevate thread priority to minimize latency on 1000-8000 Hz mice
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST as i32);

                    let hinstance = GetModuleHandleW(ptr::null());
                    let class_name = utf16_null("LiteAimRawInputMsgClass");
                    let wnd_title = utf16_null("LiteAimRawInputSink");

                    let wnd_class = WNDCLASSEXW {
                        cbSize: size_of::<WNDCLASSEXW>() as UINT,
                        style: 0,
                        lpfnWndProc: Some(raw_input_wndproc),
                        cbClsExtra: 0,
                        cbWndExtra: 0,
                        hInstance: hinstance,
                        hIcon: ptr::null_mut(),
                        hCursor: ptr::null_mut(),
                        hbrBackground: ptr::null_mut(),
                        lpszMenuName: ptr::null(),
                        lpszClassName: class_name.as_ptr(),
                        hIconSm: ptr::null_mut(),
                    };

                    // RegisterClassExW returns 0 on error (or if already registered on this process).
                    let _ = RegisterClassExW(&wnd_class);

                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        wnd_title.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        HWND_MESSAGE,
                        ptr::null_mut(),
                        hinstance,
                        ptr::null_mut(),
                    );

                    if hwnd.is_null() {
                        let _ = tx.send((false, 0));
                        return;
                    }

                    let rid = RAWINPUTDEVICE {
                        usUsagePage: HID_USAGE_PAGE_GENERIC,
                        usUsage: HID_USAGE_GENERIC_MOUSE,
                        dwFlags: RIDEV_INPUTSINK,
                        hwndTarget: hwnd,
                    };

                    let ok = RegisterRawInputDevices(
                        &rid,
                        1,
                        size_of::<RAWINPUTDEVICE>() as UINT,
                    ) != 0;

                    if !ok {
                        DestroyWindow(hwnd);
                        let _ = tx.send((false, 0));
                        return;
                    }

                    let _ = tx.send((true, hwnd as isize));

                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    let remove_rid = RAWINPUTDEVICE {
                        usUsagePage: HID_USAGE_PAGE_GENERIC,
                        usUsage: HID_USAGE_GENERIC_MOUSE,
                        dwFlags: RIDEV_REMOVE,
                        hwndTarget: ptr::null_mut(),
                    };
                    let _ = RegisterRawInputDevices(
                        &remove_rid,
                        1,
                        size_of::<RAWINPUTDEVICE>() as UINT,
                    );
                })
                .ok();

            let (active, msg_hwnd) = rx.recv().unwrap_or((false, 0));
            Self {
                active,
                msg_hwnd,
                thread,
            }
        }

        pub fn is_active(&self) -> bool {
            self.active
        }

        pub fn set_capture(&self, active: bool) {
            CAPTURE_ACTIVE.store(active, Ordering::Release);
            RESET_ABS.store(true, Ordering::Release);
            // Drain any stale deltas accumulated during state transitions
            ACCUM_DX.swap(0, Ordering::AcqRel);
            ACCUM_DY.swap(0, Ordering::AcqRel);
            PACKET_COUNT.swap(0, Ordering::Relaxed);
        }

        pub fn take_delta(&self) -> (i64, i64) {
            let dx = ACCUM_DX.swap(0, Ordering::AcqRel);
            let dy = ACCUM_DY.swap(0, Ordering::AcqRel);
            (dx, dy)
        }

        pub fn take_packet_count(&self) -> u64 {
            PACKET_COUNT.swap(0, Ordering::Relaxed)
        }
    }

    impl Drop for RawInputEngine {
        fn drop(&mut self) {
            CAPTURE_ACTIVE.store(false, Ordering::Release);
            if self.msg_hwnd != 0 {
                unsafe {
                    PostMessageW(self.msg_hwnd as HWND, WM_CLOSE, 0, 0);
                }
            }
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        }
    }

    /// Returns `true` when the application window is active and not minimized.
    pub fn is_window_focused() -> bool {
        unsafe {
            let hwnd = GetActiveWindow();
            if !hwnd.is_null() {
                GAME_HWND.store(hwnd as isize, Ordering::Release);
            }
            !hwnd.is_null() && IsIconic(hwnd) == 0
        }
    }

    /// Returns `true` when the game window is currently minimized to the taskbar.
    pub fn is_window_minimized() -> bool {
        let hwnd = GAME_HWND.load(Ordering::Acquire) as HWND;
        if hwnd.is_null() {
            return false;
        }
        unsafe { IsIconic(hwnd) != 0 }
    }

    /// Minimizes the game window to enter Eco Hibernate mode.
    pub fn minimize_game_window() {
        unsafe {
            let active = GetActiveWindow();
            let hwnd = if !active.is_null() {
                GAME_HWND.store(active as isize, Ordering::Release);
                active
            } else {
                GAME_HWND.load(Ordering::Acquire) as HWND
            };
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_MINIMIZE);
            }
        }
    }

    /// Asks the Windows Memory Manager to trim unused physical RAM pages.
    /// Call once when entering Hibernate / Minimize (never in a tight loop).
    pub fn trim_process_working_set() -> bool {
        unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) != 0 }
    }

    /// Re-centers the invisible OS cursor inside the active client area.
    /// `SetCursorPos` never emits `WM_INPUT`, so raw deltas remain completely untouched.
    pub fn center_cursor_in_active_window() {
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd.is_null() {
                return;
            }
            let mut rect: RECT = std::mem::zeroed();
            if GetClientRect(hwnd, &mut rect) == 0 {
                return;
            }
            let mut center = POINT {
                x: (rect.right - rect.left) / 2,
                y: (rect.bottom - rect.top) / 2,
            };
            if ClientToScreen(hwnd, &mut center) != 0 {
                SetCursorPos(center.x, center.y);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct RawInputEngine;

    impl RawInputEngine {
        pub fn start() -> Self {
            Self
        }
        pub fn is_active(&self) -> bool {
            false
        }
        pub fn set_capture(&self, _active: bool) {}
        pub fn take_delta(&self) -> (i64, i64) {
            (0, 0)
        }
        pub fn take_packet_count(&self) -> u64 {
            0
        }
    }

    pub fn is_window_focused() -> bool {
        true
    }

    pub fn is_window_minimized() -> bool {
        false
    }

    pub fn minimize_game_window() {}

    pub fn trim_process_working_set() -> bool {
        true
    }

    pub fn center_cursor_in_active_window() {}
}

pub use imp::{
    center_cursor_in_active_window, is_window_focused, is_window_minimized, minimize_game_window,
    trim_process_working_set, RawInputEngine,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_input_engine_lifecycle_smoke() {
        let engine = RawInputEngine::start();
        if cfg!(windows) {
            assert!(
                engine.is_active(),
                "expected Win32 RawInputEngine to register successfully"
            );
        }
        engine.set_capture(true);
        assert_eq!(engine.take_delta(), (0, 0));
        let _ = engine.take_packet_count();
        engine.set_capture(false);
        drop(engine);
    }

    #[test]
    fn trim_working_set_succeeds_on_windows() {
        if cfg!(windows) {
            assert!(trim_process_working_set());
        }
    }
}
