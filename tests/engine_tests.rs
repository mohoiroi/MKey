use mkey::config::{AppConfig, CustomHotkey, InputMethod, MacroEntry, ToneStyle};
use mkey::engine::rules::is_method_command_char;
use mkey::engine::{EngineAction, VietEngine};

/// Mô phỏng trực tiếp một vùng soạn thảo văn bản thực tế nhận các hành động
/// `PassThrough` và `Replace { backspaces, text }` từ `VietEngine`.
fn simulate_typing(engine: &mut VietEngine, keys: &str) -> String {
    let mut screen = String::new();
    for ch in keys.chars() {
        let shift_held = ch.is_uppercase()
            || matches!(ch, '!' | '@' | '#' | '_' | '?' | '^' | '(' | '+' | '~' | '{' | '}');
        let action = if ch == '\u{0008}' {
            screen.pop();
            engine.process_backspace()
        } else if ch == '\n' {
            engine.process_enter();
            EngineAction::PassThrough
        } else {
            let cfg = engine.config();
            let is_word_or_cmd = ch.is_ascii_alphabetic()
                || (ch.is_ascii_digit() && !shift_held)
                || matches!(ch, '@' | '#' | '_')
                || (cfg.input_method == InputMethod::Viqr && ch == '\\')
                || is_method_command_char(cfg.input_method, &cfg.custom_keymap, ch, shift_held);
            if is_word_or_cmd {
                engine.process_char(ch, shift_held)
            } else {
                engine.process_delimiter(ch)
            }
        };

        match action {
            EngineAction::PassThrough => {
                if ch != '\u{0008}' {
                    screen.push(ch);
                }
            }
            EngineAction::Replace { backspaces, text } => {
                for _ in 0..backspaces {
                    screen.pop();
                }
                screen.push_str(&text);
            }
        }
    }
    screen
}

fn telex_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.input_method = InputMethod::Telex;
    cfg.tone_style = ToneStyle::Modern;
    cfg.macro_enabled = false;
    cfg
}

fn vni_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.input_method = InputMethod::Vni;
    cfg.tone_style = ToneStyle::Modern;
    cfg.macro_enabled = false;
    cfg
}

#[test]
fn telex_sentences_and_complex_clusters() {
    let mut engine = VietEngine::new(telex_config());
    assert_eq!(
        simulate_typing(&mut engine, "Xin chaof Vieejt Nam! "),
        "Xin chào Việt Nam! "
    );

    assert_eq!(
        simulate_typing(&mut engine, "Tieengs Vieejt raats ddejp "),
        "Tiếng Việt rất đẹp "
    );

    // Các cách gõ `được`, `người`, `nước`, `trường`, `hươu`
    assert_eq!(simulate_typing(&mut engine, "dduwowcj "), "được ");
    assert_eq!(simulate_typing(&mut engine, "dduowcj "), "được ");
    assert_eq!(simulate_typing(&mut engine, "dduocwj "), "được ");
    assert_eq!(simulate_typing(&mut engine, "nguowif "), "người ");
    assert_eq!(simulate_typing(&mut engine, "nguoiwf "), "người ");
    assert_eq!(simulate_typing(&mut engine, "nuowcs "), "nước ");
    assert_eq!(simulate_typing(&mut engine, "truowngf "), "trường ");
    assert_eq!(simulate_typing(&mut engine, "huowu "), "hươu ");

    // Âm tiết mở `thuở`, `huơ`, `quơ` không tự thêm móc vào `u`
    assert_eq!(simulate_typing(&mut engine, "thuowr "), "thuở ");
    assert_eq!(simulate_typing(&mut engine, "huow "), "huơ ");
    assert_eq!(simulate_typing(&mut engine, "quowr "), "quở ");

    // Phụ âm đầu `qu` và `gi`
    assert_eq!(
        simulate_typing(&mut engine, "quys quyeenf quoocs giaf gios giuwx gieengs gif "),
        "quý quyền quốc già gió giữ giếng gì "
    );

    // Chữ hoa và viết hoa đầu từ
    assert_eq!(
        simulate_typing(&mut engine, "VIEETJ NAM DDOONG Dduowcj "),
        "VIỆT NAM ĐÔNG Được "
    );

    // Phím `w` đứng một mình -> `ư`, `ww` -> `w`, xóa dấu `z`
    assert_eq!(simulate_typing(&mut engine, "tw "), "tư ");
    assert_eq!(simulate_typing(&mut engine, "ww "), "w ");
    assert_eq!(simulate_typing(&mut engine, "toansz "), "toan ");
}

