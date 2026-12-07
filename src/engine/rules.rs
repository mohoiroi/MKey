use crate::config::{CustomKeymap, InputMethod, ToneStyle};
use crate::engine::char_table::{
    apply_mark, apply_tone, is_d_bar, is_plain_d, parse_vowel, strip_tone, to_lower_no_tone,
    toggle_d_bar, BaseVowel, Tone, VowelMark,
};
use crate::engine::syllable::split_syllable;

/// Các loại lệnh biến đổi tiếng Việt được nhận diện từ phím gõ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCommand {
    /// Đặt dấu thanh (sắc/huyền/hỏi/ngã/nặng)
    Tone(Tone),
    /// Xóa dấu thanh (Telex `z`, VNI `0`)
    RemoveTone,
    /// Dấu mũ cho một nguyên âm cụ thể (Telex `a`/`e`/`o`) hoặc bất kỳ nguyên âm phù hợp (VNI `6`, VIQR `^`)
    Circumflex(Option<BaseVowel>),
    /// Dấu trăng ă (VNI `8`, VIQR `(`)
    Breve,
    /// Dấu móc ơ/ư (VNI `7`, VIQR `+`) — không tự biến thành `ư` khi đứng một mình
    Horn,
    /// Phím `w` trong Telex: aw->ă, ow->ơ, uw->ư, uow->ươ, tùy chọn đứng một mình -> ư
    TelexW { allow_standalone: bool },
    /// Phím `[` -> `ơ`, `]` -> `ư` trong Telex đầy đủ (giữ nguyên hoa/thường theo `{`/`}`)
    StandaloneBracket(char),
    /// Chữ đ (Telex `d`, VNI `9`, VIQR `d`)
    DBar,
}

fn parse_telex_core(ch: char, allow_standalone_w: bool, allow_brackets: bool) -> Option<KeyCommand> {
    if allow_brackets {
        match ch {
            '[' => return Some(KeyCommand::StandaloneBracket('ơ')),
            '{' => return Some(KeyCommand::StandaloneBracket('Ơ')),
            ']' => return Some(KeyCommand::StandaloneBracket('ư')),
            '}' => return Some(KeyCommand::StandaloneBracket('Ư')),
            _ => {}
        }
    }
    match ch.to_ascii_lowercase() {
        's' => Some(KeyCommand::Tone(Tone::Acute)),
        'f' => Some(KeyCommand::Tone(Tone::Grave)),
        'r' => Some(KeyCommand::Tone(Tone::Hook)),
        'x' => Some(KeyCommand::Tone(Tone::Tilde)),
        'j' => Some(KeyCommand::Tone(Tone::Dot)),
        'z' => Some(KeyCommand::RemoveTone),
        'a' => Some(KeyCommand::Circumflex(Some(BaseVowel::A))),
        'e' => Some(KeyCommand::Circumflex(Some(BaseVowel::E))),
        'o' => Some(KeyCommand::Circumflex(Some(BaseVowel::O))),
        'w' => Some(KeyCommand::TelexW {
            allow_standalone: allow_standalone_w,
        }),
        'd' => Some(KeyCommand::DBar),
        _ => None,
    }
}

fn parse_vni_core(ch: char, shift_held: bool) -> Option<KeyCommand> {
    if shift_held {
        return None;
    }
    match ch {
        '1' => Some(KeyCommand::Tone(Tone::Acute)),
        '2' => Some(KeyCommand::Tone(Tone::Grave)),
        '3' => Some(KeyCommand::Tone(Tone::Hook)),
        '4' => Some(KeyCommand::Tone(Tone::Tilde)),
        '5' => Some(KeyCommand::Tone(Tone::Dot)),
        '0' => Some(KeyCommand::RemoveTone),
        '6' => Some(KeyCommand::Circumflex(None)),
        '7' => Some(KeyCommand::Horn),
        '8' => Some(KeyCommand::Breve),
        '9' => Some(KeyCommand::DBar),
        _ => None,
    }
}

fn parse_viqr_core(ch: char) -> Option<KeyCommand> {
    match ch {
        '\'' => Some(KeyCommand::Tone(Tone::Acute)),
        '`' => Some(KeyCommand::Tone(Tone::Grave)),
        '?' => Some(KeyCommand::Tone(Tone::Hook)),
        '~' => Some(KeyCommand::Tone(Tone::Tilde)),
        '.' => Some(KeyCommand::Tone(Tone::Dot)),
        '^' => Some(KeyCommand::Circumflex(None)),
        '(' => Some(KeyCommand::Breve),
        '+' => Some(KeyCommand::Horn),
        'd' | 'D' => Some(KeyCommand::DBar),
        _ => None,
    }
}

