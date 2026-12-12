
use std::borrow::Cow;

use encoding_rs::{BIG5, Encoding, GB18030, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE};

/// How a text was decoded, for logs and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoded {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Legacy(&'static str),
    LossyUtf8,
}

/// Bytes looked at by the legacy sniff; enough for any real file to show its shape.
const SNIFF_BYTES: usize = 256 * 1024;

pub fn decode(bytes: &[u8]) -> (Cow<'_, str>, Decoded) {
    if let Some((encoding, bom)) = Encoding::for_bom(bytes) {
        let (text, _) = encoding.decode_without_bom_handling(&bytes[bom..]);
        let how = if encoding == UTF_8 {
            Decoded::Utf8Bom
        } else if encoding == UTF_16LE {
            Decoded::Utf16Le
        } else {
            Decoded::Utf16Be
        };
        return (text, how);
    }
    // Latin UTF-16 without a mark is valid UTF-8 too (its zero bytes are NUL characters), so its zero
    // pattern is looked for first.
    if let Some(encoding) = utf16_by_zeros(bytes) {
        let (text, _) = encoding.decode_without_bom_handling(bytes);
        let how = if encoding == UTF_16LE { Decoded::Utf16Le } else { Decoded::Utf16Be };
        return (text, how);
    }
    // A file cut at a byte limit may end inside a character: an error only at the very end is fine.
    match std::str::from_utf8(bytes) {
        Ok(_) => return (String::from_utf8_lossy(bytes), Decoded::Utf8),
        Err(error) if error.error_len().is_none() => return (String::from_utf8_lossy(bytes), Decoded::Utf8),
        Err(_) => {}
    }
    if let Some(encoding) = utf16_without_bom(bytes) {
        let (text, _) = encoding.decode_without_bom_handling(bytes);
        let how = if encoding == UTF_16LE { Decoded::Utf16Le } else { Decoded::Utf16Be };
        return (text, how);
    }
    let head = &bytes[..bytes.len().min(SNIFF_BYTES)];
    if let Some(family) = sniff(head).or_else(|| sniff_prose(head)) {
        let (text, _) = family.decode_without_bom_handling(bytes);
        return (text, Decoded::Legacy(family.name()));
    }
    (String::from_utf8_lossy(bytes), Decoded::LossyUtf8)
}

pub fn looks_binary(text: &str) -> bool {
    let (mut total, mut control) = (0usize, 0usize);
    for ch in text.chars().take(64 * 1024) {
        total += 1;
        if ch.is_control() && (ch as u32) < 0xA0 && !matches!(ch, '\t' | '\n' | '\r' | '\u{0B}' | '\u{0C}') {
            control += 1;
        }
    }
    total >= 32 && control * 20 >= total
}

/// UTF-16 without a byte-order mark, Latin text: most of one byte column is zero and almost none of the other.
fn utf16_by_zeros(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = &bytes[..bytes.len().min(SNIFF_BYTES) & !1];
    if head.len() < 16 {
        return None;
    }
    let pairs = head.len() / 2;
    let zeros_even = head.iter().step_by(2).filter(|&&b| b == 0).count();
    let zeros_odd = head.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
    if zeros_odd * 10 >= pairs * 3 && zeros_even * 50 <= pairs {
        return Some(UTF_16LE);
    }
    if zeros_even * 10 >= pairs * 3 && zeros_odd * 50 <= pairs {
        return Some(UTF_16BE);
    }
    None
}

/// UTF-16 without a byte-order mark, CJK text (no zero bytes): the whole decodes with no error and nearly
/// every character is a CJK ideograph, kana, hangul, ASCII or common punctuation.
fn utf16_without_bom(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = &bytes[..bytes.len().min(SNIFF_BYTES) & !1];
    if head.len() < 16 {
        return None;
    }
    [UTF_16LE, UTF_16BE].into_iter().find(|&encoding| {
        let (text, errors) = encoding.decode_without_bom_handling(head);
        if errors {
            return false;
        }
        let (mut total, mut plausible, mut cjk) = (0usize, 0usize, 0usize);
        for ch in text.chars() {
            total += 1;
            let code = ch as u32;
            let is_cjk = (0x4E00..=0x9FFF).contains(&code)
                || (0x3400..=0x4DBF).contains(&code)
                || (0x3040..=0x30FF).contains(&code)
                || (0xAC00..=0xD7AF).contains(&code);
            cjk += usize::from(is_cjk);
            if is_cjk
                || matches!(ch, '\t' | '\n' | '\r')
                || (0x20..=0x7E).contains(&code)
                || (0x3000..=0x303F).contains(&code)
                || (0xFF00..=0xFFEF).contains(&code)
            {
                plausible += 1;
            }
        }
        total >= 8 && plausible * 100 >= total * 97 && cjk * 4 >= total
    })
}

// ---------------------------------------------------------------------------------------------------
// Ported from DigUp-RS `crates/core/src/charset.rs` (MIT). Comments shortened; logic unchanged.
// ---------------------------------------------------------------------------------------------------

