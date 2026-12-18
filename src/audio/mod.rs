pub mod local_player;

use crate::state::AudioFeatures;
use rustfft::{num_complex::Complex, FftPlanner};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const FFT_SIZE: usize = 1024;

pub struct AudioAnalyzer {
    latest: Arc<Mutex<AudioFeatures>>,
}

impl AudioAnalyzer {
    pub fn start() -> Self {
        let latest = Arc::new(Mutex::new(AudioFeatures::default()));
        let shared = Arc::clone(&latest);

        thread::Builder::new()
            .name("audio-fft".into())
            .spawn(move || capture_loop(shared))
            .ok();

        Self { latest }
    }

    /// Returns smoothed live PipeWire FFT features, or a subtle beat-synced pulse when
    /// playing in demo mode without an active system audio stream.
    pub fn snapshot(&self, is_playing: bool, time: f32) -> AudioFeatures {
        let mut feat = *self.latest.lock().unwrap();
        if !is_playing {
            feat.bass *= 0.05;
            feat.mid *= 0.05;
            feat.treble *= 0.05;
            feat.beat_impulse = 0.0;
            feat.energy = 0.0;
            return feat;
        }
        if !feat.is_live_capture || feat.energy < 0.008 {
            // Smooth musical fallback so demo mode or muted desktops still animate gracefully
            let bpm_phase = (time * 2.05).fract();
            let kick = (-bpm_phase * 7.5).exp();
            let snare_phase = (time * 2.05 + 0.5).fract();
            let snare = (-snare_phase * 9.0).exp() * 0.55;
            feat.bass = (0.28 + kick * 0.62).clamp(0.0, 1.0);
            feat.mid = (0.24 + snare * 0.55 + (time * 1.7).sin().abs() * 0.18).clamp(0.0, 1.0);
            feat.treble = (0.18 + (time * 3.3).cos().abs() * 0.25 + snare * 0.2).clamp(0.0, 1.0);
            feat.beat_impulse = (kick * 0.85).clamp(0.0, 1.0);
            feat.energy = (feat.bass * 0.45 + feat.mid * 0.35 + feat.treble * 0.2).clamp(0.0, 1.0);
            for (i, b) in feat.bands.iter_mut().enumerate() {
                let norm = i as f32 / 63.0;
                let low = (1.0 - norm).powf(2.0) * feat.bass;
                let mid = (-(norm - 0.42).powi(2) * 14.0).exp() * feat.mid;
                let hi = norm.powf(1.8) * feat.treble;
                let ripple = ((time * 4.0 + i as f32 * 0.35).sin() * 0.5 + 0.5) * 0.18;
                *b = (low * 0.85 + mid * 0.7 + hi * 0.6 + ripple * feat.energy).clamp(0.0, 1.0);
            }
        }
        feat
    }
}