#[test]
fn telex_double_key_undo() {
    let mut engine = VietEngine::new(telex_config());
    assert_eq!(simulate_typing(&mut engine, "aaa "), "aa ");
    assert_eq!(simulate_typing(&mut engine, "ddd "), "dd ");
    assert_eq!(simulate_typing(&mut engine, "ass "), "as ");
    assert_eq!(simulate_typing(&mut engine, "off "), "of ");
    assert_eq!(simulate_typing(&mut engine, "aww "), "aw ");
}

#[test]
fn vni_typing_and_shift_digits() {
    let mut engine = VietEngine::new(vni_config());
    assert_eq!(
        simulate_typing(&mut engine, "Tie6ng1 Vie6t5 ra6t1 d9ep5 "),
        "Tiếng Việt rất đẹp "
    );
    assert_eq!(simulate_typing(&mut engine, "d9uo7c5 "), "được ");
    assert_eq!(simulate_typing(&mut engine, "nguo7i2 "), "người ");
    assert_eq!(simulate_typing(&mut engine, "a8n "), "ăn ");
    assert_eq!(simulate_typing(&mut engine, "toan10 "), "toan ");

    // Hoàn tác khi bấm lặp phím số VNI
    assert_eq!(simulate_typing(&mut engine, "a11 "), "a1 ");
    assert_eq!(simulate_typing(&mut engine, "a66 "), "a6 ");
    assert_eq!(simulate_typing(&mut engine, "d99 "), "d9 ");

    // Shift+1 = '!' không bị nhầm là dấu sắc VNI
    assert_eq!(simulate_typing(&mut engine, "cha2o! "), "chào! ");
}

#[test]
fn modern_vs_classic_tone_placement() {
    // Kiểu mới (quy chuẩn mới): hoà, hoè, thuý, khoẻ, tuỳ (dấu trên nguyên âm thứ 2)
    let mut modern_cfg = telex_config();
    modern_cfg.tone_style = ToneStyle::Modern;
    let mut modern = VietEngine::new(modern_cfg);
    assert_eq!(
        simulate_typing(&mut modern, "hoaf hoef thuys khoer tuyf "),
        "hoà hoè thuý khoẻ tuỳ "
    );

    // Kiểu cũ: hòa, hòe, thúy, khỏe, tùy (dấu trên nguyên âm thứ 1)
    let mut classic_cfg = telex_config();
    classic_cfg.tone_style = ToneStyle::Classic;
    let mut classic = VietEngine::new(classic_cfg);
    assert_eq!(
        simulate_typing(&mut classic, "hoaf hoef thuys khoer tuyf "),
        "hòa hòe thúy khỏe tùy "
    );

    // Khi thêm phụ âm cuối -> cả hai kiểu đều tự dời dấu sang nguyên âm thứ 2 (`hoàn`, `toán`)
    assert_eq!(simulate_typing(&mut classic, "hoafn toasn "), "hoàn toán ");
    assert_eq!(simulate_typing(&mut modern, "hoafn toasn "), "hoàn toán ");
}

#[test]
fn free_tone_placement_toggle() {
    let mut cfg = telex_config();
    cfg.free_tone_placement = false;
    cfg.smart_english_restore = false;
    let mut engine = VietEngine::new(cfg);

    // Tắt bỏ dấu tự do: gõ dấu sau phụ âm cuối sẽ không biến đổi
    assert_eq!(simulate_typing(&mut engine, "toanf "), "toanf ");
    // Gõ dấu trước phụ âm cuối vẫn hoạt động bình thường
    assert_eq!(simulate_typing(&mut engine, "toafn "), "toàn ");
}

