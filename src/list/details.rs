//! Đọc thêm vài chi tiết nằm trong file: tác giả, kích thước ảnh, độ dài nhạc và video. Chỉ đọc.
//! Phải mở từng file, nên chỉ chạy khi người dùng bật các cột này.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::{
            PKEY_Author, PKEY_Image_HorizontalSize, PKEY_Image_VerticalSize, PKEY_Media_Duration,
            PKEY_Video_FrameHeight, PKEY_Video_FrameWidth,
        },
        System::Com::{
            IBindCtx,
            StructuredStorage::{PropVariantToUInt32WithDefault, PropVariantToUInt64WithDefault},
        },
        UI::Shell::PropertiesSystem::{
            GPS_DEFAULT, IPropertyStore, PDFF_DEFAULT, PSFormatForDisplayAlloc,
            SHGetPropertyStoreFromParsingName,
        },
    },
    core::HSTRING,
};

use super::content::author;
use crate::{
    model::entry::{More, extension},
    win::take,
};

/// Luồng gọi phải bật COM, và không gọi với file còn trên đám mây. File không có chi tiết nào thì các giá trị để trống.
pub fn read(path: &Path) -> More {
    let mut more = stored(path);
    if more.author.is_empty()
        && let Some(author) = author(path, &extension(path.as_os_str()))
    {
        more.author = author;
    }
    more
}

/// Những gì Windows đọc được.
fn stored(path: &Path) -> More {
    /// Độ dài được ghi bằng phần mười triệu giây.
    const SECOND: u64 = 10_000_000;
    let mut more = More::default();
    // SAFETY: chuỗi sống tới hết lời gọi; mỗi giá trị đọc ra được giải phóng khi hết phạm vi, chuỗi
    // do `take` trả lại.
    unsafe {
        let store: windows::core::Result<IPropertyStore> = SHGetPropertyStoreFromParsingName(
            &HSTRING::from(path.as_os_str()),
            None::<&IBindCtx>,
            GPS_DEFAULT,
        );
        let Ok(store) = store else {
            return more;
        };
        let number = |key: &PROPERTYKEY| {
            store
                .GetValue(key)
                .map_or(0, |value| PropVariantToUInt32WithDefault(&value, 0))
        };
        let either = |one, other| match number(one) {
            0 => number(other),
            found => found,
        };
        more.pixels = (
            either(&PKEY_Image_HorizontalSize, &PKEY_Video_FrameWidth),
            either(&PKEY_Image_VerticalSize, &PKEY_Video_FrameHeight),
        );
        if let Ok(value) = store.GetValue(&PKEY_Media_Duration) {
            more.length = PropVariantToUInt64WithDefault(&value, 0) / SECOND;
        }
        if let Ok(value) = store.GetValue(&PKEY_Author)
            && !value.is_empty()
            && let Ok(text) = PSFormatForDisplayAlloc(&PKEY_Author, &value, PDFF_DEFAULT)
        {
            more.author = take(text).to_string_lossy().trim().to_owned();
        }
    }
    more
}
