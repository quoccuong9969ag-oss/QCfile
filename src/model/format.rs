//! Viết số, cỡ và ngày theo kiểu Việt Nam.

/// `1234567` thành `1.234.567`.
pub fn count(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() * 4 / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    out
}

/// `1300000` thành `1,2 MB`.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["byte", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    // 1023,95 làm tròn thành 1024,0, nên đổi đơn vị sớm hơn một chút.
    while value >= 1023.95 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        return format!("{bytes} byte");
    }
    let text = if value < 100.0 {
        format!("{value:.1}").replace('.', ",")
    } else {
        format!("{value:.0}")
    };
    format!("{} {}", text.trim_end_matches(",0"), UNITS[unit])
}

/// `3725` giây thành `1:02:05`.
pub fn length(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viet_so() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1_234_567), "1.234.567");
        assert_eq!(size(1023), "1023 byte");
        assert_eq!(size(1024), "1 KB");
        assert_eq!(size(1_300_000), "1,2 MB");
        assert_eq!(size(1_048_575), "1 MB");
        assert_eq!((&*length(65), &*length(3725)), ("1:05", "1:02:05"));
        assert_eq!(size(44_023_414_784), "41 GB");
    }
}
