//! Tiến trình riêng của menu chuột phải, xem `shell_menu.rs`. Hiện menu, chạy mục của Windows hay
//! phần mềm khác nếu được chọn, gửi lệnh của QCfile về cửa sổ chính.

use std::{
    cell::RefCell,
    env,
    io::{self, Read, Write},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                Thread32Next,
            },
            LibraryLoader::GetModuleHandleW,
            Ole::{OleFlushClipboard, OleInitialize},
            Threading::{GetCurrentProcess, TerminateProcess},
        },
        UI::{
            Shell::{
                CMF_EXTENDEDVERBS, CMF_ITEMMENU, CMF_NODEFAULT, CMF_NORMAL, CMIC_MASK_PTINVOKE,
                CMIC_MASK_SHIFT_DOWN, CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX,
                Common::ITEMIDLIST, GCS_VERBW, IContextMenu, IContextMenu2, IContextMenu3, ILFree,
                IShellFolder, SEE_MASK_UNICODE, SHBindToObject, SHBindToParent, SHCreateThreadRef,
                SHParseDisplayName, SHSetInstanceExplorer, SHSetThreadRef,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DeleteMenu, GetForegroundWindow, GetMenuItemCount,
                GetMenuItemInfoW, GetMenuStringW, HMENU, MENUITEMINFOW, MF_BYCOMMAND,
                MF_BYPOSITION, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID, MIIM_SUBMENU, RegisterClassExW,
                SW_SHOWNORMAL, SetForegroundWindow, WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM,
                WM_MENUCHAR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    core::{HSTRING, IUnknown, Interface, PCSTR, PCWSTR, PSTR, Result, w},
};

use super::{
    menus::{self, Command},
    open::wait_for_windows,
    shell_menu::{SHOWN, Shape},
    theme,
};
use crate::win::from_wide;

/// Mã của các mục do Windows thêm vào; lệnh của QCfile đều nhỏ hơn.
const FIRST: u32 = 0x2000;
const LAST: u32 = 0x7FFF;

/// Các việc QCfile tự làm: bỏ mục của Windows để không có hai mục giống nhau, và để xóa, cắt, đổi tên
/// luôn đi qua phần chống mất file.
const OURS: [&str; 10] = [
    "open",
    "cut",
    "copy",
    "paste",
    "delete",
    "rename",
    "undo",
    "redo",
    "refresh",
    "copyaspath",
];

thread_local! {
    static SHELL: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

struct Request {
    at: POINT,
    main: HWND,
    shape: Shape,
    folder: PathBuf,
    paths: Vec<PathBuf>,
}

fn request() -> Option<Request> {
    let numbers: Option<Vec<i64>> = env::args().skip(2).map(|text| text.parse().ok()).collect();
    let [x, y, main, shape] = numbers?.try_into().ok()?;
    let mut bytes = Vec::new();
    io::stdin().lock().read_to_end(&mut bytes).ok()?;
    let wide: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let mut paths = wide
        .split(|letter| *letter == 0)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(std::ffi::OsString::from_wide(path)));
    Some(Request {
        at: POINT {
            x: x as i32,
            y: y as i32,
        },
        main: HWND(main as isize as *mut _),
        shape: Shape(shape as u32),
        folder: paths.next()?,
        paths: paths.collect(),
    })
}

/// Gửi một dòng về cửa sổ chính. Cửa sổ chính đã đóng thì thôi.
fn tell(line: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Trả về lỗi trước khi báo `SHOWN` thì cửa sổ chính dùng menu gọn.
pub fn run() -> Result<()> {
    let Some(request) = request() else {
        return Ok(());
    };
    // SAFETY: bật OLE cho luồng này, giữ tới khi tiến trình thoát. Các biến đếm sống mãi.
    let (window, refs) = unsafe {
        OleInitialize(None)?;
        let refs: &'static mut i32 = Box::leak(Box::new(0));
        let refs: *mut i32 = refs;
        // Windows và phần mềm khác giữ tham chiếu này trong lúc còn làm việc ở luồng khác.
        let mut hold: Option<IUnknown> = None;
        SHCreateThreadRef(refs, &mut hold)?;
        SHSetInstanceExplorer(hold.as_ref());
        SHSetThreadRef(hold.as_ref())?;
        std::mem::forget(hold);
        (create_window()?, refs)
    };
    theme::prepare_menus(window);
    let shell = context_menu(window, &request)?;
    let Some((menu, place)) = menus::list_popup(request.shape) else {
        return Ok(());
    };
    let mut flags = if request.paths.is_empty() {
        CMF_NODEFAULT
    } else {
        CMF_NORMAL | CMF_ITEMMENU
    };
    if request.shape.has(Shape::EXTENDED) {
        flags |= CMF_EXTENDEDVERBS;
    }
    let before = count(menu.0);
    // SAFETY: menu còn sống; khoảng mã không trùng lệnh của QCfile.
    unsafe { shell.QueryContextMenu(menu.0, place, FIRST, LAST, flags) }.ok()?;
    let added = count(menu.0) - before;
    tidy(menu.0, &shell, place as i32, added, request.shape);
    menus::set_default(&menu, request.shape);
    SHELL.set(Some(shell.clone()));

    // SAFETY: cửa sổ của luồng này. Menu chỉ tự đóng khi bấm ra ngoài nếu cửa sổ này đang ở trên.
    unsafe {
        let _ = SetForegroundWindow(window);
        let front = GetForegroundWindow();
        if front != window {
            if front != request.main {
                // Người dùng đã sang app khác trong lúc chờ: không hiện menu nữa.
                tell(SHOWN);
                tell("0");
            }
            return Ok(());
        }
    }
    tell(SHOWN);
    let id = menu.show_id(window, request.at);
    let is_shell = (FIRST..=LAST).contains(&id);
    if !is_shell || is_ours(&shell, id - FIRST) {
        // SAFETY: chỉ trả bàn phím về cửa sổ chính khi chưa app nào khác nhận.
        unsafe {
            if GetForegroundWindow() == window {
                let _ = SetForegroundWindow(request.main);
            }
        }
        tell(&if is_shell { 0 } else { id }.to_string());
        return Ok(());
    }
    tell("0");
    // SAFETY: `refs` sống mãi. Đọc số tham chiếu trước khi chạy để biết lúc nào mọi việc đã xong.
    let quiet = unsafe { refs.read_volatile() };
    invoke(&shell, window, &request, id - FIRST);
    // Có phần quên trả tham chiếu, ví dụ menu New. Việc dài như chép file thì có hộp tiến độ, nên
    // còn tham chiếu mà nửa phút không có cửa sổ nào thì coi như đã xong.
    wait_for_windows(all_threads, || {
        // SAFETY: `refs` sống mãi.
        if unsafe { refs.read_volatile() } > quiet {
            60
        } else {
            4
        }
    });
    Ok(())
}

/// Thoát ngay, không chờ các thư viện mà Windows và phần mềm khác đã nạp: menu New làm lần thoát bình
/// thường treo mãi. Lúc này mọi việc đã xong và lệnh đã gửi đi.
pub fn leave() -> ! {
    // SAFETY: dừng chính tiến trình này. Thứ vừa đưa lên clipboard được giữ lại trước khi thoát.
    unsafe {
        let _ = OleFlushClipboard();
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}

/// Các luồng của tiến trình này: hộp tiến độ của Windows nằm ở luồng khác.
fn all_threads() -> Vec<u32> {
    let mut threads = Vec::new();
    // SAFETY: ảnh chụp danh sách luồng được đóng ở cuối; `entry` là biến cục bộ, cỡ đã điền.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
            return threads;
        };
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(list, &mut entry);
        while more.is_ok() {
            if entry.th32OwnerProcessID == std::process::id() {
                threads.push(entry.th32ThreadID);
            }
            more = Thread32Next(list, &mut entry);
        }
        let _ = CloseHandle(list);
    }
    threads
}

/// Cửa sổ ẩn nhận thông điệp của menu.
fn create_window() -> Result<HWND> {
    // SAFETY: con trỏ là chuỗi tĩnh hoặc biến cục bộ; `procedure` có đúng chữ ký.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: w!("QCfileMenu"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("QCfile"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// Vài mục tự vẽ hoặc chỉ nạp menu con khi mở ra (Send to, Open with, New).
extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(
        message,
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
    ) && let Some(shell) = SHELL.with_borrow(Clone::clone)
    {
        // SAFETY: chuyển nguyên thông điệp của menu cho đối tượng đã tạo ra nó.
        unsafe {
            if let Ok(menu) = shell.cast::<IContextMenu3>() {
                let mut result = LRESULT(0);
                if menu
                    .HandleMenuMsg2(message, wparam, lparam, Some(&mut result))
                    .is_ok()
                {
                    return result;
                }
            } else if let Ok(menu) = shell.cast::<IContextMenu2>()
                && menu.HandleMenuMsg(message, wparam, lparam).is_ok()
            {
                return LRESULT(if message == WM_INITMENUPOPUP { 0 } else { 1 });
            }
        }
    }
    // SAFETY: chuyển nguyên thông điệp cho thủ tục mặc định.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Mã của Windows cho một đường dẫn, tự trả lại bộ nhớ.
struct Id(*mut ITEMIDLIST);

impl Id {
    fn new(path: &Path) -> Result<Self> {
        let mut id = null_mut();
        // SAFETY: chuỗi sống tới hết câu lệnh; `id` là biến cục bộ.
        unsafe { SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut id, 0, None)? };
        Ok(Self(id))
    }
}

impl Drop for Id {
    fn drop(&mut self) {
        // SAFETY: SHParseDisplayName cấp, trả lại đúng một lần.
        unsafe { ILFree(Some(self.0)) };
    }
}

fn context_menu(window: HWND, request: &Request) -> Result<IContextMenu> {
    // SAFETY: các mã sống tới hết hàm; mã con trỏ vào bên trong mã đầy đủ tương ứng.
    unsafe {
        if request.paths.is_empty() {
            let id = Id::new(&request.folder)?;
            let folder: IShellFolder = SHBindToObject(None, id.0, None)?;
            return folder.CreateViewObject(window);
        }
        let ids: Vec<Id> = request
            .paths
            .iter()
            .map(|path| Id::new(path))
            .collect::<Result<_>>()?;
        let mut folder: Option<IShellFolder> = None;
        let mut children = Vec::with_capacity(ids.len());
        for id in &ids {
            let mut child = null_mut();
            let parent = SHBindToParent(id.0, Some(&mut child))?;
            folder.get_or_insert(parent);
            children.push(child.cast_const());
        }
        let Some(folder) = folder else {
            return Err(windows::Win32::Foundation::E_FAIL.into());
        };
        folder.GetUIObjectOf(window, &children, None)
    }
}

fn count(menu: HMENU) -> i32 {
    // SAFETY: menu còn sống.
    unsafe { GetMenuItemCount(Some(menu)) }.max(0)
}

/// Tên cố định của một mục, không phụ thuộc ngôn ngữ. Phần mềm khác thường không đặt tên.
fn verb(shell: &IContextMenu, offset: u32) -> String {
    let mut text = [0u16; 128];
    // SAFETY: với GCS_VERBW, hàm ghi chữ UTF-16; cỡ tính theo ký tự và chừa chỗ cho số 0 cuối.
    let read = unsafe {
        shell.GetCommandString(
            offset as usize,
            GCS_VERBW,
            None,
            PSTR(text.as_mut_ptr().cast()),
            text.len() as u32 - 1,
        )
    };
    if read.is_err() {
        return String::new();
    }
    from_wide(&text).to_string_lossy().to_lowercase()
}

fn is_ours(shell: &IContextMenu, offset: u32) -> bool {
    OURS.contains(&verb(shell, offset).as_str())
}

/// Mục "Mở bằng" của Windows. Khi là menu con, nó có thể không có tên cố định: nhận theo chữ tiếng
/// Anh; ngôn ngữ khác thì cùng lắm hiện cả hai mục.
fn is_open_with(menu: HMENU, shell: &IContextMenu, index: i32, info: &MENUITEMINFOW) -> bool {
    let mut text = [0u16; 32];
    // SAFETY: menu còn sống; bộ đệm là biến cục bộ.
    unsafe { GetMenuStringW(menu, index as u32, Some(&mut text), MF_BYPOSITION) };
    let text = from_wide(&text).to_string_lossy().replace('&', "");
    text.trim_end_matches('.') == "Open with" || verb(shell, info.wID - FIRST) == "openas"
}

/// Bỏ các mục QCfile đã có, rồi bỏ vạch ngăn thừa.
fn tidy(menu: HMENU, shell: &IContextMenu, place: i32, added: i32, shape: Shape) {
    let info = |index: i32| {
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_ID | MIIM_FTYPE | MIIM_SUBMENU,
            ..Default::default()
        };
        // SAFETY: menu còn sống; `info` là biến cục bộ, cỡ đã điền.
        let read = unsafe { GetMenuItemInfoW(menu, index as u32, true, &mut info) };
        read.is_ok().then_some(info)
    };
    let remove = |index: i32| {
        // SAFETY: menu còn sống; vị trí vừa đọc được.
        let _ = unsafe { DeleteMenu(menu, index as u32, MF_BYPOSITION) };
    };
    // Thuộc tính của nhiều mục thì chỉ Windows làm được.
    let keeps_properties = shape.has(Shape::ANY) && !shape.has(Shape::ONE);
    let mut has_open_with = false;
    for index in (place..place + added).rev() {
        let Some(info) = info(index).filter(|info| (FIRST..=LAST).contains(&info.wID)) else {
            continue;
        };
        if is_open_with(menu, shell, index, &info) {
            has_open_with = true;
            continue;
        }
        if info.fType.contains(MFT_SEPARATOR) || !info.hSubMenu.is_invalid() {
            continue;
        }
        let verb = verb(shell, info.wID - FIRST);
        if OURS.contains(&verb.as_str()) || (verb == "properties" && !keeps_properties) {
            remove(index);
        }
    }
    // Sau vòng lặp mới bỏ, vì mục này đứng trước nên bỏ nó thì các vị trí trên bị lệch.
    if has_open_with {
        // SAFETY: menu còn sống. Mục của Windows đầy đủ hơn, hiện sẵn các app mở được.
        let _ = unsafe { DeleteMenu(menu, Command::OpenWith.id() as u32, MF_BYCOMMAND) };
    }
    let mut after_line = true;
    let mut index = 0;
    while let Some(info) = info(index) {
        let is_line = info.fType.contains(MFT_SEPARATOR);
        if is_line && (after_line || index + 1 == count(menu)) {
            remove(index);
        } else {
            after_line = is_line;
            index += 1;
        }
    }
}

fn invoke(shell: &IContextMenu, window: HWND, request: &Request, offset: u32) {
    let folder = HSTRING::from(request.folder.as_os_str());
    let mut mask = SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE;
    if request.shape.has(Shape::EXTENDED) {
        mask |= CMIC_MASK_SHIFT_DOWN;
    }
    // Theo tài liệu: số thứ tự của mục nằm ở chỗ con trỏ chuỗi.
    let info = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: mask,
        hwnd: window,
        lpVerb: PCSTR(std::ptr::without_provenance(offset as usize)),
        lpVerbW: PCWSTR(std::ptr::without_provenance(offset as usize)),
        lpDirectoryW: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: request.at,
        ..Default::default()
    };
    // SAFETY: `info` và chuỗi sống tới hết lời gọi; `cbSize` cho biết đây là bản EX. Lỗi thì mục đó
    // tự báo, hoặc người dùng đã bấm hủy.
    let _ = unsafe { shell.InvokeCommand((&raw const info).cast::<CMINVOKECOMMANDINFO>()) };
}

const _: () = assert!(Command::IconsSmaller.id() < FIRST as usize);
