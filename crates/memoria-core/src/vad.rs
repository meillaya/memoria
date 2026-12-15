//! Energy VAD with pre-roll/tail and a capped adaptive threshold.
//!
//! Ported from the verified prototype behaviour: on a noisy floor the threshold
//! adapts to `noise_floor + margin_db`, capped at `threshold_dbfs + max_boost_db`
//! so continuous quiet speech does not raise its own floor above the signal.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

use crate::config::VadConfig;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VadInfo {
    pub speech_detected: bool,
    pub reason: Option<String>,
    pub frame_ms: u32,
    pub threshold_dbfs: f32,
    pub noise_floor_dbfs: Option<f32>,
    pub peak_dbfs: Option<f32>,
    pub speech_ms: u32,
    pub audio_ms: u32,
    pub trimmed_ms: u32,
    pub start_ms: u32,
    pub end_ms: u32,
}

/// RMS level in dBFS for normalized float samples (`±1.0` full scale).
pub fn rms_dbfs(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -120.0;
    }
    let sum: f64 = samples.iter().map(|&v| (v as f64) * (v as f64)).sum();
    let rms = (sum / samples.len() as f64).sqrt();
    if rms > 0.0 {
        (20.0 * rms.log10()) as f32
    } else {
        -120.0
    }
}

