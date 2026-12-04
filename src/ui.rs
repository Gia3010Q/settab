//! Native Win32 reconstruction of the original scrolling Tkinter interface.
//! No Python runtime, background GUI threads, network requests or game injection.
#[cfg(not(target_os = "windows"))]
pub fn run(_path: std::path::PathBuf) -> settab::model::AppResult<()> {
    settab::platform::unsupported()
}

#[cfg(target_os = "windows")]
pub use native::{run, show_error};

#[cfg(target_os = "windows")]
mod native {
    use std::cell::RefCell;
    use std::mem::{size_of, zeroed};
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};

    use settab::config::Config;
    use settab::layout::{arrange, Layout};
    use settab::logging::Logger;
    use settab::model::{AppResult, Monitor, Size, WindowId, WindowInfo};
    use settab::platform::NativeBackend;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::SystemServices::{SS_LEFT, SS_RIGHT};
    use windows_sys::Win32::UI::Controls::{
        SetScrollInfo, DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
    };
    use windows_sys::Win32::UI::HiDpi::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const BACKGROUND: u32 = rgb(7, 11, 20);
    const SURFACE: u32 = rgb(17, 24, 39);
    const FIELD: u32 = rgb(28, 37, 54);
    const BORDER: u32 = rgb(58, 74, 106);
    const TEXT: u32 = rgb(241, 245, 249);
    const MUTED: u32 = rgb(148, 163, 184);
    const ACCENT: u32 = rgb(99, 102, 241);
    const GREEN: u32 = rgb(16, 185, 129);
    const ORANGE: u32 = rgb(245, 158, 11);
    const RED: u32 = rgb(239, 68, 68);
    const CONTENT_HEIGHT: i32 = 946;
    const STATUS_HEIGHT: i32 = 30;
    const ID_SCAN: usize = 100;
    const ID_LIST: usize = 101;
    const ID_SELECTION: usize = 102;
    const ID_WIDTH: usize = 103;
    const ID_HEIGHT: usize = 104;
    const ID_PRESET1: usize = 105;
    const ID_PRESET2: usize = 106;
    const ID_PRESET3: usize = 107;
    const ID_FULLSCREEN: usize = 108;
    const ID_APPLY: usize = 109;
    const ID_ALL: usize = 110;
    const ID_AUTO: usize = 111;
    const ID_INTERVAL: usize = 112;
    const ID_COLUMNS: usize = 113;
    const ID_CASCADE: usize = 114;
    const ID_GRID: usize = 115;
    const ID_TOP: usize = 116;
    const ID_MONITOR: usize = 117;
    const ID_SAVE: usize = 118;
    const ID_RESTORE: usize = 119;
    const ID_COUNT: usize = 120;
    const ID_BADGE: usize = 121;
    const ID_STATUS: usize = 122;
    const TIMER: usize = 1;
    const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | (g << 8) | (b << 16) }
    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
    fn error(operation: &str) -> String {
        let code = unsafe { GetLastError() };
        format!("{operation}: {} (Win32 {code})", std::io::Error::from_raw_os_error(code as i32))
    }
    unsafe fn set_text(handle: HWND, text: &str) { SetWindowTextW(handle, wide(text).as_ptr()); }
    fn get_text(handle: HWND) -> String {
        let length = unsafe { GetWindowTextLengthW(handle) }.clamp(0, 4096);
        let mut buffer = vec![0u16; length as usize + 1];
        let n = unsafe { GetWindowTextW(handle, buffer.as_mut_ptr(), buffer.len() as i32) }.max(0);
        String::from_utf16_lossy(&buffer[..n as usize])
    }
    pub fn show_error(message: &str) {
        unsafe { MessageBoxW(null_mut(), wide(message).as_ptr(), wide("SetTab — Lỗi").as_ptr(), MB_OK | MB_ICONERROR); }
    }
    #[derive(Clone, Copy)]
    enum Font { Normal, Heading, Brand }
    struct Theme {
        background: HBRUSH,
        surface: HBRUSH,
        field: HBRUSH,
        normal: HFONT,
        heading: HFONT,
        brand: HFONT,
    }
    impl Theme {
        fn new(dpi: u32) -> Self {
            unsafe fn font(pixels: i32, weight: i32, dpi: u32) -> HFONT {
                CreateFontW(-(pixels * dpi as i32 / 96), 0, 0, 0, weight, 0, 0, 0,
                    DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
                    CLEARTYPE_QUALITY as u32, DEFAULT_PITCH as u32, wide("Segoe UI").as_ptr())
            }
            unsafe { Self { background: CreateSolidBrush(BACKGROUND), surface: CreateSolidBrush(SURFACE),
                field: CreateSolidBrush(FIELD), normal: font(13, FW_NORMAL as i32, dpi),
                heading: font(15, FW_BOLD as i32, dpi), brand: font(23, FW_BOLD as i32, dpi) } }
        }
        fn font(&self, role: Font) -> HFONT {
            let handle = match role { Font::Normal => self.normal, Font::Heading => self.heading, Font::Brand => self.brand };
            if handle.is_null() { unsafe { GetStockObject(DEFAULT_GUI_FONT) } } else { handle }
        }
    }
    impl Drop for Theme {
        fn drop(&mut self) {
            unsafe {
                for brush in [self.background, self.surface, self.field] { if !brush.is_null() { DeleteObject(brush); } }
                for font in [self.normal, self.heading, self.brand] { if !font.is_null() { DeleteObject(font); } }
            }
        }
    }
    #[derive(Clone, Copy)]
    enum Align { Fixed, Grow, Right }
    struct Control { id: usize, handle: HWND, x: i32, y: i32, width: i32, height: i32, align: Align, font: Font }
    struct App {
        hwnd: HWND,
        path: PathBuf,
        config: Config,
        backend: NativeBackend,
        logger: Option<Logger>,
        controls: Vec<Control>,
        windows: Vec<WindowInfo>,
        monitors: Vec<Monitor>,
        selected: Option<WindowId>,
        auto: bool,
        next_refresh: Instant,
        next_auto: Instant,
        scroll: i32,
        dpi: u32,
        status_color: u32,
    }
    /// Mutable application state is borrowed only with try_borrow_mut inside
    /// WndProc: synchronous nested Win32 messages cannot alias a Rust &mut App.
    struct State { app: RefCell<App>, theme: RefCell<Theme> }
    impl App {
        fn handle(&self, id: usize) -> HWND {
            self.controls.iter().find(|c| c.id == id).map(|c| c.handle).unwrap_or(null_mut())
        }
        fn scaled(&self, value: i32) -> i32 { (value as i64 * i64::from(self.dpi) / 96) as i32 }
        fn unscaled(&self, value: i32) -> i32 { (i64::from(value) * 96 / i64::from(self.dpi)) as i32 }
        #[allow(clippy::too_many_arguments)]
        fn add(&mut self, theme: &Theme, id: usize, class: &str, text: &str, style: u32,
            x: i32, y: i32, width: i32, height: i32, align: Align, font: Font) -> AppResult<()> {
            let handle = unsafe { CreateWindowExW(0, wide(class).as_ptr(), wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, self.hwnd, id as HMENU,
                GetModuleHandleW(null()), null()) };
            if handle.is_null() { return Err(error(&format!("CreateWindowExW ({class})"))); }
            unsafe { SendMessageW(handle, WM_SETFONT, theme.font(font) as WPARAM, 1); }
            self.controls.push(Control { id, handle, x, y, width, height, align, font });
            Ok(())
        }
        #[allow(clippy::too_many_arguments)]
        fn label(&mut self, theme: &Theme, text: &str, x: i32, y: i32, w: i32, font: Font) -> AppResult<()> {
            let id = 1000 + self.controls.len();
            self.add(theme, id, "STATIC", text, SS_LEFT, x, y, w, 22, Align::Grow, font)
        }
        #[allow(clippy::too_many_arguments)]
        fn button(&mut self, theme: &Theme, id: usize, text: &str, x: i32, y: i32, w: i32, align: Align) -> AppResult<()> {
            self.add(theme, id, "BUTTON", text, WS_TABSTOP | BS_OWNERDRAW as u32,
                x, y, w, 32, align, Font::Normal)
        }
        fn edit(&mut self, theme: &Theme, id: usize, text: &str, x: i32, y: i32, w: i32) -> AppResult<()> {
            self.add(theme, id, "EDIT", text, WS_TABSTOP | WS_BORDER | ES_CENTER as u32 | ES_NUMBER as u32 | ES_AUTOHSCROLL as u32,
                x, y, w, 28, Align::Fixed, Font::Normal)?;
            unsafe { SendMessageW(self.handle(id), EM_SETLIMITTEXT, 10, 0); }
            Ok(())
        }
        fn build(&mut self, theme: &Theme) -> AppResult<()> {
            self.label(theme, "GIA YÊU EM", 28, 14, 270, Font::Brand)?;
            self.label(theme, "🎵  tiktok: Gia Roblox", 28, 48, 270, Font::Normal)?;
            self.label(theme, "v2.1 · Rust", 28, 70, 180, Font::Normal)?;
            self.button(theme, ID_TOP, "ALWAYS TOP: OFF", 342, 30, 150, Align::Right)?;
            self.label(theme, "🎮  Detected Windows", 28, 113, 360, Font::Heading)?;
            self.label(theme, &format!("Tự động làm mới mỗi {} giây", self.config.refresh_secs),
                28, 139, 360, Font::Normal)?;
            self.add(theme, ID_COUNT, "STATIC", "0 Windows", SS_LEFT, 28, 173, 300, 22, Align::Grow, Font::Normal)?;
            self.button(theme, ID_SCAN, "🔍  Quét", 386, 164, 106, Align::Right)?;
            self.add(theme, ID_LIST, "LISTBOX", "", WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32,
                28, 204, 464, 91, Align::Grow, Font::Normal)?;
            self.label(theme, "CỬA SỔ ĐANG CHỌN", 28, 303, 400, Font::Normal)?;
            self.add(theme, ID_SELECTION, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                28, 329, 464, 220, Align::Grow, Font::Normal)?;
            self.label(theme, "📐  Window Size", 28, 383, 400, Font::Heading)?;
            self.label(theme, "Đặt kích thước pixel cho cửa sổ Roblox", 28, 409, 430, Font::Normal)?;
            self.label(theme, "WIDTH", 28, 443, 110, Font::Normal)?;
            self.edit(theme, ID_WIDTH, &self.config.size.width.to_string(), 28, 467, 120)?;
            self.label(theme, "×", 164, 470, 24, Font::Heading)?;
            self.label(theme, "HEIGHT", 196, 443, 110, Font::Normal)?;
            self.edit(theme, ID_HEIGHT, &self.config.size.height.to_string(), 196, 467, 120)?;
            self.label(theme, "pixels", 330, 470, 110, Font::Normal)?;
            self.label(theme, "PRESET NHANH", 28, 507, 430, Font::Normal)?;
            self.button(theme, ID_PRESET1, "600×400", 28, 533, 106, Align::Fixed)?;
            self.button(theme, ID_PRESET2, "800×450", 146, 533, 106, Align::Fixed)?;
            self.button(theme, ID_PRESET3, "1280×720", 264, 533, 106, Align::Fixed)?;
            self.button(theme, ID_FULLSCREEN, "Fullscreen", 382, 533, 110, Align::Grow)?;
            self.label(theme, "⚡  Actions", 28, 597, 430, Font::Heading)?;
            self.label(theme, "Áp dụng kích thước hoặc bật chế độ tự động", 28, 623, 450, Font::Normal)?;
            self.button(theme, ID_APPLY, "Apply", 28, 653, 140, Align::Fixed)?;
            self.button(theme, ID_ALL, "Apply All", 180, 653, 140, Align::Fixed)?;
            self.button(theme, ID_AUTO, "▶  Start Auto", 332, 653, 160, Align::Grow)?;
            self.label(theme, "Interval:", 28, 702, 76, Font::Normal)?;
            self.edit(theme, ID_INTERVAL, &self.config.interval_secs.to_string(), 108, 696, 64)?;
            self.label(theme, "giây", 184, 702, 70, Font::Normal)?;
            self.add(theme, ID_BADGE, "STATIC", "IDLE", SS_RIGHT, 352, 702, 140, 22, Align::Right, Font::Heading)?;
            self.label(theme, "⊞  Arrange Windows", 28, 757, 430, Font::Heading)?;
            self.label(theme, "Sắp xếp nhiều cửa sổ Roblox trên màn hình", 28, 783, 450, Font::Normal)?;
            self.label(theme, "Số cột mỗi hàng:", 28, 818, 140, Font::Normal)?;
            self.edit(theme, ID_COLUMNS, &self.config.columns.to_string(), 176, 812, 60)?;
            self.label(theme, "cột", 248, 818, 70, Font::Normal)?;
            self.add(theme, ID_MONITOR, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                322, 814, 170, 180, Align::Grow, Font::Normal)?;
            self.button(theme, ID_CASCADE, "🗂  Cascade Stack", 28, 852, 226, Align::Fixed)?;
            self.button(theme, ID_GRID, "⊞  Grid Rows", 266, 852, 226, Align::Grow)?;
            self.button(theme, ID_SAVE, "Lưu cấu hình", 28, 904, 226, Align::Fixed)?;
            self.button(theme, ID_RESTORE, "Khôi phục cửa sổ", 266, 904, 226, Align::Grow)?;
            self.add(theme, ID_STATUS, "STATIC", "●  Ready to operate", SS_LEFT,
                12, 0, 496, 24, Align::Grow, Font::Normal)?;
            self.update_monitors()?;
            self.set_top(self.config.always_on_top)?;
            self.refresh(true)?;
            self.resize();
            Ok(())
        }
        fn status(&mut self, text: &str, color: u32) {
            self.status_color = color;
            unsafe { set_text(self.handle(ID_STATUS), &format!("●  {text}")); }
            if let Some(log) = &mut self.logger {
                let level = if color == RED { "ERROR" } else if color == ORANGE { "WARN" } else { "INFO" };
                if let Err(e) = log.log(level, text) { eprintln!("SetTab log: {e}"); }
            }
        }
        fn report(&mut self, result: AppResult<()>) {
            if let Err(e) = result {
                self.status(&e, RED);
                unsafe { MessageBoxW(self.hwnd, wide(&e).as_ptr(), wide("Lỗi").as_ptr(), MB_OK | MB_ICONERROR); }
            }
        }
        fn read_settings(&self) -> AppResult<Config> {
            let mut config = self.config.clone();
            let number = |id, label: &str| -> AppResult<u64> {
                get_text(self.handle(id)).trim().parse::<u64>()
                    .map_err(|_| format!("Vui lòng nhập số hợp lệ cho {label}!"))
            };
            config.size.width = i32::try_from(number(ID_WIDTH, "WIDTH")?).map_err(|_| "WIDTH quá lớn")?;
            config.size.height = i32::try_from(number(ID_HEIGHT, "HEIGHT")?).map_err(|_| "HEIGHT quá lớn")?;
            config.interval_secs = number(ID_INTERVAL, "Interval")?;
            config.columns = usize::try_from(number(ID_COLUMNS, "Số cột")?).map_err(|_| "Số cột quá lớn")?;
            let monitor = unsafe { SendMessageW(self.handle(ID_MONITOR), CB_GETCURSEL, 0, 0) };
            if monitor < 0 { return Err("Hãy chọn màn hình".into()); }
            config.monitor = monitor as usize;
            config.validate()?;
            Ok(config)
        }
        fn save_settings(&mut self) -> AppResult<()> {
            // Keep the last file untouched when an edited field is invalid.
            let settings = self.read_settings()?;
            settings.save(&self.path)?;
            self.config = settings;
            Ok(())
        }
        fn update_monitors(&mut self) -> AppResult<()> {
            self.monitors = self.backend.monitors()?;
            unsafe {
                let control = self.handle(ID_MONITOR);
                SendMessageW(control, CB_RESETCONTENT, 0, 0);
                for (index, monitor) in self.monitors.iter().enumerate() {
                    let label = format!("Monitor {} · {}×{}", index + 1, monitor.work.width, monitor.work.height);
                    if SendMessageW(control, CB_ADDSTRING, 0, wide(&label).as_ptr() as LPARAM) < 0 {
                        return Err("Không thể thêm màn hình vào danh sách".into());
                    }
                }
                let missing = self.config.monitor >= self.monitors.len();
                let selected = if missing { 0 } else { self.config.monitor };
                self.config.monitor = selected;
                SendMessageW(control, CB_SETCURSEL, selected, 0);
                if missing {
                    self.status("Màn hình đã chọn không còn tồn tại; chuyển sang Monitor 1", ORANGE);
                }
            }
            Ok(())
        }
        fn refresh(&mut self, announce: bool) -> AppResult<()> {
            let windows = self.backend.list_windows()?;
            let previous = self.selected;
            self.windows = windows;
            self.selected = previous.filter(|id| self.windows.iter().any(|w| w.id == *id))
                .or_else(|| self.windows.first().map(|w| w.id));
            unsafe {
                let list = self.handle(ID_LIST);
                let combo = self.handle(ID_SELECTION);
                SendMessageW(list, WM_SETREDRAW, 0, 0);
                SendMessageW(combo, WM_SETREDRAW, 0, 0);
                SendMessageW(list, LB_RESETCONTENT, 0, 0);
                SendMessageW(combo, CB_RESETCONTENT, 0, 0);
                for (index, window) in self.windows.iter().enumerate() {
                    let title: String = window.title.chars().take(60).collect();
                    let label = format!("Roblox {}  {} × {} px · PID {} · {}", index + 1,
                        window.rect.width, window.rect.height, window.id.pid, title);
                    SendMessageW(list, LB_ADDSTRING, 0, wide(&label).as_ptr() as LPARAM);
                    SendMessageW(combo, CB_ADDSTRING, 0, wide(&label).as_ptr() as LPARAM);
                }
                if let Some(index) = self.windows.iter().position(|w| Some(w.id) == self.selected) {
                    SendMessageW(list, LB_SETCURSEL, index, 0);
                    SendMessageW(combo, CB_SETCURSEL, index, 0);
                } else {
                    SendMessageW(combo, CB_ADDSTRING, 0, wide("Waiting for Roblox...").as_ptr() as LPARAM);
                    SendMessageW(combo, CB_SETCURSEL, 0, 0);
                }
                EnableWindow(combo, i32::from(!self.windows.is_empty()));
                for id in [ID_APPLY, ID_ALL, ID_CASCADE, ID_GRID] {
                    EnableWindow(self.handle(id), i32::from(!self.windows.is_empty()));
                }
                SendMessageW(list, WM_SETREDRAW, 1, 0);
                SendMessageW(combo, WM_SETREDRAW, 1, 0);
                InvalidateRect(list, null(), 1);
                InvalidateRect(combo, null(), 1);
                set_text(self.handle(ID_COUNT), &format!("{} Windows", self.windows.len()));
            }
            self.next_refresh = Instant::now() + Duration::from_secs(self.config.refresh_secs);
            if announce {
                if self.windows.is_empty() { self.status("Không tìm thấy cửa sổ Roblox nào", ORANGE); }
                else { self.status(&format!("Tìm thấy {} cửa sổ Roblox", self.windows.len()), GREEN); }
            }
            Ok(())
        }
        fn select(&mut self, source: usize) -> AppResult<()> {
            let message = if source == ID_LIST { LB_GETCURSEL } else { CB_GETCURSEL };
            let selected = unsafe { SendMessageW(self.handle(source), message, 0, 0) };
            if selected < 0 { return Ok(()); }
            let Some(window) = self.windows.get(selected as usize) else { return Ok(()); };
            self.selected = Some(window.id);
            unsafe {
                SendMessageW(self.handle(ID_LIST), LB_SETCURSEL, selected as usize, 0);
                SendMessageW(self.handle(ID_SELECTION), CB_SETCURSEL, selected as usize, 0);
            }
            self.backend.focus(window.id)
        }
        fn apply(&mut self, all: bool, announce: bool) -> AppResult<()> {
            self.config = self.read_settings()?;
            // Re-enumerate each auto cycle: newly opened windows are included.
            self.refresh(false)?;
            let targets: Vec<_> = if all { self.windows.iter().map(|w| w.id).collect() }
                else { self.selected.into_iter().collect() };
            if targets.is_empty() {
                if announce { return Err("No Roblox windows found. Please open Roblox first.".into()); }
                return Ok(());
            }
            let mut errors = Vec::new();
            let mut count = 0;
            for id in targets {
                if !all { self.backend.focus(id)?; }
                match self.backend.apply(id, self.config.size) {
                    Ok(()) => count += 1,
                    Err(e) => errors.push(format!("PID {}: {e}", id.pid)),
                }
            }
            self.refresh(false)?;
            if !errors.is_empty() { return Err(format!("Đã áp dụng {count} cửa sổ; {}", errors.join("; "))); }
            if announce { self.status(&format!("Applied {}×{} → {count} cửa sổ", self.config.size.width, self.config.size.height), GREEN); }
            Ok(())
        }
        fn arrange(&mut self, kind: Layout) -> AppResult<()> {
            self.config = self.read_settings()?;
            self.refresh(false)?;
            if self.windows.is_empty() { return Err("Không tìm thấy cửa sổ Roblox!".into()); }
            let monitor = self.monitors.get(self.config.monitor).ok_or("Màn hình không còn tồn tại; hãy quét lại")?;
            let positions = arrange(self.windows.len(), self.config.size, monitor.work, self.config.columns, kind)?;
            let mut errors = Vec::new();
            for (window, rect) in self.windows.iter().zip(positions) {
                if let Err(e) = self.backend.move_window(window.id, rect) { errors.push(format!("PID {}: {e}", window.id.pid)); }
            }
            if !errors.is_empty() { return Err(errors.join("; ")); }
            self.status(&format!("Đã sắp xếp {} cửa sổ {kind:?}", self.windows.len()), GREEN);
            self.refresh(false)
        }
        fn set_top(&mut self, enabled: bool) -> AppResult<()> {
            let order = if enabled { HWND_TOPMOST } else { HWND_NOTOPMOST };
            if unsafe { SetWindowPos(self.hwnd, order, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) } == 0 {
                return Err(error("SetWindowPos (ALWAYS TOP)"));
            }
            self.config.always_on_top = enabled;
            unsafe { set_text(self.handle(ID_TOP), if enabled { "ALWAYS TOP: ON" } else { "ALWAYS TOP: OFF" }); }
            Ok(())
        }
        fn set_auto(&mut self, enabled: bool) {
            self.auto = enabled;
            unsafe {
                set_text(self.handle(ID_AUTO), if enabled { "⏹  Stop Auto" } else { "▶  Start Auto" });
                set_text(self.handle(ID_BADGE), if enabled { "RUNNING" } else { "IDLE" });
            }
            self.next_auto = Instant::now() + Duration::from_secs(self.config.interval_secs);
            self.status(if enabled { "Auto mode bắt đầu" } else { "Đã dừng Auto mode" }, if enabled { GREEN } else { ORANGE });
        }
        fn command(&mut self, id: usize, notification: u32) -> AppResult<()> {
            if (id == ID_LIST && notification == LBN_SELCHANGE)
                || (id == ID_SELECTION && notification == CBN_SELCHANGE) { return self.select(id); }
            if notification != BN_CLICKED { return Ok(()); }
            match id {
                ID_SCAN => { self.update_monitors()?; self.refresh(true) }
                ID_PRESET1 | ID_PRESET2 | ID_PRESET3 | ID_FULLSCREEN => {
                    let size = match id {
                        ID_PRESET1 => Size { width: 600, height: 400 },
                        ID_PRESET2 => Size { width: 800, height: 450 },
                        ID_PRESET3 => Size { width: 1280, height: 720 },
                        _ => {
                            let index = unsafe { SendMessageW(self.handle(ID_MONITOR), CB_GETCURSEL, 0, 0) };
                            let monitor = self.monitors.get(index.max(0) as usize).ok_or("Không tìm thấy màn hình")?;
                            Size { width: monitor.work.width, height: monitor.work.height }
                        }
                    };
                    unsafe { set_text(self.handle(ID_WIDTH), &size.width.to_string()); set_text(self.handle(ID_HEIGHT), &size.height.to_string()); }
                    Ok(())
                }
                ID_APPLY => self.apply(false, true),
                ID_ALL => self.apply(true, true),
                ID_AUTO => {
                    if self.auto { self.set_auto(false); return Ok(()); }
                    self.config = self.read_settings()?;
                    self.apply(true, false)?;
                    self.set_auto(true);
                    Ok(())
                }
                ID_CASCADE => self.arrange(Layout::Cascade),
                ID_GRID => self.arrange(Layout::Grid),
                ID_TOP => self.set_top(!self.config.always_on_top),
                ID_SAVE => {
                    self.save_settings()?;
                    self.status("Đã lưu cấu hình", GREEN);
                    Ok(())
                }
                ID_RESTORE => {
                    if self.auto { self.set_auto(false); }
                    self.backend.restore_all()?;
                    self.refresh(false)?;
                    self.status("Đã khôi phục vị trí, kích thước và kiểu cửa sổ", GREEN);
                    Ok(())
                }
                _ => Ok(()),
            }
        }
        fn tick(&mut self) {
            let now = Instant::now();
            if self.auto && now >= self.next_auto {
                if let Err(e) = self.apply(true, false) {
                    self.set_auto(false);
                    self.status(&e, RED);
                }
                self.next_auto = Instant::now() + Duration::from_secs(self.config.interval_secs);
            }
            if now >= self.next_refresh {
                if let Err(e) = self.refresh(false) {
                    self.status(&e, RED);
                    self.next_refresh = Instant::now() + Duration::from_secs(self.config.refresh_secs);
                }
            }
        }
        fn resize(&mut self) {
            unsafe {
                let mut r: RECT = zeroed();
                GetClientRect(self.hwnd, &mut r);
                let width = self.unscaled(r.right).max(440);
                let viewport = (self.unscaled(r.bottom) - STATUS_HEIGHT).max(1);
                self.scroll = self.scroll.clamp(0, (CONTENT_HEIGHT - viewport).max(0));
                let delta = width - 520;
                for control in &self.controls {
                    let mut x = control.x;
                    let mut y = control.y - self.scroll;
                    let mut w = control.width;
                    match control.align { Align::Fixed => {}, Align::Grow => w += delta, Align::Right => x += delta }
                    if control.id == ID_STATUS { y = viewport + 5; }
                    let shown = control.id == ID_STATUS || (y + control.height > 0 && y < viewport);
                    ShowWindow(control.handle, if shown { SW_SHOWNA } else { SW_HIDE });
                    MoveWindow(control.handle, self.scaled(x), self.scaled(y), self.scaled(w.max(1)), self.scaled(control.height), 1);
                }
                let mut info: SCROLLINFO = zeroed();
                info.cbSize = size_of::<SCROLLINFO>() as u32;
                info.fMask = SIF_RANGE | SIF_PAGE | SIF_POS;
                info.nMin = 0;
                info.nMax = CONTENT_HEIGHT - 1;
                info.nPage = viewport as u32;
                info.nPos = self.scroll;
                SetScrollInfo(self.hwnd, SB_VERT, &info, 1);
                SetWindowPos(self.handle(ID_STATUS), HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                InvalidateRect(self.hwnd, null(), 1);
            }
        }
        fn scroll(&mut self, code: i32, wheel: Option<i32>) {
            let amount = if let Some(delta) = wheel { -delta / 120 * 48 }
            else {
                match code {
                    SB_LINEUP => -28, SB_LINEDOWN => 28, SB_PAGEUP => -300, SB_PAGEDOWN => 300,
                    SB_TOP => -CONTENT_HEIGHT, SB_BOTTOM => CONTENT_HEIGHT,
                    SB_THUMBTRACK | SB_THUMBPOSITION => {
                        let mut info: SCROLLINFO = unsafe { zeroed() };
                        info.cbSize = size_of::<SCROLLINFO>() as u32;
                        info.fMask = SIF_TRACKPOS;
                        unsafe { GetScrollInfo(self.hwnd, SB_VERT, &mut info); }
                        info.nTrackPos - self.scroll
                    }
                    _ => 0,
                }
            };
            self.scroll = self.scroll.saturating_add(amount);
            self.resize();
        }
    }
    unsafe fn paint(app: &App, theme: &Theme) {
        let mut ps: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(app.hwnd, &mut ps);
        if dc.is_null() { return; }
        let mut client: RECT = zeroed();
        GetClientRect(app.hwnd, &mut client);
        FillRect(dc, &client, theme.background);
        for (top, bottom) in [(101, 367), (375, 581), (589, 741), (749, 894)] {
            let r = RECT { left: app.scaled(14), top: app.scaled(top - app.scroll),
                right: client.right - app.scaled(14), bottom: app.scaled(bottom - app.scroll) };
            FillRect(dc, &r, theme.surface);
        }
        let status = RECT { left: 0, top: client.bottom - app.scaled(STATUS_HEIGHT), right: client.right, bottom: client.bottom };
        FillRect(dc, &status, theme.surface);
        EndPaint(app.hwnd, &ps);
    }
    unsafe fn draw_button(item: &DRAWITEMSTRUCT, app: &App, theme: &Theme) {
        let id = item.CtlID as usize;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let color = if disabled { FIELD } else if pressed { BORDER }
            else if id == ID_AUTO && app.auto { RED }
            else { match id { ID_APPLY => ACCENT, ID_ALL => rgb(180, 110, 10), ID_AUTO => rgb(5, 130, 90),
                ID_CASCADE => rgb(115, 70, 180), ID_GRID => rgb(13, 125, 115), _ => FIELD } };
        let brush = CreateSolidBrush(color);
        FillRect(item.hDC, &item.rcItem, brush);
        DeleteObject(brush);
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(item.hDC, if disabled { MUTED } else { TEXT });
        let previous = SelectObject(item.hDC, theme.font(Font::Normal));
        let text = wide(&get_text(item.hwndItem));
        let mut rect = item.rcItem;
        DrawTextW(item.hDC, text.as_ptr(), (text.len() - 1) as i32, &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(item.hDC, previous);
        if item.itemState & ODS_FOCUS != 0 { DrawFocusRect(item.hDC, &item.rcItem); }
    }
    unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message == WM_NCCREATE {
            let create = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
        if pointer.is_null() { return DefWindowProcW(hwnd, message, wparam, lparam); }
        let state = &*pointer;
        match message {
            WM_ERASEBKGND => {
                // The class owns no brush: DPI changes replace Theme and free
                // its GDI handles, so always use the currently live background.
                if let Ok(theme) = state.theme.try_borrow() {
                    let mut client: RECT = zeroed();
                    GetClientRect(hwnd, &mut client);
                    FillRect(wparam as HDC, &client, theme.background);
                }
                return 1;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                if let Ok(theme) = state.theme.try_borrow() {
                    let dc = wparam as HDC;
                    SetTextColor(dc, TEXT);
                    if message == WM_CTLCOLORSTATIC {
                        SetBkMode(dc, TRANSPARENT as i32);
                        if let Ok(app) = state.app.try_borrow() {
                            let control = lparam as HWND;
                            if control == app.handle(ID_STATUS) { SetTextColor(dc, app.status_color); }
                            if control == app.handle(ID_BADGE) { SetTextColor(dc, if app.auto { GREEN } else { MUTED }); }
                        }
                        return theme.surface as LRESULT;
                    }
                    SetBkColor(dc, FIELD);
                    return theme.field as LRESULT;
                }
            }
            WM_PAINT => {
                if let (Ok(app), Ok(theme)) = (state.app.try_borrow(), state.theme.try_borrow()) {
                    paint(&app, &theme); return 0;
                }
            }
            WM_DRAWITEM => {
                if let (Ok(app), Ok(theme)) = (state.app.try_borrow(), state.theme.try_borrow()) {
                    draw_button(&*(lparam as *const DRAWITEMSTRUCT), &app, &theme); return 1;
                }
            }
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                let info = &mut *(lparam as *mut MINMAXINFO);
                info.ptMinTrackSize.x = 460 * dpi / 96;
                info.ptMinTrackSize.y = 580 * dpi / 96;
                return 0;
            }
            WM_COMMAND => {
                if let Ok(mut app) = state.app.try_borrow_mut() {
                    let id = wparam & 0xffff;
                    let notification = ((wparam >> 16) & 0xffff) as u32;
                    let result = app.command(id, notification);
                    app.report(result);
                }
                return 0;
            }
            WM_TIMER => {
                if wparam == TIMER { if let Ok(mut app) = state.app.try_borrow_mut() { app.tick(); } }
                return 0;
            }
            WM_SIZE => {
                if let Ok(mut app) = state.app.try_borrow_mut() { if !app.hwnd.is_null() { app.resize(); } }
                return 0;
            }
            WM_VSCROLL | WM_MOUSEWHEEL => {
                if let Ok(mut app) = state.app.try_borrow_mut() {
                    let wheel = if message == WM_MOUSEWHEEL { Some((wparam >> 16) as u16 as i16 as i32) } else { None };
                    app.scroll((wparam & 0xffff) as i32, wheel);
                }
                return 0;
            }
            WM_DISPLAYCHANGE => {
                if let Ok(mut app) = state.app.try_borrow_mut() { let result = app.update_monitors(); app.report(result); }
                return 0;
            }
            WM_DPICHANGED => {
                if let (Ok(mut app), Ok(mut theme)) = (state.app.try_borrow_mut(), state.theme.try_borrow_mut()) {
                    app.dpi = (wparam & 0xffff) as u32;
                    let updated = Theme::new(app.dpi);
                    for control in &app.controls { SendMessageW(control.handle, WM_SETFONT, updated.font(control.font) as WPARAM, 1); }
                    *theme = updated;
                    let rect = &*(lparam as *const RECT);
                    SetWindowPos(hwnd, null_mut(), rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE);
                    app.resize();
                }
                return 0;
            }
            WM_CLOSE => {
                if let Ok(mut app) = state.app.try_borrow_mut() {
                    app.auto = false;
                    KillTimer(hwnd, TIMER);
                    if let Err(e) = app.backend.restore_all() {
                        let prompt = format!("Không khôi phục được một số cửa sổ:\n{e}\n\nVẫn thoát SetTab?");
                        if MessageBoxW(hwnd, wide(&prompt).as_ptr(), wide("Khôi phục cửa sổ").as_ptr(), MB_YESNO | MB_ICONWARNING) != IDYES {
                            SetTimer(hwnd, TIMER, 200, None);
                            return 0;
                        }
                    }
                    if let Err(e) = app.save_settings() {
                        // Closing remains possible with invalid input or a
                        // read-only config directory; never overwrite good data.
                        app.status(&format!("Không lưu cấu hình khi thoát: {e}"), ORANGE);
                    }
                    // Release the RefCell borrow before DestroyWindow callbacks.
                    drop(app);
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_DESTROY => { KillTimer(hwnd, TIMER); PostQuitMessage(0); return 0; }
            WM_NCDESTROY => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
    pub fn run(path: PathBuf) -> AppResult<()> {
        let config = Config::load(&path)?;
        config.validate()?;
        // Appending instead of replacing the extension also keeps a user-
        // supplied config named settings.log separate from its log file.
        let mut log_path = path.as_os_str().to_os_string();
        log_path.push(".log");
        let logger = match Logger::new(&PathBuf::from(log_path)) {
            Ok(log) => Some(log),
            Err(e) => { eprintln!("SetTab log: {e}"); None }
        };
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        let dpi = unsafe { GetDpiForSystem() }.max(96);
        let theme = Theme::new(dpi);
        let mut state = Box::new(State { theme: RefCell::new(theme), app: RefCell::new(App {
            hwnd: null_mut(), path, config, backend: NativeBackend::new()?, logger,
            controls: Vec::new(), windows: Vec::new(), monitors: Vec::new(), selected: None,
            auto: false, next_refresh: Instant::now(), next_auto: Instant::now(), scroll: 0, dpi, status_color: MUTED,
        }) });
        let class_name = wide("SetTab.Rust.Manager.v1");
        unsafe {
            let instance = GetModuleHandleW(null());
            if instance.is_null() { return Err(error("GetModuleHandleW")); }
            let mut class: WNDCLASSW = zeroed();
            class.lpfnWndProc = Some(window_proc);
            class.hInstance = instance;
            class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            // Icon resource 1 is the original logo embedded by build.rs.
            let logo = LoadIconW(instance, 1usize as *const u16);
            class.hIcon = if logo.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { logo };
            // WM_ERASEBKGND paints from the current Theme. A class brush would
            // outlive its GDI handle when WM_DPICHANGED replaces that Theme.
            class.hbrBackground = null_mut();
            class.lpszClassName = class_name.as_ptr();
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(error("RegisterClassW"));
            }
            let style = WS_OVERLAPPEDWINDOW | WS_VSCROLL | WS_CLIPCHILDREN;
            let mut rect = RECT { left: 0, top: 0, right: (520 * dpi / 96) as i32, bottom: (760 * dpi / 96) as i32 };
            AdjustWindowRectExForDpi(&mut rect, style, 0, 0, dpi);
            let hwnd = CreateWindowExW(0, class_name.as_ptr(), wide("Roblox Window Manager").as_ptr(), style,
                CW_USEDEFAULT, CW_USEDEFAULT, rect.right - rect.left, rect.bottom - rect.top,
                null_mut(), null_mut(), instance, &mut *state as *mut State as *const std::ffi::c_void);
            if hwnd.is_null() { UnregisterClassW(class_name.as_ptr(), instance); return Err(error("CreateWindowExW (manager)")); }
            let setup = {
                let mut app = state.app.borrow_mut();
                app.hwnd = hwnd;
                app.dpi = GetDpiForWindow(hwnd).max(96);
                app.build(&state.theme.borrow())
            };
            if let Err(e) = setup {
                DestroyWindow(hwnd);
                UnregisterClassW(class_name.as_ptr(), instance);
                return Err(e);
            }
            if SetTimer(hwnd, TIMER, 200, None) == 0 {
                let e = error("SetTimer");
                DestroyWindow(hwnd);
                UnregisterClassW(class_name.as_ptr(), instance);
                return Err(e);
            }
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            let mut message: MSG = zeroed();
            let result = loop {
                let received = GetMessageW(&mut message, null_mut(), 0, 0);
                if received == -1 { break Err(error("GetMessageW")); }
                if received == 0 { break Ok(()); }
                if IsDialogMessageW(hwnd, &message) == 0 { TranslateMessage(&message); DispatchMessageW(&message); }
            };
            if IsWindow(hwnd) != 0 { DestroyWindow(hwnd); }
            // WndProc has cleared GWLP_USERDATA; state/fonts outlive the window.
            UnregisterClassW(class_name.as_ptr(), instance);
            result
        }
    }
}
