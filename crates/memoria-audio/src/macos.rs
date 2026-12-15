//! macOS capture via cpal/CoreAudio. The stream lives on its own thread (cpal
//! streams are not guaranteed Send); a channel stops it, and the collected
//! native-rate mono samples are resampled to 16 kHz when stopping.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use memoria_core::error::{MemoriaError, Result};

use crate::{SourceInfo, TARGET_RATE, resample_sinc};

pub struct MacCapture {
    stop_tx: Option<mpsc::Sender<()>>,
    join: Option<std::thread::JoinHandle<()>>,
    samples: Arc<Mutex<Vec<f32>>>,
    native_rate: u32,
}

impl MacCapture {
    pub fn start(source: Option<&str>, level: Arc<AtomicU32>) -> Result<Self> {
        let source = source
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "default")
            .map(str::to_string);
        let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
        let (ready_tx, ready_rx) = mpsc::channel::<std::result::Result<u32, String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let samples_thread = samples.clone();
        let join = std::thread::spawn(move || {
            let setup = (|| -> std::result::Result<(cpal::Stream, u32), String> {
                let host = cpal::default_host();
                let device = match &source {
                    Some(name) => host
                        .input_devices()
                        .map_err(|e| format!("cannot enumerate input devices: {e}"))?
                        .find(|d| {
                            d.description()
                                .map(|desc| desc.name() == name)
                                .unwrap_or(false)
                        })
                        .ok_or_else(|| format!("input device {name:?} not found"))?,
                    None => host
                        .default_input_device()
                        .ok_or_else(|| "no input device".to_string())?,
                };
                let supported = device
                    .default_input_config()
                    .map_err(|e| format!("no input config: {e}"))?;
                let format = supported.sample_format();
                let native_rate = supported.sample_rate();
                let config: StreamConfig = supported.config();
                let channels = config.channels as usize;
                let samples_cb = samples_thread.clone();
                let level_cb = level.clone();
                let err_fn = |e| tracing::warn!("audio stream error: {e}");
                let mut acc = 0.0f32;
                let mut count = 0u32;
                let push = move |mono: f32| {
                    if let Ok(mut v) = samples_cb.lock() {
                        v.push(mono);
                    }
                    acc += mono * mono;
                    count += 1;
                    if count >= 512 {
                        let rms = (acc / count as f32).sqrt();
                        let db = if rms > 0.0 {
                            20.0 * rms.log10()
                        } else {
                            -120.0
                        };
                        level_cb.store(db.clamp(-120.0, 0.0).to_bits(), Ordering::Relaxed);
                        acc = 0.0;
                        count = 0;
                    }
                };
                // Downmix: average all channels per frame.
                macro_rules! build {
                    ($t:ty, $conv:expr) => {{
                        let mut push = push.clone();
                        let ch = channels.max(1);
                        device
                            .build_input_stream(
                                config,
                                move |data: &[$t], _| {
                                    for frame in data.chunks(ch) {
                                        let mut sum = 0.0f32;
                                        for s in frame {
                                            sum += ($conv)(*s);
                                        }
                                        push(sum / frame.len() as f32);
                                    }
                                },
                                err_fn,
                                None,
                            )
                            .map_err(|e| format!("cannot open input stream: {e}"))?
                    }};
                }
                let stream = match format {
                    SampleFormat::F32 => build!(f32, |x: f32| x),
                    SampleFormat::F64 => build!(f64, |x: f64| x as f32),
                    SampleFormat::I16 => build!(i16, |x: i16| x as f32 / 32768.0),
                    SampleFormat::U16 => build!(u16, |x: u16| (x as f32 - 32768.0) / 32768.0),
                    SampleFormat::I32 => build!(i32, |x: i32| x as f32 / 2147483648.0),
                    other => return Err(format!("unsupported sample format {other:?}")),
                };
                stream
                    .play()
                    .map_err(|e| format!("cannot start stream: {e}"))?;
                Ok((stream, native_rate))
            })();
            match setup {
                Ok((stream, rate)) => {
                    let _ = ready_tx.send(Ok(rate));
                    // Block until stop is requested; dropping the stream ends capture.
                    let _ = stop_rx.recv();
                    drop(stream);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            }
        });
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(native_rate)) => Ok(Self {
                stop_tx: Some(stop_tx),
                join: Some(join),
                samples,
                native_rate,
            }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(MemoriaError::Audio(e))
            }
            Err(_) => {
                let _ = stop_tx.send(());
                let _ = join.join();
                Err(MemoriaError::Audio(
                    "timed out opening the input device".into(),
                ))
            }
        }
    }

    pub fn stop(mut self) -> Result<(Vec<f32>, u32)> {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        let raw = self.samples.lock().map(|v| v.clone()).unwrap_or_default();
        let out = resample_sinc(&raw, self.native_rate, TARGET_RATE);
        Ok((out, TARGET_RATE))
    }
}

pub fn list_sources() -> Vec<SourceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.description().ok().map(|desc| desc.name().to_string()));
    let mut out = Vec::new();
    if let Ok(devices) = host.input_devices() {
        for (i, d) in devices.enumerate() {
            let name = d
                .description()
                .map(|desc| desc.name().to_string())
                .unwrap_or_else(|_| format!("input {i}"));
            let is_default = default_name.as_deref() == Some(name.as_str());
            out.push(SourceInfo {
                id: i as u32,
                name: name.clone(),
                description: name,
                is_monitor: false,
                is_default,
            });
        }
    }
    out
}
