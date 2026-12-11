#![cfg_attr(not(has_audio), allow(dead_code))]
//! Procedurally generated sound effects. WAVs are synthesised in memory and
//! decoded by macroquad only after the first user gesture.

#[cfg(has_audio)]
use macroquad::audio::{load_sound_from_bytes, play_sound, set_sound_volume, PlaySoundParams, Sound};
#[cfg(has_audio)]
use std::sync::{Arc, Mutex};

const RATE: u32 = 22050;

#[derive(Clone, Copy)]
pub enum Sfx {
    Crash,
    Chime,
    Horn,
    Thunder,
    Click,
    Lose,
    Win,
}

#[cfg(has_audio)]
struct Bank {
    crash: Sound,
    chime: Sound,
    horn: Sound,
    thunder: Sound,
    click: Sound,
    lose: Sound,
    win: Sound,
    rain: Sound,
}

pub struct Audio {
    pub muted: bool,
    started: bool,
    #[cfg(has_audio)]
    bank: Arc<Mutex<Option<Bank>>>,
    #[cfg(has_audio)]
    rain_playing: bool,
}

impl Audio {
    pub fn new(muted: bool) -> Self {
        Audio {
            muted,
            started: false,
            #[cfg(has_audio)]
            bank: Arc::new(Mutex::new(None)),
            #[cfg(has_audio)]
            rain_playing: false,
        }
    }

    /// Call from a user gesture; decodes the sounds in the background.
    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        #[cfg(has_audio)]
        {
            let slot = self.bank.clone();
            macroquad::experimental::coroutines::start_coroutine(async move {
                async fn ld(data: Vec<u8>) -> Option<Sound> {
                    load_sound_from_bytes(&data).await.ok()
                }
                let bank = Bank {
                    crash: ld(wav(&synth_crash())).await?,
                    chime: ld(wav(&synth_chime())).await?,
                    horn: ld(wav(&synth_horn())).await?,
                    thunder: ld(wav(&synth_thunder())).await?,
                    click: ld(wav(&synth_click())).await?,
                    lose: ld(wav(&synth_lose())).await?,
                    win: ld(wav(&synth_win())).await?,
                    rain: ld(wav(&synth_rain())).await?,
                };
                if let Ok(mut s) = slot.lock() {
                    *s = Some(bank);
                }
                Some(())
            });
        }
    }

    pub fn set_muted(&mut self, m: bool) {
        self.muted = m;
    }

    /// Keep the ambient rain loop in sync with mute state.
    pub fn update(&mut self, rain_level: f32) {
        #[cfg(has_audio)]
        {
            let Ok(bank) = self.bank.lock() else { return };
            if let Some(b) = bank.as_ref() {
                let vol = if self.muted { 0.0 } else { 0.10 + 0.22 * rain_level };
                if !self.rain_playing {
                    play_sound(&b.rain, PlaySoundParams { looped: true, volume: vol });
                    self.rain_playing = true;
                } else {
                    set_sound_volume(&b.rain, vol);
                }
            }
        }
        #[cfg(not(has_audio))]
        let _ = rain_level;
    }

    pub fn play(&self, sfx: Sfx) {
        if self.muted {
            return;
        }
        #[cfg(has_audio)]
        {
            let Ok(bank) = self.bank.lock() else { return };
            if let Some(b) = bank.as_ref() {
                let (s, v) = match sfx {
                    Sfx::Crash => (&b.crash, 0.8),
                    Sfx::Chime => (&b.chime, 0.55),
                    Sfx::Horn => (&b.horn, 0.45),
                    Sfx::Thunder => (&b.thunder, 0.7),
                    Sfx::Click => (&b.click, 0.35),
                    Sfx::Lose => (&b.lose, 0.6),
                    Sfx::Win => (&b.win, 0.6),
                };
                play_sound(s, PlaySoundParams { looped: false, volume: v });
            }
        }
        #[cfg(not(has_audio))]
        let _ = sfx;
    }
}

