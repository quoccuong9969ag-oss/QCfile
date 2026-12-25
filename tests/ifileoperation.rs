//! Giai đoạn 0: hỏi Windows thật xem `IFileOperation` chạy ra sao (các mục [CKT] của PLAN.md).
//!
//! Chỉ chạy trên máy ảo: các bài này xóa file và để lại đồ trong Thùng rác. Mặc định bị bỏ qua,
//! và dừng ngay nếu thiếu biến `QCFILE_MAY_AO=1`. Mỗi bài chỉ đụng thư mục tạm do nó tạo.
//! Dòng bắt đầu bằng `CKT |` là kết quả, CI gom lại thành bảng.
#![cfg(windows)]

use std::{
    cell::RefCell,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use windows::{
    Win32::{
        Foundation::E_ABORT,
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            IBindCtx,
        },
        UI::Shell::{
            FILEOPERATION_FLAGS, FOF_NO_UI, FOF_RENAMEONCOLLISION, FOFX_PRESERVEFILEEXTENSIONS,
            FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IFileOperationProgressSink,
            IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
            SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement},
};

// ---------- Bộ nhận kết quả ----------

#[derive(Clone)]
struct Event {
    kind: &'static str,
    flags: u32,
    source: String,
    result: HRESULT,
    created: Option<IShellItem>,
}

thread_local! {
    /// Windows gọi bộ nhận trên đúng luồng STA đã bắt đầu thao tác. Đối tượng COM trong đây
    /// không được sang luồng khác, nên không để trong `Sink` (macro đòi `Send + Sync`).
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

#[implement(IFileOperationProgressSink)]
struct Sink {
    /// Dừng khi Windows sắp xóa hẳn thay vì đưa vào Thùng rác.
    refuse_permanent: bool,
}

impl Sink {
    fn add(
        &self,
        kind: &'static str,
        flags: u32,
        item: &Ref<IShellItem>,
        result: HRESULT,
        created: Option<&Ref<IShellItem>>,
    ) {
        let event = Event {
            kind,
            flags,
            source: item.as_ref().map(path_of).unwrap_or_default(),
            result,
            created: created.and_then(|item| item.as_ref().cloned()),
        };
        EVENTS.with_borrow_mut(|events| events.push(event));
    }
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        flags: u32,
        item: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        self.add("rename", flags, &item, result, Some(&created));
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
    fn PostMoveItem(
        &self,
        flags: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        self.add("move", flags, &item, result, Some(&created));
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
    fn PostCopyItem(
        &self,
        flags: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        self.add("copy", flags, &item, result, Some(&created));
        Ok(())
    }
    fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> Result<()> {
        self.add("pre-delete", flags, &item, HRESULT(0), None);
        if self.refuse_permanent && !recycles(flags) {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        flags: u32,
        item: Ref<IShellItem>,
        result: HRESULT,
        created: Ref<IShellItem>,
    ) -> Result<()> {
        self.add("delete", flags, &item, result, Some(&created));
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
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

fn recycles(flags: u32) -> bool {
    flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0
}

fn path_of(item: &IShellItem) -> String {
    // SAFETY: chuỗi do Windows cấp được trả lại bằng CoTaskMemFree sau khi chép.
    unsafe {
        let name = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .or_else(|_| item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING));
        name.map_or(String::new(), |name| {
            let text = String::from_utf16_lossy(name.as_wide());
            CoTaskMemFree(Some(name.0.cast()));
            text
        })
    }
}

fn item(path: impl AsRef<Path>) -> Result<IShellItem> {
    // SAFETY: chuỗi HSTRING sống tới hết câu lệnh.
    unsafe {
        SHCreateItemFromParsingName(&HSTRING::from(path.as_ref().as_os_str()), None::<&IBindCtx>)
    }
}

struct Outcome {
    events: Vec<Event>,
    result: Result<()>,
    aborted: bool,
}

impl Outcome {
    fn of(&self, kind: &str) -> Vec<&Event> {
        self.events.iter().filter(|e| e.kind == kind).collect()
    }
    fn summary(&self) -> String {
        let events: Vec<String> = self
            .events
            .iter()
            .map(|e| {
                format!(
                    "{} {} cờ={:#x} mã={:#x} mới={}",
                    e.kind,
                    leaf(&e.source),
                    e.flags,
                    e.result.0,
                    e.created
                        .as_ref()
                        .map_or("không".into(), |i| leaf(&path_of(i)).to_owned())
                )
            })
            .collect();
        format!(
            "kết quả={:?} hủy={} [{}]",
            self.result.as_ref().map_err(|e| e.code()),
            self.aborted,
            events.join("; ")
        )
    }
}

fn leaf(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Chạy một lượt thao tác, không hiện hộp thoại nào.
fn perform(
    flags: FILEOPERATION_FLAGS,
    refuse_permanent: bool,
    queue: impl FnOnce(&IFileOperation) -> Result<()>,
) -> Outcome {
    EVENTS.take();
    let sink: IFileOperationProgressSink = Sink { refuse_permanent }.into();
    // SAFETY: COM đã bật trên luồng này (`Lab::new`); mọi đối tượng sống tới hết hàm.
    let (result, aborted) = unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).unwrap();
        operation.SetOperationFlags(FOF_NO_UI | flags).unwrap();
        let cookie = operation.Advise(&sink).unwrap();
        let result = queue(&operation).and_then(|()| operation.PerformOperations());
        let aborted = operation.GetAnyOperationsAborted().unwrap().as_bool();
        operation.Unadvise(cookie).unwrap();
        (result, aborted)
    };
    Outcome {
        events: EVENTS.take(),
        result,
        aborted,
    }
}

fn recycle(path: &Path) -> Outcome {
    perform(FOFX_RECYCLEONDELETE, true, |op| unsafe {
        op.DeleteItem(&item(path)?, None)
    })
}

const KEEP_BOTH: FILEOPERATION_FLAGS =
    FILEOPERATION_FLAGS(FOF_RENAMEONCOLLISION.0 | FOFX_PRESERVEFILEEXTENSIONS.0);

fn copy(from: &Path, to: &Path) -> Outcome {
    perform(KEEP_BOTH, true, |op| unsafe {
        op.CopyItem(&item(from)?, &item(to)?, None, None)
    })
}

fn move_item(from: &IShellItem, to: &Path, name: Option<&str>) -> Outcome {
    let name = name.map(HSTRING::from);
    perform(KEEP_BOTH, true, |op| unsafe {
        let name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
        op.MoveItem(from, &item(to)?, name, None)
    })
}

// ---------- Thư mục nháp ----------

/// Đường dẫn con luôn viết bằng `\`: `SHCreateItemFromParsingName` từ chối dấu `/`.
/// Thư mục mới tạo cho một bài thử; chỉ xóa đúng thư mục đó khi xong.
struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Self {
        // `RUNNER~1` là tên ngắn; lấy tên đầy đủ để so đường dẫn không lệch.
        let temp = fs::canonicalize(env::temp_dir()).unwrap();
        let temp = temp
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\")
            .to_owned();
        Self::inside(Path::new(&temp), name)
    }
    fn inside(parent: &Path, name: &str) -> Self {
        assert_eq!(
            env::var("QCFILE_MAY_AO").as_deref(),
            Ok("1"),
            "Chỉ chạy trên máy ảo của GitHub"
        );
        // SAFETY: bật COM cho luồng của bài thử; luồng kết thúc cùng bài thử.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        let path = parent.join(format!("QCfile-thu-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap(); // Lỗi nếu đã có: không dùng lại thư mục cũ
        Self(path)
    }
    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
    fn folder(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).unwrap();
        path
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(verbatim(&self.0));
    }
}

fn verbatim(path: &Path) -> PathBuf {
    PathBuf::from(format!(r"\\?\{}", path.display()))
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn report(topic: &str, answer: &str) {
    println!("CKT | {topic} | {}", answer.replace('|', "/"));
}

fn read(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok()
}

// ---------- Các mục [CKT] ----------

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn a_xoa_vao_thung_rac_roi_lay_lai() {
    let lab = Lab::new("thung-rac");
    let file = lab.file("Hóa đơn 118.txt", "noi dung goc");
    let done = recycle(&file);
    report("Xóa file: báo gì", &done.summary());
    assert!(!file.exists());
    let before = done.of("pre-delete");
    assert!(
        before.iter().all(|e| recycles(e.flags)),
        "thiếu cờ Thùng rác"
    );
    let binned = done.of("delete")[0]
        .created
        .clone()
        .expect("psiNewlyCreated rỗng");
    report("Xóa file: chỗ trong Thùng rác", &path_of(&binned));
    assert_eq!(read(path_of(&binned)).as_deref(), Some("noi dung goc"));

    let back = move_item(&binned, &lab.0, Some("Hóa đơn 118.txt"));
    report("Lấy lại bằng MoveItem", &back.summary());
    report("Lấy lại: trong thư mục có", &format!("{:?}", names(&lab.0)));
    assert_eq!(read(&file).as_deref(), Some("noi dung goc"));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn b_lay_lai_khi_ten_da_bi_chiem() {
    let lab = Lab::new("lay-lai-trung");
    let file = lab.file("a.txt", "cu");
    let binned = recycle(&file).of("delete")[0].created.clone().unwrap();
    lab.file("a.txt", "moi");
    let back = move_item(&binned, &lab.0, Some("a.txt"));
    report("Lấy lại khi tên bị chiếm", &back.summary());
    report(
        "Lấy lại khi tên bị chiếm: có",
        &format!("{:?}", names(&lab.0)),
    );
    assert_eq!(read(&file).as_deref(), Some("moi"), "file mới bị đè");
    assert_eq!(names(&lab.0).len(), 2);
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn c_thu_muc_nhieu_file() {
    let lab = Lab::new("thu-muc");
    for name in [r"cay\1.txt", r"cay\2.txt", r"cay\con\3.txt"] {
        lab.file(name, name);
    }
    let target = lab.folder("dich");
    let copied = copy(&lab.0.join("cay"), &target);
    report("Chép thư mục 3 file: báo", &copied.summary());
    assert_eq!(
        read(target.join(r"cay\con\3.txt")).as_deref(),
        Some(r"cay\con\3.txt")
    );

    let second = lab.folder("dich2");
    let moved = move_item(&item(target.join("cay")).unwrap(), &second, None);
    report("Chuyển thư mục cùng ổ: báo", &moved.summary());
    assert!(!target.join("cay").exists());

    let deleted = recycle(&second.join("cay"));
    report("Xóa thư mục 3 file: báo", &deleted.summary());
    let binned = deleted
        .of("delete")
        .iter()
        .find(|e| leaf(&e.source) == "cay")
        .and_then(|e| e.created.clone())
        .expect("không có mục Thùng rác cho thư mục");
    move_item(&binned, &second, Some("cay"));
    assert_eq!(
        read(second.join(r"cay\con\3.txt")).as_deref(),
        Some(r"cay\con\3.txt")
    );
    report("Lấy lại cả thư mục", "đủ file, đúng nội dung");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn d_trung_ten_khong_ghi_de() {
    let lab = Lab::new("trung-ten");
    let file = lab.file(r"nguon\bao-cao.txt", "moi");
    lab.file(r"dich\bao-cao.txt", "cu");
    let target = lab.0.join("dich");
    let done = copy(&file, &target);
    report("Chép trùng tên: báo", &done.summary());
    report("Chép trùng tên: có", &format!("{:?}", names(&target)));
    assert_eq!(read(target.join("bao-cao.txt")).as_deref(), Some("cu"));
    let created = path_of(done.of("copy")[0].created.as_ref().unwrap());
    assert_eq!(
        read(&created).as_deref(),
        Some("moi"),
        "tên báo về không đúng"
    );

    lab.file(r"nguon\thu\x.txt", "x-moi");
    lab.file(r"dich\thu\x.txt", "x-cu");
    let done = copy(&lab.0.join(r"nguon\thu"), &target);
    report("Chép thư mục trùng tên: báo", &done.summary());
    report(
        "Chép thư mục trùng tên: có",
        &format!("{:?}", names(&target)),
    );
    assert_eq!(read(target.join(r"thu\x.txt")).as_deref(), Some("x-cu"));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn e_duong_dan_dai() {
    let lab = Lab::new("dai");
    let mut deep = lab.0.clone();
    while deep.as_os_str().len() < 300 {
        deep.push("thu-muc-ten-dai-de-vuot-gioi-han");
    }
    fs::create_dir_all(verbatim(&deep)).unwrap();
    let file = deep.join("sau.txt");
    fs::write(verbatim(&file), "sau").unwrap();
    let target = lab.folder("dich");

    for (label, source) in [("thường", file.clone()), (r"\\?\", verbatim(&file))] {
        match item(&source) {
            Err(error) => report(
                &format!("Đường dẫn dài, dạng {label}"),
                &format!("không mở được: {error}"),
            ),
            Ok(_) => {
                let done = copy(&source, &target);
                report(
                    &format!("Đường dẫn dài, dạng {label}: chép ra"),
                    &done.summary(),
                );
            }
        }
    }
    report(
        "Đường dẫn dài: chép ra được",
        &format!("{:?}", names(&target)),
    );

    let short = lab.file("ngan.txt", "ngan");
    let done = copy(&short, &deep);
    report("Đường dẫn dài: chép vào", &done.summary());
    report(
        "Đường dẫn dài: trong đó có",
        &format!("{:?}", names(&verbatim(&deep))),
    );

    let done = recycle(&file);
    let kept = verbatim(&file).exists();
    report(
        "Đường dẫn dài: xóa vào Thùng rác",
        &format!("còn ở chỗ cũ={kept} {}", done.summary()),
    );
    let binned = done.of("delete").first().and_then(|e| e.created.clone());
    assert!(
        kept || binned.is_some_and(|i| read(path_of(&i)).as_deref() == Some("sau")),
        "mất file"
    );
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn f_ten_ket_thuc_bang_dau_cham() {
    let lab = Lab::new("dau-cham");
    let plain = lab.file("foo", "foo thuong");
    let dotted = PathBuf::from(format!("{}.", verbatim(&plain).display()));
    fs::write(&dotted, "foo cham").unwrap();
    let state = || (read(&plain), read(&dotted));

    let normal = PathBuf::from(format!("{}.", plain.display()));
    let found = item(&normal).map(|i| path_of(&i));
    report(
        "Tên `foo.`: Windows hiểu đường dẫn thường là",
        &format!("{found:?}"),
    );
    let found = item(&dotted).map(|i| path_of(&i));
    report(
        r"Tên `foo.`: Windows hiểu dạng \\?\ là",
        &format!("{found:?}"),
    );
    let done = recycle(&normal);
    report(
        "Tên `foo.`: xóa bằng đường dẫn thường",
        &format!("còn lại (foo, foo.)={:?} {}", state(), done.summary()),
    );
    // Đúng là nguy hiểm: xóa `foo.` mà mất `foo`. App phải từ chối tên này trước khi gọi Windows.
    assert_eq!(state(), (None, Some("foo cham".to_owned())));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn g_xoa_junction_khong_dung_dich() {
    let lab = Lab::new("junction");
    let guard = lab.file(r"ngoai\canh.txt", "phai con");
    let link = lab.folder("trong").join("lien-ket");
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(lab.0.join("ngoai"))
        .output()
        .unwrap();
    assert!(made.status.success());
    let done = recycle(&lab.0.join("trong"));
    report("Xóa thư mục có junction bên trong", &done.summary());
    assert_eq!(read(&guard).as_deref(), Some("phai con"));

    let link = lab.0.join("lien-ket-2");
    Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(lab.0.join("ngoai"))
        .output()
        .unwrap();
    let done = recycle(&link);
    report("Xóa chính junction", &done.summary());
    assert_eq!(read(&guard).as_deref(), Some("phai con"));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn h_noi_khong_co_thung_rac() {
    let lab = Lab::new("mang");
    let file = lab.file("mang.txt", "mang");
    // Đường mạng trỏ về chính máy này: Windows không có Thùng rác cho ổ mạng.
    let text = file.to_str().unwrap();
    let shared = PathBuf::from(format!(r"\\localhost\{}${}", &text[..1], &text[2..]));
    assert!(shared.exists(), "không mở được {}", shared.display());

    let refused = recycle(&shared);
    report(
        "Ổ mạng, app từ chối xóa hẳn",
        &format!("còn file={} {}", file.exists(), refused.summary()),
    );
    assert!(file.exists(), "file mất dù app đã từ chối");
    assert!(refused.of("pre-delete").iter().all(|e| !recycles(e.flags)));

    let done = perform(FOFX_RECYCLEONDELETE, false, |op| unsafe {
        op.DeleteItem(&item(&shared)?, None)
    });
    report(
        "Ổ mạng, app không từ chối",
        &format!("còn file={} {}", file.exists(), done.summary()),
    );
}

// ---------- Ổ đĩa ảo: CI tạo và truyền chữ ổ ----------

fn disk(name: &str) -> PathBuf {
    PathBuf::from(format!(
        r"{}:\",
        env::var(name).unwrap_or_else(|_| panic!("thiếu {name}"))
    ))
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn i_chuyen_sang_o_khac() {
    for (label, name) in [("NTFS", "QC_DISK_NTFS"), ("FAT32", "QC_DISK_FAT32")] {
        let lab = Lab::new(&format!("khac-o-{label}"));
        let target = Lab::inside(&disk(name), "dich");
        lab.file(r"cay\1.txt", "mot");
        lab.file(r"cay\con\2.txt", "hai");
        let done = move_item(&item(lab.0.join("cay")).unwrap(), &target.0, None);
        report(&format!("Chuyển sang ổ {label}: báo"), &done.summary());
        assert_eq!(
            read(target.0.join(r"cay\con\2.txt")).as_deref(),
            Some("hai")
        );
        assert!(!lab.0.join("cay").exists());

        let file = target.0.join(r"cay\1.txt");
        let done = recycle(&file);
        report(
            &format!("Xóa trên ổ {label}"),
            &format!("còn file={} {}", file.exists(), done.summary()),
        );
        let binned = done.of("delete").first().and_then(|e| e.created.clone());
        let kept = |i: IShellItem| read(path_of(&i)).as_deref() == Some("mot");
        assert!(
            file.exists() || binned.is_some_and(kept),
            "mất hẳn mà không báo"
        );
    }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn k_het_cho_giua_chung() {
    const SIZE: usize = 30 << 20;
    let lab = Lab::new("het-cho");
    let target = Lab::inside(&disk("QC_DISK_FAT32"), "het-cho");
    let source = lab.folder("lon");
    // Năm file 30 MB, ổ đích chỉ 100 MB.
    for index in 0..5u8 {
        fs::write(source.join(format!("{index}.bin")), vec![index + 1; SIZE]).unwrap();
    }
    let done = move_item(&item(&source).unwrap(), &target.0, None);
    report("Hết chỗ khi chuyển: báo", &done.summary());
    let whole = |path: PathBuf, index: u8| {
        fs::read(path).is_ok_and(|d| d.len() == SIZE && d.iter().all(|b| *b == index + 1))
    };
    let places: Vec<(bool, bool)> = (0..5u8)
        .map(|i| {
            let name = format!("{i}.bin");
            (
                whole(source.join(&name), i),
                whole(target.0.join("lon").join(&name), i),
            )
        })
        .collect();
    report(
        "Hết chỗ: từng file còn đủ ở (nguồn, đích)",
        &format!("{places:?}"),
    );
    assert!(
        places.iter().all(|(a, b)| *a || *b),
        "mất nội dung khi hết chỗ"
    );
}
