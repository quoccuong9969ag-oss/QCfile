# Nhật ký thay đổi

## 1.6.1

- Nút "Hiện trong thư mục" của Edge và Chrome chọn sẵn đúng file, trước đó chỉ mở thư mục.

## 1.6.0

- QCfile thay được phần quản lý file của Explorer. Tải thư mục `cai-dat`, đặt hai file trong đó cạnh `qcfile.exe` rồi mở `Thay Explorer.cmd`:
  - Win+E, thư mục, ổ đĩa, This PC và Thùng rác trên màn hình nền mở bằng QCfile;
  - nút "Hiện trong thư mục" ở trình duyệt và app khác mở QCfile, chọn sẵn đúng file.
- `Tra ve Explorer.cmd` trả mọi thứ về như cũ. Taskbar, menu Start và màn hình nền vẫn do Explorer chạy.
- App khác mở một thư mục đã có tab thì QCfile chuyển sang tab đó, không mở thêm.
- Bấm mở đúng lúc QCfile đang thoát hoặc đang mở lên thì không bị mất lần bấm.

Chưa chuyển được: app nào tự gọi thẳng `explorer.exe` thì vẫn ra Explorer.

## 1.5.0

- Kiểu xem lưới có hình thu nhỏ của ảnh, video và tài liệu, hai cỡ: Menu > Kiểu xem, hoặc Ctrl + lăn chuột.
- Khung xem trước bên phải: ảnh, chữ, và Word, Excel, PDF... nếu máy có phần mềm hỗ trợ. Bật tắt bằng Alt+P. File tải từ mạng về chỉ hiện chữ bên trong, để an toàn.
- Cột trái bung được cây thư mục con. Kéo khe giữa các phần để đổi độ rộng.
- This PC và Thùng rác mở ngay trong app. Trong Thùng rác: khôi phục về chỗ cũ (trùng tên thì thêm số, không ghi đè), xóa hẳn, dọn sạch; hai việc sau luôn hỏi lại. Kéo file vào Thùng rác ở cột trái là xóa.
- Đổi tên nhiều mục cùng lúc: chọn nhiều mục rồi bấm F2. Thay chữ, đánh số, thêm chữ đầu hoặc cuối, chữ thường, chữ hoa, bỏ dấu. Thấy trước mọi tên mới; một lần Ctrl+Z trả lại hết.
- Thêm cột ngày tạo, tác giả, ngang x dọc, độ dài: bấm chuột phải vào đầu cột. Chia nhóm theo tên, ngày, loại, cỡ...: Menu > Chia nhóm theo.
- Nút Lọc cạnh ô tìm: tìm cả trong nội dung file (chữ, Word, Excel, PowerPoint, PDF), theo loại, ngày sửa, cỡ.

Chưa có: tìm chữ trong ảnh hay PDF là bản quét, và trong file có mật khẩu. File chữ lớn hơn 64 MB thì không tìm bên trong.

## 1.4.0

- Kéo thả file và thư mục, kéo được nhiều mục một lúc:
  - trong QCfile: thả vào thư mục trong danh sách, thư mục ở cột trái, tab, hoặc một cấp trên thanh địa chỉ. Giữ chuột trên một tab chừng một giây thì tab đó mở ra;
  - qua lại với File Explorer và app khác.
- Như Explorer: cùng ổ thì chuyển, khác ổ thì chép. Giữ Ctrl để chép, giữ Shift để chuyển, Esc để hủy. Kéo bằng nút chuột phải thì hiện menu hỏi chép hay chuyển.
- Cạnh con trỏ có chữ cho biết sẽ chép hay chuyển vào đâu; làm xong dòng trạng thái ghi lại và Ctrl+Z hoàn tác được. File kéo từ QCfile sang app khác thì app đó làm, nên Ctrl+Z của QCfile không hoàn tác được.
- Trùng tên thì vẫn hỏi, không ghi đè. Thả lại đúng chỗ cũ thì không làm gì.

Chưa có: kéo thả để tạo lối tắt (giữ Alt), nhận thư đính kèm kéo từ Outlook hay ảnh kéo từ trình duyệt (các thứ chưa phải file trên máy).

## 1.3.0

