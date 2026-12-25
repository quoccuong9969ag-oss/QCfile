//! Lịch sử lùi, tiến của một tab.

use std::path::{Path, PathBuf};

const LIMIT: usize = 100;

#[derive(Clone, Debug)]
pub struct Tab {
    path: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    pub filter: String,
}

impl Tab {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            back: Vec::new(),
            forward: Vec::new(),
            filter: String::new(),
        }
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn go(&mut self, path: PathBuf) {
        if path == self.path {
            return;
        }
        self.back.push(std::mem::replace(&mut self.path, path));
        if self.back.len() > LIMIT {
            self.back.remove(0);
        }
        self.forward.clear();
        self.filter.clear();
    }
    /// Đổi thư mục mà không ghi vào lịch sử, khi thư mục cũ đã bị xóa.
    pub fn replace(&mut self, path: PathBuf) {
        self.path = path;
        self.filter.clear();
    }
    pub fn go_back(&mut self) -> bool {
        Self::step(
            &mut self.path,
            &mut self.back,
            &mut self.forward,
            &mut self.filter,
        )
    }
    pub fn go_forward(&mut self) -> bool {
        Self::step(
            &mut self.path,
            &mut self.forward,
            &mut self.back,
            &mut self.filter,
        )
    }
    fn step(
        path: &mut PathBuf,
        from: &mut Vec<PathBuf>,
        to: &mut Vec<PathBuf>,
        filter: &mut String,
    ) -> bool {
        let Some(next) = from.pop() else {
            return false;
        };
        to.push(std::mem::replace(path, next));
        filter.clear();
        true
    }
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lui_tien() {
        let mut tab = Tab::new("a".into());
        assert!(!tab.go_back());
        tab.go("b".into());
        tab.go("b".into());
        tab.go("c".into());
        assert!(tab.go_back() && tab.go_back() && !tab.go_back());
        assert_eq!(tab.path(), Path::new("a"));
        assert!(tab.go_forward());
        assert_eq!(tab.path(), Path::new("b"));
        tab.go("d".into());
        assert!(!tab.can_go_forward());
    }
}
