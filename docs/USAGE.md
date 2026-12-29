# Sử dụng NyxOS Rust

[Trang chính](../README.md) · [Cài đặt và chọn model](../SETUP.md) · [Quy trình](#quy-trình-nhiều-agent) · [Adapter](#kết-nối-thêm-ai) · [Phím tắt](#sử-dụng) · [Dữ liệu](#phạm-vi-và-dữ-liệu)

## Điều hành công việc

- **Ctrl+J** mở bảng **Công việc**. Chọn phiên trên thanh đầu để duyệt mã, quản lý ghi chú, tạo nhánh, chạy quy trình, xem hiệu suất, khôi phục lệnh, mở sản phẩm hoặc vào kho agent. **Esc** đóng bảng.
- **Cần xử lý** đưa phiên chờ duyệt, hết hạn mức và thiếu bằng chứng kiểm thử lên trước. Với lỗi 429 hoặc hết chỗ mở phiên, hàng chờ của phiên đó tạm ngưng. Chọn **Thử lại** để gửi lại cả tệp đính kèm, **Bỏ lượt** để bỏ qua lệnh bị chặn hoặc mở phiên cùng nhà cung cấp trong dự án. Khi còn tin sau lượt bị bỏ, chủ động tiếp tục hàng chờ. Thời điểm đặt lại phụ thuộc dữ liệu dịch vụ gửi về.
- **Cần xử lý** hiển thị CPU tích lũy và RSS riêng của NyxOS, cùng số liệu cho từng CLI. Linux cộng cả các tiến trình con còn sống. Trên Windows và macOS, số liệu ứng với tiến trình chính. Nút **Ngủ** đóng kết nối cục bộ nhàn rỗi. Dịch vụ quyết định lúc cấp lại chỗ.
- Mở **Bố cục** trên thanh đầu để đặt chat cạnh nhật ký, diff, tệp hoặc terminal. **Đóng bảng** thu phần cạnh chat. **Ctrl+J → Lưới agent** theo dõi đồng thời 2–4 nhật ký.
- Trong **Chat + Diff**, chọn dòng đầu, giữ **Shift** rồi nhấp dòng cuối. Viết góp ý, bấm **Thêm** cho mỗi đoạn. Dùng **Soạn chung** để đưa vào nháp hoặc **Gửi một lượt** để gửi cả nhóm nhận xét.
- **Ctrl+Shift+F** tìm nội dung hội thoại và hoạt động trên máy. Có thể giới hạn trong cùng dự án. **Ctrl+Shift+M** bật hoặc tắt cửa sổ Mini.
- Khi Codex đang xử lý, **Điều chỉnh ngay** bổ sung chỉ dẫn cho lượt hiện tại. **Enter** đưa tin vào hàng chờ. **Dừng và thay thế** ngắt lượt và gửi yêu cầu mới khi hàng chờ trống.
- Nhấp phải nhân vật trong phòng để giao việc, theo dõi hoặc mở nhật ký. Chọn bong bóng agent để xem các bước đang chạy. Thông báo desktop khi ứng dụng ở nền có thể tắt trong **Cài đặt**.
- **Khôi phục** hiển thị nháp và lệnh bị gián đoạn. Chọn **Chép về nháp** rồi kiểm tra nội dung và các tệp trước khi gửi lại.

## Đăng nhập và khóa API

Khi dịch vụ báo lỗi xác thực, NyxOS hiện tên kết nối, lý do và cách xử lý trong chat, **Cần xử lý** và **Kết nối AI**. Thông báo nền cho biết mã phiên, dịch vụ, loại lỗi và trạng thái hàng chờ. Sau khi khắc phục, chọn **Thử lại** trong phiên. [Cách đăng nhập hoặc thay khóa](START.md#khi-phiên-yêu-cầu-xác-thực)

NyxOS nhận tín hiệu khi gửi lệnh, tải model hoặc làm mới hạn mức theo yêu cầu. Trong lúc chạy, sau 30 giây chưa có cập nhật, chat hiện thời gian chờ. Bạn có thể tiếp tục đợi hoặc bấm **Dừng**. Một số API chỉ trả dữ liệu khi tạo xong câu trả lời.

## Đọc mã cạnh hội thoại

Chọn phiên rồi bấm **Ctrl+P** hoặc **Bố cục → Chat + Tệp**. Nhập một phần đường dẫn và nhấn **Enter** để mở kết quả đầu tiên. **Quét lại** cập nhật danh sách tệp. Cửa sổ hẹp dùng trang **Sản phẩm**. Trên Mac dùng phím Control.

- Trong câu trả lời, rê chuột lên `src/main.rs:42` để xem vài dòng. Nhấp để mở đúng dòng, nhấp phải để chép đường dẫn tương đối, tuyệt đối hoặc mở trong IDE. Liên kết Markdown như `[Xem hàm](src/main.rs#L42)` cũng mở được. Tệp phải nằm trong thư mục làm việc của phiên.
- Trong chat, mở **Read**, **Edit**, **Search** hoặc **Run** để xem đường dẫn, thay đổi hoặc đầu ra. Trạng thái thay đổi ngay trên cùng một hàng. Chi tiết hiện dần khi CLI phát sự kiện, một số công cụ trả kết quả lúc kết thúc. Bấm lại để thu gọn.
- **Code** hiển thị số dòng, tô cú pháp và đánh dấu các dòng mới trong Git. **Diff** so sánh tệp với `HEAD`, gồm cả thay đổi đã stage. **Preview** hiển thị Markdown. Ảnh và PDF mở trong chế độ xem trước. **Tải lại** đọc phiên bản mới nhất trên đĩa.
- **Ctrl+F** tìm văn bản, **Enter** đến kết quả kế, **Shift+Enter** quay lại. **Ctrl+G** rồi nhập số dòng và nhấn **Enter**. Bấm số dòng đầu, giữ **Shift** rồi bấm số dòng cuối. **Thêm … vào chat** chèn đoạn đã chọn và vị trí vào bản nháp. **Gửi** mới chuyển nội dung tới AI.
- **IDE…** lưu tên lệnh hoặc đường dẫn chương trình. Mặc định dùng `code`. VS Code, VSCodium, Cursor, Windsurf và Zed nhận số dòng. Với trình soạn thảo khác, NyxOS chuyển đường dẫn tệp.
- Giữ tối đa 12 tab, chỉ tải nội dung tab hiện tại. Xem nhanh đọc tối đa 128 KiB, khung mã đọc 2 MiB đầu, mỗi lần thêm vào chat tối đa 64 KB. Mở bằng IDE để đọc toàn bộ tệp lớn. **Đóng bảng** thu khung bên.

## Hạn mức và chi phí

Bấm **Usage** hoặc chỉ số phần trăm trên thanh đầu, hoặc mở **Ctrl+J → Hạn mức & chi phí**. Mỗi tỷ lệ trên thanh đầu ứng với khung hạn mức đã dùng nhiều nhất của dịch vụ. Mở bảng để xem từng khung, giờ đặt lại theo máy, thời gian còn lại, số phiên đang chạy và token trong ngày. **Ngữ cảnh** dưới tin nhắn cho biết tỷ lệ cửa sổ ngữ cảnh model đã dùng trong phiên.

| Nguồn | Cách đọc số liệu |
| --- | --- |
| Codex | Nhận sự kiện từ app-server. **Làm mới** đọc hạn mức tài khoản bằng CLI. Hiển thị số credit còn lại khi có dữ liệu. |
| Claude | Nhận tỷ lệ sử dụng từ CLI. **Làm mới** chạy `/usage` trong thư mục tạm. Các khung giờ, tuần, mức chi thêm tùy phiên bản, gói và kiểu đăng nhập. Chi phí USD do CLI tính được ghi là ước tính. |
| OpenRouter | Với URL `https://openrouter.ai/api/v1`, **Làm mới** truy vấn `GET /key`. Chi tiêu ngày và tháng dùng UTC, có thể gồm các ứng dụng khác dùng chung key. Chi phí từng lượt lấy từ `usage.cost`. |
| API khác và adapter | API có thể trả `usage.cost_usd`. Adapter có thể gửi `cost_usd` cùng `done` hoặc `error`. Cả hai trường dùng USD cho đúng một lượt. |

Bảng theo dõi nhận số liệu từ các lượt chạy và truy vấn thủ công. Dữ liệu hạn mức nằm trong bộ nhớ. Sau 15 phút hoặc khi đến giờ đặt lại, nhấn **Làm mới** để có dữ liệu dùng cho cảnh báo. Dấu **—** biểu thị thiếu số liệu. Mở bảng và xem mã chỉ xử lý dữ liệu cục bộ.

### Ngân sách và hiệu quả

1. Đặt ngân sách ngày hoặc tháng bằng USD. Đặt 0 để tắt từng mức. Cảnh báo xuất hiện ở 70%, 85%, 95% và 100%. Khi soạn quy trình nhiều bước, bạn cũng thấy cảnh báo liên quan tới các AI tham gia ngay trên nút chạy.
2. Với model thiếu chi phí, mở **Đơn giá ước tính theo model**, chọn nhà cung cấp và nhập đúng ID model. Nhập giá cho một triệu token đầu vào chưa cache, token đọc từ cache và token đầu ra. Bấm **Lưu giá**. Lượt đã có chi phí giữ số tiền đã ghi. Với lịch sử còn thiếu, bảng áp dụng đơn giá hiện tại nếu có đủ token.
3. Ngân sách cộng chi phí từng lượt trong NyxOS theo ngày gửi tại máy, gồm cả ước tính. Cột **Đã báo** dùng giá do API hoặc adapter cung cấp. **Ước tính** có thể gồm giá trị quy đổi của lượt dùng thuê bao. Đối chiếu hóa đơn tại nhà cung cấp. Cột **Có giá** cho biết độ phủ.
4. Trong **Hiệu quả công việc**, chọn agent, phiên, dự án, lần chạy quy trình, model hoặc nhà cung cấp. Chọn hôm nay, tháng này hoặc toàn bộ. Lượt đạt là lượt hoàn tất và qua kiểm thử bắt buộc nếu có. **USD / đạt** chia tổng chi phí, gồm các lần thử thất bại, cho số lượt đạt khi mọi lượt đều có giá. Token ròng bằng đầu vào trừ cache đọc cộng đầu ra, dấu `+` cho biết còn lượt thiếu dữ liệu. Thời gian cộng dồn gồm cả các bước chạy song song. Các lần chạy mới có mã quy trình để nhóm báo cáo.

## Quy trình nhiều agent

1. Chọn phiên dự án rồi mở **Ctrl+J → Quy trình**. Điền nhiệm vụ chung, chọn vai trò, hướng dẫn, quyền ghi và tệp điều kiện cho từng bước. **Auto** điều chỉnh số bước chạy đồng thời theo RAM và CPU. **Performance** tăng mức dùng tài nguyên. **Custom** cho chọn 2, 4, 8, 16 hoặc **Không giới hạn**.
2. Để trống **Sau bước** để dùng nhóm cũ với **Cùng nhóm trước**. Nhập `-` khi bước độc lập hoặc số thứ tự các bước phải xong trước. Ví dụ đặt `-`, `-`, `1,2` cho hai việc độc lập và một bước tổng hợp.
3. Bước ghi chạy song song hoặc thuộc quy trình có phụ thuộc tùy chỉnh dùng Git worktree riêng từ `HEAD`. Thay đổi chưa commit ở thư mục gốc nằm ngoài bản sao. Duyệt diff, áp dụng thay đổi cần thiết vào dự án và kiểm tra trước khi bấm **Tôi đã tích hợp** để mở bước phụ thuộc. Bước ghi tuần tự theo nhóm cũ có thể làm trực tiếp trong thư mục phiên.
4. Nhập **Lệnh test bắt buộc** nếu cần bằng chứng từ sự kiện thực thi. Bước thiếu kết quả thành công hiện **Chưa xác minh** và chặn bước phụ thuộc. **Thử lại bước** giữ kết quả của các nhánh đã xong. Với `cross-reviewer` chỉ đọc, có thể cho dùng lại kết quả hợp lệ khi trạng thái Git, yêu cầu và cấu hình vai trò trùng khớp.
5. **Lịch sử chạy → Mở lần chạy** đọc lại dữ liệu từ `data/runs/`. Quy trình dang dở chờ **Tiếp tục**. **Hẹn chạy** chạy một lần khi ứng dụng đang mở, chỉ áp dụng cho quy trình chỉ đọc.

## Kết nối thêm AI

### Model qua API

Chọn **Dùng model khác** khi thiết lập hoặc **Ctrl+J → Kết nối AI** để thêm nhiều máy chủ. Mỗi API có một ID riêng. **Tải lại model** cập nhật danh sách để chọn cho phiên mới và giữ ID mặc định bạn đã đặt. Có thể tắt từng kết nối. [Mẫu URL và cách đặt khóa](../SETUP.md#dùng-model-khác)

NyxOS dùng `curl` theo yêu cầu. **Lấy danh sách model** gọi `GET /models` và lưu tối đa 512 ID khi bạn xác nhận. Mỗi lượt chat gọi `POST /chat/completions` một lần, hiển thị câu trả lời sau khi máy chủ hoàn tất và ghi số token nếu có `usage`. HTTP 429 đưa lượt vào trạng thái chờ xử lý hạn mức.

Nội dung gửi gồm chỉ dẫn của vai trò, tối đa bốn cặp hỏi đáp hoàn tất gần nhất trong phiên (tổng tối đa 32.000 byte cho phần lịch sử) và yêu cầu hiện tại. Trong quy trình, yêu cầu có thể gồm kết quả bước trước. Tác vụ được điều phối viên giao cũng đi tới máy chủ của agent nhận việc. Chọn máy chủ phù hợp với nội dung này.

Kết nối này hỗ trợ văn bản. Hãy dán đoạn cần phân tích vào tin nhắn. Dùng CLI hoặc adapter thích hợp cho việc đọc thư mục, đính kèm tệp, chạy công cụ hoặc thực thi kiểm thử.

### Adapter cục bộ

Trong **Ctrl+J → Kết nối AI**, mỗi adapter có ID riêng, đường dẫn tuyệt đối đến chương trình thực thi và danh sách model cách nhau bằng dấu phẩy. ID dài 1–32 ký tự gồm `a–z`, `0–9`, `_`, `-`. Các tên `codex`, `claude`, `lead` và `deputy-lead` dành cho hệ thống. Chọn **Thêm và bật**, sau đó chọn AI trong **Phiên mới** hoặc cấu hình một vai trò ở **Đội ngũ AI** để dùng trong quy trình. Có thể tắt từng adapter trong **Kết nối AI**.

**Dùng máy chủ model trên máy**

1. Chuẩn bị `curl` và máy chủ nhận `POST http://127.0.0.1:11434/v1/chat/completions`. Có thể đổi cổng bằng `NYX_LOCAL_PORT` trong môi trường của ứng dụng.
2. Chọn **Điền mẫu máy chủ cục bộ**, nhập đúng ID model đã cài ở máy chủ rồi chọn **Thêm và bật**. Nút này hiện khi có `examples/nyx_local` cạnh ứng dụng đã build, `examples/nyx_local.exe` trên Windows hoặc `Contents/Helpers/nyx_local` trong gói macOS.
3. Mở **Phiên mới → local-ai** và gửi tin. Mẫu hỗ trợ chat văn bản chỉ đọc. Mỗi lượt gửi lại tối đa bốn cặp tin trước đó trong giới hạn 32.000 byte lịch sử. Adapter lưu dữ liệu tại `~/.local/share/nyxos/adapter/<id>/` trên Linux và `adapter/<id>/` trong thư mục mặc định của NyxOS trên Windows và macOS. Biến `NYX_LOCAL_STATE` cho phép chọn thư mục riêng.

**Viết adapter NYX JSONL v1**

Mỗi lượt khởi chạy một tiến trình tại thư mục phiên. Adapter nhận một dòng JSON trên stdin rồi EOF. Chương trình CLI có giao thức riêng cần một adapter chuyển đổi. Adapter chạy với quyền của tài khoản hệ điều hành và tự thực thi `permission`. Chỉ bật chương trình tin cậy. Muốn cho ghi, bật **Cho phép vai trò ghi** và chọn vai trò có quyền ghi. Dùng cơ chế xác thực của CLI hoặc adapter. [SDK Rust](../sdk/adapter.rs) · [Ví dụ hoàn chỉnh](../examples/nyx_local.rs)

```json
{"version":1,"type":"turn","provider":"local-ai","thread":null,"model":"demo","effort":"","permission":"read-only","instructions":"","prompt":"Chào bạn","images":[]}
```

Adapter gửi từng sự kiện JSON trên một dòng stdout. Gửi `ready` trong 90 giây, dùng lại đúng `thread` khi tiếp tục phiên. Có thể phát `delta`, `log`, `check` hoặc `diff`. Kết thúc thành công bằng `done` rồi đóng stdout và thoát mã 0. Nếu thiếu thống kê token, bỏ `usage` hoặc dùng `null`. Khi dịch vụ báo giá thực tế, SDK Rust có `send_with_cost(usd)` cho sự kiện kết thúc.

```jsonl
{"type":"ready","thread":"demo-1","model":"demo"}
{"type":"delta","text":"Xin chào"}
{"type":"done","text":"Xin chào","usage":{"input_tokens":9,"cached_input_tokens":0,"output_tokens":3}}
```

`permission` nhận `read-only` hoặc `workspace-write`. `images` chứa đường dẫn ảnh. Sự kiện `check` cần `command` và mã `exit` của lệnh thật. `log` nhận `id`, `text` và `diff` nhận `text`. Khi gặp lỗi, gửi `{"type":"error","code":"429","message":"Giới hạn yêu cầu"}` và kết thúc. Có thể thêm `reset_at` dạng Unix giây hoặc mili giây. Adapter chịu trách nhiệm nối lịch sử bằng `thread`. V1 hỗ trợ tiếp tục phiên do chính adapter tạo.

## Terminal, Git và điện thoại

**Ctrl+J → Git và từ xa** mở PowerShell trên Windows, Bash trên Linux và macOS hoặc SSH cạnh chat. SSH dùng cấu hình hệ thống, cần máy đích đã được xác nhận và đăng nhập được ở chế độ batch. Bấm **Kết thúc** để dừng shell. Các nút GitHub PR, Actions, GitLab MR và Pipelines đọc tối đa 15 mục theo yêu cầu qua `gh` hoặc `glab` đã đăng nhập.

**Bật xem trạng thái trên localhost** tạo trang chỉ đọc trên `127.0.0.1` với đường dẫn ngẫu nhiên. Trên điện thoại, tạo đường hầm SSH theo lệnh hiển thị, thay `user@host` bằng địa chỉ máy chạy NyxOS, rồi mở URL trong bảng. Trang hiển thị mã phiên, trạng thái và số tin chờ của tối đa 40 phiên. Bấm **Tắt chia sẻ** khi xong.

## Sử dụng

![Chia đôi văn phòng và phiên chat mẫu khi agent chạy kiểm thử](images/split.png)

- Nút **đỏ** đóng cửa sổ, **vàng** thu nhỏ, **xanh** phóng to trong vùng làm việc hoặc khôi phục kích thước. Nhấp đúp vùng trống trên thanh tiêu đề cũng phóng to hoặc khôi phục. Kéo vùng trống để di chuyển. Nhấn **F11** để bật hoặc tắt toàn màn hình. Khi đang toàn màn hình, nút xanh giúp thoát chế độ này.

- Chọn **Phiên mới** hoặc nhấn **Ctrl+Shift+O**, chọn thư mục và vai trò. Có thể gửi ngay vào thư mục trống. Vai trò Trực tiếp dùng cấu hình bạn đã chọn. Nút ↻ lấy danh sách model từ Codex.
- Nhấn **Enter** để gửi, **Shift+Enter** để xuống dòng, **Esc** để đóng hộp thoại, thoát tìm kiếm hoặc về văn phòng. Bấm nút vuông **Dừng** để ngắt lượt. Trong khi xử lý có thể xếp tối đa 10 tin. **Dừng tất cả** trong thanh lệnh áp dụng cho phiên đang chọn và các việc con.
- Dùng `@` để tìm đường dẫn, nút kẹp giấy hoặc kéo thả để đính kèm. Codex nhận ảnh dưới dạng localImage, Claude nhận ảnh qua luồng JSON. Văn bản ngắn được đưa vào prompt. Các tệp lớn và tệp nhị phân khác đi kèm đường dẫn.
- **Ctrl+K** tìm theo tên phiên, dự án hoặc agent, hỗ trợ gõ tiếng Việt không dấu. **Enter** mở kết quả đầu tiên. Dùng biểu tượng phễu để lọc theo nhà cung cấp và biểu tượng thư mục để nhóm theo dự án. Nhấn **F2** để đổi tên hoặc mở menu **…** để ghim phiên.
- Thanh trên cùng tô sáng chế độ đang dùng. Chọn **Chia đôi** để đặt chat cạnh văn phòng, kéo đường phân cách để đổi độ rộng hoặc chọn **Chat** để mở rộng hội thoại. Bấm **Đóng chat** hoặc **Văn phòng** để trở về cảnh 3D. Phiên, bản nháp và tác vụ đang chạy được giữ lại.
- **Ctrl+B** thu hoặc mở thanh bên. Khi cửa sổ hẹp, **Chia đôi** tạm thu thanh bên. Mở lại thanh bên khi thiếu chỗ sẽ mở rộng khung chat. Nút **Hoạt động** mở chi tiết công cụ và thời gian xử lý.
- **Chọn agent** bằng một lần nhấp để xem phiên, model, mức suy luận, công việc, hai bước gần nhất, thời gian và token ròng khi CLI cung cấp. Dùng **Mở chat**, **Nhật ký** hoặc **Dừng** ngay trên thẻ. Với agent rảnh chưa có phiên, chọn **Giao việc mới**. Nút **×**, phím **Esc** hoặc nhấp nền đóng thẻ.
- **Nhấp đúp nhân vật** hoặc nhấn **Space** khi đã chọn để xem gần. Theo dõi tự động mặc định tắt. Bật bằng biểu tượng tâm ngắm trên thanh camera. Kéo, cuộn hoặc chọn phòng để lấy lại quyền điều khiển. Nhấp phải nhân vật để mở menu.
- **Di chuyển** bằng kéo trái để xoay, kéo phải, nút giữa hoặc Shift + kéo để dịch, cuộn để phóng to. Chọn biển tên hoặc nhấp đúp vào sàn phòng để đến gần. **WASD** di chuyển, **Q/E** xoay, **1–9** chọn phòng, **Home** hoặc **0** về toàn cảnh. Bấm vào sàn trước khi dùng phím nếu đang nhập tin.
- Ở toàn cảnh, đồng hồ màu hổ phách báo hạn mức hoặc hàng chờ, dấu chấm than báo cần xử lý và dấu tích hiện ngắn khi hoàn tất. Đưa chuột lên nhân vật để xem tên. Khi đến gần, nhãn bổ sung công việc và thời gian. Tên bước như **Chạy test** chỉ hiện khi nhận diện được thao tác từ CLI. Đường nối ngắn biểu thị một lần giao việc qua NyxOS.
- **Đội ngũ AI** quản lý các vai trò đang bật. Chọn **Thiết lập đội** để xem lại gợi ý hoặc cấu hình nhiều vai trò. Xem và sửa chỉ dẫn, phòng, nhà cung cấp, model, mức suy luận và quyền của agent. Các thay đổi cấu hình đội áp dụng cho phiên mới. Chọn nút model trong thanh lệnh để sửa cấu hình riêng của phiên hiện có.
- Chọn `lead` hoặc `deputy-lead` để điều phối bằng `nyx_delegate` và `nyx_propose`. Trong **Chờ duyệt**, chọn **Giao việc** để mở phiên con, **Tự xử lý** để yêu cầu phiên chính làm trực tiếp với quyền hiện tại, hoặc **Từ chối** để bác đề nghị. Khi chọn worktree riêng, hãy bỏ chọn trước khi chuyển sang **Tự xử lý**.
- Các phiên riêng có thể chạy đồng thời. Hộp duyệt hiển thị yêu cầu nâng quyền mà Codex chuyển cho ứng dụng. Chế độ workspace-write cho phép Codex ghi trong dự án theo chính sách của CLI. Yêu cầu hết hạn sau 10 phút.
- **Hoạt động** hiển thị trạng thái phiên, lệnh và thay đổi tệp. Với review trong repo Git có đủ dữ liệu, dùng **Đối chiếu Git** để so lại HEAD, nhánh, diff stage và diff làm việc. Tệp chưa theo dõi khiến kết quả đối chiếu không xác định. Kết quả đối chiếu chỉ cho biết đầu vào có thay đổi.
- **Đo lường** hiển thị thời gian sẵn sàng, văn bản đầu tiên, tổng thời gian và số token sau cache. **Xuất metrics.json** lưu vào `data/` và chứa số đo, định danh phiên cục bộ, vai trò, model, trạng thái, chi phí đã ghi, phần trăm ngữ cảnh và mã lần chạy quy trình nếu có.

## Phạm vi và dữ liệu

Trong hướng dẫn này, `data/` chỉ thư mục hồ sơ NyxOS. [Thư mục mặc định](START.md) phụ thuộc vào hệ điều hành. Bản chạy trong cây mã có hồ sơ cũ tiếp tục dùng `data/` tại đó. Để chạy với hồ sơ riêng, đặt `NYX_DATA_DIR` thành đường dẫn tuyệt đối đến thư mục mới, thư mục trống hoặc thư mục dữ liệu NyxOS đã có `sessions/`. Khi thử adapter mẫu với hồ sơ riêng, đặt thêm `NYX_LOCAL_STATE` để tách cả lịch sử phía adapter.

Mã desktop gồm Rust, egui, OpenGL và shader GLSL. Codex CLI và Claude Code là các tiến trình ngoài. Ứng dụng ưu tiên binary Codex native đã có trên máy, sau đó tìm `codex` trong PATH. Có thể chỉ định CLI bằng `NYX_CODEX_BIN` và `NYX_CLAUDE_BIN`. Lịch sử, chỉ dẫn, cấu hình, tệp và vùng thử của bản Rust nằm trong `data/`. CLI vẫn dùng đăng nhập, cấu hình và cơ chế lưu thread của Codex trên máy. Chế độ nhắc kinh nghiệm mặc định tắt. Khi bật, hệ thống đếm tối đa 80 lượt trong 30 ngày cùng thư mục và vai trò, đưa số đếm và nhóm lỗi vào prompt.

Nếu đã có bản sao lịch sử kèm danh mục `data/imported/index.json`, NyxOS nạp danh mục đó khi khởi động. Bước quét gợi ý đội chỉ tính thống kê tạm thời. Lịch sử tải nền khi mở phiên. Những dòng điều khiển, suy luận nội bộ và kết quả công cụ dài được giữ trong tệp gốc của bản sao. Trace liệt kê tên công cụ cũ. Các lượt mới được ghi riêng ở `data/sessions/`. Lần gửi đầu dùng `thread/fork` của Codex hoặc `--resume ID --fork-session` của Claude. CLI cần tra cứu được ID nguồn trên máy. Các lần sau dùng ID mới. Hai ứng dụng có thể cùng làm việc trong các dự án đang tồn tại.

Các phiên thiếu thư mục được bỏ qua. Các phiên trỏ vào thư mục nhà và vùng làm việc tạm dùng vùng riêng. Phiên trỏ vào mã NyxOS cũ làm việc trong bản sao `data/scratch/van-phong-AI/`. Di chuột lên nhãn thư mục trong hội thoại để xem đường dẫn cũ và hiện tại.

`assets/office.bin` chứa hình học và bảng màu ngày đêm. `assets/seats.json` lưu chỗ ngồi và đường đi qua hành lang. Desktop vẽ trực tiếp bằng Rust và OpenGL. Bản WebGL 2 tại `target/web/` dùng chung bộ dựng hình Rust, với mã kết nối trình duyệt do wasm-bindgen sinh ra.
