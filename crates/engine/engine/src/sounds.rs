//! The kit's own sounds for transitions and animations. None is a recording: each is made of a few
//! tones and bursts of noise when it is asked for, and always comes out the same.

use std::f64::consts::TAU;

/// Samples per second of the sounds made here (mono, 16 bits).
const RATE: u32 = 22_050;

/// The names of the sounds, as `transition.sound` and `animation.sound` take them.
pub const SOUNDS: [&str; 16] = [
    "applause",
    "arrow",
    "breeze",
    "camera",
    "cashRegister",
    "chime",
    "click",
    "drumRoll",
    "explosion",
    "hammer",
    "laser",
    "push",
    "suction",
    "typewriter",
    "voltage",
    "whoosh",
];

/// What a voice sounds like; its pitch, or where its noise is cut, goes from `from` to `to` Hz.
#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Square,
    /// Noise below the pitch.
    Low,
    /// Noise around the pitch.
    Band,
}

/// One voice of a sound: it starts `at` and goes on for `length` seconds, louder over its first
/// `attack` of that and quieter after it, the faster the larger `fade` (0: evenly to its end).
#[derive(Clone, Copy)]
struct Voice {
    wave: Wave,
    at: f64,
    length: f64,
    from: f64,
    to: f64,
    gain: f64,
    attack: f64,
    fade: f64,
}

const fn voice(wave: Wave, (at, length): (f64, f64), (from, to): (f64, f64), gain: f64, (attack, fade): (f64, f64)) -> Voice {
    Voice { wave, at, length, from, to, gain, attack, fade }
}

/// Numbers that look random and are the same each time.
struct Noise(u32);

impl Noise {
    /// The next one, -1..1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX) * 2.0 - 1.0
    }

    /// The next one, 0..1.
    fn part(&mut self) -> f64 {
        self.next().abs()
    }
}

/// A bell struck at `at`, its partials dying away one after another.
fn bell(out: &mut Vec<Voice>, at: f64, pitch: f64, gain: f64) {
    for (times, loud, length) in [(1.0, 1.0, 1.3), (2.01, 0.5, 0.8), (3.03, 0.25, 0.5), (4.2, 0.12, 0.3)] {
        out.push(voice(Wave::Sine, (at, length), (pitch * times, pitch * times), gain * loud, (0.004, 5.0)));
    }
}

