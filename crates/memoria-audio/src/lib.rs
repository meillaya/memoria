//! Audio capture for Memoria.
//!
//! Linux: records from PipeWire through `pw-record` (16 kHz mono s16le raw on
//! stdout), which handles device selection and format conversion in PipeWire
//! itself. macOS: CoreAudio through `cpal` (implemented in `macos.rs`).
//!
//! Capture is in-memory only; no audio file is written unless a caller asks.
#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
use std::io::Read;
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
#[cfg(target_os = "linux")]
use std::thread::JoinHandle;

use memoria_core::error::{MemoriaError, Result};

#[cfg(target_os = "macos")]
mod macos;

pub const TARGET_RATE: u32 = 16_000;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SourceInfo {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub is_monitor: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct CaptureResult {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub duration_ms: u32,
}

/// A running capture. Holding it keeps the recorder alive; `stop` returns the
/// captured mono 16 kHz samples.
pub struct Capture {
    #[cfg(target_os = "linux")]
    child: Option<Child>,
    #[cfg(target_os = "linux")]
    stdout_thread: Option<JoinHandle<Vec<f32>>>,
    #[cfg(target_os = "linux")]
    stderr: Arc<Mutex<String>>,
    #[cfg(target_os = "linux")]
    stderr_thread: Option<JoinHandle<()>>,
    sample_rate: u32,
    level: Arc<AtomicU32>,
    #[cfg(target_os = "macos")]
    mac: Option<macos::MacCapture>,
}

impl Capture {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            child: None,
            #[cfg(target_os = "linux")]
            stdout_thread: None,
            #[cfg(target_os = "linux")]
            stderr: Arc::new(Mutex::new(String::new())),
            #[cfg(target_os = "linux")]
            stderr_thread: None,
            sample_rate: TARGET_RATE,
            level: Arc::new(AtomicU32::new((-120.0f32).to_bits())),
            #[cfg(target_os = "macos")]
            mac: None,
        }
    }

    /// Shared input level in dBFS, updated by the capture reader while recording.
    pub fn level_handle(&self) -> Arc<AtomicU32> {
        self.level.clone()
    }

    /// Current smoothed input level in dBFS.
    pub fn level_dbfs(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn is_recording(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.mac.is_some()
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.child.is_some()
        }
    }

    /// Start recording. `source` is a PipeWire node name ("default"/None for the
    /// default source). Returns an error if the recorder exits immediately
    /// (e.g. no microphone, bad source name) — with the recorder's stderr.
    pub fn start(&mut self, source: Option<&str>) -> Result<()> {
        #[cfg(target_os = "linux")]
        if self.child.is_some() {
            return Err(MemoriaError::Audio("capture already running".into()));
        }
        #[cfg(target_os = "macos")]
        if self.mac.is_some() {
            return Err(MemoriaError::Audio("capture already running".into()));
        }
        #[cfg(target_os = "linux")]
        {
            self.start_pipewire(source)
        }
        #[cfg(target_os = "macos")]
        {
            self.level.store((-120.0f32).to_bits(), Ordering::Relaxed);
            let cap = macos::MacCapture::start(source, self.level.clone())?;
            self.mac = Some(cap);
            self.sample_rate = TARGET_RATE;
            Ok(())
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = source;
            Err(MemoriaError::Audio("unsupported platform".into()))
        }
    }

    #[cfg(target_os = "linux")]
    fn start_pipewire(&mut self, source: Option<&str>) -> Result<()> {
        let mut cmd = Command::new("pw-record");
        cmd.args([
            "--rate",
            "16000",
            "--channels",
            "1",
            "--format",
            "s16",
            "--raw",
            "-",
        ]);
        if let Some(src) = source {
            let src = src.trim();
            if !src.is_empty() && src != "default" {
                // `pw-record --target` resolves a *name* unreliably (it silently
                // falls back to the default source on this PipeWire build); pass
                // the numeric node id instead, resolved via pw-dump.
                let target = Self::resolve_target(src)?;
                cmd.arg("--target").arg(target);
            }
        }
        cmd.arg("--media-category").arg("Capture");
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| MemoriaError::Audio(format!("cannot start pw-record: {e}")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| MemoriaError::Audio("pw-record has no stdout".into()))?;
        let stderr_pipe = child.stderr.take();
        let stderr = Arc::new(Mutex::new(String::new()));
        let stderr_clone = stderr.clone();
        let stderr_thread = stderr_pipe.map(|mut pipe| {
            std::thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let mut text = String::new();
                loop {
                    match pipe.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            text.push_str(&String::from_utf8_lossy(&buf[..n]));
                            if text.len() > 16_384 {
                                text.drain(..8192);
                            }
                        }
                    }
                }
                if let Ok(mut slot) = stderr_clone.lock() {
                    *slot = text;
                }
            })
        });
        self.level.store((-120.0f32).to_bits(), Ordering::Relaxed);
        let level = self.level.clone();
        let out_thread = std::thread::spawn(move || {
            let mut samples: Vec<f32> = Vec::with_capacity(16_000 * 4);
            let mut reader = std::io::BufReader::with_capacity(32_768, stdout);
            let mut buf = [0u8; 8192];
            let mut acc: f32 = 0.0;
            let mut count: u32 = 0;
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        for chunk in buf[..n].as_chunks::<2>().0 {
                            let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0;
                            samples.push(s);
                            acc += s * s;
                            count += 1;
                            // ~32 ms windows at 16 kHz feed the HUD level meter.
                            if count >= 512 {
                                let rms = (acc / count as f32).sqrt();
                                let db = if rms > 0.0 {
                                    20.0 * rms.log10()
                                } else {
                                    -120.0
                                };
                                level.store(db.clamp(-120.0, 0.0).to_bits(), Ordering::Relaxed);
                                acc = 0.0;
                                count = 0;
                            }
                        }
                    }
                }
            }
            samples
        });

        // Give the recorder a moment to fail fast (no default source, bad target).
        std::thread::sleep(std::time::Duration::from_millis(120));
        if let Ok(Some(status)) = child.try_wait() {
            let _ = out_thread.join();
            if let Some(t) = stderr_thread {
                let _ = t.join();
            }
            let msg = stderr
                .lock()
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            return Err(MemoriaError::Audio(format!(
                "pw-record exited immediately ({status}){}",
                if msg.is_empty() {
                    String::new()
                } else {
                    format!(": {msg}")
                }
            )));
        }
        self.child = Some(child);
        self.stdout_thread = Some(out_thread);
        self.stderr_thread = stderr_thread;
        self.stderr = stderr;
        self.sample_rate = TARGET_RATE;
        Ok(())
    }

    /// Resolve a PipeWire source name (or numeric id) to a node id.
    #[cfg(target_os = "linux")]
    fn resolve_target(source: &str) -> Result<String> {
        if source.chars().all(|c| c.is_ascii_digit()) && !source.is_empty() {
            return Ok(source.to_string());
        }
        let sources = list_sources();
        for s in &sources {
            if s.name == source || s.description == source {
                return Ok(s.id.to_string());
            }
        }
        let names: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
        Err(MemoriaError::Audio(format!(
            "capture source {source:?} not found{}",
            if names.is_empty() {
                String::new()
            } else {
                format!("; available: {}", names.join(", "))
            }
        )))
    }

    /// Stop recording and return the captured PCM. Never fails for a normal
    /// stop; returns empty samples when nothing was captured.
    pub fn stop(&mut self) -> Result<CaptureResult> {
        #[cfg(target_os = "macos")]
        {
            let Some(cap) = self.mac.take() else {
                return Err(MemoriaError::Audio("capture is not running".into()));
            };
            let (samples, sample_rate) = cap.stop()?;
            let duration_ms = (samples.len() as u64 * 1000 / sample_rate.max(1) as u64) as u32;
            Ok(CaptureResult {
                samples,
                sample_rate,
                duration_ms,
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let Some(mut child) = self.child.take() else {
                return Err(MemoriaError::Audio("capture is not running".into()));
            };
            let _ = child.kill();
            let _ = child.wait();
            let samples = self
                .stdout_thread
                .take()
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            if let Some(t) = self.stderr_thread.take() {
                let _ = t.join();
            }
            let duration_ms = (samples.len() as u64 * 1000 / self.sample_rate as u64) as u32;
            Ok(CaptureResult {
                samples,
                sample_rate: self.sample_rate,
                duration_ms,
            })
        }
    }
}

impl Default for Capture {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        #[cfg(not(target_os = "macos"))]
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Linear resampler for non-16 kHz inputs (macOS devices that refuse 16 kHz).
pub fn resample_linear(samples: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if src_rate == dst_rate || samples.is_empty() || src_rate == 0 || dst_rate == 0 {
        return samples.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((samples.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = samples.get(idx).copied().unwrap_or(0.0);
        let b = samples.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

/// List PipeWire/Pulse sources (Linux). Reads `pactl list sources` (PipeWire's
/// Pulse compatibility layer knows monitor sources reliably; pw-dump does not
/// list null-sink monitors). Falls back to `pw-dump` when pactl is unavailable.
pub fn list_sources() -> Vec<SourceInfo> {
    #[cfg(target_os = "linux")]
    {
        let mut out = list_sources_pactl();
        if out.is_empty() {
            out = list_sources_pw_dump();
        }
        out.sort_by_key(|s| (s.is_monitor, s.name.clone()));
        out
    }
    #[cfg(target_os = "macos")]
    {
        macos::list_sources()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Vec::new()
    }
}

#[cfg(target_os = "linux")]
fn list_sources_pactl() -> Vec<SourceInfo> {
    let output = Command::new("pactl")
        .args(["list", "sources"])
        .env("LC_ALL", "C")
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut out: Vec<SourceInfo> = Vec::new();
    let mut current: Option<SourceInfo> = None;
    let mut monitor = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Source #") {
            if let Some(mut c) = current.take() {
                c.is_monitor = monitor;
                out.push(c);
            }
            let id = rest.trim().parse::<u32>().unwrap_or(0);
            current = Some(SourceInfo {
                id,
                name: String::new(),
                description: String::new(),
                is_monitor: false,
                is_default: false,
            });
            monitor = false;
            continue;
        }
        let trimmed = line.trim();
        if let Some(c) = current.as_mut() {
            if let Some(v) = trimmed.strip_prefix("Name: ") {
                c.name = v.trim().to_string();
            } else if let Some(v) = trimmed.strip_prefix("Description: ") {
                c.description = v.trim().to_string();
            } else if trimmed.starts_with("Monitor of Sink:") {
                monitor = true;
            }
        }
    }
    if let Some(mut c) = current.take() {
        c.is_monitor = monitor;
        out.push(c);
    }
    out.retain(|s| !s.name.is_empty());
    if let Ok(default) = Command::new("pactl")
        .arg("get-default-source")
        .env("LC_ALL", "C")
        .output()
        && default.status.success()
    {
        let d = String::from_utf8_lossy(&default.stdout).trim().to_string();
        for s in &mut out {
            if s.name == d {
                s.is_default = true;
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn list_sources_pw_dump() -> Vec<SourceInfo> {
    let Ok(output) = Command::new("pw-dump").output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Some(nodes) = json.as_array() else {
        return Vec::new();
    };
    for node in nodes {
        let props = node.get("info").and_then(|i| i.get("props"));
        let Some(props) = props else { continue };
        let class = props
            .get("media.class")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if class != "Audio/Source" && class != "Audio/Source/Virtual" {
            continue;
        }
        let name = props
            .get("node.name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let description = props
            .get("node.description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let id = node.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let is_monitor = name.ends_with(".monitor");
        out.push(SourceInfo {
            id,
            name,
            description,
            is_monitor,
            is_default: false,
        });
    }
    out
}

/// Windowed-sinc resampler used by the macOS backend (48 kHz → 16 kHz with
/// anti-alias filtering). Normalizes kernel weights so DC gain stays 1.
pub fn resample_sinc(samples: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if src_rate == dst_rate || samples.is_empty() || src_rate == 0 || dst_rate == 0 {
        return samples.to_vec();
    }
    let ratio = dst_rate as f64 / src_rate as f64;
    let cutoff = ratio.min(1.0) * 0.92;
    let radius = 16i64;
    let out_len = ((samples.len() as f64) * ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    let window = |x: f64| -> f64 {
        if x.abs() >= radius as f64 {
            0.0
        } else {
            0.5 * (1.0 + (std::f64::consts::PI * x / radius as f64).cos())
        }
    };
    for i in 0..out_len {
        let t = i as f64 / ratio;
        let center = t.floor() as i64;
        let mut acc = 0.0f64;
        let mut wsum = 0.0f64;
        for k in -radius + 1..=radius {
            let j = center + k;
            if j < 0 {
                continue;
            }
            let Some(&s) = samples.get(j as usize) else {
                continue;
            };
            let x = t - j as f64;
            let arg = cutoff * x;
            let sinc = if arg.abs() < 1e-12 {
                1.0
            } else {
                (std::f64::consts::PI * arg).sin() / (std::f64::consts::PI * arg)
            };
            let w = cutoff * sinc * window(x);
            acc += s as f64 * w;
            wsum += w;
        }
        out.push(if wsum.abs() > 1e-12 {
            (acc / wsum) as f32
        } else {
            0.0
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_linear_preserves_expected_length_and_range() {
        let input: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.01).sin()).collect();
        let out = resample_linear(&input, 48000, 16000);
        assert_eq!(out.len(), 1600);
        assert!(out.iter().all(|v| v.abs() <= 1.01));
        assert_eq!(resample_linear(&input, 16000, 16000), input);
        assert!(resample_linear(&[], 48000, 16000).is_empty());
    }

    #[test]
    fn resample_sinc_preserves_tone_and_length() {
        let src = 48_000u32;
        let n = 48_000usize;
        let input: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / src as f32).sin() * 0.5)
            .collect();
        let out = resample_sinc(&input, src, 16_000);
        assert_eq!(out.len(), 16_000);
        // Skip edges (kernel support) and compare RMS to the expected 0.5/sqrt(2).
        let mid = &out[100..out.len() - 100];
        let rms = (mid.iter().map(|v| v * v).sum::<f32>() / mid.len() as f32).sqrt();
        assert!((rms - 0.3535).abs() < 0.02, "rms {rms}");
    }

    /// Host-only: needs a real PipeWire session. Run with `cargo test -p memoria-audio -- --ignored`.
    #[test]
    #[ignore = "requires PipeWire and a capture source"]
    fn capture_roundtrip_host() {
        let mut c = Capture::new();
        c.start(None).expect("start default source");
        std::thread::sleep(std::time::Duration::from_millis(400));
        let res = c.stop().expect("stop");
        assert_eq!(res.sample_rate, 16_000);
        assert!(
            res.samples.len() > 1600,
            "captured {} samples",
            res.samples.len()
        );
    }
}