#[test]
fn smart_english_auto_restore() {
    let mut engine = VietEngine::new(telex_config());
    let words = [
        "word ",
        "class ",
        "server ",
        "user ",
        "window ",
        "meet ",
        "deep ",
        "loop ",
        "root ",
        "software ",
        "restore ",
        "cargo ",
        "github ",
        "feature ",
        "just ",
        "text ",
        "boxes ",
        "roses ",
        "loses ",
        "good ",
        "read ",
        "code ",
        "dead ",
        "rustc ",
        "World ",
        "Server ",
    ];

    for w in words {
        assert_eq!(
            simulate_typing(&mut engine, w),
            w,
            "Từ tiếng Anh `{}` phải được tự động khôi phục",
            w.trim()
        );
    }
}

#[test]
fn macro_text_expansion_and_case_handling() {
    let mut cfg = AppConfig::default();
    cfg.input_method = InputMethod::Telex;
    cfg.macro_enabled = true;
    cfg.macros.push(MacroEntry {
        shortcut: "@mail".into(),
        replacement: "dev@rust.vn".into(),
        enabled: true,
    });

    let mut engine = VietEngine::new(cfg.clone());
    assert_eq!(simulate_typing(&mut engine, "vn "), "Việt Nam ");
    assert_eq!(simulate_typing(&mut engine, "dc "), "được ");
    assert_eq!(simulate_typing(&mut engine, "Dc "), "Được ");
    assert_eq!(simulate_typing(&mut engine, "DC "), "ĐƯỢC ");
    assert_eq!(simulate_typing(&mut engine, "ko."), "không.");
    assert_eq!(simulate_typing(&mut engine, "@mail "), "dev@rust.vn ");

    // Kiểm tra tùy chọn `macro_when_english`
    cfg.vietnamese_enabled = false;
    cfg.macro_when_english = false;
    let mut eng_no_macro = VietEngine::new(cfg.clone());
    assert_eq!(simulate_typing(&mut eng_no_macro, "vn "), "vn ");

    cfg.macro_when_english = true;
    let mut eng_with_macro = VietEngine::new(cfg);
    assert_eq!(simulate_typing(&mut eng_with_macro, "vn "), "Việt Nam ");
}

#[test]
fn backspace_keeps_buffer_synchronized() {
    let mut engine = VietEngine::new(telex_config());
    // Gõ "tiếng", xóa 'g' -> "tiến", xóa 'n' -> "tiế", gõ 't' -> "tiết"
    assert_eq!(
        simulate_typing(&mut engine, "tieengs\u{0008}\u{0008}t "),
        "tiết "
    );
}

#[test]
fn openkey_quick_telex_consonants() {
    let mut cfg = telex_config();
    cfg.quick_telex = true;
    let mut engine = VietEngine::new(cfg);

    assert_eq!(
        simulate_typing(&mut engine, "ccaof gguwx kkoong nnuwowif ppair qqys ttuyeenf "),
        "chào giữ không người phải quý thuyền "
    );
    assert_eq!(simulate_typing(&mut engine, "Ccaof TTIEENGS "), "Chào THIẾNG ");
}

#[test]
fn openkey_word_history_backspace_across_space() {
    let mut engine = VietEngine::new(telex_config());
    // Gõ "xin chao " (quên dấu huyền), nhấn Backspace xóa dấu cách rồi bấm 'f' -> "xin chào"
    assert_eq!(
        simulate_typing(&mut engine, "xin chao \u{0008}f "),
        "xin chào "
    );
}

#[test]
fn openkey_smart_switch_per_app() {
    use std::collections::BTreeMap;
    use mkey::engine::smart_switch::SmartSwitchManager;

    let mut mgr = SmartSwitchManager::new(BTreeMap::new());
    // Lần đầu mở VS Code (đang ở chế độ Việt) -> tự ghi nhớ, chưa đổi
    assert_eq!(mgr.on_app_switch("Code.exe", true), None);
    // Người dùng chuyển sang Tiếng Anh trong VS Code
    assert!(mgr.record_app_language("code.exe", false));
    // Chuyển sang Chrome (lần đầu, đang ở Anh) -> ghi nhớ, người dùng chuyển sang Việt
    assert_eq!(mgr.on_app_switch("chrome.exe", false), None);
    assert!(mgr.record_app_language("chrome.exe", true));
    // Quay lại VS Code -> tự động đổi về Tiếng Anh (false)
    assert_eq!(mgr.on_app_switch("code.exe", true), Some(false));
    // Quay lại Chrome -> tự động đổi về Tiếng Việt (true)
    assert_eq!(mgr.on_app_switch("chrome.exe", false), Some(true));
    // Bỏ qua explorer.exe và chính mkey.exe
    assert_eq!(mgr.on_app_switch("explorer.exe", true), None);
    assert_eq!(mgr.on_app_switch("mkey.exe", true), None);
}

