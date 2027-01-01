# lite-aim v1.0.0

## Bản tùy chỉnh trên PC

Nhấp đúp `Chay-Lite-Aim.cmd` để build và mở bản mới. Lần đầu cần Rust/Cargo, công cụ build Windows và kết nối crates.io. Các lần sau mở trực tiếp `lite-aim-custom.exe`. File `lite-aim.exe` và các liên kết tải v1.0.0 bên dưới vẫn là bản gốc.

- **Tâm Valorant** — Sao chép mã, nhấn `Esc` trong Lite Aim rồi `Ctrl+V`. Xem trước và nhấn `Enter` để áp dụng. Nhấn `Esc` để hủy.
- **True Stretch** — Trong menu `Esc`, bấm `True Stretch 1600x1080` để bật hoặc tắt. Chỉ thay đổi độ phân giải dựng hình của game. Windows vẫn dùng độ phân giải hiện tại.

Xem [hướng dẫn chỉnh tâm](lite-aim/README.md#tùy-chỉnh-tâm-và-true-stretch).

Ứng dụng luyện aim 3D siêu nhẹ bằng Rust cho Windows, tối ưu cho máy cấu hình yếu (iGPU), sử dụng **Sensitivity & FOV chuẩn Valorant**, **Win32 Raw Input (`WM_INPUT`) kiểu Aimlabs**, và chế độ ngủ đông **Eco Sleep** tiết kiệm RAM/CPU.

## Tải về dùng ngay (Windows x64)

- **Chạy trực tiếp (không cần giải nén):** [lite-aim.exe](https://github.com/bamboo294/lite-aim/releases/latest/download/lite-aim.exe) *(cũng có sẵn ngay ở thư mục gốc repo này)*
- **Gói portable (.zip kèm README & SHA-256):** [lite-aim-v1.0.0-win64.zip](https://github.com/bamboo294/lite-aim/releases/latest/download/lite-aim-v1.0.0-win64.zip)

## Điểm nổi bật

- **Win32 Raw Input kiểu Aimlabs (`lite-aim/src/raw_input.rs`):** Luồng message-only (`HWND_MESSAGE`) ưu tiên cao (`THREAD_PRIORITY_HIGHEST`), đọc `WM_INPUT` qua `GetRawInputData` (`RIM_TYPEMOUSE`), cộng dồn `AtomicI64` lock-free, ghim tâm chuột ẩn bằng `SetCursorPos`, bỏ qua hoàn toàn gia tốc chuột Windows & sai số DPI scaling.
- **Scale Sensitivity & FOV chuẩn Valorant:** `0.07` deg/count (`f64`), tối đa 2 chữ số thập phân (`0.01` – `10.00`), tính live `eDPI` & `cm/360`; `103°` H-FOV (`16:9` → `70.53°` V-FOV), `high_dpi: true`.
- **6 chế độ tập luyện (60s/hiệp):**
  1. `Square Micro-flick` (3 mục tiêu `r=0.06` / `~9.2 px` @ 1080p, vùng `0.86 × 0.86 m`)
  2. `Horizontal Headshot Flick` (3 mục tiêu `r=0.06` / `~9.2 px` @ 1080p, cố định `Y=1.7`)
  3. `Gridshot` (lưới `5×4`, 3 mục tiêu vừa `r=0.42`)
  4. `Horizontal Micro-tracking` (1 mục tiêu `r=0.095` / `~14.5 px`, click 1 lần trúng mục tiêu để bắt đầu rồi rê giữ tâm liên tục không cần giữ chuột, tick `100 Hz`)
  5. `Angle Hold - Left Peek` (kê góc địch dạt từ vách trái — viền trái sáng, mục tiêu `r=0.06` / `~9.2 px` @ 1080p lộ dần từ sau vách che thật với Z-buffer & occlusion tia đạn, vận tốc góc chuẩn tầm xa Valorant tối đa `~11°–13.5°/s`; 7 kiểu dạt: jiggle lấy info, nhử jiggle rồi swing, dạt dừng bắn rồi biến mất nếu phản ứng chậm, bước nhấp slice-the-pie, đi bộ shift chậm `4.8°–6.7°/s`, Ferrari wide swing + micro-strafe, A-D counter-strafe duel)
  6. `Angle Hold - Right Peek` (kê góc địch dạt từ vách phải — viền phải sáng, đối xứng với bài 5)
- **HUD siêu gọn & mặc định Fullscreen:** Khi đang tập chỉ hiển thị **Thời gian | Điểm | Độ chính xác**. Toàn bộ thông số (Sensitivity, DPI, `eDPI`, `cm/360`, FOV, FPS, Raw Input, màu mục tiêu, hướng dẫn phím tắt) nằm gọn trong Menu (`ESC`).
- **Start-on-First-Hit:** Mọi bài tập chỉ bắt đầu tính thời gian và điểm sau khi bắn trúng mục tiêu phát đầu tiên; bắn hụt trước khi bắt đầu không bị tính.
- **Tùy chỉnh màu mục tiêu:** Chọn nhanh **`Default` (Cyan) / `Yellow` / `Red` / `Purple`** trong Menu (`ESC`) hoặc phím `T`.
- **Eco Sleep & thoát hẳn:** Tự ngủ đông khi `Alt+Tab`/thu nhỏ cửa sổ (hoặc bấm nút **`Eco Sleep (H)`**), giảm RAM vật lý (`WorkingSet`) từ `~217 MB` xuống `~12 MB` và CPU gần `0%`; quay lại cửa sổ tỉnh dậy tức thì. Nút **`Quit App (Q)`** / **`Ctrl+Q`** dừng toàn bộ tiến trình.
- **Không cần asset ngoài:** Toàn bộ lưới 3D, icon, và âm thanh PCM WAV đều sinh trực tiếp trong code. Tự lưu `config.json` & `scores.json` cạnh `lite-aim.exe`.

## Cấu trúc thư mục

- `lite-aim/` — Mã nguồn Rust, `build.rs` (icon + `VERSIONINFO`), `package.ps1`, và [lite-aim/README.md](lite-aim/README.md) chi tiết.
- `lite-aim.exe` (tạo local / bản Release) — Chạy trực tiếp, không cần cài đặt.
- `dist/` (tạo local khi chạy `package.ps1`) — Gói portable `.zip` + `SHA256SUMS.txt`.

## Phím tắt nhanh

| Phím | Chức năng |
|---|---|
| `1` – `6` | Chuyển nhanh 6 mode |
| `Up` / `Down` | Tăng / giảm Sensitivity (`±0.01`, `Shift` = `±0.05`) |
| `Left` / `Right` | Giảm / tăng Mouse DPI (`±100`) |
| `C` / `Shift+C` | Bật/tắt / đổi kiểu crosshair (`Dot` / `Cross` / `Dot+Cross`) |
| `T` | Đổi màu mục tiêu (`Default` / `Yellow` / `Red` / `Purple`) |
| `R` | Reset hiệp `60.0s` |
| `F` | Chuyển giới hạn FPS (`Uncapped` / `100` / `240`) |
| `F11` | Bật / tắt Borderless Fullscreen |
| `M` | Tắt / mở âm thanh |
| `ESC` | Tạm dừng / mở menu (**Resume**, **Eco Sleep**, **Quit App**) |
| `H` (khi pause) | Thu nhỏ & vào **Eco Sleep** |
| `Q` (khi pause) / `Ctrl+Q` | Thoát hẳn tiến trình |

## Build & Đóng gói từ mã nguồn

```powershell
cd lite-aim
cargo test
.\package.ps1
```

Script `package.ps1` sẽ tự kiểm thử, build bản release, cập nhật `lite-aim.exe` ở thư mục gốc và tạo gói `dist\lite-aim-v1.0.0-win64.zip`.
