//! Cắt, chép, dán qua lại với File Explorer.

use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_MOVE},
        },
        UI::Shell::{CFSTR_PREFERREDDROPEFFECT, DROPFILES, DragQueryFileW, HDROP},
    },
    core::{BOOL, Result},
};

struct Open;

impl Open {
    fn new(window: HWND) -> Option<Self> {
        // App khác có thể đang giữ clipboard trong chốc lát.
        for _ in 0..10 {
            // SAFETY: đóng lại đúng một lần ở `drop`.
            if unsafe { OpenClipboard(Some(window)) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: đi cặp với OpenClipboard thành công.
        let _ = unsafe { CloseClipboard() };
    }
}

fn drop_effect_format() -> u32 {
    // SAFETY: chuỗi tĩnh.
    unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) }
}

fn put(format: u32, bytes: &[u8]) -> Result<()> {
    // SAFETY: vùng nhớ cấp đúng cỡ rồi mới ghi; giao cho Windows nếu SetClipboardData thành công,
    // không thì tự giải phóng.
    unsafe {
        let memory: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let place = GlobalLock(memory);
        if !place.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), place.cast(), bytes.len());
            let _ = GlobalUnlock(memory);
        }
        if let Err(error) = SetClipboardData(format, Some(HANDLE(memory.0))) {
            let _ = GlobalFree(Some(memory));
            return Err(error);
        }
    }
    Ok(())
}

/// Đặt danh sách file lên clipboard. Trả về số thứ tự của clipboard sau khi đặt.
pub fn put_files(window: HWND, paths: &[PathBuf], is_cut: bool) -> bool {
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: BOOL(1),
        ..Default::default()
    };
    // SAFETY: DROPFILES là struct C thuần, đọc thành byte được.
    let header = unsafe {
        std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<DROPFILES>())
    };
    let mut bytes = header.to_vec();
    for path in paths {
        for unit in path.as_os_str().encode_wide().chain([0]) {
            bytes.extend(unit.to_le_bytes());
        }
    }
    bytes.extend([0, 0]);
    let effect = if is_cut {
        DROPEFFECT_MOVE
    } else {
        DROPEFFECT_COPY
    };
    let Some(_open) = Open::new(window) else {
        return false;
    };
    // SAFETY: clipboard đang do cửa sổ này mở.
    let _ = unsafe { EmptyClipboard() };
    put(CF_HDROP.0.into(), &bytes).is_ok()
        && put(drop_effect_format(), &effect.0.to_le_bytes()).is_ok()
}

pub fn put_text(window: HWND, text: &str) -> bool {
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let Some(_open) = Open::new(window) else {
        return false;
    };
    // SAFETY: clipboard đang do cửa sổ này mở.
    let _ = unsafe { EmptyClipboard() };
    put(CF_UNICODETEXT.0.into(), &bytes).is_ok()
}

pub struct Files {
    pub paths: Vec<PathBuf>,
    pub is_cut: bool,
    pub sequence: u32,
}

pub fn has_files() -> bool {
    // SAFETY: hàm không có điều kiện gì.
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0.into()) }.is_ok()
}

/// Các đường dẫn trong một danh sách file của Windows. `data` phải còn sống.
pub fn paths_in(data: HDROP) -> Vec<PathBuf> {
    // SAFETY: nơi gọi giữ `data` sống; độ dài hỏi trước khi đọc.
    unsafe {
        (0..DragQueryFileW(data, u32::MAX, None))
            .map(|index| {
                let length = DragQueryFileW(data, index, None) as usize;
                let mut buffer = vec![0; length + 1];
                let length = DragQueryFileW(data, index, Some(&mut buffer)) as usize;
                PathBuf::from(OsString::from_wide(&buffer[..length]))
            })
            .filter(|path| path.is_absolute())
            .collect()
    }
}

pub fn files(window: HWND) -> Option<Files> {
    let _open = Open::new(window)?;
    // SAFETY: handle clipboard còn hợp lệ trong lúc clipboard đang mở; độ dài hỏi trước khi đọc.
    unsafe {
        let paths = paths_in(HDROP(GetClipboardData(CF_HDROP.0.into()).ok()?.0));
        let effect = GetClipboardData(drop_effect_format())
            .ok()
            .and_then(|data| {
                let memory = HGLOBAL(data.0);
                let place = GlobalLock(memory).cast::<u32>();
                let value =
                    (!place.is_null() && GlobalSize(memory) >= 4).then(|| place.read_unaligned());
                let _ = GlobalUnlock(memory);
                value
            });
        Some(Files {
            paths,
            is_cut: effect.is_some_and(|effect| {
                effect & DROPEFFECT_MOVE.0 != 0 && effect & DROPEFFECT_COPY.0 == 0
            }),
            sequence: GetClipboardSequenceNumber(),
        })
    }
}

/// Bỏ danh sách đã cắt, chỉ khi chưa ai đặt thứ khác lên clipboard.
pub fn clear_if(window: HWND, sequence: u32) {
    let Some(_open) = Open::new(window) else {
        return;
    };
    // SAFETY: clipboard đang do cửa sổ này mở.
    unsafe {
        if GetClipboardSequenceNumber() == sequence {
            let _ = EmptyClipboard();
        }
    }
}