#[test]
fn evkey_all_seven_input_methods() {
    // 1. Telex đầy đủ: hỗ trợ cả [ -> ơ, ] -> ư và hoàn tác [[ -> [, ]] -> ]
    let mut telex = VietEngine::new(telex_config());
    assert_eq!(simulate_typing(&mut telex, "t[ t] [[ ]] "), "tơ tư [ ] ");

    // 2. Telex đơn giản (SimpleTelex1): w chỉ gắn vào a/o/u, đứng một mình giữ nguyên w, [ ] giữ nguyên
    let mut st1_cfg = telex_config();
    st1_cfg.input_method = InputMethod::SimpleTelex1;
    let mut st1 = VietEngine::new(st1_cfg);
    assert_eq!(
        simulate_typing(&mut st1, "nuowcs tw w [a] "),
        "nước tw w [a] "
    );

    // 3. Telex đơn giản 2 (SimpleTelex2): w -> ư vẫn hoạt động nhưng bỏ [ ]
    let mut st2_cfg = telex_config();
    st2_cfg.input_method = InputMethod::SimpleTelex2;
    let mut st2 = VietEngine::new(st2_cfg);
    assert_eq!(simulate_typing(&mut st2, "tw [a] "), "tư [a] ");

    // 4. VIQR chuẩn RFC 1456 + ký tự thoát \
    let mut viqr_cfg = telex_config();
    viqr_cfg.input_method = InputMethod::Viqr;
    let mut viqr = VietEngine::new(viqr_cfg);
    assert_eq!(
        simulate_typing(&mut viqr, "Tie^'ng Vie^.t ddu+o+.c ngu+o+`i a(n "),
        "Tiếng Việt được người ăn "
    );
    assert_eq!(simulate_typing(&mut viqr, "xin cha`o\\. "), "xin chào. ");

    // 5. Telex + VNI kết hợp
    let mut hybrid_cfg = telex_config();
    hybrid_cfg.input_method = InputMethod::TelexVni;
    let mut hybrid = VietEngine::new(hybrid_cfg);
    assert_eq!(
        simulate_typing(&mut hybrid, "Tie6ng1 Vieejt raats d9ep5 "),
        "Tiếng Việt rất đẹp "
    );

    // 6. Tự định nghĩa (Custom keymap mặc định: s,f,r,x,j,z + 6=mũ, w=móc, 8=trăng, d=đ)
    let mut custom_cfg = telex_config();
    custom_cfg.input_method = InputMethod::Custom;
    let mut custom = VietEngine::new(custom_cfg);
    assert_eq!(
        simulate_typing(&mut custom, "Tie6ngs Vie6tj dduwocj a8n "),
        "Tiếng Việt được ăn "
    );
}

#[test]
fn auto_capitalize_first_letter_of_sentence() {
    let mut cfg = telex_config();
    cfg.auto_capitalize_sentence = true;
    let mut engine = VietEngine::new(cfg);

    assert_eq!(
        simulate_typing(&mut engine, "xin chaof. tooi laf mkey!\nchaof banj "),
        "xin chào. Tôi là mkey!\nChào bạn "
    );
}

