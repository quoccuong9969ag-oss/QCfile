//! Kéo các mục đang chọn ra khỏi danh sách, tới chỗ khác trong app hoặc tới app khác.

use std::{cell::RefCell, path::PathBuf};

use windows::{
    Win32::{
        System::{
            Com::{IBindCtx, IDataObject},
            Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, IDropSource},
        },
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, ILFree, SHCreateShellItemArrayFromIDLists,
            SHDoDragDrop, SHParseDisplayName,
        },
    },
    core::{HSTRING, Result},
};

use super::{actions::targets, controls::Ui, list, notify::cancel_edit, with};
use crate::{
    model::{names, place},
    ops::Target,
};

thread_local! {
    /// Các mục đang kéo từ chính cửa sổ này, chốt lại lúc bắt đầu kéo.
    static DRAGGED: RefCell<Vec<Target>> = const { RefCell::new(Vec::new()) };
}

/// Các mục đang kéo từ chính cửa sổ này; rỗng là đang kéo từ app khác.
pub fn dragged() -> Vec<Target> {
    DRAGGED.with_borrow(Clone::clone)
}

struct Ids(Vec<*const ITEMIDLIST>);

impl Drop for Ids {
    fn drop(&mut self) {
        for id in &self.0 {
            // SAFETY: do SHParseDisplayName cấp, trả lại đúng một lần.
            unsafe { ILFree(Some(*id)) };
        }
    }
}

/// Gói các mục như File Explorer vẫn làm, để app nào nhận file từ Explorer cũng nhận được.
fn package(paths: &[PathBuf]) -> Result<IDataObject> {
    let mut ids = Ids(Vec::new());
    for path in paths {
        let mut id = std::ptr::null_mut();
        // SAFETY: chuỗi sống tới hết câu lệnh; `id` do `Ids` trả lại.
        unsafe {
            SHParseDisplayName(
                &HSTRING::from(path.as_os_str()),
                None::<&IBindCtx>,
                &mut id,
                0,
                None,
            )?;
        }
        ids.0.push(id);
    }
    // SAFETY: các `id` còn sống tới hết hàm; Windows tự chép lại.
    unsafe {
        SHCreateShellItemArrayFromIDLists(&ids.0)?
            .BindToHandler(None::<&IBindCtx>, &BHID_DataObject)
    }
}

/// Kéo từ lúc này tới khi thả chuột. Phải gọi khi không mượn `APP`.
pub fn begin(ui: Ui) {
    cancel_edit(ui);
    if place::is_virtual(&list::folder()) {
        with(|app| app.say("Không kéo được các mục ở đây."));
        return;
    }
    let targets = targets(ui);
    let paths: Vec<PathBuf> = targets.iter().map(|target| target.path.clone()).collect();
    if paths.is_empty() {
        return;
    }
    if paths
        .iter()
        .any(|path| path.to_str().is_none_or(names::is_misread))
    {
        with(|app| app.say("Có tên mà Windows đọc sai nên không kéo được, để tránh nhầm file."));
        return;
    }
    let Ok(data) = package(&paths) else {
        with(|app| app.say("Không kéo được: có mục không còn ở đây, hãy bấm F5."));
        return;
    };
    DRAGGED.set(targets);
    // SAFETY: cửa sổ và dữ liệu còn sống tới khi thả; để Windows tự lo hình đi theo chuột.
    // App nhận tự chép hoặc tự chuyển. QCfile không bao giờ xóa bản gốc thay cho app khác.
    let _ = unsafe {
        SHDoDragDrop(
            Some(ui.list),
            &data,
            None::<&IDropSource>,
            DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
        )
    };
    DRAGGED.take();
}
