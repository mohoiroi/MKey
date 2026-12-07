use crate::config::MacroEntry;
use crate::engine::char_table::{capitalize_first, to_viet_uppercase};

/// Bộ xử lý gõ tắt (Macro / Text Expansion) thông minh theo chữ hoa/thường.
pub fn expand_macro(word: &str, macros: &[MacroEntry]) -> Option<String> {
    if word.is_empty() {
        return None;
    }

    // 1. Khớp chính xác hoàn toàn (ưu tiên cao nhất, vd: "@mail" hoặc viết đúng chữ hoa)
    if let Some(entry) = macros
        .iter()
        .find(|m| m.enabled && !m.shortcut.is_empty() && m.shortcut == word)
    {
        return Some(entry.replacement.clone());
    }

    // 2. Khớp không phân biệt hoa/thường và tự động biến đổi hoa/thường tương ứng
    let word_lower = word.to_lowercase();
    let entry = macros.iter().find(|m| {
        m.enabled && !m.shortcut.is_empty() && m.shortcut.to_lowercase() == word_lower
    })?;

    let all_upper = word.chars().any(|c| c.is_alphabetic())
        && word
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(|c| c.is_uppercase());

    if all_upper && word.chars().count() > 1 {
        return Some(to_viet_uppercase(&entry.replacement));
    }

    if word.chars().next().is_some_and(|c| c.is_uppercase()) {
        return Some(capitalize_first(&entry.replacement));
    }

    Some(entry.replacement.clone())
}
