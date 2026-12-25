# QCfile

Đọc [PLAN.md](PLAN.md) mục B1, B5 và giai đoạn đang làm (B9) trước khi viết code.

## Luật chính
- Mỗi lần chỉ làm một giai đoạn; đạt hết tiêu chí mới sang giai đoạn sau.
- Mọi thao tác ghi, đổi tên, xóa đi qua `src/ops`; `tests/ops_guard.rs` báo lỗi nếu gọi ở nơi khác.
- Không chạy thao tác ghi, chuyển, xóa trên file thật của người dùng. `tests/ifileoperation.rs` chỉ chạy trên máy ảo GitHub.
- Repo public: không đưa tên người, cấu hình máy, tên file cá nhân hay nhật ký vào đây.
- Giao diện, CHANGELOG bằng tiếng Việt. Người dùng không biết lập trình.
- Chỉ báo "xong" khi có kết quả kiểm tra thật.

## Lệnh
```
cargo fmt --check
cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test
```
Linux chạy được cả ba (test chỉ gồm phần thuần Rust); phần Windows dựa vào CI.

## Phát hành
Tăng version trong `Cargo.toml`, ghi CHANGELOG, rồi tạo Release với tag `vX.Y.Z` trên GitHub: CI thêm exe và mã SHA-256.
