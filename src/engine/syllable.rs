use crate::engine::char_table::{is_vowel, parse_vowel, to_lower_no_tone, BaseVowel, Tone, VowelMark};

/// Kết quả phân tách cấu trúc một âm tiết tiếng Việt:
/// `[0..vowel_start]` = phụ âm đầu (onset)
/// `[vowel_start..vowel_end]` = cụm nguyên âm (vowel cluster)
/// `[vowel_end..len]` = phụ âm cuối (coda)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyllableParts {
    pub vowel_start: usize,
    pub vowel_end: usize,
    pub has_vowel_after_coda: bool,
}

/// Phân tách chuỗi ký tự thành phụ âm đầu, cụm nguyên âm, phụ âm cuối.
/// Xử lý chính xác các phụ âm đầu ghép `qu` và `gi`.
pub fn split_syllable(chars: &[char]) -> SyllableParts {
    let len = chars.len();
    let mut idx = 0;

    // Quét phụ âm đầu cơ bản
    while idx < len && !is_vowel(chars[idx]) {
        idx += 1;
    }

    if idx == len {
        return SyllableParts {
            vowel_start: len,
            vowel_end: len,
            has_vowel_after_coda: false,
        };
    }

    // Xử lý đặc biệt `qu` + nguyên âm khác (vd: qua, quý, quốc, quên)
    if idx == 1 && to_lower_no_tone(chars[0]) == 'q' {
        if let Some(v) = parse_vowel(chars[1]) {
            if v.base == BaseVowel::U && v.mark == VowelMark::None && len > 2 && is_vowel(chars[2])
            {
                idx = 2;
            }
        }
    }
    // Xử lý đặc biệt `gi` + nguyên âm khác (vd: gia, gió, giữ, giường, giếng)
    // Ngoại lệ: `gì`, `gìn` chỉ có 1 nguyên âm `i` nên `i` vẫn là nguyên âm chính.
    else if idx == 1 && to_lower_no_tone(chars[0]) == 'g' {
        if let Some(v) = parse_vowel(chars[1]) {
            if v.base == BaseVowel::I && len > 2 && is_vowel(chars[2]) {
                idx = 2;
            }
        }
    }

    let vowel_start = idx;
    while idx < len && is_vowel(chars[idx]) {
        idx += 1;
    }
    let vowel_end = idx;

    // Kiểm tra xem sau phụ âm cuối có xuất hiện thêm nguyên âm không (dấu hiệu từ tiếng Anh đa âm tiết)
    let has_vowel_after_coda = chars[vowel_end..].iter().any(|&c| is_vowel(c));

    SyllableParts {
        vowel_start,
        vowel_end,
        has_vowel_after_coda,
    }
}

const VALID_ONSETS: &[&str] = &[
    "", "b", "c", "ch", "d", "đ", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh",
    "nh", "p", "ph", "qu", "r", "s", "t", "th", "tr", "v", "x",
];

const VALID_CODAS: &[&str] = &["", "c", "ch", "m", "n", "ng", "nh", "p", "t"];

/// Các cụm nguyên âm hợp lệ trong lúc đang gõ (bao gồm trạng thái trung gian như ie, uo, ye, ue).
const VALID_PARTIAL_VOWELS: &[&str] = &[
    // 1 nguyên âm
    "a", "ă", "â", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y",
    // 2 nguyên âm
    "ai", "ao", "au", "ay", "âu", "ây", "eo", "êu", "ia", "ie", "iê", "iu", "oa", "oă", "oe",
    "oi", "ôi", "ơi", "oo", "ua", "uă", "uâ", "ue", "uê", "ui", "uo", "uô", "uơ", "uy", "ưa",
    "ưi", "ưo", "ươ", "ưu", "ya", "ye", "yê",
    // 3 nguyên âm
    "ieu", "iêu", "oai", "oao", "oay", "oeo", "uai", "uao", "uay", "uây", "ueo", "uoi", "uôi",
    "uou", "uơu", "uơi", "uya", "uye", "uyê", "uyu", "ưoi", "ươi", "ưou", "ươu", "yeu", "yêu",
];