fn capture_loop(shared: Arc<Mutex<AudioFeatures>>) {
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);
    let hann: Vec<f32> = (0..FFT_SIZE)
        .map(|i| {
            0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE - 1) as f32).cos())
        })
        .collect();

    loop {
        let Some(mut child) = spawn_monitor_stream() else {
            thread::sleep(Duration::from_secs(3));
            continue;
        };
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            thread::sleep(Duration::from_secs(2));
            continue;
        };

        let mut raw_buf = vec![0u8; FFT_SIZE * 4]; // stereo s16le = 4 bytes/frame
        let mut fft_buf = vec![Complex { re: 0.0f32, im: 0.0 }; FFT_SIZE];
        let mut smooth_bands = [0.0f32; 64];
        let mut prev_bass = 0.0f32;
        let mut bass_avg = 0.05f32;
        let mut beat_impulse = 0.0f32;
        let mut last_beat = Instant::now();

        while stdout.read_exact(&mut raw_buf).is_ok() {
            for i in 0..FFT_SIZE {
                let l = i16::from_le_bytes([raw_buf[i * 4], raw_buf[i * 4 + 1]]) as f32 / 32768.0;
                let r =
                    i16::from_le_bytes([raw_buf[i * 4 + 2], raw_buf[i * 4 + 3]]) as f32 / 32768.0;
                fft_buf[i] = Complex {
                    re: (l + r) * 0.5 * hann[i],
                    im: 0.0,
                };
            }

            fft.process(&mut fft_buf);
            let bands = compute_log_bands(&fft_buf);

            for i in 0..64 {
                let attack = if bands[i] > smooth_bands[i] { 0.45 } else { 0.16 };
                smooth_bands[i] += (bands[i] - smooth_bands[i]) * attack;
            }

            let bass = mean(&smooth_bands[0..8]);
            let mid = mean(&smooth_bands[8..28]);
            let treble = mean(&smooth_bands[28..64]);
            let energy = (bass * 0.45 + mid * 0.35 + treble * 0.20).clamp(0.0, 1.0);

            // Kick / beat onset detection
            bass_avg = bass_avg * 0.94 + bass * 0.06;
            let flux = (bass - prev_bass).max(0.0);
            prev_bass = bass;

            if bass > bass_avg * 1.28 + 0.05 && flux > 0.03 && last_beat.elapsed() > Duration::from_millis(170) {
                beat_impulse = (0.65 + flux * 2.5).clamp(0.0, 1.0);
                last_beat = Instant::now();
            } else {
                beat_impulse *= 0.86;
            }

            if let Ok(mut guard) = shared.lock() {
                guard.bands = smooth_bands;
                guard.bass = bass;
                guard.mid = mid;
                guard.treble = treble;
                guard.beat_impulse = beat_impulse;
                guard.energy = energy;
                guard.is_live_capture = true;
            }
        }

        let _ = child.kill();
        let _ = child.wait();
        if let Ok(mut guard) = shared.lock() {
            guard.is_live_capture = false;
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn spawn_monitor_stream() -> Option<std::process::Child> {
    // Prefer Pulse/PipeWire monitor sink via parec (never touches the microphone)
    if let Ok(out) = Command::new("pactl").args(["get-default-sink"]).output() {
        if out.status.success() {
            let sink = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !sink.is_empty() {
                let monitor = format!("{sink}.monitor");
                if let Ok(child) = Command::new("parec")
                    .args([
                        "--device",
                        &monitor,
                        "--format=s16le",
                        "--rate=44100",
                        "--channels=2",
                        "--latency-msec=25",
                    ])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    return Some(child);
                }
            }
        }
    }

    // Fallback to pw-record capturing the default audio sink stream
    Command::new("pw-record")
        .args([
            "--target",
            "@DEFAULT_AUDIO_SINK@",
            "--format",
            "s16",
            "--rate",
            "44100",
            "--channels",
            "2",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

pub fn compute_log_bands(fft_buf: &[Complex<f32>]) -> [f32; 64] {
    let mut bands = [0.0f32; 64];
    let half = fft_buf.len() / 2;
    if half < 4 {
        return bands;
    }
    let min_bin = 1.0f32;
    let max_bin = (half - 1) as f32;

    for (i, band) in bands.iter_mut().enumerate() {
        let t0 = i as f32 / 64.0;
        let t1 = (i + 1) as f32 / 64.0;
        let b0 = (min_bin * (max_bin / min_bin).powf(t0)).floor() as usize;
        let b1 = ((min_bin * (max_bin / min_bin).powf(t1)).ceil() as usize).max(b0 + 1);
        let b1 = b1.min(half);

        let mut sum = 0.0f32;
        for c in &fft_buf[b0..b1] {
            sum += c.norm();
        }
        let mag = sum / ((b1 - b0) as f32 * (FFT_SIZE as f32 * 0.25));
        // Perceptual log compression
        *band = ((1.0 + mag * 14.0).ln() / 3.2).clamp(0.0, 1.0);
    }
    bands
}

fn mean(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    slice.iter().sum::<f32>() / slice.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_bands_detect_low_frequency_sine() {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let mut buf: Vec<Complex<f32>> = (0..FFT_SIZE)
            .map(|i| {
                let s = (2.0 * std::f32::consts::PI * 100.0 * i as f32 / 44100.0).sin();
                Complex { re: s, im: 0.0 }
            })
            .collect();
        fft.process(&mut buf);
        let bands = compute_log_bands(&buf);
        let low = mean(&bands[0..10]);
        let high = mean(&bands[40..64]);
        assert!(low > high * 2.0, "expected low={low} > high={high}");
    }
}
