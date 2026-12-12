//! Platform glue. Everything OS-specific lives here so the domain layer stays
//! testable. On non-Windows targets each function degrades to an explicit
//! `Err`/`None` — never a panic (G3: degrade, never block).

pub mod context;
pub mod feedback;
pub mod hotkey;
pub mod inject;
pub mod startup;
pub mod uia;

/// Key-event modifier bits for `RegisterHotKey`, mirroring the TS modifier set.
pub fn mods_to_win(mods: &[String]) -> u32 {
    let mut out = 0u32;
    for m in mods {
        out |= match m.as_str() {
            "alt" => 0x0001,
            "ctrl" => 0x0002,
            "shift" => 0x0004,
            "win" => 0x0008,
            _ => 0,
        };
    }
    out | 0x4000 // MOD_NOREPEAT
}

/// Resolve a key name to a virtual-key code.
///
/// **Never falls back to a default.** An unknown name means the caller asked
/// for something we cannot register; silently substituting Space is how a
/// "Right Ctrl" binding once turned into a global spacebar hotkey.
pub fn key_to_vk(key: &str) -> Option<u32> {
    let name = key.trim();

    // Exact names first (case-sensitive for the modifier keys, so "RightCtrl"
    // cannot be confused with a single character).
    let named: &[(&str, u32)] = &[
        ("Space", 0x20),
        ("Enter", 0x0D),
        ("Tab", 0x09),
        ("Escape", 0x1B),
        ("Backspace", 0x08),
        ("CapsLock", 0x14),
        ("LeftShift", 0xA0),
        ("RightShift", 0xA1),
        ("LeftCtrl", 0xA2),
        ("RightCtrl", 0xA3),
        ("LeftAlt", 0xA4),
        ("RightAlt", 0xA5),
        ("LeftWin", 0x5B),
        ("RightWin", 0x5C),
        ("Insert", 0x2D),
        ("Delete", 0x2E),
        ("Home", 0x24),
        ("End", 0x23),
        ("PageUp", 0x21),
        ("PageDown", 0x22),
        ("Up", 0x26),
        ("Down", 0x28),
        ("Left", 0x25),
        ("Right", 0x27),
        ("Numpad0", 0x60),
        ("Numpad1", 0x61),
        ("Numpad2", 0x62),
        ("Numpad3", 0x63),
        ("Numpad4", 0x64),
        ("Numpad5", 0x65),
        ("Numpad6", 0x66),
        ("Numpad7", 0x67),
        ("Numpad8", 0x68),
        ("Numpad9", 0x69),
    ];
    if let Some((_, vk)) = named.iter().find(|(n, _)| *n == name) {
        return Some(*vk);
    }

    // F1..F24 (0x70..0x87).
    if let Some(digits) = name.strip_prefix('F').or_else(|| name.strip_prefix('f')) {
        if let Ok(n) = digits.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some(0x70 + n - 1);
            }
        }
    }

    // Single letter A-Z, case-insensitive.
    let chars: Vec<char> = name.chars().collect();
    if chars.len() == 1 {
        let c = chars[0].to_ascii_uppercase();
        if c.is_ascii_uppercase() {
            return Some(c as u32);
        }
        if c.is_ascii_digit() {
            return Some(c as u32);
        }
    }

    None
}

/// Resolve settings into a `RegisterHotKey` pair.
///
/// `None` means **do not register**: no modifiers, or a key name we cannot map.
/// This is the guard that stops an unusable binding from silently becoming
/// something else — the regression where `{ mods: [], key: "Right Ctrl" }`
/// registered a global bare spacebar.
pub fn hotkey_binding(
    mods: &[aethr_core::settings::HotkeyMod],
    key: &str,
) -> Option<(u32, u32)> {
    use aethr_core::settings::HotkeyMod;

    if mods.is_empty() {
        return None;
    }
    let labels: Vec<String> = mods
        .iter()
        .map(|m| {
            match m {
                HotkeyMod::Ctrl => "ctrl",
                HotkeyMod::Alt => "alt",
                HotkeyMod::Shift => "shift",
                HotkeyMod::Win => "win",
            }
            .to_string()
        })
        .collect();

    Some((mods_to_win(&labels), key_to_vk(key)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_keys_resolve() {
        assert_eq!(key_to_vk("Space"), Some(0x20));
        assert_eq!(key_to_vk("A"), Some(0x41));
        assert_eq!(key_to_vk("z"), Some(0x5A));
        assert_eq!(key_to_vk("F8"), Some(0x77));
        assert_eq!(key_to_vk("RightCtrl"), Some(0xA3));
        assert_eq!(key_to_vk("CapsLock"), Some(0x14));
    }

    /// The regression that registered a bare spacebar: an unresolvable key must
    /// not silently become Space.
    #[test]
    fn unknown_keys_do_not_fall_back_to_space() {
        assert_eq!(key_to_vk("Right Ctrl"), None);
        assert_eq!(key_to_vk("Hyper"), None);
        assert_eq!(key_to_vk(""), None);
        assert_eq!(key_to_vk("F25"), None);
    }

    #[test]
    fn modifiers_map_to_register_hotkey_bits() {
        let mods = vec!["ctrl".to_string(), "shift".to_string()];
        assert_eq!(mods_to_win(&mods), 0x0002 | 0x0004 | 0x4000);
    }

    /// The exact onboarding value that broke every install: a modifier-only
    /// "Right Ctrl" must resolve to nothing, never to a bare spacebar.
    #[test]
    fn modifier_only_hotkey_is_never_registered() {
        use aethr_core::settings::HotkeyMod;
        assert_eq!(hotkey_binding(&[], "Right Ctrl"), None);
        assert_eq!(hotkey_binding(&[], "Space"), None);
        assert_eq!(hotkey_binding(&[HotkeyMod::Ctrl], "Right Ctrl"), None);
    }

    #[test]
    fn a_real_combination_resolves() {
        use aethr_core::settings::HotkeyMod;
        assert_eq!(
            hotkey_binding(&[HotkeyMod::Ctrl, HotkeyMod::Shift], "Space"),
            Some((0x0002 | 0x0004 | 0x4000, 0x20))
        );
    }
}
