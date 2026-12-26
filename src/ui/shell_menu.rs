//! Menu chuột phải có cả các mục của Windows và của phần mềm khác (7-Zip, Send to...).
//!
//! Phần mềm khác cài thêm vào menu này chạy ngay trong tiến trình mở menu, nên có thể làm nó treo
//! hoặc sập. Vì vậy menu nằm ở một tiến trình riêng: `qcfile.exe --menu-chuot-phai`. File này là phần
//! của cửa sổ chính, `shell_host.rs` là phần của tiến trình đó. Lệnh của QCfile (xóa, đổi tên, cắt,
//! chép...) luôn được gửi về đây để đi qua `src/ops`.

use std::{
    env,
    io::{BufRead, BufReader, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::AllowSetForegroundWindow};

use super::{Event, actions, controls::Ui, list, menus, menus::Command, with, worker::Mailbox};

pub const SWITCH: &str = "--menu-chuot-phai";
/// Dòng tiến trình menu gửi về ngay trước khi menu hiện.
pub const SHOWN: &str = "hien";

/// Quá lâu mà menu chưa hiện thì bỏ, dùng menu gọn của QCfile.
const PATIENCE: Duration = Duration::from_secs(5);
/// Windows chỉ thêm vài mục cho nhóm lớn; nhiều hơn mức này thì không đáng chờ.
const MOST: usize = 1000;

/// Đủ thông tin để dựng menu của danh sách ở tiến trình nào cũng được.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape(pub u32);

impl Shape {
    pub const ANY: u32 = 1;
    pub const ONE: u32 = 2;
    pub const FOLDER: u32 = 4;
    pub const ZIP: u32 = 8;
    /// Kết quả tìm nằm trong thư mục con.
    pub const DEEP: u32 = 16;
    /// Đang giữ Shift: hiện cả các mục ít dùng của Windows.
    pub const EXTENDED: u32 = 32;

    pub fn has(self, flag: u32) -> bool {
        self.0 & flag != 0
    }
}

/// Menu trả lời sao.
pub enum Answer {
    /// Mã lệnh của QCfile; 0 là không chọn gì, hoặc đã chọn mục của Windows.
    Chosen(usize),
    /// Tiến trình menu treo, sập hoặc không mở được.
    Failed,
}

/// Lần mở menu gần nhất, chốt lại mọi thứ lúc bấm.
#[derive(Default)]
pub struct Asked {
    run: Arc<AtomicU64>,
    folder: PathBuf,
    paths: Vec<PathBuf>,
    at: POINT,
}

pub fn open(ui: Ui, at: POINT, shape: Shape) {
    let paths: Vec<PathBuf> = list::selected(ui)
        .into_iter()
        .map(|(target, _)| target.path)
        .collect();
    let started = with(|app| {
        let folder = app.folder();
        // Lấy menu cho nhiều thư mục khác nhau một lúc thì Windows không bảo đảm làm đúng.
        let parent = paths.first().map_or(Some(&*folder), |path| path.parent())?;
        let fits = paths.len() <= MOST && paths.iter().all(|path| path.parent() == Some(parent));
        // Mục của Windows không biết chế độ thử là gì.
        if !fits || app.settings.sandbox_on || !app.settings.shell_menu {
            return None;
        }
        let run = app.menu.run.fetch_add(1, Ordering::Relaxed) + 1;
        let input = message(paths.first().map_or(&folder, |_| parent), &paths);
        app.menu.folder = folder;
        app.menu.paths = paths.clone();
        app.menu.at = at;
        let (mail, latest) = (app.mail.clone(), app.menu.run.clone());
        thread::Builder::new()
            .name("menu".into())
            .spawn(move || {
                if let Some(answer) = ask(&mail, at, shape, &input, run, &latest) {
                    mail.send(Event::Menu { run, answer });
                }
            })
            .ok()
    });
    if started.flatten().is_none() {
        menus::show_plain(ui, at, shape);
    }
}

/// Thư mục rồi các đường dẫn đang chọn, ngăn nhau bằng ký tự 0.
fn message(folder: &Path, paths: &[PathBuf]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for path in std::iter::once(folder).chain(paths.iter().map(PathBuf::as_path)) {
        let wide = path.as_os_str().encode_wide().chain([0]);
        bytes.extend(wide.flat_map(u16::to_le_bytes));
    }
    bytes
}

/// `None` là đã có lần bấm chuột phải mới hơn.
fn ask(
    mail: &Mailbox,
    at: POINT,
    shape: Shape,
    input: &[u8],
    run: u64,
    latest: &AtomicU64,
) -> Option<Answer> {
    let Some(mut child) = start(mail, at, shape) else {
        return Some(Answer::Failed);
    };
    // SAFETY: cho phép tiến trình con vừa mở nhận bàn phím; lỗi thì tiến trình con tự biết.
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Some(Answer::Failed);
    };
    let (sender, lines) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("menu-doc".into())
        .spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
    if stdin.write_all(input).is_err() {
        return Some(Answer::Failed);
    }
    drop(stdin);
    let start = Instant::now();
    // Trước khi menu hiện thì chưa mục nào được chạy, nên dừng tiến trình đó không làm hỏng gì.
    loop {
        match lines.recv_timeout(Duration::from_millis(30)) {
            Ok(line) if line == SHOWN => break,
            Ok(_) | Err(RecvTimeoutError::Disconnected) => return Some(Answer::Failed),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let is_old = latest.load(Ordering::Relaxed) != run;
        if is_old || start.elapsed() > PATIENCE {
            let _ = child.kill();
            return (!is_old).then_some(Answer::Failed);
        }
    }
    // Từ đây không dừng tiến trình đó nữa: có thể nó đang chép file theo lệnh của người dùng.
    let chosen = lines.recv().ok().and_then(|line| line.parse().ok());
    Some(Answer::Chosen(chosen.unwrap_or(0)))
}

fn start(mail: &Mailbox, at: POINT, shape: Shape) -> Option<Child> {
    Process::new(env::current_exe().ok()?)
        .arg(SWITCH)
        .args([at.x.to_string(), at.y.to_string()])
        .arg((mail.window().0 as isize).to_string())
        .arg(shape.0.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// Nhận trả lời ở luồng giao diện.
pub fn answered(run: u64, answer: &Answer) {
    let asked = with(|app| {
        (app.menu.run.load(Ordering::Relaxed) == run).then(|| {
            let same_folder = app.menu.folder == app.folder();
            (app.ui, app.menu.at, app.menu.paths.clone(), same_folder)
        })
    });
    let Some(Some((ui, at, paths, same_folder))) = asked else {
        return;
    };
    let now: Vec<PathBuf> = list::selected(ui)
        .into_iter()
        .map(|(target, _)| target.path)
        .collect();
    let is_same = same_folder && now == paths;
    match answer {
        Answer::Chosen(id) => {
            let Some(command) = Command::from_id(*id) else {
                return;
            };
            if is_same {
                actions::run(command);
            } else {
                with(|app| app.say("Danh sách vừa đổi, hãy chọn lại rồi bấm chuột phải."));
            }
        }
        Answer::Failed if is_same => {
            with(|app| app.say("Menu của Windows không phản hồi, đang dùng menu gọn."));
            menus::show_plain(ui, at, menus::shape(ui));
        }
        Answer::Failed => {}
    }
}
