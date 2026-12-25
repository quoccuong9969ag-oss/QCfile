//! Đổi đường dẫn thành đường dẫn thật rồi hỏi vùng cấm và chế độ thử.

use std::{
    env, fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use windows::{
    Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
        FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_ProgramData,
        FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_PublicDesktop,
        FOLDERID_RoamingAppData, FOLDERID_SkyDrive, FOLDERID_UserProfiles, FOLDERID_Videos,
        FOLDERID_Windows,
    },
    core::GUID,
};

use super::own;
use crate::{
    model::{entry::REPARSE, names::is_misread, rules::Rules},
    win::{explain_io, known_folder, plain, verbatim},
};

pub type Refused = String;

const SEALED: [&GUID; 4] = [
    &FOLDERID_Windows,
    &FOLDERID_ProgramFiles,
    &FOLDERID_ProgramFilesX86,
    &FOLDERID_ProgramData,
];
const FIXED: [&GUID; 12] = [
    &FOLDERID_UserProfiles,
    &FOLDERID_Profile,
    &FOLDERID_Desktop,
    &FOLDERID_PublicDesktop,
    &FOLDERID_Documents,
    &FOLDERID_Downloads,
    &FOLDERID_Pictures,
    &FOLDERID_Music,
    &FOLDERID_Videos,
    &FOLDERID_LocalAppData,
    &FOLDERID_RoamingAppData,
    &FOLDERID_SkyDrive,
];

/// Luật cho máy này. `sandbox` là thư mục thử, `Some` rỗng là chưa chọn.
pub fn rules(sandbox: Option<PathBuf>) -> Rules {
    let real = |path: PathBuf| fs::canonicalize(&path).map_or(path, |path| plain(&path));
    let text = |path: PathBuf| real(path).to_str().map(str::to_owned);
    let mut sealed: Vec<String> = SEALED
        .iter()
        .filter_map(|id| known_folder(id))
        .filter_map(text)
        .collect();
    sealed.extend(
        env::var_os("ProgramW6432")
            .map(PathBuf::from)
            .and_then(text),
    );
    sealed.extend(own::folder().and_then(text));
    // Chỉ bảo vệ chính file exe: bản portable thường nằm trong Tải về.
    sealed.extend(env::current_exe().ok().and_then(text));
    Rules {
        sealed,
        fixed: FIXED
            .iter()
            .filter_map(|id| known_folder(id))
            .filter_map(text)
            .collect(),
        sandbox: sandbox.map(|path| {
            if path.as_os_str().is_empty() {
                String::new()
            } else {
                text(path).unwrap_or_default()
            }
        }),
    }
}

/// Đường dẫn thật của một mục đang có. Junction ở giữa đường được đi hết;
/// nếu chính mục đó là junction thì giữ nguyên nó, không đi tới đích.
pub fn real(path: &Path) -> Result<PathBuf, Refused> {
    let text = path
        .to_str()
        .ok_or("Tên có ký tự hỏng, hãy đổi tên bằng app khác trước.")?;
    if is_misread(text) {
        return Err(
            "Windows đọc sai tên này (kết thúc bằng dấu chấm, dấu cách, hoặc tên như \
                    nul, con) nên có thể trúng nhầm file khác."
                .into(),
        );
    }
    let info = fs::symlink_metadata(verbatim(path)).map_err(|e| explain_io(&e))?;
    let full = if info.file_attributes() & REPARSE == 0 {
        fs::canonicalize(verbatim(path)).map_err(|e| explain_io(&e))?
    } else {
        let parent = path.parent().ok_or("Không sửa được gốc của ổ đĩa.")?;
        let name = path.file_name().ok_or("Không sửa được gốc của ổ đĩa.")?;
        fs::canonicalize(verbatim(parent))
            .map_err(|e| explain_io(&e))?
            .join(name)
    };
    let full = plain(&full);
    if full.to_str().is_none_or(is_misread) {
        return Err("Đường dẫn có tên mà Windows đọc sai.".into());
    }
    Ok(full)
}

/// `\\localhost\C$\Windows` chính là `C:\Windows`; vùng cấm phải nhận ra.
fn without_admin_share(path: &str) -> String {
    let rest = path
        .strip_prefix(r"\\")
        .and_then(|rest| rest.split_once('\\'));
    if let Some((server, rest)) = rest {
        let is_here = ["localhost", "127.0.0.1", "[::1]"].contains(&server.to_lowercase().as_str())
            || env::var("COMPUTERNAME").is_ok_and(|name| name.eq_ignore_ascii_case(server));
        let bytes = rest.as_bytes();
        if is_here && bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b'$' {
            return format!("{}:{}", &rest[..1], &rest[2..]);
        }
    }
    path.to_owned()
}

fn checked(path: &Path, deny: impl Fn(&str) -> Option<String>) -> Result<PathBuf, Refused> {
    let full = real(path)?;
    let text = without_admin_share(&full.to_string_lossy());
    match deny(&text) {
        Some(reason) => Err(reason),
        None => Ok(full),
    }
}

/// Được xóa, chuyển, đổi tên mục này không.
pub fn change(rules: &Rules, path: &Path) -> Result<PathBuf, Refused> {
    checked(path, |text| rules.deny_change(text))
}

/// Được tạo gì trong thư mục này không. Junction dẫn tới đâu thì xét ở đó.
pub fn create_in(rules: &Rules, folder: &Path) -> Result<PathBuf, Refused> {
    let mut full = real(folder)?;
    if let Ok(target) = fs::canonicalize(verbatim(&full)) {
        full = plain(&target);
    }
    checked(&full, |text| rules.deny_create_in(text))
}
