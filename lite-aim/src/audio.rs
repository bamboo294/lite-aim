use std::f32::consts::TAU;

use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams, Sound};

pub const SAMPLE_RATE: u32 = 44_100;

/// Encodes mono 16-bit PCM samples into an in-memory RIFF/WAVE byte buffer.
pub fn build_wav_bytes(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let file_size_minus_8 = 36 + data_bytes;
    let byte_rate = sample_rate * 2;
    let block_align: u16 = 2;
    let bits_per_sample: u16 = 16;

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&file_size_minus_8.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn synth_sweep(
    duration_secs: f32,
    start_freq: f32,
    end_freq: f32,
    volume: f32,
    decay: f32,
) -> Vec<i16> {
    let count = (SAMPLE_RATE as f32 * duration_secs) as usize;
    let attack_samples = (SAMPLE_RATE as f32 * 0.002).max(1.0);
    let mut phase = 0.0f32;
    let mut samples = Vec::with_capacity(count);

    for i in 0..count {
        let t = i as f32 / count.max(1) as f32;
        let freq = start_freq + (end_freq - start_freq) * t;
        phase += TAU * freq / SAMPLE_RATE as f32;

        let attack = (i as f32 / attack_samples).min(1.0);
        let env = attack * (-decay * t).exp();
        let val = (phase.sin() * env * volume).clamp(-1.0, 1.0);
        samples.push((val * i16::MAX as f32) as i16);
    }
    samples
}

fn synth_hit_wav() -> Vec<u8> {
    let samples = synth_sweep(0.045, 1150.0, 1480.0, 0.38, 6.5);
    build_wav_bytes(&samples, SAMPLE_RATE)
}

fn synth_miss_wav() -> Vec<u8> {
    let samples = synth_sweep(0.055, 190.0, 125.0, 0.16, 7.0);
    build_wav_bytes(&samples, SAMPLE_RATE)
}

fn synth_tick_wav() -> Vec<u8> {
    let samples = synth_sweep(0.022, 880.0, 920.0, 0.15, 8.5);
    build_wav_bytes(&samples, SAMPLE_RATE)
}

fn synth_round_end_wav() -> Vec<u8> {
    let mut samples = synth_sweep(0.11, 660.0, 660.0, 0.25, 4.0);
    samples.extend(synth_sweep(0.13, 880.0, 880.0, 0.28, 3.5));
    build_wav_bytes(&samples, SAMPLE_RATE)
}

pub struct AudioBank {
    hit: Option<Sound>,
    miss: Option<Sound>,
    tick: Option<Sound>,
    round_end: Option<Sound>,
}

impl AudioBank {
    /// Generates all procedural PCM sounds once in memory.
    /// Gracefully degrades to silent mode if audio initialization fails.
    pub async fn init() -> Self {
        let hit = load_sound_from_bytes(&synth_hit_wav()).await.ok();
        let miss = load_sound_from_bytes(&synth_miss_wav()).await.ok();
        let tick = load_sound_from_bytes(&synth_tick_wav()).await.ok();
        let round_end = load_sound_from_bytes(&synth_round_end_wav()).await.ok();

        Self {
            hit,
            miss,
            tick,
            round_end,
        }
    }

    pub fn play_hit(&self) {
        if let Some(sound) = &self.hit {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: 0.75,
                },
            );
        }
    }

    pub fn play_miss(&self) {
        if let Some(sound) = &self.miss {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: 0.45,
                },
            );
        }
    }

    pub fn play_tick(&self) {
        if let Some(sound) = &self.tick {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: 0.40,
                },
            );
        }
    }

    pub fn play_round_end(&self) {
        if let Some(sound) = &self.round_end {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: 0.65,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_and_payload_are_valid() {
        let wav = synth_hit_wav();
        assert!(wav.len() > 44);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");

        let riff_size = u32::from_le_bytes([wav[4], wav[5], wav[6], wav[7]]);
        let data_size = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]);
        assert_eq!(riff_size as usize, wav.len() - 8);
        assert_eq!(data_size as usize, wav.len() - 44);
    }

    #[test]
    fn all_procedural_cues_are_non_empty() {
        assert!(synth_hit_wav().len() > 1000);
        assert!(synth_miss_wav().len() > 1000);
        assert!(synth_tick_wav().len() > 500);
        assert!(synth_round_end_wav().len() > 5000);
    }
}
