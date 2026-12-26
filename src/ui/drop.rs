//! Nhận file thả vào cửa sổ, từ chính app hay từ app khác. Việc chép, chuyển vẫn giao cho `src/ops`.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{GlobalFree, HWND, POINT, POINTL, RECT, S_OK},
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IBindCtx,
                IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
            },
            DataExchange::RegisterClipboardFormatW,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE,
                IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
            },
            SystemServices::{MK_CONTROL, MK_RBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Controls::{
                LVIR_BOUNDS, LVM_GETITEMRECT, LVM_GETTOPINDEX, LVM_SCROLL, TCM_HIGHLIGHTITEM,
            },
            Input::KeyboardAndMouse::{GetKeyState, VK_MENU},
            Shell::{
                CFSTR_DROPDESCRIPTION, CLSID_DragDropHelper, DROPDESCRIPTION, DROPIMAGE_COPY,
                DROPIMAGE_INVALID, DROPIMAGE_MOVE, DROPIMAGETYPE, HDROP,
                IDataObjectAsyncCapability, IDropTargetHelper,
            },
            WindowsAndMessaging::{
                GetClientRect, PostQuitMessage, SB_LINEDOWN, SB_LINEUP, SetForegroundWindow,
                WM_VSCROLL, WindowFromPoint,
            },
        },
    },
    core::{Interface, Ref, Result, implement},
};

use super::{
    clipboard,
    controls::{Ui, send},
    crumbs, drag, list, menus, next_message, notify, places, thumbs, with,
};
use crate::{
    model::{
        drag::{Action, Allowed, Keys, drive_letter},
        place,
    },
    ops::Job,
    win::volume,
};

/// Giữ chuột trên một tab lâu chừng này thì mở tab đó.
const HOLD: Duration = Duration::from_millis(700);
const SCROLL_STEP: Duration = Duration::from_millis(80);

/// Chỗ sẽ sáng lên.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Row(usize),
    Place(isize),
    Tab(usize),
    /// Vùng trống của danh sách, hoặc thanh địa chỉ.
    Plain,
}

/// Những gì nhớ trong một lượt kéo ngang cửa sổ.
struct Hover {
    data: IDataObject,
    sources: Vec<PathBuf>,
    texts: Vec<String>,
    right_button: bool,
    at: (i32, i32),
    spot: Option<Spot>,
    folder: Option<PathBuf>,
    /// Thư mục vừa hỏi và nó có cùng ổ với nguồn không.
    same_drive: Option<(PathBuf, bool)>,
    tab_since: Instant,
    scrolled: Instant,
    described: Option<(Action, PathBuf)>,
}

thread_local! {
    static HOVER: RefCell<Option<Hover>> = const { RefCell::new(None) };
    static HELPER: RefCell<Option<IDropTargetHelper>> = const { RefCell::new(None) };
    /// App khác cho nhận file ở chế độ chờ sau: báo lại khi việc số này xong.
    static OWED: RefCell<Vec<(u64, IDataObjectAsyncCapability, DROPEFFECT)>> =
        const { RefCell::new(Vec::new()) };
    /// `None` là chưa đăng ký nhận file thả vào.
    static UI: Cell<Option<Ui>> = const { Cell::new(None) };
}

pub fn start(ui: Ui) {
    let target: IDropTarget = Target.into();
    // SAFETY: cửa sổ của luồng này, OLE đã bật; hủy trong `stop`. Các control bên trong không đăng ký
    // riêng nên Windows đưa mọi lượt kéo ngang chúng về đây.
    unsafe {
        HELPER.set(CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok());
        UI.set(RegisterDragDrop(ui.window, &target).is_ok().then_some(ui));
    }
}

pub fn stop(window: HWND) {
    if UI.take().is_some() {
        // SAFETY: đi cặp với lần đăng ký thành công.
        let _ = unsafe { RevokeDragDrop(window) };
        HELPER.take();
    }
}

/// Một việc vừa xong: báo cho app đã đưa file, nếu nó đang chờ.
pub fn job_done() {
    let finished = with(|app| app.finished).unwrap_or(0);
    let ready: Vec<_> = OWED.with_borrow_mut(|owed| {
        owed.extract_if(.., |(ticket, ..)| *ticket <= finished)
            .collect()
    });
    for (_, source, effect) in ready {
        // SAFETY: đi cặp với StartOperation; app kia đã đóng thì chỉ trả về lỗi.
        let _ = unsafe { source.EndOperation(S_OK, None::<&IBindCtx>, effect.0) };
    }
}

