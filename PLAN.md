# Kế hoạch app Quản lý file

Tên tạm trong file này: **QCfile** (`qcfile.exe`). 
Ngày lập: 25/12/2026. Trạng thái: xong giai đoạn 0 tới 6 (bản 0.8.0), chờ giai đoạn 7 trên máy của chủ dự án.

- **Phần A** viết cho chủ dự án, đọc khoảng 3 phút.
- **Phần B** là chỉ dẫn cho AI viết code. AI không cần biết gì ngoài file này và các repo được nêu.

Ký hiệu: **[YC]** chủ dự án yêu cầu. **[ĐX]** đề xuất, chủ dự án đổi được. **[CKT]** chưa kiểm tra trên Windows thật, AI phải thử ở giai đoạn 0 trước khi dựa vào.

---

# PHẦN A. DÀNH CHO CHỦ DỰ ÁN

## A1. App này làm gì

Một cửa sổ quản lý file nhẹ, có tab, mở nhanh, chạy **bên cạnh** File Explorer của Windows. Explorer vẫn còn nguyên. App hỏng thì tắt đi, máy vẫn dùng bình thường.

App học cách làm của WinRust, phần `rust-explorer`. WinRust có hai dạng: một dạng thay luôn màn hình nền của Windows, một dạng chỉ là app quản lý file riêng. Kế hoạch này theo dạng thứ hai, vì dạng thứ nhất hỏng có thể làm mất màn hình nền và thanh taskbar.

## A2. Bản đầu (1.0) có gì

- **Xem:** danh sách file có tên, ngày, loại, cỡ; cột bên trái có thư mục ghim, Desktop, Tài liệu, Tải về và các ổ đĩa.
- **Tab:** nhiều thư mục trong một cửa sổ, đóng app rồi mở lại vẫn còn.
- **Lọc nhanh:** gõ `hoa don` là ra `Hóa đơn` trong thư mục đang xem.
- **Việc thường ngày:** mở, tạo thư mục, đổi tên, chép, cắt, dán, xóa. Dán qua lại được với Explorer.
- **ZIP:** nén và giải nén, có kiểm tra file nén không hỏng.
- **Hoàn tác:** Ctrl+Z cho đổi tên, chép, chuyển, xóa vào Thùng rác.
- **Nhật ký:** xem lại đã chép, chuyển, xóa gì, từ đâu tới đâu.

Chưa có ở bản đầu: kéo thả, hình thu nhỏ của ảnh, menu chuột phải đầy đủ của Windows, đổi tên hàng loạt. Các mục này làm sau 1.0 (phần B9).

## A3. App tránh làm mất file như thế nào

Đây là phần quan trọng nhất của kế hoạch.

1. Phím Delete chỉ đưa file vào **Thùng rác**. Xóa hẳn phải bấm Shift+Delete và xác nhận.
2. **Không bao giờ tự ghi đè.** Trùng tên thì app hỏi, và lựa chọn sẵn là giữ cả hai.
3. Việc chép, chuyển, xóa giao cho **bộ máy có sẵn của Windows**, là thứ Explorer đang dùng. App không tự viết phần xóa file của bạn.
4. Từ bản 0.4 tới trước 1.0, app chạy ở **chế độ thử**: chỉ sửa được file trong một thư mục bạn chọn. Chỗ khác chỉ xem.
5. Các bản 0.2 và 0.3 **chỉ xem**, không có nút nào sửa được file.

Dù vậy, trước lần đầu dùng với file thật, hãy có một bản sao lưu ở ổ khác.

## A4. Việc này lớn cỡ nào

**Lớn.** Đây là app cỡ QCuninstall, lớn hơn QCphoto rõ rệt.

| Dự án | Số dòng code Rust |
|---|---|
| QCphoto | khoảng 7.900 (đếm ngày 25/12/2026) |
| QCuninstall | khoảng 17.600 |
| QCsearch | khoảng 24.400 |
| Phần quản lý file của WinRust | khoảng 34.000, gồm cả phần màn hình nền |
| **QCfile bản 1.0** | **10.000 đến 14.000, là ước lượng** |

Chia thành 8 giai đoạn, mỗi giai đoạn một bản chạy thử được. Dừng ở giai đoạn 2 vẫn có một app xem file dùng được.

## A5. Những điều chủ dự án quyết

Không trả lời thì AI làm theo cột đề xuất, trừ dòng 1 phải xong trước khi bắt đầu.

| # | Việc | Đề xuất | Vì sao |
|---|---|---|---|
| 1 | **Build ở đâu.** **Đã chốt 25/12/2026: repo public.** | Repo public, build miễn phí | App này cần chạy bài thử chống mất file sau mỗi lần sửa. Không build trên máy yếu |
| 2 | **Dạng app** | Chạy cạnh Explorer | Hỏng thì không ảnh hưởng Windows |
| 3 | **Phím Delete** | Vào Thùng rác | Ở QCuninstall bạn chọn xóa hẳn. App này đụng vào file cá nhân nên cần đường lùi |
| 4 | **Tên app** | QCfile | Cùng kiểu tên với các app kia |
| 5 | **Làm gì trước sau 1.0** | Kéo thả, rồi hình thu nhỏ | Hai thứ thiếu dễ thấy nhất |
| 6 | **Lên 1.0** | Bạn tự nói khi nào | Quy tắc phát hành của bạn: số lớn chỉ tăng khi bạn yêu cầu |

## A6. Cách bắt đầu

1. Xử lý dòng 1 ở bảng trên.
2. Mở phiên Claude Code mới, đính kèm file này và gửi câu lệnh ở phần B12.
3. Sau mỗi giai đoạn, tải bản trên Releases về và làm phần **chủ dự án thử** của giai đoạn đó.
4. Ổn thì gửi: `Làm giai đoạn tiếp theo`.

---

# PHẦN B. DÀNH CHO AI VIẾT CODE

## B1. Luật