#[test]
fn custom_hotkey_validation_and_labels() {
    let cs = CustomHotkey::ctrl_shift();
    assert!(cs.is_valid());
    assert_eq!(cs.label(), "Ctrl + Shift");
    assert_eq!(cs.tokens(), vec!["Ctrl", "Shift"]);

    let az = CustomHotkey::alt_z();
    assert!(az.is_valid());
    assert_eq!(az.label(), "Alt + Z");

    let cspace = CustomHotkey::ctrl_space();
    assert!(cspace.is_valid());
    assert_eq!(cspace.label(), "Ctrl + Space");

    // Phím F1..F12 được phép dùng đơn lẻ
    let f9 = CustomHotkey {
        ctrl: false,
        shift: false,
        alt: false,
        win: false,
        key_vk: Some(0x78),
    };
    assert!(f9.is_valid());
    assert_eq!(f9.label(), "F9");

    // Phím Win + Z hợp lệ
    let win_z = CustomHotkey {
        ctrl: false,
        shift: false,
        alt: false,
        win: true,
        key_vk: Some(b'Z' as u16),
    };
    assert!(win_z.is_valid());
    assert_eq!(win_z.label(), "Win + Z");

    // Win + Backspace (trường hợp thực tế người dùng cài đặt)
    let win_bs = CustomHotkey {
        ctrl: false,
        shift: false,
        alt: false,
        win: true,
        key_vk: Some(0x08),
    };
    assert!(win_bs.is_valid());
    assert_eq!(win_bs.label(), "Win + Backspace");

    // Hỗ trợ tất cả các phím trừ ESC: phím đơn (CapsLock, F9, ~, Z) và phím modifier riêng (R-Ctrl) đều hợp lệ
    for (vk, expected) in [
        (0x14u16, "CapsLock"),
        (0x78u16, "F9"),
        (0xC0u16, "~"),
        (0xA3u16, "R-Ctrl"),
        (b'Z' as u16, "Z"),
    ] {
        let single = CustomHotkey {
            ctrl: false,
            shift: false,
            alt: false,
            win: false,
            key_vk: Some(vk),
        };
        assert!(single.is_valid(), "VK 0x{:X} must be valid", vk);
        assert_eq!(single.label(), expected);
    }

    // ESC (0x1B) bị cấm tuyệt đối (dù đứng một mình hay kèm modifier)
    let esc_only = CustomHotkey {
        ctrl: false,
        shift: false,
        alt: false,
        win: false,
        key_vk: Some(0x1B),
    };
    assert!(!esc_only.is_valid());

    let ctrl_esc = CustomHotkey {
        ctrl: true,
        shift: false,
        alt: false,
        win: false,
        key_vk: Some(0x1B),
    };
    assert!(!ctrl_esc.is_valid());

    // Một modifier lẻ không có key_vk thì chưa đủ thành tổ hợp
    let half_mod = CustomHotkey {
        ctrl: true,
        shift: false,
        alt: false,
        win: false,
        key_vk: None,
    };
    assert!(!half_mod.is_valid());
}

#[test]
fn separate_brand_keycap_and_transparent_white_tray_icons() {
    use mkey::icon::{rasterize_cropped_glyph_to_bgra, render_brand_logo_bgra};

    // 1. Logo mới: squircle đỏ thẫm (#8E0000) full-bleed khắc âm chữ V trắng, 4 góc ngoài trong suốt
    let brand = render_brand_logo_bgra(64);
    assert_eq!(brand.len(), 64 * 64 * 4);
    assert_eq!(brand[3], 0);
    assert!(brand.chunks_exact(4).any(|px| px[2] > 120 && px[1] < 20 && px[0] < 20 && px[3] == 255));
    assert!(brand.chunks_exact(4).any(|px| px[2] == 255 && px[1] == 255 && px[0] == 255 && px[3] == 255));

    // 2. Rasterize cắt khung quang học glyph 128x128 -> nền trong suốt 100%, hỗ trợ cả màu trong & màu viền
    let hi_size = 128u32;
    let out_size = 16u32;
    let mut hi_bgra = vec![0u8; (hi_size * hi_size * 4) as usize];
    for y in 28..100 {
        for x in 36..92 {
            let i = ((y * hi_size + x) * 4) as usize;
            hi_bgra[i] = 255;
            hi_bgra[i + 1] = 255;
            hi_bgra[i + 2] = 255;
            hi_bgra[i + 3] = 255;
        }
    }

    // Không viền, màu trong trắng: premultiplied B == G == R == A, góc ngoài trong suốt 100%
    let tray_white =
        rasterize_cropped_glyph_to_bgra(&hi_bgra, hi_size, out_size, [255, 255, 255], None);
    assert_eq!(tray_white.len(), (out_size * out_size * 4) as usize);
    assert_eq!(tray_white[3], 0);
    for px in tray_white.chunks_exact(4) {
        assert_eq!(px[0], px[3]);
        assert_eq!(px[1], px[3]);
        assert_eq!(px[2], px[3]);
    }
    let center = ((8 * out_size + 8) * 4) as usize;
    assert_eq!(tray_white[center + 3], 255);

    // Có viền xanh dương + màu trong đỏ: góc ngoài vẫn trong suốt, tâm chữ đỏ và rìa chữ mang sắc xanh dương
    let tray_outlined = rasterize_cropped_glyph_to_bgra(
        &hi_bgra,
        hi_size,
        out_size,
        [239, 68, 68],
        Some([59, 130, 246]),
    );
    assert_eq!(tray_outlined[3], 0);
    assert!(tray_outlined[center + 2] > 220);
    assert!(tray_outlined[center + 2] > tray_outlined[center] * 2);
    // Phải có pixel viền xanh dương (B > R) bao quanh nét chữ
    assert!(tray_outlined
        .chunks_exact(4)
        .any(|px| px[3] > 120 && px[0] > px[2] + 60));
}

