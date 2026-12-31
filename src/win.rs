use std::ffi::c_void;

pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HANDLE = *mut c_void;
pub type WndProc = Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>;
pub type HookProc = Option<unsafe extern "system" fn(i32, usize, isize) -> isize>;

#[repr(C)] #[derive(Clone, Copy, Default)] pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
impl RECT {
    pub const EMPTY: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    pub fn contains(&self, p: POINT) -> bool { p.x >= self.left && p.x < self.right && p.y >= self.top && p.y < self.bottom }
}
#[repr(C)] pub struct BITMAPINFOHEADER {
    pub biSize: u32, pub biWidth: i32, pub biHeight: i32, pub biPlanes: u16, pub biBitCount: u16,
    pub biCompression: u32, pub biSizeImage: u32, pub biX: i32, pub biY: i32, pub biClrUsed: u32, pub biClrImportant: u32,
}
impl Default for BITMAPINFOHEADER { fn default() -> Self { unsafe { std::mem::zeroed() } } }
#[repr(C)] pub struct BLENDFUNCTION { pub op: u8, pub flags: u8, pub alpha: u8, pub format: u8 }
#[repr(C)] #[derive(Default)] pub struct MONITORINFO { pub cbSize: u32, pub rcMonitor: RECT, pub rcWork: RECT, pub dwFlags: u32 }
#[repr(C)] pub struct MSLLHOOKSTRUCT { pub pt: POINT, pub mouseData: u32, pub flags: u32, pub time: u32, pub dwExtraInfo: usize }
#[repr(C)] pub struct MSG { pub hwnd: HWND, pub message: u32, pub wParam: usize, pub lParam: isize, pub time: u32, pub pt: POINT }
impl Default for MSG { fn default() -> Self { unsafe { std::mem::zeroed() } } }
#[repr(C)] pub struct WNDCLASSW {
    pub style: u32, pub lpfnWndProc: WndProc, pub cbClsExtra: i32, pub cbWndExtra: i32, pub hInstance: HANDLE,
    pub hIcon: HANDLE, pub hCursor: HANDLE, pub hbrBackground: HANDLE, pub lpszMenuName: *const u16, pub lpszClassName: *const u16,
}
impl Default for WNDCLASSW { fn default() -> Self { unsafe { std::mem::zeroed() } } }

