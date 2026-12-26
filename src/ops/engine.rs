//! Nhận việc từ giao diện và làm lần lượt. Chạy trên một luồng COM (STA) riêng.

use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    thread,
};

use windows::Win32::Foundation::E_ABORT;

use super::{
    Ask, Forever, Job, Report, Target, Why, bin, gate, many,
    own::Journal,
    shell::{Shell, WAITS, is_locked, is_passing, rename},
    transfer, undo, unzip, zip,
};
use crate::{
    list::tree::{Measure, walk},
    model::{names, rules::Rules},
    win::{explain, explain_io, holders::holders, item_path, verbatim, volume},
};

pub struct Engine<A: Ask> {
    pub(super) shell: Shell,
    pub(super) rules: Rules,
    pub ask: A,
    pub(super) history: undo::History,
}

pub(super) const DONE: &str = "XONG";

/// Kết quả xóa của từng mục.
pub(super) struct Recycled {
    pub steps: Vec<undo::Step>,
    pub problems: Vec<(PathBuf, String)>,
    pub no_bin: Vec<PathBuf>,
}

impl<A: Ask> Engine<A> {
    pub fn new(shell: Shell, rules: Rules, ask: A) -> Self {
        Self {
            shell,
            rules,
            ask,
            history: undo::History::default(),
        }
    }

    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
    }

    /// Tên việc mà Ctrl+Z và Ctrl+Y sẽ đụng tới.
    pub fn labels(&self) -> (Option<String>, Option<String>) {
        self.history.labels()
    }

    pub fn run(&mut self, job: Job) -> Report {
        match job {
            Job::NewFolder(parent) => self.new_folder(&parent),
            Job::Rename(target, name) => self.rename(&target, &name),
            Job::RenameMany(changes) => many::rename(self, &changes),
            Job::Restore(paths) => bin::restore(self, &paths),
            Job::EraseBinned(paths) => bin::erase(self, &paths),
            Job::EmptyBin => bin::empty(self),
            Job::Recycle(targets) => self.recycle(&targets),
            Job::DeleteForever(targets) => self.delete_forever(&targets),
            Job::Copy(items, folder) => transfer::run(self, &items, &folder, false),
            Job::Move(items, folder) => transfer::run(self, &items, &folder, true),
            Job::Zip(items, folder) => zip::create(self, &items, &folder),
            Job::Unzip(file, folder) => unzip::extract(self, &file, &folder),
            Job::Undo => undo::undo(self),
            Job::Redo => undo::redo(self),
        }
    }

    fn new_folder(&mut self, parent: &Path) -> Report {
        let parent = match gate::create_in(&self.rules, parent) {
            Ok(parent) => parent,
            Err(reason) => return refused("Không tạo được thư mục", reason),
        };
        let name = names::free("Thư mục mới", true, |name| exists(&parent.join(name)));
        let path = parent.join(&name);
        let journal = Journal::start("Tạo thư mục", &[(path.clone(), PathBuf::new())]);
        let outcome = self.shell.new_folder(&parent, &name);
        let event = outcome.first().filter(|event| event.is_ok());
        let Some(created) = event
            .and_then(|event| event.created.as_ref())
            .map(item_path)
        else {
            let code = outcome.first().map_or(outcome.code, |event| event.code);
            let reason = explain(code);
            journal.end("Tạo thư mục", &[(path, PathBuf::new(), reason.clone())]);
            return refused("Không tạo được thư mục", reason);
        };
        journal.end(
            "Tạo thư mục",
            &[(created.clone(), PathBuf::new(), DONE.into())],
        );
        self.history
            .add("tạo thư mục", vec![undo::Step::made(created.clone())]);
        Report {
            message: "Đã tạo thư mục.".into(),
            created: vec![created],
            ..Default::default()
        }
    }

    fn rename(&mut self, target: &Target, name: &str) -> Report {
        const FAIL: &str = "Không đổi tên được";
        if let Some(reason) = names::problem(name) {
            return refused(FAIL, reason.into());
        }
        let from = match gate::change(&self.rules, &target.path) {
            Ok(path) => path,
            Err(reason) => return refused(FAIL, reason),
        };
        if from.file_name().is_some_and(|old| old == name) {
            return Report::default();
        }
        match self.rename_to(&from, name) {
            Ok(to) => {
                self.history.add(
                    "đổi tên",
                    vec![undo::Step::Renamed {
                        from,
                        to: to.clone(),
                    }],
                );
                Report {
                    message: format!("Đã đổi tên thành {name}."),
                    created: vec![to],
                    ..Default::default()
                }
            }
            Err(reason) => refused(FAIL, reason),
        }
    }

    /// Đổi tên có ghi nhật ký. Tên đã có thì báo lỗi.
    pub(super) fn rename_to(&mut self, from: &Path, name: &str) -> Result<PathBuf, String> {
        let parent = from.parent().ok_or("Không sửa được gốc của ổ đĩa.")?;
        let to = parent.join(name);
        let only_case = from
            .file_name()
            .is_some_and(|old| old.to_string_lossy().to_lowercase() == name.to_lowercase());
        if !only_case && exists(&to) {
            return Err(format!("Đã có {name} ở đây."));
        }
        let journal = Journal::start("Đổi tên", &[(from.to_owned(), to.clone())]);
        // Tên đích đã có thì Windows báo lỗi, không ghi đè; chỉ đổi chữ hoa thường thì được.
        let result = rename(from, &to)
            .map(|()| to.clone())
            .map_err(|error| explain(error.code()));
        let state = result.as_ref().err().cloned().unwrap_or(DONE.into());
        let end = result.as_ref().unwrap_or(&to).clone();
        journal.end("Đổi tên", &[(from.to_owned(), end, state)]);
        result
    }

    fn recycle(&mut self, targets: &[Target]) -> Report {
        let mut problems = Vec::new();
        let mut items = Vec::new();
        for target in targets {
            match self.unchanged(target, false) {
                Ok(path) => items.push(path),
                Err(reason) => problems.push(line(&target.path, &reason)),
            }
        }
        let mut result = self.recycle_paths(&items);
        problems.extend(
            result
                .problems
                .iter()
                .map(|(path, reason)| line(path, reason)),
        );
        let binned = result.steps.len();
        self.history.add("xóa", std::mem::take(&mut result.steps));
        let mut erased = 0;
        if !result.no_bin.is_empty() && self.confirm(Why::NoBin, &result.no_bin) {
            let paths = self.still_same(targets, result.no_bin, &mut problems);
            let failed = self.erase(&paths);
            erased = paths.len() - failed.len();
            problems.extend(failed);
        }
        let mut message = match binned {
            0 => String::new(),
            1 => "Đã đưa 1 mục vào Thùng rác. Ctrl+Z để lấy lại.".into(),
            n => format!("Đã đưa {n} mục vào Thùng rác. Ctrl+Z để lấy lại."),
        };
        if erased > 0 {
            message += &format!(" Đã xóa hẳn {erased} mục.");
        }
        if message.is_empty() {
            message = "Chưa xóa mục nào.".into();
        }
        Report {
            message: message.trim().into(),
            problems,
            ..Default::default()
        }
    }

    /// Đưa vào Thùng rác, có ghi nhật ký, có hỏi thử lại khi file đang mở. Đường dẫn đã qua `gate`.
    pub(super) fn recycle_paths(&mut self, items: &[PathBuf]) -> Recycled {
        const WORK: &str = "Xóa vào Thùng rác";
        let mut result = Recycled {
            steps: Vec::new(),
            problems: Vec::new(),
            no_bin: Vec::new(),
        };
        if items.is_empty() {
            return result;
        }
        let (items, too_big) = fit_in_bin(items);
        result.no_bin = too_big;
        if items.is_empty() {
            return result;
        }
        let pairs: Vec<_> = items.iter().map(|p| (p.clone(), PathBuf::new())).collect();
        let journal = Journal::start(WORK, &pairs);
        let mut log = Vec::new();
        let mut waiting = items;
        let mut waits = WAITS.iter();
        while !waiting.is_empty() {
            let outcome = self.shell.recycle(&waiting);
            let mut left = Vec::new();
            let mut locked = Vec::new();
            let mut soon = Vec::new(); // Tự thử lại sau chốc lát, chưa làm phiền người dùng.
            let mut moved_on = false;
            for path in waiting {
                match outcome.of(&path) {
                    Some(event) if event.is_ok() => {
                        moved_on = true;
                        match &event.created {
                            Some(item) => {
                                log.push((path.clone(), item_path(item), DONE.to_owned()));
                                result.steps.push(undo::Step::Binned {
                                    original: path,
                                    item: item.clone(),
                                });
                            }
                            None if exists(&path) => {
                                result.problems.push((path, "chưa xóa được".into()));
                            }
                            None => {
                                let reason = "Windows đã xóa hẳn, không vào Thùng rác";
                                log.push((path.clone(), PathBuf::new(), reason.into()));
                                result.problems.push((path, reason.into()));
                            }
                        }
                    }
                    Some(event) if outcome.not_recycled && event.code == E_ABORT => {
                        // Mục mà Windows định xóa hẳn. Các mục sau nó chưa được đụng tới.
                        moved_on = true;
                        log.push((path.clone(), PathBuf::new(), "không có Thùng rác".into()));
                        result.no_bin.push(path);
                    }
                    Some(event) => {
                        moved_on = true;
                        if is_passing(event.code) && waits.len() > 0 {
                            soon.push(path);
                        } else if is_locked(event.code) {
                            locked.push(path);
                        } else {
                            let reason = explain(event.code);
                            log.push((path.clone(), PathBuf::new(), reason.clone()));
                            result.problems.push((path, reason));
                        }
                    }
                    None => left.push(path),
                }
            }
            if !locked.is_empty() {
                let names: Vec<String> = locked.iter().map(|path| name_of(path)).collect();
                let files = files_in(&locked);
                if self.ask.locked(&names, &holders(&files)) {
                    left.extend(locked);
                } else {
                    for path in locked {
                        let reason = "đang được app khác mở".to_owned();
                        log.push((path.clone(), PathBuf::new(), reason.clone()));
                        result.problems.push((path, reason));
                    }
                }
            }
            if !moved_on {
                // Windows không nhận cả lượt: không lặp mãi.
                let reason = explain(outcome.code);
                for path in left.drain(..) {
                    log.push((path.clone(), PathBuf::new(), reason.clone()));
                    result.problems.push((path, reason.clone()));
                }
            }
            if !soon.is_empty()
                && let Some(wait) = waits.next()
            {
                thread::sleep(*wait);
                left.extend(soon);
            }
            waiting = left;
        }
        journal.end(WORK, &log);
        result
    }

    fn delete_forever(&mut self, targets: &[Target]) -> Report {
        let mut problems = Vec::new();
        let mut items = Vec::new();
        for target in targets {
            match self.unchanged(target, true) {
                Ok(path) => items.push(path),
                Err(reason) => problems.push(line(&target.path, &reason)),
            }
        }
        if items.is_empty() || !self.confirm(Why::Asked, &items) {
            return Report {
                message: "Chưa xóa mục nào.".into(),
                problems,
                ..Default::default()
            };
        }
        let items = self.still_same(targets, items, &mut problems);
        let failed = self.erase(&items);
        let erased = items.len() - failed.len();
        problems.extend(failed);
        Report {
            message: format!("Đã xóa hẳn {erased} mục. Không hoàn tác được."),
            problems,
            ..Default::default()
        }
    }

    /// Hộp xác nhận có thể mở lâu: kiểm tra lại lần nữa ngay trước khi xóa hẳn, bỏ các mục đã đổi.
    fn still_same(
        &self,
        targets: &[Target],
        items: Vec<PathBuf>,
        problems: &mut Vec<String>,
    ) -> Vec<PathBuf> {
        let mut good = Vec::new();
        let mut reasons = Vec::new();
        for target in targets {
            match self.unchanged(target, true) {
                Ok(path) => good.push(path),
                Err(reason) => reasons.push((name_of(&target.path), reason)),
            }
        }
        let (kept, changed): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|path| good.contains(path));
        problems.extend(changed.iter().map(|path| {
            let name = name_of(path);
            let reason = reasons.iter().find(|(changed, _)| *changed == name);
            line(path, reason.map_or("đã thay đổi", |(_, reason)| reason))
        }));
        kept
    }

    /// Xóa hẳn các mục đã được xác nhận. Trả về các mục không xóa được.
    pub(super) fn erase(&mut self, items: &[PathBuf]) -> Vec<String> {
        const WORK: &str = "Xóa hẳn";
        let pairs: Vec<_> = items.iter().map(|p| (p.clone(), PathBuf::new())).collect();
        let journal = Journal::start(WORK, &pairs);
        let outcome = self.shell.delete_forever(items);
        let mut problems = Vec::new();
        let mut log = Vec::new();
        for path in items {
            let state = if exists(path) {
                let reason = explain(outcome.failure_code(path));
                problems.push(line(path, &reason));
                reason
            } else {
                DONE.to_owned()
            };
            log.push((path.clone(), PathBuf::new(), state));
        }
        journal.end(WORK, &log);
        problems
    }

    pub(super) fn confirm(&mut self, why: Why, items: &[PathBuf]) -> bool {
        let total = measure(items);
        self.ask.delete_forever(&Forever {
            why,
            names: items.iter().take(5).map(|path| name_of(path)).collect(),
            total: items.len(),
            files: total.files,
            bytes: total.bytes,
        })
    }

    /// Mục vẫn đúng là mục người dùng đã chọn. `strict` so cả cỡ và ngày sửa của file.
    pub(super) fn unchanged(&self, target: &Target, strict: bool) -> Result<PathBuf, String> {
        let path = gate::change(&self.rules, &target.path)?;
        let info = fs::symlink_metadata(verbatim(&path)).map_err(|e| explain_io(&e))?;
        let same = info.creation_time() == target.created
            && info.is_dir() == target.is_dir
            && (!strict
                || target.is_dir
                || (info.file_size() == target.size && info.last_write_time() == target.modified));
        if same {
            Ok(path)
        } else {
            Err("đã thay đổi từ lúc bạn chọn; bấm F5 rồi thử lại".into())
        }
    }
}