#[test]
fn smart_switch_records_last_app_and_chime_wav_is_valid() {
    use mkey::engine::smart_switch::SmartSwitchManager;
    use mkey::platform::build_chime_wav;
    use std::collections::BTreeMap;

    // 1. Khi đổi ngôn ngữ qua khay hệ thống hoặc cửa sổ MKey (explorer.exe / mkey.exe),
    // SmartSwitch phải ghi nhớ cho ứng dụng gần nhất mà người dùng đang dùng.
    let mut sm = SmartSwitchManager::new(BTreeMap::new());
    assert_eq!(sm.on_app_switch("code.exe", true), None);
    assert!(sm.record_for_last_app(false)); // Người dùng bấm đổi sang Anh từ Tray/UI khi đang ở VS Code
    assert_eq!(sm.on_app_switch("chrome.exe", false), None);
    assert!(sm.record_for_last_app(true)); // Đổi sang Việt khi đang ở Chrome
    // Chuyển lại VS Code -> phải tự trả về Tiếng Anh (false)
    assert_eq!(sm.on_app_switch("code.exe", true), Some(false));
    // Chuyển lại Chrome -> phải tự trả về Tiếng Việt (true)
    assert_eq!(sm.on_app_switch("chrome.exe", false), Some(true));

    // 2. Âm thanh chuyển ngôn ngữ sinh WAV PCM hợp lệ, có mức âm lượng êm nhưng nghe rõ
    let wav = build_chime_wav(523.25, 659.25);
    assert!(wav.len() > 44);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[36..40], b"data");
    let peak = wav[44..]
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
        .max()
        .unwrap_or(0);
    assert!(peak >= 4500 && peak <= 12000, "unexpected chime peak: {}", peak);
}

#[test]
fn backspace_after_double_w_undo_allows_retyping_duoc() {
    let mut cfg = AppConfig::default();
    cfg.input_method = InputMethod::Telex;
    cfg.smart_english_restore = true;
    let mut engine = VietEngine::new(cfg);

    // Kịch bản 1: gõ "dduoww" -> "đuow", xóa 'w' còn "đuo", gõ lại "wcj " -> "được "
    assert_eq!(simulate_typing(&mut engine, "dduoww\u{0008}wcj "), "được ");

    // Kịch bản 2: gõ "dduwoww" -> "đuow", xóa 'w', gõ lại "wcj " -> "được "
    assert_eq!(simulate_typing(&mut engine, "dduwoww\u{0008}wcj "), "được ");

    // Kịch bản 3: gõ "dduowcw" -> "đuocw", xóa 'w' còn "đuoc", gõ lại "wj " -> "được "
    assert_eq!(simulate_typing(&mut engine, "dduowcw\u{0008}wj "), "được ");

    // Kịch bản 4: gõ "dduoww" -> "đuow", xóa 'w' rồi bấm lại 'w' -> có dấu móc ngay ("đuơ")
    assert_eq!(simulate_typing(&mut engine, "dduoww\u{0008}w"), "đuơ");
}

