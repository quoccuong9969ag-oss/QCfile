//! Hoàn tác và làm lại. Mỗi bước hoàn tác trả về bước ngược của nó, nên Ctrl+Y dùng chung cách làm.
//! Không bước nào thay file đang có.

use std::{
    collections::VecDeque,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use windows::Win32::UI::Shell::IShellItem;

use super::{
    Ask, Report,
    engine::{DONE, Engine, exists, line, name_of},
    gate,
    own::Journal,
};
use crate::{
    list::tree::signature,
    model::names,
    win::{explain, item_path, verbatim},
};

const LIMIT: usize = 64;

/// Dấu của mục lúc app vừa tạo, để không xóa thứ người dùng đã sửa sau đó.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    File { size: u64, modified: u64 },
    Folder(u64),
    Unknown,
}

fn mark(path: &Path) -> Mark {
    let Ok(info) = fs::symlink_metadata(verbatim(path)) else {
        return Mark::Unknown;
    };
    if info.is_dir() {
        signature(path).map_or(Mark::Unknown, Mark::Folder)
    } else {
        Mark::File {
            size: info.file_size(),
            modified: info.last_write_time(),
        }
    }
}

#[derive(Clone)]
pub enum Step {
    Renamed { from: PathBuf, to: PathBuf },
    Moved { from: PathBuf, to: PathBuf },
    Made { path: PathBuf, mark: Mark },
    Binned { original: PathBuf, item: IShellItem },
}

impl Step {
    pub fn made(path: PathBuf) -> Self {
        let mark = mark(&path);
        Self::Made { path, mark }
    }
    fn path(&self) -> &Path {
        match self {
            Self::Renamed { to, .. } | Self::Moved { to, .. } => to,
            Self::Made { path, .. } => path,
            Self::Binned { original, .. } => original,
        }
    }
}

struct Record {
    label: String,
    steps: Vec<Step>,
}

#[derive(Default)]
pub struct History {
    undo: VecDeque<Record>,
    redo: Vec<Record>,
}

impl History {
    pub fn add(&mut self, label: &str, steps: Vec<Step>) {
        if steps.is_empty() {
            return;
        }
        self.redo.clear();
        self.push(Record {
            label: label.into(),
            steps,
        });
    }
    fn push(&mut self, record: Record) {
        self.undo.push_back(record);
        if self.undo.len() > LIMIT {
            self.undo.pop_front();
        }
    }
    /// Sau việc không hoàn tác được mà có thể đã đổi nhiều file, các bước cũ không còn tin được.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
    pub fn labels(&self) -> (Option<String>, Option<String>) {
        (
            self.undo.back().map(|record| record.label.clone()),
            self.redo.last().map(|record| record.label.clone()),
        )
    }
}

pub fn undo<A: Ask>(engine: &mut Engine<A>) -> Report {
    let Some(record) = engine.history.undo.pop_back() else {
        return Report {
            message: "Không có gì để hoàn tác.".into(),
            ..Default::default()
        };
    };
    let (report, inverse, left) = reverse(engine, record, "Đã hoàn tác");
    if let Some(inverse) = inverse {
        engine.history.redo.push(inverse);
    }
    if let Some(left) = left {
        engine.history.undo.push_back(left);
    }
    report
}

pub fn redo<A: Ask>(engine: &mut Engine<A>) -> Report {
    let Some(record) = engine.history.redo.pop() else {
        return Report {
            message: "Không có gì để làm lại.".into(),
            ..Default::default()
        };
    };
    let (report, inverse, left) = reverse(engine, record, "Đã làm lại");
    if let Some(inverse) = inverse {
        engine.history.push(inverse);
    }
    if let Some(left) = left {
        engine.history.redo.push(left);
    }
    report
}

