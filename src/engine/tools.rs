//! Công cụ thuần Rust (không phụ thuộc OS):
//! - Nhập bảng gõ tắt `.txt` định dạng UniKey / EVKey (`ukmacro.txt`, UTF-8 & UTF-16LE/BE).
//! - Xử lý văn bản Clipboard: bỏ dấu tiếng Việt, đổi HOA / thường / Viết Hoa Đầu Từ,
//!   chuyển mã TCVN3 (ABC) & VNI-Windows → Unicode.

use crate::config::MacroEntry;

/// Giải mã nội dung tệp văn bản (hỗ trợ UTF-16LE/BE BOM của UniKey và UTF-8 có/không BOM).
pub fn decode_text_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    let slice = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };
    String::from_utf8_lossy(slice).into_owned()
}

/// Phân tích bảng gõ tắt `.txt` của UniKey / EVKey (mỗi dòng `từ_tắt:cụm_thay_thế`).
pub fn parse_unikey_macro_txt(content: &str) -> Vec<MacroEntry> {
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if let Some((left, right)) = line.split_once(':') {
            let shortcut = left.trim();
            let replacement = right.trim();
            if !shortcut.is_empty() && !replacement.is_empty() {
                out.push(MacroEntry {
                    shortcut: shortcut.to_string(),
                    replacement: replacement.to_string(),
                    enabled: true,
                });
            }
        }
    }
    out
}

/// Các thao tác chuyển đổi nhanh văn bản trong Clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardAction {
    RemoveDiacritics,
    ToUpper,
    ToLower,
    ToTitleCase,
    Tcvn3ToUnicode,
    VniToUnicode,
}

impl ClipboardAction {
    pub fn done_message(self) -> &'static str {
        match self {
            Self::RemoveDiacritics => "Đã bỏ dấu tiếng Việt trong Clipboard",
            Self::ToUpper => "Đã chuyển chữ IN HOA trong Clipboard",
            Self::ToLower => "Đã chuyển chữ thường trong Clipboard",
            Self::ToTitleCase => "Đã viết hoa đầu từ trong Clipboard",
            Self::Tcvn3ToUnicode => "Đã chuyển mã TCVN3 → Unicode trong Clipboard",
            Self::VniToUnicode => "Đã chuyển mã VNI-Windows → Unicode trong Clipboard",
        }
    }
}

pub fn apply_clipboard_action(action: ClipboardAction, input: &str) -> String {
    match action {
        ClipboardAction::RemoveDiacritics => remove_vietnamese_diacritics(input),
        ClipboardAction::ToUpper => input.to_uppercase(),
        ClipboardAction::ToLower => input.to_lowercase(),
        ClipboardAction::ToTitleCase => to_title_case_vi(input),
        ClipboardAction::Tcvn3ToUnicode => tcvn3_to_unicode(input),
        ClipboardAction::VniToUnicode => vni_to_unicode(input),
    }
}

