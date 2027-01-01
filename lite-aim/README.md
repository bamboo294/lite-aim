# lite-aim v1.0.0

## Tùy chỉnh tâm và True Stretch

1. Sao chép mã từ Valorant, ví dụ `0;P;c;5;h;0;0l;4;0o;2;0a;1;0f;0;1b;0`.
2. Trong Lite Aim, nhấn `Esc` rồi `Ctrl+V` hoặc mở **Crosshair** và chọn **Paste code**. Mã sai sẽ báo lỗi và giữ nguyên bản xem trước.
3. Chọn màu hoặc kéo thanh RGB. Chỉnh chấm giữa, viền, nét trong và nét ngoài. Cuộn chuột trên thanh trượt để chỉnh từng đơn vị. Bật **Split H / V** để tách chiều dài nét dọc và ngang. Bấm vùng xem trước để đổi nền.
4. `Ctrl+C` sao chép mã Primary tĩnh. `Enter` lưu và bật tâm, `Esc` hủy chỉnh sửa. Trong game, `Shift+C` chuyển qua các mẫu có sẵn và mẫu Custom đã lưu.

Lite Aim chỉ dùng phần Primary tĩnh. Mã có ADS hoặc Sniper vẫn dán được. Khi xuất mã, các phần đó và hiệu ứng giãn tâm do di chuyển hoặc bắn không được giữ lại.

**True Stretch 1600x1080** mặc định tắt. Bật trong menu `Esc` để dựng cảnh 3D và tâm ở 1600×1080 rồi kéo đầy cửa sổ hoặc màn hình. Trên 1920×1080, hình rộng hơn 20% so với chế độ gốc. Menu và chữ vẫn theo độ phân giải cửa sổ. Tùy chọn này không đổi độ phân giải Windows, độ nhạy chuột hay DPI. Tâm và lựa chọn hiển thị được lưu trong `config.json` cạnh file chạy.

Ứng dụng luyện aim 3D siêu nhẹ viết bằng Rust cho Windows, tối ưu cho máy cấu hình yếu (iGPU), sử dụng **toán học Sensitivity/FOV chuẩn Valorant** và **Win32 Raw Input (`WM_INPUT`) kiểu Aimlabs**.

---

## Tính năng chính

- **Portable 1 file duy nhất:** Không phụ thuộc file `.glb` / `.png` / `.wav` ngoài, không mở cửa sổ console đen ở bản release, có sẵn icon & `VERSIONINFO`.
- **Win32 Raw Input kiểu Aimlabs (`src/raw_input.rs`):**
  - Chạy luồng riêng ưu tiên cao (`THREAD_PRIORITY_HIGHEST`) với cửa sổ message-only (`HWND_MESSAGE`).
  - Đăng ký `RegisterRawInputDevices` (`RIDEV_INPUTSINK`) và đọc trực tiếp `WM_INPUT` qua `GetRawInputData` (`RIM_TYPEMOUSE`).
  - Cộng dồn raw count nguyên `i64` qua biến atomic lock-free (`AtomicI64`), hỗ trợ chuột polling rate `125 Hz – 8000 Hz`.
  - Ghim tâm con trỏ ẩn bằng `SetCursorPos` để không đụng biên cửa sổ, không phát sinh `WM_INPUT` giả, không bị nhảy delta khi `Alt+Tab`.
  - Bỏ qua hoàn toàn gia tốc chuột Windows (*Enhance pointer precision*) và sai số DPI scaling.
- **Scale Sensitivity & FOV chuẩn Valorant (`src/config.rs`, `src/camera.rs`):**
  - `yaw_deg_per_count = 0.07` (tính toán bằng `f64` để tránh trôi số thực).
  - Độ nhạy chỉnh tối đa **2 chữ số thập phân** (`0.01` – `10.00`).
  - Công thức `cm/360`: `(360 × 2.54) / (DPI × sensitivity × 0.07)`.
  - Ví dụ: `800 DPI @ 0.35` = `400 DPI @ 0.70` = `1400 DPI @ 0.20` = **`280 eDPI` / `46.65 cm/360`**.
  - FOV ngang mặc định **`103.0°`**, quy đổi FOV dọc chính xác theo tỷ lệ khung hình thực tế (`16:9` → **`70.53°` V-FOV**).
  - Hỗ trợ `high_dpi: true` để render nét 1:1 trên màn hình Windows scale `125% / 150%`.
- **6 chế độ tập luyện (60 giây/hiệp):**
  1. `Square Micro-flick` (3 mục tiêu **`r=0.06` / `~9.2 px` @ 1080p**, vùng bắn vuông siêu gọn `0.86 × 0.86 m`)
  2. `Horizontal Headshot Flick` (3 mục tiêu **`r=0.06` / `~9.2 px` @ 1080p**, vùng ngang `15.1% W`, cố định `Y=1.7`)
  3. `Gridshot` (lưới `5×4`, 3 mục tiêu vừa `r=0.42`)
  4. `Horizontal Micro-tracking` (1 mục tiêu **`~14.5 px` @ 1080p**, `r=0.095`, vùng ngang `12.7% W`; click 1 lần trúng mục tiêu để bắt đầu rồi chỉ cần giữ tâm trên mục tiêu liên tục, không cần giữ chuột, tick `100 Hz`)
  5. `Angle Hold - Left Peek` (kê góc địch dạt từ vách trái — viền trái sáng, mục tiêu **`r=0.06` / `~9.2 px` @ 1080p** lộ từng phần từ sau vách che, tia đạn bị chắn bởi vách, vận tốc góc chuẩn tầm xa Valorant tối đa `~11°–13.5°/s`; 7 kiểu dạt: jiggle lấy info, nhử jiggle rồi swing, dạt dừng bắn rồi biến mất nếu phản ứng chậm, bước nhấp slice-the-pie, đi bộ shift chậm `4.8°–6.7°/s`, Ferrari wide swing + micro-strafe, A-D counter-strafe duel)
  6. `Angle Hold - Right Peek` (kê góc địch dạt từ vách phải — viền phải sáng, đối xứng với bài 5)
