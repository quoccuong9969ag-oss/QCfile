//! Lấy lại, xóa hẳn các mục đang ở trong Thùng rác, và dọn sạch Thùng rác.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use super::{
    Ask, Forever, Report, Why,
    engine::{DONE, Engine, exists, measure, refused},
    gate,
    own::Journal,
    undo::Step,
};
use crate::{
    list::bin::{Binned, each, measure as measure_bin},
    model::{names, place::BIN},
    win::{explain, item_path},
};

/// Tìm lại các mục người dùng đã chọn, và lý do của những mục không còn.
fn find(paths: &[PathBuf]) -> (Vec<Binned>, Vec<String>) {
    let mut wanted: HashSet<&PathBuf> = paths.iter().collect();
    let mut found = Vec::new();
    let read = each(|binned| {
        if wanted.remove(&binned.path) {
            found.push(binned);
        }
    });
    let problems = match read {
        Err(error) => vec![format!(
            "Không đọc được Thùng rác: {}.",
            explain(error.code())
        )],
        Ok(()) if wanted.is_empty() => Vec::new(),
        Ok(()) => vec![format!("{} mục không còn trong Thùng rác.", wanted.len())],
    };
    (found, problems)
}

pub fn restore<A: Ask>(engine: &mut Engine<A>, paths: &[PathBuf]) -> Report {
    let (items, mut problems) = find(paths);
    let mut steps = Vec::new();
    let mut created = Vec::new();
    for binned in items {
        match bring_back(engine, &binned, &mut steps) {
            Ok(path) => created.push(path),
            Err(reason) => problems.push(format!("{}: {reason}", binned.name)),
        }
    }
    engine.history.add("khôi phục", steps);
    Report {
        message: match &created[..] {
            [] => "Chưa khôi phục mục nào.".into(),
            [one] => format!("Đã khôi phục về {}.", one.parent().unwrap_or(one).display()),
            many => format!("Đã khôi phục {} mục về chỗ cũ.", many.len()),
        },
        problems,
        created,
        ..Default::default()
    }
}

/// Đưa một mục về thư mục cũ. Chỗ cũ đã có mục cùng tên thì thêm số, không bao giờ ghi đè.
fn bring_back<A: Ask>(
    engine: &mut Engine<A>,
    binned: &Binned,
    steps: &mut Vec<Step>,
) -> Result<PathBuf, String> {
    const WORK: &str = "Khôi phục từ Thùng rác";
    if !binned.folder.is_absolute() {
        return Err("không rõ chỗ cũ".into());
    }
    let folder = make_folder(engine, &binned.folder, steps)?;
    if let Some(reason) = names::problem(&binned.name) {
        return Err(reason.into());
    }
    let is_dir = binned.path.is_dir();
    let name = names::free(&binned.name, is_dir, |name| exists(&folder.join(name)));
    let pair = (binned.path.clone(), folder.join(&name));
    let journal = Journal::start(WORK, std::slice::from_ref(&pair));
    let outcome = engine.shell.bring_back(&binned.item, &folder, &name);
    let result = outcome
        .first()
        .filter(|event| event.is_ok())
        .and_then(|event| event.created.as_ref())
        .map(item_path)
        .ok_or_else(|| explain(outcome.first().map_or(outcome.code, |event| event.code)));
    let state = result.as_ref().err().cloned().unwrap_or(DONE.into());
    journal.end(WORK, &[(pair.0, pair.1, state)]);
    let path = result?;
    steps.push(Step::made(path.clone()));
    Ok(path)
}

/// Thư mục cũ có thể đã bị xóa: tạo lại từng cấp.
fn make_folder<A: Ask>(
    engine: &mut Engine<A>,
    folder: &Path,
    steps: &mut Vec<Step>,
) -> Result<PathBuf, String> {
    if exists(folder) {
        return gate::create_in(&engine.rules, folder);
    }
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return Err("ổ đĩa cũ không còn".into());
    };
    let parent = make_folder(engine, parent, steps)?;
    let outcome = engine.shell.new_folder(&parent, &name.to_string_lossy());
    let made = outcome
        .first()
        .filter(|event| event.is_ok())
        .and_then(|event| event.created.as_ref())
        .map(item_path)
        .ok_or("không tạo lại được thư mục cũ")?;
    steps.push(Step::made(made.clone()));
    gate::create_in(&engine.rules, &made)
}

