# Phân tích tĩnh SetTab_0_t0b5.exe

Bản gốc là ứng dụng Windows quản lý các cửa sổ Roblox, viết bằng Python 3.14 và Tkinter, được PyInstaller đóng gói một file. Chuỗi mô tả tự nhận là **“Gia Yêu Em - Roblox Window Manager”**; tiêu đề cửa sổ chính là **“Roblox Window Manager”**, nhãn thương hiệu **“GIA YÊU EM”**, nhãn phiên bản trong giao diện **v2.1**. Tên file `0_t0b5` không đủ để xác nhận phiên bản sản phẩm khác.

Báo cáo dựa hoàn toàn vào đọc tĩnh EXE và các artifact đã trích. **Không chạy EXE, không nạp thực thi module MizuAuto, không gọi chức năng Windows của bản gốc.** Những gì mô tả là hành vi suy ra từ bytecode; không phải kết quả thử giao diện trên Windows.

## 1. Định danh và cấu trúc

| Thuộc tính | Giá trị / bằng chứng |
|---|---|
| File | `SetTab_0_t0b5.exe` |
| Dung lượng | 19.742.683 byte |
| SHA-256 | `4b6eb555dd8fdebe4a6f537b809d8ad77e6459d258c4dedfb4fd6b903745e822` |
| Định dạng | PE32+ x86-64, subsystem Windows GUI; [pe-headers.txt](artifacts/pe-headers.txt) |
| Entry point | RVA `0xe120`, image base `0x140000000` |
| PE timestamp | 2026-06-27 10:12:58; đây là trường header, không chứng minh ngày phát hành |
| Đóng gói | PyInstaller one-file; chuỗi hidden window, `_MEIPASS`, bootloader và archive phù hợp nhau |
| Runtime | `python_version: 314`, `python314.dll`; [archive-index.json](artifacts/archive-index.json) |
| Main | Entry kiểu `s`, tên `MizuAuto`, marshal 66.025 byte, nén 26.051 byte, offset file 421.692 |
| Archive | Bắt đầu offset 397.312, cookie tại 19.742.595; 977 entry: 965 loại `b`, 5 `m`, 5 `s`, 1 `o`, 1 `z` |
| PYZ | `PYZ.pyz` 2.623.404 byte; danh sách 238 tên module/package trong [pyz-modules.json](artifacts/pyz-modules.json) |
| Quyền | Manifest `requestedExecutionLevel level="requireAdministrator" uiAccess="false"`; [strings-ascii.txt](artifacts/strings-ascii.txt), dòng 1293 |
| Chữ ký PE | Security Directory bằng 0 trong header đã trích; không có bảng chứng thư Authenticode tại directory này |
| Hình | `gia_logo.ico` 114.840 byte, `gia_logo.png` 472.777 byte; đã trích tại [artifacts/](artifacts/) |

Các entry loại `b` gồm cả runtime và dữ liệu Tcl/Tk; không nên hiểu 965 entry là 965 module nghiệp vụ. Import DLL của PE ngoài cùng chủ yếu mô tả bootloader, không thay thế phân tích module Python nằm trong archive.

## 2. Nguồn bằng chứng và cách đọc

| Nguồn | Dùng để xác nhận | Giới hạn |
|---|---|---|
| [MizuAuto.code.json](artifacts/MizuAuto.code.json) | Code object, `qualname`, `firstlineno`, constants Unicode, names, locals, bytecode hex | Không phải mã nguồn Python khôi phục đầy đủ |
| [app-disassembly.txt](artifacts/app-disassembly.txt) | Luồng gọi, nhánh, toán học và đối số Win32 | Một số toán tử hiển thị `?`, số nguyên nhỏ nằm ở `LOAD_SMALL_INT` thay vì constants |
| [module-bindings.txt](artifacts/module-bindings.txt) | Những import, global và định nghĩa tại module | Có tên trong binding không có nghĩa hàm được gọi |
| [app-strings.txt](artifacts/app-strings.txt) | Tìm nhanh tên API và chuỗi | Công cụ strings làm vỡ dấu tiếng Việt; lấy nhãn chính xác từ JSON |
| [archive-index.json](artifacts/archive-index.json), [PYZ.pyz](artifacts/PYZ.pyz) | Đóng gói, runtime và dependency | Thư viện được bundle không đồng nghĩa chức năng của nó được sử dụng |
| [pe-headers.txt](artifacts/pe-headers.txt), [strings-ascii.txt](artifacts/strings-ascii.txt), [strings-utf16.txt](artifacts/strings-utf16.txt) | Kiến trúc, manifest, bootloader | Header timestamp/chuỗi không xác thực danh tính tác giả |

