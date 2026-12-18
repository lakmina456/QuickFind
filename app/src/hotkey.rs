//! The global hotkey as text ("Ctrl+Alt+Space") and as Windows modifier and
//! virtual-key codes, so users can pick their own and see clashes.

pub const DEFAULT: &str = "Ctrl+Alt+Space";

/// Modifier bits as RegisterHotKey wants them.
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
}

/// Parse "Ctrl+Alt+Space", "Win+Shift+F", "Alt+`" ... Needs at least one
/// modifier, and exactly one key.
pub fn parse(text: &str) -> Result<Hotkey, String> {
    let mut mods = 0;
    let mut vk = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "windows" | "super" | "meta" => mods |= MOD_WIN,
            key => {
                if vk.is_some() {
                    return Err(format!("\u{201c}{text}\u{201d} has more than one key"));
                }
                vk = Some(key_code(key).ok_or_else(|| format!("Unknown key \u{201c}{part}\u{201d}"))?);
            }
        }
    }
    let vk = vk.ok_or_else(|| "Add a key after the modifiers, for example Ctrl+Alt+Space".to_string())?;
    if mods == 0 {
        return Err("Use at least one of Ctrl, Alt, Shift or Win".into());
    }
    Ok(Hotkey { mods, vk })
}

fn key_code(k: &str) -> Option<u32> {
    let named = match k {
        "space" => 0x20,
        "tab" => 0x09,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "insert" | "ins" => 0x2D,
        "delete" | "del" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "`" | "backtick" | "grave" => 0xC0,
        "-" | "minus" => 0xBD,
        "=" | "plus" | "equals" => 0xBB,
        "," | "comma" => 0xBC,
        "." | "period" => 0xBE,
        "/" | "slash" => 0xBF,
        ";" | "semicolon" => 0xBA,
        "'" | "quote" => 0xDE,
        "[" => 0xDB,
        "]" => 0xDD,
        "\\" | "backslash" => 0xDC,
        _ => 0,
    };
    if named != 0 {
        return Some(named);
    }
    let b = k.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_alphanumeric()) {
        return Some(b[0].to_ascii_uppercase() as u32);
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    None
}

/// Text for a key pressed in the app, for the "press keys" box.
pub fn from_egui(mods: eframe::egui::Modifiers, key: eframe::egui::Key) -> Option<String> {
    use eframe::egui::Key;
    let name = match key {
        Key::Space => "Space".to_string(),
        Key::Tab => "Tab".into(),
        Key::Enter => "Enter".into(),
        Key::Insert => "Insert".into(),
        Key::Delete => "Delete".into(),
        Key::Home => "Home".into(),
        Key::End => "End".into(),
        Key::PageUp => "PageUp".into(),
        Key::PageDown => "PageDown".into(),
        Key::Backtick => "`".into(),
        k => {
            let n = k.name();
            if key_code(&n.to_ascii_lowercase()).is_some() {
                n.to_string()
            } else {
                return None;
            }
        }
    };
    let mut parts = Vec::new();
    if mods.ctrl {
        parts.push("Ctrl");
    }
    if mods.alt {
        parts.push("Alt");
    }
    if mods.shift {
        parts.push("Shift");
    }
    if mods.mac_cmd {
        parts.push("Win");
    }
    if parts.is_empty() {
        return None;
    }
    Some(format!("{}+{name}", parts.join("+")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(parse("Ctrl+Alt+Space"), Ok(Hotkey { mods: MOD_CONTROL | MOD_ALT, vk: 0x20 }));
        assert_eq!(parse("win + shift + f"), Ok(Hotkey { mods: MOD_WIN | MOD_SHIFT, vk: b'F' as u32 }));
        assert_eq!(parse("Alt+F12").unwrap().vk, 0x7B);
        assert_eq!(parse("Ctrl+`").unwrap().vk, 0xC0);
        assert!(parse("Space").is_err());
        assert!(parse("Ctrl+Alt").is_err());
        assert!(parse("Ctrl+A+B").is_err());
        assert!(parse("Ctrl+Nope").is_err());
    }
}