// ---------------------------------------------------------------- synthesis

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn samples(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

fn t_of(i: usize) -> f32 {
    i as f32 / RATE as f32
}

use std::f32::consts::TAU;

fn synth_crash() -> Vec<f32> {
    let mut n = Noise(0x1234_5678);
    let mut lp = 0.0;
    (0..samples(0.9))
        .map(|i| {
            let t = t_of(i);
            let env = (-t * 5.0).exp();
            lp += (n.next() - lp) * (0.08 + 0.5 * (-t * 8.0).exp());
            let thump = (TAU * (70.0 - 30.0 * t) * t).sin() * (-t * 9.0).exp();
            let crack = if t < 0.05 { n.next() * (1.0 - t / 0.05) } else { 0.0 };
            (lp * 1.6 * env + thump * 0.8 + crack * 0.5).clamp(-1.0, 1.0)
        })
        .collect()
}

fn bell(freq: f32, secs: f32) -> Vec<f32> {
    (0..samples(secs))
        .map(|i| {
            let t = t_of(i);
            let a = (TAU * freq * t).sin() * (-t * 3.0).exp();
            let b = (TAU * freq * 2.76 * t).sin() * (-t * 6.0).exp() * 0.35;
            let c = (TAU * freq * 5.4 * t).sin() * (-t * 12.0).exp() * 0.15;
            let attack = (t / 0.004).min(1.0);
            (a + b + c) * 0.5 * attack
        })
        .collect()
}

fn mix_into(dst: &mut Vec<f32>, src: &[f32], offset: usize, gain: f32) {
    if dst.len() < offset + src.len() {
        dst.resize(offset + src.len(), 0.0);
    }
    for (i, s) in src.iter().enumerate() {
        dst[offset + i] += s * gain;
    }
}

fn synth_chime() -> Vec<f32> {
    let mut out = bell(784.0, 1.4);
    mix_into(&mut out, &bell(1175.0, 1.2), samples(0.14), 0.8);
    out
}

fn synth_win() -> Vec<f32> {
    let mut out = Vec::new();
    for (k, f) in [523.0, 659.0, 784.0, 1047.0].iter().enumerate() {
        mix_into(&mut out, &bell(*f, 1.3), samples(0.16 * k as f32), 0.7);
    }
    out
}

fn synth_horn() -> Vec<f32> {
    let secs = 1.1;
    (0..samples(secs))
        .map(|i| {
            let t = t_of(i);
            let env = (t / 0.12).min(1.0) * ((secs - t) / 0.35).clamp(0.0, 1.0);
            let f = 98.0 + 2.0 * (TAU * 5.0 * t).sin();
            let mut v = 0.0;
            for h in 1..7 {
                v += (TAU * f * h as f32 * t).sin() / (h as f32).powf(1.3);
            }
            v * 0.35 * env
        })
        .collect()
}

fn synth_lose() -> Vec<f32> {
    let secs = 1.6;
    (0..samples(secs))
        .map(|i| {
            let t = t_of(i);
            let env = (t / 0.1).min(1.0) * ((secs - t) / 0.5).clamp(0.0, 1.0);
            let f = 82.0 - 8.0 * t;
            let mut v = 0.0;
            for h in 1..6 {
                v += (TAU * f * h as f32 * t).sin() / h as f32;
            }
            v * 0.35 * env
        })
        .collect()
}

fn synth_thunder() -> Vec<f32> {
    let mut n = Noise(0xBEEF_1234);
    let mut lp = 0.0;
    let mut lp2 = 0.0;
    (0..samples(2.2))
        .map(|i| {
            let t = t_of(i);
            let env = (t / 0.05).min(1.0) * (-t * 1.6).exp() * (1.0 + 0.5 * (TAU * 3.0 * t).sin());
            lp += (n.next() - lp) * 0.03;
            lp2 += (lp - lp2) * 0.05;
            (lp2 * 9.0 * env).clamp(-1.0, 1.0)
        })
        .collect()
}

fn synth_click() -> Vec<f32> {
    (0..samples(0.06))
        .map(|i| {
            let t = t_of(i);
            (TAU * 1400.0 * t).sin() * (-t * 70.0).exp() * 0.6
        })
        .collect()
}

/// Seamless loop of soft rain and surf.
fn synth_rain() -> Vec<f32> {
    let len = samples(3.0);
    let mut n = Noise(0x0F0F_1357);
    let mut hp_prev = 0.0;
    let mut lp = 0.0;
    let mut surf = 0.0;
    let raw: Vec<f32> = (0..len + samples(0.5))
        .map(|i| {
            let t = t_of(i);
            let x = n.next();
            let hp = x - hp_prev * 0.6;
            hp_prev = x;
            lp += (hp - lp) * 0.35;
            surf += (x - surf) * 0.01;
            let swell = 0.6 + 0.4 * (TAU * t / 3.0).sin();
            lp * 0.25 + surf * 2.0 * swell
        })
        .collect();
    // Crossfade the tail into the head for a click-free loop.
    let fade = samples(0.5);
    (0..len)
        .map(|i| {
            if i < fade {
                let a = i as f32 / fade as f32;
                raw[i] * a + raw[len + i] * (1.0 - a)
            } else {
                raw[i]
            }
        })
        .collect()
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let x = (s.clamp(-1.0, 1.0) * 32000.0) as i16;
        v.extend_from_slice(&x.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wavs_are_well_formed() {
        for s in [synth_crash(), synth_chime(), synth_rain(), synth_horn(), synth_thunder()] {
            let w = wav(&s);
            assert_eq!(&w[0..4], b"RIFF");
            assert_eq!(w.len(), 44 + s.len() * 2);
            assert!(s.iter().all(|x| x.is_finite()));
        }
    }
}
