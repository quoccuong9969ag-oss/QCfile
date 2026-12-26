//! Kéo thả: từ chỗ thả và phím đang giữ, quyết định chép hay chuyển. Chỉ so chữ, không đọc ổ đĩa.

use super::rules::{is_inside, is_same};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Copy,
    Move,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Những việc làm được khi thả vào một thư mục.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    pub can_copy: bool,
    pub can_move: bool,
    /// Mọi mục đang kéo đã nằm sẵn trong thư mục này.
    is_home: bool,
}

impl Allowed {
    /// Nơi chỉ nhận chuyển vào, như Thùng rác.
    pub fn only_move(can_move: bool) -> Self {
        Self {
            can_copy: false,
            can_move,
            is_home: false,
        }
    }

    /// Thả vào chính mục đang kéo, hoặc vào trong nó, thì không làm gì được. Thả vào đúng chỗ đang ở
    /// thì chỉ chép được, không có gì để chuyển. `source_copies`, `source_moves`: app đang kéo cho
    /// làm gì.
    pub fn new(sources: &[String], folder: &str, source_copies: bool, source_moves: bool) -> Self {
        let blocked = sources.is_empty() || sources.iter().any(|source| is_inside(folder, source));
        let is_home = sources
            .iter()
            .all(|source| parent(source).is_some_and(|parent| is_same(parent, folder)));
        Self {
            can_copy: !blocked && source_copies,
            can_move: !blocked && !is_home && source_moves,
            is_home,
        }
    }

    /// Như File Explorer: Ctrl là chép, Shift là chuyển; không giữ phím thì cùng ổ là chuyển, khác ổ
    /// là chép. Alt và Ctrl+Shift là tạo lối tắt, QCfile chưa làm.
    pub fn choose(self, keys: Keys, same_drive: bool) -> Option<Action> {
        let copy = self.can_copy.then_some(Action::Copy);
        let shift = self.can_move.then_some(Action::Move);
        match (keys.control, keys.shift, keys.alt) {
            (_, _, true) | (true, true, _) => None,
            (true, false, false) => copy,
            (false, true, false) => shift,
            // Kéo nhầm rồi thả lại chỗ cũ: không làm gì.
            (false, false, false) if self.is_home => None,
            // Nguồn không cho chuyển (ví dụ kéo ra từ 7-Zip) thì chép.
            (false, false, false) if same_drive => shift.or(copy),
            (false, false, false) => copy.or(shift),
        }
    }
}

fn parent(path: &str) -> Option<&str> {
    path.trim_end_matches('\\')
        .rsplit_once('\\')
        .map(|(parent, _)| parent)
}

/// Chữ cái ổ đĩa, viết thường. `None` là đường dẫn mạng.
pub fn drive_letter(path: &str) -> Option<char> {
    let mut letters = path.trim_start_matches(r"\\?\").chars();
    let letter = letters.next()?;
    (letters.next() == Some(':')).then(|| letter.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Keys = Keys {
        control: false,
        shift: false,
        alt: false,
    };
    const CONTROL: Keys = Keys {
        control: true,
        ..NONE
    };
    const SHIFT: Keys = Keys {
        shift: true,
        ..NONE
    };

    fn at(sources: &[&str], folder: &str) -> Allowed {
        let sources: Vec<String> = sources.iter().map(|path| (*path).to_owned()).collect();
        Allowed::new(&sources, folder, true, true)
    }

    #[test]
    fn chon_chep_hay_chuyen_nhu_explorer() {
        let other = at(&[r"D:\a\1.txt"], r"D:\b");
        assert_eq!(other.choose(NONE, true), Some(Action::Move));
        assert_eq!(other.choose(NONE, false), Some(Action::Copy));
        assert_eq!(other.choose(CONTROL, true), Some(Action::Copy));
        assert_eq!(other.choose(SHIFT, false), Some(Action::Move));
        let link = Keys {
            control: true,
            shift: true,
            alt: false,
        };
        assert_eq!(other.choose(link, true), None);
        assert_eq!(other.choose(Keys { alt: true, ..NONE }, true), None);
    }

    #[test]
    fn tha_lai_cho_cu_thi_khong_lam_gi() {
        let home = at(&[r"D:\a\1.txt", r"d:\A\2.txt"], r"D:\a");
        assert_eq!(home.choose(NONE, true), None);
        assert_eq!(home.choose(SHIFT, true), None);
        assert_eq!(home.choose(CONTROL, true), Some(Action::Copy));
        // Gốc ổ đĩa có dấu \ ở cuối.
        assert_eq!(at(&[r"D:\1.txt"], r"D:\").choose(NONE, true), None);
        // Chỉ một mục ở sẵn đó thì mục kia vẫn chuyển được.
        let mixed = at(&[r"D:\a\1.txt", r"D:\b\2.txt"], r"D:\a");
        assert_eq!(mixed.choose(NONE, true), Some(Action::Move));
    }

    #[test]
    fn khong_tha_vao_chinh_no() {
        for folder in [r"D:\a", r"D:\A\con\chau"] {
            let inside = at(&[r"D:\x.txt", r"D:\a"], folder);
            for keys in [NONE, CONTROL, SHIFT] {
                assert_eq!(inside.choose(keys, true), None, "{folder}");
            }
        }
        assert_eq!(
            at(&[r"D:\a"], r"D:\ab").choose(NONE, true),
            Some(Action::Move)
        );
        assert_eq!(at(&[], r"D:\a").choose(CONTROL, true), None);
    }

    #[test]
    fn nguon_chi_cho_chep() {
        let paths = [r"C:\tam\1.txt".to_owned()];
        let copy_only = Allowed::new(&paths, r"C:\b", true, false);
        assert_eq!(copy_only.choose(NONE, true), Some(Action::Copy));
        assert_eq!(copy_only.choose(SHIFT, true), None);
    }

    #[test]
    fn chu_cai_o_dia() {
        assert_eq!(drive_letter(r"D:\a"), Some('d'));
        assert_eq!(drive_letter(r"\\?\C:\a"), Some('c'));
        assert_eq!(drive_letter(r"\\may\chung"), None);
    }
}