const FILES: FORMATETC = FORMATETC {
    cfFormat: CF_HDROP.0,
    ptd: std::ptr::null_mut(),
    dwAspect: DVASPECT_CONTENT.0,
    lindex: -1,
    tymed: TYMED_HGLOBAL.0 as u32,
};

fn files_of(data: &IDataObject) -> Vec<PathBuf> {
    // SAFETY: `medium` do app đưa file cấp, chỉ đọc khi đúng kiểu và trả lại đúng một lần.
    unsafe {
        let Ok(mut medium) = data.GetData(&FILES) else {
            return Vec::new();
        };
        let paths = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
            clipboard::paths_in(HDROP(medium.u.hGlobal.0))
        } else {
            Vec::new()
        };
        ReleaseStgMedium(&mut medium);
        paths
    }
}

/// Dòng chữ cạnh con trỏ chuột: "Chuyển vào Kho". Chỉ để xem, nên lỗi thì bỏ qua.
fn describe(data: &IDataObject, what: Option<(Action, &Path)>) {
    let (image, message, insert): (DROPIMAGETYPE, &str, String) = match what {
        // `%1` được Windows thay bằng tên thư mục.
        Some((action, folder)) => {
            let name = place::title(folder);
            match action {
                Action::Copy => (DROPIMAGE_COPY, "Chép vào %1", name),
                Action::Move => (DROPIMAGE_MOVE, "Chuyển vào %1", name),
            }
        }
        None => (DROPIMAGE_INVALID, "", String::new()),
    };
    let wide = |text: &str| {
        let mut units = [0u16; 260];
        for (place, unit) in units[..259].iter_mut().zip(text.encode_utf16()) {
            *place = unit;
        }
        units
    };
    let description = DROPDESCRIPTION {
        r#type: image,
        szMessage: wide(message),
        szInsert: wide(&insert),
    };
    // SAFETY: vùng nhớ cấp đúng cỡ rồi mới ghi; `SetData` nhận thì nó giữ, không thì tự giải phóng.
    unsafe {
        let format = FORMATETC {
            cfFormat: RegisterClipboardFormatW(CFSTR_DROPDESCRIPTION) as u16,
            ..FILES
        };
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of::<DROPDESCRIPTION>()) else {
            return;
        };
        let place = GlobalLock(memory).cast::<DROPDESCRIPTION>();
        if place.is_null() {
            let _ = GlobalFree(Some(memory));
            return;
        }
        place.write_unaligned(description);
        let _ = GlobalUnlock(memory);
        let medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: memory },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        };
        if data.SetData(&format, &medium, true).is_err() {
            let _ = GlobalFree(Some(memory));
        }
    }
}

/// Chuột đang ở trên cái gì, và thư mục sẽ nhận file.
fn look(ui: Ui, at: POINT) -> Option<(Spot, PathBuf)> {
    // SAFETY: hàm không có điều kiện gì.
    let window = unsafe { WindowFromPoint(at) };
    if window == ui.list {
        let row = list::row_at(ui, at);
        if let Some((row, (target, _))) = row
            .and_then(|row| Some((row, list::at(row)?)))
            .filter(|(_, (target, _))| target.is_dir && !place::is_bin(&list::folder()))
        {
            return Some((Spot::Row(row), target.path));
        }
        // Danh sách chưa phải của thư mục đang mở, hoặc là kết quả tìm ở nhiều nơi: không đoán.
        return with(|app| {
            let folder = app.folder();
            (folder == list::folder() && !app.view().is_deep()).then_some((Spot::Plain, folder))
        })?;
    }
    if window == ui.places {
        let (item, index) = places::row_at(ui, at)?;
        let path = with(|app| app.places.get(index)?.path.clone())??;
        return Some((Spot::Place(item.0), path));
    }
    if window == ui.tabs {
        let index = notify::tab_at(ui, at);
        let path = with(|app| Some(app.tabs.get(index)?.path().to_owned()))??;
        return Some((Spot::Tab(index), path));
    }
    if window == ui.crumbs {
        return Some((Spot::Plain, crumbs::folder_at(ui.crumbs, at)?));
    }
    None
}

