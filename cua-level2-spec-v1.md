# cua · Đặc tả bộ gõ Việt–Anh Level 2

**Bản 1.0 · 25/12/2026 · Chốt thiết kế, sẵn sàng bắt đầu P0**

Mục tiêu là gõ Việt xen Anh trong chế độ V, giữ trải nghiệm Telex trực tiếp và chỉ quyết định trên từ đang gõ. Chế độ E giữ nguyên. Bản này chốt cách triển khai và bộ kiểm thử. Các trọng số là cấu hình khởi đầu có thể hiệu chỉnh trên tập phát triển. Chưa có kết quả benchmark của bản mới.

**Mốc mã nguồn.** [GitHub main được đối chiếu, v0.1.11](https://github.com/truongletann/cuago/tree/7f6027870c5806944486d03e8683c6dd2e661899) còn luật gõ muộn và `w` đứng riêng. Dùng bản làm việc đã tắt `late_d`, `late_hat`, `late_w`, `standalone_w` làm baseline. Ghi commit hoặc mã định danh snapshot thực vào báo cáo P0. Không ghi đè bản làm việc bằng main. Đối chiếu trực tiếp các luật trên trước khi sinh bảng.

| Phần | Quyết định |
|---|---|
| Windows | Giữ hook, đường gõ trực tiếp, cách xử lý ứng dụng và phát hành hiện có. Không tự sửa xuyên Space. |
| Core | Rust thuần, 0 dependency ngoài. Giữ `Word`, `Engine`, `Action`. Thêm `lexicon.rs`, `context.rs`, `learning.rs`. |
| Dữ liệu | Nhắm 25–40 KiB dữ liệu tĩnh. Một EXE dưới 1.000.000 byte. Dữ liệu học lưu riêng trên máy. |
| Thời gian | Mục tiêu dưới 100 µs/phím ở core. Đo riêng các thao tác Windows. Không dùng timer để chọn ngôn ngữ. |
| Giới hạn | Không sửa typo, không tự thêm dấu khi người dùng không gõ Telex, không suy diễn từ bên phải, không tự đổi chế độ V/E. |

## 1. Quyết định và chấm điểm

### 1.1. Ai quyết định chữ cuối cùng?

`Word` cung cấp raw, kết quả Telex, tình trạng hợp lệ và nguồn gốc biến đổi. `Engine` quản lý token, bypass, macro, lịch sử và nội dung thực sự đã hiển thị. `Context` chỉ chọn giữa hai ứng viên còn hợp lệ. Không được chạy lại bộ ưu tiên tiếng Anh cũ sau quyết định này.

| Thứ tự | Điều kiện | Hành động |
|---|---|---|
| 1 | Chế độ E, ô nhạy cảm đã nhận diện hoặc mất đồng bộ | Bỏ qua tính năng song ngữ, hủy state liên quan. Không học. |
| 2 | Bypass chắc chắn, kể cả phát hiện muộn tên file, URL, code | Dùng logic raw của token hiện có. Hủy lựa chọn tạm, không thu mẫu. |
| 3 | Literal, hủy dấu, kéo dài, dựng lại sau Backspace | Giữ chính xác kết quả cũ của từng nhánh. Không ép mọi Literal thành raw. |
| 4 | Người dùng đã lật hợp lệ cho đúng phiên bản từ | Giữ lựa chọn qua commit, chặn macro và dự đoán lại. |
| 5 | Đang gõ, âm tiết chưa hoàn chỉnh | Dùng luật prefix hiện tại và bảng gợi ý hiển thị. Không dùng `!valid_complete` để khóa raw giữa từ. |
| 6 | Commit từ thường có dấu nhưng sai cấu trúc | Trả raw theo luật cũ khi raw còn đáng tin. Không suy ra StrongEn. |
| 7 | Raw trùng kết quả Telex, hoặc thiếu ứng viên đáng tin | Không chấm điểm hai bản giống nhau. Từ này vẫn có thể là anchor cho từ sau. |
| 8 | Hai ứng viên khác nhau, raw ASCII thật, âm tiết hoàn chỉnh, có trong bảng collision | Tính D. Nếu không có trong bảng thì dùng Telex hợp lệ và giữ các ngoại lệ tương thích P0. |
| 9 | Commit token | Áp dụng macro hiện có đúng một lần nếu đủ điều kiện. Macro thành công hủy việc học và ngắt ngữ cảnh. Phát đúng một diff từ `shown` sang kết quả cuối cùng. |

Trong `word.rs`, nên trả enum `KeepLiteral | RestoreRaw | Normal` thay vì một bool cho mọi ca. Giữ các ngoại lệ gõ đúp như `off`, `pass`, `diff` trong nhánh tương thích Literal. Tách ưu tiên từ ngắn như `is`, `us` ra khỏi `Word::should_restore()`. Bypass toàn token vẫn thuộc `Engine`. Không thêm xử lý ngôn ngữ vào `syllable.rs`.

### 1.2. Công thức cố định cho bản đầu

Đơn vị là điểm nguyên, cộng bằng `i16`. Dương chọn raw, âm chọn Telex. Hòa chọn Telex ở chế độ V. Điểm chỉ dùng để xếp hạng, không phải xác suất.

```text
B = clamp(prior + case + tone + streak, -5, +5)
C = first_match(trigram, bigram, class_pattern, 0)
P = first_nonzero(L2, L1, G, 0)
D = B + C + P
commit = raw if D > 0 else vi
```

| Thành phần | Giá trị khởi đầu |
|---|---|
| prior | −3 cos · −2 as · 0 this, low, mix, max · +1 rust, list, host, docs, now · +2 test, us, cast · +3 is, cost. Các từ khác khai báo rõ khi sinh bảng, mặc định 0 cho mục chưa gán. |
| case | TitleCase ở đầu câu 0, giữa câu +2. ALL CAPS đứng riêng +3, trong chuỗi toàn chữ hoa hoặc Caps Lock bật 0. Chỉ xét ít nhất 2 ký tự. camelCase theo bypass. |
| tone | +4 khi thứ tự dấu của ứng viên Việt trái hẳn hồ sơ đủ tin cậy, còn lại 0. Không suy diễn kiểu gõ thường gặp thành bằng chứng chắc chắn cho tiếng Việt. |
| streak | 0–1 từ StrongEn liên tục cho 0, 2–3 cho +1, ≥4 cho +2. Chỉ dùng trạng thái trước từ hiện tại. |
| C | Trigram chính xác ±10, bigram chính xác ±8, mẫu theo lớp ±4. Lấy dòng khớp cụ thể nhất. Lỗi sinh bảng nếu cùng khóa có hai kết quả. |
| P | L2 hoặc L1 trong [−5,+5], G trong [−2,+2]. Một lần chỉ lấy một khóa. Khóa G không cộng thêm vào L1/L2. |

Tổng D nằm trong [−20,+20]. Với từ có cụm rõ, một lần Esc không nhất thiết lật dự đoán ở lần gõ sau. Esc hiện tại luôn thắng dự đoán trên chính từ đó. Nếu nhiều lần sửa vẫn thua cùng một cụm, báo riêng khi đánh giá dữ liệu thay vì âm thầm tăng trọng số vô hạn.

**Ngữ cảnh trái.** Lưu hai ID token đã chốt gần nhất, dạng chữ thường có dấu của chữ đã chọn. Từ không có trong bảng chiếm một vị trí `UNK`, không bỏ qua để nối hai từ cách xa nhau. Số nguyên và số thập phân chuẩn hóa thành `NUM`. Không coi dấu chấm giữa hai chữ số là kết thúc câu. Dấu bọc từ như ngoặc, nháy kép giữ context. Một cặp backtick bao mã ưu tiên raw và không học. Dấu kết câu, Enter, Tab, điều hướng và reset xóa cửa sổ. Với `.` trong tên file phải để logic token xử lý trước. Một Space thứ hai làm hết quyền Esc sau Space.

**Phân lớp.** Tách lớp ngôn ngữ khỏi nguồn gốc quyết định. StrongVi từ Telex rõ ràng hoặc anchor Việt. StrongEn từ anchor Anh đủ đặc hiệu hoặc lựa chọn tiếng Anh chủ động đã xác nhận. Ambiguous cho collision do máy chọn, Neutral cho từ lạ, tiếng cười, viết tắt và số. Protected cho bypass, macro và dữ liệu đặc biệt. StrongEn tăng streak bão hòa tại 4. Các lớp khác ngắt streak. Protected ngắt cả cửa sổ. Dự đoán mơ hồ vẫn có ID phục vụ cụm chính xác nhưng không tự tăng độ tin cậy. Chỉ đuôi `-ing`, `-ment`, cụm `str-` hay `!valid_complete` chưa đủ thành StrongEn trong MVP. Đo riêng heuristic hình thái sau P0 nếu còn thiếu anchor.

**Hồ sơ thứ tự dấu.** Đếm theo `(tone_key, coda, shaped)`. Cờ shaped bằng 1 nếu cụm nguyên âm đã có mũ, trăng hoặc móc trong ứng viên hoàn chỉnh. Tách nhóm này vì 3/3 mẫu sắc + t hiện có đều thuộc nhóm có dấu phụ. Không gán kết quả đó cho `rút`, `lít`, `tét`. Khởi tạo lạnh, không nạp sẵn năm câu mẫu. Coda thuộc c/ch/m/n/ng/nh/p/t, phím thanh thuộc s/f/r/x/j. Chỉ dùng vị trí của modifier thanh thực sự được áp dụng so với vị trí các chữ tạo coda cuối cùng. Bỏ ca hủy, đổi thanh, dựng lại, sửa token hoặc nguồn gốc không rõ.

- Ba bộ đếm before, inside, after. Inside luôn bằng 0 với coda một chữ. Chỉ tăng một lần cho một từ Việt đã chốt chắc chắn, có biến đổi Telex rõ, không collision, không macro/bypass/Esc. Không lưu câu hoặc chuỗi phím.
- Đủ tin cậy khi `n >= 20 && 100 * max_count >= 95 * n`, tính bằng u32. Khác bucket trội mới cộng +4. Với n ≥ 128, chia đôi từng bộ đếm lấy phần nguyên trước khi thêm mẫu mới. Nếu điểm nhất quán giảm thì tự tắt.
- Kiểm thử riêng các vị trí trước, giữa và sau phụ âm cuối hai chữ. Nếu chưa xác định được vị trí coda một cách chắc chắn, bỏ mẫu.

### 1.3. Các ca chấm điểm bắt buộc

Bảng dưới là fixture cho hàm chấm điểm, với ngữ cảnh đã chuẩn hóa. Cột C cũng là các cụm khởi tạo cần đưa vào bảng. Các dòng có C bằng 0 không tạo rule. Không dùng từ kế tiếp để tính điểm.

| Trái | Raw | Prior | Case | Tone | Streak | C | P | D | Chốt |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| cái bug | as | -2 | 0 | 0 | 0 | -10 | 0 | -12 | á |
| cast | as | -2 | 0 | 0 | 0 | 8 | 0 | 6 | as |
| dùng | as | -2 | 0 | 0 | 0 | 8 | 0 | 6 | as |
| châu | As | -2 | 2 | 0 | 0 | -8 | 0 | -8 | Á |
| mã | AS | -2 | 3 | 0 | 0 | 0 | 0 | 1 | AS |
| hàm | cos | -3 | 0 | 0 | 0 | 8 | 0 | 5 | cos |
| source code | cos | -3 | 0 | 0 | 1 | 0 | 0 | -2 | có |
| ≥4 StrongEn | cos | -3 | 0 | 0 | 2 | 0 | 0 | -1 | có |
| ≥4 StrongEn | as | -2 | 0 | 0 | 2 | 0 | 0 | 0 | á |
| dùng | Rust | 1 | 2 | 0 | 0 | 8 | 0 | 11 | Rust |
| học | rust | 1 | 0 | 0 | 0 | 8 | 0 | 9 | rust |
| mua NUM | list | 1 | 0 | 0 | 0 | -10 | 0 | -9 | lít |
| tạo NUM | list | 1 | 0 | 0 | 0 | 10 | 0 | 11 | list |
| mua một | list | 1 | 0 | 0 | 0 | -10 | 0 | -9 | lít |
| tạo một | list | 1 | 0 | 0 | 0 | 10 | 0 | 11 | list |
| bánh | test | 2 | 0 | 4 | 0 | -8 | 0 | -3 | tét |
| chạy | test | 2 | 0 | 0 | 0 | 8 | 0 | 10 | test |
| dây | cost | 3 | 0 | 4 | 0 | -8 | 0 | -3 | cót |
| bé | us | 2 | 0 | 0 | 0 | -8 | 0 | -6 | ú |
| mập | us | 2 | 0 | 0 | 0 | -8 | 0 | -6 | ú |
| ở | US | 2 | 3 | 0 | 0 | 0 | 0 | 5 | US |
| giá | MAX | 0 | 3 | 0 | 0 | 0 | 0 | 3 | MAX |
| nước | Mix | 0 | 2 | 0 | 0 | -8 | 0 | -6 | Mĩ |
| cái | this | 0 | 0 | 0 | 0 | 8 | 0 | 8 | this |
| check | this | 0 | 0 | 0 | 0 | 8 | 0 | 8 | this |
| kỳ | this | 0 | 0 | 0 | 0 | -8 | 0 | -8 | thí |
| làm | low | 0 | 0 | 0 | 0 | -8 | 0 | -8 | lơ |
| higher | low | 0 | 0 | 0 | 0 | 8 | 0 | 8 | low |
| chim | host | 1 | 0 | 0 | 0 | -8 | 0 | -7 | hót |
| đọc | docs | 1 | 0 | 0 | 0 | 8 | 0 | 9 | docs |
| nói | docs | 1 | 0 | 0 | 0 | -8 | 0 | -7 | dóc |
| thắt | now | 1 | 0 | 0 | 0 | -8 | 0 | -7 | nơ |
| ∅ | is | 3 | 0 | 0 | 0 | 0 | 0 | 3 | is |
| ∅ | rust | 1 | 0 | 0 | 0 | 0 | 0 | 1 | rust |
| ∅ | this | 0 | 0 | 0 | 0 | 0 | 0 | 0 | thí |
| ∅ | as | -2 | 0 | 0 | 0 | 0 | 0 | -2 | á |
| một | list | 1 | 0 | 0 | 0 | 0 | -2 | -1 | lít |
| chọn | this | 0 | 0 | 0 | 0 | 0 | 2 | 2 | this |
| ∅ | cast | 2 | 0 | 0 | 0 | 0 | 0 | 2 | cast |
| ∅ | us | 2 | 0 | 0 | 0 | 0 | 0 | 2 | us |

**40 fixture số học.** ∅ là đầu câu. Giá trị streak ở bảng là số điểm, không phải số từ. Dòng có P khác 0 giả lập khóa học sẵn. Dòng có tone = 4 giả lập hồ sơ đủ mạnh. Câu có cùng hai từ trước và cùng raw luôn cho cùng dự đoán nếu phần trạng thái còn lại giống nhau. Ví dụ muốn gõ “rút tiền” ở đầu câu, có thể gõ `ruts`. Nếu gõ `rust` trên hồ sơ lạnh thì kết quả dự kiến là `rust`. Esc trong từ cho phép chọn lại.

## 2. Hiển thị, chỉnh sửa và học

### 2.1. Chuyển trạng thái

Giữ `Word::push` chạy kể cả khi tạm hiển thị raw. Tách `shown` khỏi `word.display()`. Overlay `manual_choice` có hiệu lực riêng cho phiên bản raw hiện tại. Không dùng `force_raw()` để thực hiện dự đoán tạm thời.

| Sự kiện | Quyết định | Trạng thái |
|---|---|---|
| Từ mới | Khởi tạo state, ghi nhớ hai ID trước | Vietnamese |
| Đã bypass hoặc Word thật sự vào Raw | Hiện raw đến hết token hoặc phục hồi snapshot | ConfirmedRaw |
| Hai ứng viên trùng nhau | Hiện trực tiếp, tiếp tục phân tích | Vietnamese nếu chưa khóa |
| Có hai dạng khác nhau, chỉ là prefix | Chọn bằng quy tắc preview dưới đây | Vietnamese hoặc DeferredRaw |
| Có collision hoàn chỉnh | Dùng D để chọn kể cả trước Space. Raw do dự đoán vẫn còn đảo được | DeferredRaw nếu D > 0, còn lại Vietnamese |
| Phím tiếp theo | Hủy lựa chọn hai chiều của raw cũ nếu raw đổi, hủy feedback đó, tính lại từ Word thật. Giữ hành vi Esc truyền thống cho từ một ứng viên | Theo ứng viên mới |
| Commit | Bỏ mọi điểm prefix, tôn trọng lựa chọn rõ ràng, tính diff từ nội dung đang hiện, chốt đúng một lần | Xóa state từ. Giữ context hợp lệ |
| Backspace | Xóa một ký tự đang thấy rồi tìm snapshot khớp gần nhất | Phục hồi Word, shown và presentation. Không phát thao tác xóa thứ hai |
| Không có snapshot | Dùng `Word::from_display` như cũ, gắn nguồn Reconstructed | Không học, không tự khôi phục dựa trên raw giả |
| Backspace xuyên ranh giới, Ctrl+Z, paste, điều hướng, click, đổi focus, injection bên ngoài | Hủy feedback, token chờ Esc và context không còn chắc chắn | Reset. Không đưa phím đã inject của chính cua vào core lần hai |

**Preview.** Nếu từ đã là collision hoàn chỉnh thì dùng D như trên. Ngoại lệ duy nhất là prefix có continuation hint rõ và điểm còn sát ngưỡng. Khi `abs(C) >= 8`, có manual choice hoặc P khác 0, dùng kết quả hiện tại và bỏ hint. Với các trường hợp còn lại, chỉ khi có hint mới tính `H = D + hint` (D = 0 nếu chưa có collision hoàn chỉnh). PreferRaw cộng 3. ContextDefer cộng 5 duy nhất khi prev1 thuộc danh sách anchor dành riêng cho prefix đó. Vào DeferredRaw khi H ≥ 3, giữ khi H ≥ 1. Luôn giữ raw nếu D > 0. Không có hint thì áp lại quyết định bình thường ngay, không kế thừa trạng thái trì hoãn vô hạn. Bảng có bản ghi riêng cho từng độ dài prefix.

Mẫu đầu tiên gồm `us`, `use`, `is` thuộc PreferRaw khi có hai dạng. `as` và `asy` sau `function` hoặc `await` dùng ContextDefer. Sau `await`, raw `as` có D = −2 nên H = −2 + 5 = 3, đủ để giữ raw. Sau `cast`, bigram đã quyết định. Không defer `cos` chỉ vì từ trước là tiếng Anh. Ưu tiên phản hồi tức thì cho `có`, chấp nhận khả năng lóe dấu ở `cost` nếu chưa có tín hiệu. Thu thập số liệu riêng cho lựa chọn này. Với history, giữ hành vi gốc trước, chỉ giảm số snapshot sau khi chứng minh không làm hỏng Backspace và token dài.

### 2.2. Esc và hợp đồng với tầng app

- **Trong từ.** Nếu có hai ứng viên hợp lệ, lật theo chữ đang thấy và ghim đến commit. Esc lần hai trả về chữ ban đầu, hủy feedback và vẫn giữ lựa chọn đó qua commit. Từ chỉ có một dạng Telex biến đổi giữ thao tác khôi phục raw truyền thống, ví dụ `vieetj` → `việt` → Esc → `vieetj`. Không có thay đổi thì chuyển Esc cho app. Chặn auto-repeat của Esc đã nhận và chỉ lật lại sau key-up.
- **Qua đúng một Space vật lý.** Chỉ lưu ngắn hạn từ vừa chốt chứa hai candidate, lựa chọn, context trước từ, định danh control, generation và vị trí kỳ vọng. Không chờ từ phải. Chỉ mở khi có thể xác minh control, caret, không có selection và đúng chuỗi UTF-16 cả từ lẫn Space. Giữ Space và cập nhật lại context đúng một lần. Hết hạn ngay khi có phím nội dung khác, Space thứ hai, điều hướng, click, shortcut, modifier gây lệnh, đổi focus hoặc input bên ngoài.
- **Quyền sửa.** Mặc định Generic SendInput tắt Esc sau Space. Không cung cấp tùy chọn bật trước khi có kiểm thử Windows riêng. VerifiedRange chỉ bật cho control đã qua P5, tuyệt đối không fallback sang SendInput khi xác minh thất bại. Không tự sửa ngược, kể cả trên VerifiedRange.
- **Phím Esc.** Chưa có hành động hoặc từ chối trước khi sửa thì cho Esc đi. Đã xử lý thành công thì `pass=false`. Khi kết quả thao tác không rõ hoặc đã gửi một phần, nuốt Esc đang xử lý, reset, không thử lại và không học. Không đưa Esc vào danh sách Original gửi kèm action lật chữ.
- **Ranh giới.** App gắn `PhysicalSpace | OtherWhitespace | Punctuation | Unknown` từ sự kiện thật. Dữ liệu layout không đọc được không được giả thành Space để mở Esc, học hoặc bung macro. Có thể giữ `Engine::press(char)` cho test và bổ sung entry point nhận loại ranh giới từ app. Với `test.rs,`, `test.rs)`, `test.rs.` kiểm tra đuôi file khi gặp dấu đóng hợp lệ trước khi chuyển token. Không làm mất dấu câu, không phá `anh/chị`.
- **Kết quả thao tác.** App kiểm tra số sự kiện từng batch. Thiếu hoặc không rõ thì vô hiệu hóa state, không retry mù. Gửi đủ sự kiện chỉ xác nhận đã đưa vào luồng phím. Cần kiểm tra văn bản riêng với VerifiedRange. Trước khi đọc nội dung edit control phải loại ô mật khẩu. `ES_PASSWORD` chỉ có giá trị trên control phù hợp. Không hứa nhận diện mọi ô nhạy cảm trong trình duyệt.

### 2.3. Phản hồi cá nhân

`PendingFeedback` giữ ID của collision, ngữ cảnh trái ban đầu, lựa chọn ban đầu và lựa chọn mới. Chỉ tạo khi Esc thực sự đảo chữ. Chưa ghi khi vừa bấm. Sau commit qua Space, giữ khả năng hủy, chốt một lần ở phím chữ tiếp theo nếu không có tín hiệu lỗi hoặc thay đổi từ. Esc sau Space hợp lệ có thể tạo, sửa hoặc hủy phản hồi đang chờ. Hủy nếu reset, sửa raw, macro, bypass, phím lặp, nguồn không đáng tin hoặc quay lại lựa chọn ban đầu. Đối với ranh giới khác Space, MVP bỏ mẫu nếu không thể xác nhận. Không học từ Backspace.

- `GenericLeft` gồm NUM, một, cái, các, những, vài, mấy, này, đó, có, là. Nếu prev1 thuộc tập này và prev2 có ID cụ thể thì cập nhật L2. Thiếu prev2 thì bỏ mẫu chung chung. Nếu prev1 cụ thể thì dùng L1. Bỏ mẫu nếu context không có ID hợp lệ. Không lưu từ tự do ngoài từ vựng.
- Chọn raw cho hướng +1, Việt cho hướng −1. Cùng chiều hoặc khởi đầu bước 2, ngược chiều bước 3. Chặn tại ±5. Mỗi 30 ngày không phản hồi giảm độ lớn 1, dùng ngày do app truyền vào. Không để đồng hồ quay ngược tạo điểm mới. Bỏ entry đã về 0 do hết hạn.
- G là điểm dẫn xuất, không ghi dòng G. Gộp phiếu raw/Việt từ các khóa còn hiệu lực của cùng raw, tối thiểu 4 phiếu, 3 ngữ cảnh khác nhau, bên thắng ≥80% tổng phiếu. Cho bên thắng ±2, còn lại 0. Đếm phiếu Esc sửa sai, không gọi đó là tần suất sử dụng toàn bộ. Tính lại khi load, decay hoặc chốt feedback. Không quét 256 dòng mỗi phím.
- Không học trên token nhạy cảm, macro, identifier hay chuỗi dán. Không lưu lịch sử câu. L1/L2 có tiết lộ từ ngữ cảnh trong bảng từ vựng. Cho phép tắt học và xóa hồ sơ. Khi tắt học, bỏ qua cả ghi lẫn đọc trọng số cá nhân và hồ sơ tone.

## 3. Dữ liệu triển khai

### 3.1. Bảng nhị phân tĩnh

Trong bản GitHub đã đối chiếu, `Word` là module riêng của core. Đặt generator trong test nội bộ chạy tường minh hoặc module nội bộ dành cho phát triển để dùng chung luật. Không cần public hóa Word, không sinh lại từ vựng mỗi lần mở app. Replay cả prefix lẫn từ đầy đủ, không dùng kết quả đã qua ưu tiên EN để gán nhãn. Chỉ nhúng dữ liệu đã lọc. Lưu nguồn và quyền sử dụng corpus trong repo.

**Layout v1.** Một blob little-endian, không padding. Đọc trường bằng slice kiểm tra biên và `from_le_bytes`. Các số sau là offset byte tính từ đầu header.

| Offset | Trường | Kiểu |
|---:|---|---|
| 0 | Magic CUAK | 4 byte ASCII |
| 4 | version = 1 | u16 |
| 6 | header_len = 32 | u16 |
| 8 | total_bytes | u32 |
| 12 | rules_rev của bộ luật Telex | u32 |
| 16, 18, 20, 22, 24 | Số record V, K, H, B, T theo thứ tự | 5 × u16 |
| 26 | Độ dài pool UTF-8 | u16 |
| 28 | Dự phòng bằng 0 | u32 |

Các section nối liền sau header theo thứ tự dưới. Tra cứu nhị phân trên khóa đã sắp. Không ép kiểu con trỏ hay đọc trực tiếp struct có padding.

| Section | Byte/record | Trường theo thứ tự |
|---|---:|---|
| V · Từ vựng | 3 | offset pool u16, flags u8. Kết thúc chuỗi bằng offset kế hoặc cuối pool. Sắp theo byte UTF-8 chữ thường NFC. |
| K · Collision | 10 | packed_raw u64, prior i16. ID collision là index + 1. |
| H · Prefix | 11 | packed_prefix u64, prev1 u16, hint u8. prev1=0 cho PreferRaw, ID cụ thể cho ContextDefer. Hint bằng 3 cho PreferRaw và 5 cho ContextDefer. Ưu tiên ID cụ thể. |
| B · Bigram | 6 | prev1 u16, collision_id u16, weight i16 |
| T · Trigram | 8 | prev2 u16, prev1 u16, collision_id u16, weight i16 |
| Pool | biến đổi | Các chuỗi của V nối tiếp, không byte NUL |

ID context 0 dành cho NONE, 1 UNK, 2 NUM. ID từ vựng bắt đầu từ 16. Nếu có mẫu theo lớp, ID lớp từ 3 đến 15 do generator khai báo cố định, tra ở B sau khi trượt bigram chính xác. V.flags dùng hai bit thấp cho neutral=0, VI=1, EN=2, ambiguous=3, bit 2 cho GenericLeft. Các bit khác để 0. Sắp B, T, H theo tuple trường khóa theo thứ tự bảng, không so sánh nguyên dãy byte little-endian.

Packed key ASCII gồm 1–12 ký tự, a=1 tới z=26, gấp chữ hoa ASCII, dịch trái 5 bit rồi OR giá trị. Chuỗi dài hơn hoặc ký tự khác không được cắt cụt. Báo rõ số từ bị bỏ qua, vẫn xử lý Telex bình thường. Tra context không phụ thuộc giới hạn 12 ký tự của packed key.

**Kiểm ngân sách.** `size = 32 + 3V + 10K + 11H + 6B + 8T + pool_bytes`. Ví dụ V=2.000, K=150, H=400, B=160, T=40 và pool=14.000 byte cho 27.212 byte. Đây là phép tính minh họa, chưa phải thống kê corpus. Nếu mỗi anchor đều dùng u64 thì 2.500 key riêng đã cần 20.000 byte trước metadata. Vì vậy chỉ pack K và H. Generator phải báo số thực, kích thước và collision bị bỏ sót. Kiểm tra version, độ dài, offset, ID, UTF-8, thứ tự và rules_rev ở test hoặc lúc load. Dữ liệu lỗi quay về đường Telex tương thích P0, không panic trong hook.

### 3.2. TSV học cục bộ

Một file `%APPDATA%\cua\learn.tsv` UTF-8, dấu phân cách TAB thật, header đúng phiên bản. Dùng chữ thường chuẩn hóa khi ghi, không ghi ID nội bộ của blob. Tên `@num` dành cho lớp số. Ví dụ dữ liệu giả lập như sau.

```tsv
CUA_LEARN	1
L1	dùng	rust	4	2	0	2026-12-25
L2	mua	một	list	-4	0	2	2026-12-25
L2	tạo	@num	list	2	1	0	2026-12-25
T	s	t	1	0	0	3
```

- L1 gồm loại, prev1, raw, weight, số phiếu raw, số phiếu Việt, ngày phản hồi cuối. L2 chèn prev2 trước prev1. Ngày theo YYYY-MM-DD. Counter phiếu u8 cộng bão hòa. Áp dụng decay từ ngày gốc khi đọc, không ghi lại điểm đã decay cùng ngày gốc để tránh trừ hai lần.
- T gồm loại, phím thanh, coda, shaped 0/1, before, inside, after. Counter u16, chỉ lưu nhóm có mẫu. Tối đa 80 nhóm ngoài 256 khóa L. Tệp nhắm vài KiB, không cam kết dưới 10 KiB với mọi chuỗi. Loại entry hết hạn rồi đến entry yếu, cũ khi đầy.
- Parser chỉ nhận từ chuẩn trong bảng, raw hợp lệ, độ dài trường ≤48 byte, ngày và số đúng miền. Dòng lỗi bỏ qua, không truyền sang log. Header tương lai thì không ghi đè. Giới hạn đầu vào 64 KiB. Lưu qua tác vụ ngoài hook, gộp thay đổi, ghi file tạm cùng thư mục và thay thế an toàn. Không đụng config hay danh sách app hiện tại.

## 4. Bộ kiểm thử và điều kiện chuyển giai đoạn

### 4.1. Chuỗi phím chạy qua Engine

Mỗi dòng là một phiên độc lập, chế độ V, hồ sơ lạnh, không macro trừ khi ghi rõ. Thay ␠ bằng Space vật lý, ⌫ bằng Backspace và ⎋ bằng Esc. So sánh cả chuỗi hiển thị lẫn các bước trung gian. Dùng harness của `crates/core/tests/telex.rs` để áp Action. Trước mỗi diff phải kiểm tra `removed` khớp đúng hậu tố màn hình mô phỏng.

| Phím | Kết quả cuối | Điều cần kiểm tra |
|---|---|---|
| `cais bug as␠` | `cái bug á␠` | Không tự đẩy as sang EN sau bug |
| `cast as int␠` | `cast as int␠` | Chốt as trước khi có int |
| `tooi cos␠` | `tôi có␠` | Có dấu ngay khi gõ s |
| `source code cos␠` | `source code có␠` | Streak không lật cos |
| `hafm cos␠` | `hàm cos␠` | Giữ raw khi gặp s |
| `dungf Rust ddeer␠` | `dùng Rust để␠` | Không đổi chế độ cả câu |
| `ruts tieenf␠` | `rút tiền␠` | Dấu sau t vẫn hoạt động |
| `rust⎋ tieenf␠` | `rút tiền␠` | Esc chọn Việt, không bị đổi khi commit |
| `mua 1 list xawng␠` | `mua 1 lít xăng␠` | Dùng mua + NUM ngay lúc list |
| `taoj 1 list mowis␠` | `tạo 1 list mới␠` | Dùng tạo + NUM |
| `mua 2.5 list␠` | `mua 2.5 lít␠` | Một token số thập phân |
| `mua mootj list␠` | `mua một lít␠` | Trigram trái |
| `taoj mootj list␠` | `tạo một list␠` | Trigram trái |
| `banhs test␠` | `bánh tét␠` | Cụm rõ thắng cả tone +4 |
| `chayj "test"␠` | `chạy "test"␠` | Giữ ngoặc và context |
| `hafm (cos)␠` | `hàm (cos)␠` | Không đứt context ở dấu mở |
| `chaau As␠` | `châu Á␠` | Cụm thắng TitleCase |
| `owr US␠` | `ở US␠` | ALL CAPS đơn lẻ |
| `bes us␠` | `bé ú␠` | Không bị ENGLISH cũ lật lại |
| `is␠` | `is␠` | Không hiện í, không xóa ở Space |
| `create user␠` | `create user␠` | u → us → use → user |
| `await async␠` | `await async␠` | Với async phải giữ as, asy đến khi cấu trúc tự raw |
| `use⌫␠` | `us␠` | Không học ý định từ Backspace |
| `as⌫` | rỗng | Ánh xạ á thành đúng một ký tự |
| `cast as⌫` | `cast a` | Khi đang hiện as chỉ xóa s |
| `this⎋⎋␠a` | `thí a` | Không học khi đảo lại |
| `this⎋␠a` | `this a` | Không tự bung macro. Thiếu context trái nên không ghi L |
| `test.rs,␠` | `test.rs,␠` | Chạy thêm biến thể ép prior Việt để test nhánh restore_token |
| `test.rs)␠` | `test.rs)␠` | Không xóa dấu đóng |
| `anh/chij␠` | `anh/chị␠` | Không coi mọi dấu / là path |
| `vieetj⎋s␠` | `vieetjs␠` | Tương thích Esc một ứng viên |

**Các test có state riêng.**

- Cùng một đầu vào `một list` khi không có từ trước nữa, không có lịch sử cá nhân thì chốt list. Dù sau đó gõ `nước` hay `user`, không sửa lại. Dùng `lits` hoặc Esc trong từ để ra lít. Không đưa hai đáp án mâu thuẫn cho cùng trạng thái vào nhóm bắt buộc.
- Học L1 với `chonj this⎋␠a` tạo khóa (chọn, this) hướng raw +2. Lần sau `chonj this␠` chốt “chọn this”. Học L2 thử riêng với (mua, một, list) và (tạo, một, list), xác minh điểm không lan sang nhau. Kiểm tra phản hồi ngược, 30 ngày, file hỏng, file phiên bản mới và khởi động lại.
- Tone thử 19/19 chưa bật, 19/20 bật, 18/20 tắt, nhóm shaped khác không rò điểm. `vieets`, `raats`, `quyeets` chỉ tăng (s,t,1,after). `Vieejt` tăng (j,t,1,before). Với coda ng, thử `dduwsng`, `dduwnsg`, `dduwngs` cùng ra “đứng” nếu luật hiện tại chấp nhận. Xác minh bucket dựa trên dấu thực sự được tiêu thụ.
- Xác minh các chuỗi `haha oke`, `ae`, `BTC XAUUSD`, `kkk` không tạo đủ hai StrongEn giả. Bảo toàn toàn bộ test cũ về Undo, Elongation, dấu hủy, URL, identifier, macro, `test.rs`, Unicode và Backspace ngoài các thay đổi chủ đích.
- Esc sau Space với control đã xác minh dùng `this␠⎋` → `this␠` từ trạng thái ban đầu `thí␠`. Trên Generic để nguyên `thí␠` và chuyển Esc cho app. Mất focus cùng HWND, caret khác, selection, IME khác, ký tự giả, macro, autocomplete, emoji trước từ, timeout, thiếu event hoặc double Space đều có test riêng. Không được tạo hành động xóa xuyên Space khi điều kiện không đủ.

### 4.2. Điều kiện qua từng giai đoạn

| Pha | Công việc | Điều kiện đạt |
|---|---|---|
| P0 | Chụp baseline thực tế, lập harness replay, generator thống kê collision và prefix, lưu số đo EXE và latency | Ghi đúng revision, xác nhận 4 luật đã tắt. Báo số thực theo nhóm, test gốc và các lỗi có sẵn. Tách ca kỳ vọng thay đổi khỏi regression. Chưa đổi hành vi. |
| P1 | Tách structural restore, presentation và quyết định, giữ bảng ưu tiên cũ ở chế độ tương thích | So khớp từng bước Action cũ trên baseline, kể cả macro, chữ kéo dài và Backspace. Không thêm dependency. |
| P2 | Sinh bảng, prior, case, tone, prev2/prev1, streak và chấm ở commit | Đạt các fixture điểm và kết quả commit, kiểm biên tone, không tăng streak giả. Báo chênh lệch kích thước thật. |
| P3 | Hiện quyết định trong từ, prefix hint và lịch sử | Đạt trace theo ký tự. Chuyển kỳ vọng cũ `is → í` và Action Space xóa í trong cả hai test liên quan sang hành vi mới. Kiểm tra test.rs có dấu câu và chuỗi dài. |
| P4 | Esc trong từ, feedback, TSV, lưu ngoài hook | Đảo một lần, hai lần, giữ Esc, học, quên, lưu lại, tắt học đều đúng. Không ghi câu hay phím tự do ngoài schema. |
| P5 | Kiểm thử tích hợp Windows và Esc sau Space theo capability | Kiểm trên Win10/11 với Notepad, Chrome/Edge, Electron hoặc VS Code, Terminal và các đường đặc biệt đang hỗ trợ. Không có ca xóa sai vùng, mất hoặc nhân đôi ký tự trong bộ test. Control chưa xác minh giữ tính năng sau Space tắt. |

**Đánh giá cuối.** Chia dev, held-out, regression và adversarial theo câu hoặc nhóm mẫu để tránh câu gần trùng lọt sang held-out. Chỉ dev dùng để tinh chỉnh. Tách tập mô phỏng khỏi câu thật được đồng ý sử dụng. Chạy nhóm kiểm thử với và không có từng tính năng. Reset học giữa các ca độc lập. Với ca học, chạy đúng thứ tự thời gian. Báo lỗi tuyệt đối và mẫu số, tỷ lệ theo chiều Việt→Anh, Anh→Việt, tỷ lệ giảm lỗi tương đối nếu mẫu nền có lỗi. Không dùng 40 fixture chấm điểm để công bố accuracy.

- Đếm từ từng bị hiện dấu rồi trả raw, từ Việt chậm dấu so với bước Telex đầu tiên đúng, số từ đổi ở commit, số Action sửa và tổng ký tự xóa + chèn do sửa. Tách phím chỉnh sửa chủ động khỏi hành vi tự động.
- Đo release cùng máy, toolchain và cấu hình. Ghi p50/p95/p99/max cùng số phím ≥100 µs theo nhóm từ thường, collision, chỉnh sửa và token dài. p99 ≥100 µs thì xử lý trước phát hành. Dù p99 đạt, vẫn báo mọi lần vượt và điều tra nếu lặp lại. 30 µs là mục tiêu phụ. Không suy ra cam kết thời gian thực từ p99.
- So EXE release thực với giới hạn dưới 1 MB và báo riêng phần blob. Nếu blob vượt 40 KiB, xem lại số anchor và giá trị mang lại trên dev trước khi tăng. Không yêu cầu mô hình học máy để phát hành. Chỉ xem xét LR ở thử nghiệm sau này nếu lỗi còn lại có đủ dữ liệu độc lập.

**Bước đầu cho người triển khai.** Chạy P0 trên checkout đang dùng, trả về revision, kết quả regression, số collision/prefix thực, dung lượng EXE, phân vị latency và danh sách thay đổi kỳ vọng. Nếu phát hiện mâu thuẫn giữa luật thực và fixture, lưu chuỗi phím tái hiện và phân loại trước khi sửa. Không mở lại kiến trúc chỉ vì khác trọng số khởi tạo.