/// The voices of the sound `name`.
fn voices(name: &str) -> Option<Vec<Voice>> {
    use Wave::{Band, Low, Sine, Square};
    let mut out = Vec::new();
    let mut any = Noise(0x2545_F491);
    match name {
        "applause" => {
            for n in 0..150 {
                let at = f64::from(n) / 150.0 * 1.9 + any.part() * 0.05;
                let pitch = 900.0 + 1500.0 * any.part();
                // More people join in, then they leave off.
                let gain = (at / 2.0 * std::f64::consts::PI).sin().max(0.1) * (0.5 + 0.5 * any.part());
                out.push(voice(Band, (at, 0.05), (pitch, pitch * 0.8), gain, (0.05, 5.0)));
            }
        }
        "arrow" => {
            out.push(voice(Band, (0.0, 0.28), (3200.0, 900.0), 0.7, (0.7, 1.0)));
            out.push(voice(Sine, (0.27, 0.3), (240.0, 90.0), 1.0, (0.01, 5.0)));
            out.push(voice(Low, (0.27, 0.06), (2500.0, 600.0), 0.8, (0.02, 4.0)));
        }
        "breeze" => {
            out.push(voice(Low, (0.0, 1.8), (300.0, 900.0), 1.0, (0.5, 0.0)));
            out.push(voice(Band, (0.3, 1.4), (700.0, 1300.0), 0.4, (0.6, 0.0)));
        }
        "camera" => {
            for (at, pitch) in [(0.0, 3600.0), (0.1, 2400.0)] {
                out.push(voice(Band, (at, 0.045), (pitch, pitch * 0.6), 1.0, (0.02, 5.0)));
                out.push(voice(Sine, (at, 0.03), (420.0, 200.0), 0.5, (0.02, 4.0)));
            }
        }
        "cashRegister" => {
            out.push(voice(Band, (0.0, 0.05), (2500.0, 1500.0), 0.8, (0.02, 4.0)));
            out.push(voice(Low, (0.08, 0.12), (600.0, 300.0), 0.7, (0.05, 3.0)));
            bell(&mut out, 0.2, 2093.0, 0.8);
            bell(&mut out, 0.3, 2637.0, 0.7);
        }
        "chime" => {
            for (n, pitch) in [1568.0, 1319.0, 1047.0, 2093.0].into_iter().enumerate() {
                bell(&mut out, n as f64 * 0.16, pitch, 0.7);
            }
        }
        "click" => {
            out.push(voice(Band, (0.0, 0.03), (2800.0, 1600.0), 1.0, (0.02, 5.0)));
            out.push(voice(Sine, (0.0, 0.05), (900.0, 500.0), 0.6, (0.02, 6.0)));
        }
        "drumRoll" => {
            for n in 0..34 {
                let gain = 0.25 + 0.5 * f64::from(n) / 34.0;
                out.push(voice(Band, (f64::from(n) * 0.04, 0.07), (1500.0, 900.0), gain, (0.03, 4.0)));
                out.push(voice(Sine, (f64::from(n) * 0.04, 0.06), (200.0, 160.0), gain * 0.6, (0.03, 4.0)));
            }
            out.push(voice(Band, (1.4, 0.5), (2200.0, 900.0), 1.0, (0.005, 6.0)));
            out.push(voice(Sine, (1.4, 0.4), (170.0, 110.0), 1.0, (0.005, 5.0)));
        }
        "explosion" => {
            out.push(voice(Low, (0.0, 1.7), (1800.0, 70.0), 1.0, (0.005, 3.5)));
            out.push(voice(Sine, (0.0, 0.9), (95.0, 32.0), 0.9, (0.005, 3.0)));
        }
        "hammer" => {
            for (n, gain) in [0.8, 0.9, 1.0].into_iter().enumerate() {
                let at = n as f64 * 0.3;
                out.push(voice(Sine, (at, 0.12), (240.0, 120.0), gain, (0.01, 5.0)));
                out.push(voice(Sine, (at, 0.2), (1870.0, 1850.0), gain * 0.35, (0.005, 6.0)));
                out.push(voice(Band, (at, 0.03), (2600.0, 1800.0), gain * 0.7, (0.02, 4.0)));
            }
        }
        "laser" => {
            out.push(voice(Square, (0.0, 0.35), (2600.0, 180.0), 0.5, (0.01, 2.0)));
            out.push(voice(Sine, (0.0, 0.4), (3200.0, 220.0), 0.7, (0.01, 2.0)));
        }
        "push" => {
            out.push(voice(Low, (0.0, 0.6), (180.0, 700.0), 1.0, (0.6, 0.0)));
            out.push(voice(Sine, (0.52, 0.12), (150.0, 80.0), 0.7, (0.02, 4.0)));
        }
        "suction" => {
            out.push(voice(Band, (0.0, 0.55), (350.0, 2800.0), 1.0, (0.85, 0.0)));
            out.push(voice(Sine, (0.45, 0.12), (300.0, 900.0), 0.6, (0.3, 2.0)));
        }
        "typewriter" => {
            for at in [0.0, 0.13, 0.22, 0.38, 0.49, 0.62] {
                let pitch = 2300.0 + 700.0 * any.part();
                out.push(voice(Band, (at, 0.035), (pitch, pitch * 0.6), 0.9, (0.02, 4.0)));
                out.push(voice(Low, (at + 0.02, 0.04), (700.0, 300.0), 0.8, (0.05, 4.0)));
            }
            bell(&mut out, 0.8, 2349.0, 0.6);
        }
        "voltage" => {
            let mut at = 0.0;
            while at < 0.8 {
                let length = 0.02 + 0.05 * any.part();
                let gain = 0.3 + 0.7 * any.part();
                out.push(voice(Square, (at, length), (110.0, 125.0), gain * 0.5, (0.05, 0.0)));
                out.push(voice(Band, (at, length), (3800.0, 2600.0), gain, (0.05, 1.0)));
                at += length + 0.02 * any.part();
            }
        }
        "whoosh" => {
            out.push(voice(Band, (0.0, 0.4), (300.0, 2200.0), 1.0, (0.9, 0.0)));
            out.push(voice(Band, (0.36, 0.4), (2200.0, 350.0), 1.0, (0.1, 1.5)));
        }
        _ => return None,
    }
    Some(out)
}

