//! Text form of global hotkeys, such as `Ctrl+Alt+Space`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows virtual-key code.
    pub vk: u16,
}

const NAMED: [(&str, u16); 17] = [
    ("Space", 0x20), ("Tab", 0x09), ("Enter", 0x0D), ("Insert", 0x2D), ("Delete", 0x2E),
    ("Home", 0x24), ("End", 0x23), ("PageUp", 0x21), ("PageDown", 0x22),
    ("Left", 0x25), ("Up", 0x26), ("Right", 0x27), ("Down", 0x28),
    ("Comma", 0xBC), ("Minus", 0xBD), ("Period", 0xBE), ("Plus", 0xBB),
];

pub fn key_name(vk: u16) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some((vk as u8 as char).to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        _ => NAMED.iter().find(|n| n.1 == vk).map(|n| n.0.into()),
    }
}

impl Hotkey {
    pub fn parse(s: &str) -> Option<Self> {
        let mut h = Self { ctrl: false, alt: false, shift: false, win: false, vk: 0 };
        for part in s.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => h.ctrl = true,
                "alt" => h.alt = true,
                "shift" => h.shift = true,
                "win" => h.win = true,
                _ if h.vk != 0 => return None,
                _ => h.vk = (1..=0xFE).find(|&v| key_name(v).is_some_and(|n| n.eq_ignore_ascii_case(part)))?,
            }
        }
        h.valid().then_some(h)
    }

    /// A bare letter would swallow normal typing, so Ctrl, Alt or Win is required.
    pub fn valid(&self) -> bool {
        self.vk != 0 && key_name(self.vk).is_some() && (self.ctrl || self.alt || self.win)
    }
}

impl std::fmt::Display for Hotkey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (on, n) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+"), (self.win, "Win+")] {
            if on {
                f.write_str(n)?;
            }
        }
        f.write_str(&key_name(self.vk).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for s in ["Ctrl+Alt+Space", "Ctrl+Shift+V", "Win+F12", "Ctrl+Alt+Shift+Win+9"] {
            assert_eq!(Hotkey::parse(s).unwrap().to_string(), s);
        }
        assert_eq!(Hotkey::parse("ctrl + alt + h").unwrap().to_string(), "Ctrl+Alt+H");
    }

    #[test]
    fn rejects_unsafe_or_broken_combinations() {
        for s in ["", "A", "Shift+A", "Ctrl", "Ctrl+A+B", "Ctrl+Nope", "Ctrl++"] {
            assert_eq!(Hotkey::parse(s), None, "{s}");
        }
    }
}