const CANDIDATES: &[&Encoding] = &[GB18030, BIG5, SHIFT_JIS];
const GB_TRAIL_CORE_MIN: f64 = 0.85;

fn min_own_share(name: &str) -> f64 {
    match name {
        "Shift_JIS" => 0.03,
        _ => 0.05,
    }
}

#[derive(Default)]
struct Tally {
    ascii: usize,
    ws: usize,
    control: usize,
    own: usize,
    total: usize,
}

fn tally(text: &str, encoding: &'static Encoding) -> Tally {
    let mut t = Tally::default();
    for ch in text.chars() {
        t.total += 1;
        let code = ch as u32;
        match ch {
            '\t' | '\n' | '\r' => t.ws += 1,
            _ if (0x20..=0x7E).contains(&code) => t.ascii += 1,
            _ if (code <= 0x1F || code == 0x7F || (0x80..=0x9F).contains(&code)) => t.control += 1,
            _ => {
                if is_own_script(code, encoding) {
                    t.own += 1
                }
            }
        }
    }
    t
}

fn is_own_script(code: u32, encoding: &'static Encoding) -> bool {
    let ideograph = (0x4E00..=0x9FFF).contains(&code) || (0x3400..=0x4DBF).contains(&code);
    match encoding.name() {
        "gb18030" | "Big5" => ideograph,
        "Shift_JIS" => ideograph || (0x3040..=0x30FF).contains(&code),
        _ => false,
    }
}

fn gb_trail_core_share(bytes: &[u8]) -> f64 {
    let (mut core, mut trails, mut i) = (0usize, 0usize, 0usize);
    while i < bytes.len() {
        let lead = bytes[i];
        if lead <= 0x80 {
            i += 1;
            continue;
        }
        let Some(&trail) = bytes.get(i + 1) else { break };
        if (0x40..=0x7E).contains(&trail) || (0xA1..=0xFE).contains(&trail) {
            trails += 1;
            if trail >= 0xA1 {
                core += 1;
            }
            i += 2;
        } else if (0x30..=0x39).contains(&trail) && i + 4 <= bytes.len() {
            trails += 2;
            i += 4;
        } else {
            i += 1;
        }
    }
    if trails == 0 { 0.0 } else { core as f64 / trails as f64 }
}

#[path = "charset_frequent.rs"]
mod frequent;
use frequent::{FREQUENT_SIMPLIFIED, FREQUENT_TRADITIONAL};

fn sniff_prose(bytes: &[u8]) -> Option<&'static Encoding> {
    static SETS: std::sync::OnceLock<(std::collections::HashSet<char>, std::collections::HashSet<char>)> =
        std::sync::OnceLock::new();
    let (simplified, traditional) = SETS.get_or_init(|| {
        (
            FREQUENT_SIMPLIFIED.concat().chars().collect(),
            FREQUENT_TRADITIONAL.concat().chars().collect(),
        )
    });
    if bytes.is_empty() || bytes.contains(&0) {
        return None;
    }
    let bytes = match bytes.iter().rposition(|byte| *byte < 0x80) {
        Some(last_ascii) if bytes.len() - last_ascii > 1 && bytes.len() == SNIFF_BYTES => &bytes[..=last_ascii],
        _ => bytes,
    };
    let mut best: Option<(f64, &'static Encoding)> = None;
    for &family in CANDIDATES {
        let (decoded, had_errors) = family.decode_without_bom_handling(bytes);
        if had_errors {
            continue;
        }
        let t = tally(&decoded, family);
        if t.total < 8 || t.control > 0 || (t.own as f64) < 0.30 * t.total as f64 {
            continue;
        }
        let frequent = decoded
            .chars()
            .filter(|ch| match family.name() {
                "gb18030" => simplified.contains(ch),
                "Big5" => traditional.contains(ch),
                _ => ('\u{3040}'..='\u{309F}').contains(ch),
            })
            .count();
        let share = frequent as f64 / t.total as f64;
        // Natural prose contains more common characters than arbitrary GB2312 sequences.
        if share < 0.5 {
            continue;
        }
        match best {
            Some((previous, _)) if previous >= share => {}
            _ => best = Some((share, family)),
        }
    }
    best.map(|(_, family)| family)
}