fn mark(ui: Ui, old: Option<Spot>, new: Option<Spot>) {
    if old == new {
        return;
    }
    list::mark_drop(
        ui,
        match new {
            Some(Spot::Row(row)) => Some(row),
            _ => None,
        },
    );
    if matches!(old, Some(Spot::Place(_))) || matches!(new, Some(Spot::Place(_))) {
        places::mark_drop(
            ui,
            match new {
                Some(Spot::Place(item)) => Some(windows::Win32::UI::Controls::HTREEITEM(item)),
                _ => None,
            },
        );
    }
    for (spot, on) in [(old, 0), (new, 1)] {
        if let Some(Spot::Tab(index)) = spot {
            send(ui.tabs, TCM_HIGHLIGHTITEM, index, on);
        }
    }
}

/// Kéo tới gần mép trên hay mép dưới thì cuộn.
fn scroll(ui: Ui, at: POINT) -> bool {
    // SAFETY: các biến cục bộ; control còn sống.
    let (window, area, y) = unsafe {
        let window = WindowFromPoint(at);
        if window != ui.list && window != ui.places {
            return false;
        }
        let (mut area, mut point) = (RECT::default(), at);
        let _ = GetClientRect(window, &mut area);
        let _ = ScreenToClient(window, &mut point);
        (window, area, point.y)
    };
    let mut row = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    let top = send(ui.list, LVM_GETTOPINDEX, 0, 0) as usize;
    let has_row = send(ui.list, LVM_GETITEMRECT, top, &raw mut row as isize) != 0;
    // Dạng lưới có ô cao: chỉ cuộn khi chuột tới sát mép.
    let has_row = has_row && !thumbs::is_open();
    let height = if has_row { row.bottom - row.top } else { 24 };
    // Dòng tiêu đề cột nằm trên dòng đầu.
    let start = if window == ui.list && has_row {
        row.top
    } else {
        0
    };
    let down = if y < start + height {
        false
    } else if y > area.bottom - height {
        true
    } else {
        return false;
    };
    if window == ui.list {
        let step = if down { height } else { -height };
        send(ui.list, LVM_SCROLL, 0, step as isize);
    } else {
        let step = if down { SB_LINEDOWN } else { SB_LINEUP };
        send(ui.places, WM_VSCROLL, step.0 as usize, 0);
    }
    true
}

fn keys(state: MODIFIERKEYS_FLAGS) -> Keys {
    Keys {
        control: state.contains(MK_CONTROL),
        shift: state.contains(MK_SHIFT),
        // SAFETY: hàm không có điều kiện gì.
        alt: unsafe { GetKeyState(VK_MENU.0.into()) } < 0,
    }
}

fn effect_of(action: Action) -> DROPEFFECT {
    match action {
        Action::Copy => DROPEFFECT_COPY,
        Action::Move => DROPEFFECT_MOVE,
    }
}

impl Hover {
    fn new(data: &IDataObject) -> Self {
        let own = drag::dragged();
        let sources = if own.is_empty() {
            files_of(data)
        } else {
            own.into_iter().map(|target| target.path).collect()
        };
        let now = Instant::now();
        Self {
            data: data.clone(),
            texts: texts(&sources),
            sources,
            right_button: false,
            at: (0, 0),
            spot: None,
            folder: None,
            same_drive: None,
            tab_since: now,
            scrolled: now,
            described: None,
        }
    }

    fn allowed(&self, folder: &Path, source: DROPEFFECT) -> Allowed {
        if place::is_virtual(folder) {
            // Thả vào Thùng rác là xóa, chỉ làm với các mục đang xem trong QCfile.
            let can_move = place::is_bin(folder) && !drag::dragged().is_empty();
            return Allowed::only_move(can_move);
        }
        Allowed::new(
            &self.texts,
            &folder.to_string_lossy(),
            source.contains(DROPEFFECT_COPY),
            source.contains(DROPEFFECT_MOVE),
        )
    }

    /// Mọi mục đều cùng ổ với `folder`. Khác chữ cái ổ đĩa thì biết ngay, không phải đọc ổ.
    fn is_same_drive(&mut self, folder: &Path) -> bool {
        if let Some((known, same)) = &self.same_drive
            && known == folder
        {
            return *same;
        }
        let letter = drive_letter(&folder.to_string_lossy());
        // Các mục kéo cùng lúc hầu như luôn chung thư mục: hỏi mỗi thư mục một lần.
        let mut parents: Vec<&Path> = self.sources.iter().filter_map(|p| p.parent()).collect();
        parents.dedup();
        let same = self.texts.iter().all(|text| drive_letter(text) == letter)
            && parents.iter().all(|parent| volume::same(parent, folder));
        self.same_drive = Some((folder.to_owned(), same));
        same
    }

