//! Luồng làm các thao tác sửa file, mỗi lúc một việc, việc sau xếp hàng.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostMessageW,
        PostThreadMessageW, WM_APP, WM_NULL,
    },
};

use super::{Event, WM_EVENT};
use crate::ops::{Job, Report, engine::Engine, gate, own, shell::Shell};

enum Task {
    Run(Job, u32),
    /// Đổi chế độ thử: `None` là tắt, `Some` rỗng là chưa chọn thư mục.
    Sandbox(Option<PathBuf>),
}

/// Gửi tin về cửa sổ chính từ luồng bất kỳ.
#[derive(Clone)]
pub struct Mailbox {
    window: isize,
    sender: Sender<Event>,
}

impl Mailbox {
    pub fn new(window: HWND) -> (Self, Receiver<Event>) {
        let (sender, receiver) = mpsc::channel();
        let window = window.0 as isize;
        (Self { window, sender }, receiver)
    }
    pub fn send(&self, event: Event) {
        if self.sender.send(event).is_ok() {
            // SAFETY: gửi tới cửa sổ đã đóng chỉ trả về lỗi.
            let _ = unsafe { PostMessageW(Some(self.window()), WM_EVENT, WPARAM(0), LPARAM(0)) };
        }
    }
    pub fn window(&self) -> HWND {
        HWND(self.window as *mut _)
    }
}

/// Nơi luồng thao tác hỏi người dùng và báo tiến độ.
pub struct Owner {
    mail: Mailbox,
    stop: Arc<AtomicBool>,
}

impl Owner {
    pub fn window(&self) -> HWND {
        self.mail.window()
    }
    pub fn tell(&self, text: String) -> bool {
        self.mail.send(Event::Progress(text));
        !self.stop.load(Ordering::Relaxed)
    }
}

pub struct Worker {
    queue: Arc<Mutex<VecDeque<Task>>>,
    thread: u32,
    stop: Arc<AtomicBool>,
}

impl Worker {
    pub fn start(mail: Mailbox, sandbox: Option<PathBuf>) -> Option<Self> {
        let queue = Arc::new(Mutex::new(VecDeque::from([Task::Sandbox(sandbox)])));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready, started) = mpsc::channel();
        let (tasks, flag) = (queue.clone(), stop.clone());
        thread::Builder::new()
            .name("thao-tac".into())
            .spawn(move || run(&mail, &tasks, &flag, &ready))
            .ok()?;
        let thread = started.recv().ok()?;
        let worker = Self {
            queue,
            thread,
            stop,
        };
        worker.wake();
        Some(worker)
    }

    fn add(&self, task: Task) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.push_back(task);
        }
        self.wake();
    }

    fn wake(&self) {
        // SAFETY: luồng đã tạo hàng đợi tin trước khi `start` trả về.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_NULL, WPARAM(0), LPARAM(0)) };
    }

    /// `clipboard` là số thứ tự clipboard cần xóa khi chuyển xong, 0 là không.
    pub fn run(&self, job: Job, clipboard: u32) {
        self.stop.store(false, Ordering::Relaxed);
        self.add(Task::Run(job, clipboard));
    }
    pub fn set_sandbox(&self, sandbox: Option<PathBuf>) {
        self.add(Task::Sandbox(sandbox));
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn run(mail: &Mailbox, tasks: &Mutex<VecDeque<Task>>, stop: &Arc<AtomicBool>, ready: &Sender<u32>) {
    let mut message = MSG::default();
    // SAFETY: bật COM và tạo hàng đợi tin cho luồng này. Không tắt COM khi lỗi bật.
    let com = unsafe {
        let _ = PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok()
    };
    own::clean_journal(false);
    let unfinished = own::take_unfinished();
    if !unfinished.is_empty() {
        mail.send(Event::Unfinished(unfinished));
    }
    let shell = Shell {
        owner: Some(mail.window()),
    };
    let owner = Owner {
        mail: mail.clone(),
        stop: stop.clone(),
    };
    // Trước khi biết chế độ thử thì chưa cho sửa gì.
    let mut engine = Engine::new(shell, gate::rules(Some(PathBuf::new())), owner);
    loop {
        while let Some(task) = tasks.lock().ok().and_then(|mut queue| queue.pop_front()) {
            match task {
                Task::Sandbox(sandbox) => engine.set_rules(gate::rules(sandbox)),
                Task::Run(job, clipboard) => {
                    let report: Report = engine.run(job);
                    let (undo, redo) = engine.labels();
                    mail.send(Event::Done {
                        report,
                        undo,
                        redo,
                        clipboard,
                    });
                }
            }
        }
        // Luồng STA phải nhận tin của Windows, nếu không app khác gửi tin chung sẽ bị treo.
        // SAFETY: `message` là biến cục bộ.
        unsafe {
            if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                break;
            }
            DispatchMessageW(&message);
        }
    }
    drop(engine);
    if com {
        // SAFETY: đi cặp với lần bật thành công, trên cùng luồng; mọi đối tượng COM đã bỏ.
        unsafe { CoUninitialize() };
    }
}