/// DigUp-RS `sniff`, on (a prefix of) the file. `None` declines.
fn sniff(bytes: &[u8]) -> Option<&'static Encoding> {
    if bytes.is_empty() || !bytes.iter().any(|byte| *byte >= 0x80) || bytes.contains(&0) {
        return None;
    }
    // SeekGrain: a prefix may end inside a two-byte character; drop a dangling lead byte.
    let bytes = match bytes.iter().rposition(|byte| *byte < 0x80) {
        Some(last_ascii) if bytes.len() - last_ascii > 1 && bytes.len() == SNIFF_BYTES => &bytes[..=last_ascii],
        _ => bytes,
    };
    let mut best: Option<(f64, &'static Encoding)> = None;
    for &family in CANDIDATES {
        let (decoded, had_errors) = family.decode_without_bom_handling(bytes);
        if had_errors {
            continue;
        }
        if family.name() == "gb18030" && gb_trail_core_share(bytes) < GB_TRAIL_CORE_MIN {
            continue;
        }
        let t = tally(&decoded, family);
        if t.total < 8 || t.control > 0 {
            continue;
        }
        if ((t.ascii + t.ws) as f64 / t.total as f64) < 0.30 {
            continue;
        }
        let own_share = t.own as f64 / t.total as f64;
        if own_share < min_own_share(family.name()) {
            continue;
        }
        match best {
            Some((previous, _)) if previous >= own_share => {}
            _ => best = Some((own_share, family)),
        }
    }
    best.map(|(_, family)| family)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZH: &str = "国庆节放假安排：10月1日至7日放假调休，共7天。请各部门 note 2026 做好值班安排。\n";

    #[test]
    fn utf8_stays_exactly_as_before() {
        for text in ["plain ascii", "中文 UTF-8 文本 with ASCII", "emoji 🙂 and ünïcödé", ""] {
            let (decoded, how) = decode(text.as_bytes());
            assert_eq!(decoded, text);
            assert_eq!(how, Decoded::Utf8);
        }
    }

    #[test]
    fn utf8_cut_inside_a_character_is_still_utf8() {
        let bytes = "季度预算审批流程".as_bytes();
        let (_, how) = decode(&bytes[..bytes.len() - 1]);
        assert_eq!(how, Decoded::Utf8);
    }

    #[test]
    fn chinese_prose_without_ascii_is_read() {
        let simplified = "国庆节放假安排
十月一日至十月七日放假调休，共七天。九月二十九日（周日）正常上班。
";
        let gbk = encoding_rs::GBK.encode(simplified).0.into_owned();
        let (decoded, how) = decode(&gbk);
        assert_eq!(decoded, simplified);
        assert_eq!(how, Decoded::Legacy("gb18030"));

        let traditional = "颱風停班停課公告
因颱風來襲，明日全市停止上班上課。請民眾提前備妥飲用水與手電筒，並遠離海邊與山區。
";
        let big5 = BIG5.encode(traditional).0.into_owned();
        let (decoded, how) = decode(&big5);
        assert_eq!(decoded, traditional);
        assert_eq!(how, Decoded::Legacy("Big5"));
    }

    #[test]
    fn gbk_is_read() {
        let bytes = GB18030.encode(ZH).0.into_owned();
        let (decoded, how) = decode(&bytes);
        assert_eq!(decoded, ZH);
        assert_eq!(how, Decoded::Legacy("gb18030"));
    }

    #[test]
    fn big5_is_read() {
        let text = "會議紀要：今日討論中文搜尋的編碼問題 meeting 2024\n";
        let bytes = BIG5.encode(text).0.into_owned();
        let (decoded, how) = decode(&bytes);
        assert_eq!(decoded, text);
        assert_eq!(how, Decoded::Legacy("Big5"));
    }

    #[test]
    fn utf16_with_and_without_a_mark() {
        let le: Vec<u8> = ZH.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let be: Vec<u8> = ZH.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let with_mark = [vec![0xFF, 0xFE], le.clone()].concat();
        assert_eq!(decode(&with_mark), (Cow::Borrowed(ZH), Decoded::Utf16Le));
        let with_mark = [vec![0xFE, 0xFF], be.clone()].concat();
        assert_eq!(decode(&with_mark).1, Decoded::Utf16Be);
        assert_eq!(decode(&le).0, ZH);
        assert_eq!(decode(&le).1, Decoded::Utf16Le);
        assert_eq!(decode(&be).1, Decoded::Utf16Be);
        let english: Vec<u8> = "Quarterly budget approval process, step by step.\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode(&english).1, Decoded::Utf16Le);
    }

    #[test]
    fn binary_data_is_told_from_text() {
        let every_byte: Vec<u8> = (0..=255u8).cycle().take(16 * 1024).collect();
        assert!(looks_binary(&decode(&every_byte).0));
        assert!(!looks_binary("plain notes\r\n\twith tabs\u{0C} and a page break, 中文也可以。\n"));
        let coloured_log = "\u{1b}[32mINFO\u{1b}[0m the service started on port 8080 after 3 retries\n".repeat(20);
        assert!(!looks_binary(&coloured_log));
        assert!(!looks_binary("\u{0}\u{1}"));
    }

    #[test]
    fn binary_noise_is_not_taken_for_text() {
        let mut bytes: Vec<u8> = Vec::new();
        for i in 0..400u32 {
            bytes.push(0xC0 + (i % 26) as u8);
            bytes.push(0xA1 + ((i * 7) % 90) as u8);
        }
        assert_eq!(decode(&bytes).1, Decoded::LossyUtf8);
    }

    #[test]
    fn cyrillic_is_declined_like_digup_rs() {
        let cp = encoding_rs::WINDOWS_1251
            .encode("Привет, это русский текст report 2024\n")
            .0
            .into_owned();
        assert_eq!(decode(&cp).1, Decoded::LossyUtf8);
    }
}