/// The sound `name` of [`SOUNDS`] as a WAV file.
pub fn wav(name: &str) -> Option<Vec<u8>> {
    let voices = voices(name)?;
    let rate = f64::from(RATE);
    let length = voices.iter().map(|v| v.at + v.length).fold(0.0, f64::max);
    let mut sum = vec![0.0_f64; (length * rate).ceil() as usize];
    let mut noise = Noise(0x9E37_79B9);
    for v in &voices {
        let count = (v.length * rate) as usize;
        let mut turned = 0.0_f64;
        // A filter's two halves: what it lets through below its pitch, and around it.
        let (mut low, mut band) = (0.0_f64, 0.0_f64);
        for (n, out) in sum.iter_mut().skip((v.at * rate) as usize).take(count).enumerate() {
            let t = n as f64 / count as f64;
            let pitch = v.from * (v.to / v.from).powf(t);
            turned = (turned + pitch / rate).fract();
            let raw = match v.wave {
                Wave::Sine => (turned * TAU).sin(),
                Wave::Square if turned < 0.5 => 0.5,
                Wave::Square => -0.5,
                Wave::Low | Wave::Band => {
                    let cut = 2.0 * (std::f64::consts::PI * pitch.min(rate / 7.0) / rate).sin();
                    low += cut * band;
                    band += cut * (noise.next() - low - 0.7 * band);
                    if matches!(v.wave, Wave::Low) { low } else { band }
                }
            };
            let rise = (t / v.attack.max(1e-3)).min(1.0);
            let after = ((t - v.attack) / (1.0 - v.attack)).clamp(0.0, 1.0);
            *out += raw * v.gain * rise * (-v.fade * after).exp() * (1.0 - after);
        }
    }
    let peak = sum.iter().fold(1e-9_f64, |peak, s| peak.max(s.abs()));
    let samples = sum.iter().map(|s| (s / peak * 0.7 * 32_767.0).round() as i16);
    let bytes = sum.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    // PCM, one channel.
    out.extend_from_slice(&[1, 0, 1, 0]);
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&[2, 0, 16, 0]);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&bytes.to_le_bytes());
    samples.for_each(|s| out.extend_from_slice(&s.to_le_bytes()));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_a_short_wav_of_its_own() {
        let made: Vec<Vec<u8>> = SOUNDS.iter().map(|name| wav(name).unwrap_or_else(|| panic!("{name} is not made"))).collect();
        for (name, bytes) in SOUNDS.iter().zip(&made) {
            let info = kition_slide_media::probe(&bytes.clone().into()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(info.audio.as_ref().is_some_and(|audio| audio.decodable), "{name} plays");
            assert!((30..=2500).contains(&info.duration_ms), "{name} is {} ms long", info.duration_ms);
            assert_eq!(wav(name).as_ref(), Some(bytes), "{name} is the same each time");
            let samples: Vec<i32> = bytes[44..].as_chunks::<2>().0.iter().map(|s| i32::from(i16::from_le_bytes(*s)).abs()).collect();
            let loudest = samples.iter().max().copied().unwrap_or_default();
            assert!((20_000..30_000).contains(&loudest), "{name} is loud enough: {loudest}");
            // It does not break off.
            assert!(samples.iter().rev().take(20).all(|s| *s < 2_000), "{name} dies away");
        }
        for (n, one) in made.iter().enumerate() {
            assert!(made[..n].iter().all(|other| other != one), "{} is another sound's", SOUNDS[n]);
        }
        assert!(wav("silence").is_none());
    }
}