/// Các cụm nguyên âm hợp lệ khi âm tiết đã hoàn thành (kết thúc bằng Space / dấu câu).
const VALID_COMPLETE_VOWELS: &[&str] = &[
    // 1 nguyên âm
    "a", "ă", "â", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y",
    // 2 nguyên âm
    "ai", "ao", "au", "ay", "âu", "ây", "eo", "êu", "ia", "iê", "iu", "oa", "oă", "oe", "oi",
    "ôi", "ơi", "oo", "ua", "uă", "uâ", "uê", "ui", "uô", "uơ", "uy", "ưa", "ưi", "ươ", "ưu",
    "ya", "yê",
    // 3 nguyên âm
    "iêu", "oai", "oao", "oay", "oeo", "uay", "uây", "uôi", "uya", "uyê", "uyu", "ươi", "ươu",
    "yêu",
];

fn str_lower_no_tone(slice: &[char]) -> String {
    slice.iter().map(|&c| to_lower_no_tone(c)).collect()
}

fn contains_foreign_letter(chars: &[char]) -> bool {
    chars.iter().any(|&c| {
        matches!(
            c.to_ascii_lowercase(),
            'f' | 'j' | 'w' | 'z'
        )
    })
}

fn current_tone(chars: &[char]) -> Tone {
    for &c in chars {
        if let Some(v) = parse_vowel(c) {
            if v.tone != Tone::None {
                return v.tone;
            }
        }
    }
    Tone::None
}

fn is_stop_coda(coda: &str) -> bool {
    matches!(coda, "c" | "ch" | "p" | "t")
}

/// Kiểm tra chính tả onset + nguyên âm theo quy tắc chính tả tiếng Việt.
fn onset_matches_vowel(onset: &str, vowel_cluster: &str) -> bool {
    let Some(first_v) = vowel_cluster.chars().next() else {
        return true;
    };
    match onset {
        "c" => !matches!(first_v, 'e' | 'ê' | 'i' | 'y'),
        "k" => matches!(first_v, 'e' | 'ê' | 'i' | 'y'),
        "gh" | "ngh" => matches!(first_v, 'e' | 'ê' | 'i'),
        "g" => !matches!(first_v, 'e' | 'ê'),
        "ng" => !matches!(first_v, 'e' | 'ê' | 'i'),
        "q" => false, // q bắt buộc phải đi cùng u (onset "qu")
        _ => true,
    }
}

/// Nhận diện các chuỗi chắc chắn mang cấu trúc từ tiếng Anh / đa âm tiết
/// (dài > 7 ký tự, có nguyên âm thứ 2 sau phụ âm cuối như `multi`, `server`, `system`,
/// hoặc phụ âm cuối không tồn tại trong tiếng Việt như `l`, `r`, `s`, `d`, `lt`, `st`...).
/// Vẫn cho phép từ lóng/viết tắt 1 âm tiết như `kô`, `zì`, `fải` khi người dùng tắt `spell_check`.
pub fn is_non_vietnamese_structure(chars: &[char]) -> bool {
    if chars.is_empty() {
        return false;
    }
    if chars.len() > 7 {
        return true;
    }
    let parts = split_syllable(chars);
    if parts.vowel_start == chars.len() {
        return false;
    }
    if parts.has_vowel_after_coda {
        return true;
    }
    let coda = str_lower_no_tone(&chars[parts.vowel_end..]);
    !coda.is_empty() && !VALID_CODAS.contains(&coda.as_str())
}