- **HUD tối giản & Fullscreen mặc định:** Khi đang tập chỉ hiển thị **Thời gian | Điểm | Độ chính xác** ở thanh nhỏ giữa trên cùng. Toàn bộ tùy chỉnh, thống kê và phím tắt nằm trong Menu (`ESC`).
- **Start-on-First-Hit:** Mọi chế độ chỉ bắt đầu tính thời gian và điểm sau khi bắn trúng mục tiêu phát đầu tiên (bắn hụt trước khi bắt đầu không tính).
- **Tùy chỉnh màu mục tiêu:** `Default` (Cyan) / `Yellow` / `Red` / `Purple` ngay trong Menu (`ESC`) hoặc phím `T`.
- **Chế độ ngủ đông Eco Sleep (tiết kiệm RAM/CPU):**
  - Tự động kích hoạt khi `Alt+Tab`, bấm sang app khác, hoặc thu nhỏ cửa sổ (cũng có thể bấm nút **`Eco Sleep (H)`** hoặc phím `H` khi đang pause).
  - Ngừng hoàn toàn render 3D & simulation, trả lại timer hệ thống `1 ms`, ngủ `140 ms`/vòng (~0% CPU) và gọi `SetProcessWorkingSetSize` để Windows thu hồi RAM vật lý chưa dùng ngay lập tức; quay lại cửa sổ sẽ tỉnh dậy tức thì.
- **Lưu trữ cục bộ an toàn cạnh `lite-aim.exe`:**
  - `config.json`: tự lưu cấu hình (sens, DPI, crosshair, FPS cap, fullscreen, âm thanh).
  - `scores.json`: lưu lịch sử điểm, tự tính `High Score` & `Average Score` riêng từng mode; sao lưu `.bak` nếu file bị hỏng.
- **Âm thanh tổng hợp (Procedural PCM WAV) & phản hồi trực quan:**
  - `hit`, `miss`, `tick_score`, `round_end` sinh trực tiếp trong RAM.
  - Hitmarker chéo fade `80 ms` khi bắn trúng mục tiêu.

---

## Phím tắt điều khiển

| Phím | Chức năng |
|---|---|
| `1` – `6` | Chuyển nhanh giữa 6 mode luyện tập |
| `Up` / `Down` | Tăng / giảm Sensitivity (`±0.01`, tối đa 2 chữ số thập phân) |
| `Shift` + `Up` / `Down` | Tăng / giảm nhanh Sensitivity (`±0.05`) |
| `Left` / `Right` | Giảm / tăng Mouse DPI (`±100`, để tính đúng `eDPI` & `cm/360`) |
| `C` | Bật / tắt crosshair |
| `Shift` + `C` | Đổi kiểu crosshair (`Dot` → `Cross` → `Dot+Cross`) |
| `T` | Đổi màu mục tiêu (`Default` → `Yellow` → `Red` → `Purple`) |
| `R` | Reset hiệp `60.0s` ngay lập tức |
| `F` | Chuyển giới hạn FPS (`Uncapped` → `100` → `240`) |
| `F11` | Bật / tắt Borderless Fullscreen |
| `M` | Bật / tắt âm thanh |
| `ESC` | Tạm dừng / mở khóa chuột (có nút **Resume**, **Eco Sleep**, **Quit App**) |
| `H` (khi đang pause) | Thu nhỏ cửa sổ & vào **Eco Sleep** (tối ưu RAM/CPU) |
| `Q` (khi đang pause) / `Ctrl+Q` | Thoát hẳn toàn bộ tiến trình (0 MB RAM / 0% CPU) |

---

## Cách cài đặt & sử dụng

1. Giải nén file `lite-aim-v1.0.0-win64.zip`.
2. Chạy `lite-aim.exe` (nếu Windows SmartScreen cảnh báo app chưa ký số, chọn **More info → Run anyway**).
3. Nhấn `Up/Down` (hoặc `Shift+Up/Down`) và `Left/Right` để nhập đúng Sensitivity & DPI Valorant của bạn. Cấu hình tự lưu vào `config.json`.

---

## Build & Đóng gói từ mã nguồn

Yêu cầu: Rust (`rustc` / `cargo`), Windows `x86_64-pc-windows-gnu` (MSYS2 UCRT64) hoặc MSVC.

```powershell
# Kiểm thử + build release
cargo test
cargo build --release

# Đóng gói portable (.exe + README + SHA256SUMS + .zip)
.\package.ps1
```

---

## Ghi chú kỹ thuật

- **`lite-aim` vs `raylib`:** Do máy build không cài `cmake` / `LLVM` (`libclang`), dự án dùng `macroquad 0.4` (thuần Rust, backend OpenGL qua `miniquad`), kết hợp trực tiếp Win32 `WM_INPUT` (`src/raw_input.rs`) để khắc phục hoàn toàn hạn chế raw mouse của `miniquad`.
- **RAM thực tế:** Code của `lite-aim` chỉ cấp phát rất ít bộ nhớ, nhưng trên GPU tích hợp (ví dụ Intel Iris Xe) driver OpenGL ánh xạ bộ nhớ chia sẻ vào tiến trình nên Task Manager có thể hiển thị ~170–220 MB `WorkingSet`.
