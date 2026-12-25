//! Tháo ổ đích khi đang chuyển, như rút USB: file nào cũng phải còn đủ ở nguồn hoặc ở đích.
#![cfg(windows)]

mod chung;

use std::{env, fs, path::Path, process::Command, thread, time::Duration};

use chung::{Answers, Lab, disk, engine};
use qcfile::ops::{Choice, Job};

const COUNT: usize = 80;
const SIZE: usize = 4 << 20;

fn image(command: &str) -> bool {
    let file = Path::new(&env::var("RUNNER_TEMP").unwrap()).join("QC_DISK_NTFS.vhdx");
    let script = format!("{command}-DiskImage -ImagePath '{}'", file.display());
    let done = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .env_remove("PSModulePath")
        .output()
        .unwrap();
    println!("{command}: {}", String::from_utf8_lossy(&done.stderr));
    done.status.success()
}

/// File thứ `index` còn nguyên ở thư mục này không.
fn is_whole(folder: &Path, index: usize) -> bool {
    fs::read(folder.join(format!("{index}.bin")))
        .is_ok_and(|data| data.len() == SIZE && data.iter().all(|byte| *byte == index as u8 + 1))
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn thao_o_giua_chung() {
    let lab = Lab::new("thao-o");
    let far = disk("QC_DISK_NTFS");
    let source = lab.folder("nguon");
    for index in 0..COUNT {
        fs::write(
            source.join(format!("{index}.bin")),
            vec![index as u8 + 1; SIZE],
        )
        .unwrap();
    }
    let target = far.join("nguon");
    let seen = target.clone();
    let pulling = thread::spawn(move || {
        while fs::read_dir(&seen).map_or(0, Iterator::count) < 3 {
            thread::sleep(Duration::from_millis(1));
        }
        image("Dismount")
    });
    let mut app = engine(&[], Answers::new(Choice::KeepBoth));
    let report = app.run(Job::Move(vec![source.clone()], far.clone()));
    let pulled = pulling.join().unwrap();
    println!("CKT | tháo ổ giữa chừng | tháo được: {pulled}, {report:?}");
    assert!(image("Mount"));
    for _ in 0..100 {
        if far.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let at_source = (0..COUNT).filter(|index| is_whole(&source, *index)).count();
    let lost: Vec<usize> = (0..COUNT)
        .filter(|index| !is_whole(&source, *index) && !is_whole(&target, *index))
        .collect();
    println!("CKT | sau khi gắn lại | còn ở nguồn {at_source}/{COUNT}, mất {lost:?}");
    assert!(lost.is_empty());
    assert!(pulled);
    assert!(
        at_source == 0 || !report.problems.is_empty(),
        "còn sót mà không báo"
    );
}
