use std::f64::consts::PI;
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

struct SoundBank {
    open_wav: Vec<u8>,
    hover_wav: Vec<u8>,
    select_wav: Vec<u8>,
}

static SOUND_BANK: OnceLock<SoundBank> = OnceLock::new();

fn bank() -> &'static SoundBank {
    SOUND_BANK.get_or_init(|| SoundBank {
        open_wav: build_sweep_wav(480.0, 760.0, 38, 0.16),
        hover_wav: build_sweep_wav(940.0, 940.0, 14, 0.09),
        select_wav: build_two_tone_wav(660.0, 22, 990.0, 38, 0.15),
    })
}

pub fn play_open(enabled: bool) {
    play(enabled, &bank().open_wav);
}

pub fn play_hover(enabled: bool) {
    play(enabled, &bank().hover_wav);
}

pub fn play_select(enabled: bool) {
    play(enabled, &bank().select_wav);
}

fn play(enabled: bool, wav: &[u8]) {
    if !enabled || wav.is_empty() {
        return;
    }
    unsafe {
        let _ = PlaySoundW(
            PCWSTR::from_raw(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

fn build_sweep_wav(f_start: f64, f_end: f64, duration_ms: usize, amplitude: f64) -> Vec<u8> {
    const SAMPLE_RATE: usize = 22050;
    let samples = (SAMPLE_RATE * duration_ms) / 1000;
    let mut pcm = Vec::with_capacity(samples);
    let mut phase = 0.0;
    for i in 0..samples {
        let t = i as f64 / samples as f64;
        let freq = f_start + (f_end - f_start) * t;
        phase += 2.0 * PI * freq / SAMPLE_RATE as f64;
        let env = (PI * t).sin();
        pcm.push((phase.sin() * env * amplitude * 32767.0) as i16);
    }
    wrap_pcm_wav(&pcm, SAMPLE_RATE as u32)
}

fn build_two_tone_wav(f1: f64, ms1: usize, f2: f64, ms2: usize, amplitude: f64) -> Vec<u8> {
    const SAMPLE_RATE: usize = 22050;
    let n1 = (SAMPLE_RATE * ms1) / 1000;
    let n2 = (SAMPLE_RATE * ms2) / 1000;
    let mut pcm = Vec::with_capacity(n1 + n2);

    let mut phase = 0.0;
    for i in 0..n1 {
        let t = i as f64 / n1 as f64;
        phase += 2.0 * PI * f1 / SAMPLE_RATE as f64;
        let env = (PI * t).sin();
        pcm.push((phase.sin() * env * amplitude * 32767.0) as i16);
    }

    phase = 0.0;
    for i in 0..n2 {
        let t = i as f64 / n2 as f64;
        phase += 2.0 * PI * f2 / SAMPLE_RATE as f64;
        let env = (PI * t).sin();
        pcm.push((phase.sin() * env * amplitude * 32767.0) as i16);
    }
    wrap_pcm_wav(&pcm, SAMPLE_RATE as u32)
}

fn wrap_pcm_wav(pcm: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (pcm.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // Mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in pcm {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    buf
}
