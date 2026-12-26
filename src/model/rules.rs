//! Vùng cấm và chế độ thử (PLAN.md, B5.2 và B5.3). Chỉ so chữ; đường dẫn đưa vào phải là đường
//! dẫn thật, đã đi hết junction.

/// Từng phần của đường dẫn, viết thường. `C:\Windows2` khác `C:\Windows`.
fn parts(path: &str) -> Vec<String> {
    path.trim_start_matches(r"\\?\")
        .split('\\')
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// `path` là `folder` hoặc nằm trong đó.
pub fn is_inside(path: &str, folder: &str) -> bool {
    let folder = parts(folder);
    !folder.is_empty() && parts(path).starts_with(&folder)
}

pub fn is_same(a: &str, b: &str) -> bool {
    parts(a) == parts(b)
}

fn is_root(path: &str) -> bool {
    let parts = parts(path);
    let is_share = path.starts_with(r"\\") && !path.starts_with(r"\\?\");
    parts.len() <= if is_share { 2 } else { 1 }
}

/// Bỏ các đường dẫn nằm trong một thư mục cũng có trong danh sách: xóa hay chuyển thư mục đó là đã gồm
/// chúng. Trả về `true` cho mục được giữ.
pub fn outermost(paths: &[&str]) -> Vec<bool> {
    let all: std::collections::HashSet<Vec<String>> =
        paths.iter().map(|path| parts(path)).collect();
    paths
        .iter()
        .map(|path| {
            let parts = parts(path);
            !(1..parts.len()).any(|length| all.contains(&parts[..length]))
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct Rules {
    /// Không sửa gì ở đây, kể cả bên trong: Windows, Program Files, chính app.
    pub sealed: Vec<String>,
    /// Không xóa, chuyển, đổi tên chính thư mục này; bên trong thì được: Desktop, Documents.
    pub fixed: Vec<String>,
    /// Chế độ thử: chỉ sửa được bên trong thư mục này. `Some("")` là chưa chọn thư mục nào.
    pub sandbox: Option<String>,
}

pub const SYSTEM_NAMES: [&str; 7] = [
    "system volume information",
    "$recycle.bin",
    "recovery",
    "pagefile.sys",
    "swapfile.sys",
    "hiberfil.sys",
    "dumpstack.log.tmp",
];

impl Rules {
    /// Lý do không được xóa, chuyển hay đổi tên `path`.
    pub fn deny_change(&self, path: &str) -> Option<String> {
        if is_root(path) {
            return Some("Không sửa được gốc của ổ đĩa.".into());
        }
        if parts(path)
            .get(1)
            .is_some_and(|name| SYSTEM_NAMES.contains(&name.as_str()))
        {
            return Some("Đây là phần Windows cần để chạy.".into());
        }
        for folder in &self.sealed {
            if is_inside(path, folder) || is_inside(folder, path) {
                return Some(format!("Được bảo vệ: {folder}"));
            }
        }
        for folder in &self.fixed {
            if is_inside(folder, path) {
                return Some(format!("Được bảo vệ: {folder}"));
            }
        }
        self.deny_outside_sandbox(path, false)
    }

    /// Lý do không được tạo gì trong thư mục `folder`.
    pub fn deny_create_in(&self, folder: &str) -> Option<String> {
        if parts(folder)
            .get(1)
            .is_some_and(|name| SYSTEM_NAMES.contains(&name.as_str()))
        {
            return Some("Đây là phần Windows cần để chạy.".into());
        }
        if let Some(sealed) = self.sealed.iter().find(|sealed| is_inside(folder, sealed)) {
            return Some(format!("Được bảo vệ: {sealed}"));
        }
        self.deny_outside_sandbox(folder, true)
    }

    fn deny_outside_sandbox(&self, path: &str, itself_too: bool) -> Option<String> {
        let sandbox = self.sandbox.as_ref()?;
        if sandbox.is_empty() {
            return Some("Đang ở chế độ thử và chưa chọn thư mục thử.".into());
        }
        let allowed = is_inside(path, sandbox) && (itself_too || !is_same(path, sandbox));
        (!allowed).then(|| format!("Đang ở chế độ thử: chỉ sửa được trong {sandbox}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules {
            sealed: vec![
                r"C:\Windows".into(),
                r"C:\Program Files".into(),
                r"D:\Apps\QCfile".into(),
            ],
            fixed: vec![
                r"C:\Users\an".into(),
                r"C:\Users\an\Desktop".into(),
                r"D:\Tai lieu".into(),
            ],
            sandbox: None,
        }
    }

    #[test]
    fn vung_cam() {
        let rules = rules();
        for bad in [
            r"C:\",
            "C:",
            r"\\?\C:\",
            r"\\may\chung",
            r"C:\Windows",
            r"c:\WINDOWS\System32\a.dll",
            r"C:\Program Files",
            r"C:\Users",
            r"C:\Users\an",
            r"C:\Users\an\desktop",
            r"D:\Apps",
            r"D:\Apps\QCfile\cai-dat.txt",
            r"D:\tai lieu",
            r"D:\$Recycle.Bin\x",
            r"C:\pagefile.sys",
            r"C:\System Volume Information",
        ] {
            assert!(rules.deny_change(bad).is_some(), "{bad}");
        }
        for good in [
            r"C:\Windows2",
            r"C:\Program Files moi\a",
            r"C:\Users\an\Desktop\a.txt",
            r"D:\Tai lieu\a",
            r"D:\Apps\khac",
            r"\\may\chung\a",
            r"D:\pagefile\a",
        ] {
            assert!(rules.deny_change(good).is_none(), "{good}");
        }
        assert!(rules.deny_create_in(r"C:\Windows\Temp").is_some());
        assert!(rules.deny_create_in(r"D:\").is_none());
        assert!(rules.deny_create_in(r"C:\Users\an\Desktop").is_none());
    }

    #[test]
    fn bo_muc_nam_trong_thu_muc_da_chon() {
        let paths = [r"D:\a\b\c.txt", r"D:\A", r"D:\ab\c.txt", r"D:\a.txt"];
        assert_eq!(outermost(&paths), [false, true, true, true]);
    }

    #[test]
    fn che_do_thu() {
        let mut rules = rules();
        rules.sandbox = Some(r"D:\Thu".into());
        assert!(rules.deny_change(r"D:\Thu\a.txt").is_none());
        assert!(rules.deny_change(r"D:\Thu").is_some());
        assert!(rules.deny_change(r"D:\Thu2\a").is_some());
        assert!(rules.deny_create_in(r"D:\Thu").is_none());
        assert!(rules.deny_create_in(r"D:\").is_some());
        // Vùng cấm vẫn thắng dù chọn nhầm thư mục thử.
        rules.sandbox = Some(r"C:\Windows".into());
        assert!(rules.deny_change(r"C:\Windows\a").is_some());
        rules.sandbox = Some(String::new());
        assert!(rules.deny_change(r"D:\Thu\a").is_some());
    }
}
