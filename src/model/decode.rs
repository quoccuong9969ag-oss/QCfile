//! Đọc chữ từ nội dung file: đoán bảng mã của file chữ, bỏ thẻ trong XML của Word, Excel.

/// Chữ trong một file. `None` là file không phải file chữ. `is_whole` là `bytes` có đủ cả file không.
pub fn text(bytes: &[u8], is_whole: bool) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return Some(String::from_utf8_lossy(rest).into_owned());
    }
    if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        return Some(wide(rest, u16::from_le_bytes));
    }
    if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        return Some(wide(rest, u16::from_be_bytes));
    }
    // File nhị phân hầu như luôn có byte 0 ở phần đầu.
    if bytes[..bytes.len().min(8192)].contains(&0) {
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text.to_owned()),
        // Đọc nửa chừng một chữ thì vẫn là UTF-8.
        Err(error) if error.error_len().is_none() && !is_whole => {
            Some(String::from_utf8_lossy(&bytes[..error.valid_up_to()]).into_owned())
        }
        Err(_) => Some(bytes.iter().map(|byte| windows_1252(*byte)).collect()),
    }
}

fn wide(bytes: &[u8], join: fn([u8; 2]) -> u16) -> String {
    let units = bytes.chunks_exact(2).map(|pair| join([pair[0], pair[1]]));
    char::decode_utf16(units)
        .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Bảng mã cũ của Windows; khác Latin-1 ở 32 ký tự.
fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// Bỏ thẻ XML. Hết một đoạn, một ô hay một dòng thì xuống dòng; thẻ khác thì chữ liền nhau, vì Word hay
/// cắt một từ thành nhiều mảnh.
pub fn without_tags(xml: &str) -> String {
    const BREAKS: [&str; 8] = [
        "/w:p", "/a:p", "/si", "/c", "/row", "/text:p", "/text:h", "w:br/",
    ];
    let mut out = String::with_capacity(xml.len() / 4);
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        unescape(&rest[..start], &mut out);
        let Some(end) = rest[start..].find('>') else {
            return out;
        };
        let tag = &rest[start + 1..start + end];
        if BREAKS.contains(&tag) {
            out.push('\n');
        } else if tag.starts_with("w:tab/") || tag.starts_with("text:s") {
            out.push(' ');
        }
        rest = &rest[start + end + 1..];
    }
    unescape(rest, &mut out);
    out
}

fn unescape(text: &str, out: &mut String) {
    let mut parts = text.split('&');
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let Some((name, rest)) = part.split_once(';') else {
            out.push('&');
            out.push_str(part);
            continue;
        };
        let letter = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name.strip_prefix('#').and_then(|code| {
                let code = match code.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => code.parse(),
                };
                char::from_u32(code.ok()?)
            }),
        };
        out.extend(letter);
        out.push_str(rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cac_bang_ma() {
        let whole = |bytes: &[u8]| text(bytes, true);
        assert_eq!(whole("Hóa đơn".as_bytes()).unwrap(), "Hóa đơn");
        assert_eq!(whole(b"\xEF\xBB\xBFabc").unwrap(), "abc");
        let units: Vec<u8> = "\u{FEFF}Tiền ₫"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(whole(&units).unwrap(), "Tiền ₫");
        assert_eq!(whole(b"caf\xE9 \x80").unwrap(), "café €");
        assert_eq!(whole(b"MZ\0\0\x01"), None);
        assert_eq!(whole(b"").unwrap(), "");
        // Cắt giữa chữ "ó".
        assert_eq!(text(b"H\xC3", false).unwrap(), "H");
    }

    #[test]
    fn bo_the_xml() {
        let word = "<w:p><w:r><w:t>Hóa </w:t></w:r><w:r><w:t>đơn &amp; phiếu</w:t></w:r></w:p>\
                    <w:p><w:t>dòng 2 &#7897;</w:t></w:p>";
        assert_eq!(without_tags(word), "Hóa đơn & phiếu\ndòng 2 ộ\n");
        assert_eq!(without_tags("a < b"), "a ");
    }
}