/// Bỏ toàn bộ dấu thanh và dấu mũ/móc tiếng Việt, giữ nguyên chữ hoa/thường.
pub fn remove_vietnamese_diacritics(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        // Bỏ dấu tổ hợp (Combining Diacritical Marks) nếu văn bản ở dạng NFD
        if matches!(ch, '\u{0300}'..='\u{0309}' | '\u{031B}' | '\u{0323}') {
            continue;
        }
        let mapped = match ch {
            'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ'
            | 'ẩ' | 'ẫ' | 'ậ' => 'a',
            'À' | 'Á' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ẳ' | 'Ẵ' | 'Ặ' | 'Â' | 'Ầ' | 'Ấ'
            | 'Ẩ' | 'Ẫ' | 'Ậ' => 'A',
            'đ' => 'd',
            'Đ' => 'D',
            'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => 'e',
            'È' | 'É' | 'Ẻ' | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ề' | 'Ế' | 'Ể' | 'Ễ' | 'Ệ' => 'E',
            'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
            'Ì' | 'Í' | 'Ỉ' | 'Ĩ' | 'Ị' => 'I',
            'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ'
            | 'ở' | 'ỡ' | 'ợ' => 'o',
            'Ò' | 'Ó' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ồ' | 'Ố' | 'Ổ' | 'Ỗ' | 'Ộ' | 'Ơ' | 'Ờ' | 'Ớ'
            | 'Ở' | 'Ỡ' | 'Ợ' => 'O',
            'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => 'u',
            'Ù' | 'Ú' | 'Ủ' | 'Ũ' | 'Ụ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ử' | 'Ữ' | 'Ự' => 'U',
            'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            'Ỳ' | 'Ý' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'Y',
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Viết hoa chữ cái đầu mỗi từ, hạ chữ thường phần còn lại (hỗ trợ đầy đủ Unicode tiếng Việt).
pub fn to_title_case_vi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut start_word = true;
    for ch in input.chars() {
        if ch.is_alphabetic() {
            if start_word {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                start_word = false;
            } else {
                for lo in ch.to_lowercase() {
                    out.push(lo);
                }
            }
        } else {
            out.push(ch);
            start_word = !ch.is_numeric();
        }
    }
    out
}

/// Chuyển mã TCVN3 (ABC / `.VnTime`) sang Unicode dựng sẵn.
pub fn tcvn3_to_unicode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            // Chữ hoa cơ bản TCVN3
            '¡' => 'Ă',
            '¢' => 'Â',
            '£' => 'Ê',
            '¤' => 'Ô',
            '¥' => 'Ơ',
            '¦' => 'Ư',
            '§' => 'Đ',
            // Chữ thường TCVN3
            'µ' => 'à',
            '¸' => 'á',
            '¶' => 'ả',
            '·' => 'ã',
            '¹' => 'ạ',
            '¨' => 'ă',
            '»' => 'ằ',
            '¾' => 'ắ',
            '¼' => 'ẳ',
            '½' => 'ẵ',
            'Æ' => 'ặ',
            '©' => 'â',
            'Ç' => 'ầ',
            'Ê' => 'ấ',
            'È' => 'ẩ',
            'É' => 'ẫ',
            'Ë' => 'ậ',
            '®' => 'đ',
            'Ì' => 'è',
            'Ð' => 'é',
            'Î' => 'ẻ',
            'Ï' => 'ẽ',
            'Ñ' => 'ẹ',
            'ª' => 'ê',
            'Ò' => 'ề',
            'Õ' => 'ế',
            'Ó' => 'ể',
            'Ô' => 'ễ',
            'Ö' => 'ệ',
            '×' => 'ì',
            'Ý' => 'í',
            'Ø' => 'ỉ',
            'Ü' => 'ĩ',
            'Þ' => 'ị',
            'ß' => 'ò',
            'ã' => 'ó',
            'á' => 'ỏ',
            'â' => 'õ',
            'ä' => 'ọ',
            '«' => 'ô',
            'å' => 'ồ',
            'è' => 'ố',
            'æ' => 'ổ',
            'ç' => 'ỗ',
            'é' => 'ộ',
            '¬' => 'ơ',
            'ê' => 'ờ',
            'í' => 'ớ',
            'ë' => 'ở',
            'ì' => 'ỡ',
            'î' => 'ợ',
            'ï' => 'ù',
            'ó' => 'ú',
            'ñ' => 'ủ',
            'ò' => 'ũ',
            'ô' => 'ụ',
            '­' => 'ư',
            'õ' => 'ừ',
            'ø' => 'ứ',
            'ö' => 'ử',
            '÷' => 'ữ',
            'ù' => 'ự',
            'ú' => 'ỳ',
            'ý' => 'ý',
            'û' => 'ỷ',
            'ü' => 'ỹ',
            'þ' => 'ỵ',
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Chuyển mã VNI-Windows (2 ký tự: nguyên âm + ký tự dấu) sang Unicode dựng sẵn.
pub fn vni_to_unicode(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        // Ký tự đơn VNI-Windows (đ/Đ, ơ/Ơ, ư/Ư, ì/í/ỉ/ĩ/ị)
        let single = match c {
            'ñ' => Some('đ'),
            'Ñ' => Some('Đ'),
            'ô' => Some('ơ'),
            'Ô' => Some('Ơ'),
            'ö' => Some('ư'),
            'Ö' => Some('Ư'),
            'ì' => Some('ì'),
            'í' => Some('í'),
            'æ' => Some('ỉ'),
            'ó' => Some('ĩ'),
            'ò' => Some('ị'),
            'Ì' => Some('Ì'),
            'Í' => Some('Í'),
            'Æ' => Some('Ỉ'),
            'Ó' => Some('Ĩ'),
            'Ò' => Some('Ị'),
            _ => None,
        };

        // Kiểm tra cặp 2 ký tự (nguyên âm + dấu VNI) trước khi rơi về ký tự đơn
        if i + 1 < chars.len() {
            if let Some(pair) = match_vni_pair(c, chars[i + 1]) {
                out.push(pair);
                i += 2;
                continue;
            }
        }

        if let Some(s) = single {
            out.push(s);
        } else {
            out.push(c);
        }
        i += 1;
    }

    out
}