#[test]
fn portable_config_export_import_roundtrip() {
    use mkey::config::{ThemeMode, TrayIconColor};

    // Đường dẫn cấu hình portable phải nằm ngay cùng thư mục với tệp thực thi
    let exe_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    assert_eq!(AppConfig::config_path().unwrap(), exe_dir.join("config.json"));

    let mut cfg = AppConfig::default();
    cfg.input_method = InputMethod::Vni;
    cfg.theme_mode = ThemeMode::Dark;
    cfg.tray_icon_color = TrayIconColor::Red;
    cfg.switch_sound = true;
    cfg.hotkey = CustomHotkey {
        ctrl: false,
        shift: false,
        alt: false,
        win: true,
        key_vk: Some(0x08),
    };

    let tmp = std::env::temp_dir().join("mkey_test_export_import.json");
    cfg.save_to_path(&tmp).unwrap();
    let loaded = AppConfig::load_from_path(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);

    assert_eq!(loaded.input_method, InputMethod::Vni);
    assert_eq!(loaded.theme_mode, ThemeMode::Dark);
    assert_eq!(loaded.tray_icon_color, TrayIconColor::Red);
    assert_eq!(loaded.hotkey, cfg.hotkey);
    assert!(loaded.switch_sound);
}

#[test]
fn spell_check_toggle_controls_non_standard_diacritics() {
    // Khi tắt Kiểm tra chính tả: cho phép gõ tự do từ viết tắt / tiếng lóng có dấu (vd: "kô", "zì", "fải")
    let mut free_cfg = AppConfig::default();
    free_cfg.spell_check = false;
    free_cfg.smart_english_restore = true;
    let mut free_engine = VietEngine::new(free_cfg);
    assert_eq!(simulate_typing(&mut free_engine, "koo "), "kô ");
    assert_eq!(simulate_typing(&mut free_engine, "zif "), "zì ");

    // Khi bật Kiểm tra chính tả: chặn bỏ dấu ở phụ âm đầu sai chính tả tiếng Việt
    let mut strict_cfg = AppConfig::default();
    strict_cfg.spell_check = true;
    strict_cfg.smart_english_restore = true;
    let mut strict_engine = VietEngine::new(strict_cfg);
    assert_eq!(simulate_typing(&mut strict_engine, "koo "), "koo ");
    assert_eq!(simulate_typing(&mut strict_engine, "zif "), "zif ");
}

#[test]
fn updater_semver_and_github_release_parser() {
    use mkey::platform::updater::{is_newer_version, parse_github_release_json, parse_semver};

    assert_eq!(parse_semver("v0.1.0"), Some((0, 1, 0)));
    assert_eq!(parse_semver("0.2"), Some((0, 2, 0)));
    assert!(is_newer_version("0.1.0", "v0.1.1"));
    assert!(is_newer_version("0.1.0", "v0.2.0"));
    assert!(!is_newer_version("0.1.0", "v0.1.0"));
    assert!(!is_newer_version("0.2.0", "v0.1.9"));

    let sample = r#"{
        "tag_name": "v0.2.0",
        "html_url": "https://github.com/mohoiroi/MKey/releases/tag/v0.2.0",
        "assets": [
            {
                "name": "MKey-v0.2.0-win64-portable.zip",
                "browser_download_url": "https://github.com/mohoiroi/MKey/releases/download/v0.2.0/MKey-v0.2.0-win64-portable.zip"
            }
        ]
    }"#;
    let info = parse_github_release_json(sample).unwrap();
    assert_eq!(info.version, "v0.2.0");
    assert!(info.zip_url.unwrap().ends_with(".zip"));
}

#[test]
fn unikey_evkey_macro_txt_importer() {
    use mkey::engine::tools::{decode_text_bytes, parse_unikey_macro_txt};

    let sample = ";DO NOT DELETE THIS LINE*** version=1 ***\r\n\
                  # comment\r\n\
                  dc:được\r\n\
                  hn:Hà Nội: Việt Nam\r\n\
                  \r\n\
                  ko:không\r\n";

    // Kiểm tra đọc UTF-16LE BOM (định dạng mặc định của UniKey)
    let mut utf16le = vec![0xFFu8, 0xFE];
    for u in sample.encode_utf16() {
        utf16le.extend_from_slice(&u.to_le_bytes());
    }
    let decoded = decode_text_bytes(&utf16le);
    let entries = parse_unikey_macro_txt(&decoded);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].shortcut, "dc");
    assert_eq!(entries[0].replacement, "được");
    assert_eq!(entries[1].shortcut, "hn");
    assert_eq!(entries[1].replacement, "Hà Nội: Việt Nam");
    assert_eq!(entries[2].shortcut, "ko");
    assert_eq!(entries[2].replacement, "không");
}

