use crate::state::Track;
use rodio::{Decoder, OutputStream, Sink, Source};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const AUDIO_EXTS: &[&str] = &["mp3", "flac", "ogg", "wav", "m4a", "aac", "opus"];
const VIDEO_EXTS: &[&str] = &["mp4", "webm", "mkv", "mov"];

pub struct LocalPlayer {
    _stream: Option<OutputStream>,
    sink: Option<Sink>,
    pub queue: Vec<Track>,
    pub current_index: usize,
    pub is_playing: bool,
    pub volume: f32,
    started_at: Option<Instant>,
    accumulated_ms: u64,
}

impl LocalPlayer {
    pub fn new() -> Self {
        let (stream, sink) = match OutputStream::try_default() {
            Ok((st, handle)) => match Sink::try_new(&handle) {
                Ok(sk) => (Some(st), Some(sk)),
                Err(_) => (Some(st), None),
            },
            Err(_) => (None, None),
        };
        Self {
            _stream: stream,
            sink,
            queue: Vec::new(),
            current_index: 0,
            is_playing: false,
            volume: 0.85,
            started_at: None,
            accumulated_ms: 0,
        }
    }

    pub fn scan_path(&mut self, path: &Path) -> Vec<Track> {
        let mut found = Vec::new();
        if path.is_file() {
            if let Some(t) = track_from_file(path) {
                found.push(t);
            }
        } else if path.is_dir() {
            if let Ok(entries) = fs::read_dir(path) {
                let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
                paths.sort();
                for p in paths {
                    if p.is_file() {
                        if let Some(t) = track_from_file(&p) {
                            found.push(t);
                        }
                    }
                }
            }
        }
        if !found.is_empty() {
            self.queue = found.clone();
            self.current_index = 0;
        }
        found
    }

    pub fn play_index(&mut self, idx: usize) -> Option<Track> {
        if idx >= self.queue.len() {
            return None;
        }
        self.current_index = idx;
        let track = self.queue[idx].clone();

        if let Some(sink) = &self.sink {
            sink.stop();
            if let Some(path) = &track.local_path {
                if let Ok(file) = File::open(path) {
                    if let Ok(source) = Decoder::new(BufReader::new(file)) {
                        if let Some(dur) = source.total_duration() {
                            self.queue[idx].duration_ms = dur.as_millis() as u64;
                        }
                        sink.set_volume(self.volume);
                        sink.append(source);
                        sink.play();
                    }
                }
            }
        }

        self.is_playing = true;
        self.accumulated_ms = 0;
        self.started_at = Some(Instant::now());
        Some(self.queue[idx].clone())
    }

    pub fn toggle_play_pause(&mut self) {
        if self.is_playing {
            self.accumulated_ms = self.position_ms();
            self.started_at = None;
            self.is_playing = false;
            if let Some(sink) = &self.sink {
                sink.pause();
            }
        } else {
            self.is_playing = true;
            self.started_at = Some(Instant::now());
            if let Some(sink) = &self.sink {
                if sink.empty() && !self.queue.is_empty() {
                    let idx = self.current_index;
                    let _ = self.play_index(idx);
                } else {
                    sink.play();
                }
            }
        }
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.volume = vol.clamp(0.0, 1.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
        }
    }

    pub fn seek_ms(&mut self, ms: u64) {
        self.accumulated_ms = ms;
        if self.is_playing {
            self.started_at = Some(Instant::now());
        }
        if let Some(sink) = &self.sink {
            let _ = sink.try_seek(Duration::from_millis(ms));
        }
    }

    pub fn position_ms(&self) -> u64 {
        let extra = self
            .started_at
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        self.accumulated_ms + extra
    }

    pub fn is_track_finished(&self) -> bool {
        if !self.is_playing || self.queue.is_empty() {
            return false;
        }
        if let Some(sink) = &self.sink {
            if self.queue[self.current_index].local_path.is_some() && sink.empty() {
                return true;
            }
        }
        let dur = self.queue[self.current_index].duration_ms;
        dur > 0 && self.position_ms() >= dur
    }

    pub fn current_track(&self) -> Option<Track> {
        let mut t = self.queue.get(self.current_index)?.clone();
        t.position_ms = self.position_ms();
        Some(t)
    }
}

pub fn is_video_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn track_from_file(path: &Path) -> Option<Track> {
    let is_audio = is_audio_file(path);
    let is_video = is_video_file(path);
    if !is_audio && !is_video {
        return None;
    }

    let stem = path.file_stem()?.to_string_lossy().to_string();
    let (artist, title) = match stem.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => ("Local Library".to_string(), stem),
    };

    // Look for a sibling video wallpaper or cover art
    let sibling_video = if is_video {
        Some(path.to_path_buf())
    } else {
        VIDEO_EXTS
            .iter()
            .map(|ext| path.with_extension(ext))
            .find(|p| p.exists())
    };

    let artwork = ["jpg", "jpeg", "png", "webp"]
        .iter()
        .map(|ext| path.with_extension(ext))
        .chain(
            ["cover.jpg", "cover.png", "folder.jpg", "album.jpg"]
                .iter()
                .filter_map(|name| path.parent().map(|dir| dir.join(name))),
        )
        .find(|p| p.exists())
        .map(|p| format!("file://{}", p.display()));

    Some(Track {
        id: format!("local:{}", path.display()),
        title,
        artist,
        album: path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Local Folder".into()),
        genre: "Local".into(),
        duration_ms: 210_000,
        position_ms: 0,
        artwork_url: artwork,
        local_path: if is_audio { Some(path.to_path_buf()) } else { None },
        video_path: sibling_video,
        source: "Local".into(),
    })
}
