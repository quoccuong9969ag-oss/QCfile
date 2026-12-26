//! Đổi tên nhiều mục trong một lượt.

use std::path::PathBuf;

use super::{
    Ask, Report, Target,
    engine::{Engine, exists, line, name_of},
    undo::Step,
};
use crate::model::names;

/// Một mục còn chờ đổi.
struct Waiting {
    from: PathBuf,
    name: String,
}

impl Waiting {
    /// Tên mới còn trống, hoặc chỉ đổi chữ hoa, chữ thường của chính nó.
    fn is_free(&self) -> bool {
        let same = name_of(&self.from).to_lowercase() == self.name.to_lowercase();
        same || !exists(&self.from.with_file_name(&self.name))
    }
}

pub fn rename<A: Ask>(engine: &mut Engine<A>, changes: &[(Target, String)]) -> Report {
    let mut problems = Vec::new();
    let mut waiting = Vec::new();
    for (target, name) in changes {
        let checked = match names::problem(name) {
            Some(reason) => Err(reason.to_owned()),
            None => engine.unchanged(target, false),
        };
        match checked {
            Ok(from) if name_of(&from) == *name => {}
            Ok(from) => waiting.push(Waiting {
                from,
                name: name.clone(),
            }),
            Err(reason) => problems.push(line(&target.path, &reason)),
        }
    }
    let total = waiting.len() as u64;
    let mut steps = Vec::new();
    let mut created = Vec::new();
    while !waiting.is_empty() {
        let done = created.len() as u64;
        if done.is_multiple_of(50) && !engine.ask.progress("Đang đổi tên", done, total) {
            problems.push(format!("Đã dừng, còn {} mục chưa đổi.", waiting.len()));
            break;
        }
        // Tên mới của mục này có thể là tên cũ của mục khác: làm trước mục nào có chỗ trống.
        if let Some(at) = waiting.iter().position(Waiting::is_free) {
            let next = waiting.remove(at);
            match engine.rename_to(&next.from, &next.name) {
                Ok(to) => {
                    steps.push(Step::Renamed {
                        from: next.from,
                        to: to.clone(),
                    });
                    created.push(to);
                }
                Err(reason) => problems.push(line(&next.from, &reason)),
            }
            continue;
        }
        // Không còn chỗ trống nào: hoặc các mục đổi tên vòng quanh cho nhau, hoặc tên đã bị mục khác
        // chiếm. Chỉ trường hợp đầu mới gỡ được, bằng một tên tạm.
        let taken = |one: &Waiting| {
            let to = one.from.with_file_name(&one.name);
            let to = to.to_string_lossy().to_lowercase();
            waiting
                .iter()
                .any(|other| other.from.to_string_lossy().to_lowercase() == to)
        };
        match waiting.iter().position(|one| !taken(one)) {
            Some(at) => {
                let stuck = waiting.remove(at);
                let reason = format!("Đã có {} ở đây.", stuck.name);
                problems.push(line(&stuck.from, &reason));
            }
            None => {
                let first = &mut waiting[0];
                let name = names::free(&name_of(&first.from), false, |name| {
                    exists(&first.from.with_file_name(name))
                });
                match engine.rename_to(&first.from, &name) {
                    Ok(to) => {
                        steps.push(Step::Renamed {
                            from: std::mem::replace(&mut first.from, to.clone()),
                            to,
                        });
                    }
                    Err(reason) => {
                        let stuck = waiting.remove(0);
                        problems.push(line(&stuck.from, &reason));
                    }
                }
            }
        }
    }
    engine.history.add("đổi tên nhiều mục", steps);
    Report {
        message: match created.len() {
            0 => "Chưa đổi tên mục nào.".into(),
            count => format!("Đã đổi tên {count} mục. Ctrl+Z để trả lại tên cũ."),
        },
        problems,
        created,
        ..Default::default()
    }
}
