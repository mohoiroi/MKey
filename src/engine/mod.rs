pub mod char_table;
pub mod macro_engine;
pub mod rules;
pub mod smart_switch;
pub mod syllable;
pub mod tools;

use crate::config::{AppConfig, InputMethod};
use crate::engine::char_table::{is_vowel, Tone};
use crate::engine::rules::{
    apply_breve, apply_circumflex, apply_d_bar, apply_horn_or_telex_w, apply_remove_tone,
    apply_tone_command, get_current_tone, is_method_command_char, normalize_uo_horn, parse_command,
    reposition_tone, ApplyOutcome, KeyCommand,
};
use crate::engine::syllable::{
    is_non_vietnamese_structure, is_valid_complete_syllable, is_valid_partial_syllable,
};

const MAX_WORD_HISTORY: usize = 16;

/// Hành động đầu ra mà lớp tích hợp hệ điều hành (`SendInput`) cần thực hiện.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineAction {
    /// Cho phép phím gốc đi thẳng tới ứng dụng đích (không can thiệp, độ trễ 0).
    PassThrough,
    /// Chặn phím gốc, gửi `backspaces` phím Backspace rồi chèn chuỗi Unicode `text`.
    Replace { backspaces: usize, text: String },
}

#[derive(Debug, Clone)]
struct WordSnapshot {
    raw_keys: Vec<char>,
    rendered: Vec<char>,
    restored: bool,
    standalone_index: Option<(usize, char)>,
    vowel_typed_after_tone: bool,
    trailing_spaces: usize,
}

/// Lõi xử lý bộ gõ tiếng Việt theo kiến trúc OpenKey + EVKey (hỗ trợ đủ 7 kiểu gõ).
#[derive(Debug, Clone)]
pub struct VietEngine {
    config: AppConfig,
    raw_keys: Vec<char>,
    rendered: Vec<char>,
    restored: bool,
    /// Đánh dấu ký tự sinh độc lập (`w`→`ư`, `[`→`ơ`, `]`→`ư`) để nhấn lặp sẽ hoàn tác về ký tự gốc.
    standalone_index: Option<(usize, char)>,
    vowel_typed_after_tone: bool,
    /// Cờ thoát ký tự dấu trong VIQR (`\.` -> `.`, `\?` -> `?`).
    viqr_escape_next: bool,
    /// Trạng thái viết hoa đầu câu: 0 = bình thường, 1 = vừa gặp dấu kết câu, 2 = sẵn sàng viết hoa chữ kế tiếp.
    sentence_cap_stage: u8,
    history: Vec<WordSnapshot>,
}

