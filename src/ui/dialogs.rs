//! Hộp thoại. Nút chọn sẵn luôn là nút không làm mất file.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, S_OK, WPARAM},
        System::Com::{CLSCTX_ALL, CoCreateInstance},
        UI::{
            Controls::{
                TASKDIALOG_BUTTON, TASKDIALOG_FLAGS, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0,
                TD_WARNING_ICON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW,
                TDF_SIZE_TO_CONTENT, TDF_USE_COMMAND_LINKS, TDM_ENABLE_BUTTON, TDN_CREATED,
                TDN_VERIFICATION_CLICKED, TaskDialogIndirect,
            },
            Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog},
            WindowsAndMessaging::SendMessageW,
        },
    },
    core::{BOOL, HRESULT, HSTRING, PCWSTR, w},
};

use super::worker::Owner;
use crate::{
    model::format,
    ops::{Ask, Choice, Conflict, Forever, Side, Why},
    win::{date, item_path},
};

const CANCEL: i32 = 2;
const FIRST: i32 = 100;

pub struct Dialog<'a> {
    pub title: &'a str,
    pub text: &'a str,
    /// Chữ trên từng nút; dòng thứ hai là lời giải thích.
    pub buttons: &'a [&'a str],
    pub default: usize,
    /// Ô đánh dấu ở dưới.
    pub check: Option<&'a str>,
    /// Nút này chỉ bấm được khi đã đánh dấu ô.
    pub needs_check: Option<usize>,
    pub is_warning: bool,
}

impl Default for Dialog<'_> {
    fn default() -> Self {
        Self {
            title: "",
            text: "",
            buttons: &["Đóng"],
            default: 0,
            check: None,
            needs_check: None,
            is_warning: false,
        }
    }
}

extern "system" fn callback(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    _: LPARAM,
    button: isize,
) -> HRESULT {
    let enabled = match message {
        _ if button == 0 => return S_OK,
        m if m == TDN_CREATED.0 as u32 => 0,
        m if m == TDN_VERIFICATION_CLICKED.0 as u32 => wparam.0 as isize,
        _ => return S_OK,
    };
    // SAFETY: `window` là hộp thoại đang gọi hàm này.
    unsafe {
        SendMessageW(
            window,
            TDM_ENABLE_BUTTON.0 as u32,
            Some(WPARAM(button as usize)),
            Some(LPARAM(enabled)),
        );
    }
    S_OK
}

impl Dialog<'_> {
    /// Số thứ tự nút được bấm (`None`: đóng bằng Esc hoặc nút X) và ô có được đánh dấu không.
    pub fn show(&self, owner: HWND) -> (Option<usize>, bool) {
        let title = HSTRING::from(self.title);
        let text = HSTRING::from(self.text);
        let check = self.check.map(HSTRING::from);
        let labels: Vec<HSTRING> = self
            .buttons
            .iter()
            .map(|label| HSTRING::from(*label))
            .collect();
        let buttons: Vec<TASKDIALOG_BUTTON> = labels
            .iter()
            .enumerate()
            .map(|(index, label)| TASKDIALOG_BUTTON {
                nButtonID: FIRST + index as i32,
                pszButtonText: PCWSTR(label.as_ptr()),
            })
            .collect();
        let as_links = self.buttons.iter().any(|label| label.contains('\n'));
        let mut flags: TASKDIALOG_FLAGS =
            TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW | TDF_SIZE_TO_CONTENT;
        if as_links {
            flags |= TDF_USE_COMMAND_LINKS;
        }
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: owner,
            dwFlags: flags,
            pszWindowTitle: w!("QCfile"),
            Anonymous1: TASKDIALOGCONFIG_0 {
                pszMainIcon: if self.is_warning {
                    TD_WARNING_ICON
                } else {
                    PCWSTR::null()
                },
            },
            pszMainInstruction: PCWSTR(title.as_ptr()),
            pszContent: PCWSTR(text.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: FIRST + self.default as i32,
            pszVerificationText: check
                .as_ref()
                .map_or(PCWSTR::null(), |check| PCWSTR(check.as_ptr())),
            pfCallback: Some(callback),
            lpCallbackData: self
                .needs_check
                .map_or(0, |index| FIRST as isize + index as isize),
            ..Default::default()
        };
        let mut pressed = CANCEL;
        let mut checked = BOOL(0);
        // SAFETY: mọi chuỗi và mảng trong `config` sống tới hết lời gọi.
        let shown =
            unsafe { TaskDialogIndirect(&config, Some(&mut pressed), None, Some(&mut checked)) };
        let index = usize::try_from(pressed - FIRST).ok();
        let index = index.filter(|index| shown.is_ok() && *index < self.buttons.len());
        (index, checked.as_bool())
    }
}

pub fn info(owner: HWND, title: &str, text: &str) {
    Dialog {
        title,
        text,
        ..Default::default()
    }
    .show(owner);
}

/// Câu hỏi có hai nút; nút chọn sẵn là nút từ chối.
pub fn confirm(owner: HWND, title: &str, text: &str, yes: &str, no: &str) -> bool {
    let dialog = Dialog {
        title,
        text,
        buttons: &[yes, no],
        default: 1,
        is_warning: true,
        ..Default::default()
    };
    dialog.show(owner).0 == Some(0)
}

