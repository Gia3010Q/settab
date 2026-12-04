# Đặc tả tính năng cho bản Rust SetTab

Bản Rust tái tạo công cụ **Gia Yêu Em / Roblox Window Manager** từ phân tích tĩnh, đồng thời bổ sung cấu hình, log và kiểm tra độc lập Windows. Tài liệu tách **hành vi gốc có bằng chứng**, **thiết kế Rust đề xuất/đang triển khai**, và **điều kiện nghiệm thu**. Sự hiện diện trong đặc tả không tự xác nhận chức năng đã được chạy thử. Tổng quan và dấu vết file ở [ANALYSIS.md](ANALYSIS.md).

Quy ước bằng chứng: `MizuAuto.py:<số>` là `firstlineno` của `qualname` trong [MizuAuto.code.json](artifacts/MizuAuto.code.json), đối chiếu [app-disassembly.txt](artifacts/app-disassembly.txt). File nguồn Python gốc không được phục hồi hoàn chỉnh. Nhãn tiếng Việt lấy từ JSON, không ghép từ chuỗi ASCII mất dấu.

## 1. Mô hình và nguyên tắc

- Đối tượng được quản lý là cửa sổ top-level đang hiển thị, tiêu đề không rỗng, thuộc process `RobloxPlayerBeta.exe`; không nhận diện đơn thuần bằng tiêu đề.
- Dùng `WindowId { handle, pid }`, `WindowInfo { id,title,rect }`, `Size`, `Rect` và `Monitor { name,work }`. Trước thao tác phải xác thực HWND, PID và process để loại handle đã bị tái sử dụng.
- Các tọa độ native là pixel vật lý có thể âm; width/height trong cấu hình là **kích thước khung ngoài** (outer window), kể cả native titlebar/frame. Giữ native frame theo luồng App gốc, không tạo custom overlay và không cộng 28 px vào layout. Không cam kết kích thước client/render bằng kích thước ngoài.
- Core config/layout/model/logging phải chạy và kiểm thử trên Linux; thao tác cửa sổ và GUI là Windows. Mọi FFI/GUI Windows được điều kiện hóa `cfg(target_os = "windows")`; ngoài Windows trả thông báo yêu cầu Windows hoặc dùng CLI demo/check.
- Lỗi native phải trả về caller, ghi log và thể hiện trạng thái phù hợp. Batch phải giữ thông tin về lỗi từng cửa sổ; không báo tổng thành công nếu API thất bại.

## 2. Hợp đồng từng tính năng

