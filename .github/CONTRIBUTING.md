# Đóng góp cho NyxOS Rust

Bạn có thể viết bằng tiếng Việt hoặc tiếng Anh. Mở **Issues** để báo lỗi hoặc mô tả nhu cầu. Với lỗi có thể làm lộ dữ liệu hoặc vượt quyền, dùng [kênh bảo mật](SECURITY.md).

## Bắt đầu

Dùng Git, trình liên kết hệ thống và Rust stable có rustfmt cùng Clippy. Bản desktop cần OpenGL 3.3. [Hướng dẫn cài đặt](../SETUP.md) · [English quick start](../docs/README.en.md)

Để thử luồng thiết lập lần đầu, trỏ `NYX_DATA_DIR` tới thư mục trống riêng. Chọn **Tự thiết lập** để thử với dữ liệu mẫu. Dùng tài khoản và thư mục thử khi cần gửi lệnh thật.

| Thành phần | Vị trí |
| --- | --- |
| Giao diện, thiết lập và gợi ý agent | [src/ui](../src/ui) |
| Văn phòng 3D dùng chung trên desktop và WebGL | [src/office](../src/office) |
| Phiên, điều phối, dữ liệu | [engine.rs](../src/engine.rs) · [flows.rs](../src/flows.rs) · [store.rs](../src/store.rs) |
| CLI và adapter | [protocol.rs](../src/protocol.rs) · [SDK](../sdk/adapter.rs) · [ví dụ](../examples/nyx_local.rs) |

## Gửi pull request

1. Tạo nhánh từ `main`, tập trung vào một thay đổi. Liên kết issue nếu có.
2. Mô tả cách tái hiện và hành vi mong muốn. Với giao diện, đính kèm ảnh trước và sau bằng dữ liệu mẫu. Với thay đổi hiệu năng, ghi điều kiện đo cùng kết quả.
3. Chạy các kiểm tra liên quan bên dưới, ghi rõ kết quả và phần còn thiếu. Xem lại diff để loại bỏ lịch sử chat, đường dẫn cá nhân, khóa truy cập và cấu hình nội bộ.

## Build và kiểm thử

Từ thư mục gốc dự án, dùng Rust stable với Cargo, rustfmt và Clippy.

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
rustup target add wasm32-unknown-unknown
cargo check --locked --lib --target wasm32-unknown-unknown
cargo build --locked --release --bin nyxos-rust --example nyx_local
```

Trên Windows, `tests/roadmap.rs` chỉ chạy phần dành cho Unix nên được bỏ qua.

Các bài kiểm thử dùng thư mục tạm, lịch sử mẫu và tiến trình CLI mô phỏng. Thêm `--offline` sau khi Cargo đã lưu đủ các gói phụ thuộc.

Để so với CLI trực tiếp, dùng [scripts/bench.py](../docs/BENCHMARKS.md#tự-đo--reproduce). Để đo nhanh với Codex thật, `./target/release/nyxos-rust --probe` gửi hai yêu cầu và in JSON. Lệnh `--models` lấy danh sách model của Codex.

## Đóng gói desktop

Dùng [scripts/package.py](../scripts/package.py) với Python 3.9 trở lên và môi trường build của hệ điều hành đích. Mã ứng dụng và adapter chạy bằng Rust. Từ thư mục dự án, chọn lệnh phù hợp

| Máy build | Lệnh |
| --- | --- |
| Windows x64, Rust MSVC | `py -3 scripts/package.py` |
| macOS có Xcode Command Line Tools | `rustup target add aarch64-apple-darwin x86_64-apple-darwin` rồi `python3 scripts/package.py` |
| Linux x64 | `python3 scripts/package.py` |

Gói trong `target/dist/` chỉ kèm binary, adapter mẫu, hướng dẫn, giấy phép và tài nguyên cần thiết. Script chạy `--metrics` hai lần trên hồ sơ tạm để kiểm tra tạo mới và mở lại. Trên Mac, script kiểm tra cả hai kiến trúc bằng `lipo` rồi xác minh chữ ký ad-hoc. Bản phân phối công khai cho Mac cần bước ký Developer ID và notarization để Gatekeeper xác thực nhà phát triển. [Tài liệu Apple](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)

Trên GitHub, chọn **Actions → Desktop packages → Run workflow**. Sau khi job tương ứng thành công, tải tệp trong **Artifacts** của lần chạy. Workflow lưu gói thử trong 14 ngày. Khi đẩy tag `v*`, workflow tạo thêm bản phát hành nháp kèm `SHA256SUMS` để kiểm tra trước khi công bố. Mỗi nền tảng có kết quả riêng. [Cấu hình workflow](workflows/desktop.yml)

Trước khi phát hành, thử mở cửa sổ trên máy thật, vào văn phòng 3D, tạo phiên trong đường dẫn có khoảng trắng, thử terminal, gửi lệnh qua CLI đã đăng nhập, dừng lệnh và mở lại phiên.

## WebGL

Để dựng trình xem WebGL, cài target `wasm32-unknown-unknown` và `wasm-bindgen-cli` cùng phiên bản với `wasm-bindgen` trong `Cargo.lock`.

```bash
cargo build --release --locked --lib --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir target/web target/wasm32-unknown-unknown/release/nyxos_rust.wasm
cp office.html target/web/index.html
install -Dm644 assets/nyxos.png target/web/assets/nyxos.png
```
