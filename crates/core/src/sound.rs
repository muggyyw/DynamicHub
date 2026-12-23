//! Notification sounds, computed rather than shipped as recordings: short, soft
//! sine tones with a gentle start and an exponential fade.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    #[default]
    Bling,
    Glass,
    Drop,
    Pop,
    Off,
}

const RATE: f32 = 44_100.0;

struct Tone {
    at: f32,
    /// Start and end frequency; the glide happens in the first moments.
    from: f32,
    to: f32,
    level: f32,
    /// Seconds until the tone has fallen to about a third.
    decay: f32,
}
fn tone(at: f32, from: f32, to: f32, level: f32, decay: f32) -> Tone {
    Tone { at, from, to, level, decay }
}

fn tones(s: Sound) -> Vec<Tone> {
    match s {
        // Two rising notes, E6 and B6, with a trace of the octave for sparkle.
        Sound::Bling => vec![
            tone(0.0, 1318.5, 1318.5, 0.55, 0.07),
            tone(0.075, 1975.5, 1975.5, 0.60, 0.13),
            tone(0.075, 3951.0, 3951.0, 0.09, 0.06),
        ],
        // One bell-like note: the upper partial is deliberately not a harmonic.
        Sound::Glass => vec![tone(0.0, 1568.0, 1568.0, 0.65, 0.16), tone(0.0, 4328.0, 4328.0, 0.10, 0.05)],
        Sound::Drop => vec![tone(0.0, 620.0, 1240.0, 0.75, 0.07), tone(0.09, 830.0, 1660.0, 0.35, 0.06)],
        Sound::Pop => vec![tone(0.0, 880.0, 520.0, 0.85, 0.045)],
        Sound::Off => vec![],
    }
}

/// A complete 16-bit mono WAV file, or nothing when there is nothing to hear.
pub fn wav(s: Sound, volume: f32) -> Option<Vec<u8>> {
    let t = tones(s);
    if t.is_empty() || !volume.is_finite() || volume <= 0.0 {
        return None;
    }
    // Loudness is perceived roughly as the square of the amplitude.
    let gain = volume.min(1.0).powi(2) * 0.9;
    let secs = t.iter().map(|t| t.at + t.decay * 6.0).fold(0.0, f32::max);
    let n = (secs * RATE) as usize;
    let mut mix = vec![0.0f32; n];
    for t in &t {
        let mut phase = 0.0f32;
        for (i, m) in mix.iter_mut().enumerate().skip((t.at * RATE) as usize) {
            let x = i as f32 / RATE - t.at;
            let f = t.to + (t.from - t.to) * (-x / 0.025).exp();
            phase = (phase + f / RATE).fract();
            let attack = (x / 0.004).min(1.0);
            *m += (phase * std::f32::consts::TAU).sin() * t.level * attack * (-x / t.decay).exp();
        }
    }
    let bytes = (n * 2) as u32;
    let mut b = Vec::with_capacity(44 + n * 2);
    b.extend(b"RIFF");
    b.extend((36 + bytes).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend((RATE as u32).to_le_bytes());
    b.extend((RATE as u32 * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(bytes.to_le_bytes());
    for (i, v) in mix.iter().enumerate() {
        // The last moments fade fully, so the end never clicks.
        let tail = ((n - i) as f32 / (0.01 * RATE)).min(1.0);
        b.extend((((v * gain * tail).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(s: Sound, v: f32) -> Vec<i16> {
        wav(s, v).unwrap()[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
    }
    fn peak(v: &[i16]) -> i32 {
        v.iter().map(|x| (*x as i32).abs()).max().unwrap()
    }

    #[test]
    fn sounds_are_short_clean_and_never_clip() {
        for s in [Sound::Bling, Sound::Glass, Sound::Drop, Sound::Pop] {
            let v = samples(s, 1.0);
            let secs = v.len() as f32 / RATE;
            assert!((0.15..1.1).contains(&secs), "{s:?} lasts {secs}");
            assert!((8_000..32_000).contains(&peak(&v)), "{s:?} peaks at {}", peak(&v));
            assert!(v[0].abs() < 200 && v.last().unwrap().abs() < 50, "{s:?} would click");
            let b = wav(s, 1.0).unwrap();
            assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
            assert_eq!(u32::from_le_bytes(b[40..44].try_into().unwrap()) as usize, b.len() - 44);
        }
    }

    #[test]
    fn volume_scales_and_silence_is_nothing() {
        assert!(peak(&samples(Sound::Bling, 0.5)) * 3 < peak(&samples(Sound::Bling, 1.0)));
        assert!(wav(Sound::Off, 1.0).is_none() && wav(Sound::Bling, 0.0).is_none() && wav(Sound::Bling, f32::NAN).is_none());
    }
}
