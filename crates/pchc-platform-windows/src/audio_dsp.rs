use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use pchc_core::{AudioMicSampleResult, AudioTestMode};

struct RecordedClip {
    sample_rate: u32,
    channels: u16,
    samples: Vec<f32>,
}

static LAST_MIC_CLIP: OnceLock<Mutex<Option<RecordedClip>>> = OnceLock::new();

fn mic_clip_store() -> &'static Mutex<Option<RecordedClip>> {
    LAST_MIC_CLIP.get_or_init(|| Mutex::new(None))
}

pub fn play_audio_test_signal_blocking(mode: AudioTestMode) -> Result<String, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "No default audio output device found.".to_string())?;
    let device_name = device.name().unwrap_or_else(|_| "Default Output".to_string());
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Failed to query default output config: {e}"))?;

    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels().max(1) as usize;
    let config: cpal::StreamConfig = supported.into();

    let duration_secs = match mode {
        AudioTestMode::FrequencySweep => 2.4_f32,
        AudioTestMode::StereoBalance => 2.2_f32,
        _ => 1.5_f32,
    };
    let total_frames = (sample_rate as f32 * duration_secs) as usize;
    let frame_idx = Arc::new(Mutex::new(0usize));
    let frame_idx_cb = Arc::clone(&frame_idx);
    let mut phase = 0.0_f32;

    let stream = device
        .build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                let Ok(mut idx_guard) = frame_idx_cb.lock() else {
                    data.fill(0.0);
                    return;
                };
                for frame in data.chunks_mut(channels) {
                    let i = *idx_guard;
                    if i >= total_frames {
                        frame.fill(0.0);
                        continue;
                    }
                    let t = i as f32 / sample_rate as f32;
                    let env = fade_envelope(i, total_frames, (sample_rate / 40) as usize);

                    let freq = match mode {
                        AudioTestMode::FrequencySweep => {
                            let frac = t / duration_secs;
                            150.0 * (6000.0_f32 / 150.0).powf(frac)
                        }
                        AudioTestMode::LeftChannel => 523.25,
                        AudioTestMode::RightChannel => 659.25,
                        AudioTestMode::StereoBalance => 440.0,
                        AudioTestMode::PureTone1Khz => 1000.0,
                    };

                    phase += 2.0 * PI * freq / sample_rate as f32;
                    if phase > 2.0 * PI {
                        phase -= 2.0 * PI;
                    }
                    let sig = phase.sin() * 0.25 * env;

                    let (gain_l, gain_r) = match mode {
                        AudioTestMode::LeftChannel => (1.0_f32, 0.0_f32),
                        AudioTestMode::RightChannel => (0.0_f32, 1.0_f32),
                        AudioTestMode::StereoBalance => {
                            if t < duration_secs * 0.5 {
                                (1.0, 0.0)
                            } else {
                                (0.0, 1.0)
                            }
                        }
                        _ => (1.0, 1.0),
                    };

                    if channels >= 2 {
                        frame[0] = sig * gain_l;
                        frame[1] = sig * gain_r;
                        for extra in frame.iter_mut().skip(2) {
                            *extra = 0.0;
                        }
                    } else {
                        frame[0] = sig;
                    }
                    *idx_guard = i + 1;
                }
            },
            |err| tracing::warn!("Audio output stream error: {err}"),
            None,
        )
        .map_err(|e| format!("Failed to open WASAPI output stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Failed to start audio playback: {e}"))?;
    std::thread::sleep(Duration::from_secs_f32(duration_secs + 0.15));
    drop(stream);

    Ok(format!(
        "Played {:?} ({duration_secs:.1}s @ {sample_rate} Hz, {channels}ch) on {device_name}.",
        mode
    ))
}

