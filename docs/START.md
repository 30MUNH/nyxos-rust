# NyxOS Rust

## Mở ứng dụng

Giải nén toàn bộ gói vào một thư mục riêng. Bản desktop cần OpenGL 3.3. Cài Git để dùng diff và worktree.

| Hệ điều hành | Cách mở | Thư mục dữ liệu mặc định |
| --- | --- | --- |
| Windows 10 x64 từ 1809 hoặc Windows 11 x64 | Mở `nyxos-rust.exe`. Giữ thư mục `examples` bên cạnh tệp chạy. | `%LOCALAPPDATA%\NyxOS` |
| macOS 12 trở lên, Intel hoặc Apple Silicon | Kéo `NyxOS.app` vào Applications. Bản thử có chữ ký ad-hoc. Gatekeeper có thể chặn bản tải về. | `~/Library/Application Support/NyxOS` |
| Linux x86-64, X11 hoặc Wayland | Chạy `./nyxos-rust` trong thư mục đã giải nén. | `$XDG_DATA_HOME/nyxos-rust` hoặc `~/.local/share/nyxos-rust` |

## Kết nối AI

### Chat qua API

1. Chuẩn bị `curl` và máy chủ tương thích OpenAI Chat Completions. Chọn **Dùng model khác** ngay lần đầu. Có thể bắt đầu chỉ với API.
2. Bật máy chủ Ollama hoặc LM Studio và chọn mẫu tương ứng. Với Gemini, OpenRouter hoặc **Tùy chỉnh**, kiểm tra URL gốc, chẳng hạn `https://example.org/v1`. Dùng HTTPS cho máy chủ từ xa.
3. Nếu cần khóa, đặt biến môi trường như `NYX_API_KEY` trước khi mở ứng dụng, rồi nhập **tên biến** vào NyxOS. Để trống nếu máy chủ cho phép. Nếu mở từ terminal, chạy ứng dụng từ cùng terminal đã đặt biến.
4. Bấm **Lấy danh sách model** hoặc nhập trực tiếp ID model chat, chọn **Dùng model này → Áp dụng cho phiên mới**. Bấm **Ctrl+Shift+O** và chọn **Trực tiếp** để bắt đầu.
5. Để thêm hoặc tải lại model sau này, vào **Ctrl+J → Kết nối AI**. Chọn API theo phiên hoặc theo agent trong **Đội ngũ AI**.

Danh sách model và tin nhắn đi đến máy chủ đã chọn, kèm khóa nếu đã đặt. Chat API gửi chỉ dẫn agent, tin nhắn và tối đa bốn lượt gần nhất của phiên. Với tác vụ cần đọc dự án, sửa tệp hoặc chạy lệnh, chọn CLI hoặc adapter có quyền phù hợp.

### Dùng CLI hoặc adapter

1. Cài và đăng nhập Codex CLI hoặc Claude Code trên cùng hệ điều hành với NyxOS. Kiểm tra bằng `codex --version` hoặc `claude --version`. Trên Windows, dùng CLI Windows gốc. CLI cài riêng trong WSL có môi trường và lịch sử riêng.
2. Mở NyxOS và chọn **Dùng đội mặc định** để bắt đầu, **Tự thiết lập** để chọn model cho từng agent hoặc **Quét và xem gợi ý** để phân tích lịch sử cục bộ. Bạn có thể xem lại danh sách trước khi lưu.
3. Bấm **Ctrl+Shift+O** (phím Control trên Mac). Chọn thư mục dự án và agent **Trực tiếp**, sau đó gửi lệnh. Mỗi lần gửi dùng tài khoản của CLI đã chọn.
4. Mở **Ctrl+J → Kết nối AI** để thêm adapter tin cậy. Mẫu `nyx_local` đi kèm cần `curl` và máy chủ tương thích tại `127.0.0.1:11434`.

Nếu thiếu CLI, đặt `NYX_CODEX_BIN` hoặc `NYX_CLAUDE_BIN` thành đường dẫn tuyệt đối đến tệp chạy rồi mở lại NyxOS. Trên Windows, trỏ tới tệp `.exe`. Trên Mac, có thể chạy trực tiếp `/Applications/NyxOS.app/Contents/MacOS/NyxOS` từ terminal có các biến này.

## Khi phiên yêu cầu xác thực

Mở chat hoặc **Ctrl+J → Cần xử lý** để xem tên dịch vụ và nguyên nhân. Hàng chờ của phiên bị lỗi sẽ tạm dừng, kể cả sau khi mở lại ứng dụng.

