<h1 align="center">
  <img src="assets/nyxos.png" alt="" width="64" height="64" valign="middle">
  NyxOS Rust
</h1>

<p align="center">
  Theo dõi các agent trong văn phòng 3D, trò chuyện và duyệt thay đổi trong cùng một ứng dụng desktop.
</p>

<p align="center">
  <a href="SETUP.md"><strong>Cài đặt và chọn model</strong></a> ·
  <a href="docs/USAGE.md">Hướng dẫn sử dụng</a> ·
  <a href="docs/README.en.md">English quick start</a> ·
  <a href="LICENSE">MIT</a>
</p>

![Văn phòng NyxOS với một agent backend đang chạy kiểm thử và danh sách phiên mẫu](docs/images/office.png)

## Cài bản desktop

| Nền tảng | Gói thử nghiệm | Tệp mở |
| --- | --- | --- |
| Windows x64 | `NyxOS-windows-x64.zip` | `nyxos-rust.exe` |
| macOS Intel và Apple Silicon | `NyxOS-macos-universal.zip` | `NyxOS.app` |
| Linux x64 | `NyxOS-linux-x64.tar.gz` | `./nyxos-rust` |

Có thể tạo gói trên từng hệ điều hành hoặc chạy workflow **Desktop packages** trong GitHub Actions. Mỗi gói kèm hướng dẫn, adapter mẫu và giấy phép. Bản macOS dùng chữ ký ad-hoc để thử nghiệm. [Mở ứng dụng và kết nối AI](docs/START.md) · [Tạo gói](.github/CONTRIBUTING.md#đóng-gói-desktop)

## Chạy từ mã nguồn

Cần OpenGL 3.3, Git, trình liên kết C và Rust stable hỗ trợ edition 2024. Chuẩn bị `curl` cho kết nối API hoặc đăng nhập CLI bạn chọn. Sau khi tải và giải nén mã nguồn, mở terminal trong thư mục chứa `Cargo.toml` và chạy

```bash
cargo run --release --locked --bin nyxos-rust
```

Lần đầu, bấm **Dùng đội mặc định** nếu đã có Codex CLI hoặc Claude Code. Chọn **Dùng model khác** để kết nối API, **Quét và xem gợi ý** hoặc **Tự thiết lập** để chỉnh từng vai trò. Bấm **Ctrl+Shift+O** để mở phiên, chọn thư mục dự án và agent. Chọn **Trực tiếp** để chat với model đã chọn. Với Codex hoặc Claude Code, dùng **lead** để điều phối nhiều agent. [Thêm NyxOS vào menu Linux](SETUP.md#thêm-vào-menu-ứng-dụng)

## Chọn công cụ

| Công cụ | Cấu hình |
| --- | --- |
| Codex CLI | Dùng mặc định của CLI, tải danh sách model hoặc nhập ID. |
| Claude Code | Dùng mặc định của CLI hoặc nhập ID model theo tài khoản. |
| Ollama và LM Studio | Bật máy chủ, chọn **Dùng model khác** rồi **Lấy danh sách model**. |
| Gemini, OpenRouter và API tương thích OpenAI | Chọn mẫu hoặc nhập URL gốc, tên biến môi trường chứa khóa và ID model chat. [Hướng dẫn API](SETUP.md#dùng-model-khác) |
| Chương trình AI tùy chỉnh | Thêm adapter qua **Ctrl+J → Kết nối AI**. [Giao thức và ví dụ Rust](docs/USAGE.md#kết-nối-thêm-ai) |

Mỗi vai trò có thể dùng một nhà cung cấp riêng. Model API nhận văn bản và trả lời trong chat. Việc đọc dự án, chạy công cụ và chỉnh tệp cần CLI hoặc adapter có chức năng tương ứng. Bước quét chỉ chạy khi bạn chọn, phân tích mẫu lịch sử trên máy và bỏ qua phiên đã mất thư mục. Bước này dùng 0 token AI. Khi giao việc, nhà cung cấp sử dụng tài khoản và hạn mức của bạn. [Phạm vi đọc dữ liệu](SETUP.md#cách-nyxos-gợi-ý)

## Làm việc cùng agent

| Bạn muốn làm gì? | Thao tác |
| --- | --- |
| Xem agent đang làm gì | Bấm bong bóng trong văn phòng để mở các bước và nhật ký. |
| Theo dõi chat cạnh văn phòng | Bấm **Chia đôi**, kéo đường phân cách, rồi chọn **Đóng chat** khi xong. [Xem ảnh](docs/images/split.png) |
| Đọc và trích mã | Bấm đường dẫn trong chat hoặc **Ctrl+P** để mở tệp, xem diff, chọn dòng rồi thêm vào nháp. [Thao tác với mã](docs/USAGE.md#đọc-mã-cạnh-hội-thoại) |
| Theo dõi sử dụng AI | **Ctrl+J → Hạn mức & chi phí** hiển thị quota, credit, ngân sách và chi phí mỗi lượt đạt theo agent hoặc dự án. [Nguồn số liệu](docs/USAGE.md#hạn-mức-và-chi-phí) |
| Giao việc song song | Mở **Ctrl+J → Quy trình**, đặt quan hệ phụ thuộc và duyệt thay đổi trong Git worktree. [Tạo quy trình](docs/USAGE.md#quy-trình-nhiều-agent) |
| Tiếp tục sau gián đoạn | Mở **Ctrl+J → Khôi phục**, xem lại bản nháp và tệp trước khi gửi. |

## Số đo

So với gọi thẳng cùng CLI, cùng model trên Windows 11, 8 vòng mỗi bài, giá trị là trung vị

| Bài đo | CLI trực tiếp | Qua NyxOS |
| --- | --- | --- |
| Codex · lượt đầu, đọc tệp | 10,7 giây | 10,3 giây |
| Codex · câu nối tiếp | 4,8 giây | 2,9 giây |
| Claude Code · lượt đầu, đọc tệp | 5,3 giây | 5,2 giây |
| Claude Code · câu nối tiếp | 3,7 giây | 4,0 giây |

Phần xử lý riêng của NyxOS thêm khoảng 51 ms mỗi lượt. Khi để yên, ứng dụng dùng 64–83 MiB RAM và CPU dưới mức đo được. Câu nối tiếp trên Codex nhanh hơn nhưng dùng nhiều token ngoài cache hơn. [Phương pháp, giới hạn và dữ liệu thô](docs/BENCHMARKS.md)

## Trạng thái

Phiên bản 0.1.0 đang thử nghiệm, phát triển chính trên Linux. Trên Windows, terminal trong ứng dụng chưa dùng được. [Mức hỗ trợ và lỗi đã biết](docs/START.md#mức-hỗ-trợ-và-lỗi-đã-biết) · [Nhật ký thay đổi](CHANGELOG.md)

## Đóng góp

Gửi lỗi hoặc ý tưởng trong tab **Issues**. Với vấn đề bảo mật, hãy dùng kênh báo cáo riêng. [Hướng dẫn đóng góp và kiểm thử](.github/CONTRIBUTING.md) · [Báo cáo bảo mật](.github/SECURITY.md)

## Giấy phép

NyxOS Rust được phát hành theo giấy phép MIT, bao gồm mã nguồn, tài liệu và [logo NyxOS](assets/nyxos.png). [Xem giấy phép MIT](LICENSE)

Phông chữ Geist và DejaVu Sans có điều khoản riêng. [Geist](assets/Geist-OFL.txt) · [DejaVu Sans](assets/DejaVu-LICENSE)