Các số dạng `MizuAuto.py:892` bên dưới là `firstlineno` của code object trong artifact, **không phải file nguồn đã có trên đĩa**. Offset bytecode được dùng khi cần phân biệt định nghĩa với lời gọi. JSON giữ đúng Unicode nên đáng tin hơn `app-strings.txt` để tái tạo giao diện.

## 3. Thành phần và khởi động

Luồng module: import `sys`, `subprocess`, `os` → gọi `install_required_modules` → import Tkinter, threading, time, math, ctypes, psutil và pywin32 → định nghĩa helper, widget và `App` → nếu `__name__ == '__main__'` thì `request_admin_privileges()` → `tk.Tk()` → `App(root)` → `root.mainloop()`.

- `install_required_modules` (`:11`) trả về ngay nếu `sys.frozen` đúng. Với script Python chưa đóng gói, hàm thử import `psutil`, `win32gui`, `PIL`, `requests`, gọi `python -m pip install` cho package thiếu (`pywin32`, `Pillow` tương ứng), sau đó `os.execv` chạy lại. Không suy ra bản EXE sẽ chạy pip: nhánh frozen bỏ qua việc này.
- `_resource_path` (`:31`) lấy `sys._MEIPASS` khi frozen, nếu không dùng thư mục của `__file__`. Logo không phải tải từ mạng.
- `request_admin_privileges` (`:67`) dùng `IsUserAnAdmin`, nếu chưa có quyền thì `ShellExecuteW(..., 'runas', ...)`, sau đó thoát process hiện tại; lỗi có MessageBox “Admin Error”. Manifest cũng đã yêu cầu admin.
- Module dùng `psutil`, `win32gui`, `win32process`, `win32con`, `win32api`; Pillow trong header để mở logo và resize 42×42. `requests` có trong helper dependency nhưng không thấy lời gọi HTTP trong code nghiệp vụ MizuAuto.
- Các biến toàn cục gồm `active_titlebars`, `drag_data`, hai `threading.Event` (`stop_monitoring`, `stop_detection`), `auto_enabled`, `roblox_window_mapping`, `roblox_window_indices`. Auto thực tế của GUI dùng `self.auto_enabled`.

## 4. Giao diện gốc

`App.__init__` (`:377`) đặt cửa sổ 520×760, kích thước tối thiểu 460×580, màu nền tối; `WM_DELETE_WINDOW` nối vào `cleanup`. Ưu tiên icon ICO, fallback PNG nếu thiếu. Sau khi dựng UI, quét lần đầu sau 500 ms, bắt đầu lịch refresh sau 3000 ms, hiệu ứng chấm trạng thái sau 700 ms.

`_build_ui` (`:410`) có header, dải gradient cao 3 px, canvas cuộn dọc chứa bốn card theo thứ tự dưới đây, thanh trạng thái ở đáy. Canvas có scrollbar và binding bánh xe chuột. Đây là bố cục dọc, không phải bốn tab.

| Vùng | Nhãn và điều khiển xác nhận từ JSON |
|---|---|
| Header (`:450`) | Logo 42×42 (fallback chữ `G`), `GIA YÊU EM`, `🎵  tiktok: Gia Roblox`, `ALWAYS TOP`, toggle, `v2.1` |
| Windows (`:529`) | `🎮`, `Detected Windows`, `Tự động làm mới mỗi 3 giây`, badge đếm, `🔍  Quét`, listbox cuộn, `CỬA SỔ ĐANG CHỌN`, OptionMenu |
| Size (`:586`) | `📐`, `Window Size`, `Đặt kích thước pixel cho cửa sổ Roblox`, `WIDTH`, `HEIGHT`, `pixels`, dấu ×; mặc định 500 và 300; `PRESET NHANH`: `600×400`, `800×450`, `1280×720`, `Fullscreen` |
| Actions (`:652`) | `⚡`, `Actions`, `Áp dụng kích thước hoặc bật chế độ tự động`, `Apply`, `Apply All`, `▶  Start Auto`, `Interval:`, mặc định `5`, `giây`, badge `IDLE` |
| Arrange (`:707`) | `⊞`, `Arrange Windows`, `Sắp xếp nhiều cửa sổ Roblox trên màn hình`, `Số cột mỗi hàng:`, mặc định `2`, `cột`, `🗂  Cascade Stack`, `⊞  Grid Rows` |
| Status (`:746`) | Chấm `●`, `Ready to operate`, `v2.1`; nội dung/màu đổi theo loại trạng thái |

