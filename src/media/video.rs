use crate::state::VideoMotion;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;

const VIDEO_W: u32 = 1280;
const VIDEO_H: u32 = 720;

pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub generation: u64,
}

pub struct VideoEngine {
    frame: Arc<Mutex<VideoFrame>>,
    motion: Arc<Mutex<VideoMotion>>,
    stop_flag: Arc<AtomicBool>,
    current_path: Option<PathBuf>,
}

impl VideoEngine {
    pub fn new() -> Self {
        Self {
            frame: Arc::new(Mutex::new(VideoFrame {
                width: 2,
                height: 2,
                rgba: vec![0; 16],
                generation: 0,
            })),
            motion: Arc::new(Mutex::new(VideoMotion::default())),
            stop_flag: Arc::new(AtomicBool::new(false)),
            current_path: None,
        }
    }

    pub fn set_video(&mut self, path: Option<PathBuf>) {
        if self.current_path == path {
            return;
        }
        self.stop_flag.store(true, Ordering::SeqCst);
        self.current_path = path.clone();

        let Some(video_path) = path else {
            if let Ok(mut m) = self.motion.lock() {
                m.has_video = false;
                m.flow_x = 0.0;
                m.flow_y = 0.0;
                m.motion_energy = 0.0;
            }
            return;
        };

        let stop = Arc::new(AtomicBool::new(false));
        self.stop_flag = Arc::clone(&stop);
        let frame_arc = Arc::clone(&self.frame);
        let motion_arc = Arc::clone(&self.motion);

        thread::Builder::new()
            .name("video-wallpaper".into())
            .spawn(move || stream_video_loop(video_path, frame_arc, motion_arc, stop))
            .ok();
    }

    pub fn take_if_newer(&self, last_gen: &mut u64) -> Option<(u32, u32, Vec<u8>)> {
        let guard = self.frame.lock().ok()?;
        if guard.generation > *last_gen {
            *last_gen = guard.generation;
            Some((guard.width, guard.height, guard.rgba.clone()))
        } else {
            None
        }
    }

    pub fn motion_snapshot(&self) -> VideoMotion {
        *self.motion.lock().unwrap()
    }
}

