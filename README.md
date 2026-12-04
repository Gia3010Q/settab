# SetTab Rust

Bản viết lại bằng Rust của **Gia Yêu Em – Roblox Window Manager**, dựa trên phân tích tĩnh `SetTab_0_t0b5.exe`. Không chạy EXE gốc. Xem [ANALYSIS.md](ANALYSIS.md) để biết bằng chứng và [FEATURES.md](FEATURES.md) để biết hành vi, khác biệt và điều kiện nghiệm thu.

Ứng dụng gốc dùng Python 3.14, Tkinter, pywin32, psutil và Pillow, đóng gói bằng PyInstaller; manifest yêu cầu administrator. Bản Rust dùng Win32 native qua `windows-sys`, không cần Python/Tcl/Tk và không tự yêu cầu nâng quyền. Nếu Roblox chạy ở quyền cao hơn, Windows có thể từ chối thao tác; lỗi được báo cho người dùng.

## Chạy và kiểm tra

Cần Rust/Cargo đã cài toolchain. Có thể chuẩn bị và kiểm tra bằng:

```sh
rustup toolchain install stable --profile minimal
rustup default stable
cargo build
cargo test
cargo check
cargo run -- --help
cargo run -- --check-config --config settab.example.conf
cargo run -- --demo --config settab.example.conf
```

Linux chạy core, test và CLI demo/check. Khi chạy không có mode trên Linux, chương trình trả lỗi yêu cầu Windows; stub không thực hiện thao tác cửa sổ.

Trên Windows, `cargo run` mở GUI; `cargo build --release` tạo `target/release/settab.exe`. Bản release dùng Windows subsystem, nên đầu ra CLI cần được thu qua pipe/redirection nếu không thấy console. Lỗi CLI không mở MessageBox; lỗi khởi động GUI có hộp thoại.

Để kiểm tra riêng mã Windows từ Linux, cần cài standard library của target trước:

```sh
rustup target add x86_64-pc-windows-gnu
cargo check --target x86_64-pc-windows-gnu
```

Lệnh check này chỉ type-check, chưa link EXE. Cross-build Windows còn cần linker tương ứng. Linux `cargo check` loại nhánh Windows bằng `cfg`, nên không xác nhận được type hay API Win32.

## Tính năng đã nối trong mã nguồn

- Quét cửa sổ `RobloxPlayerBeta.exe`, danh sách/dropdown, chọn và focus, làm mới định kỳ.
- Nhập kích thước, preset 600×400 / 800×450 / 1280×720 / Fullscreen; Apply và Apply All.
- Start/Stop Auto bằng timer trên GUI thread; quét lại để nhận cửa sổ mở thêm, báo lỗi từng cửa sổ.
- Cascade Stack, Grid Rows, chọn monitor; dùng work area, hỗ trợ tọa độ âm và từ chối grid không vừa.
- ALWAYS TOP cho cửa sổ manager; giao diện tối, nhãn Unicode và cuộn/resize theo DPI.
- Logo gốc, manifest và version info nhúng vào EXE qua `build.rs`.
- Lưu cấu hình; log UTF-8; snapshot để khôi phục vị trí, kích thước, style và placement bằng nút Restore hoặc khi thoát.

Width/height là kích thước **khung ngoài**, gồm native titlebar/frame, không phải kích thước vùng render Roblox. Resize chỉ bỏ frame tạm thời rồi khôi phục; không bật helper custom titlebar còn rời trong mã Python gốc.

Các bổ sung so với bản gốc: kiểm tra HWND cùng PID và tên process trước thao tác, giữ lựa chọn khi refresh, xử lý batch có lỗi, timer thay cho worker đọc widget, cấu hình/log, khôi phục snapshot và bố trí trong work area. Fullscreen dùng work area của monitor được chọn; cascade wrap khi hết chỗ. Đây là những khác biệt có chủ ý, không phải bản sao từng pixel/hành vi.

## Cấu hình và dữ liệu

Xem [settab.example.conf](settab.example.conf). Định dạng UTF-8 `key=value`, nhận BOM/CRLF, dòng trống và comment cả dòng `#`. Khóa thiếu dùng mặc định; khóa lạ, trùng, sai kiểu hoặc ngoài miền trả lỗi. File tối đa 64 KiB. Save validate trước khi ghi, dùng file tạm cùng thư mục rồi thay thế.

