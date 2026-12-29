# Số đo hiệu năng / Benchmarks

So sánh NyxOS với việc gọi thẳng cùng một CLI, cùng model, cùng mức suy luận. Dữ liệu thô nằm trong [benchmarks/](benchmarks), script là [scripts/bench.py](../scripts/bench.py).

*NyxOS compared with calling the same CLI directly, with the same model and effort. Raw rows and the script are linked above. Tables show the median, with min–max in brackets.*

**Máy đo / Host:** Windows 11 x64 (build 26300), 20 logical CPU, RAM 16 GB, RTX 3050 Ti Laptop. **Ngày / Date:** 2026-12-30.

## Tóm tắt

- Lượt đầu và lượt chạy lệnh: NyxOS và CLI trực tiếp tương đương, chênh lệch nằm trong dao động của mạng và model.
- Câu nối tiếp với Codex nhanh hơn khoảng 1,9 giây, vì NyxOS giữ `codex app-server` chạy giữa các lượt còn `codex exec` phải khởi động lại.
- Đổi lại, câu nối tiếp đó dùng nhiều token ngoài cache hơn hẳn (trung vị 10.927 so với 48).
- Với Claude Code, NyxOS không nhanh hơn. Câu nối tiếp chậm hơn khoảng 0,4 giây ở trung vị từng cặp.
- Phần xử lý riêng của NyxOS thêm khoảng 51 ms mỗi lượt.

## CLI thật / Real CLIs

8 vòng, 96 lượt, tất cả đều trả lời đúng. `read` đọc một tệp chứa mã ngẫu nhiên. `follow-up` hỏi lại mã đó trong cùng phiên. `command` chạy `git hash-object` và trả về đúng kết quả.

### Codex CLI 0.171.0 · `gpt-6.1-sol` · effort `low`

| Bài / Task | Trực tiếp / Direct (ms) | NyxOS (ms) | Chênh từng cặp / Paired diff (ms) | Token ròng trực tiếp | Token ròng NyxOS |
| --- | --- | --- | --- | --- | --- |
| read | 10.704 (9.876–12.883) | 10.291 (9.122–11.613) | −450 (−3.241–809) | 13.513 | 7.174 |
| follow-up | 4.815 (4.156–5.927) | 2.874 (2.262–4.826) | −1.862 (−2.520–428) | 48 | 10.927 |
| command | 9.639 (8.584–12.379) | 9.580 (8.229–11.100) | −326 (−3.309–1.452) | 10.037 | 7.214 |

### Claude Code 2.1.197 · `claude-sonnet-5` · effort `low`

| Bài / Task | Trực tiếp / Direct (ms) | NyxOS (ms) | Chênh từng cặp / Paired diff (ms) | Token ròng trực tiếp | Token ròng NyxOS |
| --- | --- | --- | --- | --- | --- |
| read | 5.285 (4.709–6.172) | 5.193 (4.848–6.318) | −18 (−1.164–1.169) | 29.922 | 29.992 |
| follow-up | 3.698 (3.423–3.950) | 3.956 (3.542–4.977) | +371 (−169–1.554) | 10.212 | 10.245 |
| command | 6.245 (5.698–9.160) | 6.140 (5.633–7.778) | −97 (−3.154–873) | 29.997 | 29.979 |

### Bộ nhớ và CPU của phiên read + follow-up

| CLI | RAM đỉnh trực tiếp (MiB) | RAM đỉnh NyxOS (MiB) | CPU trực tiếp (ms) | CPU NyxOS (ms) |
| --- | --- | --- | --- | --- |
| Codex | 587 | 611 | 9.625 | 7.109 |
| Claude Code | 788 | 778 | 8.508 | 8.399 |

RAM là tổng RSS của cả cây tiến trình, nên phần thư viện dùng chung được tính nhiều lần. Phía NyxOS chạy engine không có cửa sổ. Cộng thêm bộ nhớ giao diện ở bảng dưới khi dùng ứng dụng.

## Chi phí riêng của NyxOS / Engine overhead

Adapter mẫu trả lời ngay, không có mạng hay model. 200 cặp. Mỗi lượt NyxOS gồm tạo phiên, khởi động adapter, xử lý sự kiện và lưu lịch sử.

| | p50 (ms) | p95 (ms) |
| --- | --- | --- |
| Chạy thẳng adapter / Direct | 6,9 | 7,7 |
| Qua NyxOS | 58,3 | 62,1 |
| Phần thêm / Added | 51,4 | 54,8 |

## Ứng dụng / Desktop app

| Phép đo | Kết quả |
| --- | --- |
| Mở, vẽ văn phòng 3D, lưu ảnh rồi thoát (10 lần) | 444 ms (403–866, lần đầu chậm nhất) |
| Để yên ở màn hình thiết lập, 20 giây | 0,0% một nhân CPU · 64 MiB RSS |
| Để yên ở chế độ Chat, 12 giây ¹ | 0,0% · 70 MiB |
| Để yên ở Văn phòng 3D, không có agent chạy, 12 giây ¹ | 0,0% · 83 MiB |
| Tệp chạy / Executable | 13,0 MB |
| Gói Windows `.zip` ¹ | 5,9 MB |

¹ Đo tay ngoài script. Windows ghi thời gian CPU theo bước khoảng 16 ms, nên 0,0% nghĩa là dưới mức đo được, không phải bằng không.

## Cách đo và giới hạn

- Hai phía dùng cùng một tệp chạy CLI và cấu hình người dùng, gồm cả plugin đã cài. Thư mục dự án được tạo mới cho mỗi lần. Phía chạy trước được đổi luân phiên.
- Thời gian phía trực tiếp tính từ lúc khởi động `codex exec` hoặc `claude -p`. Phía NyxOS tính từ lúc gửi tin trong ứng dụng đang mở. Chưa so với giao diện tương tác (TUI) của CLI, nơi tiến trình cũng được giữ sẵn.
- Token ròng = đầu vào − đầu vào lấy từ cache + đầu ra. Con số này phụ thuộc cache phía máy chủ và dao động mạnh giữa các lần. Đừng suy ra chi phí từ một lần đo.
- Codex và Claude được đo cùng lúc trên một máy, nên CPU có thể ảnh hưởng nhẹ lẫn nhau.
- 8 vòng chỉ đủ thấy khác biệt lớn. Các bài đều ngắn, không đại diện cho công việc lập trình dài hay chất lượng câu trả lời.
- Chỉ đo một máy Windows. Chưa có số liệu Linux và macOS từ script này.

## Tự đo / Reproduce

Cần Python 3.9+, `psutil`, Git và CLI đã đăng nhập. Hai lệnh cuối dùng hạn mức của bạn.

```bash
pip install psutil
cargo build --release --locked --bin nyxos-rust --example bench
python scripts/bench.py overhead --out overhead.json
python scripts/bench.py app --out app.json
python scripts/bench.py codex --cli /path/to/codex --model MODEL --trials 8 --out codex.json
python scripts/bench.py claude --cli /path/to/claude --model MODEL --trials 8 --out claude.json
```

Kết quả không chứa tên máy, tài khoản, đường dẫn hay nội dung trả lời.