- Menu chuột phải có thêm các mục của Windows và của phần mềm khác như trong Explorer: 7-Zip, Open with, Send to, Share, Create shortcut, New... Các mục này giữ nguyên tên theo ngôn ngữ của Windows. Giữ Shift khi bấm chuột phải để hiện thêm mục ít dùng.
- Mở, cắt, chép, dán, đổi tên, xóa trong menu vẫn do QCfile làm, nên vẫn có chống mất file và Ctrl+Z. Việc do mục của Windows hay phần mềm khác làm thì Ctrl+Z của QCfile không hoàn tác được.
- Menu này chạy riêng: phần mềm khác làm menu treo hay sập thì QCfile vẫn chạy và dùng menu gọn.
- Tắt được ở Menu > Chuột phải có mục của Windows. Ở chế độ thử, hoặc khi chọn file ở nhiều thư mục khác nhau từ kết quả tìm, chỉ có menu gọn.

## 1.2.1

- Sửa lỗi mở app khi cửa sổ đang phóng to: nội dung chỉ nằm ở góc trên bên trái, phần còn lại trống.
- Sửa thanh địa chỉ ở giao diện tối dùng sai phông chữ và dấu `›` hiện thành vạch.

## 1.2.0

- Ô tìm (Ctrl+F) tìm theo tên trong mọi thư mục con, ở mọi cấp, không cần gõ dấu; gõ từ 2 chữ trở lên. Cột "Nằm trong" cho biết file ở thư mục nào. Chuột phải có "Mở thư mục chứa mục này".
- Xóa, đổi tên, chép, chuyển được ngay từ kết quả tìm.
- Chọn cỡ icon nhỏ, vừa, lớn: Menu > Cỡ icon, Ctrl + lăn chuột, hoặc Ctrl + và Ctrl −. App nhớ cỡ đã chọn.

Chỉ tìm theo tên, không tìm trong nội dung. Không đi vào lối tắt thư mục (junction). Hiện tối đa 10.000 kết quả.

## 1.1.0

- Giao diện sáng hoặc tối theo cài đặt của Windows, đổi ngay khi Windows đổi. Hộp hỏi của app vẫn nền sáng.
- Khi bật hiện file ẩn, không hiện file và thư mục hệ thống mà Explorer ẩn (`pagefile.sys`, `$Recycle.Bin`, `System Volume Information`...), để khỏi xóa nhầm. File ẩn bình thường vẫn hiện.

## 1.0.0

- **Chế độ thử tắt sẵn** khi cài mới: app sửa được file ở mọi nơi, trừ thư mục của Windows và Program Files. Đang dùng 0.8.0 thì giữ nguyên như bạn đang đặt.
- Thanh địa chỉ thành dãy thư mục bấm được. Bấm chỗ trống hoặc Ctrl+L để gõ đường dẫn.
- Lối tắt tới thư mục mở ngay trong QCfile, không bật File Explorer.
- Thêm lời giải thích tiếng Việt cho các lỗi ổ đĩa, ổ mạng, đường dẫn.
- File cài đặt bị hỏng thì tự bật chế độ thử.

Chưa thử trên Windows 10, USB thật, ổ mạng thật, OneDrive và máy yếu. Chưa có: kéo thả, hình thu nhỏ, menu chuột phải của Windows, tìm trong thư mục con.

## 0.8.0

Bản dùng được đầu tiên. **Chế độ thử bật sẵn:** app xem được mọi thư mục nhưng chỉ sửa được trong một thư mục thử do bạn chọn.

- Xem thư mục: nhiều tab, lùi tiến, ghim thư mục hay dùng, sắp xếp, lọc không cần gõ dấu, tự cập nhật khi thư mục đổi.
- Sửa file: tạo thư mục, đổi tên, xóa vào Thùng rác, chép, chuyển, nén và giải nén ZIP. Cắt dán qua lại được với File Explorer.
- Ctrl+Z hoàn tác đổi tên, xóa, chép, chuyển, tạo thư mục, nén, giải nén. Đóng app là hết hoàn tác. Xóa hẳn và gộp thư mục thì không hoàn tác được.
- Trùng tên thì hỏi: giữ cả hai, bỏ qua, hoặc thay thế. Bản bị thay vào Thùng rác.
- Không sửa được thư mục của Windows, Program Files, và chính các thư mục Desktop, Documents, Tải về (bên trong thì được).
- Nhật ký trên máy ghi mọi lần xóa, chép, chuyển, đổi tên. Máy tắt giữa chừng thì lần mở sau app báo việc còn dở.

Chưa có: kéo thả, hình thu nhỏ, menu chuột phải của Windows, tìm trong thư mục con. Chưa thử với USB thật.

## 0.1.0

- Bản nền móng: mở được một cửa sổ trống. Chưa xem hay sửa được file nào.