fn key_matches(configured: char, typed: char, shift_held: bool) -> bool {
    if configured.is_ascii_digit() {
        return !shift_held && configured == typed;
    }
    if configured.is_ascii_alphabetic() {
        return configured.eq_ignore_ascii_case(&typed);
    }
    configured == typed
}

fn parse_custom_core(map: &CustomKeymap, ch: char, shift_held: bool) -> Option<KeyCommand> {
    if key_matches(map.acute, ch, shift_held) {
        return Some(KeyCommand::Tone(Tone::Acute));
    }
    if key_matches(map.grave, ch, shift_held) {
        return Some(KeyCommand::Tone(Tone::Grave));
    }
    if key_matches(map.hook, ch, shift_held) {
        return Some(KeyCommand::Tone(Tone::Hook));
    }
    if key_matches(map.tilde, ch, shift_held) {
        return Some(KeyCommand::Tone(Tone::Tilde));
    }
    if key_matches(map.dot, ch, shift_held) {
        return Some(KeyCommand::Tone(Tone::Dot));
    }
    if key_matches(map.remove_tone, ch, shift_held) {
        return Some(KeyCommand::RemoveTone);
    }
    if key_matches(map.circumflex, ch, shift_held) {
        return Some(KeyCommand::Circumflex(None));
    }
    if key_matches(map.horn, ch, shift_held) {
        return Some(KeyCommand::TelexW {
            allow_standalone: false,
        });
    }
    if key_matches(map.breve, ch, shift_held) {
        return Some(KeyCommand::Breve);
    }
    if key_matches(map.d_bar, ch, shift_held) {
        return Some(KeyCommand::DBar);
    }
    None
}

/// Ánh xạ một phím gõ sang lệnh biến đổi tiếng Việt tương ứng với 7 kiểu gõ EVKey.
pub fn parse_command(
    method: InputMethod,
    custom_keymap: &CustomKeymap,
    ch: char,
    shift_held: bool,
) -> Option<KeyCommand> {
    match method {
        InputMethod::Telex => parse_telex_core(ch, true, true),
        InputMethod::SimpleTelex1 => parse_telex_core(ch, false, false),
        InputMethod::SimpleTelex2 => parse_telex_core(ch, true, false),
        InputMethod::Vni => parse_vni_core(ch, shift_held),
        InputMethod::TelexVni => {
            parse_vni_core(ch, shift_held).or_else(|| parse_telex_core(ch, true, false))
        }
        InputMethod::Viqr => parse_viqr_core(ch),
        InputMethod::Custom => parse_custom_core(custom_keymap, ch, shift_held),
    }
}

/// Kiểm tra phím gõ có thuộc nhóm ký tự hợp lệ để xử lý trong kiểu gõ hiện tại hay không.
pub fn is_method_command_char(
    method: InputMethod,
    custom_keymap: &CustomKeymap,
    ch: char,
    shift_held: bool,
) -> bool {
    parse_command(method, custom_keymap, ch, shift_held).is_some()
}

/// Xác định chỉ số (index trong `chars`) của nguyên âm cần đặt dấu thanh.
/// Hỗ trợ đầy đủ kiểu bỏ dấu mới (hoà, hoè, thuý) và kiểu cũ (hòa, hòe, thúy).
pub fn find_tone_index(chars: &[char], tone_style: ToneStyle) -> Option<usize> {
    let parts = split_syllable(chars);
    if parts.vowel_start >= parts.vowel_end {
        return None;
    }

    let vowels = &chars[parts.vowel_start..parts.vowel_end];
    let has_coda = parts.vowel_end < chars.len();

    let offset = match vowels.len() {
        0 => return None,
        1 => 0,
        _ => {
            if let Some(pos) = vowels.iter().position(|&c| {
                matches!(
                    parse_vowel(c),
                    Some(v)
                        if (v.base == BaseVowel::E && v.mark == VowelMark::Circumflex)
                            || (v.base == BaseVowel::O && v.mark == VowelMark::Horn)
                )
            }) {
                pos
            } else if vowels.len() == 2 {
                if has_coda {
                    1
                } else {
                    let v0 = to_lower_no_tone(vowels[0]);
                    let v1 = to_lower_no_tone(vowels[1]);
                    let is_oa_oe_uy = matches!((v0, v1), ('o', 'a') | ('o', 'e') | ('u', 'y'));
                    if is_oa_oe_uy {
                        match tone_style {
                            ToneStyle::Modern => 1,
                            ToneStyle::Classic => 0,
                        }
                    } else {
                        0
                    }
                }
            } else {
                1
            }
        }
    };

    Some(parts.vowel_start + offset)
}

pub fn get_current_tone(chars: &[char]) -> Tone {
    for &c in chars {
        if let Some(v) = parse_vowel(c) {
            if v.tone != Tone::None {
                return v.tone;
            }
        }
    }
    Tone::None
}

