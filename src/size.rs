//! Human-readable byte sizes.

/// Binary units used for display (1 KiB = 1024 bytes).
const UNITS: [&str; 7] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];

/// Formats a byte count as a short human-readable string, e.g. `1.5 MiB`.
///
/// Values below 1 KiB are printed exactly; larger values get one decimal
/// (or none once they reach three digits).
pub fn human(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Parses sizes such as `500`, `10K`, `1.5MiB`, `2 GB` or `3g` into bytes.
///
/// Both decimal-looking (`KB`) and binary (`KiB`) suffixes are treated as
/// powers of 1024, matching how sizes are displayed.
pub fn parse(input: &str) -> Result<u64, String> {
    let s = input.trim();
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (num, suffix) = s.split_at(split);
    let number: f64 = num
        .parse()
        .map_err(|_| format!("invalid size {input:?}: expected a number like 10M or 1.5GiB"))?;
    let exponent = match suffix.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 0,
        "k" | "kb" | "kib" => 1,
        "m" | "mb" | "mib" => 2,
        "g" | "gb" | "gib" => 3,
        "t" | "tb" | "tib" => 4,
        "p" | "pb" | "pib" => 5,
        other => return Err(format!("invalid size {input:?}: unknown unit {other:?}")),
    };
    let bytes = number * 1024f64.powi(exponent);
    if !bytes.is_finite() || bytes < 0.0 || bytes > u64::MAX as f64 {
        return Err(format!("invalid size {input:?}: out of range"));
    }
    Ok(bytes.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes() {
        let cases = [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KiB"),
            (1536, "1.5 KiB"),
            (10 * 1024 * 1024, "10.0 MiB"),
            (150 * 1024 * 1024, "150 MiB"),
            (5 * 1024u64.pow(4), "5.0 TiB"),
            (u64::MAX, "16.0 EiB"),
        ];
        for (bytes, want) in cases {
            assert_eq!(human(bytes), want, "human({bytes})");
        }
    }

    #[test]
    fn parses_sizes() {
        let cases = [
            ("0", 0),
            ("500", 500),
            ("10K", 10 * 1024),
            ("1.5MiB", 1024 * 1024 * 3 / 2),
            ("2 GB", 2 * 1024u64.pow(3)),
            ("3g", 3 * 1024u64.pow(3)),
            (" 7b ", 7),
        ];
        for (input, want) in cases {
            assert_eq!(parse(input), Ok(want), "parse({input:?})");
        }
    }

    #[test]
    fn rejects_bad_sizes() {
        for input in ["", "abc", "10X", "1.2.3M", "-5"] {
            assert!(parse(input).is_err(), "parse({input:?}) should fail");
        }
    }
}

/// Formats an integer with comma thousands separators, e.g. `66076` -> `66,076`.
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod thousands_tests {
    use super::thousands;

    #[test]
    fn groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(66_076), "66,076");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
