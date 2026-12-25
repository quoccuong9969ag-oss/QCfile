//! Bài thử quan trọng nhất (PLAN.md, B8): chuỗi thao tác ngẫu nhiên không làm mất nội dung nào,
//! và hoàn tác hết thì mọi thứ trở lại như đầu. Chỉ chạy trên máy ảo của GitHub.
#![cfg(windows)]

mod chung;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    path::{Path, PathBuf},
};

use chung::{Answers, Lab, list_into, target};
use qcfile::ops::{Choice, Job};

/// Số ngẫu nhiên lặp lại được theo số khởi đầu.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % sides
    }
    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.roll(from.len())].clone()
    }
}

/// Nội dung đang nằm trong Thùng rác, đọc thẳng từ ổ chứ không hỏi app.
#[derive(Default)]
struct Bin(HashMap<PathBuf, Vec<String>>);

impl Bin {
    fn contents(&mut self) -> BTreeSet<String> {
        let mut now = HashMap::new();
        for user in fs::read_dir(r"C:\$Recycle.Bin").unwrap().flatten() {
            let Ok(items) = fs::read_dir(user.path()) else {
                continue;
            };
            for item in items.flatten() {
                if !item.file_name().to_string_lossy().starts_with("$R") {
                    continue;
                }
                let path = item.path();
                let texts = self.0.remove(&path).unwrap_or_else(|| {
                    if path.is_dir() {
                        let mut found = BTreeMap::new();
                        list_into(&path, "", &mut found);
                        found.into_values().flatten().collect()
                    } else {
                        fs::read_to_string(&path).into_iter().collect()
                    }
                });
                now.insert(path, texts);
            }
        }
        self.0 = now;
        self.0.values().flatten().cloned().collect()
    }
}

fn some_items(dice: &mut Dice, lab: &Lab) -> Vec<PathBuf> {
    let all: Vec<PathBuf> = lab
        .list()
        .into_keys()
        .map(|name| lab.0.join(name))
        .collect();
    if all.is_empty() {
        return Vec::new();
    }
    // Các mục trong cùng một thư mục, như người dùng chọn trong cửa sổ.
    let first = dice.pick(&all);
    let mut chosen: Vec<PathBuf> = all
        .into_iter()
        .filter(|path| path.parent() == first.parent() && (*path == first || dice.roll(3) == 0))
        .collect();
    chosen.sort();
    chosen
}

fn some_folder(dice: &mut Dice, lab: &Lab) -> PathBuf {
    let mut folders = vec![lab.0.clone()];
    folders.extend(
        lab.list()
            .into_iter()
            .filter(|(_, text)| text.is_none())
            .map(|(name, _)| lab.0.join(name)),
    );
    dice.pick(&folders)
}

fn run(seed: u64, bin: &mut Bin) {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let lab = Lab::new(&format!("chuoi-{seed}"));
    let names = [
        "a.txt",
        "b.txt",
        "Hóa đơn.pdf",
        r"x\a.txt",
        r"x\b.txt",
        r"x\y\a.txt",
        r"z\a.txt",
        r"z\y\c",
    ];
    for (number, name) in names.iter().enumerate() {
        lab.file(name, &format!("nd-{}-{seed}-{number}", std::process::id()));
    }
    lab.folder("trong");
    let start = lab.list();
    let expected: BTreeSet<String> = start.values().flatten().cloned().collect();
    let mut app = lab.engine(Answers::new(Choice::KeepBoth));
    let mut story = Vec::new();
    let check = |lab: &Lab, bin: &mut Bin, story: &[String]| {
        let mut have = bin.contents();
        have.extend(lab.list().into_values().flatten());
        let lost: Vec<_> = expected.difference(&have).collect();
        assert!(
            lost.is_empty(),
            "MẤT NỘI DUNG, số khởi đầu {seed}: {lost:?}\n{}",
            story.join("\n")
        );
    };
    for _ in 0..10 {
        app.ask.conflicts = vec![dice.pick(&[Choice::KeepBoth, Choice::Skip, Choice::Replace])];
        let items = some_items(&mut dice, &lab);
        let folder = some_folder(&mut dice, &lab);
        let job = match dice.roll(12) {
            0..=2 => Job::Copy(items, folder),
            3..=5 => Job::Move(items, folder),
            6..=7 => Job::Recycle(items.iter().map(|path| target(path)).collect()),
            8 if !items.is_empty() => {
                let name = dice.pick(&["a.txt", "A.TXT", "y", "mới", "b (2).txt"]);
                Job::Rename(target(&items[0]), name.into())
            }
            9 => Job::Undo,
            10 => Job::Redo,
            _ => Job::NewFolder(folder),
        };
        story.push(format!("{job:?} khi trùng: {:?}", app.ask.conflicts[0]));
        let report = app.run(job);
        story.push(format!("  -> {} {:?}", report.message, report.problems));
        check(&lab, bin, &story);
    }
    for _ in 0..40 {
        if app.labels().0.is_none() {
            break;
        }
        let report = app.run(Job::Undo);
        story.push(format!(
            "hoàn tác -> {} {:?}",
            report.message, report.problems
        ));
        assert!(
            report.problems.is_empty(),
            "Hoàn tác hỏng, số khởi đầu {seed}\n{}",
            story.join("\n")
        );
        check(&lab, bin, &story);
    }
    assert_eq!(
        lab.list(),
        start,
        "Hoàn tác hết mà không giống ban đầu, số khởi đầu {seed}\n{}",
        story.join("\n")
    );
}

/// `QC_CHUOI=từ-tới` để chia việc hoặc chạy lại một chuỗi hỏng.
#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn chuoi_ngau_nhien() {
    let range = env::var("QC_CHUOI").unwrap_or("1-500".into());
    let (from, to) = range.split_once('-').unwrap();
    let mut bin = Bin::default();
    let mut done = 0;
    for seed in from.parse::<u64>().unwrap()..=to.parse().unwrap() {
        run(seed, &mut bin);
        done += 1;
    }
    println!("ĐO | Chuỗi ngẫu nhiên không mất nội dung: {done}");
    assert!(Path::new(r"C:\$Recycle.Bin").exists());
}