1. Người dùng không biết lập trình. Giao diện, CHANGELOG và trả lời bằng tiếng Việt, ngắn, từng bước.
2. Thứ tự ưu tiên: **không mất file**, rồi phản hồi nhanh, rồi nhẹ, rồi nhiều tính năng.
3. Mỗi phiên làm một giai đoạn ở B9. Đạt hết tiêu chí mới sang giai đoạn sau. Không làm trước việc của giai đoạn sau.
4. Đặt file này ở gốc repo với tên `PLAN.md`. Mỗi phiên đọc B1, B5 và giai đoạn đang làm; phần khác đọc khi cần.
5. **Mọi thao tác thay đổi ổ đĩa của người dùng đi qua module `ops`.** Có một bài test quét mã nguồn và báo lỗi nếu nơi khác gọi API ghi, đổi tên hay xóa (B5.1).
6. **Không chạy thao tác ghi, chuyển, xóa trên file thật của người dùng khi phát triển.** Chỉ chạy trong thư mục tạm do test tự tạo, hoặc trên máy ảo GitHub.
7. Không đoán API. Tra Microsoft Learn và docs.rs. Mục **[CKT]** phải có bài thử chạy thật trước khi dựa vào; không thử được thì báo, không bật tính năng.
8. Không `unwrap()` hay `expect()` trên dữ liệu đọc từ hệ thống. Mỗi khối `unsafe` có `// SAFETY:`. Handle và đối tượng COM tự đóng.
9. Không thêm thư viện ngoài B3 nếu chưa nêu lý do, cỡ tăng thêm và được đồng ý.
10. Không báo "xong" khi chưa có kết quả kiểm tra. Nói rõ phần chưa thử trên Windows 10 thật.
11. Không báo số tốc độ hay RAM khi chưa đo; ghi kèm máy đo và số file.
12. Phát hành theo `CLAUDE.md` của chủ dự án (B10).

## B2. Phạm vi

### Bản 1.0
Các mục ở A2. Chi tiết ở B4 tới B8.

### Để sau, theo thứ tự đề xuất
Kéo thả · hình thu nhỏ và xem dạng biểu tượng · menu chuột phải của Windows · đổi tên hàng loạt có xem trước · tìm trong thư mục con qua QCsearch · mở thư mục bằng QCfile khi app khác yêu cầu · chép có đối chiếu nội dung từng file · cỡ thư mục · hai khung song song · xem bên trong ZIP, đọc 7z.

### Không làm

| Bỏ | Vì sao |
|---|---|
| Thay Explorer, vẽ màn hình nền, hình nền | Lỗi là mất màn hình nền. Ở WinRust riêng nhóm này khoảng 3.800 dòng |
| Tìm file cả máy | QCsearch đã làm |
| Xem thư mục nào chiếm chỗ, tìm file trùng, file lớn, file cũ, dọn rác | QCuninstall đã làm |
| Xem và sửa ảnh | QCphoto đã làm. Bấm đúp ảnh thì mở app mặc định |
| Gửi file sang máy khác | Dự án QCtransfer |
| Tự phân loại file bằng AI hay theo luật | "Smart File Manager" từng là ý tưởng của chủ dự án nhưng chưa có mô tả. Tự di chuyển file là rủi ro cao; muốn làm thì lập kế hoạch riêng |
| Điện thoại cắm USB, kết nối ổ mạng, đám mây | Mỗi thứ là một bộ lỗi riêng. Vẫn xem được thư mục OneDrive nằm trên máy |
| Nhiều ngôn ngữ, nhiều giao diện màu | Chỉ một người dùng |

## B3. Công nghệ

| Hạng mục | Chọn | Lý do |
|---|---|---|
| Giao diện | Win32 thuần, control có sẵn (ListView ảo, TreeView, Tab) | Giống QCuninstall; không kéo theo trình duyệt |
| Gọi Windows | crate `windows`, bản đang dùng ở QCuninstall là 0.101 | Cần COM: `IFileOperation`, `IShellItem` |
| ZIP | crate `zip`, tắt default features, chỉ bật deflate | Bản mới nhất thấy ngày 25/12/2026 là 9.10.1, cần Rust 1.89 trở lên. **Không dùng hàm `extract()` có sẵn**, xem B7 |
| Bỏ dấu tiếng Việt | crate `unicode-normalization` + hàm `fold` của QCsearch | Đã chạy ở QCsearch |
| Biểu tượng, manifest | `embed-resource` | Như QCsearch |
| Cấu hình, nhật ký | File văn bản UTF-8 | Không cần cơ sở dữ liệu |

Loại Tauri và SQLite dù từng có trong ý tưởng OfficeKit: Tauri kéo theo WebView2, tốn RAM trên máy yếu; lượng dữ liệu cần lưu quá nhỏ để dùng SQLite.

- **Máy đích:** Windows 10 LTSC 21H2, 64-bit, máy yếu 2 nhân. Chưa biết ổ là HDD hay SSD, nên coi như HDD.
- **Quyền:** `asInvoker`, không chạy quyền admin. Khi đích cần quyền cao hơn, để Windows tự hỏi.
- **Manifest:** `longPathAware`, DPI PerMonitorV2, Common Controls v6.
- **Build:** `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`, `+crt-static`. Một exe portable.
- **Cấu trúc repo:** một crate gồm `lib` và một `bin`. Version nằm trong `Cargo.toml` ở gốc để khớp `phat-hanh.yml`. Không để file `bin` phụ, vì workflow chép mọi `target/release/*.exe` lên Releases.

### Chỉ tiêu [ĐX]
Là mục tiêu phải đo, chưa phải kết quả.

| Chỉ số | Mục tiêu |
|---|---|
| Mở cửa sổ tới khi thấy danh sách | ≤ 0,5 giây |
| Mở thư mục 20.000 file | ≤ 1 giây, cửa sổ không đứng |
| Mỗi phím gõ khi lọc 20.000 dòng | ≤ 50 ms |
| RAM khi rảnh, 3 tab (private bytes) | ≤ 30 MB |
| CPU khi rảnh | 0%, không có vòng lặp thăm dò |
| Cỡ exe | ≤ 3 MB |

Để so sánh: WinRust ghi mở cửa sổ thư mục 60 ms, exe khoảng 1,3 MB, và đọc thư mục 20.000 file mất 0,1 tới 0,8 giây. Đó là số của họ trên máy họ.

## B4. Kiến trúc và màn hình

### Module

```
src/
  main.rs         khởi động, một cửa sổ duy nhất
  model/          thuần Rust, test được trên Linux: dòng, sắp xếp, lọc, tab,
                  lịch sử lùi/tiến, tên trống "(2)", kế hoạch thao tác
  list/           đọc thư mục, theo dõi thay đổi
  ops/            NƠI DUY NHẤT được thay đổi ổ đĩa
    gate.rs         vùng cấm, chế độ thử
    engine.rs       IFileOperation và bộ nhận kết quả
    conflict.rs     xử lý trùng tên
    undo.rs         hoàn tác, làm lại
    journal.rs      nhật ký
    zip.rs          nén, giải nén
  ui/             cửa sổ, danh sách, cột trái, thanh địa chỉ, hộp thoại
  win/            bọc API Windows: biểu tượng, thư mục đặc biệt, clipboard
tests/            quét mã cấm, bài thử không mất file
scripts/          tạo dữ liệu nháp, lập bảng kiểm, đo
```

Mỗi file tối đa khoảng 400 dòng. `main.rs` của QCphoto dài 5.453 dòng, rất khó sửa; tránh lặp lại.