pub fn pick_folder(owner: HWND, title: &str) -> Option<PathBuf> {
    // SAFETY: COM đã bật kiểu STA trên luồng giao diện; chuỗi sống tới hết câu lệnh.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let path = item_path(&dialog.GetResult().ok()?);
        path.is_absolute().then_some(path)
    }
}

fn describe(side: &Side, other: &Side) -> String {
    if side.is_dir {
        return "thư mục".into();
    }
    let newer = if side.modified > other.modified {
        "  (mới hơn)"
    } else {
        ""
    };
    format!(
        "{}, sửa {}{newer}",
        format::size(side.size),
        date(side.modified)
    )
}

/// Trả lời của người dùng, hỏi từ luồng thao tác.
impl Ask for Owner {
    fn conflict(&mut self, conflict: &Conflict) -> (Choice, bool) {
        let both_files = !conflict.incoming.is_dir && !conflict.existing.is_dir;
        let both_folders = conflict.incoming.is_dir && conflict.existing.is_dir;
        let mut buttons = vec![
            "Giữ cả hai\nBản đang chép vào được thêm số (2) ở tên.",
            "Bỏ qua\nKhông đụng tới mục này.",
        ];
        let mut choices = vec![Choice::KeepBoth, Choice::Skip];
        if both_files {
            buttons.push("Thay thế\nBản đang có ở đích được đưa vào Thùng rác.");
            choices.push(Choice::Replace);
        }
        if both_folders {
            buttons.push(
                "Gộp hai thư mục\nTrùng file bên trong thì Windows hỏi từng file. File bị thay khi gộp \
                 không lấy lại được, và không hoàn tác được.",
            );
            choices.push(Choice::Merge);
        }
        let text = format!(
            "Bản đang chép vào: {}\nBản đang có ở đích: {}",
            describe(&conflict.incoming, &conflict.existing),
            describe(&conflict.existing, &conflict.incoming)
        );
        let check = if conflict.incoming.is_dir {
            "Làm vậy với các thư mục trùng tên còn lại"
        } else {
            "Làm vậy với các file trùng tên còn lại"
        };
        let (pressed, for_all) = Dialog {
            title: &format!("Đã có “{}” ở đích", conflict.name),
            text: &text,
            buttons: &buttons,
            check: conflict.more.then_some(check),
            ..Default::default()
        }
        .show(self.window());
        (
            pressed.map_or(Choice::Stop, |index| choices[index]),
            for_all,
        )
    }

    fn delete_forever(&mut self, what: &Forever) -> bool {
        const MANY: u64 = 100;
        let title = match what.why {
            Why::Asked => "Xóa hẳn, không vào Thùng rác?",
            Why::NoBin => "Không vào được Thùng rác. Xóa hẳn?",
            Why::Empty => "Dọn sạch Thùng rác?",
            Why::Replaced => "Bản cũ không vào được Thùng rác, sẽ mất hẳn. Vẫn thay?",
        };
        let mut text: String = what
            .names
            .iter()
            .map(|name| format!("•  {name}\n"))
            .collect();
        if !what.names.is_empty() && what.total > what.names.len() {
            text += &format!("...và {} mục khác\n", what.total - what.names.len());
        }
        if matches!(what.why, Why::NoBin | Why::Replaced) {
            text += "\nNơi này không có Thùng rác, hoặc các mục này lớn hơn chỗ của Thùng rác.\n";
        }
        text += &format!(
            "\nTổng cộng {} {}, {}. Không lấy lại được.",
            format::count(what.files),
            if what.why == Why::Empty {
                "mục"
            } else {
                "file"
            },
            format::size(what.bytes)
        );
        text = text.trim_start().to_owned();
        let many = what.files >= MANY;
        let check = format!("Tôi hiểu {} mục này sẽ mất hẳn", format::count(what.files));
        let dialog = Dialog {
            title,
            text: &text,
            buttons: &["Xóa hẳn", "Không"],
            default: 1,
            check: many.then_some(&check),
            needs_check: many.then_some(0),
            is_warning: true,
        };
        dialog.show(self.window()).0 == Some(0)
    }

    fn locked(&mut self, names: &[String], apps: &[String]) -> bool {
        let mut text = if apps.is_empty() {
            "Hãy đóng app đang mở file rồi bấm Thử lại.\n\n".to_owned()
        } else {
            format!(
                "Đang mở bởi: {}. Hãy đóng app đó rồi bấm Thử lại.\n\n",
                apps.join(", ")
            )
        };
        for name in names.iter().take(5) {
            text += &format!("•  {name}\n");
        }
        if names.len() > 5 {
            text += &format!("...và {} mục khác", names.len() - 5);
        }
        let dialog = Dialog {
            title: "Có mục đang được app khác mở",
            text: text.trim_end(),
            buttons: &["Thử lại", "Bỏ qua"],
            default: 1,
            ..Default::default()
        };
        dialog.show(self.window()).0 == Some(0)
    }

    fn progress(&mut self, text: &str, done: u64, total: u64) -> bool {
        self.tell(format!(
            "{text}: {}%. Bấm Esc để dừng.",
            done * 100 / total.max(1)
        ))
    }
}