#[test]
fn clipboard_text_tools_and_charset_conversion() {
    use mkey::engine::tools::{apply_clipboard_action, ClipboardAction};

    assert_eq!(
        apply_clipboard_action(ClipboardAction::RemoveDiacritics, "Tiếng Việt Đẹp Lắm!"),
        "Tieng Viet Dep Lam!"
    );
    assert_eq!(
        apply_clipboard_action(ClipboardAction::ToUpper, "tiếng việt"),
        "TIẾNG VIỆT"
    );
    assert_eq!(
        apply_clipboard_action(ClipboardAction::ToLower, "ĐẸP LẮM"),
        "đẹp lắm"
    );
    assert_eq!(
        apply_clipboard_action(ClipboardAction::ToTitleCase, "bộ gõ tiếng việt mkey"),
        "Bộ Gõ Tiếng Việt Mkey"
    );
    // TCVN3 (ABC): "TiÕng ViÖt ®Ñp" -> "Tiếng Việt đẹp"
    assert_eq!(
        apply_clipboard_action(ClipboardAction::Tcvn3ToUnicode, "Ti\u{00D5}ng Vi\u{00D6}t \u{00AE}\u{00D1}p"),
        "Tiếng Việt đẹp"
    );
    // VNI-Windows: "Tieáng Vieät ñeïp" -> "Tiếng Việt đẹp"
    assert_eq!(
        apply_clipboard_action(ClipboardAction::VniToUnicode, "Tieáng Vieät ñeïp"),
        "Tiếng Việt đẹp"
    );
}

#[cfg(windows)]
#[test]
fn browser_autocomplete_fix_only_targets_browsers_and_excel() {
    use mkey::platform::sender::{is_browser_or_excel, is_chromium_browser};

    assert!(is_browser_or_excel(Some("chrome.exe")));
    assert!(is_browser_or_excel(Some("msedge.exe")));
    assert!(is_browser_or_excel(Some("firefox.exe")));
    assert!(is_browser_or_excel(Some("EXCEL.EXE")));
    assert!(is_chromium_browser(Some("brave.exe")));

    // Không được bơm ký tự 0x202F vào trình soạn thảo / ứng dụng chat / terminal
    assert!(!is_browser_or_excel(Some("notepad.exe")));
    assert!(!is_browser_or_excel(Some("Code.exe")));
    assert!(!is_browser_or_excel(Some("Zalo.exe")));
    assert!(!is_browser_or_excel(Some("Discord.exe")));
    assert!(!is_browser_or_excel(Some("WindowsTerminal.exe")));
    assert!(!is_browser_or_excel(None));
}

#[test]
fn double_r_after_lo_undoes_to_lor_and_lora() {
    let mut cfg = telex_config();
    cfg.input_method = InputMethod::SimpleTelex1;
    let mut engine = VietEngine::new(cfg);

    // l -> o -> r = lỏ, gõ thêm r -> hoàn tác thành "lor", gõ thêm a -> "lora"
    assert_eq!(simulate_typing(&mut engine, "lorra"), "lora");

    #[cfg(windows)]
    {
        use mkey::platform::sender::is_adobe_app;
        assert!(is_adobe_app(Some("Illustrator.exe")));
        assert!(is_adobe_app(Some("Photoshop.exe")));
        assert!(!is_adobe_app(Some("chrome.exe")));
        assert!(!is_adobe_app(Some("notepad.exe")));
    }
}

#[test]
fn english_words_like_multipro_restore_even_when_spell_check_is_off() {
    for spell_check in [true, false] {
        let mut cfg = telex_config();
        cfg.spell_check = spell_check;
        cfg.smart_english_restore = true;
        let mut engine = VietEngine::new(cfg);

        assert_eq!(
            simulate_typing(&mut engine, "multipro server word system "),
            "multipro server word system ",
            "failed with spell_check={}",
            spell_check
        );
    }
}