Font chính `Segoe UI`, chữ danh sách dùng `Consolas`. Các màu module: BG `#070b14`, SURFACE `#111827`, SURFACE2 `#1c2536`, SURFACE3 `#252f42`, BORDER `#2a3650`, ACCENT `#6366f1`, ACCENT2 `#8b5cf6`, GREEN `#10b981`, RED `#ef4444`, ORANGE `#f59e0b`, TEXT `#f1f5f9`, SUBTEXT `#64748b`. `FlatBtn` (`:328`) và `GlowEntry` (`:353`) bọc widget Tk, thêm trạng thái hover/focus/nhấn.

Nhãn TikTok chỉ có binding đổi màu khi hover trong `_build_header`; không thấy lời gọi mở trình duyệt hoặc URL. `ALWAYS TOP` (`_toggle_top`, `:790`) gọi `root.attributes('-topmost', ...)`: áp dụng **cửa sổ công cụ**, không ép các cửa sổ Roblox luôn nổi.

## 5. Phát hiện và chọn cửa sổ

`find_roblox_processes` (`:79`) thu PID có `proc.info['name'] == 'RobloxPlayerBeta.exe'` từ `psutil.process_iter(['pid','name'])`. Callback `EnumWindows` (`:85`) chỉ giữ HWND có `IsWindowVisible`, PID trong tập và `GetWindowText` không rỗng. Không chỉ tìm chuỗi “Roblox” trên tiêu đề. So sánh tên process gốc phân biệt hoa thường theo phép so sánh chuỗi Python; không thấy lọc đường dẫn cài đặt, tài khoản hay game.

`refresh_window_list` (`:806`) dựng lại toàn bộ hai mapping, listbox và OptionMenu. Cửa sổ được đánh số `Roblox 1`, `Roblox 2`, ... theo kết quả enum, hiển thị kích thước `GetWindowRect` là chiều rộng/cao **khung ngoài**, có fallback chỉ nhãn nếu đọc rect lỗi. Mỗi refresh đặt giá trị chọn về phần tử đầu tiên; số thứ tự không là định danh bền vững. Trạng thái có `Tìm thấy N cửa sổ Roblox` hoặc `Không tìm thấy cửa sổ Roblox nào`; khi rỗng hiện `Waiting for Roblox...` và menu item disabled.

`_scheduled_refresh` (`:850`) quét và lên lịch lại mỗi 3000 ms. `Quét` gọi quét ngay. `_lb_sel` (`:854`) đồng bộ lựa chọn listbox vào menu trong lúc `_refreshing=True`; vì vậy thao tác chọn list không tự đi qua nhánh focus của trace. `_on_menu_select` (`:863`) bỏ qua trong refresh, nếu chọn nhãn hợp lệ thì gọi `select_roblox_window` (`:870`), rồi `bring_window_to_front` (`:95`): `ShowWindow(SW_RESTORE)` và `SetForegroundWindow`.

## 6. Resize, preset và auto

`_get_size` (`:876`) chuyển hai ô sang `int`, yêu cầu mỗi chiều ≥100; không thấy giới hạn tối đa. Lỗi hiển thị `Lỗi` / `Kích thước tối thiểu là 100×100!`, hoặc `Lỗi nhập liệu` / `Vui lòng nhập các số hợp lệ!`. Preset chỉ điền hai ô; `Fullscreen` dùng `GetSystemMetrics(0/1)` của màn hình chính, không resize ngay và không dùng work area.

`Apply` (`:892`) tìm HWND đã chọn, nếu thiếu thì MessageBox `Info` / `No Roblox windows found. Please open Roblox first.`. Sau validate, restore/focus cửa sổ, đọc vị trí hiện tại (fallback 0,0), gọi helper resize, chờ 0,05 giây, cập nhật `Applied W×H → Roblox N`, quét lại sau 400 ms.