pub fn reposition_tone(chars: &mut [char], tone_style: ToneStyle) {
    let tone = get_current_tone(chars);
    if tone == Tone::None {
        return;
    }
    for c in chars.iter_mut() {
        *c = strip_tone(*c);
    }
    if let Some(idx) = find_tone_index(chars, tone_style) {
        chars[idx] = apply_tone(chars[idx], tone);
    }
}

pub fn normalize_uo_horn(chars: &mut [char]) {
    let parts = split_syllable(chars);
    let v_len = parts.vowel_end.saturating_sub(parts.vowel_start);
    if v_len < 2 {
        return;
    }
    let has_coda = parts.vowel_end < chars.len();
    let v0_idx = parts.vowel_start;
    let v1_idx = parts.vowel_start + 1;

    let (Some(v0), Some(v1)) = (parse_vowel(chars[v0_idx]), parse_vowel(chars[v1_idx])) else {
        return;
    };

    if v0.base == BaseVowel::U && v1.base == BaseVowel::O {
        let has_third_vowel = v_len >= 3;
        if (v0.mark == VowelMark::Horn || v1.mark == VowelMark::Horn)
            && (has_coda || has_third_vowel)
        {
            if v0.mark == VowelMark::None {
                if let Some(ch) = apply_mark(chars[v0_idx], VowelMark::Horn) {
                    chars[v0_idx] = ch;
                }
            }
            if v1.mark == VowelMark::None {
                if let Some(ch) = apply_mark(chars[v1_idx], VowelMark::Horn) {
                    chars[v1_idx] = ch;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied,
    Undone,
    NotApplicable,
}

pub fn apply_tone_command(
    chars: &mut [char],
    tone: Tone,
    tone_style: ToneStyle,
    free_tone: bool,
) -> ApplyOutcome {
    let parts = split_syllable(chars);
    if parts.vowel_start >= parts.vowel_end {
        return ApplyOutcome::NotApplicable;
    }

    if !free_tone && parts.vowel_end < chars.len() {
        return ApplyOutcome::NotApplicable;
    }

    let current = get_current_tone(chars);
    if current == tone {
        for c in chars.iter_mut() {
            *c = strip_tone(*c);
        }
        return ApplyOutcome::Undone;
    }

    for c in chars.iter_mut() {
        *c = strip_tone(*c);
    }

    if let Some(idx) = find_tone_index(chars, tone_style) {
        chars[idx] = apply_tone(chars[idx], tone);
        ApplyOutcome::Applied
    } else {
        ApplyOutcome::NotApplicable
    }
}

pub fn apply_remove_tone(chars: &mut [char]) -> ApplyOutcome {
    let current = get_current_tone(chars);
    if current == Tone::None {
        return ApplyOutcome::NotApplicable;
    }
    for c in chars.iter_mut() {
        *c = strip_tone(*c);
    }
    ApplyOutcome::Applied
}

pub fn apply_d_bar(chars: &mut [char], free_position: bool) -> ApplyOutcome {
    if chars.is_empty() {
        return ApplyOutcome::NotApplicable;
    }
    let c0 = chars[0];
    if !free_position && chars.len() > 1 {
        return ApplyOutcome::NotApplicable;
    }
    if is_plain_d(c0) {
        if let Some(flipped) = toggle_d_bar(c0) {
            chars[0] = flipped;
            return ApplyOutcome::Applied;
        }
    } else if is_d_bar(c0) {
        if let Some(flipped) = toggle_d_bar(c0) {
            chars[0] = flipped;
            return ApplyOutcome::Undone;
        }
    }
    ApplyOutcome::NotApplicable
}

pub fn apply_circumflex(
    chars: &mut [char],
    target_base: Option<BaseVowel>,
    tone_style: ToneStyle,
    free_position: bool,
) -> ApplyOutcome {
    let parts = split_syllable(chars);
    if parts.vowel_start >= parts.vowel_end {
        return ApplyOutcome::NotApplicable;
    }
    if !free_position && parts.vowel_end < chars.len() {
        return ApplyOutcome::NotApplicable;
    }

    for idx in (parts.vowel_start..parts.vowel_end).rev() {
        let Some(v) = parse_vowel(chars[idx]) else {
            continue;
        };
        let base_ok = match target_base {
            Some(b) => v.base == b,
            None => matches!(v.base, BaseVowel::A | BaseVowel::E | BaseVowel::O),
        };
        if !base_ok {
            continue;
        }
        if v.mark == VowelMark::Circumflex {
            if let Some(plain) = apply_mark(chars[idx], VowelMark::None) {
                chars[idx] = plain;
                reposition_tone(chars, tone_style);
                return ApplyOutcome::Undone;
            }
        } else if let Some(marked) = apply_mark(chars[idx], VowelMark::Circumflex) {
            chars[idx] = marked;
            reposition_tone(chars, tone_style);
            return ApplyOutcome::Applied;
        }
    }

    ApplyOutcome::NotApplicable
}

pub fn apply_breve(
    chars: &mut [char],
    tone_style: ToneStyle,
    free_position: bool,
) -> ApplyOutcome {
    let parts = split_syllable(chars);
    if parts.vowel_start >= parts.vowel_end {
        return ApplyOutcome::NotApplicable;
    }
    if !free_position && parts.vowel_end < chars.len() {
        return ApplyOutcome::NotApplicable;
    }

    for idx in (parts.vowel_start..parts.vowel_end).rev() {
        let Some(v) = parse_vowel(chars[idx]) else {
            continue;
        };
        if v.base != BaseVowel::A {
            continue;
        }
        if v.mark == VowelMark::Breve {
            if let Some(plain) = apply_mark(chars[idx], VowelMark::None) {
                chars[idx] = plain;
                reposition_tone(chars, tone_style);
                return ApplyOutcome::Undone;
            }
        } else if let Some(marked) = apply_mark(chars[idx], VowelMark::Breve) {
            chars[idx] = marked;
            reposition_tone(chars, tone_style);
            return ApplyOutcome::Applied;
        }
    }
    ApplyOutcome::NotApplicable
}

pub fn apply_horn_or_telex_w(
    chars: &mut Vec<char>,
    is_telex_w: bool,
    allow_standalone_w: bool,
    upper_w: bool,
    tone_style: ToneStyle,
    free_position: bool,
) -> ApplyOutcome {
    let parts = split_syllable(chars);
    let has_vowels = parts.vowel_start < parts.vowel_end;

    if has_vowels && (free_position || parts.vowel_end == chars.len()) {
        let v_start = parts.vowel_start;
        let v_end = parts.vowel_end;
        let v_len = v_end - v_start;
        let has_coda = v_end < chars.len();

        if v_len >= 2 {
            if let (Some(v0), Some(v1)) = (parse_vowel(chars[v_start]), parse_vowel(chars[v_start + 1])) {
                if v0.base == BaseVowel::U && v1.base == BaseVowel::O {
                    if v0.mark == VowelMark::Horn && v1.mark == VowelMark::Horn {
                        chars[v_start] = apply_mark(chars[v_start], VowelMark::None).unwrap();
                        chars[v_start + 1] = apply_mark(chars[v_start + 1], VowelMark::None).unwrap();
                        reposition_tone(chars, tone_style);
                        return ApplyOutcome::Undone;
                    }
                    if v0.mark == VowelMark::None
                        && v1.mark == VowelMark::Horn
                        && !has_coda
                        && v_len == 2
                    {
                        chars[v_start + 1] = apply_mark(chars[v_start + 1], VowelMark::None).unwrap();
                        reposition_tone(chars, tone_style);
                        return ApplyOutcome::Undone;
                    }
                    if has_coda || v_len >= 3 || v0.mark == VowelMark::Horn {
                        chars[v_start] = apply_mark(chars[v_start], VowelMark::Horn).unwrap();
                        chars[v_start + 1] = apply_mark(chars[v_start + 1], VowelMark::Horn).unwrap();
                    } else {
                        chars[v_start + 1] = apply_mark(chars[v_start + 1], VowelMark::Horn).unwrap();
                    }
                    reposition_tone(chars, tone_style);
                    return ApplyOutcome::Applied;
                }
            }
        }

        for idx in (v_start..v_end).rev() {
            let Some(v) = parse_vowel(chars[idx]) else {
                continue;
            };
            match v.base {
                BaseVowel::A if is_telex_w => {
                    if v.mark == VowelMark::Breve {
                        chars[idx] = apply_mark(chars[idx], VowelMark::None).unwrap();
                        reposition_tone(chars, tone_style);
                        return ApplyOutcome::Undone;
                    }
                    chars[idx] = apply_mark(chars[idx], VowelMark::Breve).unwrap();
                    reposition_tone(chars, tone_style);
                    return ApplyOutcome::Applied;
                }
                BaseVowel::O | BaseVowel::U => {
                    if v.mark == VowelMark::Horn {
                        chars[idx] = apply_mark(chars[idx], VowelMark::None).unwrap();
                        reposition_tone(chars, tone_style);
                        return ApplyOutcome::Undone;
                    }
                    chars[idx] = apply_mark(chars[idx], VowelMark::Horn).unwrap();
                    reposition_tone(chars, tone_style);
                    return ApplyOutcome::Applied;
                }
                _ => {}
            }
        }
    }

    if is_telex_w && allow_standalone_w && !has_vowels {
        chars.push(if upper_w { 'Ư' } else { 'ư' });
        return ApplyOutcome::Applied;
    }

    ApplyOutcome::NotApplicable
}
