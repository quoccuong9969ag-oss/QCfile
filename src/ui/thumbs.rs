//! Hình trong dạng lưới: hình thu nhỏ của ảnh, video, và biểu tượng lớn cho các mục khác.
//!
//! Hình lấy từ kho hình thu nhỏ của Windows, thứ File Explorer vẫn dùng, ở hai luồng riêng. Mỗi hình
//! nằm ở một ô trong danh sách hình của app; hết ô thì hình lâu không dùng nhất nhường chỗ.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
};

use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS,
            DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
        },
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, IBindCtx},
        UI::{
            Controls::{
                HIMAGELIST, ILC_COLOR32, ImageList_Add, ImageList_Create, ImageList_Destroy,
                ImageList_Replace, LV_VIEW_DETAILS, LV_VIEW_ICON, LVM_SETICONSPACING,
                LVM_SETIMAGELIST, LVM_SETVIEW, LVSIL_NORMAL, LVSIL_SMALL,
            },
            Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY,
                SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
            },
        },
    },
    core::HSTRING,
};

use super::{
    Event,
    controls::{Ui, send},
    icons,
    worker::Mailbox,
};
use crate::model::{entry::Entry, settings::IconSize};

/// Bộ nhớ tối đa cho các hình.
const MEMORY: usize = 64 << 20;
/// Số hình chờ lấy. Lướt nhanh qua nhiều mục thì bỏ các mục cũ.
const WAITING: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Biểu tượng chung của mọi file cùng đuôi.
    Kind(String),
    /// Hình của riêng một mục, và ngày sửa để biết khi nào phải lấy lại.
    Own(PathBuf, u64),
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Asked,
    Slot(usize),
    /// Không có hình.
    Missing,
}

struct Request {
    key: Key,
    path: PathBuf,
    flags: SIIGBF,
    pixels: i32,
}

type Queue = Arc<(Mutex<Vec<Request>>, Condvar)>;

/// Hình của Windows cấp, tự trả lại khi bỏ.
pub struct Picture(isize);

impl Picture {
    pub fn handle(&self) -> HBITMAP {
        HBITMAP(self.0 as *mut _)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: hình do app giữ riêng, trả lại đúng một lần.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.handle().0)) };
    }
}

struct Grid {
    pixels: i32,
    images: HIMAGELIST,
    /// Chủ của từng ô, và lần dùng gần nhất. Ô 0 luôn trống.
    slots: Vec<(Option<Key>, u64)>,
    known: HashMap<Key, State>,
    clock: u64,
}

thread_local! {
    static GRID: RefCell<Option<Grid>> = const { RefCell::new(None) };
    static QUEUE: RefCell<Option<Queue>> = const { RefCell::new(None) };
}

pub fn start(mail: &Mailbox) {
    let queue = Queue::default();
    for _ in 0..2 {
        let (mail, queue) = (mail.clone(), queue.clone());
        let _ = thread::Builder::new()
            .name("hinh-thu-nho".into())
            .spawn(move || work(&mail, &queue));
    }
    QUEUE.set(Some(queue));
}

impl Ui {
    /// Đổi giữa dạng danh sách với ba cỡ icon và dạng lưới với hai cỡ hình.
    pub fn set_icons(&self, size: IconSize) {
        let old = GRID.take();
        if let Some(tile) = size.tile() {
            let pixels = self.scale(tile);
            // SAFETY: danh sách hình do app giữ, hủy khi đổi kiểu xem.
            let images = unsafe { ImageList_Create(pixels, pixels, ILC_COLOR32, 1, 32) };
            let mut grid = Grid {
                pixels,
                images,
                slots: Vec::new(),
                known: HashMap::new(),
                clock: 0,
            };
            if let Some(blank) = canvas(pixels, pixels, |_| {}) {
                grid.add(None, &blank);
            }
            GRID.set(Some(grid));
            send(self.list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, images.0);
            send(self.list, LVM_SETVIEW, LV_VIEW_ICON as usize, 0);
            // Hai dòng tên nằm dưới hình.
            let (wide, high) = (pixels + self.scale(28), pixels + self.scale(48));
            send(
                self.list,
                LVM_SETICONSPACING,
                0,
                (high << 16 | wide) as isize,
            );
        } else {
            let icons = icons::list_of(size);
            send(self.list, LVM_SETVIEW, LV_VIEW_DETAILS as usize, 0);
            send(self.list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, icons.0);
            send(self.list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, 0);
        }
        if let Some(old) = old {
            // SAFETY: danh sách không còn dùng các hình này.
            let _ = unsafe { ImageList_Destroy(Some(old.images)) };
        }
        self.repaint_list();
    }
}