/// Tách các mục mà Thùng rác không chứa nổi. Tính dồn cả lượt: Thùng rác đầy thì Windows bỏ hẳn
/// các mục cũ nhất, có thể là mục vừa xóa trong chính lượt này.
fn fit_in_bin(items: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    const CLUSTER: u64 = 4096;
    let mut room: Vec<(PathBuf, u64)> = Vec::new();
    items.iter().cloned().partition(|path| {
        let size = measure(std::slice::from_ref(path));
        let need = size.bytes + (size.files + size.folders) * CLUSTER;
        let root = volume::root(path).unwrap_or_default();
        let at = room.iter().position(|(known, _)| *known == root);
        let at = at.unwrap_or_else(|| {
            room.push((root, volume::bin_size(path)));
            room.len() - 1
        });
        let fits = need < room[at].1;
        if fits {
            room[at].1 -= need;
        }
        fits
    })
}

pub(super) fn exists(path: &Path) -> bool {
    fs::symlink_metadata(verbatim(path)).is_ok()
}

pub(super) fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub(super) fn line(path: &Path, reason: &str) -> String {
    format!("{}: {reason}", name_of(path))
}

pub(super) fn refused(what: &str, reason: String) -> Report {
    Report {
        message: format!("{what}."),
        problems: vec![reason],
        ..Default::default()
    }
}

/// Vài file đầu để hỏi app nào đang mở; thư mục thì lấy file bên trong.
fn files_in(items: &[PathBuf]) -> Vec<PathBuf> {
    const LIMIT: usize = 500;
    let mut files = Vec::new();
    for item in items {
        if fs::symlink_metadata(verbatim(item)).is_ok_and(|info| info.is_dir()) {
            let _ = walk(item, &mut |path, entry| {
                if !entry.is_dir() {
                    files.push(path.to_owned());
                }
                files.len() < LIMIT
            });
        } else {
            files.push(item.clone());
        }
    }
    files.truncate(LIMIT);
    files
}

pub(super) fn measure(items: &[PathBuf]) -> Measure {
    let mut total = Measure::default();
    for item in items {
        let Ok(info) = fs::symlink_metadata(verbatim(item)) else {
            continue;
        };
        if info.is_dir() {
            total.folders += 1;
            let _ = walk(item, &mut |_, entry| {
                total.add(entry);
                true
            });
        } else {
            total.files += 1;
            total.bytes += info.file_size();
            total.largest = total.largest.max(info.file_size());
        }
    }
    total
}
