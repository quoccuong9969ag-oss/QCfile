//! Luật 5 của PLAN.md: chỉ `src/ops` được gọi API ghi, đổi tên hay xóa.

use std::{
    fs,
    path::{Path, PathBuf},
};

const FORBIDDEN: &[&str] = &[
    "remove_file",
    "remove_dir",
    "DeleteFile",
    "RemoveDirectory",
    "SHFileOperation",
    "IFileOperation",
    "SHEmptyRecycleBin",
    "FILE_DISPOSITION",
    "FileDisposition",
    "DELETE_ON_CLOSE",
    "DELAY_UNTIL_REBOOT",
    "MoveFile",
    "CopyFile",
    "ReplaceFile",
    "CreateFile",
    "WriteFile",
    "CreateDirectory",
    "SetEndOfFile",
    "fs::rename",
    "fs::write",
    "fs::copy",
    "fs::create_dir",
    "fs::hard_link",
    "set_len",
    "OpenOptions",
    "File::create",
    "File::options",
];

fn violations(name: &str, code: &str) -> Vec<String> {
    code.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim_start().starts_with("//"))
        .flat_map(|(index, line)| {
            FORBIDDEN
                .iter()
                .filter(|word| line.contains(**word))
                .map(move |word| format!("{name}:{}: {word}", index + 1))
        })
        .collect()
}

/// Bộ theo dõi mở thư mục chỉ với quyền đọc danh sách.
fn is_known_reader(path: &Path, found: &str) -> bool {
    path.ends_with("src/list/watch.rs")
        && (found.ends_with("OpenOptions") || found.ends_with("File::options"))
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn chi_module_ops_duoc_sua_o_dia() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let allowed = source.join("ops");
    let mut files = Vec::new();
    rust_files(&source, &mut files);
    assert!(!files.is_empty());

    let found: Vec<String> = files
        .iter()
        .filter(|path| !path.starts_with(&allowed))
        .flat_map(|path| {
            let mut found = violations(
                &path.display().to_string(),
                &fs::read_to_string(path).unwrap(),
            );
            found.retain(|line| !is_known_reader(path, line));
            found
        })
        .collect();
    assert!(
        found.is_empty(),
        "Sửa ổ đĩa ngoài src/ops:\n{}",
        found.join("\n")
    );
}

#[test]
fn bo_quet_phat_hien_vi_pham() {
    assert_eq!(
        violations("a.rs", "ok\nstd::fs::remove_dir_all(p)").len(),
        1
    );
    assert_eq!(violations("a.rs", "MoveFileExW(a, b, c)").len(), 1);
    assert!(violations("a.rs", "std::fs::read(p)").is_empty());
}