fn match_vni_pair(base: char, mark: char) -> Option<char> {
    match (base, mark) {
        // a / A
        ('a', 'ù') => Some('á'),
        ('a', 'ø') => Some('à'),
        ('a', 'û') => Some('ả'),
        ('a', 'õ') => Some('ã'),
        ('a', 'ï') => Some('ạ'),
        ('a', 'ê') => Some('ă'),
        ('a', 'è') => Some('ằ'),
        ('a', 'é') => Some('ắ'),
        ('a', 'ú') => Some('ẳ'),
        ('a', 'ü') => Some('ẵ'),
        ('a', 'ë') => Some('ặ'),
        ('a', 'â') => Some('â'),
        ('a', 'à') => Some('ầ'),
        ('a', 'á') => Some('ấ'),
        ('a', 'å') => Some('ẩ'),
        ('a', 'ã') => Some('ẫ'),
        ('a', 'ä') => Some('ậ'),
        ('A', 'Ù') => Some('Á'),
        ('A', 'Ø') => Some('À'),
        ('A', 'Û') => Some('Ả'),
        ('A', 'Õ') => Some('Ã'),
        ('A', 'Ï') => Some('Ạ'),
        ('A', 'Ê') => Some('Ă'),
        ('A', 'È') => Some('Ằ'),
        ('A', 'É') => Some('Ắ'),
        ('A', 'Ú') => Some('Ẳ'),
        ('A', 'Ü') => Some('Ẵ'),
        ('A', 'Ë') => Some('Ặ'),
        ('A', 'Â') => Some('Â'),
        ('A', 'À') => Some('Ầ'),
        ('A', 'Á') => Some('Ấ'),
        ('A', 'Å') => Some('Ẩ'),
        ('A', 'Ã') => Some('Ẫ'),
        ('A', 'Ä') => Some('Ậ'),
        // e / E
        ('e', 'ù') => Some('é'),
        ('e', 'ø') => Some('è'),
        ('e', 'û') => Some('ẻ'),
        ('e', 'õ') => Some('ẽ'),
        ('e', 'ï') => Some('ẹ'),
        ('e', 'â') => Some('ê'),
        ('e', 'à') => Some('ề'),
        ('e', 'á') => Some('ế'),
        ('e', 'å') => Some('ể'),
        ('e', 'ã') => Some('ễ'),
        ('e', 'ä') => Some('ệ'),
        ('E', 'Ù') => Some('É'),
        ('E', 'Ø') => Some('È'),
        ('E', 'Û') => Some('Ẻ'),
        ('E', 'Õ') => Some('Ẽ'),
        ('E', 'Ï') => Some('Ẹ'),
        ('E', 'Â') => Some('Ê'),
        ('E', 'À') => Some('Ề'),
        ('E', 'Á') => Some('Ế'),
        ('E', 'Å') => Some('Ể'),
        ('E', 'Ã') => Some('Ễ'),
        ('E', 'Ä') => Some('Ệ'),
        // o / O / ơ / Ơ
        ('o', 'ù') => Some('ó'),
        ('o', 'ø') => Some('ò'),
        ('o', 'û') => Some('ỏ'),
        ('o', 'õ') => Some('õ'),
        ('o', 'ï') => Some('ọ'),
        ('o', 'â') => Some('ô'),
        ('o', 'à') => Some('ồ'),
        ('o', 'á') => Some('ố'),
        ('o', 'å') => Some('ổ'),
        ('o', 'ã') => Some('ỗ'),
        ('o', 'ä') => Some('ộ'),
        ('ô', 'ù') => Some('ớ'),
        ('ô', 'ø') => Some('ờ'),
        ('ô', 'û') => Some('ở'),
        ('ô', 'õ') => Some('ỡ'),
        ('ô', 'ï') => Some('ợ'),
        ('O', 'Ù') => Some('Ó'),
        ('O', 'Ø') => Some('Ò'),
        ('O', 'Û') => Some('Ỏ'),
        ('O', 'Õ') => Some('Õ'),
        ('O', 'Ï') => Some('Ọ'),
        ('O', 'Â') => Some('Ô'),
        ('O', 'À') => Some('Ồ'),
        ('O', 'Á') => Some('Ố'),
        ('O', 'Å') => Some('Ổ'),
        ('O', 'Ã') => Some('Ỗ'),
        ('O', 'Ä') => Some('Ộ'),
        ('Ô', 'Ù') => Some('Ớ'),
        ('Ô', 'Ø') => Some('Ờ'),
        ('Ô', 'Û') => Some('Ở'),
        ('Ô', 'Õ') => Some('Ỡ'),
        ('Ô', 'Ï') => Some('Ợ'),
        // u / U / ư / Ư
        ('u', 'ù') => Some('ú'),
        ('u', 'ø') => Some('ù'),
        ('u', 'û') => Some('ủ'),
        ('u', 'õ') => Some('ũ'),
        ('u', 'ï') => Some('ụ'),
        ('ö', 'ù') => Some('ứ'),
        ('ö', 'ø') => Some('ừ'),
        ('ö', 'û') => Some('ử'),
        ('ö', 'õ') => Some('ữ'),
        ('ö', 'ï') => Some('ự'),
        ('U', 'Ù') => Some('Ú'),
        ('U', 'Ø') => Some('Ù'),
        ('U', 'Û') => Some('Ủ'),
        ('U', 'Õ') => Some('Ũ'),
        ('U', 'Ï') => Some('Ụ'),
        ('Ö', 'Ù') => Some('Ứ'),
        ('Ö', 'Ø') => Some('Ừ'),
        ('Ö', 'Û') => Some('Ử'),
        ('Ö', 'Õ') => Some('Ữ'),
        ('Ö', 'Ï') => Some('Ự'),
        // y / Y
        ('y', 'ù') => Some('ý'),
        ('y', 'ø') => Some('ỳ'),
        ('y', 'û') => Some('ỷ'),
        ('y', 'õ') => Some('ỹ'),
        ('y', 'ï') => Some('ỵ'),
        ('Y', 'Ù') => Some('Ý'),
        ('Y', 'Ø') => Some('Ỳ'),
        ('Y', 'Û') => Some('Ỷ'),
        ('Y', 'Õ') => Some('Ỹ'),
        ('Y', 'Ï') => Some('Ỵ'),
        _ => None,
    }
}