`Apply All` (`:915`) quét mới danh sách, restore và resize từng cửa sổ tại vị trí cũ, chờ 0,05 giây mỗi cửa sổ, cập nhật tổng và lên lịch refresh 400 ms. Batch chạy trong callback UI nên thời gian tăng theo số cửa sổ; không thấy cơ chế đếm thành công/thất bại chi tiết.

**Chi tiết style dễ hiểu sai:** `modify_roblox_window` (`:99`, disassembly dòng 561 trở đi) lấy GWL_STYLE, bỏ CAPTION/THICKFRAME/BORDER/SIZEBOX, thêm POPUP; `SetWindowPos(HWND_NOTOPMOST, x,y,w,h, FRAMECHANGED|SHOWWINDOW)`. Sau đó đọc style lại, thêm CAPTION và THICKFRAME, bỏ POPUP, gọi `SetWindowPos(..., FRAMECHANGED|NOSIZE|NOMOVE|SHOWWINDOW)`. Như vậy luồng resize gốc **trả caption và thick frame về**, không giữ borderless và không gọi `build_custom_titlebar`. Không dùng `AdjustWindowRectEx` để bảo đảm kích thước client chính xác sau khi khôi phục frame; không nên cam kết ô 500×300 luôn bằng diện tích render Roblox 500×300. Helper bắt `Exception`, chỉ `print('Error resizing window: ...')`, không trả kết quả thành công cho UI.

`toggle_auto_detection` (`:938`) bật/tắt `self.auto_enabled`, đổi nút `▶  Start Auto` ↔ `⏹  Stop Auto`, badge `IDLE` ↔ `RUNNING` và tạo daemon thread chạy `_auto_loop` khi bật. `_auto_loop` (`:955`) mỗi chu kỳ:

1. Đọc interval bằng `max(1,int(...))`; nhập sai dùng 5 giây.
2. Đọc lại width/height; nếu sai số hoặc <100 thì ngủ interval và bỏ chu kỳ.
3. Quét tất cả cửa sổ mới, đọc rect và resize tại vị trí cũ; lỗi từng cửa sổ bị bỏ qua.
4. Ngủ interval rồi kiểm tra lại cờ bật.

Auto áp dụng lại kích thước cho **tất cả cửa sổ tìm thấy**, kể cả cửa sổ mở thêm; không chỉ cửa sổ đang chọn và không tự đăng nhập/mở Roblox. Worker đọc widget Tk từ thread nền. Cờ Boolean cộng `sleep` không cung cấp join/cancellation đồng bộ; bật-tắt-bật rất nhanh có thể để worker cũ còn sống khi cờ trở lại true. Đây là rủi ro suy ra từ code, chưa quan sát thực nghiệm.

## 7. Sắp xếp

`arrange_windows_cascade` (`:978`) validate size, quét mới, restore mỗi HWND và đặt `x=30*i`, `y=30*i`, `width=w`, `height=h`, với `i` bắt đầu 0; chờ 0,05 giây từng HWND. Không wrap khi vượt màn hình và không cộng gốc monitor.

`arrange_windows_rows` (`:996`) lấy `cols=max(1,int(cols_var))`; nếu không phải số thì fallback `max(1,ceil(sqrt(n)))`. `rows=ceil(n/cols)`. Đặt `x=(i%cols)*w`, `y=(i//cols)*h`. Không tự co size, chừa taskbar, tính caption hay kiểm tra overflow ra ngoài màn hình. Trạng thái `Grid C×R: N cửa sổ`. Nếu không có Roblox, hai action dùng `Thông báo` / `Không tìm thấy cửa sổ Roblox!`.

## 8. Code tồn tại nhưng chưa được nối vào luồng ứng dụng

Đây là phân biệt giữa **khả năng đọc được từ helper** và **tính năng mà UI thực sự gọi**:

