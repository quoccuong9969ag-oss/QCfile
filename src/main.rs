#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    match qcfile::ui::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            qcfile::ui::show_error(&format!("Không mở được cửa sổ QCfile.\n\n{error}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("QCfile chỉ chạy trên Windows.");
    ExitCode::FAILURE
}