/// Đi ngược từng bước. Bước hỏng được giữ lại trong danh sách.
fn reverse<A: Ask>(
    engine: &mut Engine<A>,
    record: Record,
    verb: &str,
) -> (Report, Option<Record>, Option<Record>) {
    let mut report = Report::default();
    let mut inverse = Vec::new();
    let mut left = Vec::new();
    for step in record.steps.into_iter().rev() {
        match step_back(engine, &step) {
            Ok(back) => {
                report.created.push(back.path().to_owned());
                inverse.push(back);
            }
            Err(reason) => {
                report.problems.push(line(step.path(), &reason));
                left.push(step);
            }
        }
    }
    left.reverse();
    report.created.retain(|path| exists(path));
    report.message = if inverse.is_empty() {
        format!("Không hoàn tác được: {}.", record.label)
    } else {
        format!("{verb}: {}.", record.label)
    };
    let pack = |steps: Vec<Step>| {
        (!steps.is_empty()).then(|| Record {
            label: record.label.clone(),
            steps,
        })
    };
    (report, pack(inverse), pack(left))
}

fn step_back<A: Ask>(engine: &mut Engine<A>, step: &Step) -> Result<Step, String> {
    match step {
        Step::Renamed { from, to } => {
            let current = gate::change(&engine.rules, to)?;
            let back = engine.rename_to(&current, &name_of(from))?;
            Ok(Step::Renamed {
                from: to.clone(),
                to: back,
            })
        }
        Step::Moved { from, to } => {
            let current = gate::change(&engine.rules, to)?;
            let (folder, name) = place(engine, from)?;
            if exists(&folder.join(&name)) {
                return Err("chỗ cũ đã có mục cùng tên".into());
            }
            let journal = Journal::start("Chuyển về", &[(current.clone(), from.clone())]);
            let items = [(current.clone(), Some(name))];
            let outcome = engine.shell.transfer(&items, &folder, true);
            let created = outcome
                .of(&current)
                .filter(|event| event.is_ok())
                .and_then(|event| event.created.as_ref())
                .map(item_path);
            let is_whole = outcome.failures(&current).next().is_none();
            let result = match created {
                Some(back) if is_whole && !exists(&current) => Ok(Step::Moved {
                    from: to.clone(),
                    to: back,
                }),
                Some(_) => Err("chỉ chuyển về được một phần".to_owned()),
                None => Err(explain(outcome.failure_code(&current))),
            };
            let state = result.as_ref().err().cloned().unwrap_or(DONE.into());
            journal.end("Chuyển về", &[(current, from.clone(), state)]);
            result
        }
        Step::Made { path, mark: old } => {
            let current = gate::change(&engine.rules, path)?;
            if *old == Mark::Unknown || mark(&current) != *old {
                return Err("đã bị sửa sau khi tạo nên được giữ lại".into());
            }
            let mut result = engine.recycle_paths(&[current]);
            match result.steps.pop() {
                Some(step) => Ok(step),
                None if !result.no_bin.is_empty() => {
                    Err("không vào được Thùng rác nên được giữ lại".into())
                }
                None => Err(result
                    .problems
                    .pop()
                    .map_or("chưa xóa được".into(), |(_, reason)| reason)),
            }
        }
        Step::Binned { original, item } => {
            let (folder, name) = place(engine, original)?;
            let is_dir = fs::symlink_metadata(verbatim(&item_path(item)))
                .map_err(|_| "không còn trong Thùng rác")?
                .is_dir();
            let name = names::free(&name, is_dir, |name| exists(&folder.join(name)));
            let pair = (item_path(item), folder.join(&name));
            let journal = Journal::start("Lấy lại từ Thùng rác", std::slice::from_ref(&pair));
            let outcome = engine.shell.bring_back(item, &folder, &name);
            let created = outcome
                .first()
                .filter(|event| event.is_ok())
                .and_then(|event| event.created.as_ref())
                .map(item_path);
            let result = created
                .map(Step::made)
                .ok_or_else(|| explain(outcome.first().map_or(outcome.code, |event| event.code)));
            let state = result.as_ref().err().cloned().unwrap_or(DONE.into());
            journal.end("Lấy lại từ Thùng rác", &[(pair.0, pair.1, state)]);
            result
        }
    }
}

/// Thư mục và tên của chỗ cũ, sau khi hỏi luật.
pub(super) fn place<A: Ask>(engine: &Engine<A>, path: &Path) -> Result<(PathBuf, String), String> {
    let parent = path.parent().ok_or("không rõ chỗ cũ")?;
    let folder = gate::create_in(&engine.rules, parent)
        .map_err(|reason| format!("không về được thư mục cũ ({reason})"))?;
    Ok((folder, name_of(path)))
}