- Nếu CLI yêu cầu đăng nhập lại, chạy `codex login` hoặc `claude auth login` trong terminal của tài khoản đang dùng NyxOS.
- Với HTTP 401 hoặc khóa hết hạn, kiểm tra biến môi trường được nêu trong chat. Sau khi thay khóa, mở lại NyxOS từ môi trường đã cập nhật. Nếu sai tên biến, chọn **Kết nối AI → Sửa biến khóa** và nhập tên như `NYX_API_KEY`. Giá trị khóa nằm ngoài ứng dụng.
- Với HTTP 403, kiểm tra quyền truy cập model, dự án hoặc tổ chức.

Chọn **Thử lại** để gửi lại lệnh trước các tin đang chờ. **Bỏ lượt** giữ các tin sau ở trạng thái tạm dừng đến khi bạn chọn **Tiếp tục hàng chờ**.

## Đọc mã và xem chi phí

- Nhấp đường dẫn như `src/main.rs:10` hoặc bấm **Ctrl+P** để mở tệp cạnh chat. Nhấp phải để mở trong IDE. Mở từng dòng **Read**, **Edit**, **Run**, **Search** để xem đầu ra.
- **Ctrl+F** tìm trong mã, **Ctrl+G** đến dòng. Bấm số dòng rồi giữ **Shift** và bấm dòng cuối. **Thêm … vào chat** chèn đoạn chọn vào nháp. **Diff** mở thay đổi Git. **Đóng bảng** thu khung bên.
- **Ctrl+J → Hạn mức & chi phí** hiển thị dữ liệu CLI và API cung cấp. Nhấn **Làm mới** để truy vấn Codex, Claude hoặc key OpenRouter. Tỷ lệ **Ngữ cảnh** dưới tin nhắn thuộc về phiên.
- Đặt ngân sách USD theo ngày hoặc tháng, 0 để tắt. Cảnh báo tính cả các lượt có giá ước tính. Nhập đơn giá theo model để quy đổi token khi API thiếu giá. Xem cột **Có giá** trước khi so sánh hiệu quả.

## Tùy chọn theo hệ điều hành

- Terminal dùng PowerShell qua ConPTY trên Windows và Bash trên macOS hoặc Linux. Kết nối từ xa cần OpenSSH.
- Khi tác vụ hoàn tất ở nền, Windows báo qua biểu tượng trên thanh tác vụ, macOS dùng `osascript` và Linux dùng `notify-send`.
- Nếu vừa cài CLI, bấm **Kiểm tra lại** trên màn hình thiết lập đội.
- Hồ sơ agent riêng dùng quyền sở hữu Unix trên Linux và macOS. Trên Windows, dùng các agent thông thường và adapter tại **Kết nối AI**.
- Đặt `NYX_DATA_DIR` tới một thư mục trống có đường dẫn tuyệt đối để dùng hồ sơ NyxOS riêng. Thư mục cài đặt có thể thay thế khi nâng cấp. Hãy thoát ứng dụng và sao lưu thư mục dữ liệu trước khi thay phiên bản.

## Mức hỗ trợ và lỗi đã biết

| Nền tảng | Đã kiểm tra |
| --- | --- |
| Linux x64 | Nền tảng phát triển chính. Workflow CI kiểm tra định dạng, Clippy, toàn bộ bài kiểm thử và WebGL. |
| Windows 11 x64 | Bộ kiểm thử tự động, tạo gói và thao tác trên cửa sổ thật với Codex CLI. |
| macOS | Có quy trình tạo gói. Chưa có kết quả thử trên máy thật được công bố. |

Các lỗi còn lại trên Windows

- **Terminal trong ứng dụng chưa dùng được.** PowerShell mở ra nhưng dừng trước dấu nhắc. Dùng Windows Terminal bên ngoài.
- **Mở IDE** báo thiếu chương trình nếu VS Code chỉ có lệnh `code.cmd`.
- Quy trình có lệnh kiểm thử bắt buộc chưa nhận ra kết quả khi Codex chạy lệnh qua PowerShell.
- Gợi ý tệp ở thư mục ngoài Git có thể liệt kê cả `node_modules` và thư mục ẩn nằm sâu bên trong.
- Khi cửa sổ đang thu nhỏ, lệnh **Đóng** từ thanh tác vụ chưa có tác dụng. Mở lại cửa sổ rồi đóng.