    fn choose(
        &mut self,
        folder: &Path,
        state: MODIFIERKEYS_FLAGS,
        source: DROPEFFECT,
    ) -> Option<Action> {
        if place::is_virtual(folder) {
            let can_move = self.allowed(folder, source).can_move;
            return can_move.then_some(Action::Move);
        }
        let same_drive = self.is_same_drive(folder);
        self.allowed(folder, source).choose(keys(state), same_drive)
    }

    /// Chuột vừa di chuyển, hoặc vẫn đứng yên một lúc. Trả về việc sẽ làm nếu thả ở đây.
    fn over(
        &mut self,
        ui: Ui,
        state: MODIFIERKEYS_FLAGS,
        at: POINT,
        source: DROPEFFECT,
    ) -> DROPEFFECT {
        // Lúc thả thì nút chuột đã nhả, nên phải nhớ từ trước.
        self.right_button = state.contains(MK_RBUTTON);
        if self.sources.is_empty() {
            return DROPEFFECT_NONE;
        }
        if self.scrolled.elapsed() > SCROLL_STEP && scroll(ui, at) {
            self.scrolled = Instant::now();
        }
        let (spot, folder) = look(ui, at).unzip();
        if spot != self.spot {
            mark(ui, self.spot, spot);
            self.spot = spot;
            self.tab_since = Instant::now();
        }
        if let Some(Spot::Tab(index)) = spot
            && self.tab_since.elapsed() > HOLD
        {
            self.tab_since = Instant::now();
            with(|app| app.switch_tab(index));
            send(ui.tabs, TCM_HIGHLIGHTITEM, index, 1);
        }
        self.at = (at.x, at.y);
        self.folder.clone_from(&folder);
        let action = folder.as_ref().and_then(|folder| {
            let action = self.choose(folder, state, source);
            // Kéo bằng nút phải trong chính thư mục đó vẫn mở menu để chép được.
            action.or_else(|| {
                (self.right_button && self.allowed(folder, source).can_copy).then_some(Action::Copy)
            })
        });
        let now = action.zip(folder);
        if now != self.described {
            let shown = now.as_ref().filter(|_| !self.right_button);
            describe(&self.data, shown.map(|(action, path)| (*action, &**path)));
            self.described = now;
        }
        action.map_or(DROPEFFECT_NONE, effect_of)
    }

    fn leave(&self, ui: Ui) {
        mark(ui, self.spot, None);
        if self.described.is_some() {
            describe(&self.data, None);
        }
    }
}

