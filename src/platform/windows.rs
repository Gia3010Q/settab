//! Win32 adapter. Target windows are identified by both HWND and PID and are
//! revalidated before each operation. All calls belong on the GUI thread.
//!
//! The original App resized ordinary framed windows: its custom titlebar helper
//! was never wired into the App. This adapter preserves native frames too.
use std::collections::HashMap;
use std::marker::PhantomData;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::rc::Rc;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::model::{AppResult, Monitor, Rect, Size, WindowId, WindowInfo};

const TARGET_EXE: &str = "RobloxPlayerBeta.exe";
fn hwnd(id: WindowId) -> HWND { id.handle as HWND }
fn win_error(operation: &str) -> String {
    let code = unsafe { GetLastError() };
    format!("{operation}: {} (Win32 {code})", std::io::Error::from_raw_os_error(code as i32))
}
fn rect_from_native(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top }
}
fn window_rect(handle: HWND) -> AppResult<Rect> {
    let mut r: RECT = unsafe { zeroed() };
    if unsafe { GetWindowRect(handle, &mut r) } == 0 {
        Err(win_error("GetWindowRect"))
    } else { Ok(rect_from_native(r)) }
}
struct ProcessHandle(HANDLE);
impl Drop for ProcessHandle {
    fn drop(&mut self) { if !self.0.is_null() { unsafe { CloseHandle(self.0); } } }
}
fn process_basename(pid: u32) -> AppResult<String> {
    let process = ProcessHandle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) });
    if process.0.is_null() { return Err(win_error("OpenProcess (query only)")); }
    let mut buffer = vec![0u16; 32768];
    let mut length = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &mut length) } == 0 {
        return Err(win_error("QueryFullProcessImageNameW"));
    }
    if length as usize > buffer.len() { return Err("Process image path exceeds buffer".into()); }
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    Ok(path.rsplit(['\\', '/']).next().unwrap_or("").to_string())
}
fn validate_window(id: WindowId) -> AppResult<()> {
    if unsafe { IsWindow(hwnd(id)) } == 0 { return Err("Cửa sổ đã đóng; hãy quét lại danh sách".into()); }
    let mut pid = 0;
    if unsafe { GetWindowThreadProcessId(hwnd(id), &mut pid) } == 0 {
        return Err(win_error("GetWindowThreadProcessId"));
    }
    if pid != id.pid { return Err("HWND đã được dùng lại bởi tiến trình khác; hãy quét lại".into()); }
    if !process_basename(pid)?.eq_ignore_ascii_case(TARGET_EXE) {
        return Err("Cửa sổ không còn thuộc RobloxPlayerBeta.exe".into());
    }
    Ok(())
}
fn window_title(handle: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(handle) }.clamp(0, 32767);
    let mut data = vec![0u16; length as usize + 1];
    let n = unsafe { GetWindowTextW(handle, data.as_mut_ptr(), data.len() as i32) }.max(0);
    String::from_utf16_lossy(&data[..n as usize])
}
fn get_style(handle: HWND) -> AppResult<isize> {
    unsafe { SetLastError(0); }
    let value = unsafe { GetWindowLongPtrW(handle, GWL_STYLE) };
    if value == 0 && unsafe { GetLastError() } != 0 {
        Err(win_error("GetWindowLongPtrW"))
    } else { Ok(value) }
}
fn set_style(handle: HWND, value: isize) -> AppResult<()> {
    unsafe { SetLastError(0); }
    if unsafe { SetWindowLongPtrW(handle, GWL_STYLE, value) } == 0 && unsafe { GetLastError() } != 0 {
        Err(win_error("SetWindowLongPtrW (Roblox có thể chạy ở quyền cao hơn SetTab)"))
    } else { Ok(()) }
}
fn position(handle: HWND, r: Rect, flags: SET_WINDOW_POS_FLAGS) -> AppResult<()> {
    if unsafe { SetWindowPos(handle, null_mut(), r.x, r.y, r.width, r.height,
        SWP_NOZORDER | SWP_NOACTIVATE | flags) } == 0 {
        Err(win_error("SetWindowPos"))
    } else { Ok(()) }
}
unsafe extern "system" fn enum_window(handle: HWND, parameter: LPARAM) -> BOOL {
    if IsWindowVisible(handle) == 0 { return 1; }
    let out = &mut *(parameter as *mut Vec<WindowInfo>);
    let mut pid = 0;
    if GetWindowThreadProcessId(handle, &mut pid) == 0 { return 1; }
    // Access-denied, system, and unrelated processes are expected scan results.
    if !process_basename(pid).map(|n| n.eq_ignore_ascii_case(TARGET_EXE)).unwrap_or(false) { return 1; }
    let title = window_title(handle);
    if title.is_empty() { return 1; }
    if let Ok(rect) = window_rect(handle) {
        out.push(WindowInfo { id: WindowId { handle: handle as isize, pid },
            title, rect });
    }
    1
}
unsafe extern "system" fn enum_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, parameter: LPARAM) -> BOOL {
    let out = &mut *(parameter as *mut Vec<Monitor>);
    let mut info: MONITORINFOEXW = zeroed();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(monitor, &mut info.monitorInfo) != 0 {
        let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
        let mut name = String::from_utf16_lossy(&info.szDevice[..end]);
        if info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0 { name.push_str(" (primary)"); }
        out.push(Monitor { name, work: rect_from_native(info.monitorInfo.rcWork) });
    }
    1
}
struct SavedWindow {
    style: isize,
    rect: Rect,
    placement: WINDOWPLACEMENT,
}
/// Rc phantom prevents moving the backend between threads.
pub struct NativeBackend {
    saved: HashMap<WindowId, SavedWindow>,
    _gui_thread: PhantomData<Rc<()>>,
}
impl NativeBackend {
    pub fn new() -> AppResult<Self> {
        Ok(Self { saved: HashMap::new(), _gui_thread: PhantomData })
    }
    pub fn list_windows(&self) -> AppResult<Vec<WindowInfo>> {
        let mut result: Vec<WindowInfo> = Vec::new();
        if unsafe { EnumWindows(Some(enum_window), &mut result as *mut Vec<WindowInfo> as LPARAM) } == 0 {
            return Err(win_error("EnumWindows"));
        }
        result.sort_by_key(|w| (w.id.pid, w.id.handle));
        Ok(result)
    }
    pub fn monitors(&self) -> AppResult<Vec<Monitor>> {
        let mut result: Vec<Monitor> = Vec::new();
        if unsafe { EnumDisplayMonitors(null_mut(), null(), Some(enum_monitor),
            &mut result as *mut Vec<Monitor> as LPARAM) } == 0 {
            return Err(win_error("EnumDisplayMonitors"));
        }
        result.sort_by_key(|m| !m.name.ends_with(" (primary)"));
        if result.is_empty() { Err("Windows did not report any monitor work area".into()) }
        else { Ok(result) }
    }
    fn remember(&mut self, id: WindowId) -> AppResult<()> {
        if self.saved.contains_key(&id) { return Ok(()); }
        validate_window(id)?;
        let style = get_style(hwnd(id))?;
        let rect = window_rect(hwnd(id))?;
        let mut placement: WINDOWPLACEMENT = unsafe { zeroed() };
        placement.length = size_of::<WINDOWPLACEMENT>() as u32;
        if unsafe { GetWindowPlacement(hwnd(id), &mut placement) } == 0 {
            return Err(win_error("GetWindowPlacement"));
        }
        self.saved.insert(id, SavedWindow { style, rect, placement });
        Ok(())
    }
    /// Width/height are outer window pixels. Apply keeps the window's current
    /// position (original `apply_size`: GetWindowRect x/y, then resize).
    pub fn apply(&mut self, id: WindowId, size: Size) -> AppResult<()> {
        size.validate()?;
        validate_window(id)?;
        unsafe { ShowWindow(hwnd(id), SW_RESTORE); }
        let current = window_rect(hwnd(id))?;
        self.place(id, Rect { x: current.x, y: current.y, width: size.width, height: size.height })
    }
    /// Grid/Cascade target: position and outer size in one step.
    pub fn move_window(&mut self, id: WindowId, rect: Rect) -> AppResult<()> {
        if rect.width <= 0 || rect.height <= 0
            || rect.x.checked_add(rect.width).is_none() || rect.y.checked_add(rect.height).is_none() {
            return Err("Invalid target window rectangle".into());
        }
        self.place(id, rect)
    }
    /// Same sequence as the original `modify_roblox_window(hwnd, x, y, w, h)`:
    /// strip the frame, ONE SetWindowPos with position and size while the
    /// window is frameless, then give the frame back with NOMOVE|NOSIZE.
    /// Resizing again after the frame returns lets Roblox enforce its minimum
    /// window size, which is why Grid/Cascade previously did not shrink.
    fn place(&mut self, id: WindowId, rect: Rect) -> AppResult<()> {
        validate_window(id)?;
        let newly_saved = !self.saved.contains_key(&id);
        self.remember(id)?;
        let result = (|| {
            unsafe { ShowWindow(hwnd(id), SW_RESTORE); }
            let before = get_style(hwnd(id))?;
            let stripped = ((before as u32) & !(WS_CAPTION | WS_THICKFRAME | WS_BORDER)) | WS_POPUP;
            set_style(hwnd(id), stripped as isize)?;
            let resize = position(hwnd(id), rect, SWP_FRAMECHANGED | SWP_SHOWWINDOW);
            // Do not leave borderless windows behind, including on a failed resize.
            let restore_style = set_style(hwnd(id), before).and_then(|_| {
                position(hwnd(id), Rect { x: 0, y: 0, width: 0, height: 0 },
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW)
            });
            match (resize, restore_style) {
                (Ok(()), Ok(())) => Ok(()),
                (Err(a), Err(b)) => Err(format!("{a}; restoring the native frame failed: {b}")),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        })();
        if let Err(error) = result {
            if newly_saved {
                if let Err(rollback) = self.restore(id) {
                    return Err(format!("{error}; restoring the original window failed: {rollback}"));
                }
            }
            return Err(error);
        }
        Ok(())
    }
    pub fn focus(&self, id: WindowId) -> AppResult<()> {
        validate_window(id)?;
        unsafe { ShowWindow(hwnd(id), SW_RESTORE); }
        if unsafe { SetForegroundWindow(hwnd(id)) } == 0 {
            Err("Windows từ chối chuyển cửa sổ lên trước; hãy bấm biểu tượng Roblox trên taskbar".into())
        } else { Ok(()) }
    }
    pub fn restore(&mut self, id: WindowId) -> AppResult<()> {
        let Some(saved) = self.saved.get(&id) else { return Ok(()); };
        if let Err(error) = validate_window(id) {
            // Keep entries on a transient access-denied failure, but discard HWNDs
            // whose process has ended or whose handle has been reused.
            let mut pid = 0;
            if unsafe { IsWindow(hwnd(id)) } == 0
                || unsafe { GetWindowThreadProcessId(hwnd(id), &mut pid) } == 0 || pid != id.pid {
                self.saved.remove(&id);
            }
            return Err(error);
        }
        set_style(hwnd(id), saved.style)?;
        position(hwnd(id), saved.rect, SWP_FRAMECHANGED)?;
        if unsafe { SetWindowPlacement(hwnd(id), &saved.placement) } == 0 {
            return Err(win_error("SetWindowPlacement (restore original state)"));
        }
        self.saved.remove(&id);
        Ok(())
    }
    pub fn restore_all(&mut self) -> AppResult<()> {
        let ids: Vec<_> = self.saved.keys().copied().collect();
        let mut errors = Vec::new();
        for id in ids {
            let mut pid = 0;
            if unsafe { IsWindow(hwnd(id)) } == 0
                || unsafe { GetWindowThreadProcessId(hwnd(id), &mut pid) } == 0 || pid != id.pid {
                self.saved.remove(&id);
                continue;
            }
            if let Err(e) = self.restore(id) { errors.push(format!("PID {}: {e}", id.pid)); }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
    }
}
impl Drop for NativeBackend {
    fn drop(&mut self) { let _ = self.restore_all(); }
}