pub fn record_and_analyze_mic_blocking(duration_ms: u64) -> Result<AudioMicSampleResult, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "No default microphone input device found.".to_string())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Failed to query default input config (check Windows Microphone privacy permission): {e}"))?;

    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels().max(1);
    let config: cpal::StreamConfig = supported.into();
    let clamped_ms = duration_ms.clamp(800, 5000);
    let max_samples = ((sample_rate as u64 * clamped_ms) / 1000) as usize * channels as usize;

    let captured = Arc::new(Mutex::new(Vec::<f32>::with_capacity(max_samples)));
    let cap_cb = Arc::clone(&captured);

    let stream = device
        .build_input_stream(
            &config,
            move |data: &[f32], _| {
                if let Ok(mut buf) = cap_cb.lock()
                    && buf.len() < max_samples
                {
                    let take = (max_samples - buf.len()).min(data.len());
                    buf.extend_from_slice(&data[..take]);
                }
            },
            |err| tracing::warn!("Audio input stream error: {err}"),
            None,
        )
        .map_err(|e| format!("Failed to open microphone input stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Failed to start microphone capture: {e}"))?;
    std::thread::sleep(Duration::from_millis(clamped_ms + 80));
    drop(stream);

    let samples = captured
        .lock()
        .map_err(|_| "Microphone capture lock poisoned".to_string())?
        .clone();

    let mut sum_sq = 0.0_f64;
    let mut peak = 0.0_f32;
    for &s in &samples {
        let abs = s.abs();
        if abs > peak {
            peak = abs;
        }
        sum_sq += f64::from(s) * f64::from(s);
    }
    let rms = if samples.is_empty() {
        0.0
    } else {
        (sum_sq / samples.len() as f64).sqrt() as f32
    };
    let clipping_detected = peak >= 0.99;

    if let Ok(mut store) = mic_clip_store().lock() {
        *store = Some(RecordedClip {
            sample_rate,
            channels,
            samples: samples.clone(),
        });
    }

    Ok(AudioMicSampleResult {
        duration_ms: clamped_ms,
        sample_rate_hz: sample_rate,
        channels,
        rms_level: rms,
        peak_level: peak,
        clipping_detected,
        playback_ready: !samples.is_empty(),
    })
}

pub fn replay_last_mic_sample_blocking() -> Result<(), String> {
    let clip = {
        let guard = mic_clip_store()
            .lock()
            .map_err(|_| "Mic buffer lock error".to_string())?;
        let Some(ref stored) = *guard else {
            return Err("No recorded microphone sample in RAM yet.".to_string());
        };
        RecordedClip {
            sample_rate: stored.sample_rate,
            channels: stored.channels,
            samples: stored.samples.clone(),
        }
    };

    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "No audio output device available for playback.".to_string())?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Failed to get output config: {e}"))?;
    let out_rate = supported.sample_rate().0;
    let out_ch = supported.channels().max(1) as usize;
    let config: cpal::StreamConfig = supported.into();

    let in_ch = clip.channels.max(1) as usize;
    let in_frames = clip.samples.len() / in_ch;
    if in_frames == 0 {
        return Err("Recorded clip is empty.".to_string());
    }
    let dur_secs = in_frames as f32 / clip.sample_rate.max(1) as f32;
    let out_total_frames = (out_rate as f32 * dur_secs) as usize;
    let cursor = Arc::new(Mutex::new(0usize));
    let cursor_cb = Arc::clone(&cursor);

    let stream = device
        .build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                let Ok(mut pos) = cursor_cb.lock() else {
                    data.fill(0.0);
                    return;
                };
                for frame in data.chunks_mut(out_ch) {
                    let f = *pos;
                    if f >= out_total_frames {
                        frame.fill(0.0);
                        continue;
                    }
                    let src_f = ((f as u64 * u64::from(clip.sample_rate)) / u64::from(out_rate))
                        as usize;
                    let src_f = src_f.min(in_frames - 1);
                    let mono_sample = clip.samples[src_f * in_ch];
                    for slot in frame.iter_mut() {
                        *slot = mono_sample;
                    }
                    *pos = f + 1;
                }
            },
            |err| tracing::warn!("Mic replay stream error: {err}"),
            None,
        )
        .map_err(|e| format!("Failed to build replay stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Failed to play recorded sample: {e}"))?;
    std::thread::sleep(Duration::from_secs_f32(dur_secs + 0.15));
    Ok(())
}

fn fade_envelope(idx: usize, total: usize, ramp: usize) -> f32 {
    if ramp == 0 {
        return 1.0;
    }
    if idx < ramp {
        idx as f32 / ramp as f32
    } else if idx + ramp > total {
        ((total - idx) as f32 / ramp as f32).max(0.0)
    } else {
        1.0
    }
}
