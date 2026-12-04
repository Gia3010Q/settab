//! Native Win32 GUI following design A ("sát bản gốc"): the original Tkinter
//! layout — header with logo and ALWAYS TOP switch, four rounded cards and a
//! status bar — drawn entirely by SetTab so colours never depend on the theme.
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
    use settab::layout::{arrange, grid_size, Layout};
    use settab::logging::Logger;
    use settab::model::{AppResult, Monitor, Size, WindowId, WindowInfo};
    use settab::platform::NativeBackend;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::{
        SetScrollInfo, SetWindowTheme, DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_DISABLED, ODS_FOCUS,
        ODS_SELECTED, ODT_BUTTON, ODT_STATIC,
    };
    use windows_sys::Win32::UI::HiDpi::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | (g << 8) | (b << 16) }
    // Palette from the original EXE (#070b14, #111827, #6366f1 …), with button
    // shades darkened just enough for white text to stay readable.
    const BACKGROUND: u32 = rgb(7, 11, 20);
    const HEADER: u32 = rgb(13, 17, 23);
    const SURFACE: u32 = rgb(17, 24, 39);
    const CARD_BORDER: u32 = rgb(28, 37, 54);
    const FIELD: u32 = rgb(28, 37, 54);
    const FIELD_BORDER: u32 = rgb(58, 74, 106);
    const LINE: u32 = rgb(42, 54, 80);
    const TEXT: u32 = rgb(241, 245, 249);
    const SOFT: u32 = rgb(203, 213, 225);
    const MUTED: u32 = rgb(148, 163, 184);
    const LINK: u32 = rgb(165, 180, 252);
    const ACCENT: u32 = rgb(99, 102, 241);
    const ACCENT_LIGHT: u32 = rgb(129, 140, 248);
    const INDIGO: u32 = rgb(79, 70, 229);
    const ORANGE: u32 = rgb(217, 119, 6);
    const GREEN_BUTTON: u32 = rgb(4, 120, 87);
    const RED_BUTTON: u32 = rgb(185, 28, 28);
    const PURPLE: u32 = rgb(124, 58, 237);
    const TEAL: u32 = rgb(15, 118, 110);
    const SWITCH_OFF: u32 = rgb(55, 65, 81);
    const GREEN: u32 = rgb(16, 185, 129);
    const GREEN_TEXT: u32 = rgb(110, 231, 183);
    const GREEN_BG: u32 = rgb(6, 42, 34);
    const AMBER: u32 = rgb(245, 158, 11);
    const AMBER_TEXT: u32 = rgb(252, 211, 77);
    const AMBER_BG: u32 = rgb(42, 31, 5);
    const RED: u32 = rgb(239, 68, 68);
    const RED_TEXT: u32 = rgb(252, 165, 165);

    /// Logical (96-DPI) layout. Cards as (top, bottom); controls below use the same grid.
    const DESIGN_WIDTH: i32 = 520;
    const HEADER_HEIGHT: i32 = 96;
    const CARDS: [(i32, i32); 4] = [(111, 247), (259, 481), (493, 654), (666, 904)];
    const CONTENT_HEIGHT: i32 = 918;
    const STATUS_HEIGHT: i32 = 34;

    const ID_SCAN: usize = 100;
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
    const ID_VERSION: usize = 123;
    const ID_FIT: usize = 124;
    const PRESETS: [usize; 4] = [ID_PRESET1, ID_PRESET2, ID_PRESET3, ID_FULLSCREEN];
    const TIMER: usize = 1;
    const EN_CHANGE_CODE: u32 = 0x0300;
    const SS_OWNERDRAW_STYLE: u32 = 0x000D;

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

    #[derive(Clone, Copy, PartialEq)]
    enum Font { Normal, Small, Heading, Brand, Mono, Button }
    const FONTS: [(Font, i32, i32, &str); 6] = [
        (Font::Normal, 13, 400, "Segoe UI"), (Font::Small, 11, 700, "Segoe UI"),
        (Font::Heading, 15, 700, "Segoe UI"), (Font::Brand, 22, 800, "Segoe UI"),
        (Font::Mono, 18, 700, "Consolas"), (Font::Button, 13, 600, "Segoe UI"),
    ];
    struct Theme {
        background: HBRUSH,
        field: HBRUSH,
        fonts: Vec<(Font, HFONT)>,
        logo: HICON,
    }
    impl Theme {
        fn new(dpi: u32) -> Self {
            unsafe {
                let fonts = FONTS.iter().map(|(role, px, weight, face)| {
                    (*role, CreateFontW(-(px * dpi as i32 / 96), 0, 0, 0, *weight, 0, 0, 0,
                        DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
                        CLEARTYPE_QUALITY as u32, DEFAULT_PITCH as u32, wide(face).as_ptr()))
                }).collect();
                let logo_px = 48 * dpi as i32 / 96;
                let logo = LoadImageW(GetModuleHandleW(null()), 1usize as *const u16, IMAGE_ICON,
                    logo_px, logo_px, LR_DEFAULTCOLOR);
                Self { background: CreateSolidBrush(BACKGROUND), field: CreateSolidBrush(FIELD), fonts, logo }
            }
        }
        fn font(&self, role: Font) -> HFONT {
            let handle = self.fonts.iter().find(|(r, _)| *r == role).map(|(_, f)| *f).unwrap_or(null_mut());
            if handle.is_null() { unsafe { GetStockObject(DEFAULT_GUI_FONT) } } else { handle }
        }
    }
    impl Drop for Theme {
        fn drop(&mut self) {
            unsafe {
                for brush in [self.background, self.field] { if !brush.is_null() { DeleteObject(brush); } }
                for (_, font) in &self.fonts { if !font.is_null() { DeleteObject(*font); } }
                if !self.logo.is_null() { DestroyIcon(self.logo); }
            }
        }
    }

    /// How a control follows the window when it is wider or narrower than 520.
    #[derive(Clone, Copy)]
    enum Align { Fixed, Grow, Right, Center, Scale }
    #[derive(Clone, Copy, PartialEq)]
    enum TextAlign { Left, Center }
    #[derive(Clone, Copy, PartialEq)]
    enum Kind { Label(u32, TextAlign), Pill, Status, Button, Edit, Combo, Toggle, Check }
    struct Control {
        id: usize, handle: HWND, x: i32, y: i32, width: i32, height: i32,
        align: Align, font: Font, kind: Kind, bg: u32,
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Level { Info, Warn, Error }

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
        width: i32,
        level: Level,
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
        /// Logical rectangle of a control for the current width and scroll.
        fn place(&self, c: &Control) -> (i32, i32, i32, i32) {
            let delta = self.width - DESIGN_WIDTH;
            let (x, w) = match c.align {
                Align::Fixed => (c.x, c.width),
                Align::Grow => (c.x, c.width + delta),
                Align::Right => (c.x + delta, c.width),
                Align::Center => (c.x + delta / 2, c.width),
                Align::Scale => {
                    let span = i64::from(460 + delta);
                    let map = |v: i32| 30 + (i64::from(v - 30) * span / 460) as i32;
                    (map(c.x), map(c.x + c.width) - map(c.x))
                }
            };
            (x, c.y - self.scroll, w.max(1), c.height)
        }
        fn screen_rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
            RECT { left: self.scaled(x), top: self.scaled(y), right: self.scaled(x + w), bottom: self.scaled(y + h) }
        }

        #[allow(clippy::too_many_arguments)]
        fn add(&mut self, theme: &Theme, id: usize, class: &str, text: &str, style: u32,
            (x, y, width, height): (i32, i32, i32, i32), align: Align, font: Font, kind: Kind, bg: u32) -> AppResult<()> {
            let handle = unsafe { CreateWindowExW(0, wide(class).as_ptr(), wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, self.hwnd, id as HMENU,
                GetModuleHandleW(null()), null()) };
            if handle.is_null() { return Err(error(&format!("CreateWindowExW ({class})"))); }
            unsafe { SendMessageW(handle, WM_SETFONT, theme.font(font) as WPARAM, 1); }
            self.controls.push(Control { id, handle, x, y, width, height, align, font, kind, bg });
            Ok(())
        }
        #[allow(clippy::too_many_arguments)]
        fn label(&mut self, theme: &Theme, text: &str, rect: (i32, i32, i32, i32), align: Align,
            font: Font, color: u32, text_align: TextAlign, bg: u32) -> AppResult<()> {
            let id = 1000 + self.controls.len();
            self.add(theme, id, "STATIC", text, SS_OWNERDRAW_STYLE, rect, align, font, Kind::Label(color, text_align), bg)
        }
        fn button(&mut self, theme: &Theme, id: usize, text: &str, rect: (i32, i32, i32, i32), align: Align) -> AppResult<()> {
            self.add(theme, id, "BUTTON", text, WS_TABSTOP | BS_OWNERDRAW as u32, rect, align, Font::Button, Kind::Button, SURFACE)
        }
        fn edit(&mut self, theme: &Theme, id: usize, text: &str, rect: (i32, i32, i32, i32), align: Align, font: Font) -> AppResult<()> {
            self.add(theme, id, "EDIT", text, WS_TABSTOP | ES_CENTER as u32 | ES_NUMBER as u32 | ES_AUTOHSCROLL as u32,
                rect, align, font, Kind::Edit, FIELD)?;
            unsafe { SendMessageW(self.handle(id), EM_SETLIMITTEXT, 6, 0); }
            Ok(())
        }
        fn combo(&mut self, theme: &Theme, id: usize, rect: (i32, i32, i32, i32), align: Align) -> AppResult<()> {
            self.add(theme, id, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                rect, align, Font::Normal, Kind::Combo, SURFACE)?;
            // Dark closed field and list on Windows 10 1809+; older systems keep the light theme.
            unsafe { SetWindowTheme(self.handle(id), wide("DarkMode_CFD").as_ptr(), null()); }
            Ok(())
        }
        /// Card header: title + subtitle at the card's top edge.
        fn card_title(&mut self, theme: &Theme, top: i32, title: &str, subtitle: &str) -> AppResult<()> {
            self.label(theme, title, (30, top + 14, 300, 22), Align::Grow, Font::Heading, TEXT, TextAlign::Left, SURFACE)?;
            self.label(theme, subtitle, (30, top + 36, 360, 18), Align::Grow, Font::Normal, MUTED, TextAlign::Left, SURFACE)
        }
        fn caps(&mut self, theme: &Theme, text: &str, rect: (i32, i32, i32, i32), align: Align, text_align: TextAlign) -> AppResult<()> {
            self.label(theme, text, rect, align, Font::Small, MUTED, text_align, SURFACE)
        }
        fn build(&mut self, theme: &Theme) -> AppResult<()> {
            // Header (logo is painted at 20,24).
            self.label(theme, "GIA YÊU EM", (82, 20, 250, 32), Align::Fixed, Font::Brand, TEXT, TextAlign::Left, HEADER)?;
            self.label(theme, "♪  tiktok: Gia Roblox", (82, 54, 250, 20), Align::Fixed, Font::Normal, LINK, TextAlign::Left, HEADER)?;
            self.label(theme, "ALWAYS TOP", (360, 18, 90, 16), Align::Right, Font::Small, MUTED, TextAlign::Center, HEADER)?;
            self.add(theme, ID_TOP, "BUTTON", "ALWAYS TOP", WS_TABSTOP | BS_OWNERDRAW as u32,
                (383, 40, 44, 24), Align::Right, Font::Small, Kind::Toggle, HEADER)?;
            self.add(theme, ID_VERSION, "STATIC", "v2.1", SS_OWNERDRAW_STYLE, (454, 38, 48, 26), Align::Right, Font::Small, Kind::Pill, HEADER)?;

            // Card 1 — Detected Windows.
            let top = CARDS[0].0;
            self.card_title(theme, top, "Detected Windows",
                &format!("Tự động làm mới mỗi {} giây", self.config.refresh_secs))?;
            self.add(theme, ID_COUNT, "STATIC", "0 cửa sổ", SS_OWNERDRAW_STYLE, (316, top + 20, 92, 24), Align::Right, Font::Small, Kind::Pill, SURFACE)?;
            self.button(theme, ID_SCAN, "Quét", (416, top + 16, 74, 32), Align::Right)?;
            self.caps(theme, "CỬA SỔ ĐANG CHỌN", (30, top + 66, 300, 16), Align::Grow, TextAlign::Left)?;
            self.combo(theme, ID_SELECTION, (30, top + 86, 460, 300), Align::Grow)?;

            // Card 2 — Window Size.
            let top = CARDS[1].0;
            self.card_title(theme, top, "Window Size", "Đặt kích thước pixel cho cửa sổ Roblox")?;
            self.caps(theme, "WIDTH", (148, top + 68, 96, 16), Align::Center, TextAlign::Center)?;
            self.caps(theme, "HEIGHT", (276, top + 68, 96, 16), Align::Center, TextAlign::Center)?;
            self.edit(theme, ID_WIDTH, &self.config.size.width.to_string(), (148, top + 86, 96, 38), Align::Center, Font::Mono)?;
            self.label(theme, "×", (248, top + 90, 24, 30), Align::Center, Font::Heading, MUTED, TextAlign::Center, SURFACE)?;
            self.edit(theme, ID_HEIGHT, &self.config.size.height.to_string(), (276, top + 86, 96, 38), Align::Center, Font::Mono)?;
            self.label(theme, "pixels", (148, top + 126, 96, 16), Align::Center, Font::Normal, MUTED, TextAlign::Center, SURFACE)?;
            self.label(theme, "pixels", (276, top + 126, 96, 16), Align::Center, Font::Normal, MUTED, TextAlign::Center, SURFACE)?;
            self.caps(theme, "PRESET NHANH", (30, top + 150, 300, 16), Align::Grow, TextAlign::Left)?;
            for (index, (id, text)) in [(ID_PRESET1, "600×400"), (ID_PRESET2, "800×450"), (ID_PRESET3, "1280×720"), (ID_FULLSCREEN, "Fullscreen")]
                .into_iter().enumerate() {
                self.button(theme, id, text, (30 + index as i32 * 117, top + 172, 109, 34), Align::Scale)?;
            }

            // Card 3 — Actions.
            let top = CARDS[2].0;
            self.card_title(theme, top, "Actions", "Áp dụng kích thước hoặc bật chế độ tự động")?;
            self.button(theme, ID_APPLY, "Apply", (30, top + 66, 148, 40), Align::Scale)?;
            self.button(theme, ID_ALL, "Apply All", (186, top + 66, 148, 40), Align::Scale)?;
            self.button(theme, ID_AUTO, "▶  Start Auto", (342, top + 66, 148, 40), Align::Scale)?;
            self.label(theme, "Interval:", (30, top + 122, 60, 20), Align::Fixed, Font::Normal, SOFT, TextAlign::Left, SURFACE)?;
            self.edit(theme, ID_INTERVAL, &self.config.interval_secs.to_string(), (92, top + 118, 50, 28), Align::Fixed, Font::Normal)?;
            self.label(theme, "giây", (150, top + 122, 60, 20), Align::Fixed, Font::Normal, SOFT, TextAlign::Left, SURFACE)?;
            self.add(theme, ID_BADGE, "STATIC", "IDLE", SS_OWNERDRAW_STYLE, (402, top + 120, 88, 24), Align::Right, Font::Small, Kind::Pill, SURFACE)?;

            // Card 4 — Arrange Windows.
            let top = CARDS[3].0;
            self.card_title(theme, top, "Arrange Windows", "Sắp xếp nhiều cửa sổ Roblox trên màn hình")?;
            self.label(theme, "Số cột mỗi hàng:", (30, top + 72, 116, 20), Align::Fixed, Font::Normal, SOFT, TextAlign::Left, SURFACE)?;
            self.edit(theme, ID_COLUMNS, &self.config.columns.to_string(), (148, top + 68, 46, 28), Align::Fixed, Font::Normal)?;
            self.label(theme, "cột", (202, top + 72, 40, 20), Align::Fixed, Font::Normal, SOFT, TextAlign::Left, SURFACE)?;
            self.combo(theme, ID_MONITOR, (300, top + 68, 190, 220), Align::Right)?;
            self.add(theme, ID_FIT, "BUTTON", "Tự thu nhỏ nếu lưới không vừa màn hình", WS_TABSTOP | BS_OWNERDRAW as u32,
                (30, top + 106, 400, 24), Align::Fixed, Font::Normal, Kind::Check, SURFACE)?;
            self.button(theme, ID_CASCADE, "Cascade Stack", (30, top + 140, 226, 40), Align::Scale)?;
            self.button(theme, ID_GRID, "Grid Rows", (264, top + 140, 226, 40), Align::Scale)?;
            self.button(theme, ID_SAVE, "Lưu cấu hình", (30, top + 188, 226, 34), Align::Scale)?;
            self.button(theme, ID_RESTORE, "Khôi phục cửa sổ", (264, top + 188, 226, 34), Align::Scale)?;

            // Status bar; y is set in resize().
            self.add(theme, ID_STATUS, "STATIC", "Ready to operate", SS_OWNERDRAW_STYLE, (16, 0, 420, STATUS_HEIGHT), Align::Grow, Font::Normal, Kind::Status, HEADER)?;
            self.label(theme, "v2.1", (460, 0, 44, STATUS_HEIGHT), Align::Right, Font::Normal, MUTED, TextAlign::Center, HEADER)?;

            self.update_monitors()?;
            self.set_top(self.config.always_on_top)?;
            self.refresh(true)?;
            self.resize();
            Ok(())
        }
        fn status(&mut self, text: &str, level: Level) {
            self.level = level;
            unsafe { set_text(self.handle(ID_STATUS), text); }
            if let Some(log) = &mut self.logger {
                let name = match level { Level::Info => "INFO", Level::Warn => "WARN", Level::Error => "ERROR" };
                if let Err(e) = log.log(name, text) { eprintln!("SetTab log: {e}"); }
            }
        }
        fn report(&mut self, result: AppResult<()>) {
            if let Err(e) = result {
                self.status(&e, Level::Error);
                unsafe { MessageBoxW(self.hwnd, wide(&e).as_ptr(), wide("Lỗi").as_ptr(), MB_OK | MB_ICONERROR); }
            }
        }
        fn invalidate(&self, ids: &[usize]) {
            for id in ids { unsafe { InvalidateRect(self.handle(*id), null(), 1); } }
        }
        fn read_settings(&self) -> AppResult<Config> {
            let mut config = self.config.clone();
            let number = |id, label: &str| -> AppResult<u64> {
                get_text(self.handle(id)).trim().parse::<u64>()
                    .map_err(|_| format!("Vui lòng nhập số hợp lệ cho {label}!"))
            };
            config.size.width = i32::try_from(number(ID_WIDTH, "WIDTH")?).map_err(|_| "WIDTH quá lớn")?;
            config.size.height = i32::try_from(number(ID_HEIGHT, "HEIGHT")?).map_err(|_| "HEIGHT quá lớn")?;
            if config.size.width < 100 || config.size.height < 100 {
                return Err("Kích thước tối thiểu là 100×100!".into());
            }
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
                    let label = format!("Màn hình {} · {}×{}", index + 1, monitor.work.width, monitor.work.height);
                    if SendMessageW(control, CB_ADDSTRING, 0, wide(&label).as_ptr() as LPARAM) < 0 {
                        return Err("Không thể thêm màn hình vào danh sách".into());
                    }
                }
                let missing = self.config.monitor >= self.monitors.len();
                let selected = if missing { 0 } else { self.config.monitor };
                self.config.monitor = selected;
                SendMessageW(control, CB_SETCURSEL, selected, 0);
                if missing {
                    self.status("Màn hình đã chọn không còn tồn tại; chuyển sang Màn hình 1", Level::Warn);
                }
            }
            self.invalidate(&[ID_FULLSCREEN]);
            Ok(())
        }
        fn refresh(&mut self, announce: bool) -> AppResult<()> {
            let windows = self.backend.list_windows()?;
            let previous = self.selected;
            self.windows = windows;
            self.selected = previous.filter(|id| self.windows.iter().any(|w| w.id == *id))
                .or_else(|| self.windows.first().map(|w| w.id));
            unsafe {
                let combo = self.handle(ID_SELECTION);
                SendMessageW(combo, WM_SETREDRAW, 0, 0);
                SendMessageW(combo, CB_RESETCONTENT, 0, 0);
                for (index, window) in self.windows.iter().enumerate() {
                    let label = format!("Roblox {}  ·  {}×{}  ·  PID {}", index + 1,
                        window.rect.width, window.rect.height, window.id.pid);
                    SendMessageW(combo, CB_ADDSTRING, 0, wide(&label).as_ptr() as LPARAM);
                }
                if let Some(index) = self.windows.iter().position(|w| Some(w.id) == self.selected) {
                    SendMessageW(combo, CB_SETCURSEL, index, 0);
                } else {
                    SendMessageW(combo, CB_ADDSTRING, 0, wide("Waiting for Roblox...").as_ptr() as LPARAM);
                    SendMessageW(combo, CB_SETCURSEL, 0, 0);
                }
                let any = i32::from(!self.windows.is_empty());
                EnableWindow(combo, any);
                for id in [ID_APPLY, ID_ALL, ID_CASCADE, ID_GRID] { EnableWindow(self.handle(id), any); }
                SendMessageW(combo, WM_SETREDRAW, 1, 0);
                InvalidateRect(combo, null(), 1);
                set_text(self.handle(ID_COUNT), &format!("{} cửa sổ", self.windows.len()));
            }
            self.next_refresh = Instant::now() + Duration::from_secs(self.config.refresh_secs);
            if announce {
                if self.windows.is_empty() { self.status("Không tìm thấy cửa sổ Roblox nào", Level::Warn); }
                else { self.status(&format!("Tìm thấy {} cửa sổ Roblox", self.windows.len()), Level::Info); }
            }
            Ok(())
        }
        fn select(&mut self) -> AppResult<()> {
            let selected = unsafe { SendMessageW(self.handle(ID_SELECTION), CB_GETCURSEL, 0, 0) };
            if selected < 0 { return Ok(()); }
            let Some(window) = self.windows.get(selected as usize) else { return Ok(()); };
            self.selected = Some(window.id);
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
            if announce {
                self.status(&format!("Applied {}×{} → {count} cửa sổ", self.config.size.width, self.config.size.height), Level::Info);
            }
            Ok(())
        }
        fn arrange(&mut self, kind: Layout) -> AppResult<()> {
            self.config = self.read_settings()?;
            self.refresh(false)?;
            if self.windows.is_empty() { return Err("Không tìm thấy cửa sổ Roblox!".into()); }
            let monitor = self.monitors.get(self.config.monitor).ok_or("Màn hình không còn tồn tại; hãy quét lại")?;
            let count = self.windows.len();
            // Grid keeps WIDTH × HEIGHT; with "Tự thu nhỏ" it shrinks (same aspect
            // ratio) only when the grid would not fit the monitor.
            let size = if kind == Layout::Grid {
                grid_size(count, self.config.columns, monitor.work, self.config.size, self.config.fit_grid)?
            } else { self.config.size };
            let positions = arrange(count, size, monitor.work, self.config.columns, kind)?;
            let mut errors = Vec::new();
            for (window, rect) in self.windows.iter().zip(positions) {
                if let Err(e) = self.backend.move_window(window.id, rect) { errors.push(format!("PID {}: {e}", window.id.pid)); }
            }
            if !errors.is_empty() { return Err(errors.join("; ")); }
            let name = if kind == Layout::Grid { "lưới" } else { "chồng (cascade)" };
            let note = if size != self.config.size { " (đã thu nhỏ cho vừa màn hình)" } else { "" };
            self.status(&format!("Đã xếp {name} {count} cửa sổ · {}×{}{note}", size.width, size.height), Level::Info);
            self.refresh(false)
        }
        fn set_top(&mut self, enabled: bool) -> AppResult<()> {
            let order = if enabled { HWND_TOPMOST } else { HWND_NOTOPMOST };
            if unsafe { SetWindowPos(self.hwnd, order, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) } == 0 {
                return Err(error("SetWindowPos (ALWAYS TOP)"));
            }
            self.config.always_on_top = enabled;
            self.invalidate(&[ID_TOP]);
            Ok(())
        }
        fn set_auto(&mut self, enabled: bool) {
            self.auto = enabled;
            unsafe {
                set_text(self.handle(ID_AUTO), if enabled { "■  Stop Auto" } else { "▶  Start Auto" });
                set_text(self.handle(ID_BADGE), if enabled { "RUNNING" } else { "IDLE" });
            }
            self.next_auto = Instant::now() + Duration::from_secs(self.config.interval_secs);
            self.status(if enabled { "Auto mode bắt đầu" } else { "Đã dừng Auto mode" }, if enabled { Level::Info } else { Level::Warn });
        }
        /// Preset whose size matches the WIDTH/HEIGHT fields, if any.
        fn active_preset(&self) -> Option<usize> {
            let w = get_text(self.handle(ID_WIDTH)).trim().parse::<i32>().ok()?;
            let h = get_text(self.handle(ID_HEIGHT)).trim().parse::<i32>().ok()?;
            let full = self.current_monitor().map(|m| (m.work.width, m.work.height));
            PRESETS.into_iter().find(|id| match *id {
                ID_PRESET1 => (w, h) == (600, 400),
                ID_PRESET2 => (w, h) == (800, 450),
                ID_PRESET3 => (w, h) == (1280, 720),
                _ => Some((w, h)) == full,
            })
        }
        fn current_monitor(&self) -> Option<&Monitor> {
            let index = unsafe { SendMessageW(self.handle(ID_MONITOR), CB_GETCURSEL, 0, 0) };
            self.monitors.get(index.max(0) as usize)
        }
        fn command(&mut self, id: usize, notification: u32) -> AppResult<()> {
            if id == ID_SELECTION && notification == CBN_SELCHANGE { return self.select(); }
            if id == ID_MONITOR && notification == CBN_SELCHANGE { self.invalidate(&PRESETS); return Ok(()); }
            if (id == ID_WIDTH || id == ID_HEIGHT) && notification == EN_CHANGE_CODE {
                self.invalidate(&PRESETS);
                return Ok(());
            }
            if notification != BN_CLICKED { return Ok(()); }
            match id {
                ID_SCAN => { self.update_monitors()?; self.refresh(true) }
                ID_PRESET1 | ID_PRESET2 | ID_PRESET3 | ID_FULLSCREEN => {
                    let size = match id {
                        ID_PRESET1 => Size { width: 600, height: 400 },
                        ID_PRESET2 => Size { width: 800, height: 450 },
                        ID_PRESET3 => Size { width: 1280, height: 720 },
                        _ => {
                            let monitor = self.current_monitor().ok_or("Không tìm thấy màn hình")?;
                            Size { width: monitor.work.width, height: monitor.work.height }
                        }
                    };
                    unsafe { set_text(self.handle(ID_WIDTH), &size.width.to_string()); set_text(self.handle(ID_HEIGHT), &size.height.to_string()); }
                    // EN_CHANGE arrives while this App is borrowed, so repaint here.
                    self.invalidate(&PRESETS);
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
                ID_FIT => {
                    self.config.fit_grid = !self.config.fit_grid;
                    self.invalidate(&[ID_FIT]);
                    Ok(())
                }
                ID_SAVE => {
                    self.save_settings()?;
                    self.status("Đã lưu cấu hình", Level::Info);
                    Ok(())
                }
                ID_RESTORE => {
                    if self.auto { self.set_auto(false); }
                    self.backend.restore_all()?;
                    self.refresh(false)?;
                    self.status("Đã khôi phục vị trí, kích thước và kiểu cửa sổ", Level::Info);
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
                    self.status(&e, Level::Error);
                }
                self.next_auto = Instant::now() + Duration::from_secs(self.config.interval_secs);
            }
            if now >= self.next_refresh {
                if let Err(e) = self.refresh(false) {
                    self.status(&e, Level::Error);
                    self.next_refresh = Instant::now() + Duration::from_secs(self.config.refresh_secs);
                }
            }
        }
        fn viewport(&self) -> i32 {
            let mut r: RECT = unsafe { zeroed() };
            unsafe { GetClientRect(self.hwnd, &mut r); }
            (self.unscaled(r.bottom) - STATUS_HEIGHT).max(1)
        }
        fn resize(&mut self) {
            unsafe {
                let mut r: RECT = zeroed();
                GetClientRect(self.hwnd, &mut r);
                self.width = self.unscaled(r.right).max(440);
                let viewport = self.viewport();
                self.scroll = self.scroll.clamp(0, (CONTENT_HEIGHT - viewport).max(0));
                for control in &self.controls {
                    let (mut x, mut y, mut w, mut h) = self.place(control);
                    if control.kind == Kind::Status || (control.y == 0 && control.height == STATUS_HEIGHT) { y = viewport; }
                    let mut shown = y + h > 0 && y < viewport;
                    if y == viewport { shown = true; }
                    if control.kind == Kind::Edit {
                        // The rounded field is painted by the parent; centre the edit inside it.
                        let inner = if control.font == Font::Mono { 24 } else { 18 };
                        x += 6; w -= 12; y += (h - inner) / 2; h = inner;
                    }
                    if control.kind == Kind::Combo { shown = y + 32 > 0 && y < viewport; }
                    ShowWindow(control.handle, if shown { SW_SHOWNA } else { SW_HIDE });
                    MoveWindow(control.handle, self.scaled(x), self.scaled(y), self.scaled(w), self.scaled(h), 1);
                }
                let mut info: SCROLLINFO = zeroed();
                info.cbSize = size_of::<SCROLLINFO>() as u32;
                info.fMask = SIF_RANGE | SIF_PAGE | SIF_POS;
                info.nMin = 0;
                info.nMax = CONTENT_HEIGHT - 1;
                info.nPage = viewport as u32;
                info.nPos = self.scroll;
                SetScrollInfo(self.hwnd, SB_VERT, &info, 1);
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

    // ---- Drawing helpers -------------------------------------------------
    unsafe fn fill(dc: HDC, r: &RECT, color: u32) {
        let brush = CreateSolidBrush(color);
        FillRect(dc, r, brush);
        DeleteObject(brush);
    }
    unsafe fn round(dc: HDC, r: &RECT, radius: i32, fill_color: u32, border: u32) {
        let brush = CreateSolidBrush(fill_color);
        let pen = CreatePen(PS_SOLID, 1, border);
        let old_brush = SelectObject(dc, brush);
        let old_pen = SelectObject(dc, pen);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(brush);
        DeleteObject(pen);
    }
    unsafe fn text(dc: HDC, s: &str, r: &RECT, font: HFONT, color: u32, format: u32) {
        let mut rect = *r;
        let data = wide(s);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        let previous = SelectObject(dc, font);
        DrawTextW(dc, data.as_ptr(), (data.len() - 1) as i32, &mut rect,
            format | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, previous);
    }
    fn darken(color: u32) -> u32 {
        let c = |shift: u32| (((color >> shift) & 0xff) * 4 / 5) << shift;
        c(0) | c(8) | c(16)
    }

    unsafe fn paint(app: &App, theme: &Theme) {
        let mut ps: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(app.hwnd, &mut ps);
        if dc.is_null() { return; }
        let mut client: RECT = zeroed();
        GetClientRect(app.hwnd, &mut client);
        FillRect(dc, &client, theme.background);
        let s = |v: i32| app.scaled(v);
        let scroll = app.scroll;
        // Header, accent bar and logo.
        fill(dc, &RECT { left: 0, top: s(-scroll), right: client.right, bottom: s(HEADER_HEIGHT - scroll) }, HEADER);
        fill(dc, &RECT { left: 0, top: s(HEADER_HEIGHT - scroll), right: client.right, bottom: s(HEADER_HEIGHT + 3 - scroll) }, ACCENT);
        if !theme.logo.is_null() {
            DrawIconEx(dc, s(20), s(24 - scroll), theme.logo, s(48), s(48), 0, null_mut(), DI_NORMAL);
        }
        // Cards.
        for (top, bottom) in CARDS {
            let r = RECT { left: s(14), top: s(top - scroll), right: client.right - s(14), bottom: s(bottom - scroll) };
            round(dc, &r, s(14), SURFACE, CARD_BORDER);
        }
        // Rounded fields behind edit controls.
        for control in app.controls.iter().filter(|c| c.kind == Kind::Edit) {
            let (x, y, w, h) = app.place(control);
            round(dc, &app.screen_rect(x, y, w, h), s(8), FIELD, FIELD_BORDER);
        }
        // Status bar.
        let viewport = app.viewport();
        fill(dc, &RECT { left: 0, top: s(viewport), right: client.right, bottom: client.bottom }, HEADER);
        fill(dc, &RECT { left: 0, top: s(viewport), right: client.right, bottom: s(viewport) + 1 }, CARD_BORDER);
        EndPaint(app.hwnd, &ps);
    }

    unsafe fn draw_button(item: &DRAWITEMSTRUCT, app: &App, theme: &Theme) {
        let id = item.CtlID as usize;
        let Some(control) = app.controls.iter().find(|c| c.id == id) else { return; };
        let r = item.rcItem;
        let dc = item.hDC;
        let s = |v: i32| app.scaled(v);
        fill(dc, &r, control.bg);
        let label = get_text(item.hwndItem);
        let disabled = item.itemState & ODS_DISABLED != 0 || IsWindowEnabled(item.hwndItem) == 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        match control.kind {
            Kind::Toggle => {
                let on = app.config.always_on_top;
                let h = r.bottom - r.top;
                round(dc, &r, h, if on { ACCENT } else { SWITCH_OFF }, if on { ACCENT } else { SWITCH_OFF });
                let knob = s(20);
                let left = if on { r.right - knob - s(2) } else { r.left + s(2) };
                let brush = CreateSolidBrush(TEXT);
                let pen = CreatePen(PS_SOLID, 1, TEXT);
                let (ob, op) = (SelectObject(dc, brush), SelectObject(dc, pen));
                Ellipse(dc, left, r.top + (h - knob) / 2, left + knob, r.top + (h + knob) / 2);
                SelectObject(dc, ob); SelectObject(dc, op); DeleteObject(brush); DeleteObject(pen);
            }
            Kind::Check => {
                let on = app.config.fit_grid;
                let size = s(18);
                let top = r.top + (r.bottom - r.top - size) / 2;
                let bx = RECT { left: r.left, top, right: r.left + size, bottom: top + size };
                round(dc, &bx, s(5), if on { ACCENT } else { FIELD }, if on { ACCENT } else { FIELD_BORDER });
                if on {
                    let pen = CreatePen(PS_SOLID, s(2).max(2), TEXT);
                    let op = SelectObject(dc, pen);
                    MoveToEx(dc, bx.left + s(4), top + s(9), null_mut());
                    LineTo(dc, bx.left + s(8), top + s(13));
                    LineTo(dc, bx.left + s(14), top + s(5));
                    SelectObject(dc, op); DeleteObject(pen);
                }
                let tr = RECT { left: r.left + size + s(10), ..r };
                text(dc, &label, &tr, theme.font(Font::Normal), SOFT, DT_LEFT);
            }
            _ => {
                let preset_on = PRESETS.contains(&id) && app.active_preset() == Some(id);
                let (mut fill_color, mut border, mut fg) = match id {
                    ID_APPLY => (INDIGO, INDIGO, TEXT),
                    ID_ALL => (ORANGE, ORANGE, HEADER),
                    ID_AUTO if app.auto => (RED_BUTTON, RED_BUTTON, TEXT),
                    ID_AUTO => (GREEN_BUTTON, GREEN_BUTTON, TEXT),
                    ID_CASCADE => (PURPLE, PURPLE, TEXT),
                    ID_GRID => (TEAL, TEAL, TEXT),
                    ID_SAVE | ID_RESTORE => (control.bg, LINE, SOFT),
                    _ if preset_on => (INDIGO, ACCENT_LIGHT, TEXT),
                    _ => (FIELD, LINE, TEXT),
                };
                if disabled { fill_color = FIELD; border = FIELD; fg = MUTED; }
                else if pressed { fill_color = darken(fill_color); }
                round(dc, &r, s(8), fill_color, border);
                text(dc, &label, &r, theme.font(Font::Button), fg, DT_CENTER);
            }
        }
        if item.itemState & ODS_FOCUS != 0 {
            let pen = CreatePen(PS_SOLID, 1, ACCENT_LIGHT);
            let (ob, op) = (SelectObject(dc, GetStockObject(NULL_BRUSH)), SelectObject(dc, pen));
            RoundRect(dc, r.left, r.top, r.right, r.bottom, s(8), s(8));
            SelectObject(dc, ob); SelectObject(dc, op); DeleteObject(pen);
        }
    }

    unsafe fn draw_static(item: &DRAWITEMSTRUCT, app: &App, theme: &Theme) {
        let id = item.CtlID as usize;
        let Some(control) = app.controls.iter().find(|c| c.id == id) else { return; };
        let r = item.rcItem;
        let dc = item.hDC;
        let s = |v: i32| app.scaled(v);
        fill(dc, &r, control.bg);
        let label = get_text(item.hwndItem);
        match control.kind {
            Kind::Label(color, align) => {
                let format = if align == TextAlign::Center { DT_CENTER } else { DT_LEFT };
                text(dc, &label, &r, theme.font(control.font), color, format);
            }
            Kind::Pill => {
                let (bg, border, fg) = match id {
                    ID_COUNT if app.windows.is_empty() => (AMBER_BG, AMBER_BG, AMBER_TEXT),
                    ID_COUNT => (GREEN_BG, GREEN_BG, GREEN_TEXT),
                    ID_BADGE if app.auto => (GREEN_BG, GREEN_BG, GREEN_TEXT),
                    ID_BADGE => (FIELD, FIELD, SOFT),
                    _ => (FIELD, LINE, SOFT),
                };
                round(dc, &r, r.bottom - r.top, bg, border);
                text(dc, &label, &r, theme.font(Font::Small), fg, DT_CENTER);
            }
            Kind::Status => {
                let (dot, fg) = match app.level {
                    Level::Info => (GREEN, GREEN_TEXT),
                    Level::Warn => (AMBER, AMBER_TEXT),
                    Level::Error => (RED, RED_TEXT),
                };
                let size = s(8);
                let top = r.top + (r.bottom - r.top - size) / 2;
                let brush = CreateSolidBrush(dot);
                let pen = CreatePen(PS_SOLID, 1, dot);
                let (ob, op) = (SelectObject(dc, brush), SelectObject(dc, pen));
                Ellipse(dc, r.left, top, r.left + size, top + size);
                SelectObject(dc, ob); SelectObject(dc, op); DeleteObject(brush); DeleteObject(pen);
                let tr = RECT { left: r.left + size + s(10), ..r };
                text(dc, &label, &tr, theme.font(Font::Normal), fg, DT_LEFT);
            }
            _ => {}
        }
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
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
                if let Ok(theme) = state.theme.try_borrow() {
                    let dc = wparam as HDC;
                    SetTextColor(dc, TEXT);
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
                    let item = &*(lparam as *const DRAWITEMSTRUCT);
                    if item.CtlType == ODT_BUTTON { draw_button(item, &app, &theme); }
                    else if item.CtlType == ODT_STATIC { draw_static(item, &app, &theme); }
                    return 1;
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
                        app.status(&format!("Không lưu cấu hình khi thoát: {e}"), Level::Warn);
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
            auto: false, next_refresh: Instant::now(), next_auto: Instant::now(), scroll: 0, dpi,
            width: DESIGN_WIDTH, level: Level::Info,
        }) });
        let class_name = wide("SetTab.Rust.Manager.v2");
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
            // Show every card without scrolling when the screen is tall enough.
            let wanted = ((CONTENT_HEIGHT + STATUS_HEIGHT) as u32 * dpi / 96) as i32;
            let available = GetSystemMetrics(SM_CYFULLSCREEN) - 16;
            let height = if available > 300 { wanted.min(available) } else { (760 * dpi / 96) as i32 };
            let mut rect = RECT { left: 0, top: 0, right: (DESIGN_WIDTH as u32 * dpi / 96) as i32, bottom: height };
            AdjustWindowRectExForDpi(&mut rect, style, 0, 0, dpi);
            let hwnd = CreateWindowExW(0, class_name.as_ptr(), wide("Roblox Window Manager").as_ptr(), style,
                CW_USEDEFAULT, CW_USEDEFAULT, rect.right - rect.left, rect.bottom - rect.top,
                null_mut(), null_mut(), instance, &mut *state as *mut State as *const std::ffi::c_void);
            if hwnd.is_null() { UnregisterClassW(class_name.as_ptr(), instance); return Err(error("CreateWindowExW (manager)")); }
            // Dark title bar on Windows 10 20H1+ / 11; ignored elsewhere.
            let dark: BOOL = 1;
            DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as _, &dark as *const BOOL as *const std::ffi::c_void, size_of::<BOOL>() as u32);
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
