# Bắt đầu với NyxOS Rust

Mỗi agent có thể dùng model riêng qua API, Codex CLI, Claude Code hoặc adapter. Để bắt đầu chỉ với một máy chủ chat, chọn [Dùng model khác](#dùng-model-khác).

## 1. Chuẩn bị và chạy

Nếu đã có gói desktop, giải nén và mở tệp chạy theo hệ điều hành. [Hướng dẫn cho Windows, macOS và Linux](docs/START.md)

Để chạy từ mã nguồn, cài Rust stable hỗ trợ edition 2024, Cargo và Git. Ứng dụng dùng OpenGL 3.3. Windows dùng Rust MSVC và Visual Studio Build Tools với Desktop development with C++. macOS cần Xcode Command Line Tools. Linux cần trình liên kết C và môi trường X11 hoặc Wayland. Từ thư mục chứa `Cargo.toml`, chạy

```bash
cargo run --locked --release --bin nyxos-rust
```

Nếu dùng CLI, cài và đăng nhập công cụ bạn chọn trong terminal của cùng tài khoản hệ điều hành. Kiểm tra bằng `codex --version` hoặc `claude --version`. Bạn có thể cấu hình đội trước khi đăng nhập. Dòng **Đã tìm thấy CLI** chỉ xác nhận tìm được tệp thực thi. Mỗi dịch vụ xác định model, mức suy luận và hạn mức khả dụng khi bạn gửi lệnh.

Trên Windows, dùng CLI cài trên Windows. Nếu bản npm chỉ hiện lệnh `.cmd`, NyxOS tìm thêm tệp `.exe` gốc của Codex và Claude Code trong thư mục npm. Có thể đặt đường dẫn đến tệp `.exe` trong PowerShell rồi mở ứng dụng từ cùng cửa sổ

```powershell
$env:NYX_CODEX_BIN = 'C:\Tools\codex.exe'
.\nyxos-rust.exe
```

Trên macOS, NyxOS tìm thêm trong `~/.local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin` và `/usr/local/bin`. Nếu cần chỉ rõ tệp chạy trên Linux hoặc macOS, đặt biến tương ứng trước khi mở ứng dụng, ví dụ

```bash
NYX_CODEX_BIN="/đường/dẫn/codex" NYX_CLAUDE_BIN="/đường/dẫn/claude" ./target/release/nyxos-rust
```

### Thêm vào menu ứng dụng

Trên Linux có thể chạy trực tiếp từ thư mục build. Để cài cho tài khoản hiện tại, bảo đảm phiên desktop có `~/.local/bin` trong `PATH`, rồi chạy từ thư mục mã nguồn

```bash
install -Dm755 target/release/nyxos-rust "$HOME/.local/bin/nyxos-rust"
install -Dm644 assets/nyxos.png "$HOME/.local/share/icons/hicolor/192x192/apps/io.nyxos.rust.png"
install -Dm644 io.nyxos.rust.desktop "$HOME/.local/share/applications/io.nyxos.rust.desktop"
```

Các lệnh này thay thế bản cài cùng tên. Mở **NyxOS Rust** từ menu. Nếu terminal nhận CLI còn menu báo thiếu, kiểm tra `PATH` của phiên desktop hoặc mở bằng lệnh có biến môi trường ở trên.

## 2. Chọn cách thiết lập

![Màn hình thiết lập đội với trạng thái CLI và bốn cách bắt đầu](docs/images/start.png)

| Nút | Khi nào dùng | Điều xảy ra |
| --- | --- | --- |
| **Dùng model khác** | Đã có máy chủ cục bộ hoặc tài khoản API | Chọn model chat, xem lại và phân công theo vai trò. |
| **Quét và xem gợi ý** | Đã có phiên Codex hoặc Claude trên máy | Chọn nguồn, xem đề xuất theo chuyên môn và điều chỉnh trước khi lưu. |
| **Tự thiết lập** | Muốn tự chọn hoặc chưa có lịch sử | Mở bảng đầy đủ để chọn agent, nhà cung cấp và model. |
| **Dùng đội mặc định** | Muốn vào làm ngay. Đây là nút chính khi NyxOS tìm thấy CLI. | Lưu toàn bộ vai trò với model và Effort theo CLI. Nếu chỉ tìm thấy Claude, ứng dụng ưu tiên Claude. Các trường hợp còn lại mặc định là Codex. |

Chỉ **Quét và xem gợi ý** đọc lịch sử. Để xem lại, mở **Đội ngũ AI → Thiết lập đội**. Trên hồ sơ đã có, tích từng dòng cần cập nhật. **Hủy** bỏ bản nháp. Các phiên đã tạo sử dụng cấu hình riêng của phiên.

### Dùng model khác

Cần `curl` trong `PATH` và một máy chủ hỗ trợ OpenAI Chat Completions. Bạn có thể hoàn tất thiết lập chỉ với kết nối này.

1. Chọn **Dùng model khác** ở lần mở đầu hoặc **Ctrl+J → Kết nối AI** nếu đã có hồ sơ.
2. Chọn một mẫu trong bảng hoặc **Tùy chỉnh**. Dùng ID kết nối riêng, ví dụ `my-ai`. Dán URL gốc đã có phần phiên bản, chẳng hạn `https://example.org/v1`. Máy chủ từ xa cần HTTPS. HTTP được hỗ trợ trên địa chỉ loopback.
3. Với máy chủ có xác thực, đặt khóa vào biến môi trường trước khi mở NyxOS. Trong ứng dụng chỉ điền tên biến gồm chữ in hoa, chữ số, dấu gạch dưới và kết thúc bằng `_API_KEY`. Để trống ô này với máy chủ cho phép truy cập ẩn danh.
4. Bấm **Lấy danh sách model** và chọn một model chat. Nếu máy chủ thiếu `GET /models` hoặc danh sách có cả model khác, nhập trực tiếp ID chat do nhà cung cấp cấp. Ví dụ về định dạng là `org/model` hoặc `model:7b`.
5. Bấm **Dùng model này**, kiểm tra từng dòng, rồi chọn **Áp dụng cho phiên mới**. Với hồ sơ đã có, bấm **Thêm kết nối API** rồi chọn AI ở **Phiên mới** hoặc **Đội ngũ AI → Sửa**. Dùng **Tải lại model** khi máy chủ bổ sung model.

| Mẫu | URL gốc | Biến môi trường gợi ý |
| --- | --- | --- |
| [Ollama](https://docs.ollama.com/api/openai-compatibility) | `http://127.0.0.1:11434/v1` | Để trống với máy chủ cục bộ mặc định |
| [LM Studio](https://lmstudio.ai/docs/developer/openai-compat) | `http://127.0.0.1:1234/v1` | Theo thiết lập máy chủ |
| [Gemini](https://ai.google.dev/gemini-api/docs/openai) | `https://generativelanguage.googleapis.com/v1beta/openai` | `GEMINI_API_KEY` |
| [OpenRouter](https://openrouter.ai/docs/quickstart) | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` |

Ví dụ dùng Bash trên Linux hoặc macOS, nhập khóa khi được hỏi rồi mở ứng dụng từ cùng terminal.

```bash
read -rs -p "API key " NYX_API_KEY
export NYX_API_KEY
./nyxos-rust
```

Trên macOS, thay dòng cuối bằng `/Applications/NyxOS.app/Contents/MacOS/NyxOS` nếu dùng gói desktop. Trên Windows, mở PowerShell trong thư mục đã giải nén.

```powershell
$env:NYX_API_KEY = (Get-Credential -UserName nyx -Message "API key").GetNetworkCredential().Password
.\nyxos-rust.exe
```

Trong hai ví dụ trên, điền `NYX_API_KEY` vào ô tên biến. NyxOS lưu tên biến, URL và danh sách model trong hồ sơ. Khi lấy danh sách hoặc nhắn tin, khóa được gửi dưới dạng Bearer tới máy chủ đã chọn. [Dữ liệu gửi kèm mỗi lượt](docs/USAGE.md#kết-nối-thêm-ai)

### Cách NyxOS gợi ý

Mở **Quét và xem gợi ý**, chọn nguồn rồi bấm **Bắt đầu quét**. Một tác vụ nền đọc các tệp JSONL trong nguồn đã chọn trên máy.

| Nguồn | Thư mục mặc định | Nếu đã đặt biến môi trường |
| --- | --- | --- |
| Codex CLI | `~/.codex/sessions/` | `$CODEX_HOME/sessions/` |
| Claude Code | `~/.claude/projects/` | `$CLAUDE_CONFIG_DIR/projects/` |

- Ứng dụng xét tối đa 4.096 mục mỗi nguồn, chọn tối đa 48 tệp theo thời gian sửa gần nhất, đọc tối đa 1 MiB đầu tệp và 16 MiB mỗi nguồn. Các yêu cầu ở cuối phiên dài có thể nằm ngoài mẫu.
- NyxOS đối chiếu từ khóa tiếng Việt và tiếng Anh trong tin người dùng với vai trò có sẵn. Ví dụ, “sửa API” gợi ý `backend-dev`, “thiết kế giao diện” gợi ý `ui-designer`. Một phiên có thể gợi ý nhiều chuyên môn, mỗi chuyên môn được tính một lần trong phiên đó. Mỗi vai trò ưu tiên CLI đã cài, sau đó tới số phiên liên quan và tổng số phiên.
- Tệp thiếu thư mục làm việc hợp lệ, phiên con nhận diện được, liên kết tượng trưng và dòng lỗi định dạng được bỏ qua. Kết quả công cụ và câu trả lời của AI được loại khỏi việc phân loại. Nếu mẫu thiếu tín hiệu, bạn có thể tự chọn từ danh sách đầy đủ.
- Bước quét chạy cục bộ, dùng **0 token AI**. Kết quả tạm gồm số đếm và ID model nhận diện được. NyxOS chỉ lưu cấu hình bạn chấp nhận. Các phiên nguồn ở nguyên vị trí, tách biệt với danh sách chat NyxOS. Dùng **Dừng quét** khi đang đọc hoặc **Quay lại** để bỏ bản đề xuất.

## 3. Cấu hình model

![Bảng chọn AI, model và Effort cho từng agent](docs/images/setup.png)

*Để trống ID model để dùng mặc định của CLI.*

1. **Agent** — Tích các vai trò cần dùng. Ở lần đầu, NyxOS giữ Trực tiếp, `lead`, `deputy-lead`, `cross-reviewer` và `playtest-qa` để hỗ trợ điều phối và quy trình duyệt mã. Có thể bật lại vai trò khác ở **Ctrl+J → Kho agent → Bật lại**.
2. **AI** — Chọn CLI, API hoặc adapter đã bật cho từng dòng. Với API, chọn ID model chat. Effort do máy chủ quyết định.
3. **ID model** — Để trống để dùng cấu hình mặc định của CLI. Để cố định một model, nhập ID tài khoản hỗ trợ hoặc bấm tên ở cột **Từng dùng**. Cột này gợi ý model thường gặp trong mẫu phù hợp, dựa trên ID dạng `gpt-…` hoặc `claude-…`. Quyền truy cập có thể đã đổi.
4. **Effort** — Bắt đầu với **Mặc định**. Chọn mức cụ thể khi CLI và model hỗ trợ. Nếu CLI báo sai model hoặc mức suy luận, xóa ID, đặt lại **Mặc định** và thử bằng phiên mới.
5. Muốn dùng cùng cấu hình cho nhiều agent, sửa **Trực tiếp**, tích các dòng đích rồi bấm **Dùng cấu hình Trực tiếp cho các dòng đã chọn**. Kiểm tra các dòng và chọn **Áp dụng cho phiên mới**.

Ví dụ, khi chỉ có Claude Code, giữ CLI Claude cho mọi dòng và để mặc định ID cùng Effort. Khi dùng cả hai, bạn có thể để Trực tiếp và `backend-dev` chạy Codex, chọn Claude cho `cross-reviewer`, rồi đặt riêng model cho từng dòng nếu cần.

## 4. Kiểm tra và điều chỉnh

Nhấn **Ctrl+Shift+O**, chọn agent và thư mục thử, kiểm tra nhà cung cấp cùng model rồi gửi một yêu cầu ngắn. Bước gửi sử dụng tài khoản và hạn mức thật. Xem nhật ký trong **Hoạt động**.

- **Đội ngũ AI → Sửa** điều chỉnh model, mức suy luận và quyền của một vai trò cho phiên mới. Nút **Làm mới model** lấy danh sách từ Codex. Với Claude, có thể nhập ID hoặc dùng mặc định CLI.
- **Ctrl+J → Kết nối AI** thêm nhà cung cấp qua API hoặc adapter. Chọn kết nối trong **Phiên mới** hoặc khi sửa vai trò chuyên môn. Phần quét tự động hiện hỗ trợ hai định dạng lịch sử ở bảng trên. [Hướng dẫn adapter](docs/USAGE.md#kết-nối-thêm-ai)
- Windows lưu hồ sơ tại `%LOCALAPPDATA%\NyxOS`, macOS tại `~/Library/Application Support/NyxOS`. Linux lưu tại `$XDG_DATA_HOME/nyxos-rust`, mặc định là `~/.local/share/nyxos-rust`. Bản build trực tiếp từ cây mã cũ có hồ sơ `data/` tiếp tục dùng hồ sơ đó. Đặt `NYX_DATA_DIR` thành đường dẫn tuyệt đối tới thư mục trống để thử từ đầu. Biến này chỉ đổi kho dữ liệu NyxOS. Các nguồn quét do `CODEX_HOME` và `CLAUDE_CONFIG_DIR` quyết định.