#[link(name = "user32")]
extern "system" {
    pub fn GetAncestor(a0: HWND, a1: u32) -> HWND;
    pub fn SetFocus(a0: HWND) -> HWND;
    pub fn AttachThreadInput(a0: u32, a1: u32, a2: i32) -> i32;
    pub fn IsClipboardFormatAvailable(a0: u32) -> i32;
    pub fn GetDC(a0: HWND) -> HDC;
    pub fn ReleaseDC(a0: HWND, a1: HDC) -> i32;
    pub fn DrawTextW(a0: HDC, a1: *const u16, a2: i32, a3: *mut RECT, a4: u32) -> i32;
    pub fn UpdateLayeredWindow(a0: HWND, a1: HDC, a2: *const POINT, a3: *const POINT, a4: HDC, a5: *const POINT, a6: u32, a7: *const BLENDFUNCTION, a8: u32) -> i32;
    pub fn GetMonitorInfoW(a0: HANDLE, a1: *mut MONITORINFO) -> i32;
    pub fn MonitorFromPoint(a0: POINT, a1: u32) -> HANDLE;
    pub fn CreateWindowExW(a0: u32, a1: *const u16, a2: *const u16, a3: u32, a4: i32, a5: i32, a6: i32, a7: i32, a8: HWND, a9: HANDLE, a10: HANDLE, a11: *mut c_void) -> HWND;
    pub fn DestroyWindow(a0: HWND) -> i32;
    pub fn ShowWindow(a0: HWND, a1: i32) -> i32;
    pub fn SetTimer(a0: HWND, a1: usize, a2: u32, a3: *const c_void) -> usize;
    pub fn KillTimer(a0: HWND, a1: usize) -> i32;
    pub fn RegisterHotKey(a0: HWND, a1: i32, a2: u32, a3: u32) -> i32;
    pub fn UnregisterHotKey(a0: HWND, a1: i32) -> i32;
    pub fn DefWindowProcW(a0: HWND, a1: u32, a2: usize, a3: isize) -> isize;
    pub fn GetClassNameW(a0: HWND, a1: *mut u16, a2: i32) -> i32;
    pub fn FindWindowW(a0: *const u16, a1: *const u16) -> HWND;
    pub fn FindWindowExW(a0: HWND, a1: HWND, a2: *const u16, a3: *const u16) -> HWND;
    pub fn SetForegroundWindow(a0: HWND) -> i32;
    pub fn keybd_event(a0: u8, a1: u8, a2: u32, a3: usize);
    pub fn mouse_event(a0: u32, a1: u32, a2: u32, a3: u32, a4: usize);
    pub fn SetCursorPos(a0: i32, a1: i32) -> i32;
    pub fn PostMessageW(a0: HWND, a1: u32, a2: usize, a3: isize) -> i32;
    pub fn PostQuitMessage(a0: i32);
    pub fn WindowFromPoint(a0: POINT) -> HWND;
    pub fn GetParent(a0: HWND) -> HWND;
    pub fn ScreenToClient(a0: HWND, a1: *mut POINT) -> i32;
    pub fn GetWindowThreadProcessId(a0: HWND, a1: *mut u32) -> u32;
    pub fn SendMessageTimeoutW(a0: HWND, a1: u32, a2: usize, a3: isize, a4: u32, a5: u32, a6: *mut usize) -> isize;
    pub fn PostThreadMessageW(a0: u32, a1: u32, a2: usize, a3: isize) -> i32;
    pub fn GetAsyncKeyState(a0: i32) -> i16;
    pub fn CallNextHookEx(a0: HANDLE, a1: i32, a2: usize, a3: isize) -> isize;
    pub fn SetWindowsHookExW(a0: i32, a1: HookProc, a2: HANDLE, a3: u32) -> HANDLE;
    pub fn UnhookWindowsHookEx(a0: HANDLE) -> i32;
    pub fn SetProcessDpiAwarenessContext(a0: isize) -> i32;
    pub fn GetDpiForSystem() -> u32;
    pub fn LoadCursorW(a0: HANDLE, a1: *const u16) -> HANDLE;
    pub fn RegisterClassW(a0: *const WNDCLASSW) -> u16;
    pub fn GetMessageW(a0: *mut MSG, a1: HWND, a2: u32, a3: u32) -> i32;
    pub fn DispatchMessageW(a0: *const MSG) -> isize;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(a0: HDC) -> HDC;
    pub fn CreateDIBSection(a0: HDC, a1: *const BITMAPINFOHEADER, a2: u32, a3: *mut *mut c_void, a4: HANDLE, a5: u32) -> HANDLE;
    pub fn SelectObject(a0: HDC, a1: HANDLE) -> HANDLE;
    pub fn DeleteObject(a0: HANDLE) -> i32;
    pub fn DeleteDC(a0: HDC) -> i32;
    pub fn GdiFlush() -> i32;
    pub fn BitBlt(a0: HDC, a1: i32, a2: i32, a3: i32, a4: i32, a5: HDC, a6: i32, a7: i32, a8: u32) -> i32;
    pub fn CreateFontW(a0: i32, a1: i32, a2: i32, a3: i32, a4: i32, a5: u32, a6: u32, a7: u32, a8: u32, a9: u32, a10: u32, a11: u32, a12: u32, a13: *const u16) -> HANDLE;
    pub fn SetTextColor(a0: HDC, a1: u32) -> u32;
    pub fn SetBkMode(a0: HDC, a1: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(a0: *const u16) -> HANDLE;
    pub fn OpenProcess(a0: u32, a1: i32, a2: u32) -> HANDLE;
    pub fn VirtualAllocEx(a0: HANDLE, a1: *mut c_void, a2: usize, a3: u32, a4: u32) -> *mut c_void;
    pub fn VirtualFreeEx(a0: HANDLE, a1: *mut c_void, a2: usize, a3: u32) -> i32;
    pub fn WriteProcessMemory(a0: HANDLE, a1: *mut c_void, a2: *const c_void, a3: usize, a4: *mut usize) -> i32;
    pub fn CloseHandle(a0: HANDLE) -> i32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn CreateMutexW(a0: *const c_void, a1: i32, a2: *const u16) -> HANDLE;
    pub fn GetLastError() -> u32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn SHGetFolderPathW(a0: HWND, a1: i32, a2: HANDLE, a3: u32, a4: *mut u16) -> i32;
    pub fn ShellExecuteW(a0: HWND, a1: *const u16, a2: *const u16, a3: *const u16, a4: *const u16, a5: i32) -> HANDLE;
}