impl VietEngine {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config,
            raw_keys: Vec::with_capacity(16),
            rendered: Vec::with_capacity(16),
            restored: false,
            standalone_index: None,
            vowel_typed_after_tone: false,
            viqr_escape_next: false,
            sentence_cap_stage: 0,
            history: Vec::with_capacity(MAX_WORD_HISTORY),
        }
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    pub fn update_config(&mut self, config: AppConfig) {
        self.config = config;
        self.reset();
    }

    /// Cập nhật nhanh cờ Việt/Anh mà không cần clone lại toàn bộ `AppConfig` + macro map.
    pub fn set_vietnamese_enabled(&mut self, enabled: bool) {
        self.config.vietnamese_enabled = enabled;
        self.reset();
    }

    pub fn current_word(&self) -> String {
        self.rendered.iter().collect()
    }

    pub fn raw_word(&self) -> String {
        self.raw_keys.iter().collect()
    }

    pub fn reset(&mut self) {
        self.clear_current_word();
        self.history.clear();
        self.sentence_cap_stage = 0;
    }

    /// Gọi khi nhấn Enter: reset bộ đệm và kích hoạt viết hoa chữ cái đầu dòng mới (nếu bật).
    pub fn process_enter(&mut self) {
        self.clear_current_word();
        self.history.clear();
        self.sentence_cap_stage = if self.config.auto_capitalize_sentence {
            2
        } else {
            0
        };
    }

    fn clear_current_word(&mut self) {
        self.raw_keys.clear();
        self.rendered.clear();
        self.restored = false;
        self.standalone_index = None;
        self.vowel_typed_after_tone = false;
        self.viqr_escape_next = false;
    }

    fn compute_diff(old: &[char], new: &[char], typed_char: Option<char>) -> EngineAction {
        if let Some(ch) = typed_char {
            if new.len() == old.len() + 1 && &new[..old.len()] == old && new[old.len()] == ch {
                return EngineAction::PassThrough;
            }
        }

        let common_prefix = old
            .iter()
            .zip(new.iter())
            .take_while(|(a, b)| a == b)
            .count();

        let backspaces = old.len() - common_prefix;
        let text: String = new[common_prefix..].iter().collect();

        if backspaces == 0 && text.is_empty() {
            EngineAction::PassThrough
        } else {
            EngineAction::Replace { backspaces, text }
        }
    }

    /// Gõ nhanh phụ âm đầu kiểu OpenKey Quick Telex (`cc→ch, gg→gi, kk→kh, nn→ng, pp→ph, qq→qu, tt→th`).
    fn try_quick_telex(&mut self, ch: char) -> bool {
        let is_telex_family = matches!(
            self.config.input_method,
            InputMethod::Telex
                | InputMethod::SimpleTelex1
                | InputMethod::SimpleTelex2
                | InputMethod::TelexVni
        );
        if !self.config.quick_telex || !is_telex_family {
            return false;
        }
        if self.rendered.len() != 1 {
            return false;
        }
        let first = self.rendered[0];
        if !first.eq_ignore_ascii_case(&ch) {
            return false;
        }
        let second_lower = match first.to_ascii_lowercase() {
            'c' => 'h',
            'g' => 'i',
            'k' => 'h',
            'n' => 'g',
            'p' => 'h',
            'q' => 'u',
            't' => 'h',
            _ => return false,
        };
        let second = if ch.is_uppercase() {
            second_lower.to_ascii_uppercase()
        } else {
            second_lower
        };
        self.rendered.push(second);
        true
    }

    /// Xử lý một ký tự chữ/số/lệnh dấu thuộc phần thân của từ.
    pub fn process_char(&mut self, raw_ch: char, shift_held: bool) -> EngineAction {
        if !self.config.vietnamese_enabled {
            if self.config.macro_enabled && self.config.macro_when_english {
                self.raw_keys.push(raw_ch);
                self.rendered.push(raw_ch);
            } else {
                self.reset();
            }
            return EngineAction::PassThrough;
        }

        // Xử lý ký tự thoát `\` trong VIQR (`\.` -> `.`, `\?` -> `?`)
        if self.config.input_method == InputMethod::Viqr {
            if self.viqr_escape_next {
                self.viqr_escape_next = false;
                self.clear_current_word();
                return EngineAction::Replace {
                    backspaces: 1,
                    text: raw_ch.to_string(),
                };
            }
            if raw_ch == '\\' {
                self.viqr_escape_next = true;
                self.rendered.push('\\');
                self.raw_keys.push('\\');
                return EngineAction::PassThrough;
            }
        }

        // Tự viết hoa chữ cái đầu câu (sau `.` + Space hoặc Enter)
        let ch = if self.config.auto_capitalize_sentence
            && self.rendered.is_empty()
            && self.sentence_cap_stage == 2
            && raw_ch.is_ascii_lowercase()
        {
            self.sentence_cap_stage = 0;
            raw_ch.to_ascii_uppercase()
        } else {
            if self.rendered.is_empty() {
                self.sentence_cap_stage = 0;
            }
            raw_ch
        };

        let old_rendered = self.rendered.clone();
        self.raw_keys.push(ch);

        if self.restored {
            self.rendered.push(ch);
            return Self::compute_diff(&old_rendered, &self.rendered, Some(raw_ch));
        }

        let is_valid_input_char = ch.is_ascii_alphabetic()
            || is_method_command_char(
                self.config.input_method,
                &self.config.custom_keymap,
                ch,
                shift_held,
            );

        if !is_valid_input_char {
            self.rendered.push(ch);
            if self.config.smart_english_restore && self.has_vietnamese_transform() {
                self.rendered = self.raw_keys.clone();
                self.restored = true;
                return Self::compute_diff(&old_rendered, &self.rendered, Some(raw_ch));
            }
            self.restored = true;
            return Self::compute_diff(&old_rendered, &self.rendered, Some(raw_ch));
        }

        // OpenKey Quick Telex ở phụ âm đầu
        if self.try_quick_telex(ch) {
            return Self::compute_diff(&old_rendered, &self.rendered, Some(raw_ch));
        }

        // Hoàn tác phím độc lập khi gõ lặp (`ww` -> `w`, `[[` -> `[`, `]]` -> `]`)
        if let Some((s_idx, orig_key)) = self.standalone_index {
            if orig_key.eq_ignore_ascii_case(&ch) && s_idx < self.rendered.len() {
                self.standalone_index = None;
                self.rendered[s_idx] = orig_key;
                self.restored = true;
                return Self::compute_diff(&old_rendered, &self.rendered, Some(raw_ch));
            }
        }

        let mut applied_command = false;
        let mut undone_command = false;

        let can_try_command = if self.config.spell_check {
            is_valid_partial_syllable(&self.rendered)
        } else if self.config.smart_english_restore {
            !is_non_vietnamese_structure(&self.rendered)
        } else {
            true
        };

        if can_try_command {
            if let Some(cmd) = parse_command(
                self.config.input_method,
                &self.config.custom_keymap,
                ch,
                shift_held,
            ) {
                if self.config.spell_check
                    && self.config.smart_english_restore
                    && self.vowel_typed_after_tone
                    && matches!(cmd, KeyCommand::Tone(_))
                {
                    self.rendered = self.raw_keys.clone();
                    self.restored = true;
                    return Self::compute_diff(&old_rendered, &self.rendered, Some(raw_ch));
                }

                let mut candidate = self.rendered.clone();
                let before_len = candidate.len();
                let free_pos = self.config.free_tone_placement;
                let style = self.config.tone_style;

                let outcome = match cmd {
                    KeyCommand::Tone(tone) => {
                        apply_tone_command(&mut candidate, tone, style, free_pos)
                    }
                    KeyCommand::RemoveTone => apply_remove_tone(&mut candidate),
                    KeyCommand::Circumflex(base) => {
                        apply_circumflex(&mut candidate, base, style, free_pos)
                    }
                    KeyCommand::Breve => apply_breve(&mut candidate, style, free_pos),
                    KeyCommand::Horn => {
                        apply_horn_or_telex_w(&mut candidate, false, false, false, style, free_pos)
                    }
                    KeyCommand::TelexW { allow_standalone } => apply_horn_or_telex_w(
                        &mut candidate,
                        true,
                        allow_standalone,
                        ch.is_uppercase(),
                        style,
                        free_pos,
                    ),
                    KeyCommand::StandaloneBracket(viet_ch) => {
                        candidate.push(viet_ch);
                        normalize_uo_horn(&mut candidate);
                        reposition_tone(&mut candidate, style);
                        ApplyOutcome::Applied
                    }
                    KeyCommand::DBar => apply_d_bar(&mut candidate, free_pos),
                };

                match outcome {
                    ApplyOutcome::Applied => {
                        if !self.config.spell_check || is_valid_partial_syllable(&candidate) {
                            if matches!(
                                cmd,
                                KeyCommand::TelexW { .. } | KeyCommand::StandaloneBracket(_)
                            ) && candidate.len() == before_len + 1
                            {
                                self.standalone_index = Some((before_len, ch));
                            }
                            self.rendered = candidate;
                            applied_command = true;
                        }
                    }
                    ApplyOutcome::Undone => {
                        candidate.push(ch);
                        self.rendered = candidate;
                        undone_command = true;
                        self.restored = true;
                    }
                    ApplyOutcome::NotApplicable => {
                        // Trong VIQR: dấu câu như `.`, `?` khi không áp dụng được dấu (chưa có nguyên âm)
                        // phải hoạt động như dấu ngắt câu bình thường
                        if self.config.input_method == InputMethod::Viqr
                            && !ch.is_ascii_alphabetic()
                        {
                            self.raw_keys.pop();
                            return self.process_delimiter(ch);
                        }
                    }
                }
            }
        }

        if !applied_command && !undone_command {
            let had_tone = get_current_tone(&self.rendered) != Tone::None;
            self.rendered.push(ch);
            if had_tone && is_vowel(ch) {
                self.vowel_typed_after_tone = true;
            }
            normalize_uo_horn(&mut self.rendered);
            reposition_tone(&mut self.rendered, self.config.tone_style);
        }

        let invalid_now = if self.config.spell_check {
            !is_valid_partial_syllable(&self.rendered)
        } else if self.config.smart_english_restore {
            is_non_vietnamese_structure(&self.rendered)
        } else {
            false
        };
        if !self.restored && invalid_now {
            if self.config.smart_english_restore && self.has_vietnamese_transform() {
                self.rendered = self.raw_keys.clone();
            }
            self.restored = true;
        }

        Self::compute_diff(&old_rendered, &self.rendered, Some(raw_ch))
    }

    pub fn process_backspace(&mut self) -> EngineAction {
        if !self.rendered.is_empty() {
            let popped = self.rendered.pop();
            if !self.raw_keys.is_empty() {
                self.raw_keys.pop();
            }
            if let Some((idx, _)) = self.standalone_index {
                if idx >= self.rendered.len() {
                    self.standalone_index = None;
                }
            }
            if self.rendered.is_empty() {
                self.clear_current_word();
            } else if self.restored
                && (!self.config.spell_check || is_valid_partial_syllable(&self.rendered))
            {
                // Nếu người dùng xóa phần gõ lặp/sai (VD: "đuow" -> xóa "w" còn "đuo")
                // về lại âm tiết hợp lệ thì mở khóa `restored` để gõ tiếp dấu bình thường ("đươ" -> "được").
                self.restored = false;
                self.vowel_typed_after_tone = false;
                if let Some(ch) = popped {
                    if self.raw_keys.len() > self.rendered.len()
                        && self
                            .raw_keys
                            .last()
                            .is_some_and(|r| r.eq_ignore_ascii_case(&ch))
                    {
                        self.raw_keys.pop();
                    }
                }
            }
            return EngineAction::PassThrough;
        }

        if let Some(last) = self.history.last_mut() {
            if last.trailing_spaces > 1 {
                last.trailing_spaces -= 1;
            } else {
                let prev = self.history.pop().unwrap();
                self.raw_keys = prev.raw_keys;
                self.rendered = prev.rendered;
                self.restored = prev.restored;
                self.standalone_index = prev.standalone_index;
                self.vowel_typed_after_tone = prev.vowel_typed_after_tone;
            }
        }

        EngineAction::PassThrough
    }

    pub fn process_delimiter(&mut self, delimiter: char) -> EngineAction {
        // Cập nhật trạng thái viết hoa đầu câu
        if self.config.auto_capitalize_sentence {
            if matches!(delimiter, '.' | '!' | '?') {
                self.sentence_cap_stage = 1;
            } else if delimiter == ' ' && self.sentence_cap_stage == 1 {
                self.sentence_cap_stage = 2;
            } else if delimiter != ' ' {
                self.sentence_cap_stage = 0;
            }
        } else {
            self.sentence_cap_stage = 0;
        }

        if self.rendered.is_empty() {
            if delimiter == ' ' {
                if let Some(last) = self.history.last_mut() {
                    last.trailing_spaces += 1;
                }
            } else {
                self.history.clear();
            }
            return EngineAction::PassThrough;
        }

        let old_rendered = self.rendered.clone();
        let current_str: String = self.rendered.iter().collect();

        // 1. Macro
        let allow_macro = self.config.macro_enabled
            && (self.config.vietnamese_enabled || self.config.macro_when_english);

        if allow_macro {
            let raw_str: String = self.raw_keys.iter().collect();
            let expanded = macro_engine::expand_macro(&current_str, &self.config.macros)
                .or_else(|| macro_engine::expand_macro(&raw_str, &self.config.macros));

            if let Some(replacement) = expanded {
                let mut target: Vec<char> = replacement.chars().collect();
                target.push(delimiter);
                self.clear_current_word();
                self.history.clear();
                return Self::compute_diff(&old_rendered, &target, Some(delimiter));
            }
        }

        // 2. Tự khôi phục từ tiếng Anh ở ranh giới từ
        let invalid_complete = if self.config.spell_check {
            !is_valid_complete_syllable(&self.rendered)
        } else {
            is_non_vietnamese_structure(&self.rendered)
        };
        if self.config.vietnamese_enabled
            && self.config.smart_english_restore
            && !self.restored
            && self.has_vietnamese_transform()
            && invalid_complete
        {
            let mut target = self.raw_keys.clone();
            target.push(delimiter);
            self.push_history_if_space(delimiter, true);
            self.clear_current_word();
            return Self::compute_diff(&old_rendered, &target, Some(delimiter));
        }

        self.push_history_if_space(delimiter, false);
        self.clear_current_word();
        EngineAction::PassThrough
    }

    fn push_history_if_space(&mut self, delimiter: char, was_restored: bool) {
        if delimiter == ' ' {
            if self.history.len() >= MAX_WORD_HISTORY {
                self.history.remove(0);
            }
            let rendered = if was_restored {
                self.raw_keys.clone()
            } else {
                self.rendered.clone()
            };
            self.history.push(WordSnapshot {
                raw_keys: self.raw_keys.clone(),
                rendered,
                restored: self.restored || was_restored,
                standalone_index: self.standalone_index,
                vowel_typed_after_tone: self.vowel_typed_after_tone,
                trailing_spaces: 1,
            });
        } else {
            self.history.clear();
        }
    }

    fn has_vietnamese_transform(&self) -> bool {
        self.rendered != self.raw_keys
    }
}
