//! Nơi duy nhất được thay đổi ổ đĩa (PLAN.md, B5.1). `tests/ops_guard.rs` giữ luật này.

mod bin;
pub mod engine;
pub mod gate;
mod many;
pub mod own;
pub mod shell;
mod transfer;
mod undo;
mod unzip;
mod zip;

use std::path::PathBuf;

/// Một mục đã chọn, chốt lúc người dùng bấm phím. Danh sách đổi sau đó không ảnh hưởng.
#[derive(Clone, Debug)]
pub struct Target {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub created: u64,
    pub modified: u64,
}

#[derive(Clone, Debug)]
pub enum Job {
    NewFolder(PathBuf),
    Rename(Target, String),
    /// Đổi tên nhiều mục, hoàn tác được bằng một lần Ctrl+Z.
    RenameMany(Vec<(Target, String)>),
    Recycle(Vec<Target>),
    DeleteForever(Vec<Target>),
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Zip(Vec<PathBuf>, PathBuf),
    Unzip(PathBuf, PathBuf),
    /// Các mục trong Thùng rác, gọi bằng chỗ thật của chúng trên ổ đĩa.
    Restore(Vec<PathBuf>),
    EraseBinned(Vec<PathBuf>),
    EmptyBin,
    Undo,
    Redo,
}

/// Kết quả để hiện cho người dùng.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub message: String,
    /// Từng mục không làm được, kèm lý do.
    pub problems: Vec<String>,
    /// Các mục vừa tạo, để chọn sẵn trong danh sách.
    pub created: Vec<PathBuf>,
    /// Lượt chuyển đã xong hết, không sót mục nào.
    pub finished: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    KeepBoth,
    Skip,
    /// Chỉ với file. Bản cũ vào Thùng rác.
    Replace,
    /// Chỉ với thư mục. Không hoàn tác được.
    Merge,
    Stop,
}

#[derive(Clone, Debug)]
pub struct Side {
    pub size: u64,
    pub modified: u64,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub struct Conflict {
    pub name: String,
    pub incoming: Side,
    pub existing: Side,
    /// Còn mục trùng tên khác sau mục này.
    pub more: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Người dùng bấm Shift+Delete.
    Asked,
    /// Muốn vào Thùng rác nhưng nơi này không có, hoặc mục lớn hơn Thùng rác.
    NoBin,
    /// Bản cũ bị thay, ở nơi không có Thùng rác.
    Replaced,
    /// Dọn sạch Thùng rác.
    Empty,
}

#[derive(Clone, Debug)]
pub struct Forever {
    pub why: Why,
    /// Tối đa 5 tên đầu.
    pub names: Vec<String>,
    pub total: usize,
    pub files: u64,
    pub bytes: u64,
}

/// Hỏi người dùng. Bài thử thay bằng câu trả lời có sẵn.
pub trait Ask {
    /// Câu trả lời, và có áp dụng cho các mục trùng tên còn lại không.
    fn conflict(&mut self, conflict: &Conflict) -> (Choice, bool);
    fn delete_forever(&mut self, what: &Forever) -> bool;
    /// File đang được app khác mở. Trả lời `true` là thử lại.
    fn locked(&mut self, names: &[String], apps: &[String]) -> bool;
    /// Trả lời `false` là dừng.
    fn progress(&mut self, text: &str, done: u64, total: u64) -> bool;
}
