//! Semantic design tokens. UI code never uses a literal colour.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn hex(v: u32) -> Self {
        Self {
            r: ((v >> 16) & 255) as f32 / 255.0,
            g: ((v >> 8) & 255) as f32 / 255.0,
            b: (v & 255) as f32 / 255.0,
            a: 1.0,
        }
    }
    pub const fn alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
    pub fn fade(self, k: f32) -> Self {
        Self { a: self.a * k, ..self }
    }
    pub fn mix(self, o: Self, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self { r: l(self.r, o.r), g: l(self.g, o.g), b: l(self.b, o.b), a: l(self.a, o.a) }
    }
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.strip_prefix('#')?;
        (s.len() == 6 && s.is_ascii()).then(|| u32::from_str_radix(s, 16).ok().map(Self::hex)).flatten()
    }
    fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Self) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: Color,
    pub surface: Color,
    pub surface2: Color,
    pub elevated: Color,
    pub text: Color,
    pub text2: Color,
    pub muted: Color,
    pub border: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub hover: Color,
    pub dark: bool,
    pub high_contrast: bool,
}

pub const ACCENTS: [&str; 7] =
    ["#8DA8F8", "#7CC4E8", "#6CC7A8", "#D9B36C", "#E58F86", "#C79BE8", "#A4AAB4"];

impl Theme {
    pub fn new(dark: bool, accent: Color) -> Self {
        let base = if dark {
            Self {
                background: Color::hex(0x0B0C0E),
                surface: Color::hex(0x111316),
                surface2: Color::hex(0x191C21),
                elevated: Color::hex(0x20242A),
                text: Color::hex(0xF4F5F7),
                text2: Color::hex(0xA4AAB4),
                // The suggested #717985 misses 4.5:1 on raised surfaces.
                muted: Color::hex(0x858D99),
                border: Color::hex(0xFFFFFF).alpha(0.07),
                accent,
                on_accent: Color::hex(0x0B0C0E),
                success: Color::hex(0x56C99A),
                warning: Color::hex(0xE9B66A),
                error: Color::hex(0xEC727C),
                hover: Color::hex(0xFFFFFF).alpha(0.07),
                dark,
                high_contrast: false,
            }
        } else {
            // Pastel accents are too pale on white: deepen until readable.
            let bg = Color::hex(0xFBFBFC);
            let mut a = accent;
            while a.contrast(bg) < 4.5 {
                a = a.mix(Color::hex(0), 0.06);
            }
            Self {
                background: bg,
                surface: Color::hex(0xF4F5F7),
                surface2: Color::hex(0xEBEDF0),
                elevated: Color::hex(0xE1E4E9),
                text: Color::hex(0x14161A),
                text2: Color::hex(0x4A515C),
                muted: Color::hex(0x5E6672),
                border: Color::hex(0).alpha(0.09),
                accent: a,
                on_accent: Color::hex(0xFFFFFF),
                success: Color::hex(0x1B7A52),
                warning: Color::hex(0x8A5A0B),
                error: Color::hex(0xB8323E),
                hover: Color::hex(0).alpha(0.05),
                dark,
                high_contrast: false,
            }
        };
        if base.accent.contrast(base.on_accent) < 4.5 {
            let on = if base.on_accent.contrast(Color::hex(0)) > 10.0 { Color::hex(0) } else { Color::hex(0xFFFFFF) };
            return Self { on_accent: on, ..base };
        }
        base
    }

    /// For content on the colours of an artwork. Returns those colours too, deepened until every
    /// text is readable on them, also on their lighter parts.
    pub fn cover(raw: [Color; 2]) -> (Self, [Color; 2]) {
        const WHITE: Color = Color::hex(0xFFFFFF);
        let base = Self::new(true, WHITE);
        let soft = raw[0].mix(WHITE, 0.86);
        let quiet = raw[0].mix(WHITE, 0.80);
        let deep = raw.map(|mut c| {
            while quiet.contrast(c.mix(WHITE, 0.14)) < 4.5 {
                c = c.mix(Color::hex(0), 0.06);
            }
            c
        });
        let glass = |a| WHITE.alpha(a);
        let t = Self {
            background: deep[0],
            surface: glass(0.06),
            surface2: glass(0.10),
            elevated: glass(0.14),
            text: WHITE,
            text2: soft,
            muted: quiet,
            border: glass(0.10),
            accent: soft,
            hover: glass(0.09),
            ..base
        };
        (t, deep)
    }

    /// Built from the user's Windows contrast theme.
    pub fn high_contrast(bg: Color, text: Color, highlight: Color, highlight_text: Color, disabled: Color) -> Self {
        Self {
            background: bg,
            surface: bg,
            surface2: bg,
            elevated: bg,
            text,
            text2: text,
            muted: text,
            border: text,
            accent: highlight,
            on_accent: highlight_text,
            success: text,
            warning: text,
            error: text,
            hover: disabled.alpha(0.35),
            dark: bg.luminance() < 0.5,
            high_contrast: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_meets_wcag_aa_in_both_themes_for_every_accent() {
        for dark in [true, false] {
            for accent in ACCENTS {
                let t = Theme::new(dark, Color::parse(accent).unwrap());
                for bg in [t.background, t.surface, t.surface2] {
                    for fg in [t.text, t.text2, t.muted] {
                        assert!(fg.contrast(bg) >= 4.5, "dark={dark} {fg:?} on {bg:?}: {}", fg.contrast(bg));
                    }
                }
                assert!(t.accent.contrast(t.on_accent) >= 4.5, "{accent} dark={dark}");
            }
        }
    }

    #[test]
    fn text_is_readable_on_any_artwork() {
        for a in [0x000000, 0xFFFFFF, 0xFFE000, 0x00FF80, 0xE8806A, 0x2F7B78, 0x808080, 0x0000FF] {
            for b in [0xFFFFFF, 0x123C42, 0xFF0000] {
                let (t, tones) = Theme::cover([Color::hex(a), Color::hex(b)]);
                for bg in [tones[0], tones[1], tones[0].mix(tones[1], 0.5), tones[1].mix(Color::hex(0xFFFFFF), 0.14)] {
                    for fg in [t.text, t.text2, t.muted, t.accent] {
                        assert!(fg.contrast(bg) >= 4.5, "{a:06X} {b:06X}: {}", fg.contrast(bg));
                    }
                }
                assert!(t.accent.contrast(t.on_accent) >= 4.5);
            }
        }
    }

    #[test]
    fn parses_colours_strictly() {
        assert_eq!(Color::parse("#FFFFFF"), Some(Color::hex(0xFFFFFF)));
        for bad in ["", "FFFFFF", "#FFF", "#GGGGGG", "#ééé"] {
            assert_eq!(Color::parse(bad), None);
        }
    }
}