### Luồng
- **Giao diện:** không bao giờ đọc ổ đĩa quá vài mili giây.
- **Đọc thư mục:** luồng riêng, mỗi lượt có số thứ tự; kết quả của lượt cũ bị bỏ. WinRust chờ tối đa 60 ms: đọc xong thì hiện ngay, chưa xong thì giữ thư mục cũ trên màn hình cho tới khi có dòng mới. Làm theo cách này để không nháy.
- **Biểu tượng:** hiện biểu tượng chung theo đuôi file trước, luồng riêng thay biểu tượng thật sau.
- **Thao tác file:** một luồng COM (STA) có vòng nhận tin riêng, **mỗi lúc một việc**, việc sau xếp hàng.

### Màn hình
```
+--------------------------------------------------------------+
| [Tài liệu x] [Tải về x] [+]                                   |
| <  >  ^   D: > Kho > 2026 > Phiếu nhập          [ Lọc...    ] |
+--------------+-----------------------------------------------+
| GHIM         | Tên                 Ngày sửa     Loại    Cỡ    |
|  Kho 2026    | Tháng 11            02/12/2026   Thư mục       |
| THƯ MỤC      | Tháng 12            24/12/2026   Thư mục       |
|  Desktop     | Hóa đơn 118.pdf     20/12/2026   PDF     1,2 MB|
|  Tài liệu    |                                               |
|  Tải về      |                                               |
| Ổ ĐĨA        |                                               |
|  C: còn 41 GB|                                               |
|  D: còn 120 GB                                               |
+--------------+-----------------------------------------------+
| 3 mục, đang chọn 1 (1,2 MB)          Vừa chuyển 2 file. Ctrl+Z|
+--------------------------------------------------------------+
```
Khi ở chế độ thử, có dải vàng: `Chế độ thử: chỉ sửa được trong D:\Thu`.

### Phím
Enter mở · Backspace hoặc Alt+↑ lên một cấp · Alt+← → lùi, tiến · Ctrl+T, Ctrl+W mở, đóng tab · Ctrl+L thanh địa chỉ · Ctrl+F lọc · Ctrl+H hiện file ẩn · F2 đổi tên · Ctrl+Shift+N thư mục mới · Ctrl+C, X, V · Delete vào Thùng rác · Shift+Delete xóa hẳn · Ctrl+Z, Ctrl+Y hoàn tác, làm lại · F5 đọc lại.