fn texts(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

/// Thả xong. Trả về việc app đưa file cần biết: với việc chuyển luôn là "không", vì QCfile tự chuyển.
/// Nếu trả lời "chuyển" thì app kia sẽ tự xóa bản gốc, có thể trước khi QCfile chép xong.
fn finish(
    ui: Ui,
    mut hover: Hover,
    state: MODIFIERKEYS_FLAGS,
    at: POINT,
    source: DROPEFFECT,
) -> DROPEFFECT {
    let seen = ((at.x, at.y) == hover.at).then(|| hover.folder.clone());
    let Some((_, folder)) = look(ui, at) else {
        return DROPEFFECT_NONE;
    };
    if seen.is_some_and(|seen| seen.as_ref() != Some(&folder)) {
        with(|app| app.say("Danh sách vừa đổi nên chưa làm gì, hãy kéo lại."));
        return DROPEFFECT_NONE;
    }
    let is_own = !drag::dragged().is_empty();
    if !is_own {
        // Có app chỉ tạo file thật vào lúc thả.
        hover.sources = files_of(&hover.data);
        hover.texts = texts(&hover.sources);
        hover.same_drive = None;
    }
    let action = if hover.right_button {
        // SAFETY: cửa sổ của luồng này. Menu chỉ tự đóng đúng khi cửa sổ đang ở trên cùng.
        let _ = unsafe { SetForegroundWindow(ui.window) };
        menus::asks_drop(ui.window, at, hover.allowed(&folder, source))
    } else {
        hover.choose(&folder, state, source)
    };
    let Some(action) = action else {
        return DROPEFFECT_NONE;
    };
    notify::cancel_edit(ui);
    // SAFETY: cửa sổ của luồng này. Hộp hỏi trùng tên phải hiện lên trên app vừa kéo.
    let _ = unsafe { SetForegroundWindow(ui.window) };
    let sources = std::mem::take(&mut hover.sources);
    let (job, effect) = match action {
        _ if place::is_bin(&folder) => (Job::Recycle(drag::dragged()), DROPEFFECT_NONE),
        Action::Copy => (Job::Copy(sources, folder), DROPEFFECT_COPY),
        Action::Move => (Job::Move(sources, folder), DROPEFFECT_NONE),
    };
    let Some(ticket) = with(|app| app.submit(job, 0)) else {
        return DROPEFFECT_NONE;
    };
    if is_own {
        return effect;
    }
    // App kia có thể xóa file tạm ngay khi hàm này trả về (7-Zip làm vậy), nên hoặc hẹn báo lại sau,
    // hoặc chờ chép xong mới trả lời.
    if let Ok(later) = hover.data.cast::<IDataObjectAsyncCapability>() {
        // SAFETY: đối tượng còn sống; `job_done` gọi EndOperation.
        let started = unsafe {
            later.GetAsyncMode().is_ok_and(|mode| mode.as_bool())
                && later.StartOperation(None::<&IBindCtx>).is_ok()
        };
        if started {
            OWED.with_borrow_mut(|owed| owed.push((ticket, later, effect)));
            return effect;
        }
    }
    while with(|app| app.finished < ticket) != Some(false) {
        match next_message(ui) {
            Ok(true) => {}
            _ => {
                // Tin thoát dành cho vòng lặp chính.
                // SAFETY: hàm không có điều kiện gì.
                unsafe { PostQuitMessage(0) };
                break;
            }
        }
    }
    effect
}

#[implement(IDropTarget)]
struct Target;

fn point(at: &POINTL) -> POINT {
    POINT { x: at.x, y: at.y }
}

fn helper(action: impl FnOnce(&IDropTargetHelper) -> Result<()>) {
    if let Some(helper) = HELPER.with_borrow(Clone::clone) {
        let _ = action(&helper);
    }
}

impl Target {
    fn over(&self, state: MODIFIERKEYS_FLAGS, at: POINT, source: DROPEFFECT) -> DROPEFFECT {
        // Lấy ra khỏi ô nhớ trong lúc làm: control có thể gọi ngược lại.
        let (Some(ui), Some(mut hover)) = (UI.get(), HOVER.take()) else {
            return DROPEFFECT_NONE;
        };
        let effect = hover.over(ui, state, at, source);
        HOVER.set(Some(hover));
        effect
    }
}

// SAFETY (cho mọi khối bên dưới): `effect` do OLE đưa, hợp lệ trong lúc gọi; đối tượng còn sống.
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        state: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let (data, at) = (data.ok()?, point(at));
        HOVER.set(Some(Hover::new(data)));
        // SAFETY: xem trên.
        unsafe {
            let result = self.over(state, at, *effect);
            *effect = result;
            let window = UI.get().map(|ui| ui.window).unwrap_or_default();
            helper(|helper| helper.DragEnter(window, data, &at, result));
        }
        Ok(())
    }

    fn DragOver(
        &self,
        state: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let at = point(at);
        // SAFETY: xem trên.
        unsafe {
            let result = self.over(state, at, *effect);
            *effect = result;
            helper(|helper| helper.DragOver(&at, result));
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some((ui, hover)) = UI.get().zip(HOVER.take()) {
            hover.leave(ui);
        }
        // SAFETY: xem trên.
        helper(|helper| unsafe { helper.DragLeave() });
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        state: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let at = point(at);
        // SAFETY: xem trên.
        unsafe {
            let source = *effect;
            // Hình đi theo chuột phải tắt trước khi hiện menu hay hộp hỏi.
            helper(|helper| helper.Drop(data.ok()?, &at, source));
            *effect = DROPEFFECT_NONE;
            if let Some((ui, hover)) = UI.get().zip(HOVER.take()) {
                hover.leave(ui);
                *effect = finish(ui, hover, state, at, source);
            }
        }
        Ok(())
    }
}
