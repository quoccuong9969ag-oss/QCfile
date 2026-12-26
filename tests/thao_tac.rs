//! Từng thao tác của app, chạy trên Windows thật (PLAN.md, B8). Chỉ chạy trên máy ảo của GitHub.
#![cfg(windows)]

mod chung;

use std::{
    fs,
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::AtomicBool, mpsc},
    time::{Duration, Instant},
};

use chung::{Answers, Lab, disk, engine, read, target};
use qcfile::{
    list::{self, watch::Watch},
    model::view::{View, arrange},
    ops::{Choice, Job, Report, own},
    win::verbatim,
};

fn keep() -> Answers {
    Answers::new(Choice::KeepBoth)
}

fn ok(report: Report) -> Report {
    assert!(report.problems.is_empty(), "{report:?}");
    report
}

fn junction(link: &Path, to: &Path) {
    let done = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(to)
        .output()
        .unwrap();
    assert!(done.status.success());
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn doi_ten() {
    let lab = Lab::new("doi-ten");
    let file = lab.file("a.txt", "a");
    lab.file("b.txt", "b");
    let mut app = lab.engine(keep());
    let refused = app.run(Job::Rename(target(&file), "b.txt".into()));
    assert!(!refused.problems.is_empty());
    assert!(
        !app.run(Job::Rename(target(&file), "a:b".into()))
            .problems
            .is_empty()
    );
    ok(app.run(Job::Rename(target(&file), "Đổi.pdf".into())));
    assert_eq!(read(lab.at("Đổi.pdf")).as_deref(), Some("a"));
    ok(app.run(Job::Rename(target(&lab.at("Đổi.pdf")), "ĐỔI.pdf".into())));
    assert!(lab.list().contains_key("ĐỔI.pdf"), "{:?}", lab.list());
    ok(app.run(Job::Undo));
    ok(app.run(Job::Undo));
    assert_eq!(read(&file).as_deref(), Some("a"));
    ok(app.run(Job::Redo));
    assert_eq!(read(lab.at("Đổi.pdf")).as_deref(), Some("a"));
    // Đổi đuôi khi Explorer đang ẩn đuôi file: không được thành `y.pdf.txt`.
    let other = lab.file("x.txt", "x");
    ok(app.run(Job::Rename(target(&other), "y.pdf".into())));
    assert_eq!(read(lab.at("y.pdf")).as_deref(), Some("x"));
    ok(app.run(Job::Undo));
    // Tên cũ đã có file khác: không hoàn tác, không đè.
    lab.file("a.txt", "khac");
    assert!(!app.run(Job::Undo).problems.is_empty());
    assert_eq!(read(&file).as_deref(), Some("khac"));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn tao_thu_muc() {
    let lab = Lab::new("tao");
    let mut app = lab.engine(keep());
    let first = ok(app.run(Job::NewFolder(lab.0.clone())));
    let second = ok(app.run(Job::NewFolder(lab.0.clone())));
    assert_eq!(second.created, [lab.at("Thư mục mới (2)")]);
    lab.file(r"Thư mục mới\trong.txt", "x");
    ok(app.run(Job::Undo));
    assert!(
        !app.run(Job::Undo).problems.is_empty(),
        "thư mục đã có đồ thì giữ lại"
    );
    assert!(first.created[0].exists());
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn vung_thu_va_vung_cam() {
    let lab = Lab::new("vung");
    let inside = lab.folder("thu");
    let outside = lab.file(r"ngoai\canh.txt", "phai con");
    let mut app = engine(&[&inside], keep());
    assert!(
        !app.run(Job::Recycle(vec![target(&outside)]))
            .problems
            .is_empty()
    );
    assert!(
        !app.run(Job::Move(vec![outside.clone()], inside.clone()))
            .problems
            .is_empty()
    );
    assert!(outside.exists());
    // Chép từ ngoài vào thì được.
    ok(app.run(Job::Copy(vec![outside.clone()], inside.clone())));
    assert_eq!(read(inside.join("canh.txt")).as_deref(), Some("phai con"));
    // Junction dẫn ra ngoài.
    let link = inside.join("lien-ket");
    junction(&link, &lab.at("ngoai"));
    assert!(
        !app.run(Job::Recycle(vec![target(&link.join("canh.txt"))]))
            .problems
            .is_empty()
    );
    assert!(!app.run(Job::NewFolder(link.clone())).problems.is_empty());
    assert!(
        !app.run(Job::Copy(vec![inside.join("canh.txt")], link.clone()))
            .problems
            .is_empty()
    );
    // Xóa chính junction chỉ mất liên kết.
    ok(app.run(Job::Recycle(vec![target(&link)])));
    assert_eq!(read(&outside).as_deref(), Some("phai con"));

    let mut app = engine(
        &[],
        Answers {
            forever: true,
            ..keep()
        },
    );
    for path in [r"C:\Windows\notepad.exe", r"C:\Program Files", r"C:\Users"] {
        let path = PathBuf::from(path);
        assert!(
            !app.run(Job::Recycle(vec![target(&path)]))
                .problems
                .is_empty()
        );
        assert!(
            !app.run(Job::DeleteForever(vec![target(&path)]))
                .problems
                .is_empty()
        );
        assert!(path.exists());
    }
    // Các thư mục thật của tài khoản trên máy này, khi chế độ thử tắt.
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let system = [
        profile.clone(),
        profile.join("Desktop"),
        profile.join("Documents"),
        profile.join("Downloads"),
        profile.join("AppData"),
        profile.join(r"AppData\Local"),
        PathBuf::from(r"C:\ProgramData"),
        PathBuf::from(r"C:\Program Files (x86)"),
        PathBuf::from(r"C:\Windows\System32"),
        std::env::current_exe().unwrap(),
    ];
    let mut checked = 0;
    for path in system.iter().filter(|path| path.exists()) {
        checked += 1;
        let rename = Job::Rename(target(path), "doi-ten".into());
        let moved = Job::Move(vec![path.clone()], lab.0.clone());
        for job in [Job::Recycle(vec![target(path)]), rename, moved] {
            assert!(!app.run(job).problems.is_empty(), "{}", path.display());
            assert!(path.exists(), "{}", path.display());
        }
    }
    assert!(checked >= 8, "chỉ thấy {checked} thư mục hệ thống");
    for folder in [r"C:\Windows", r"C:\Program Files", r"C:\ProgramData"] {
        let report = app.run(Job::Copy(vec![outside.clone()], folder.into()));
        assert!(!report.problems.is_empty(), "{folder}");
        assert!(!Path::new(folder).join("canh.txt").exists());
    }
    let shared = PathBuf::from(r"\\localhost\C$\Windows\notepad.exe");
    assert!(
        !app.run(Job::DeleteForever(vec![target(&shared)]))
            .problems
            .is_empty()
    );
    assert!(shared.exists());
    assert!(app.ask.asked.is_empty(), "không được hỏi về mục bị cấm");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn ten_windows_doc_nham() {
    let lab = Lab::new("doc-nham");
    let plain = lab.file("foo", "thuong");
    let dotted = PathBuf::from(format!("{}.", plain.display()));
    fs::write(verbatim(&dotted), "cham").unwrap();
    let names: Vec<_> = list::read(&lab.0)
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names.len(), 2, "danh sách phải hiện cả hai: {names:?}");
    let mut app = lab.engine(Answers {
        forever: true,
        ..keep()
    });
    for job in [
        Job::Recycle(vec![target(&dotted)]),
        Job::DeleteForever(vec![target(&dotted)]),
        Job::Rename(target(&dotted), "x".into()),
        Job::Move(vec![dotted.clone()], lab.folder("dich")),
        Job::Zip(vec![dotted.clone()], lab.0.clone()),
    ] {
        assert!(!app.run(job).problems.is_empty());
    }
    assert_eq!(read(&plain).as_deref(), Some("thuong"));
    assert_eq!(read(&dotted).as_deref(), Some("cham"));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn xoa_han() {
    let lab = Lab::new("xoa-han");
    let file = lab.file("a.txt", "a");
    let chosen = target(&file);
    let mut app = lab.engine(keep());
    app.run(Job::DeleteForever(vec![chosen.clone()]));
    assert!(file.exists(), "trả lời Không mà vẫn xóa");
    app.ask.forever = true;
    fs::write(&file, "da sua sau khi chon").unwrap();
    assert!(
        !app.run(Job::DeleteForever(vec![chosen]))
            .problems
            .is_empty()
    );
    assert!(file.exists(), "file đã đổi mà vẫn xóa");
    ok(app.run(Job::DeleteForever(vec![target(&file)])));
    assert!(!file.exists());
    assert_eq!(app.run(Job::Undo).message, "Không có gì để hoàn tác.");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn file_dang_mo() {
    let lab = Lab::new("dang-mo");
    let file = lab.file("mo.txt", "a");
    let other = lab.file("khac.txt", "b");
    let hold = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&file)
        .unwrap();
    let mut app = lab.engine(keep());
    let report = app.run(Job::Recycle(vec![target(&file), target(&other)]));
    println!("Đang mở: {:?} {report:?}", app.ask.asked);
    assert!(file.exists() && !other.exists());
    assert_eq!(report.problems.len(), 1);
    assert!(
        app.ask.asked.iter().any(|a| a.starts_with("đang mở")),
        "{:?}",
        app.ask.asked
    );
    drop(hold);
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn noi_khong_co_thung_rac() {
    let lab = Lab::new("mang");
    let first = lab.file("1.txt", "1");
    lab.file("2.txt", "2");
    let text = lab.0.to_str().unwrap();
    let shared = PathBuf::from(format!(r"\\localhost\{}${}", &text[..1], &text[2..]));
    let both = || vec![target(&shared.join("1.txt")), target(&shared.join("2.txt"))];
    let mut app = engine(&[], keep());
    app.run(Job::Recycle(both()));
    assert_eq!(app.ask.asked, ["xóa hẳn NoBin 1.txt,2.txt"]);
    assert_eq!(lab.list().len(), 2, "trả lời Không mà vẫn mất file");
    // Thay file ở nơi không có Thùng rác, trả lời Không: giữ cả hai.
    let fresh = lab.file(r"nguon\1.txt", "moi");
    app.ask.conflicts = vec![Choice::Replace];
    let report = app.run(Job::Copy(vec![fresh], shared.clone()));
    assert_eq!(report.problems.len(), 1, "{report:?}");
    assert_eq!(read(&first).as_deref(), Some("1"));
    assert_eq!(read(lab.at("1 (2).txt")).as_deref(), Some("moi"));
    app.ask.forever = true;
    ok(app.run(Job::Recycle(both())));
    assert!(!first.exists());
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn trung_ten() {
    let lab = Lab::new("trung");
    let file = lab.file(r"nguon\a.txt", "moi");
    let target_folder = lab.folder("dich");
    lab.file(r"dich\a.txt", "cu");
    let before = lab.list();
    let mut app = lab.engine(Answers::new(Choice::Stop));
    app.run(Job::Copy(vec![file.clone()], target_folder.clone()));
    app.ask.conflicts = vec![Choice::Skip];
    app.run(Job::Move(vec![file.clone()], target_folder.clone()));
    assert_eq!(lab.list(), before);

    app.ask.conflicts = vec![Choice::KeepBoth];
    ok(app.run(Job::Copy(vec![file.clone()], target_folder.clone())));
    assert_eq!(read(lab.at(r"dich\a (2).txt")).as_deref(), Some("moi"));
    ok(app.run(Job::Undo));
    assert_eq!(lab.list(), before);

    for is_move in [false, true] {
        app.ask.conflicts = vec![Choice::Replace];
        let job = if is_move { Job::Move } else { Job::Copy };
        ok(app.run(job(vec![file.clone()], target_folder.clone())));
        assert_eq!(read(lab.at(r"dich\a.txt")).as_deref(), Some("moi"));
        assert_eq!(file.exists(), !is_move);
        assert_eq!(
            fs::read_dir(&target_folder).unwrap().count(),
            1,
            "sót tên tạm"
        );
        ok(app.run(Job::Undo));
        assert_eq!(lab.list(), before, "hoàn tác Thay thế, is_move={is_move}");
        ok(app.run(Job::Redo));
        assert_eq!(
            read(lab.at(r"dich\a.txt")).as_deref(),
            Some("moi"),
            "làm lại"
        );
        ok(app.run(Job::Undo));
        assert_eq!(lab.list(), before);
    }

    // Dán vào chính chỗ đó.
    let asked = app.ask.asked.len();
    ok(app.run(Job::Copy(vec![file.clone()], lab.at("nguon"))));
    assert_eq!(read(lab.at(r"nguon\a (2).txt")).as_deref(), Some("moi"));
    assert_eq!(app.ask.asked.len(), asked);
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn thu_muc_vao_chinh_no_va_gop() {
    let lab = Lab::new("gop");
    lab.file(r"a\b\1.txt", "1");
    let mut app = lab.engine(Answers::new(Choice::Merge));
    for job in [Job::Copy, Job::Move] {
        let into = job(vec![lab.at("a")], lab.at(r"A\b"));
        assert!(!app.run(into).problems.is_empty());
    }
    // Qua junction cũng là chính nó.
    junction(&lab.at("vong"), &lab.at(r"a\b"));
    let into = Job::Move(vec![lab.at("a")], lab.at("vong"));
    assert!(!app.run(into).problems.is_empty());
    fs::remove_dir(lab.at("vong")).unwrap();

    lab.file(r"dich\a\2.txt", "2");
    let report = ok(app.run(Job::Copy(vec![lab.at("a")], lab.at("dich"))));
    assert!(report.message.contains("không hoàn tác"), "{report:?}");
    assert_eq!(read(lab.at(r"dich\a\2.txt")).as_deref(), Some("2"));
    assert_eq!(read(lab.at(r"dich\a\b\1.txt")).as_deref(), Some("1"));
    assert_eq!(app.labels(), (None, None));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn hoan_tac_khong_lam_mat_thu_da_sua() {
    let lab = Lab::new("da-sua");
    let file = lab.file("a.txt", "a");
    lab.folder("dich");
    let mut app = lab.engine(keep());
    ok(app.run(Job::Copy(vec![file.clone()], lab.at("dich"))));
    fs::write(lab.at(r"dich\a.txt"), "da sua").unwrap();
    assert!(!app.run(Job::Undo).problems.is_empty());
    assert_eq!(read(lab.at(r"dich\a.txt")).as_deref(), Some("da sua"));

    let mut app = lab.engine(keep());
    let other = lab.file("b.txt", "b");
    ok(app.run(Job::Move(vec![other.clone()], lab.at("dich"))));
    lab.file("b.txt", "file khac");
    assert!(!app.run(Job::Undo).problems.is_empty());
    assert_eq!(read(&other).as_deref(), Some("file khac"));
    assert_eq!(read(lab.at(r"dich\b.txt")).as_deref(), Some("b"));

    // Xóa rồi lấy lại khi tên đã bị chiếm.
    let mut app = lab.engine(keep());
    ok(app.run(Job::Recycle(vec![target(&file)])));
    lab.file("a.txt", "chiem cho");
    ok(app.run(Job::Undo));
    assert_eq!(read(&file).as_deref(), Some("chiem cho"));
    assert_eq!(read(lab.at("a (2).txt")).as_deref(), Some("a"));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn sang_o_khac_va_het_cho() {
    let lab = Lab::new("o-khac");
    let far = Lab::inside(&disk("QC_DISK_NTFS"), "dich");
    lab.file(r"cay\1.txt", "mot");
    lab.file(r"cay\nho\2.txt", "hai");
    let before = lab.list();
    let mut app = engine(&[], keep());
    ok(app.run(Job::Move(vec![lab.at("cay")], far.0.clone())));
    assert_eq!(read(far.at(r"cay\nho\2.txt")).as_deref(), Some("hai"));
    ok(app.run(Job::Undo));
    assert_eq!(lab.list(), before);
    assert!(far.list().is_empty());

    // Không đủ chỗ: từ chối trước khi bắt đầu.
    let small = Lab::inside(&disk("QC_DISK_FAT32"), "dich");
    let big = lab.at("lon.bin");
    fs::write(&big, vec![7; 150 << 20]).unwrap();
    let report = app.run(Job::Move(vec![big.clone()], small.0.clone()));
    assert!(report.problems[0].contains("Ổ đích còn"), "{report:?}");
    assert!(big.exists() && small.list().is_empty());
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn duong_dan_dai() {
    let lab = Lab::new("dai");
    let mut deep = lab.at("goc");
    while deep.as_os_str().len() < 300 {
        deep.push("thu-muc-ten-dai-de-vuot-gioi-han");
    }
    fs::create_dir_all(verbatim(&deep)).unwrap();
    let file = deep.join("sau.txt");
    fs::write(verbatim(&file), "sau").unwrap();
    let mut app = lab.engine(keep());
    ok(app.run(Job::Rename(target(&file), "moi.txt".into())));
    let file = deep.join("moi.txt");
    ok(app.run(Job::Copy(vec![file.clone()], lab.folder("dich"))));
    ok(app.run(Job::Recycle(vec![target(&file)])));
    ok(app.run(Job::Undo));
    assert_eq!(read(&file).as_deref(), Some("sau"));
    ok(app.run(Job::Zip(vec![lab.at("goc")], lab.0.clone())));
    ok(app.run(Job::Unzip(lab.at("goc.zip"), lab.at("dich"))));
    assert_eq!(list::read(&deep).unwrap().len(), 1);
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn nhat_ky_viec_do_dang() {
    let lab = Lab::new("nhat-ky");
    let file = lab.file("a.txt", "a");
    let mut app = lab.engine(keep());
    ok(app.run(Job::Recycle(vec![target(&file)])));
    let text = fs::read_to_string(own::journal_file().unwrap()).unwrap();
    assert!(text.contains(file.to_str().unwrap()) && text.contains("XONG"));
    own::take_unfinished();
    // Giống như app bị tắt ngang: có dòng bắt đầu, không có dòng hết.
    let _ = own::Journal::start("Chép", &[(file.clone(), lab.at("b"))]);
    let left = own::take_unfinished();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0].items[0].0, file);
    assert!(own::take_unfinished().is_empty(), "chỉ báo một lần");
}

// ---------- ZIP ----------

fn powershell(command: &str) {
    let done = Command::new("powershell")
        .args(["-NoProfile", "-Command", command])
        // CI chạy trong PowerShell 7; để lại biến này thì bản 5 nạp nhầm module của bản 7.
        .env_remove("PSModulePath")
        .output()
        .unwrap();
    let said = [done.stdout, done.stderr].map(|text| String::from_utf8_lossy(&text).into_owned());
    assert!(done.status.success() && said[1].is_empty(), "{said:?}");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn zip_khop_voi_windows() {
    let lab = Lab::new("zip");
    lab.file(r"Hồ sơ\Hóa đơn 118.txt", "noi dung");
    lab.file(r"Hồ sơ\nhỏ\rong.txt", "");
    lab.file(r"Hồ sơ\nhỏ\lap.txt", &"lap lai ".repeat(100_000));
    lab.folder(r"Hồ sơ\trong");
    let original = {
        let mut found = Default::default();
        chung::list_into(&lab.at("Hồ sơ"), "", &mut found);
        found
    };
    let mut app = lab.engine(keep());
    ok(app.run(Job::Zip(vec![lab.at("Hồ sơ")], lab.0.clone())));
    let zip = lab.at("Hồ sơ.zip");
    assert!(fs::metadata(&zip).unwrap().len() < 50_000, "chưa nén");

    let by_app = ok(app.run(Job::Unzip(zip.clone(), lab.0.clone()))).created[0].clone();
    assert_eq!(by_app, lab.at("Hồ sơ (2)"));
    let same = |folder: PathBuf| {
        let mut found = Default::default();
        chung::list_into(&folder, "", &mut found);
        assert_eq!(found, original, "{}", folder.display());
    };
    same(by_app.join("Hồ sơ"));
    let date = |path: PathBuf| fs::metadata(path).unwrap().modified().unwrap();
    let gap = date(lab.at(r"Hồ sơ\Hóa đơn 118.txt"))
        .duration_since(date(by_app.join(r"Hồ sơ\Hóa đơn 118.txt")))
        .unwrap_or_default();
    assert!(gap < Duration::from_secs(3), "lệch ngày sửa: {gap:?}");

    fs::copy(&zip, lab.at("app.zip")).unwrap();
    let root = lab.0.display();
    powershell(&format!("Expand-Archive '{root}\\app.zip' '{root}\\ps'"));
    let shown: Vec<String> = lab.list().into_keys().collect();
    assert!(lab.at(r"ps\Hồ sơ").is_dir(), "{shown:?}");
    same(lab.at(r"ps\Hồ sơ"));
    powershell(&format!(
        "Compress-Archive '{root}\\ps\\*' '{root}\\ps.zip'"
    ));
    let back = ok(app.run(Job::Unzip(lab.at("ps.zip"), lab.folder("nguoc")))).created[0].clone();
    assert_eq!(
        read(back.join(r"Hồ sơ\Hóa đơn 118.txt")).as_deref(),
        Some("noi dung")
    );
    assert!(
        !lab.list().keys().any(|name| name.ends_with(".tam")),
        "sót file tạm"
    );
}

/// Đổi mọi chỗ `from` trong file thành `to`, cùng độ dài.
fn patch(file: &Path, from: &[u8], to: &[u8], limit: usize) {
    assert_eq!(from.len(), to.len());
    let mut data = Vec::new();
    fs::File::open(file)
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    let places: Vec<usize> = data
        .windows(from.len())
        .enumerate()
        .filter(|(_, part)| *part == from)
        .map(|(at, _)| at)
        .take(limit)
        .collect();
    assert!(!places.is_empty());
    for at in places {
        data[at..at + to.len()].copy_from_slice(to);
    }
    fs::File::create(file).unwrap().write_all(&data).unwrap();
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn zip_xau_bi_tu_choi() {
    let lab = Lab::new("zip-xau");
    let text = "noi dung khong nen duoc nhieu 0123456789";
    lab.file(r"xx\canh.png", text); // .png được cất nguyên, không nén, nên sửa byte được
    let mut app = lab.engine(keep());
    let mut make = |name: &str| {
        ok(app.run(Job::Zip(vec![lab.at("xx")], lab.0.clone())));
        fs::rename(lab.at("xx.zip"), lab.at(name)).unwrap();
        lab.at(name)
    };
    let size = (text.len() as u32).to_le_bytes();
    let escape = make("thoat.zip");
    patch(&escape, b"xx/canh.png", b"../canh.png", 9);
    let absolute = make("tuyet-doi.zip");
    patch(&absolute, b"xx/canh.png", b"C:/canh.png", 9);
    let broken = make("hong.zip");
    patch(&broken, b"noi dung", b"noi DUNG", 1);
    let smaller = make("khai-nho.zip");
    patch(&smaller, &size, &3u32.to_le_bytes(), 9);
    let cut = make("cut.zip");
    let data = fs::read(&cut).unwrap();
    fs::write(&cut, &data[..data.len() / 2]).unwrap();

    let before = lab.list();
    for file in [escape, absolute, broken, smaller, cut] {
        let report = app.run(Job::Unzip(file.clone(), lab.0.clone()));
        println!("{}: {:?}", file.display(), report.problems);
        assert_eq!(report.problems.len(), 1, "{}", file.display());
        assert_eq!(lab.list(), before, "{} để lại đồ", file.display());
    }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn zip_dung_giua_chung_va_dau_tai_ve() {
    let lab = Lab::new("zip-dung");
    fs::write(lab.at("lon.png"), vec![1; 30 << 20]).unwrap();
    let mut app = lab.engine(keep());
    app.ask.stop_progress = true;
    let before = lab.list().len();
    assert!(
        !app.run(Job::Zip(vec![lab.at("lon.png")], lab.0.clone()))
            .problems
            .is_empty()
    );
    assert_eq!(lab.list().len(), before, "sót file nén dở");
    app.ask.stop_progress = false;
    ok(app.run(Job::Zip(vec![lab.at("lon.png")], lab.0.clone())));
    let mark = "[ZoneTransfer]\r\nZoneId=3\r\n";
    fs::write(lab.at("lon.zip:Zone.Identifier"), mark).unwrap();
    let folder = ok(app.run(Job::Unzip(lab.at("lon.zip"), lab.0.clone()))).created[0].clone();
    let copied = fs::read_to_string(folder.join("lon.png:Zone.Identifier")).unwrap();
    assert_eq!(copied, mark);
}

// ---------- Đọc thư mục ----------

fn words(query: &str) -> View {
    View {
        filter: query.to_owned(),
        ..View::default()
    }
}

fn search(folder: &Path, query: &str, show_hidden: bool) -> (Vec<String>, u64) {
    let (mut names, mut seen, mut is_done) = (Vec::new(), 0, false);
    let stop = AtomicBool::new(false);
    let view = View {
        show_hidden,
        ..words(query)
    };
    list::search::search(folder, &view, &stop, &mut |part| {
        assert!(!is_done);
        names.extend(
            part.entries
                .iter()
                .map(|e| e.name.to_str().unwrap().to_owned()),
        );
        (seen, is_done) = (part.seen, part.is_last);
        assert_eq!((part.unread, part.is_cut), (0, false));
    });
    assert!(is_done);
    names.sort();
    (names, seen)
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn tim_trong_moi_thu_muc_con() {
    let lab = Lab::new("tim");
    lab.file("Hóa đơn 0.txt", ""); // Ngay trong thư mục: danh sách đã có, không trả lại.
    lab.file(r"a\Hóa đơn 1.txt", "");
    lab.file(r"a\b\HOA DON 2.txt", "");
    lab.file(r"a\b\c\d\e\hóa đơn 5.txt", "");
    lab.file(r"a\b\khac.txt", "");
    lab.file(r"an\hoa don an.txt", "");
    lab.file(r"he thong\hoa don he thong.txt", "");
    junction(&lab.at("vong"), &lab.0);
    for (name, flags) in [("an", vec!["+h"]), ("he thong", vec!["+h", "+s"])] {
        let done = Command::new("attrib")
            .args(flags)
            .arg(lab.at(name))
            .status();
        assert!(done.unwrap().success());
    }
    let shown = [
        r"a\Hóa đơn 1.txt",
        r"a\b\HOA DON 2.txt",
        r"a\b\c\d\e\hóa đơn 5.txt",
    ];
    assert_eq!(search(&lab.0, "hoa don", false).0, shown);
    let (with_hidden, _) = search(&lab.0, "hoa don", true);
    assert_eq!(with_hidden, [&shown[..], &[r"an\hoa don an.txt"]].concat());
    // Thư mục cũng tìm được, và đường dẫn ghép lại mở đúng.
    let (folders, _) = search(&lab.0, "e", false);
    assert_eq!(folders, [r"a\b\c\d\e"]);
    assert!(lab.at(&folders[0]).is_dir());

    let stop = AtomicBool::new(true);
    list::search::search(&lab.0, &words("hoa"), &stop, &mut |_| panic!("đã dừng"));

    let start = Instant::now();
    let (_, seen) = search(
        Path::new(r"C:\Program Files (x86)\Windows Kits"),
        "qzx",
        false,
    );
    println!("ĐO | tìm trong {seen} mục: {:?}", start.elapsed());
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn nen_hai_file_trung_ten() {
    let lab = Lab::new("zip-trung");
    lab.file(r"a\So.txt", "1");
    lab.file(r"b\so.TXT", "2");
    let before = lab.list();
    let items = vec![lab.at(r"a\So.txt"), lab.at(r"b\so.TXT")];
    let report = lab.engine(keep()).run(Job::Zip(items, lab.0.clone()));
    assert!(!report.problems.is_empty(), "phải từ chối");
    assert_eq!(lab.list(), before);
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn doc_20000_file() {
    let lab = Lab::new("nhieu");
    for index in 0..20_000 {
        fs::File::create(lab.at(&format!("Hóa đơn số {index}.pdf"))).unwrap();
    }
    let time = Instant::now();
    let entries = list::read(&lab.0).unwrap();
    let read_time = time.elapsed();
    let time = Instant::now();
    let rows = arrange(&entries, &View::default()).0;
    let sort_time = time.elapsed();
    let time = Instant::now();
    let found = arrange(&entries, &words("hoa don 1999")).0;
    let filter_time = time.elapsed();
    println!("ĐO | 20.000 file: đọc {read_time:?}, sắp xếp {sort_time:?}, lọc {filter_time:?}");
    assert_eq!(rows.len(), 20_000);
    assert_eq!(entries[rows[10] as usize].name, "Hóa đơn số 10.pdf");
    assert_eq!(found.len(), 12); // 1999, 11999, 19990 tới 19999
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn theo_doi_thay_doi() {
    let lab = Lab::new("theo-doi");
    let folder = lab.folder("xem");
    let (send, receive) = mpsc::channel();
    let watch = Watch::start(&folder, move || send.send(()).unwrap()).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    lab.file(r"xem\moi.txt", "a");
    receive
        .recv_timeout(Duration::from_secs(3))
        .expect("không báo file mới");
    // App khác vẫn đổi tên được thư mục đang xem.
    fs::rename(&folder, lab.at("doi")).unwrap();
    let time = Instant::now();
    drop(watch);
    assert!(time.elapsed() < Duration::from_secs(1));
}