- `build_custom_titlebar` (`:129`) tạo Toplevel overrideredirect cao 28 px tại tọa độ rect hiện tại của Roblox, nền `#1a1f35`, nhãn, nút `✕`, `□`, `−`, kéo/thả và double click maximize. Hàm đóng dùng `psutil.Process(pid).terminate()`; minimize dùng SW_MINIMIZE. Maximize dùng màn hình chính và fallback restore 800×600, không lưu rect restore đầy đủ.
- `update_titlebar_pos` (`:220`), `remove_titlebar` (`:236`), `start_monitoring` (`:244`) và `_monitor_loop` (`:249`) quản lý thanh này. Monitor loop 100 ms gửi cập nhật về Tk bằng `root.after(0,...)`.
- `get_monitor_info` (`:261`) định nghĩa enum monitor và fallback màn hình chính, lấy vùng `Monitor` toàn màn hình; **không có monitor picker trong các card**.
- Trong code object App và luồng `__main__` không thấy lời gọi `build_custom_titlebar`, `start_monitoring`, `get_monitor_info`. Module chỉ tạo/bind chúng; các tham chiếu update/remove còn lại nằm trong nhóm helper hoặc cleanup. `active_titlebars` bắt đầu rỗng. Vì vậy không báo “bản gốc có custom titlebar đang hoạt động” hay “có chọn màn hình” như hành vi đã xác minh.
- `stop_detection` được khởi tạo nhưng không thấy sử dụng trong vòng auto thực tế.

`cleanup` (`:1026`) đặt `self.auto_enabled=False`, set `stop_monitoring`, hủy titlebar trong mapping và `root.destroy()`. Không thấy lưu cấu hình, log file, khôi phục snapshot vị trí/style từng HWND hay chờ worker kết thúc.

## 9. Phạm vi tác động và giới hạn kết luận

Code nghiệp vụ nhìn thấy thao tác process/window qua API Win32 và psutil; không có bằng chứng trong MizuAuto về đọc cookie/tài khoản Roblox, injection bộ nhớ, điều khiển gameplay, đăng nhập, cơ chế update hoặc HTTP gửi dữ liệu. `requests` được kiểm tra dependency không tự chứng minh có truyền mạng. Tên và nội dung thư viện bundle không đủ để khẳng định toàn bộ EXE an toàn hay độc hại; báo cáo không phải kiểm toán tất cả 977 entry hoặc thử động.

Những điểm cần kiểm tra trên Windows thật: quyền truy cập process, chính sách foreground của Windows, Roblox có tự khôi phục kích thước không, client-vs-outer size, DPI khác nhau giữa màn hình, taskbar, cửa sổ minimize/close trong lúc quét, các thao tác bị denied. Không có ảnh chụp chạy thật để chứng minh bố cục pixel chính xác. Việc port không xác định giấy phép hay quyền phân phối logo/EXE gốc.

## 10. Hướng chuyển sang Rust

Đặc tả chi tiết nằm ở [FEATURES.md](FEATURES.md). Các chức năng cần giữ là phát hiện đúng process, danh sách/selection, size/preset, Apply/Apply All, Auto, Cascade/Grid và ALWAYS TOP cho app. Các khác biệt có chủ ý phải được ghi nhận:

- Core Rust độc lập nền tảng, định dạng cấu hình, log và CLI kiểm tra/demo là khả năng bổ sung, chưa thấy ở bản gốc.
- Work area, monitor selection, validation giới hạn tối đa, grid từ chối overflow và cascade wrap là nâng cấp thiết kế. Giữ bước cascade 30 px và kích thước khung ngoài; layout không cộng thanh tiêu đề bổ sung.
- Backend Rust giữ native frame, dùng thao tác strip/resize/restore style tương tự gốc; không kích hoạt nhóm helper custom titlebar còn rời. Lưu và restore snapshot style/rect khi kết thúc là bổ sung Rust. Width/height được xác định là kích thước khung ngoài, không cam kết kích thước client/render.
- Dùng event loop/timer thay cho worker đọc Tk, nhận diện bằng HWND+PID và kiểm tra lại trước khi tác động giúp xử lý cửa sổ đóng/tái sử dụng handle.
- Không bổ sung nút terminate process hay overlay; các chức năng minimize/maximize/close mặc định do native frame của Roblox đảm nhiệm.

Build Linux chỉ xác minh core và nhánh không phải Windows. Cần compile target Windows riêng và thử thủ công GUI/backend trên Windows để kết luận về bản thực thi Windows. Báo cáo này không tự gán trạng thái PASS cho những kiểm tra chưa chạy.
