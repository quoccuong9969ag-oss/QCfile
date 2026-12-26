//! Thùng rác bị tắt, hoặc nhỏ hơn file: Windows xóa hẳn mà không hỏi, app phải chặn được.
#![cfg(windows)]

mod chung;

use std::{fs, process::Command};

use chung::{Answers, Lab, disk, engine, target};
use qcfile::ops::{Choice, Job};

/// Đặt cài đặt Thùng rác của một ổ. Chỉ đụng ổ ảo do CI tạo.
fn set(letter: char, name: &str, value: u32) {
    let script = format!(
        "$id = (Get-Volume -DriveLetter {letter}).UniqueId -replace '.*(\\{{.*\\}}).*', '$1'; \
         $key = \"HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket\\Volume\\$id\"; \
         New-Item $key -Force | Out-Null; \
         New-ItemProperty $key -Name NukeOnDelete -Value 0 -PropertyType DWord -Force | Out-Null; \
         New-ItemProperty $key -Name MaxCapacity -Value 50 -PropertyType DWord -Force | Out-Null; \
         New-ItemProperty $key -Name {name} -Value {value} -PropertyType DWord -Force | Out-Null; $key"
    );
    let done = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .env_remove("PSModulePath")
        .output()
        .unwrap();
    println!(
        "{} {}",
        String::from_utf8_lossy(&done.stdout).trim(),
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(done.status.success());
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn khong_xoa_han_khi_chua_hoi() {
    let off = Lab::inside(&disk("QC_DISK_NTFS"), "tat");
    let small = Lab::inside(&disk("QC_DISK_FAT32"), "nho");
    let letter = |lab: &Lab| lab.0.to_string_lossy().chars().next().unwrap();
    set(letter(&off), "NukeOnDelete", 1);
    set(letter(&small), "MaxCapacity", 1);
    let mut failed = Vec::new();
    for (name, lab) in [
        ("Thùng rác bị tắt", &off),
        ("file lớn hơn Thùng rác", &small),
    ] {
        let file = lab.file("to.bin", "");
        fs::write(&file, vec![7; 5 << 20]).unwrap();
        let folder = lab.folder("cay");
        fs::write(folder.join("to.bin"), vec![8; 5 << 20]).unwrap();
        for item in [file, folder] {
            let mut app = engine(&[], Answers::new(Choice::KeepBoth));
            let report = app.run(Job::Recycle(vec![target(&item)]));
            let kept = item.is_file() || item.join("to.bin").is_file();
            println!(
                "CKT | {name}, {} | còn file: {kept}, đã hỏi: {:?}, {report:?}",
                item.display(),
                app.ask.asked
            );
            if !kept || app.ask.asked.is_empty() {
                failed.push(format!("{name}: {}", item.display()));
            }
        }
    }
    // Từng file thì vừa, cả lượt thì không: file thừa phải được hỏi, file đã xóa lấy lại được.
    let three: Vec<_> = (0..3)
        .map(|n| {
            let file = small.file(&format!("{n}.bin"), "");
            fs::write(&file, vec![n; 400 << 10]).unwrap();
            target(&file)
        })
        .collect();
    let mut app = engine(&[], Answers::new(Choice::KeepBoth));
    app.run(Job::Recycle(three.clone()));
    println!(
        "CKT | cả lượt lớn hơn Thùng rác | đã hỏi: {:?}",
        app.ask.asked
    );
    app.run(Job::Undo);
    let back = three.iter().filter(|target| target.path.exists()).count();
    if app.ask.asked.len() != 1 || back != 3 {
        failed.push(format!("cả lượt: còn {back} trên 3"));
    }
    for lab in [&off, &small] {
        set(letter(lab), "NukeOnDelete", 0);
    }
    assert!(failed.is_empty(), "{failed:?}");
}
