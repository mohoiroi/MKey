/// Các nguyên âm gốc trong tiếng Việt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseVowel {
    A,
    E,
    I,
    O,
    U,
    Y,
}

/// Dấu phụ trên nguyên âm (mũ ^, trăng ă, móc ơ/ư).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VowelMark {
    None,
    /// â, ê, ô
    Circumflex,
    /// ă
    Breve,
    /// ơ, ư
    Horn,
}

/// 6 thanh điệu tiếng Việt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    None = 0,
    /// Sắc (á)
    Acute = 1,
    /// Huyền (à)
    Grave = 2,
    /// Hỏi (ả)
    Hook = 3,
    /// Ngã (ã)
    Tilde = 4,
    /// Nặng (ạ)
    Dot = 5,
}

impl Tone {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Tone::Acute,
            2 => Tone::Grave,
            3 => Tone::Hook,
            4 => Tone::Tilde,
            5 => Tone::Dot,
            _ => Tone::None,
        }
    }
}

/// Thông tin đầy đủ của một ký tự nguyên âm tiếng Việt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VowelInfo {
    pub base: BaseVowel,
    pub mark: VowelMark,
    pub tone: Tone,
    pub upper: bool,
}

/// Bảng 12 dạng nguyên âm cơ bản x 6 thanh điệu (chữ thường).
/// Thứ tự thanh điệu: [None, Acute, Grave, Hook, Tilde, Dot]
const VOWEL_ROWS: [(BaseVowel, VowelMark, [char; 6], [char; 6]); 12] = [
    (
        BaseVowel::A,
        VowelMark::None,
        ['a', 'á', 'à', 'ả', 'ã', 'ạ'],
        ['A', 'Á', 'À', 'Ả', 'Ã', 'Ạ'],
    ),
    (
        BaseVowel::A,
        VowelMark::Breve,
        ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
        ['Ă', 'Ắ', 'Ằ', 'Ẳ', 'Ẵ', 'Ặ'],
    ),
    (
        BaseVowel::A,
        VowelMark::Circumflex,
        ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
        ['Â', 'Ấ', 'Ầ', 'Ẩ', 'Ẫ', 'Ậ'],
    ),
    (
        BaseVowel::E,
        VowelMark::None,
        ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'],
        ['E', 'É', 'È', 'Ẻ', 'Ẽ', 'Ẹ'],
    ),
    (
        BaseVowel::E,
        VowelMark::Circumflex,
        ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'],
        ['Ê', 'Ế', 'Ề', 'Ể', 'Ễ', 'Ệ'],
    ),
    (
        BaseVowel::I,
        VowelMark::None,
        ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'],
        ['I', 'Í', 'Ì', 'Ỉ', 'Ĩ', 'Ị'],
    ),
    (
        BaseVowel::O,
        VowelMark::None,
        ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'],
        ['O', 'Ó', 'Ò', 'Ỏ', 'Õ', 'Ọ'],
    ),
    (
        BaseVowel::O,
        VowelMark::Circumflex,
        ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
        ['Ô', 'Ố', 'Ồ', 'Ổ', 'Ỗ', 'Ộ'],
    ),
    (
        BaseVowel::O,
        VowelMark::Horn,
        ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
        ['Ơ', 'Ớ', 'Ờ', 'Ở', 'Ỡ', 'Ợ'],
    ),
    (
        BaseVowel::U,
        VowelMark::None,
        ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'],
        ['U', 'Ú', 'Ù', 'Ủ', 'Ũ', 'Ụ'],
    ),
    (
        BaseVowel::U,
        VowelMark::Horn,
        ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'],
        ['Ư', 'Ứ', 'Ừ', 'Ử', 'Ữ', 'Ự'],
    ),
    (
        BaseVowel::Y,
        VowelMark::None,
        ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
        ['Y', 'Ý', 'Ỳ', 'Ỷ', 'Ỹ', 'Ỵ'],
    ),
];

/// Phân tách một ký tự Unicode tiếng Việt thành (nguyên âm gốc, dấu phụ, thanh điệu, chữ hoa).
pub fn parse_vowel(c: char) -> Option<VowelInfo> {
    for &(base, mark, lower_row, upper_row) in &VOWEL_ROWS {
        for (i, &lc) in lower_row.iter().enumerate() {
            if lc == c {
                return Some(VowelInfo {
                    base,
                    mark,
                    tone: Tone::from_index(i),
                    upper: false,
                });
            }
        }
        for (i, &uc) in upper_row.iter().enumerate() {
            if uc == c {
                return Some(VowelInfo {
                    base,
                    mark,
                    tone: Tone::from_index(i),
                    upper: true,
                });
            }
        }
    }
    None
}

