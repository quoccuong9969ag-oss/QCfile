//! Chép và chuyển (PLAN.md, B6).

use std::{
    collections::HashSet,
    fs,
    hash::{BuildHasher, RandomState},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use super::{
    Ask, Choice, Conflict, Report, Side, Why,
    engine::{DONE, Engine, exists, line, measure, name_of, refused},
    gate,
    own::Journal,
    shell::{Outcome, rename},
    undo::Step,
};
use crate::{
    model::{format, names, rules::is_inside},
    win::{explain, item_path, verbatim, volume},
};

struct Item {
    from: PathBuf,
    is_dir: bool,
}

struct Plan {
    /// Mục và tên mới; `None` là giữ tên.
    simple: Vec<(Item, Option<String>)>,
    replace: Vec<Item>,
    merge: Vec<Item>,
}

pub fn run<A: Ask>(
    engine: &mut Engine<A>,
    items: &[PathBuf],
    folder: &Path,
    is_move: bool,
) -> Report {
    let (work, fail) = if is_move {
        ("Chuyển", "Không chuyển được")
    } else {
        ("Chép", "Không chép được")
    };
    let folder = match gate::create_in(&engine.rules, folder) {
        Ok(folder) => folder,
        Err(reason) => return refused(fail, reason),
    };
    let mut report = Report::default();
    let mut sources = Vec::new();
    for path in items {
        match source(engine, path, &folder, is_move) {
            Ok(Some(item)) => sources.push(item),
            Ok(None) => {} // Chuyển vào đúng chỗ đang ở: không có gì để làm.
            Err(reason) => report.problems.push(line(path, &reason)),
        }
    }
    if sources.is_empty() {
        report.message = if report.problems.is_empty() {
            "Các mục này đã ở đây rồi.".into()
        } else {
            format!("{fail}.")
        };
        return report;
    }
    if let Some(reason) = no_room(&sources, &folder, is_move) {
        return refused(fail, reason);
    }
    let Some(plan) = decide(engine, sources, &folder) else {
        report.message = "Đã dừng, chưa đổi gì.".into();
        return report;
    };

    let mut steps = Vec::new();
    let mut done = 0;
    simple(
        engine,
        plan.simple,
        &folder,
        is_move,
        work,
        &mut steps,
        &mut report,
        &mut done,
    );
    for item in &plan.replace {
        match replace(engine, item, &folder, is_move, &mut steps) {
            Ok(path) => {
                done += 1;
                report.created.push(path);
            }
            Err(reason) => report.problems.push(line(&item.from, &reason)),
        }
    }
    let merged = !plan.merge.is_empty();
    for item in &plan.merge {
        let to = folder.join(name_of(&item.from));
        let journal = Journal::start("Gộp thư mục", &[(item.from.clone(), to.clone())]);
        let outcome = engine.shell.merge(&item.from, &folder, is_move);
        let failed = outcome.failures(&item.from).count();
        let state = if failed == 0 && outcome.code.is_ok() {
            done += 1;
            DONE.to_owned()
        } else {
            let reason = format!("gộp chưa hết, {failed} mục không xong");
            report.problems.push(line(&item.from, &reason));
            reason
        };
        report.created.push(to.clone());
        journal.end("Gộp thư mục", &[(item.from.clone(), to, state)]);
    }
    if merged {
        engine.history.clear();
    } else {
        engine
            .history
            .add(if is_move { "chuyển" } else { "chép" }, steps);
    }
    let verb = if is_move { "chuyển" } else { "chép" };
    let place = name_of(&folder);
    report.message = match (done, merged) {
        (0, _) => format!("Chưa {verb} được mục nào."),
        (n, true) => {
            format!("Đã {verb} {n} mục vào {place}. Có gộp thư mục nên không hoàn tác được.")
        }
        (n, false) => format!("Đã {verb} {n} mục vào {place}. Ctrl+Z để hoàn tác."),
    };
    report.finished = report.problems.is_empty() && done == items.len();
    report
}

fn source<A: Ask>(
    engine: &Engine<A>,
    path: &Path,
    folder: &Path,
    is_move: bool,
) -> Result<Option<Item>, String> {
    let from = if is_move {
        gate::change(&engine.rules, path)?
    } else {
        gate::real(path)?
    };
    let info = fs::symlink_metadata(verbatim(&from)).map_err(|e| crate::win::explain_io(&e))?;
    if from.file_name().is_none() {
        return Err("Không chép cả ổ đĩa được, hãy chọn các mục bên trong.".into());
    }
    if info.is_dir() && is_inside(&folder.to_string_lossy(), &from.to_string_lossy()) {
        return Err("Thư mục đích nằm trong chính thư mục này.".into());
    }
    if is_move && from.parent() == Some(folder) {
        return Ok(None);
    }
    Ok(Some(Item {
        from,
        is_dir: info.is_dir(),
    }))
}

fn no_room(sources: &[Item], folder: &Path, is_move: bool) -> Option<String> {
    let copied: Vec<PathBuf> = sources
        .iter()
        .filter(|item| !is_move || !volume::same(&item.from, folder))
        .map(|item| item.from.clone())
        .collect();
    if copied.is_empty() {
        return None;
    }
    let total = measure(&copied);
    if total.largest > volume::largest_file(folder) {
        return Some("Có file từ 4 GB trở lên, ổ đích (FAT32) không chứa được.".into());
    }
    let free = volume::free_space(folder)?;
    (total.bytes > free).then(|| {
        format!(
            "Ổ đích còn {}, cần {}.",
            format::size(free),
            format::size(total.bytes)
        )
    })
}

/// Hỏi về các mục trùng tên trước khi đụng vào bất cứ thứ gì. `None` là người dùng bấm dừng.
fn decide<A: Ask>(engine: &mut Engine<A>, sources: Vec<Item>, folder: &Path) -> Option<Plan> {
    let mut plan = Plan {
        simple: Vec::new(),
        replace: Vec::new(),
        merge: Vec::new(),
    };
    // Tên đã dành cho mục khác trong cùng lượt này.
    let mut used: HashSet<String> = HashSet::new();
    let clashes = |used: &HashSet<String>, name: &str| {
        used.contains(&name.to_lowercase()) || exists(&folder.join(name))
    };
    let mut left = sources
        .iter()
        .filter(|item| clashes(&used, &name_of(&item.from)))
        .count();
    // Câu trả lời áp dụng cho các file, và cho các thư mục, còn lại.
    let mut standing: [Option<Choice>; 2] = [None, None];
    for item in sources {
        let name = name_of(&item.from);
        if !clashes(&used, &name) {
            used.insert(name.to_lowercase());
            plan.simple.push((item, None));
            continue;
        }
        left = left.saturating_sub(1);
        let target = folder.join(&name);
        // Dán vào chính thư mục nguồn, hoặc hai nguồn cùng tên: luôn giữ cả hai.
        let choice = if item.from == target || used.contains(&name.to_lowercase()) {
            Choice::KeepBoth
        } else if let Some(choice) = standing[usize::from(item.is_dir)] {
            choice
        } else {
            let (choice, for_all) = engine.ask.conflict(&Conflict {
                name: name.clone(),
                incoming: side(&item.from),
                existing: side(&target),
                more: left > 0,
            });
            if for_all {
                standing[usize::from(item.is_dir)] = Some(choice);
            }
            choice
        };
        let same_kind = side(&target).is_dir == item.is_dir;
        match choice {
            Choice::Stop => return None,
            Choice::Skip => {}
            Choice::Replace if same_kind && !item.is_dir => plan.replace.push(item),
            Choice::Merge if same_kind && item.is_dir => plan.merge.push(item),
            // File trùng tên với thư mục thì chỉ có cách giữ cả hai.
            Choice::KeepBoth | Choice::Replace | Choice::Merge => {
                let free = names::free(&name, item.is_dir, |name| clashes(&used, name));
                used.insert(free.to_lowercase());
                plan.simple.push((item, Some(free)));
            }
        }
    }
    Some(plan)
}

fn side(path: &Path) -> Side {
    fs::symlink_metadata(verbatim(path)).map_or(
        Side {
            size: 0,
            modified: 0,
            is_dir: false,
        },
        |info| Side {
            size: info.file_size(),
            modified: info.last_write_time(),
            is_dir: info.is_dir(),
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn simple<A: Ask>(
    engine: &mut Engine<A>,
    items: Vec<(Item, Option<String>)>,
    folder: &Path,
    is_move: bool,
    work: &str,
    steps: &mut Vec<Step>,
    report: &mut Report,
    done: &mut usize,
) {
    if items.is_empty() {
        return;
    }
    let target = |item: &Item, name: &Option<String>| {
        folder.join(name.clone().unwrap_or_else(|| name_of(&item.from)))
    };
    let pairs: Vec<_> = items
        .iter()
        .map(|(item, name)| (item.from.clone(), target(item, name)))
        .collect();
    let journal = Journal::start(work, &pairs);
    let queue: Vec<_> = items
        .iter()
        .map(|(item, name)| (item.from.clone(), name.clone()))
        .collect();
    let outcome = engine.shell.transfer(&queue, folder, is_move);
    let mut log = Vec::new();
    for ((item, _), (from, planned)) in items.iter().zip(pairs) {
        let (created, state) = settle(&outcome, item, is_move);
        if state == DONE {
            *done += 1;
        } else {
            report.problems.push(line(&from, &state));
        }
        log.push((
            from.clone(),
            created.clone().unwrap_or(planned),
            state.clone(),
        ));
        let Some(created) = created else { continue };
        report.created.push(created.clone());
        if !is_move {
            steps.push(Step::made(created)); // Chép dở cũng ghi, để Ctrl+Z dọn phần đã chép.
        } else if state == DONE {
            steps.push(Step::Moved { from, to: created });
        }
    }
    journal.end(work, &log);
}

/// Mục mới (nếu có) và kết quả của một mục trong lượt chép, chuyển.
fn settle(outcome: &Outcome, item: &Item, is_move: bool) -> (Option<PathBuf>, String) {
    let created = outcome
        .of(&item.from)
        .and_then(|event| event.created.as_ref())
        .map(item_path);
    let failed = outcome.failures(&item.from).count();
    let state = match &created {
        None => explain(outcome.failure_code(&item.from)),
        Some(_) if failed > 0 => {
            let reason = outcome.failures(&item.from).next().map(|e| explain(e.code));
            format!(
                "{failed} mục bên trong chưa xong ({})",
                reason.unwrap_or_default()
            )
        }
        Some(_) if is_move && exists(&item.from) => "chưa chuyển hết, phần còn lại ở chỗ cũ".into(),
        Some(_) => DONE.into(),
    };
    (created, state)
}

/// Thay một file. Lúc nào trên ổ cũng còn ít nhất một bản của cả file cũ lẫn file mới:
/// đưa bản mới vào với tên tạm, đưa bản cũ vào Thùng rác, rồi đổi tên bản mới.
fn replace<A: Ask>(
    engine: &mut Engine<A>,
    item: &Item,
    folder: &Path,
    is_move: bool,
    steps: &mut Vec<Step>,
) -> Result<PathBuf, String> {
    let name = name_of(&item.from);
    let target = folder.join(&name);
    gate::change(&engine.rules, &target)?;
    let (stem, extension) = names::split(&name, false);
    let temporary = format!("{stem}.qcfile-{:08x}{extension}", random() as u32);
    let work = "Thay thế";
    let journal = Journal::start(
        work,
        &[
            (item.from.clone(), folder.join(&temporary)),
            (folder.join(&temporary), target.clone()),
        ],
    );
    let finish = |journal: Journal, to: &Path, state: &str| {
        journal.end(
            work,
            &[(item.from.clone(), to.to_owned(), state.to_owned())],
        );
    };
    let queue = [(item.from.clone(), Some(temporary))];
    let outcome = engine.shell.transfer(&queue, folder, is_move);
    let (created, state) = settle(&outcome, item, is_move);
    let fresh = match created {
        Some(fresh) if state == DONE => fresh,
        Some(part) => {
            finish(journal, &part, &state);
            let reason = format!("{state}; bản mới nằm ở {}", name_of(&part));
            if !is_move {
                steps.push(Step::made(part));
            }
            return Err(reason);
        }
        None => {
            finish(journal, &target, &state);
            return Err(state);
        }
    };

    let mut recycled = engine.recycle_paths(std::slice::from_ref(&target));
    let mut old_is_gone = !recycled.steps.is_empty();
    if !recycled.no_bin.is_empty() && engine.confirm(Why::Replaced, std::slice::from_ref(&target)) {
        old_is_gone = engine.erase(std::slice::from_ref(&target)).is_empty();
    }
    steps.append(&mut recycled.steps);
    // Không bỏ được bản cũ thì giữ cả hai, không để lại tên tạm.
    let last = if old_is_gone {
        name.clone()
    } else {
        names::free(&name, false, |name| exists(&folder.join(name)))
    };
    let last = folder.join(last);
    let end = match rename(&fresh, &last) {
        Ok(()) => last,
        Err(_) => fresh,
    };
    steps.push(if is_move {
        Step::Moved {
            from: item.from.clone(),
            to: end.clone(),
        }
    } else {
        Step::made(end.clone())
    });
    if end == target {
        finish(journal, &end, DONE);
        Ok(end)
    } else {
        let reason = format!("chưa thay được bản cũ, bản mới nằm ở {}", name_of(&end));
        finish(journal, &end, &reason);
        Err(reason)
    }
}

pub(super) fn random() -> u64 {
    RandomState::new().hash_one(std::process::id())
}