/// Trim leading/trailing silence. Returns the trimmed samples and diagnostics.
pub fn trim(samples: &[f32], rate: u32, cfg: &VadConfig) -> (Vec<f32>, VadInfo) {
    let frame_ms = cfg.frame_ms.max(5);
    let frame = ((rate as u64 * frame_ms as u64) / 1000).max(1) as usize;
    let n_frames = samples.len() / frame;
    let mut info = VadInfo {
        speech_detected: false,
        reason: None,
        frame_ms,
        threshold_dbfs: cfg.threshold_dbfs,
        noise_floor_dbfs: None,
        peak_dbfs: None,
        speech_ms: 0,
        audio_ms: if rate > 0 {
            (samples.len() as u64 * 1000 / rate as u64) as u32
        } else {
            0
        },
        trimmed_ms: 0,
        start_ms: 0,
        end_ms: 0,
    };
    if n_frames == 0 {
        info.reason = Some("audio_too_short".into());
        return (Vec::new(), info);
    }

    let dbs: Vec<f32> = (0..n_frames)
        .map(|i| rms_dbfs(&samples[i * frame..(i + 1) * frame]))
        .collect();
    let peak = dbs.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    info.peak_dbfs = Some(peak);
    let mut sorted = dbs.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let floor = sorted[(n_frames / 10).saturating_sub(1)];
    info.noise_floor_dbfs = Some(floor);

    let abs_floor = cfg.threshold_dbfs;
    let threshold = if floor >= -50.0 {
        // Noisy room: adapt to the floor, capped above the absolute floor.
        abs_floor.max((floor + cfg.margin_db).min(abs_floor + cfg.max_boost_db))
    } else {
        abs_floor
    };
    let threshold = threshold.min(-20.0);
    info.threshold_dbfs = threshold;

    let active: Vec<usize> = dbs
        .iter()
        .enumerate()
        .filter(|(_, db)| **db > threshold)
        .map(|(i, _)| i)
        .collect();
    if active.is_empty() {
        info.reason = Some("no_speech".into());
        return (Vec::new(), info);
    }

    let pre = (rate as u64 * cfg.pre_roll_ms as u64 / 1000) as usize;
    let tail = (rate as u64 * cfg.tail_ms as u64 / 1000) as usize;
    let min_utt = (rate as u64 * cfg.min_utterance_ms as u64 / 1000) as usize;
    let start = (active[0] * frame).saturating_sub(pre);
    let end = ((active[active.len() - 1] + 1) * frame + tail).min(samples.len());
    info.speech_ms = (active.len() as u64 * frame as u64 * 1000 / rate as u64) as u32;
    info.trimmed_ms = ((end - start) as u64 * 1000 / rate as u64) as u32;
    info.start_ms = (start as u64 * 1000 / rate as u64) as u32;
    info.end_ms = (end as u64 * 1000 / rate as u64) as u32;
    if end - start < min_utt {
        info.reason = Some("below_min_duration".into());
        return (Vec::new(), info);
    }
    info.speech_detected = true;
    (samples[start..end].to_vec(), info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rms_dbfs_level: f32, seconds: f32, rate: u32, freq: f32) -> Vec<f32> {
        let rms = 10f32.powf(rms_dbfs_level / 20.0);
        let amp = rms * std::f32::consts::SQRT_2;
        let n = (rate as f32 * seconds) as usize;
        (0..n)
            .map(|i| amp * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    fn noise(rms_dbfs_level: f32, seconds: f32, rate: u32) -> Vec<f32> {
        let rms = 10f32.powf(rms_dbfs_level / 20.0);
        let sigma = rms;
        let n = (rate as f32 * seconds) as usize;
        let mut state: u64 = 0x9E3779B97F4A7C15;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            // deterministic gaussian-ish noise: sum of uniforms
            let mut s = 0.0f32;
            for _ in 0..6 {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let u = ((state >> 11) as f32) / ((1u64 << 53) as f32);
                s += u - 0.5;
            }
            out.push(s * sigma * 2.0);
        }
        out
    }

    #[test]
    fn silence_is_rejected() {
        let cfg = VadConfig {
            threshold_dbfs: -45.0,
            pre_roll_ms: 100,
            tail_ms: 100,
            min_utterance_ms: 100,
            ..VadConfig::default()
        };
        let samples = vec![0.0f32; 16000];
        let (trimmed, info) = trim(&samples, 16000, &cfg);
        assert!(!info.speech_detected);
        assert_eq!(info.reason.as_deref(), Some("no_speech"));
        assert!(trimmed.is_empty());
    }

    #[test]
    fn quiet_continuous_tone_is_detected() {
        // Reviewer repro: -33.3 dBFS continuous tone must not raise its own threshold.
        let cfg = VadConfig {
            threshold_dbfs: -45.0,
            pre_roll_ms: 100,
            tail_ms: 100,
            min_utterance_ms: 100,
            ..VadConfig::default()
        };
        let samples = tone(-33.3, 1.0, 16000, 300.0);
        let (trimmed, info) = trim(&samples, 16000, &cfg);
        assert!(info.speech_detected, "{info:?}");
        assert!(!trimmed.is_empty());
        assert!(
            info.threshold_dbfs <= -30.0,
            "threshold {} should not chase the signal",
            info.threshold_dbfs
        );
    }

    #[test]
    fn steady_noise_is_rejected() {
        let cfg = VadConfig {
            threshold_dbfs: -45.0,
            pre_roll_ms: 100,
            tail_ms: 100,
            min_utterance_ms: 100,
            ..VadConfig::default()
        };
        let samples = noise(-40.0, 1.0, 16000);
        let (_, info) = trim(&samples, 16000, &cfg);
        assert!(!info.speech_detected, "{info:?}");
    }

    #[test]
    fn speech_burst_is_trimmed_with_preroll_tail() {
        let cfg = VadConfig {
            threshold_dbfs: -45.0,
            pre_roll_ms: 100,
            tail_ms: 100,
            min_utterance_ms: 200,
            ..VadConfig::default()
        };
        let mut samples = vec![0.0f32; 24000];
        let burst = tone(-20.0, 1.0, 16000, 440.0);
        samples[4000..4000 + burst.len()].copy_from_slice(&burst);
        let (trimmed, info) = trim(&samples, 16000, &cfg);
        assert!(info.speech_detected);
        assert!(info.speech_ms >= 900);
        assert!(
            (trimmed.len() as f32 - (1.0 + 0.2) * 16000.0).abs() < 400.0,
            "trimmed {} samples",
            trimmed.len()
        );
        assert!(info.start_ms >= 100 && info.start_ms <= 300);
    }

    #[test]
    fn short_blip_is_below_min_duration() {
        let cfg = VadConfig {
            threshold_dbfs: -45.0,
            pre_roll_ms: 0,
            tail_ms: 0,
            min_utterance_ms: 300,
            ..VadConfig::default()
        };
        let blip = tone(-20.0, 0.05, 16000, 440.0);
        let (trimmed, info) = trim(&blip, 16000, &cfg);
        assert!(!info.speech_detected);
        assert_eq!(info.reason.as_deref(), Some("below_min_duration"));
        assert!(trimmed.is_empty());
    }

    proptest::proptest! {
        #[test]
        fn trim_never_panics_on_arbitrary_audio(len in 0usize..8000, seed in 0u64..=u64::MAX) {
            let mut state = seed | 1;
            let samples: Vec<f32> = (0..len)
                .map(|_| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    (((state >> 40) as f32 / 16777216.0) - 0.5) * 0.8
                })
                .collect();
            let cfg = VadConfig::default();
            let (trimmed, info) = trim(&samples, 16_000, &cfg);
            proptest::prop_assert!(trimmed.len() <= samples.len());
            if !info.speech_detected {
                proptest::prop_assert!(trimmed.is_empty());
            }
        }
    }

    #[test]
    fn empty_audio_reports_too_short() {
        let cfg = VadConfig::default();
        let (_, info) = trim(&[], 16000, &cfg);
        assert_eq!(info.reason.as_deref(), Some("audio_too_short"));
    }
}
