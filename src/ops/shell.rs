//! Giao việc cho `IFileOperation`, bộ máy mà File Explorer dùng, và nghe kết quả từng mục.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{E_ABORT, HWND},
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, MOVE_FILE_FLAGS, MoveFileExW},
        System::Com::{CLSCTX_ALL, CoCreateInstance},
        UI::Shell::{
            FILEOPERATION_FLAGS, FOF_NO_UI, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI,
            FOF_RENAMEONCOLLISION, FOF_SILENT, FOF_WANTNUKEWARNING, FOFX_PRESERVEFILEEXTENSIONS,
            FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IFileOperationProgressSink,
            IFileOperationProgressSink_Impl, IShellItem, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
            SHERB_NOSOUND, SHEmptyRecycleBinW, TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement},
};

use crate::{
    model::rules::is_same,
    win::{item_path, shell_item, verbatim},
};

/// Chuyện xảy ra với một mục. Chép và chuyển sang ổ khác thì báo cả từng file con.
#[derive(Clone)]
pub struct Event {
    pub source: PathBuf,
    pub code: HRESULT,
    /// Mục mới do Windows tạo: bản chép, chỗ mới, hoặc chỗ trong Thùng rác.
    pub created: Option<IShellItem>,
}

impl Event {
    pub fn is_ok(&self) -> bool {
        self.code.is_ok()
    }
}

thread_local! {
    // Windows gọi bộ nhận trên đúng luồng STA bắt đầu thao tác, nên để ở đây thay vì trong `Sink`:
    // đối tượng COM không được sang luồng khác.
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static NOT_RECYCLED: Cell<bool> = const { Cell::new(false) };
}

#[implement(IFileOperationProgressSink)]
struct Sink {
    must_recycle: bool,
}

