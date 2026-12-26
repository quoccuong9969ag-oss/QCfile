//! Đổi tên nhiều mục, Thùng rác, tìm theo nội dung, chi tiết trong file, trên Windows thật. Chỉ chạy
//! trên máy ảo của GitHub.
#![cfg(windows)]

mod chung;

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{Duration, Instant, SystemTime},
};

use chung::{Answers, Lab, engine, read, target};
use qcfile::{
    list::{bin, content, details, filter, search, tree},
    model::{
        entry::{Column, Entry},
        view::{Big, Find, Type, View, When, arrange},
    },
    ops::{Choice, Job, Report, Target},
    win::{days, volume},
};

fn keep() -> Answers {
    Answers::new(Choice::KeepBoth)
}

fn ok(report: Report) -> Report {
    assert!(report.problems.is_empty(), "{report:?}");
    report
}

fn many(lab: &Lab, names: &[(&str, &str)]) -> Vec<(Target, String)> {
    names
        .iter()
        .map(|(old, new)| (target(&lab.at(old)), (*new).to_owned()))
        .collect()
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn doi_ten_nhieu_muc() {
    let lab = Lab::new("doi-nhieu");
    for name in ["1.txt", "2.txt", "3.txt", "x.txt"] {
        lab.file(name, name);
    }
    lab.file(r"Thư mục\trong.txt", "trong");
    let before = lab.list();
    let mut app = lab.engine(keep());

    // Tên mới của mục này là tên cũ của mục sau.
    let chain = [
        ("1.txt", "2.txt"),
        ("2.txt", "3.txt"),
        ("3.txt", "4.txt"),
        ("Thư mục", "THƯ MỤC"),
    ];
    let report = ok(app.run(Job::RenameMany(many(&lab, &chain))));
    assert_eq!(report.created.len(), 4);
    for (name, text) in [("2.txt", "1.txt"), ("3.txt", "2.txt"), ("4.txt", "3.txt")] {
        assert_eq!(read(lab.at(name)).as_deref(), Some(text));
    }
    assert!(!lab.at("1.txt").exists());
    assert!(lab.list().contains_key("THƯ MỤC"));
    // Cả lượt là một lần hoàn tác.
    ok(app.run(Job::Undo));
    assert_eq!(lab.list(), before);

    // Đổi vòng quanh cho nhau.
    let ring = [("1.txt", "2.txt"), ("2.txt", "3.txt"), ("3.txt", "1.txt")];
    ok(app.run(Job::RenameMany(many(&lab, &ring))));
    assert_eq!(read(lab.at("1.txt")).as_deref(), Some("3.txt"));
    assert_eq!(read(lab.at("2.txt")).as_deref(), Some("1.txt"));
    assert_eq!(lab.list().len(), before.len(), "sót tên tạm");
    ok(app.run(Job::Undo));
    assert_eq!(lab.list(), before);

    // Tên đã có mục khác giữ: mục đó không bị đè, các mục còn lại vẫn đổi.
    let taken = [("1.txt", "x.txt"), ("2.txt", "y.txt")];
    let report = app.run(Job::RenameMany(many(&lab, &taken)));
    assert_eq!(report.problems.len(), 1, "{report:?}");
    assert_eq!(read(lab.at("x.txt")).as_deref(), Some("x.txt"));
    assert_eq!(read(lab.at("1.txt")).as_deref(), Some("1.txt"));
    assert_eq!(read(lab.at("y.txt")).as_deref(), Some("2.txt"));
    ok(app.run(Job::Undo));
    assert_eq!(lab.list(), before);

    for index in 0..1000 {
        lab.file(&format!("ảnh {index}.jpg"), "");
    }
    let names: Vec<_> = (0..1000)
        .map(|index| {
            let old = lab.at(&format!("ảnh {index}.jpg"));
            (target(&old), format!("Đà Lạt {index:03}.jpg"))
        })
        .collect();
    let start = Instant::now();
    ok(app.run(Job::RenameMany(names)));
    println!("ĐO | đổi tên 1.000 file: {:?}", start.elapsed());
}

fn in_bin(folder: &Path) -> Vec<Entry> {
    let mut entries = bin::read().unwrap();
    entries.retain(|entry| Path::new(&entry.place()).starts_with(folder));
    entries.sort_by_key(Entry::title);
    entries
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn thung_rac() {
    let lab = Lab::new("thung-rac");
    let mut app = lab.engine(keep());
    let first = lab.file(r"sâu\Hóa đơn.txt", "cũ");
    lab.file(r"sâu\Bản vẽ\a.txt", "a");
    let items = vec![target(&first), target(&lab.at(r"sâu\Bản vẽ"))];
    ok(app.run(Job::Recycle(items)));
    let found = in_bin(&lab.0);
    let titles: Vec<_> = found.iter().map(Entry::title).collect();
    assert_eq!(titles, ["Bản vẽ", "Hóa đơn.txt"]);
    assert!(found[0].is_dir() && !found[1].is_dir());
    assert_eq!(found[1].place(), lab.at("sâu").to_string_lossy());
    assert!(found.iter().all(|entry| entry.modified >= days().today));
    let paths: Vec<PathBuf> = found.iter().map(|e| PathBuf::from(&e.name)).collect();
    assert!(paths.iter().all(|path| bin::holds(path)));

    // Chỗ cũ đã có file cùng tên, và thư mục cũ đã mất: không đè, tạo lại thư mục.
    lab.file(r"sâu\Hóa đơn.txt", "mới");
    ok(app.run(Job::Restore(vec![paths[1].clone()])));
    assert_eq!(read(&first).as_deref(), Some("mới"));
    assert_eq!(read(lab.at(r"sâu\Hóa đơn (2).txt")).as_deref(), Some("cũ"));
    fs::remove_dir_all(lab.at("sâu")).unwrap();
    ok(app.run(Job::Restore(vec![paths[0].clone()])));
    assert_eq!(read(lab.at(r"sâu\Bản vẽ\a.txt")).as_deref(), Some("a"));
    assert!(in_bin(&lab.0).is_empty());
    let report = app.run(Job::Restore(paths));
    assert_eq!(report.problems.len(), 1, "mục không còn thì phải báo");

    // Xóa hẳn: chế độ thử từ chối, tắt đi thì hỏi trước.
    let (one, two) = (lab.file("1.txt", "1"), lab.file("2.txt", "2"));
    ok(app.run(Job::Recycle(vec![target(&one), target(&two)])));
    let first = PathBuf::from(&in_bin(&lab.0)[0].name);
    assert!(
        !app.run(Job::EraseBinned(vec![first.clone()]))
            .problems
            .is_empty()
    );
    assert!(!app.run(Job::EmptyBin).problems.is_empty());
    let mut free = engine(&[], keep());
    ok(free.run(Job::EraseBinned(vec![first.clone()])));
    assert_eq!(free.ask.asked.len(), 1);
    assert_eq!(in_bin(&lab.0).len(), 2, "đã từ chối mà vẫn xóa");
    free.ask.forever = true;
    ok(free.run(Job::EraseBinned(vec![first])));
    let left: Vec<_> = in_bin(&lab.0).iter().map(Entry::title).collect();
    assert_eq!(left, ["2.txt"]);
    assert_ne!(bin::measure().0, 0);
    ok(free.run(Job::EmptyBin));
    assert_eq!(bin::measure().0, 0);
    assert_eq!(free.run(Job::EmptyBin).message, "Thùng rác đang trống.");
}

fn pack(path: &Path, files: &[(&str, &str)]) {
    let mut packed = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, text) in files {
        let options = zip::write::SimpleFileOptions::default();
        packed.start_file(*name, options).unwrap();
        packed.write_all(text.as_bytes()).unwrap();
    }
    packed.finish().unwrap();
}

/// Tên các mục tìm được: nằm sâu bên trong, và nằm ngay trong thư mục.
fn found(folder: &Path, filter: &str, find: Find) -> (Vec<String>, Vec<String>) {
    let view = View {
        filter: filter.to_owned(),
        find,
        days: days(),
        ..View::default()
    };
    let (mut deep, mut inside) = (Vec::new(), Vec::new());
    search::search(folder, &view, &AtomicBool::new(false), &mut |part| {
        let text = |name: &std::ffi::OsString| name.to_string_lossy().into_owned();
        deep.extend(part.entries.iter().map(|entry| text(&entry.name)));
        inside.extend(part.inside.iter().map(text));
    });
    deep.sort();
    inside.sort();
    (deep, inside)
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn tim_trong_noi_dung() {
    let lab = Lab::new("noi-dung");
    let content = Find {
        content: true,
        ..Find::default()
    };
    lab.file("ngay-day.txt", "Tiền điện tháng Ba");
    lab.file(r"sâu\ghi chú.txt", "Tổng tiền điện là 500.000");
    lab.file(r"sâu\khac.txt", "không có gì");
    let wide: Vec<u8> = "\u{FEFF}TIỀN ĐIỆN"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(lab.at(r"sâu\rong.txt"), wide).unwrap();
    // Word hay cắt một câu thành nhiều đoạn chữ.
    pack(
        &lab.at(r"sâu\thư.docx"),
        &[(
            "word/document.xml",
            "<w:p><w:r><w:t>Tiền đi</w:t></w:r><w:r><w:t>ện</w:t></w:r></w:p>",
        )],
    );
    pack(
        &lab.at(r"sâu\bảng.xlsx"),
        &[
            (
                "xl/sharedStrings.xml",
                "<sst><si><t>Tiền điện</t></si></sst>",
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<row><c r="A1" t="s"><v>0</v></c><c r="B1"><v>735000</v></c></row>"#,
            ),
        ],
    );
    fs::write(
        lab.at(r"sâu\cu.rtf"),
        r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\f0 tien dien cu\par}",
    )
    .unwrap();
    fs::write(lab.at(r"sâu\in.pdf"), pdf("tien dien in")).unwrap();
    for name in ["cu.rtf", "in.pdf"] {
        let extension = &name[name.len() - 3..];
        let text = content::text(&lab.at("sâu").join(name), extension, 1 << 20);
        println!("CKT | chữ trong {name}: {text:?}");
    }
    let text = filter::text(&lab.at(r"sâu\in.pdf"), "pdf");
    println!("CKT | bộ lấy chữ PDF: {text:?}");
    let (deep, inside) = found(&lab.0, "tien dien", content);
    assert_eq!(inside, ["ngay-day.txt"]);
    for name in [
        "ghi chú.txt",
        "rong.txt",
        "thư.docx",
        "bảng.xlsx",
        "cu.rtf",
        "in.pdf",
    ] {
        assert!(deep.contains(&format!(r"sâu\{name}")), "{name}: {deep:?}");
    }
    assert!(!deep.contains(&r"sâu\khac.txt".to_owned()));
    assert_eq!(found(&lab.0, "735000", content).0, [r"sâu\bảng.xlsx"]);
    // Không bật tìm nội dung thì chỉ xem tên.
    assert!(found(&lab.0, "tien dien", Find::default()).0.is_empty());
}

/// PDF một trang, một dòng chữ.
fn pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let parts = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut out = "%PDF-1.4\n".to_owned();
    let mut table = String::new();
    for (index, part) in parts.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{part}\nendobj\n", index + 1);
    }
    let start = out.len();
    out += &format!(
        "xref\n0 6\n0000000000 65535 f \n{table}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n"
    );
    out.into_bytes()
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn tim_theo_ngay_co_loai() {
    let lab = Lab::new("ngay-co");
    let year = Duration::from_secs(366 * 24 * 3600);
    for (name, size, age) in [
        ("cu.pdf", 10, year * 2),
        ("moi.pdf", 2 << 20, Duration::ZERO),
    ] {
        let path = lab.file(&format!(r"sâu\{name}"), &"a".repeat(size));
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - age).unwrap();
    }
    lab.file(r"sâu\ảnh.jpg", "a");
    let find = |when, big, kind| {
        let find = Find {
            when,
            big,
            kind,
            ..Find::default()
        };
        found(&lab.0, "", find).0
    };
    assert_eq!(find(Some(When::Older), None, None), [r"sâu\cu.pdf"]);
    let new = find(Some(When::Today), None, Some(Type::Document));
    assert_eq!(new, [r"sâu\moi.pdf"]);
    assert_eq!(find(None, Some(Big::Medium), None), [r"sâu\moi.pdf"]);
    assert_eq!(find(None, None, Some(Type::Picture)), [r"sâu\ảnh.jpg"]);

    // Chia nhóm theo ngày sửa, bằng ngày giờ thật của máy.
    let view = View {
        group: Some(Column::Modified),
        days: days(),
        ..View::default()
    };
    let entries = qcfile::list::read(&lab.at("sâu")).unwrap();
    let headings = arrange(&entries, &view).1;
    assert_eq!(headings, ["Lâu hơn nữa", "Hôm nay"]);
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn chi_tiet_va_o_dia() {
    let lab = Lab::new("chi-tiet");
    // Ảnh BMP 3 x 2 điểm.
    let mut picture = vec![0; 54 + 24];
    picture[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, 78u32), (10, 54), (14, 40), (18, 3), (22, 2), (34, 24)] {
        picture[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    (picture[26], picture[28]) = (1, 24);
    fs::write(lab.at("anh.bmp"), picture).unwrap();
    assert_eq!(details::read(&lab.at("anh.bmp")).pixels, (3, 2));
    // Nhạc WAV dài hai giây.
    let mut sound = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    for value in [16u32, 1 | 1 << 16, 8000, 8000, 1 | 8 << 16] {
        sound.extend(value.to_le_bytes());
    }
    sound.extend(b"data");
    sound.extend(16_000u32.to_le_bytes());
    sound.extend([128; 16_000]);
    let length = (sound.len() as u32 - 8).to_le_bytes();
    sound[4..8].copy_from_slice(&length);
    fs::write(lab.at("nhac.wav"), sound).unwrap();
    assert_eq!(details::read(&lab.at("nhac.wav")).length, 2);
    // Người viết của file Word.
    pack(
        &lab.at("thư.docx"),
        &[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="r2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#,
            ),
            (
                "word/document.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p/></w:body></w:document>"#,
            ),
            (
                "docProps/core.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator>Ban Mau</dc:creator></cp:coreProperties>"#,
            ),
        ],
    );
    let author = details::read(&lab.at("thư.docx")).author;
    println!("CKT | tác giả file Word: {author:?}");
    assert_eq!(author, "Ban Mau");
    let none = details::read(&lab.file("a.txt", "a"));
    assert_eq!(
        (none.pixels, none.length, none.author),
        ((0, 0), 0, String::new())
    );

    lab.folder(r"cây\b");
    lab.folder(r"cây\A\trong");
    lab.file(r"cây\file.txt", "");
    let branches = tree::branches(&lab.at("cây"), false);
    assert_eq!(branches, [("A".into(), true), ("b".into(), false)]);
    let drives = volume::drives();
    let main = drives.iter().find(|drive| drive.root == Path::new(r"C:\"));
    let main = main.expect("thiếu ổ C");
    assert!(main.total > 0 && main.free <= Some(main.total));
}