| ID | Tính năng, input | Output / hành vi gốc có bằng chứng | Hợp đồng Rust và ghi chú triển khai |
|---|---|---|---|
| F01 | Khởi động GUI, đường dẫn config tùy chọn | App title `Roblox Window Manager`, 520×760, min 460×580; quét sau 500 ms (`App.__init__`, `:377`) | Load/validate config trước GUI; dựng Win32 native với tiếng Việt Unicode; lỗi được hiển thị. Không chạy EXE gốc để dựng UI. |
| F02 | Quét thủ công và định kỳ | PID có tên đúng `RobloxPlayerBeta.exe`, visible HWND, title khác rỗng (`find_roblox_processes`, `:79`, callback `:85`); refresh 3 giây (`:850`) | EnumWindows + đọc process image, giữ HWND/PID; xử lý process kết thúc/access denied mà không crash toàn lượt quét. Rust có thể so tên không phân biệt hoa thường, phải coi là khác biệt nhỏ so với Python. |
| F03 | Danh sách và lựa chọn | `Roblox N`, kích thước ngoài, count badge, dropdown; refresh chọn lại dòng đầu (`:806`) | Listbox và combo đồng bộ; giữ lựa chọn theo HWND+PID khi còn tồn tại là nâng cấp. Khi không còn, chọn hợp lệ hoặc hiện trạng thái rỗng. Kích thước hiển thị là khung ngoài. |
| F04 | Focus cửa sổ được chọn | Dropdown gọi restore + SetForegroundWindow (`:863`, `:870`, `bring_window_to_front`, `:95`); listbox chỉ đồng bộ giá trị (`:854`) | Restore/focus qua backend, kiểm tra lỗi foreground. Nếu listbox cũng focus thì ghi là thay đổi UX. Không cam kết vượt chính sách foreground của Windows. |
| F05 | Width/height | Mặc định 500×300; int ≥100; MessageBox lỗi nếu sai (`_get_size`, `:876`) | Hai số trong 100..=16384; không sửa cửa sổ khi invalid. Khoảng tối đa là bổ sung Rust để tránh hình học vô lý. |
| F06 | Preset | `600×400`, `800×450`, `1280×720`, `Fullscreen`; chỉ điền ô, không tự Apply (`:586`, closure `:631`) | Giữ ba preset số. Fullscreen Rust lấy kích thước work area của monitor đang chọn; đây khác gốc lấy toàn primary screen từ GetSystemMetrics(0/1). |
| F07 | Apply lựa chọn | Restore/focus, giữ x/y hiện tại, fallback (0,0), resize, status và refresh sau 400 ms (`:892`) | Validate size và WindowId; chụp state lần đầu, tạm strip frame để resize rồi khôi phục native style; thông báo thành công chỉ sau API thành công. Không cần sleep 50 ms trong UI thread. |
| F08 | Apply All | Quét mới; restore/resize tất cả tại vị trí cũ; sleep 50 ms từng HWND (`:915`) | Áp dụng cho snapshot mới, báo số thành công/lỗi; giữ kích thước nhất quán cùng một lượt. Quyền denied hoặc HWND biến mất không làm bỏ qua việc báo lỗi. |
| F09 | Start/Stop Auto; interval | Cờ `self.auto_enabled`, daemon thread; mỗi lượt đọc width/height/interval, quét mới và resize tất cả; interval ≥1, sai dùng 5 (`:938`, `:955`) | Một timer trên GUI thread, tránh nhiều worker; Start validate config, Stop hủy lịch. Size/interval mới được đọc khi áp dụng hoặc cập nhật điều khiển theo thiết kế UI. Interval hợp lệ 1..=86400. Không tự bật Auto khi load file. |
| F10 | Cascade Stack | (x,y)=(30i,30i), size nhập, không xét màn hình (`:978`) | Dùng monitor.work, giữ bước 30 px; wrap về slot đầu khi chạm biên để khung ngoài nằm trong work area. Gốc không wrap hay cộng monitor origin. |
| F11 | Grid Rows; số cột | cols=max(1,int), sai fallback ceil(sqrt(n)); x=(i%cols)w, y=(i//cols)h (`:996`) | cols 1..=256; cột thực min(cols,count); chiều cao hàng bằng outer height. Tính toàn bộ trước khi di chuyển. Từ chối grid không vừa work area, không tự đổi size. Invalid input được báo rõ thay vì fallback âm thầm. |
| F12 | ALWAYS TOP | Toggle `root.attributes('-topmost',...)` (`:790`) | Chỉ đổi z-order cửa sổ SetTab. Không biến Roblox thành always-top. Lưu lựa chọn vào config. |
| F13 | Status | Ready, count, Applied, Auto started/stopped, Cascade/Grid; success xanh, warn cam, error đỏ (`:746`, `:1020`) | Status và log cùng phản ánh kết quả thực; lỗi nhập liệu có thông báo ngắn, lỗi API giữ chi tiết ở log. |
| F14 | Thoát | Tắt cờ Auto, set stop_monitoring, hủy bar, root.destroy (`:1026`) | Hủy timer, restore các HWND đang quản lý từ snapshot, lưu cấu hình hợp lệ, đóng log. Rust không tạo overlay để hủy. Lỗi restore phải được ghi nhận, kể cả khi Drop best effort. |

F02 không hỗ trợ tự mở Roblox, đăng nhập nhiều tài khoản hay nhận diện player username. Không có bằng chứng nghiệp vụ về những chức năng đó để đưa vào bản port.

## 3. Giao diện và nhãn cần giữ

Bố cục dọc với header, vùng nội dung có cuộn chứa bốn nhóm, footer trạng thái. Root có thể resize; tại kích thước tối thiểu mọi control phải truy cập được qua cuộn/điều hướng bàn phím.

| Vùng | Nhãn chính xác |
|---|---|
| Header | `GIA YÊU EM` · `🎵  tiktok: Gia Roblox` · `ALWAYS TOP` · `v2.1` |
| Detected Windows | `🎮` · `Detected Windows` · `Tự động làm mới mỗi 3 giây` · `🔍  Quét` · `CỬA SỔ ĐANG CHỌN` · `Waiting for Roblox...` |
| Window Size | `📐` · `Window Size` · `Đặt kích thước pixel cho cửa sổ Roblox` · `WIDTH` · `HEIGHT` · `pixels` · `PRESET NHANH` |
| Presets | `600×400` · `800×450` · `1280×720` · `Fullscreen` |
| Actions | `⚡` · `Actions` · `Áp dụng kích thước hoặc bật chế độ tự động` · `Apply` · `Apply All` |
| Auto | `▶  Start Auto` / `⏹  Stop Auto` · `Interval:` · `giây` · `IDLE` / `RUNNING` |
| Arrange | `⊞` · `Arrange Windows` · `Sắp xếp nhiều cửa sổ Roblox trên màn hình` · `Số cột mỗi hàng:` · `cột` · `🗂  Cascade Stack` · `⊞  Grid Rows` |
| Footer | `●` · `Ready to operate` · `v2.1` |

Nhãn bổ sung như chọn monitor, Save/Restore là chức năng Rust mới; không trình bày như thành phần có sẵn trong Tkinter gốc. Nếu `refresh_secs` khác 3 thì phụ đề refresh phải theo giá trị thực, tránh hiện “mỗi 3 giây” khi timer chạy khác.

Giao diện gốc dùng Segoe UI và Consolas, nền `#070b14`, card `#111827`, accent tím `#6366f1`, chữ `#f1f5f9`. Logo ở `artifacts/gia_logo.ico/png`. Tái sử dụng tài nguyên local không cần sinh hình mới. Native control có thể có khác biệt về hover, gradient, emoji, caret và metrics so với Tkinter; không tuyên bố giao diện khớp từng pixel khi chưa so trên Windows.

Thông báo quan trọng gốc để đối chiếu:

- `Lỗi` — `Kích thước tối thiểu là 100×100!`
- `Lỗi nhập liệu` — `Vui lòng nhập các số hợp lệ!`
- `Info` — `No Roblox windows found. Please open Roblox first.`
- `Thông báo` — `Không tìm thấy cửa sổ Roblox!`
- `Tìm thấy N cửa sổ Roblox`, `Không tìm thấy cửa sổ Roblox nào`
- `Auto mode bắt đầu`, `Đã dừng Auto mode`

## 4. Native backend và fidelity

Bằng chứng luồng resize gốc: `modify_roblox_window :99` tạm bỏ CAPTION/THICKFRAME/BORDER/SIZEBOX, thêm POPUP, đặt rect rồi khôi phục CAPTION/THICKFRAME và bỏ POPUP. Nhóm `build_custom_titlebar :129`, close `:160`, maximize `:168`, minimize `:183`, drag `:191/:194`, sync `:220`, monitor loop `:249` có code nhưng **App gốc không gọi hàm dựng bar/start monitor**. Bản Rust giữ native frame, không nối overlay như hành vi mặc định.

Hợp đồng backend:

1. Khi quản lý HWND lần đầu, lưu style, WINDOWPLACEMENT/rect trước khi strip frame. Xác thực process identity lại ở từng thao tác. Không ghi đè snapshot ban đầu bằng trạng thái đã thay đổi.
2. Apply restore cửa sổ nếu đang minimize; tạm strip các bit frame và thêm POPUP, dùng SetWindowPos với outer size, sau đó luôn cố khôi phục style trước thao tác. Giữ nguyên style gốc thay vì ép thêm CAPTION/THICKFRAME một cách vô điều kiện là khác biệt nhỏ có chủ ý.
3. Khi resize thất bại, vẫn cố trả native frame; với lần apply đầu thất bại cố rollback snapshot. Trả lỗi resize và lỗi restore riêng nếu cả hai cùng hỏng. Không cố giữ borderless để chờ một custom titlebar không được dùng.
4. Native titlebar của Roblox đảm nhiệm drag/minimize/maximize/close. Không có nút ép terminate process từ SetTab; helper terminate của Python không được nối thành tính năng mới.
5. Restore/thoát khôi phục snapshot đã lưu, không tác động HWND khác có cùng handle. Nếu HWND đã chết/reused thì bỏ snapshot không còn hợp lệ; lỗi access denied còn khả năng retry phải được báo và giữ state thích hợp.
6. Tất cả FFI/window operations thực hiện trên GUI thread; dùng timer thay cho thread đọc widget. `NativeBackend` không nên truyền sang thread khác. Callback EnumWindows/monitor không unwind qua FFI.
7. DPI awareness phù hợp và kiểm tra nhiều màn hình có tọa độ âm. ALWAYS TOP chỉ đặt app; backend có thể giữ z-order hiện có thay vì ép Roblox NOTOPMOST như gốc, cần ghi là thay đổi có chủ ý.

Win32 API đủ để thực hiện mà không bundle Python/Tcl/Tk: EnumWindows, GetWindowThreadProcessId, QueryFullProcessImageNameW, GetWindowRect/GetWindowPlacement, Get/SetWindowLongPtrW, SetWindowPos, EnumDisplayMonitors/GetMonitorInfoW và ShowWindow/SetForegroundWindow. Các hàm trả lỗi native phải dùng GetLastError đúng quy ước zero-success của API tương ứng.

## 5. Layout thuần nền tảng

Input: `count`, `Size`, work-area `Rect`, `columns`, `Layout::{Cascade,Grid}`. Output: `Result<Vec<Rect>,String>` chứa **outer window rect** theo thứ tự cửa sổ. Không gọi Win32, không đọc GUI.

Với work area `(ax,ay,aw,ah)`, outer size `(w,h)`:

- Grid: `c=min(columns,count)`, `r=ceil(count/c)`; cần `c*w<=aw` và `r*h<=ah`. Rect i: `x=ax+(i%c)*w`, `y=ay+(i/c)*h`.
- Cascade: `s=min((aw-w)/30,(ah-h)/30)+1`; offset `d=(i%s)*30`; rect i: `(ax+d,ay+d,w,h)`.
- Count 0 trả vector rỗng với input hình học/size hợp lệ. Grid columns 0 bị từ chối; cascade không sử dụng columns.
- Size/area không hợp lệ, monitor edges vượt i32, một cửa sổ không vừa, grid overflow hoặc count >10.000 trả lỗi. Tính trung gian bằng i64 và kiểm soát allocation.

Ví dụ 4 cửa sổ 500×300, area `(0,0,1920,1040)`, 2 cột: grid ở `(0,0)`, `(500,0)`, `(0,300)`, `(500,300)`, trùng công thức gốc khi gốc monitor là 0 và layout vừa màn hình. Với monitor phụ, cộng gốc monitor; nếu grid không vừa thì báo lỗi trước khi di chuyển, khác gốc có thể đưa cửa sổ ra ngoài màn hình.

## 6. Config và log — bổ sung Rust

File UTF-8 `key=value`, hỗ trợ dòng trống và comment cả dòng `#`, khóa thiếu giữ default. Không âm thầm bỏ key lạ/duplicate/sai kiểu; lỗi phải chỉ được dòng hoặc key. Giới hạn file 64 KiB. Đường dẫn mặc định Windows `%LOCALAPPDATA%\SetTab\settab.conf`, fallback `settab.conf`; Linux theo XDG_CONFIG_HOME tuyệt đối hoặc `$HOME/.config/settab/settab.conf`, sau đó fallback.

| Khóa | Mặc định | Miền hợp lệ / nghĩa |
|---|---:|---|
| `width` | 500 | 100..=16384 outer window pixels |
| `height` | 300 | 100..=16384 outer window pixels |
| `interval_secs` | 5 | 1..=86400 giây Auto |
| `refresh_secs` | 3 | 1..=3600 giây refresh list |
| `columns` | 2 | 1..=256 |
| `monitor` | 0 | 0..=255, zero-based trong danh sách monitor hiện tại; phải kiểm tra còn tồn tại khi dùng |
| `always_on_top` | false | Chỉ `true` hoặc `false`, cho app |
| `fit_grid` | true | Grid Rows luôn dùng width/height; `true` = tự thu nhỏ giữ tỉ lệ khi lưới không vừa work area (không bao giờ phóng to, mỗi ô ≥ 100×100); `false` = báo lỗi nếu không vừa |

Không có khóa auto-start trong giao diện cấu hình hiện tại. Số monitor trong file là index, không là định danh hardware bền vững; rút/cắm monitor có thể thay đổi index. Khi index không tồn tại phải báo hoặc chọn fallback có thông tin rõ.

Save phải validate trước, ghi file tạm cùng thư mục, flush/sync rồi replace để lỗi ghi không cắt cụt config cũ; xử lý replace-existing trên Windows và dọn file tạm khi lỗi. Đừng tự đánh giá phép rename trên Linux là bằng chứng replace Windows hoạt động.

Log append UTF-8, timestamp Unix UTC có milliseconds, level và message; escape CR/LF để một sự kiện nằm trên một dòng. Log lỗi FFI, batch, restore và vòng đời auto/config cần đủ ngữ cảnh HWND/PID nhưng không giả lập thông tin user Roblox. Hàm Logger phải trả lỗi I/O; việc caller xử lý hay best effort lúc thoát cần rõ. Rotation/retention chưa là yêu cầu đang triển khai.

## 7. CLI và hỗ trợ ngoài Windows — bổ sung Rust

| Lệnh | Input / output mong đợi |
|---|---|
| `settab --help` / `-h` | In cách dùng, exit 0 |
| `settab --config PATH` | Dùng file chỉ định; nếu không có file thì dùng defaults theo hợp đồng Config.load |
| `settab --check-config [--config PATH]` | Parse và validate, in đường dẫn/settings, exit 0; invalid exit khác 0 |
| `settab --demo [--config PATH]` | In kế hoạch cascade/grid cho 4 cửa sổ trên work area giả định 1920×1040; không sửa cửa sổ thật |
| `settab` trên Windows | Khởi động GUI |
| `settab` ngoài Windows | Lỗi rõ yêu cầu Windows, gợi ý demo/check-config |
| Mode trùng, option lạ, thiếu PATH | Lỗi ngắn có hướng dẫn, exit khác 0 |

`--check-config` xác nhận miền dữ liệu, không xác nhận monitor index còn tồn tại hoặc layout vừa màn hình Windows thật. `--demo` là kế hoạch hình học, không benchmark hay thử backend.

## 8. Điều kiện nghiệm thu và bằng chứng cần thu

Các kiểm tra core có thể chạy trên Linux:

- `cargo build` và `cargo test` thành công; parser kiểm tra default, whitespace/comments, partial config, duplicate/unknown, bool sai, miền số, UTF-8/file quá lớn và lưu đọc lại.
- Save ghi đè cấu hình đang có, invalid save giữ dữ liệu cũ, lỗi đường dẫn/directory được báo, dọn temporary files.
- Grid/cascade có tọa độ đúng, giữ monitor origin âm, khung ngoài luôn trong work area; kiểm tra zero/count lớn/overflow, grid quá cỡ, cascade wrap và cột thừa.
- Logger append sau mở lại, newline không tạo record giả; lỗi mở file được trả về.
- CLI help/demo/check, invalid config và unsupported-platform có exit status đúng; không dùng test chỉ lặp hằng số triển khai.

Các kiểm tra compile Windows tách biệt:

- `cargo check --target x86_64-pc-windows-gnu` hoặc target MSVC tương ứng để type-check code Windows và `windows-sys` feature/import. Việc target standard library/toolchain thiếu phải báo là chưa kiểm tra, không coi Linux PASS là Windows PASS.
- Cross-link bản EXE cần linker Windows thích hợp (MinGW). Resource/manifest đã kiểm tra riêng bằng windres + PE mẫu; EXE Rust thật vẫn cần build trên máy có std Windows.

Các kiểm tra thủ công chỉ có ý nghĩa trên Windows với cửa sổ Roblox thật:

- 0/1/nhiều cửa sổ; process khác có title Roblox bị bỏ qua; cửa sổ đóng giữa enum/apply; quyền denied không crash.
- Nhãn tiếng Việt không lỗi Unicode, DPI/scroll/resize/keyboard và mọi control truy cập được ở 460×580; so các nhãn/layout với đặc tả.
- Apply/All/Auto giữ outer size theo hợp đồng, Start–Stop–Start không sinh vòng auto trùng, không freeze kéo dài; quét phát hiện cửa sổ mới.
- List/combobox giữ đúng lựa chọn theo HWND+PID, focus không thành công được xử lý; timer refresh đúng config.
- Grid/Cascade trên monitor phụ có origin âm, taskbar và DPI khác nhau; fullscreen dùng work area và giữ native frame.
- Native frame còn hoạt động sau resize: drag/minimize/maximize/close; restore/exit trả style/placement; lỗi restore được log; đóng app không giết process Roblox.
- ALWAYS TOP chỉ tác động app; config persist/reload và log không mất sự kiện lỗi.

## 9. Giới hạn phải nêu khi bàn giao

Chưa chạy EXE gốc nên không có ảnh chụp hay so sánh động. Những helper gốc không được gọi không được tính là parity GUI. Config/log/monitor picker/snapshot restore và layout giữ trong màn hình là phần bổ sung Rust; không bật custom titlebar helper còn rời của gốc. Build/test Linux không kiểm tra FFI hay GUI Windows; Windows cross-check cũng không chứng minh runtime đúng. Giới hạn quyền admin, foreground policy, DPI, thay đổi từ Roblox và thao tác người dùng đồng thời vẫn cần thử trên máy thật. Không tự công bố mức phủ 100%, hoàn toàn tương đương hay bản phát hành sẵn dùng nếu chỉ mới có compile/type-check.

## 10. Trạng thái bàn giao mã nguồn

Đã có GUI và stub trong `src/ui.rs`, adapter native trong `src/platform/windows.rs`, core/config/log/CLI. Đã nối Apply/All/Auto, preset, Cascade/Grid, Save/Restore, chọn monitor và ALWAYS TOP. CLI lỗi không mở hộp thoại GUI; demo mô tả outer dimensions. Log dùng hậu tố `<config>.log` để tránh ghi đè config có đuôi `.log`.

GUI nạp logo gốc từ icon resource ID 1 (fallback `IDI_APPLICATION` nếu EXE không có resource). `build.rs` nhúng `resources/settab.rc`: icon, manifest asInvoker/PerMonitorV2/Common Controls v6/UTF-8 và version info. Không yêu cầu administrator như gốc (thay đổi có chủ ý). Giao diện native tái tạo nhãn và nhóm chức năng nhưng chưa được so từng pixel trên Windows.

Kết quả kiểm tra 2026-12-04 (rustc/cargo 1.97.0, Linux): `cargo build` PASS, `cargo test` PASS 30/30 (11 unit + 5 CLI + 10 core + 4 resource), `cargo clippy --all-targets` 0 warning; resource được biên dịch bằng windres, link vào PE mẫu và xác minh bằng pefile. **Chưa type-check được mã Windows** trong lần này vì không tải được std cho target Windows; Wine không chạy được trong sandbox. Chi tiết tại [artifacts/build-validation.txt](artifacts/build-validation.txt) và [README.md](README.md).