/// Đang xem dạng lưới không.
pub fn is_open() -> bool {
    GRID.with_borrow(Option::is_some)
}

/// Số thứ tự hình của một mục trong dạng lưới. `None` là không xem dạng lưới.
pub fn image(entry: &Entry, path: &Path) -> Option<i32> {
    GRID.with_borrow_mut(|grid| {
        let grid = grid.as_mut()?;
        grid.clock += 1;
        let extension = entry.extension();
        let own_icon = icons::has_own_icon(&extension)
            || entry.more.as_ref().is_some_and(|more| more.icon.is_some());
        // File còn trên đám mây: lấy hình là Windows tải file về, nên chỉ hiện biểu tượng chung.
        if !entry.is_cloud() {
            let flags = match () {
                () if own_icon => SIIGBF_ICONONLY,
                () if entry.is_dir() => SIIGBF_RESIZETOFIT,
                () => SIIGBF_THUMBNAILONLY,
            };
            let key = Key::Own(path.to_owned(), entry.modified);
            if let Some(slot) = grid.slot(key, path, flags) {
                return Some(slot);
            }
        }
        let kind = if entry.is_dir() { "/" } else { &*extension };
        let slot = grid.slot(Key::Kind(kind.to_owned()), path, SIIGBF_ICONONLY);
        Some(slot.unwrap_or(0))
    })
}

impl Grid {
    /// Ô của một hình; chưa có thì xếp hàng đi lấy.
    fn slot(&mut self, key: Key, path: &Path, flags: SIIGBF) -> Option<i32> {
        match self.known.get(&key) {
            Some(State::Slot(slot)) => {
                self.slots[*slot].1 = self.clock;
                return i32::try_from(*slot).ok();
            }
            Some(State::Asked | State::Missing) => return None,
            None => {}
        }
        let request = Request {
            key: key.clone(),
            path: path.to_owned(),
            flags,
            pixels: self.pixels,
        };
        self.known.insert(key, State::Asked);
        let dropped = QUEUE.with_borrow(|queue| {
            let (waiting, bell) = &**queue.as_ref()?;
            let mut waiting = waiting.lock().ok()?;
            waiting.push(request);
            bell.notify_one();
            (waiting.len() > WAITING).then(|| waiting.remove(0).key)
        });
        if let Some(key) = dropped {
            self.known.remove(&key); // Hiện lại thì hỏi lại.
        }
        None
    }

    fn add(&mut self, key: Option<Key>, picture: &Picture) {
        let most = (MEMORY / (self.pixels * self.pixels * 4).max(1) as usize).clamp(80, 1500);
        let slot = if self.slots.len() < most {
            // SAFETY: hình đúng cỡ của danh sách; Windows chép lại nên app vẫn giữ hình.
            let added = unsafe { ImageList_Add(self.images, picture.handle(), None) };
            if added != self.slots.len() as i32 {
                return;
            }
            self.slots.push((None, 0));
            self.slots.len() - 1
        } else {
            let oldest = (1..self.slots.len()).min_by_key(|slot| self.slots[*slot].1);
            let Some(slot) = oldest else {
                return;
            };
            // SAFETY: như trên; ô đang có.
            let _ = unsafe { ImageList_Replace(self.images, slot as i32, picture.handle(), None) };
            if let Some(old) = self.slots[slot].0.take() {
                self.known.remove(&old);
            }
            slot
        };
        self.slots[slot] = (key.clone(), self.clock);
        if let Some(key) = key {
            self.known.insert(key, State::Slot(slot));
        }
    }
}

/// Đã sang thư mục khác: bỏ các hình còn chờ.
pub fn forget_waiting() {
    QUEUE.with_borrow(|queue| {
        if let Some(queue) = queue
            && let Ok(mut waiting) = queue.0.lock()
        {
            waiting.clear();
        }
    });
    GRID.with_borrow_mut(|grid| {
        if let Some(grid) = grid {
            grid.known.retain(|_, state| *state != State::Asked);
        }
    });
}

/// Một hình vừa lấy xong. `None` là mục không có hình.
pub fn arrived(ui: Ui, key: Key, pixels: i32, picture: Option<&Picture>) {
    GRID.with_borrow_mut(|grid| {
        let Some(grid) = grid.as_mut().filter(|grid| grid.pixels == pixels) else {
            return;
        };
        match picture {
            Some(picture) => grid.add(Some(key), picture),
            None => _ = grid.known.insert(key, State::Missing),
        }
    });
    ui.repaint_list();
}