### Đọc danh sách
- `FindFirstFileExW` với `FindExInfoBasic` và `FIND_FIRST_EX_LARGE_FETCH`, lấy cỡ và ngày ngay từ kết quả, không mở từng file. Có sẵn ở `qcuninstall/src/scan/mod.rs::visit`.
- **Phải sửa một điểm khi lấy lại hàm đó:** nó đổi ký tự hỏng trong tên thành ký tự thay thế. App này phải giữ tên gốc (`OsString`), nếu không thao tác có thể trúng nhầm file.
- Đường dẫn dạng `\\?\` cho thư mục sâu hơn 260 ký tự.
- Không đi xuyên junction và symlink. Hiện chúng kèm dấu liên kết.
- File chỉ có trên đám mây (OneDrive): không mở nội dung, không tính mã kiểm tra, để Windows khỏi tải về.
- Sắp xếp theo thứ tự số tự nhiên: `2` đứng trước `10`.
- Luôn hiện đuôi file, để thấy `hoadon.pdf.exe`.
- **Tự cập nhật:** `ReadDirectoryChangesW`, dừng 200 ms rồi mới đọc lại. Theo tài liệu Microsoft, khi bộ đệm tràn thì hàm vẫn báo thành công nhưng trả về 0 byte, hoặc báo `ERROR_NOTIFY_ENUM_DIR`; cả hai trường hợp phải đọc lại cả thư mục. Ổ không hỗ trợ thì chỉ dùng F5. Handle theo dõi không được cản việc đổi tên thư mục hay rút USB.

## B5. Không làm mất file

### B5.1 Bảy quy tắc cứng

1. **Một cửa.** Chỉ `src/ops` được gọi API ghi, đổi tên, xóa. Lấy lại `qcuninstall/tests/delete_guard.rs`, đổi danh sách cho hợp. Ghi file cấu hình là ngoại lệ, liệt kê đích danh.
2. **App không tự xóa file của người dùng.** Chép, chuyển, xóa, đổi tên giao cho `IFileOperation`. App chỉ được xóa thứ chính nó vừa tạo trong cùng thao tác (file tạm của ZIP), tạo bằng `create_new`, có tên ngẫu nhiên.
3. **Không ghi đè im lặng.** Luôn bật `FOF_RENAMEONCOLLISION` và `FOFX_PRESERVEFILEEXTENSIONS`: file xuất hiện muộn sau lúc kiểm tra thì thành tên mới, không bị đè. Không dùng `FOF_NOCONFIRMATION` cho chép và chuyển.
4. **Xóa là vào Thùng rác.** Bật `FOFX_RECYCLEONDELETE`. Trong `PreDeleteItem`, nếu cờ thiếu `TSF_DELETE_RECYCLE_IF_POSSIBLE` thì Windows sắp xóa hẳn: trả lỗi để dừng, rồi hỏi người dùng. Sau khi xóa, `psiNewlyCreated` của `PostDeleteItem` rỗng nghĩa là file đã mất hẳn: báo và không ghi vào hoàn tác. **[CKT]** trên USB và ổ mạng.
5. **Chốt đường dẫn, không chốt số dòng.** Lúc bấm phím, chép danh sách đường dẫn đầy đủ kèm mã file, cỡ, ngày sửa. Danh sách tự cập nhật sau đó không được làm đổi mục bị xóa. Mục bị bộ lọc ẩn thì tự bỏ chọn.
6. **Kiểm tra lại ngay trước khi làm.** Mục đã đổi so với lúc chọn (xóa hẳn, hoàn tác) thì bỏ qua và báo.
7. **Ghi nhật ký trước khi làm**, ghi kết quả từng mục sau khi làm.

### B5.2 Vùng cấm
Từ chối xóa, chuyển, đổi tên: gốc ổ đĩa; `Windows`, `Program Files`, `ProgramData`, `Users`; thư mục hồ sơ; chính các thư mục Desktop, Documents, Downloads, Pictures, Music, Videos, AppData; `System Volume Information`, `$Recycle.Bin`, `pagefile.sys`; thư mục chứa QCfile và dữ liệu của nó; và mọi thư mục **chứa** một trong các mục trên.

So theo từng phần của đường dẫn thật, không so chuỗi (`C:\Windows2` khác `C:\Windows`). Dùng `Parts` và `check_path` trong `qcuninstall/src/delete/rules.rs` làm nền. **Đừng lấy nguyên:** luật bên đó còn cấm toàn bộ OneDrive, trong khi ở app này người dùng phải sửa được file OneDrive. File bên trong Desktop, Documents cũng phải sửa được.

### B5.3 Chế độ thử
- Người dùng chọn một thư mục được phép sửa. `gate.rs` từ chối mọi thao tác ghi ngoài đó.
- Chép **từ ngoài vào** vùng thử: được, vì nguồn không đổi. Chuyển từ ngoài vào: không được, vì nguồn bị xóa.
- Đường dẫn thật phải nằm trong vùng thử; junction trỏ ra ngoài bị từ chối.
- Từ 0.4 tới 0.x luôn bật khi mở lần đầu, chưa chọn thư mục thì chưa sửa được gì. Từ 1.0 tắt sẵn, bật lại được trong Cài đặt.
- Bản debug và test: vùng thử là thư mục tạm, không tắt được.

### B5.4 Rủi ro và cách chặn

| Rủi ro | Cách chặn |
|---|---|
| Danh sách tự đổi đúng lúc bấm Delete | Quy tắc 5 |
| Chép đè bản mới bằng bản cũ | Quy tắc 3; hộp hỏi ghi rõ cỡ và ngày của hai bản, đánh dấu bản mới hơn |
| Rút USB, mất điện, hết chỗ khi đang chuyển | Kiểm tra chỗ trống trước. Nguồn chỉ bị Windows xóa sau khi chép xong từng mục. Lần mở sau, nhật ký có việc chưa xong thì app báo và cho mở cả hai thư mục |
| Xóa file trên USB: có thể không có Thùng rác | Quy tắc 4 |
| Chuyển thư mục vào trong chính nó | So đường dẫn thật, kể cả qua junction và khác chữ hoa thường |
| Junction trỏ sang thư mục khác | Khi xóa, chỉ xóa liên kết. Có bài thử riêng |
| Tên kết thúc bằng dấu chấm hoặc dấu cách, tên `nul`, `con` | Windows tự bỏ dấu chấm cuối: lệnh xóa `foo.` có thể xóa `foo`. WinRust đã gặp lỗi này và viết riêng `exact.rs`. Bản 1.0: hiện các mục này nhưng **từ chối** thao tác và nói lý do |
| Đường dẫn dài hơn 260 ký tự: xem được nhưng `IFileOperation` nhận được (B15) | Đọc danh sách bằng `\\?\`, nhưng đưa cho `IFileOperation` đường dẫn thường: nó từ chối dạng `\\?\` và từ chối dấu `/` |
| Hoàn tác ghi đè lên file mới | Hoàn tác không bao giờ thay file đang có |
| Hai tên giống hệt mắt nhìn (chữ dựng sẵn và chữ tổ hợp, thường gặp ở file từ máy Mac) | Coi là hai file khác nhau; chỉ gộp khi lọc |
| Đổi nhầm đuôi file | F2 chỉ bôi đen phần tên; đổi đuôi thì hỏi |
| App tắt giữa chừng | Việc của Windows đã xong mục nào giữ mục đó; nhật ký cho biết dừng ở đâu |
| Phần mềm khác cài thêm vào Windows làm app sập | Menu chuột phải của Windows chạy ở tiến trình riêng (từ 1.3) |

## B6. Từng thao tác

### Chép và chuyển
1. Đọc clipboard định dạng `CF_HDROP` và `Preferred DropEffect`, để cắt dán hai chiều với Explorer.
2. Kiểm tra: `gate`, đích không nằm trong nguồn, chỗ trống, ổ FAT32 với file từ 4 GB.
3. Tìm mục trùng tên ở cấp trên cùng, hỏi bằng hộp của app:
   - **File trùng:** Giữ cả hai (chọn sẵn) · Bỏ qua · Thay thế. Có ô "Áp dụng cho các file còn lại".
   - **Thư mục trùng:** Giữ cả hai (chọn sẵn) · Bỏ qua · Gộp.
4. **Thay thế** theo thứ tự này để lúc nào cũng còn một bản: chép bản mới vào cùng thư mục với tên tạm, đưa bản cũ vào Thùng rác, đổi tên bản mới. Nơi không có Thùng rác thì nói rõ bản cũ sẽ mất hẳn và hỏi lại.
5. **Gộp:** 1.0 giao cho hộp hỏi của Windows. Ghi rõ trong hộp: file bị thay khi gộp không lấy lại được. Việc gộp không hoàn tác được. Riêng thao tác này bỏ `FOF_RENAMEONCOLLISION` để Windows hỏi từng file.
6. Dán vào chính thư mục nguồn: tạo `tên (2).ext`. App tự chọn tên này và truyền cho Windows; để Windows tự đặt thì thành `tên - Copy.ext`.
7. Bộ nhận kết quả (`IFileOperationProgressSink`) ghi tên thật của từng mục vừa tạo. Chép, hoặc chuyển sang ổ khác: báo từng file con. Chuyển cùng ổ, xóa: chỉ báo mục trên cùng (B15). `PerformOperations` trả thành công cả khi hết chỗ giữa chừng, nên phải xem `GetAnyOperationsAborted` và mã của từng mục; mã thành công có thể khác 0.
8. Chuyển xong mới xóa clipboard, và chỉ khi clipboard chưa đổi.
9. Đóng cửa sổ khi đang làm: ẩn cửa sổ, làm xong mới thoát.

Bản 1.0 dùng hộp tiến độ của Windows, có sẵn Tạm dừng và Hủy.

**Vì sao không làm bộ chép riêng như WinRust.** WinRust tự chép bằng nhiều luồng và ghi nhanh gấp 7 lần Windows với 5.000 file nhỏ (16,3 còn 2,3 giây), nhưng ngang nhau với một file 1 GB. Số đó đo một lần, dữ liệu đang nằm sẵn trong RAM. Trên ổ HDD, hoặc khi nguồn và đích cùng một ổ, chính bộ chép của họ cũng chỉ chạy một luồng. Phần này của họ khoảng 2.100 dòng và phải tự lo việc xóa nguồn. Lợi chưa chắc trên máy đích, rủi ro thì chắc. Chỉ xem lại sau 1.0, khi có số đo trên máy thật.

### Xóa
- Delete: vào Thùng rác, theo cài đặt hỏi hay không hỏi của Windows.
- Shift+Delete: hộp xác nhận ghi số file, tổng cỡ, 5 tên đầu; nút sẵn là **Không**. Từ 100 file trở lên phải tích thêm ô xác nhận.
- File đang mở: báo tên app đang giữ (Restart Manager), cho Thử lại hoặc Bỏ qua. Không tự tắt app của người dùng.

### Đổi tên, tạo mới
Kiểm tra ký tự cấm và tên dành riêng ngay khi gõ. Tên đã có thì báo tại chỗ, không tự đổi. Cho phép đổi chỉ chữ hoa thường. Thư mục mới lấy tên trống tiếp theo.

### Hoàn tác
Giữ 64 thao tác gần nhất trong phiên, mất khi đóng app, như WinRust. Mỗi thao tác lưu tên **thật** do Windows trả về.

| Đã làm | Ctrl+Z làm gì | Không làm khi |
|---|---|---|
| Đổi tên | Đổi lại tên cũ | Tên cũ đã có file khác |
| Tạo mới | Đưa vào Thùng rác | Thư mục đã có đồ bên trong, file đã bị sửa |
| Chép | Đưa bản chép vào Thùng rác | Bản chép đã bị sửa, hoặc thư mục có thêm file lạ. WinRust không kiểm tra điểm này |
| Chuyển | Chuyển về chỗ cũ | Chỗ cũ đã có file cùng tên |
| Xóa vào Thùng rác | Lấy lại; tên bị chiếm thì thành `tên (2)` | Đã dọn Thùng rác |
| Xóa hẳn, gộp thư mục | Không hoàn tác được | Báo ngay lúc làm; các thao tác cũ hơn cũng ngừng hoàn tác |

Hỏng giữa chừng: giữ phần chưa hoàn tác trong danh sách, báo mục nào lỗi.

Lấy lại từ Thùng rác: ưu tiên chuyển `IShellItem` mà `PostDeleteItem` trả về bằng `IFileOperation` (đã thử được, B15). Không được thì đọc cặp file `$I`, `$R` và đổi tên không ghi đè, như `recycle/mod.rs` của WinRust.

### Nhật ký
`%LOCALAPPDATA%\QCfile\nhat-ky\2026-12.tsv`: giờ, việc, nguồn, đích, kết quả. Ghi "bắt đầu" và đẩy xuống ổ trước khi làm. Giữ 90 ngày, có nút xóa. Không gửi đi đâu. Nhật ký chứa tên file cá nhân: không đưa vào repo, không kèm vào báo lỗi khi chưa hỏi.

## B7. ZIP

### Nén
1. Ghi vào file tạm cùng thư mục đích. Không đi vào junction, bỏ qua chính file tạm.
2. Bật ZIP64 cho file từ 4 GB, tên ghi UTF-8, giữ ngày sửa.
3. File nào không đọc được: dừng, xóa file tạm, báo tên. Không tạo ZIP thiếu mà báo thành công.
4. Nén xong **mở lại và đọc hết để kiểm tra CRC**, đúng mới đổi sang tên thật (tên trống, không ghi đè).
5. Không bao giờ xóa file gốc sau khi nén.

### Giải nén
Tài liệu của crate `zip` nói `extract()` **ghi đè file đã có** và lỗi giữa chừng thì để lại file dở. Vì vậy tự duyệt từng mục:

1. Luôn giải nén vào **thư mục mới** mang tên file ZIP. Làm trong thư mục tạm trước, xong mới đổi tên.
2. Tổng cỡ khai báo phải nhỏ hơn chỗ trống. Khi ghi, dừng nếu một mục vượt cỡ đã khai (chống file bẫy).
3. Từ chối cả file ZIP nếu có tên chứa `..`, đường dẫn tuyệt đối, dấu `:`, tên dành riêng, hoặc mục là symlink.
4. Hai tên chỉ khác chữ hoa thường: mục sau thành `(2)`. Mọi file tạo bằng `create_new`.
5. Kiểm tra CRC và cỡ từng mục. Sai thì dừng, xóa thư mục tạm, báo tên.
6. Tên không phải UTF-8: thử bảng mã của máy, rồi CP437. Cho xem trước vài tên nếu phải đoán.
7. ZIP tải từ mạng có dấu `Zone.Identifier`: chép dấu này sang file giải nén, để Windows vẫn cảnh báo khi mở file chạy.
8. ZIP có mật khẩu: 1.0 báo chưa hỗ trợ.

WinRust tự viết toàn bộ bộ ZIP (khoảng 1.800 dòng) để nén bằng nhiều nhân. Máy đích có 2 nhân, nên dùng crate có sẵn và đỡ phải tự bảo đảm một bộ nén.

## B8. Kiểm thử

### Bài thử quan trọng nhất: không mất nội dung nào
1. Tạo cây thư mục nháp, lập **bảng kiểm**: đường dẫn, cỡ, SHA-256 của mọi file.
2. Chạy một chuỗi thao tác ngẫu nhiên có số khởi đầu cố định: chép, chuyển, đổi tên, xóa vào Thùng rác, hoàn tác, làm lại, hủy giữa chừng.
3. **Điều phải đúng:** mọi nội dung có trước đó vẫn còn ít nhất một bản ở nguồn, đích hoặc Thùng rác. Chỉ Shift+Delete, bản bị thay khi gộp và "Thay thế" ở nơi không có Thùng rác được làm mất nội dung, và phải đúng mục đã chọn.
4. Hoàn tác hết thì bảng kiểm phải giống ban đầu.
5. Chạy ít nhất 500 chuỗi trên GitHub mỗi lần sửa `ops`. Lỗi thì in số khởi đầu để chạy lại.

Bảng kiểm do script PowerShell riêng lập (`Get-FileHash`), không dùng code của app, để app sai thì vẫn phát hiện được.

### Dữ liệu nháp (`scripts/tao-du-lieu-nhap.ps1`)
Tên tiếng Việt dạng dựng sẵn và tổ hợp; emoji; đường dẫn dài hơn 260 ký tự; tên kết thúc bằng dấu chấm; file 0 byte, chỉ đọc, ẩn, đang bị khóa; file 5 GB kiểu thưa; hai tên khác chữ hoa thường; junction trỏ lên thư mục cha; junction trỏ ra ngoài vùng nháp, nơi có một file canh phải còn nguyên; thư mục 20.000 file. Script chỉ ghi vào thư mục tạm mới tạo và từ chối thư mục đã có đồ.

### Tình huống bắt buộc
- Chuyển sang ổ khác: tạo ổ ảo VHDX trên máy ảo GitHub. Thêm một ổ ảo nhỏ để thử **hết chỗ giữa chừng**, và tháo ổ ảo khi đang chép để giả rút USB.
- File mới xuất hiện ở đích đúng lúc đang chép: không bị đè.
- Danh sách đổi giữa lúc chọn và lúc xóa.
- Từng dòng trong bảng hoàn tác, gồm cả cột "Không làm khi".
- ZIP: nén bằng app rồi giải bằng `Expand-Archive`, và ngược lại; ZIP có `..`; ZIP hỏng; ZIP khai cỡ giả.
- Tắt ngang app khi đang chép, mở lại phải thấy thông báo việc chưa xong.

Máy ảo `windows-latest` là Windows Server, không phải Windows 10 LTSC. Qua hết trên đó chưa có nghĩa là đúng trên máy chủ dự án, nên giai đoạn 7 là bắt buộc.

### Cách chủ dự án tự thử an toàn
1. Tạo thư mục `C:\Thu-QCfile`.
2. **Chép** vào đó vài chục file thật bằng Explorer. Bản gốc vẫn ở chỗ cũ.
3. Mở QCfile, chọn thư mục đó làm thư mục thử.
4. Nếu thử với USB, dùng USB trống hoặc đã sao lưu.
5. Thử xong thì xóa thư mục đó bằng Explorer.

## B9. Thứ tự làm

Mỗi giai đoạn kết thúc bằng một bản trên Releases và phần báo cáo: đã thử gì, chưa thử gì.

| GĐ | Bản | Làm gì | AI phải chứng minh | chủ dự án thử |
|---|---|---|---|---|
| 0 | 0.1.0 | Repo, CI, cửa sổ trống. **Thử mọi mục [CKT] về `IFileOperation`**: Thùng rác, bộ nhận kết quả, lấy lại file, đường dẫn dài, ổ ảo | Bảng kết quả từng mục [CKT]. Mục nào sai thì sửa kế hoạch và hỏi trước khi đi tiếp | Mở app, thấy cửa sổ, đóng được |
| 1 | 0.2.0 | Xem: danh sách, cột trái, thanh địa chỉ, sắp xếp, lùi tiến, mở file. **Chỉ đọc** | Số file, cỡ, ngày khớp PowerShell trên dữ liệu nháp; đạt chỉ tiêu 20.000 file | Mở các thư mục hay dùng, so với Explorer |
| 2 | 0.3.0 | Tab, ghim, lọc không dấu, tự cập nhật, nhớ cài đặt, Chép đường dẫn, Mở bằng, Thuộc tính. **Chỉ đọc** | CPU rảnh 0%; đổi tên thư mục đang xem từ Explorer được; rút USB được | Dùng thay Explorer để xem trong vài ngày |
| 3 | 0.4.0 | `ops`, vùng cấm, chế độ thử, nhật ký; tạo mới, đổi tên, xóa vào Thùng rác, Shift+Delete, hoàn tác các việc này | Bài quét mã cấm; bài thử vùng cấm; bài không mất file cho nhóm này | Trong thư mục thử: đổi tên, xóa, Ctrl+Z |
| 4 | 0.5.0 | Chép, cắt, dán, trùng tên, thay thế, gộp, hoàn tác chép và chuyển, xếp hàng | 500 chuỗi ngẫu nhiên không mất nội dung; hết chỗ; tháo ổ giữa chừng | Chép qua lại với Explorer; thử trùng tên cả ba lựa chọn |
| 5 | 0.6.0 | ZIP | Mọi tình huống ZIP ở B8 | Nén một thư mục, gửi máy khác, giải nén |
| 6 | 0.7.0 | Rà lỗi: đọc lại toàn bộ `ops` tìm đường mất file, đo trên máy yếu, sửa chữ và giao diện | Danh sách lỗi đã tìm và sửa; bảng đo so với chỉ tiêu | Không cần |
| 7 | 0.8.0 | Chạy trên máy chủ dự án, Windows 10 LTSC, chế độ thử vẫn bật | Bộ thử tự động chạy trên máy đó trong thư mục tạm, sau khi chủ dự án đồng ý | Dùng một tuần trong thư mục thử, rồi quyết định lên 1.0 |

Giai đoạn 3 và 4 rủi ro nhất. Đừng gộp chúng cho nhanh.

Sau 1.0, mỗi tính năng là một bản vừa: 1.1 kéo thả (thả nhầm là nguyên nhân mất dấu file, nên báo rõ đã chuyển đi đâu và cho Ctrl+Z); 1.2 hình thu nhỏ, lấy từ Windows bằng `IShellItemImageFactory`; 1.3 menu chuột phải của Windows, chạy ở tiến trình riêng nếu được; 1.4 đổi tên hàng loạt.

## B10. Phát hành

- Theo đúng `CLAUDE.md` và `phat-hanh.yml` trong bộ "quy trình phát hành" của chủ dự án. chủ dự án đính kèm bộ đó khi bắt đầu; chưa có thì hỏi.
- `phat-hanh.yml` chỉ chạy test khi có tag. Thêm một `ci.yml` chạy khi có pull request và khi đẩy lên `main`: `cargo fmt --check`, `clippy -D warnings`, `cargo test`. Xem mẫu ở `qcuninstall/.github/workflows/ci.yml`.
- Quy tắc của chủ dự án là không build trên máy, để GitHub build. Vì vậy dòng 1 ở A5 phải xong trước.
- Repo private tính phí theo phút, Windows đắt hơn Linux. Phần `model/` là Rust thuần, chạy test trên Linux; chỉ phần Windows chạy trên `windows-latest`.
- 1.0.0 chỉ phát hành khi chủ dự án yêu cầu.

## B11. Dùng lại và giấy phép

### Từ các app của chủ dự án

| Lấy | Ở đâu | Ghi chú |
|---|---|---|
| Duyệt thư mục nhanh | `qcuninstall/src/scan/mod.rs` | Sửa để giữ nguyên tên gốc (B4) |
| Vùng cấm | `qcuninstall/src/delete/rules.rs` | Lấy cách so đường dẫn, đổi danh sách (B5.2) |
| Bài quét mã cấm | `qcuninstall/tests/delete_guard.rs` | Đổi thư mục được phép thành `src/ops` |
| Hộp hỏi, biểu tượng | `qcuninstall/src/ui/dialog.rs`, `src/win/icon.rs` | Mới xem danh sách hàm, đọc kỹ trước khi lấy |
| Mẫu CI, script đo và chụp màn hình | `qcuninstall/.github`, `qcuninstall/scripts` | |
| Bỏ dấu tiếng Việt | `qcsearch/crates/qc-core/src/text.rs` | `fold`, xử lý được cả chữ tổ hợp |
| Bộ nhớ đệm có giới hạn | `qcsearch/crates/qc-ui/src/lru.rs` | Cho biểu tượng |
| Tìm thư mục con (sau 1.0) | Dịch vụ QCsearch qua `\\.\pipe\QCsearch`, truy vấn có `path:` | Chỉ hỏi, không sửa QCsearch. Dịch vụ có 4 chỗ nối, nên nối khi cần rồi đóng ngay |

QCphoto ít thứ dùng lại: nó xóa file bằng `SHFileOperationW`, đời cũ hơn `IFileOperation`.

Hai điểm chạm nhau cần biết: nút "mở thư mục chứa file" của QCsearch và QCphoto vẫn mở Explorer. Đổi sang QCfile là việc riêng sau 1.0.

### Từ WinRust
Bản đã đọc: `github.com/HuhDept/WinRust`, commit `f16ca0e`, ngày 25/12/2026.

| Học | File trong `plugins/rust-explorer/src` |
|---|---|
| Đọc thư mục ngoài luồng giao diện, bỏ kết quả cũ | `listing/reader.rs` |
| Hiện biểu tượng chung trước, thật sau | `rowicons.rs` |
| Bộ nhận kết quả khi xóa, lấy đúng mục trong Thùng rác | `sh/mod.rs`, `sh/fileop.rs`, `recycle/mod.rs` |
| Không chuyển vào chính nó, kể cả qua junction | `jobs/walk.rs` |
| Cấu trúc hoàn tác, hoàn tác một phần | `undo/` |
| Chặn tên ZIP thoát ra ngoài | `zipx/read.rs`, hàm `safe_path` |
| Clipboard hai chiều với Explorer | `sh/clip.rs` |
| App nào đang giữ file | `in_use/owners.rs` |

Khác WinRust một cách có chủ ý: có chế độ thử; có nhật ký trên ổ (hoàn tác của họ chỉ ở RAM); "Thay thế" đưa bản cũ vào Thùng rác; hoàn tác chép kiểm tra bản chép đã bị sửa chưa; nén xong đọc lại để kiểm tra; giải nén qua thư mục tạm.

**Giấy phép.** WinRust cho chọn MIT hoặc Apache-2.0.
- Chỉ học ý tưởng và tự viết code: không có nghĩa vụ. **Đề xuất cách này.**
- Chép đoạn code nào thì chọn MIT, và giữ nguyên dòng `Copyright (c) 2026 Lemxy` cùng nội dung giấy phép MIT trong file `THIRD-PARTY.md` và trong repo.
- Repo có thông báo từ chối cho Anthropic dùng mã của họ để huấn luyện AI. Thông báo nói người khác vẫn được dùng theo giấy phép; nó không đổi điều kiện MIT hay Apache.
- Mã lấy từ QCsearch là GPL-2.0-or-later của chính chủ dự án. Nếu sau này công khai QCfile có phần đó, dùng cùng giấy phép là đơn giản nhất.

## B12. Câu lệnh bắt đầu

```
Đọc kỹ file kế hoạch đính kèm. Bạn là người viết code cho dự án này, mình không biết lập trình.
1. Kiểm tra GitHub Actions có chạy được cho repo của mình không. Không chạy được thì dừng và báo.
2. Hỏi mình tên app và repo để private hay public.
3. Tạo repo, đặt file này thành PLAN.md, cài bộ quy trình phát hành mình đính kèm.
4. Làm đúng giai đoạn 0, không làm trước giai đoạn 1.
Xong thì báo: mục [CKT] nào đúng, mục nào sai, và mình cần thử gì.
```

## B13. Những gì kế hoạch này chưa kiểm tra

- Mới đọc code, chưa chạy WinRust, chưa build hay đo gì.
- Phần `rust-explorer` đọc kỹ: chép, chuyển, xóa, hoàn tác, ZIP, đọc thư mục. Phần vẽ giao diện, màn hình nền và nhiều file phụ chỉ xem lướt.
- Các mục [CKT] chưa thử trên Windows 10 LTSC.
- Chưa biết ổ của máy đích là HDD hay SSD.
- Số dòng code của bản 1.0 là ước lượng, có thể lệch nhiều.

## B14. Tài liệu đã dùng

- WinRust: https://github.com/HuhDept/WinRust
- Cờ của `IFileOperation`: https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags
- `PreDeleteItem`: https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperationprogresssink-predeleteitem
- `PostDeleteItem`: https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperationprogresssink-postdeleteitem
- Cờ `TSF_...`: https://learn.microsoft.com/windows/win32/api/shobjidl_core/ne-shobjidl_core-_transfer_source_flags
- `ReadDirectoryChangesW`: https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-readdirectorychangesw
- Crate `zip`: https://docs.rs/zip/latest/zip/read/struct.ZipArchive.html
- Phí GitHub Actions: https://docs.github.com/en/billing/concepts/product-billing/github-actions

## B15. Những điều đã thử trên Windows

Chạy ngày 25/12/2026 trên máy ảo `windows-latest` của GitHub (Windows Server), bằng `tests/ifileoperation.rs`. **Chưa chạy trên Windows 10.** Mỗi lần CI chạy đều thử lại.

| Mục | Kết quả | Ảnh hưởng tới kế hoạch |
|---|---|---|
| Xóa vào Thùng rác, biết file nằm ở đâu trong đó | Đúng, trên C: và trên ổ ảo NTFS, FAT32 | Không |
| Lấy lại từ Thùng rác bằng `IFileOperation`, cả file lẫn thư mục | Đúng, nội dung nguyên vẹn. Tên bị chiếm thì không đè | Không cần đọc file `$I`, `$R` |
| Nhận ra nơi không có Thùng rác | Đúng với đường mạng: cờ thiếu, app dừng được, file còn | **USB thật chưa thử**, để giai đoạn 7 |
| Trùng tên không ghi đè | Đúng, cả file và thư mục | Windows đặt tên `- Copy`; muốn `(2)` thì app tự chọn tên |
| Bộ nhận kết quả báo từng file con | Chỉ khi chép hoặc chuyển sang ổ khác | Nhật ký chuyển cùng ổ và xóa chỉ ghi mục trên cùng |
| Đường dẫn trên 260 ký tự | Chép ra, chép vào, xóa đều được với đường dẫn thường; dạng `\\?\` bị từ chối | Đổi dòng ở B5.4 |
| Tên `foo.` | **Nguy hiểm thật:** lệnh xóa `foo.` xóa mất `foo` vào Thùng rác | Giữ quyết định từ chối các tên này |
| Xóa junction hoặc thư mục chứa junction | File ở thư mục đích còn nguyên | Không |
| Hết chỗ giữa chừng khi chuyển sang ổ khác | File nào cũng còn đủ một bản. Windows vẫn trả "thành công" | Phải xem mã từng mục, xem B6 |
| Thùng rác bị tắt trong cài đặt | Cờ thiếu, app dừng được và hỏi | Không |
| **File hoặc lượt xóa lớn hơn Thùng rác** | **Nguy hiểm thật:** cờ vẫn có, `PreDeleteItem` không nhận ra, Windows xóa hẳn mà không hỏi | App tự so cỡ với `MaxCapacity` trong registry (`volume::bin_size`), cộng dồn cả lượt, rồi hỏi. Ổ chưa có cài đặt thì đoán khoảng 4 tới 5% cỡ ổ |
| Đổi `a.txt` thành `b.pdf` bằng `RenameItem` | Tên mới không tới được; đổi bằng `MoveFileExW` thì đúng | Đổi tên bằng `MoveFileExW` không cờ: không ghi đè, giữ đúng tên |
| Hoàn tác ngay sau khi chép | Đôi khi "thiếu quyền", nhiều khả năng do app khác giữ thư mục trong chốc lát | Tự thử lại vài lần, tối đa khoảng 1,6 giây |

### Số đo
Đo bằng `scripts/bam-thu.ps1` trên máy ảo `windows-latest` của GitHub ngày 25/12/2026, ba lần, bản release. Máy yếu sẽ chậm hơn.

| Chỉ số | Mục tiêu | Đo được |
|---|---|---|
| Mở app tới khi thấy đủ danh sách | ≤ 0,5 giây | 0,08 tới 0,09 giây |
| Mở app vào thư mục 20.000 file | ≤ 1 giây | 0,11 giây |
| Lọc 20.000 dòng, bản debug | ≤ 50 ms | 19 tới 21 ms |
| RAM riêng | ≤ 30 MB (3 tab) | 4,6 MB; 9,7 MB với 20.000 file (1 tab) |
| CPU khi rảnh | 0% | 0 ms trong 2 giây |
| Cỡ exe | ≤ 3 MB | 1,3 MB |

## B16. Khác với kế hoạch và phần chưa làm

- 1.6 thay phần quản lý file của Explorer theo yêu cầu của chủ dự án, chỉ bằng khóa trong `HKCU\Software\Classes` do `cai-dat/Thay Explorer.cmd` ghi. Không đụng lớp `Folder`, để Control Panel, file ZIP và thư viện vẫn ra Explorer. Windows gọi `qcfile.exe --mo`; tiến trình đó (`src/ui/opener.rs`) ghi tên vào `IShellWindows` trong 5 giây để nhận file cần chọn từ `SHOpenFolderAndSelectItems`. `explorer.exe /select,` không đi qua registry nên không chuyển được, trừ khi chặn cả `explorer.exe`, việc đó có thể làm mất taskbar.
- 1.5 thêm bảy tính năng theo yêu cầu của chủ dự án: lưới và hình thu nhỏ, khung xem trước, cây thư mục, This PC và Thùng rác, đổi tên hàng loạt, thêm cột và nhóm, tìm theo nội dung, ngày, cỡ.
  - This PC và Thùng rác là đường dẫn giả `::may-tinh`, `::thung-rac` (`src/model/place.rs`). Lệnh sửa file bị chặn ở hai nơi này; Thùng rác chỉ có khôi phục, xóa hẳn, dọn sạch, đều qua `src/ops/bin.rs` và có nhật ký. Chế độ thử chặn xóa hẳn và dọn sạch.
  - Khôi phục không bao giờ ghi đè. Đổi tên hàng loạt (`src/ops/many.rs`) chỉ dùng tên tạm khi các mục đổi tên vòng quanh cho nhau.
  - Bộ xem trước của phần mềm khác luôn chạy ở tiến trình khác, nhận file qua bộ nhớ nên không khóa file; bộ nào đòi mở file thì QCfile bảo nó nhả ra trước khi sửa file. File có dấu "tải từ mạng" không đưa cho bộ xem trước. File còn trên đám mây thì không mở.
  - Chữ trong PDF và Office đời cũ do bộ lấy chữ có sẵn của Windows đọc (`src/list/filter.rs`), chạy ngay trong app, chỉ khi tìm theo nội dung hoặc xem trước. Máy không có bộ đó thì đếm là file không mở được.
  - Tác giả, kích thước ảnh, độ dài phải mở từng file, nên chỉ đọc khi bật các cột đó.
- 1.4 thêm kéo thả (`src/ui/drag.rs`, `src/ui/drop.rs`, luật chọn chép hay chuyển ở `src/model/drag.rs`). Cả cửa sổ là một nơi nhận. Nhận file từ app khác thì QCfile tự chuyển và luôn trả lời "không" cho việc chuyển, vì trả lời "chuyển" thì app kia tự xóa bản gốc. App không hỗ trợ báo lại sau thì QCfile chép xong mới trả lời, vì có app xóa file tạm ngay khi thả. Kéo ra ngoài thì app nhận tự làm; QCfile không bao giờ xóa bản gốc thay nó.
- 1.3 thêm menu chuột phải của Windows, theo yêu cầu của chủ dự án. Menu chạy ở tiến trình riêng (`src/ui/shell_host.rs`), mỗi lần bấm một tiến trình; quá 5 giây chưa hiện hoặc sập thì dùng menu gọn. Các mục mở, cắt, chép, dán, xóa, đổi tên của Windows bị bỏ và thay bằng lệnh của QCfile. Quy tắc B5.1 số 1 chỉ áp dụng cho QCfile: mục khác do Windows hay phần mềm khác tự làm, không có nhật ký và hoàn tác.
- 1.2 thêm tìm trong thư mục con và cỡ icon, theo yêu cầu của chủ dự án. Kết quả tìm là dòng có tên kèm đường đi từ thư mục đang xem; thao tác vẫn chốt theo đường dẫn đầy đủ. Chọn cả thư mục lẫn mục bên trong nó thì chỉ tính thư mục. Hai mục cùng tên ở hai chỗ thì không nén chung. Tìm lại sau mỗi thao tác của app và khi bấm F5; app khác đổi file ở thư mục con thì kết quả không tự cập nhật.
- 1.1 làm giao diện sáng/tối theo Windows và ẩn mục hệ thống trước kéo thả, theo yêu cầu của chủ dự án. Mục vừa ẩn vừa hệ thống không bao giờ hiện trong danh sách; chép, chuyển, xóa cả thư mục thì vẫn tính đủ các mục đó. Menu và thanh cuộn tối dùng ba hàm không có tài liệu của `uxtheme.dll` (số 133, 135, 136), chỉ gọi từ bản Windows 18362; `TaskDialog` vẫn sáng.
- 1.0: nâng từ 0.x thì giữ chế độ thử như người dùng đang đặt; cài mới thì tắt sẵn. File cài đặt hỏng thì bật.
- Giai đoạn 7 (bộ thử tự động trên máy chủ dự án) không làm: chủ dự án tự dùng thử rồi yêu cầu đi tiếp tới 1.0.
- Vùng thử của bản debug tắt được như bản thường, vì bài thử đã dùng thư mục tạm riêng.
- Chưa thử: Windows 10, USB thật, ổ mạng thật, OneDrive, màn hình nhiều mức phóng to, máy yếu.