/// Kiểm tra nhanh trong lúc đang gõ xem chuỗi ký tự còn có khả năng trở thành
/// một âm tiết tiếng Việt hợp lệ hay không.
pub fn is_valid_partial_syllable(chars: &[char]) -> bool {
    if chars.is_empty() {
        return true;
    }
    // Âm tiết tiếng Việt dài nhất là 7 ký tự (nghiêng)
    if chars.len() > 7 {
        return false;
    }
    if contains_foreign_letter(chars) {
        return false;
    }

    let parts = split_syllable(chars);

    // Chưa có nguyên âm nào -> kiểm tra phụ âm đầu (hoặc tiền tố của phụ âm đầu, như "q")
    if parts.vowel_start == chars.len() {
        let onset = str_lower_no_tone(chars);
        return onset == "q" || VALID_ONSETS.contains(&onset.as_str());
    }

    if parts.has_vowel_after_coda {
        return false;
    }

    let onset = str_lower_no_tone(&chars[..parts.vowel_start]);
    let vowel = str_lower_no_tone(&chars[parts.vowel_start..parts.vowel_end]);
    let coda = str_lower_no_tone(&chars[parts.vowel_end..]);

    if !VALID_ONSETS.contains(&onset.as_str()) {
        // Cho phép trường hợp đang gõ `q` + `u` (chưa có nguyên âm thứ 2)
        if !(onset == "q" && vowel == "u" && coda.is_empty()) {
            return false;
        }
    } else if !onset_matches_vowel(&onset, &vowel) {
        return false;
    }

    if !VALID_PARTIAL_VOWELS.contains(&vowel.as_str()) {
        return false;
    }

    if !VALID_CODAS.contains(&coda.as_str()) {
        return false;
    }

    // Kiểm tra tương thích phụ âm cuối tắc (c, ch, p, t) với thanh điệu:
    // chỉ chấp nhận ngang (đang gõ), sắc hoặc nặng.
    if is_stop_coda(&coda) {
        let tone = current_tone(&chars[parts.vowel_start..parts.vowel_end]);
        if !matches!(tone, Tone::None | Tone::Acute | Tone::Dot) {
            return false;
        }
    }

    // `nh` và `ch` chỉ đi sau a, ê, i, y, oa, uê, uy (và trạng thái tạm e trước khi thành ê)
    if matches!(coda.as_str(), "nh" | "ch")
        && !matches!(
            vowel.as_str(),
            "a" | "e" | "ê" | "i" | "y" | "oa" | "ue" | "uê" | "uy"
        )
    {
        return false;
    }

    // Các nguyên âm đôi kết thúc bằng bán nguyên âm (ai, ao, au, ay, oi, ui, ...) không thể có phụ âm cuối
    if !coda.is_empty()
        && matches!(
            vowel.as_str(),
            "ai" | "ao"
                | "au"
                | "ay"
                | "âu"
                | "ây"
                | "eo"
                | "êu"
                | "ia"
                | "iu"
                | "oi"
                | "ôi"
                | "ơi"
                | "ui"
                | "ưi"
                | "ưu"
                | "ưa"
                | "iêu"
                | "oai"
                | "oao"
                | "oay"
                | "oeo"
                | "uay"
                | "uây"
                | "uôi"
                | "ươi"
                | "ươu"
                | "yêu"
        )
    {
        return false;
    }

    true
}

/// Kiểm tra nghiêm ngặt khi kết thúc từ (nhấn Space / dấu câu) để khôi phục từ tiếng Anh
/// như `meet` (mêt), `deep` (dêp), `book` (bôk -> đã chặn bởi k), `loop` (lôp), `root` (rôt).
pub fn is_valid_complete_syllable(chars: &[char]) -> bool {
    if chars.is_empty() {
        return true;
    }
    // Cho phép gõ đơn lẻ 1 chữ cái tiếng Việt như â, ă, ê, ô, ơ, ư, đ
    if chars.len() == 1 {
        return !contains_foreign_letter(chars);
    }

    if !is_valid_partial_syllable(chars) {
        return false;
    }

    let parts = split_syllable(chars);
    if parts.vowel_start == chars.len() {
        return false;
    }

    let onset = str_lower_no_tone(&chars[..parts.vowel_start]);
    let vowel = str_lower_no_tone(&chars[parts.vowel_start..parts.vowel_end]);
    let coda = str_lower_no_tone(&chars[parts.vowel_end..]);

    if !VALID_ONSETS.contains(&onset.as_str()) {
        return false;
    }

    if !VALID_COMPLETE_VOWELS.contains(&vowel.as_str()) {
        return false;
    }

    // Với âm tiết hoàn chỉnh có phụ âm cuối tắc (c, ch, p, t), bắt buộc phải có dấu sắc hoặc nặng
    if is_stop_coda(&coda) {
        let tone = current_tone(&chars[parts.vowel_start..parts.vowel_end]);
        if !matches!(tone, Tone::Acute | Tone::Dot) {
            return false;
        }
    }

    // `ă` và `â` đứng đơn lẻ làm cụm nguyên âm bắt buộc phải có phụ âm cuối
    if coda.is_empty() && matches!(vowel.as_str(), "ă" | "â" | "iê" | "uô" | "ươ" | "yê" | "oă" | "uă" | "uâ") {
        return false;
    }

    // `nh` / `ch` khi hoàn thành không đi với `e` không mũ
    if matches!(coda.as_str(), "nh" | "ch") && matches!(vowel.as_str(), "e" | "ue") {
        return false;
    }

    true
}