Đường dẫn mặc định Windows: `%LOCALAPPDATA%\SetTab\settab.conf`; Linux: `$XDG_CONFIG_HOME/settab/settab.conf` nếu XDG là đường dẫn tuyệt đối, nếu không dùng `$HOME/.config/settab/settab.conf`. Khi không lấy được thư mục tương ứng thì dùng `settab.conf`. Có thể đổi bằng `--config PATH`; file chưa tồn tại dùng mặc định và không tự tạo bởi CLI demo/check.

Log GUI ở `<đường dẫn config>.log`, append mỗi sự kiện một dòng, escape control character. Chưa có rotation. Monitor là index từ 0 trong danh sách hiện tại, có thể thay đổi khi cắm/rút màn hình. Auto luôn tắt khi khởi động.

## Resource Windows (logo, manifest, version)

`build.rs` nhúng `resources/settab.rc` vào EXE khi target là Windows: logo gốc `gia_logo.ico` (icon ID 1, 6 kích thước 16–256 px), manifest (asInvoker, PerMonitorV2, Common Controls v6, UTF-8) và version info (`Gia Yêu Em - Roblox Window Manager (Rust)`, ProductVersion 2.1). Target GNU dùng `windres` (`x86_64-w64-mingw32-windres` hoặc biến `WINDRES`), MSVC dùng `rc.exe` (hoặc `RC`). Thiếu công cụ chỉ cảnh báo và GUI dùng icon hệ thống; đặt `SETTAB_REQUIRE_RESOURCES=1` để bắt buộc. Manifest giữ **asInvoker** theo thiết kế đã nêu ở trên, khác `requireAdministrator` của bản gốc.

Cross-build từ Linux (khi máy có target std Windows):

```sh
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

## Trạng thái xác minh (2026-12-04, rustc/cargo 1.97.0, Linux)

| Kiểm tra | Kết quả |
|---|---|
| `cargo build` | **PASS** |
| `cargo test` | **PASS 30/30** — 11 unit + 5 CLI + 10 core + 4 resource |
| `cargo clippy --all-targets` | **0 warning** |
| CLI `--help`, `--check-config`, `--demo`, chạy GUI trên Linux | Đúng hợp đồng (GUI trên Linux trả lỗi yêu cầu Windows, exit 1) |
| `windres` biên dịch `settab.rc` → COFF `.rsrc` | **PASS** |
| Link resource vào một EXE PE64 mẫu bằng MinGW và đọc lại bằng `pefile` | **PASS**: RT_GROUP_ICON 1 (6 ảnh PNG), RT_MANIFEST 1 (asInvoker + PerMonitorV2), RT_VERSION tiếng Việt đúng |
| `cargo check/build --target x86_64-pc-windows-gnu` trên Linux | Không chạy được ở môi trường đó (không tải được `rust-std` Windows) |
| Chạy EXE dưới Wine | Không chạy được: Wine 9.0 crash khi khởi tạo trong sandbox |

**Windows (GitHub Actions `windows-latest`, rustc 1.100.1 MSVC, 2026-12-04):** `cargo check --all-targets` PASS, `cargo test` PASS 30/30, `cargo build --release` PASS với `rc.exe` của Windows SDK nhúng logo/manifest (`SETTAB_REQUIRE_RESOURCES=1`), thử CLI (`--help`, `--check-config`, `--demo`) PASS. Lần chạy đầu có 11 cảnh báo clippy kiểu dáng trong `src/ui.rs` (cast thừa, quá nhiều tham số); đã sửa và workflow nay chạy clippy với `-D warnings`.

Việc còn cần làm trên máy Windows thật: mở GUI, kiểm tra logo trên titlebar/taskbar, DPI, nhiều màn hình, quyền, foreground policy, cửa sổ đóng giữa thao tác, Auto Start–Stop–Start, Restore/exit với Roblox thật, và so giao diện với EXE gốc. Chưa thể gọi đây là bản phát hành đã kiểm chứng.

## Build EXE tự động bằng GitHub Actions

Workflow [.github/workflows/build-windows.yml](.github/workflows/build-windows.yml) chạy trên `windows-latest`: `cargo check`, `clippy`, `test`, build release có nhúng logo/manifest (bắt buộc qua `SETTAB_REQUIRE_RESOURCES=1`), thử CLI, rồi đính kèm `settab.exe` thành artifact `settab-windows-x64`. Push repo lên GitHub, mở tab **Actions**, chọn lần chạy mới nhất và tải artifact.