fn work(mail: &Mailbox, queue: &Queue) {
    // SAFETY: bật COM cho luồng này; luồng sống tới khi app thoát.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let (waiting, bell) = &**queue;
    loop {
        let Ok(mut list) = waiting.lock() else {
            return;
        };
        // Mục vừa hỏi sau cùng là mục đang nằm trước mắt người dùng.
        let request = loop {
            if let Some(request) = list.pop() {
                break request;
            }
            match bell.wait(list) {
                Ok(woken) => list = woken,
                Err(_) => return,
            }
        };
        drop(list);
        let picture = fetch(&request.path, request.pixels, request.flags)
            .and_then(|picture| centered(&picture, request.pixels));
        mail.send(Event::Picture {
            key: request.key,
            pixels: request.pixels,
            picture,
        });
    }
}

/// Hình của một mục, vừa trong ô vuông cạnh `pixels`. Có thể chậm: không gọi trên luồng giao diện.
pub fn fetch(path: &Path, pixels: i32, flags: SIIGBF) -> Option<Picture> {
    // SAFETY: COM đã bật trên luồng gọi; chuỗi sống tới hết câu lệnh. Hình trả về do `Picture` giữ.
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None::<&IBindCtx>)
                .ok()?;
        let size = SIZE {
            cx: pixels,
            cy: pixels,
        };
        let picture = item.GetImage(size, flags).ok()?;
        Some(Picture(picture.0 as isize))
    }
}

fn info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // Dòng trên cùng đứng trước.
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Hình trong suốt, rồi để `paint` ghi các điểm ảnh.
fn canvas(width: i32, height: i32, paint: impl FnOnce(&mut [u32])) -> Option<Picture> {
    let mut bits = std::ptr::null_mut();
    // SAFETY: `bits` trỏ tới vùng nhớ của hình, đủ `width` x `height` điểm, sống cùng hình.
    unsafe {
        let made = CreateDIBSection(
            None,
            &info(width, height),
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
        .ok()?;
        let picture = Picture(made.0 as isize);
        if bits.is_null() {
            return None;
        }
        let length = usize::try_from(width * height).ok()?;
        paint(std::slice::from_raw_parts_mut(bits.cast::<u32>(), length));
        Some(picture)
    }
}

/// Các điểm ảnh của một hình, và ngang, dọc.
fn points(picture: &Picture) -> Option<(Vec<u32>, i32, i32)> {
    let mut shape = BITMAP::default();
    // SAFETY: `shape` là biến cục bộ, cỡ truyền đúng.
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(picture.handle().0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut shape).cast()),
        )
    };
    let (width, height) = (shape.bmWidth, shape.bmHeight);
    if read == 0 || width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return None;
    }
    let mut points = vec![0u32; (width * height) as usize];
    let mut info = info(width, height);
    // SAFETY: vùng nhớ đủ `width` x `height` điểm 32 bit; DC trả lại ngay.
    let lines = unsafe {
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            picture.handle(),
            0,
            height as u32,
            Some(points.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        lines
    };
    if lines == 0 {
        return None;
    }
    // Hình không có phần trong suốt thì có khi để trống cả phần độ đục.
    if points.iter().all(|point| point >> 24 == 0) {
        points.iter_mut().for_each(|point| *point |= 0xFF00_0000);
    }
    Some((points, width, height))
}

/// Bản chép của một hình với phần độ đục đúng, và ngang, dọc.
pub fn clean(picture: &Picture) -> Option<(Picture, i32, i32)> {
    let (points, width, height) = points(picture)?;
    let copy = canvas(width, height, |target| target.copy_from_slice(&points))?;
    Some((copy, width, height))
}

/// Đặt hình vào giữa ô vuông.
fn centered(picture: &Picture, pixels: i32) -> Option<Picture> {
    let (points, width, height) = points(picture)?;
    let (left, top) = ((pixels - width) / 2, (pixels - height) / 2);
    canvas(pixels, pixels, |target| {
        for y in 0..height {
            for x in 0..width {
                let (to_x, to_y) = (left + x, top + y);
                if (0..pixels).contains(&to_x) && (0..pixels).contains(&to_y) {
                    target[(to_y * pixels + to_x) as usize] = points[(y * width + x) as usize];
                }
            }
        }
    })
}