/// Chế độ thử chỉ cho sửa trong thư mục thử, mà Thùng rác thì chung cho cả máy.
fn sandboxed<A: Ask>(engine: &Engine<A>) -> Option<Report> {
    engine.rules.sandbox.is_some().then(|| {
        refused(
            "Chưa xóa gì",
            "Chế độ thử đang bật nên không xóa được trong Thùng rác.".into(),
        )
    })
}

pub fn erase<A: Ask>(engine: &mut Engine<A>, paths: &[PathBuf]) -> Report {
    const WORK: &str = "Xóa hẳn khỏi Thùng rác";
    if let Some(report) = sandboxed(engine) {
        return report;
    }
    let (items, mut problems) = find(paths);
    let places: Vec<PathBuf> = items.iter().map(|binned| binned.path.clone()).collect();
    let total = measure(&places);
    let agreed = !items.is_empty()
        && engine.ask.delete_forever(&Forever {
            why: Why::Asked,
            names: items.iter().take(5).map(|b| b.name.clone()).collect(),
            total: items.len(),
            files: total.files,
            bytes: total.bytes,
        });
    if !agreed {
        return Report {
            message: "Chưa xóa mục nào.".into(),
            problems,
            ..Default::default()
        };
    }
    let old = |binned: &Binned| binned.folder.join(&binned.name);
    let pairs: Vec<_> = items.iter().map(|b| (b.path.clone(), old(b))).collect();
    let journal = Journal::start(WORK, &pairs);
    let handles: Vec<_> = items.iter().map(|binned| binned.item.clone()).collect();
    let outcome = engine.shell.erase_items(&handles);
    let mut log = Vec::new();
    let mut erased = 0;
    for binned in &items {
        let state = if exists(&binned.path) {
            let reason = explain(outcome.failure_code(&binned.path));
            problems.push(format!("{}: {reason}", binned.name));
            reason
        } else {
            erased += 1;
            DONE.to_owned()
        };
        log.push((binned.path.clone(), old(binned), state));
    }
    journal.end(WORK, &log);
    Report {
        message: format!("Đã xóa hẳn {erased} mục khỏi Thùng rác. Không lấy lại được."),
        problems,
        ..Default::default()
    }
}

pub fn empty<A: Ask>(engine: &mut Engine<A>) -> Report {
    const WORK: &str = "Dọn sạch Thùng rác";
    if let Some(report) = sandboxed(engine) {
        return report;
    }
    let (count, bytes) = measure_bin();
    if count == 0 {
        return Report {
            message: "Thùng rác đang trống.".into(),
            ..Default::default()
        };
    }
    let agreed = engine.ask.delete_forever(&Forever {
        why: Why::Empty,
        names: Vec::new(),
        total: count as usize,
        files: count,
        bytes,
    });
    if !agreed {
        return Report {
            message: "Chưa xóa mục nào.".into(),
            ..Default::default()
        };
    }
    let pair = (PathBuf::from(BIN), PathBuf::new());
    let journal = Journal::start(WORK, std::slice::from_ref(&pair));
    let result = engine.shell.empty_bin();
    let state = result
        .as_ref()
        .err()
        .map_or(DONE.to_owned(), |error| explain(error.code()));
    journal.end(WORK, &[(pair.0, pair.1, state.clone())]);
    match result {
        Ok(()) => Report {
            message: format!("Đã dọn sạch Thùng rác, {count} mục. Không lấy lại được."),
            ..Default::default()
        },
        Err(_) => refused("Chưa dọn sạch được Thùng rác", state),
    }
}