/// Ghép lại ký tự nguyên âm Unicode từ thông tin chi tiết.
pub fn compose_vowel(info: VowelInfo) -> Option<char> {
    for &(base, mark, lower_row, upper_row) in &VOWEL_ROWS {
        if base == info.base && mark == info.mark {
            return Some(if info.upper {
                upper_row[info.tone.index()]
            } else {
                lower_row[info.tone.index()]
            });
        }
    }
    None
}

pub fn is_vowel(c: char) -> bool {
    parse_vowel(c).is_some()
}

pub fn strip_tone(c: char) -> char {
    if let Some(mut info) = parse_vowel(c) {
        info.tone = Tone::None;
        compose_vowel(info).unwrap_or(c)
    } else {
        c
    }
}

pub fn apply_tone(c: char, tone: Tone) -> char {
    if let Some(mut info) = parse_vowel(c) {
        info.tone = tone;
        compose_vowel(info).unwrap_or(c)
    } else {
        c
    }
}

/// Chuyển đổi dấu phụ của nguyên âm (trả về None nếu nguyên âm không hỗ trợ dấu phụ này).
pub fn apply_mark(c: char, mark: VowelMark) -> Option<char> {
    let mut info = parse_vowel(c)?;
    info.mark = mark;
    compose_vowel(info)
}

/// Lấy dạng chữ thường không thanh điệu (vẫn giữ dấu phụ â/ă/ê/ô/ơ/ư và đ).
pub fn to_lower_no_tone(c: char) -> char {
    if let Some(mut info) = parse_vowel(c) {
        info.tone = Tone::None;
        info.upper = false;
        compose_vowel(info).unwrap_or(c)
    } else if c == 'Đ' {
        'đ'
    } else {
        c.to_ascii_lowercase()
    }
}

/// Chuyển d <-> đ (giữ nguyên hoa/thường).
pub fn toggle_d_bar(c: char) -> Option<char> {
    match c {
        'd' => Some('đ'),
        'D' => Some('Đ'),
        'đ' => Some('d'),
        'Đ' => Some('D'),
        _ => None,
    }
}

pub fn is_d_bar(c: char) -> bool {
    matches!(c, 'đ' | 'Đ')
}

pub fn is_plain_d(c: char) -> bool {
    matches!(c, 'd' | 'D')
}

/// Đưa ký tự tiếng Việt về chữ cái ASCII thường (bỏ hết dấu phụ, thanh điệu, đ -> d).
pub fn to_plain_lower_ascii(c: char) -> char {
    if let Some(info) = parse_vowel(c) {
        match info.base {
            BaseVowel::A => 'a',
            BaseVowel::E => 'e',
            BaseVowel::I => 'i',
            BaseVowel::O => 'o',
            BaseVowel::U => 'u',
            BaseVowel::Y => 'y',
        }
    } else if matches!(c, 'đ' | 'Đ') {
        'd'
    } else {
        c.to_ascii_lowercase()
    }
}

/// Chuyển ký tự tiếng Việt sang chữ hoa (dùng cho gõ tắt).
pub fn to_viet_uppercase(s: &str) -> String {
    s.chars()
        .map(|c| {
            if let Some(mut info) = parse_vowel(c) {
                info.upper = true;
                compose_vowel(info).unwrap_or(c)
            } else if c == 'đ' {
                'Đ'
            } else {
                c.to_uppercase().next().unwrap_or(c)
            }
        })
        .collect()
}

/// Viết hoa chữ cái đầu tiên của chuỗi tiếng Việt.
pub fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let first_upper = if let Some(mut info) = parse_vowel(first) {
        info.upper = true;
        compose_vowel(info).unwrap_or(first)
    } else if first == 'đ' {
        'Đ'
    } else {
        first.to_uppercase().next().unwrap_or(first)
    };
    let mut out = String::with_capacity(s.len());
    out.push(first_upper);
    out.push_str(chars.as_str());
    out
}