fn add(source: &Ref<IShellItem>, code: HRESULT, created: &Ref<IShellItem>) {
    let event = Event {
        source: source.as_ref().map(item_path).unwrap_or_default(),
        code,
        created: created.as_ref().cloned(),
    };
    EVENTS.with_borrow_mut(|events| events.push(event));
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
        // Thiếu cờ này nghĩa là Windows sắp xóa hẳn: dừng lại để hỏi người dùng.
        if self.must_recycle && flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            NOT_RECYCLED.set(true);
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        code: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        add(&item, code, &created);
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: &PCWSTR,
        code: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        add(&item, code, &created);
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        code: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        add(&item, code, &created);
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        code: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        add(&item, code, &created);
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        folder: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        code: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        add(&folder, code, &created);
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// Kết quả một lượt. `code` thành công chưa có nghĩa là mọi mục xong (PLAN.md, B15):
/// phải xem từng mục.
pub struct Outcome {
    events: Vec<Event>,
    pub code: HRESULT,
    pub not_recycled: bool,
}

impl Outcome {
    /// Chuyện của chính mục `path`, không tính các file con.
    pub fn of(&self, path: &Path) -> Option<&Event> {
        let path = path.to_string_lossy();
        self.events
            .iter()
            .find(|event| is_same(&event.source.to_string_lossy(), &path))
    }
    /// Các mục hỏng ở `path` hoặc bên trong nó.
    pub fn failures<'a>(&'a self, path: &'a Path) -> impl Iterator<Item = &'a Event> {
        self.events
            .iter()
            .filter(move |event| !event.is_ok() && event.source.starts_with(path))
    }
    pub fn first(&self) -> Option<&Event> {
        self.events.first()
    }
    /// Lý do `path` không xong.
    pub fn failure_code(&self, path: &Path) -> HRESULT {
        match self.of(path) {
            Some(event) if !event.is_ok() => event.code,
            _ if self.code.is_err() => self.code,
            _ => E_ABORT,
        }
    }
}

pub const WAITS: [Duration; 4] = [
    Duration::from_millis(50),
    Duration::from_millis(150),
    Duration::from_millis(400),
    Duration::from_millis(1000),
];

/// Lỗi có thể tự hết sau chốc lát: đang được mở, hoặc thư mục có file bên trong đang được mở.
pub fn is_passing(code: HRESULT) -> bool {
    is_locked(code) || matches!(code.0 as u32, 0x8007_0005 | 0x8027_0021)
}

pub fn is_locked(code: HRESULT) -> bool {
    matches!(
        code.0 as u32,
        0x8007_0020 | 0x8007_0021 | 0x8027_0027 | 0x8027_0028
    )
}

/// Nơi hiện hộp tiến độ và báo lỗi của Windows. `None`: chạy im lặng, dành cho bài thử.
#[derive(Clone, Copy)]
pub struct Shell {
    pub owner: Option<HWND>,
}

const KEEP_BOTH: FILEOPERATION_FLAGS = FILEOPERATION_FLAGS(
    FOF_RENAMEONCOLLISION.0 | FOFX_PRESERVEFILEEXTENSIONS.0 | FOF_NOCONFIRMMKDIR.0,
);

impl Shell {
    fn run(
        &self,
        flags: FILEOPERATION_FLAGS,
        must_recycle: bool,
        queue: impl FnOnce(&IFileOperation) -> Result<()>,
    ) -> Outcome {
        EVENTS.take();
        NOT_RECYCLED.set(false);
        let sink: IFileOperationProgressSink = Sink { must_recycle }.into();
        let work = || -> Result<()> {
            // SAFETY: COM đã bật trên luồng này (luồng thao tác); mọi đối tượng sống tới hết hàm.
            unsafe {
                let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                match self.owner {
                    Some(owner) => {
                        operation.SetOperationFlags(flags)?;
                        operation.SetOwnerWindow(owner)?;
                    }
                    None => operation.SetOperationFlags(flags | FOF_NO_UI)?,
                }
                let cookie = operation.Advise(&sink)?;
                let result = queue(&operation).and_then(|()| operation.PerformOperations());
                let _ = operation.Unadvise(cookie);
                result
            }
        };
        let code = work().map_or_else(|error| error.code(), |()| HRESULT(0));
        Outcome {
            events: EVENTS.take(),
            code,
            not_recycled: NOT_RECYCLED.get(),
        }
    }

    /// Bộ lập chỉ mục hay phần mềm diệt virus có thể giữ thư mục trong chốc lát. Khi có cửa sổ,
    /// Windows hiện nút Thử lại; khi chạy im lặng thì tự thử lại vài lần, nếu chưa mục nào đổi.
    fn patiently(&self, work: impl Fn() -> Outcome) -> Outcome {
        let mut outcome = work();
        for wait in WAITS {
            let untouched = !outcome.events.is_empty()
                && outcome.events.iter().all(|event| is_passing(event.code));
            if self.owner.is_some() || !untouched {
                break;
            }
            thread::sleep(wait);
            outcome = work();
        }
        outcome
    }

    /// Chép hoặc chuyển nhiều mục vào `folder`. `name` là tên mới, `None` là giữ tên.
    pub fn transfer(
        &self,
        items: &[(PathBuf, Option<String>)],
        folder: &Path,
        is_move: bool,
    ) -> Outcome {
        self.patiently(|| {
            self.run(KEEP_BOTH, true, |operation| {
                let folder = shell_item(folder)?;
                for (path, name) in items {
                    Self::queue(
                        operation,
                        &shell_item(path)?,
                        &folder,
                        name.as_deref(),
                        is_move,
                    )?;
                }
                Ok(())
            })
        })
    }

    fn queue(
        operation: &IFileOperation,
        item: &IShellItem,
        folder: &IShellItem,
        name: Option<&str>,
        is_move: bool,
    ) -> Result<()> {
        let name = name.map(HSTRING::from);
        let name = name
            .as_ref()
            .map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
        // SAFETY: `name` trỏ vào HSTRING sống tới hết hàm; Windows tự chép tên khi xếp việc.
        unsafe {
            if is_move {
                operation.MoveItem(item, folder, name, None)
            } else {
                operation.CopyItem(item, folder, name, None)
            }
        }
    }

    /// Chuyển một mục Windows đã trao, dùng để lấy lại từ Thùng rác.
    pub fn bring_back(&self, item: &IShellItem, folder: &Path, name: &str) -> Outcome {
        self.patiently(|| {
            self.run(KEEP_BOTH | FOF_SILENT, true, |operation| {
                Self::queue(operation, item, &shell_item(folder)?, Some(name), true)
            })
        })
    }

    /// Gộp thư mục: trùng file bên trong thì để Windows hỏi từng file.
    pub fn merge(&self, path: &Path, folder: &Path, is_move: bool) -> Outcome {
        self.run(FOF_NOCONFIRMMKDIR, true, |operation| {
            Self::queue(
                operation,
                &shell_item(path)?,
                &shell_item(folder)?,
                None,
                is_move,
            )
        })
    }

    /// Đưa vào Thùng rác. Nơi không có Thùng rác thì dừng, không xóa hẳn.
    pub fn recycle(&self, items: &[PathBuf]) -> Outcome {
        // App tự báo lỗi và tự hỏi, nên tắt hộp thoại của Windows.
        let flags = FOFX_RECYCLEONDELETE
            | FOF_NOCONFIRMATION
            | FOF_NOERRORUI
            | FOF_SILENT
            // Lưới cuối: nếu vẫn sắp xóa hẳn thì Windows tự hỏi.
            | FOF_WANTNUKEWARNING;
        self.run(flags, true, |operation| {
            Self::queue_delete(operation, items)
        })
    }

    /// Xóa hẳn. Chỉ gọi sau khi người dùng đã xác nhận trong hộp thoại của app.
    pub fn delete_forever(&self, items: &[PathBuf]) -> Outcome {
        self.run(FOF_NOCONFIRMATION | FOF_NOERRORUI, false, |operation| {
            Self::queue_delete(operation, items)
        })
    }

    /// Xóa hẳn các mục Windows đã trao, dùng cho mục đang ở trong Thùng rác.
    pub fn erase_items(&self, items: &[IShellItem]) -> Outcome {
        self.run(FOF_NOCONFIRMATION | FOF_NOERRORUI, false, |operation| {
            for item in items {
                // SAFETY: các đối tượng COM còn sống trong lời gọi.
                unsafe { operation.DeleteItem(item, None)? };
            }
            Ok(())
        })
    }

    /// Dọn sạch Thùng rác của mọi ổ. Chỉ gọi sau khi người dùng đã xác nhận.
    pub fn empty_bin(&self) -> Result<()> {
        let mut flags = SHERB_NOCONFIRMATION | SHERB_NOSOUND;
        if self.owner.is_none() {
            flags |= SHERB_NOPROGRESSUI;
        }
        // SAFETY: cửa sổ của app, hoặc không có; tên rỗng là mọi ổ.
        unsafe { SHEmptyRecycleBinW(self.owner, PCWSTR::null(), flags) }
    }

    fn queue_delete(operation: &IFileOperation, items: &[PathBuf]) -> Result<()> {
        for path in items {
            // SAFETY: các đối tượng COM còn sống trong lời gọi.
            unsafe { operation.DeleteItem(&shell_item(path)?, None)? };
        }
        Ok(())
    }

    pub fn new_folder(&self, parent: &Path, name: &str) -> Outcome {
        self.run(KEEP_BOTH | FOF_SILENT, true, |operation| {
            // SAFETY: chuỗi sống tới hết câu lệnh.
            unsafe {
                operation.NewItem(
                    &shell_item(parent)?,
                    FILE_ATTRIBUTE_DIRECTORY.0,
                    &HSTRING::from(name),
                    PCWSTR::null(),
                    None,
                )
            }
        })
    }
}

/// Đổi tên trong cùng ổ. Tên đích đã có thì báo lỗi, không bao giờ ghi đè.
/// (`std::fs::rename` ghi đè, nên không dùng cho file của người dùng.)
pub fn move_over_nothing(from: &Path, to: &Path) -> Result<()> {
    // SAFETY: hai chuỗi sống tới hết câu lệnh. Không cờ nào: không ghi đè, không chép sang ổ khác.
    unsafe {
        MoveFileExW(
            &HSTRING::from(verbatim(from).as_os_str()),
            &HSTRING::from(verbatim(to).as_os_str()),
            MOVE_FILE_FLAGS(0),
        )
    }
}

/// Đổi tên, tự thử lại nếu file đang bị giữ trong chốc lát.
/// Không nhờ `IFileOperation::RenameItem`: khi Explorer đang ẩn đuôi file (mặc định của Windows),
/// nó hiểu tên mới là tên chưa có đuôi, nên đổi `a.txt` thành `b.pdf` lại ra `b.pdf.txt`.
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    let mut result = move_over_nothing(from, to);
    for wait in WAITS {
        match &result {
            Err(error) if is_passing(error.code()) => thread::sleep(wait),
            _ => break,
        }
        result = move_over_nothing(from, to);
    }
    result
}