impl Drop for VideoEngine {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

fn stream_video_loop(
    path: PathBuf,
    frame_arc: Arc<Mutex<VideoFrame>>,
    motion_arc: Arc<Mutex<VideoMotion>>,
    stop: Arc<AtomicBool>,
) {
    let mut child = match Command::new("ffmpeg")
        .args([
            "-loglevel",
            "quiet",
            "-stream_loop",
            "-1",
            "-re",
            "-i",
            &path.to_string_lossy(),
            "-vf",
            &format!("scale={VIDEO_W}:{VIDEO_H}:force_original_aspect_ratio=increase,crop={VIDEO_W}:{VIDEO_H},fps=30"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return,
    };

    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        return;
    };

    let frame_bytes = (VIDEO_W * VIDEO_H * 4) as usize;
    let mut buf = vec![0u8; frame_bytes];
    let mut prev_luma = vec![0.0f32; 16 * 9];
    let mut gen_counter = 1u64;
    let mut smooth_flow_x = 0.0f32;
    let mut smooth_flow_y = 0.0f32;
    let mut smooth_energy = 0.0f32;

    while !stop.load(Ordering::Relaxed) {
        if stdout.read_exact(&mut buf).is_err() {
            break;
        }

        let (fx, fy, energy, cur_luma) = estimate_block_motion(&buf, VIDEO_W, VIDEO_H, &prev_luma);
        prev_luma = cur_luma;

        smooth_flow_x = smooth_flow_x * 0.78 + fx * 0.22;
        smooth_flow_y = smooth_flow_y * 0.78 + fy * 0.22;
        smooth_energy = smooth_energy * 0.80 + energy * 0.20;

        let (top, bottom, left, right) = sample_edge_colors(&buf, VIDEO_W, VIDEO_H);

        if let Ok(mut f) = frame_arc.lock() {
            f.width = VIDEO_W;
            f.height = VIDEO_H;
            if f.rgba.len() != buf.len() {
                f.rgba.resize(buf.len(), 0);
            }
            f.rgba.copy_from_slice(&buf);
            f.generation = gen_counter;
            gen_counter += 1;
        }
        if let Ok(mut m) = motion_arc.lock() {
            m.has_video = true;
            m.flow_x = smooth_flow_x.clamp(-1.0, 1.0);
            m.flow_y = smooth_flow_y.clamp(-1.0, 1.0);
            m.motion_energy = smooth_energy.clamp(0.0, 1.0);
            m.edge_top = top;
            m.edge_bottom = bottom;
            m.edge_left = left;
            m.edge_right = right;
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}

/// Fast 16x9 block gradient optical-flow estimator so the spatial shader drifts with video movement.
pub fn estimate_block_motion(
    rgba: &[u8],
    w: u32,
    h: u32,
    prev_luma: &[f32],
) -> (f32, f32, f32, Vec<f32>) {
    const GX: usize = 16;
    const GY: usize = 9;
    let mut luma = vec![0.0f32; GX * GY];
    let cell_w = (w as usize / GX).max(1);
    let cell_h = (h as usize / GY).max(1);

    for gy in 0..GY {
        for gx in 0..GX {
            let px = gx * cell_w + cell_w / 2;
            let py = gy * cell_h + cell_h / 2;
            let idx = (py.min(h as usize - 1) * w as usize + px.min(w as usize - 1)) * 4;
            let r = rgba[idx] as f32 / 255.0;
            let g = rgba[idx + 1] as f32 / 255.0;
            let b = rgba[idx + 2] as f32 / 255.0;
            luma[gy * GX + gx] = 0.299 * r + 0.587 * g + 0.114 * b;
        }
    }

    let mut sum_fx = 0.0f32;
    let mut sum_fy = 0.0f32;
    let mut sum_diff = 0.0f32;
    let mut count = 0.0f32;

    for gy in 1..(GY - 1) {
        for gx in 1..(GX - 1) {
            let i = gy * GX + gx;
            let dt = luma[i] - prev_luma[i];
            let dx = (luma[i + 1] - luma[i - 1]) * 0.5;
            let dy = (luma[i + GX] - luma[i - GX]) * 0.5;
            let grad_sq = dx * dx + dy * dy + 0.015;
            sum_fx += -(dt * dx) / grad_sq;
            sum_fy += -(dt * dy) / grad_sq;
            sum_diff += dt.abs();
            count += 1.0;
        }
    }

    let fx = (sum_fx / count * 1.8).clamp(-1.0, 1.0);
    let fy = (sum_fy / count * 1.8).clamp(-1.0, 1.0);
    let energy = (sum_diff / count * 5.0).clamp(0.0, 1.0);
    (fx, fy, energy, luma)
}

fn sample_edge_colors(rgba: &[u8], w: u32, h: u32) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
    let sample_avg = |xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| -> [f32; 3] {
        let mut r = 0.0;
        let mut g = 0.0;
        let mut b = 0.0;
        let mut n = 0.0;
        for y in ys.step_by(4) {
            for x in xs.clone().step_by(4) {
                let idx = (y * w as usize + x) * 4;
                r += rgba[idx] as f32 / 255.0;
                g += rgba[idx + 1] as f32 / 255.0;
                b += rgba[idx + 2] as f32 / 255.0;
                n += 1.0;
            }
        }
        if n < 1.0 {
            [0.3, 0.4, 0.8]
        } else {
            [r / n, g / n, b / n]
        }
    };

    let wu = w as usize;
    let hu = h as usize;
    let band_x = (wu / 12).max(4);
    let band_y = (hu / 10).max(4);

    (
        sample_avg(0..wu, 0..band_y),
        sample_avg(0..wu, (hu - band_y)..hu),
        sample_avg(0..band_x, 0..hu),
        sample_avg((wu - band_x)..wu, 0..hu),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_motion_detects_horizontal_shift() {
        let w = 64u32;
        let h = 36u32;
        let make_frame = |shift_x: usize| {
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let v = (((x + shift_x) as f32 / w as f32 * 6.28).sin() * 0.5 + 0.5) * 255.0;
                    let idx = (y * w as usize + x) * 4;
                    rgba[idx] = v as u8;
                    rgba[idx + 1] = v as u8;
                    rgba[idx + 2] = v as u8;
                    rgba[idx + 3] = 255;
                }
            }
            rgba
        };
        let f1 = make_frame(0);
        let f2 = make_frame(4);
        let (_, _, _, luma1) = estimate_block_motion(&f1, w, h, &vec![0.0; 16 * 9]);
        let (fx, _fy, energy, _) = estimate_block_motion(&f2, w, h, &luma1);
        assert!(energy > 0.05, "expected motion energy > 0.05, got {energy}");
        assert!(fx.abs() > 0.01, "expected non-zero horizontal flow, got {fx}");
    }
}
