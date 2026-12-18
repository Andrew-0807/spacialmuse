pub mod bridge;
pub mod mpris;
pub mod video;

use crate::audio::local_player::{is_video_file, LocalPlayer};
use crate::lyrics::fetch_lyrics_async;
use crate::palette::extract_palette_from_rgba;
use crate::state::{LyricsState, Palette, Track, VideoMotion};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub palette: Palette,
}

pub struct MediaEngine {
    pub local: LocalPlayer,
    pub video: video::VideoEngine,
    pub lyrics: Arc<Mutex<LyricsState>>,
    pub bridge: bridge::BridgeServer,
    pub active_bridge_source: Option<String>,
    bridge_queue_uris: Vec<Option<String>>,
    manual_video_pinned: bool,
    mpris_state: Arc<Mutex<mpris::MprisSnapshot>>,
    preferred_source: Arc<Mutex<String>>,
    artwork_cache: Arc<Mutex<HashMap<String, Option<DecodedImage>>>>,
    artist_queue_cache: Arc<Mutex<HashMap<String, Vec<Track>>>>,
    play_history: Vec<Track>,

    pub demo_queue: Vec<Track>,
    pub demo_index: usize,
    pub demo_playing: bool,
    pub demo_pos_ms: u64,
    demo_last_tick: Instant,

    pub active_track: Track,
    pub queue: Vec<Track>,
    pub active_queue_idx: usize,
    pub is_playing: bool,
    pub volume: f32,
    pub repeat: bool,
    pub active_mpris_bus: Option<String>,
    pub available_mpris: Vec<String>,
    pub use_artwork_colors: bool,
    pub custom_palette: Palette,
    pub target_palette: Palette,
    pub current_palette: Palette,
    last_track_id: String,
    last_mpris_pos_sync: Instant,
    interpolated_pos_ms: u64,
}

impl MediaEngine {
    pub fn new(preferred_source: String, last_local_dir: Option<&Path>, last_video: Option<&Path>) -> Self {
        let mpris_state = Arc::new(Mutex::new(mpris::MprisSnapshot {
            players: Vec::new(),
            active_player: None,
            track: None,
            is_playing: false,
            volume: 0.85,
        }));
        let pref_arc = Arc::new(Mutex::new(preferred_source));

        let mpris_clone = Arc::clone(&mpris_state);
        let pref_clone = Arc::clone(&pref_arc);
        thread::Builder::new()
            .name("mpris-poll".into())
            .spawn(move || loop {
                let pref = pref_clone.lock().unwrap().clone();
                let snap = mpris::poll_mpris(&pref);
                *mpris_clone.lock().unwrap() = snap;
                thread::sleep(Duration::from_millis(320));
            })
            .ok();

        let demo_queue = build_demo_tracks();
        let first = demo_queue[0].clone();
        let mut local = LocalPlayer::new();
        if let Some(dir) = last_local_dir {
            local.scan_path(dir);
        }

        let mut video = video::VideoEngine::new();
        let mut manual_video_pinned = false;
        if let Some(vp) = last_video {
            if vp.exists() {
                video.set_video(Some(vp.to_path_buf()));
                manual_video_pinned = true;
            }
        }

        let bridge_port = std::env::var("SPACIALMUSE_BRIDGE_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(bridge::DEFAULT_BRIDGE_PORT);
        let bridge = bridge::BridgeServer::start(bridge_port);

        let artwork_cache = Arc::new(Mutex::new(HashMap::new()));
        seed_demo_artwork(&artwork_cache, &demo_queue);

        let lyrics = Arc::new(Mutex::new(LyricsState::default()));
        fetch_lyrics_async(first.clone(), Arc::clone(&lyrics));

        Self {
            local,
            video,
            lyrics,
            bridge,
            active_bridge_source: None,
            bridge_queue_uris: Vec::new(),
            manual_video_pinned,
            mpris_state,
            preferred_source: pref_arc,
            artwork_cache,
            artist_queue_cache: Arc::new(Mutex::new(HashMap::new())),
            play_history: Vec::new(),
            demo_queue: demo_queue.clone(),
            demo_index: 0,
            demo_playing: true,
            demo_pos_ms: 0,
            demo_last_tick: Instant::now(),
            active_track: first.clone(),
            queue: demo_queue,
            active_queue_idx: 0,
            is_playing: true,
            volume: 0.85,
            repeat: false,
            active_mpris_bus: None,
            available_mpris: Vec::new(),
            use_artwork_colors: true,
            custom_palette: Palette::default(),
            target_palette: Palette::default(),
            current_palette: Palette::default(),
            last_track_id: first.id,
            last_mpris_pos_sync: Instant::now(),
            interpolated_pos_ms: 0,
        }
    }

    pub fn set_preferred_source(&mut self, source: String) {
        *self.preferred_source.lock().unwrap() = source;
    }

    pub fn set_color_override(&mut self, use_artwork: bool, primary: [f32; 3], secondary: [f32; 3]) {
        self.use_artwork_colors = use_artwork;
        let accent = [
            (primary[0] * 0.65 + secondary[0] * 0.35).clamp(0.0, 1.0),
            (primary[1] * 0.65 + secondary[1] * 0.35).clamp(0.0, 1.0),
            (primary[2] * 0.65 + secondary[2] * 0.35).clamp(0.0, 1.0),
        ];
        let glow = [
            (primary[0] * 0.4 + secondary[0] * 0.6 + 0.14).clamp(0.0, 1.0),
            (primary[1] * 0.4 + secondary[1] * 0.6 + 0.14).clamp(0.0, 1.0),
            (primary[2] * 0.4 + secondary[2] * 0.6 + 0.14).clamp(0.0, 1.0),
        ];
        self.custom_palette = Palette {
            primary,
            secondary,
            accent,
            glow,
        };
    }

    pub fn load_local_path(&mut self, path: &Path) -> String {
        if path.is_file() && is_video_file(path) {
            self.video.set_video(Some(path.to_path_buf()));
            self.manual_video_pinned = true;
            let found = self.local.scan_path(path);
            if !found.is_empty() {
                self.set_preferred_source("local".into());
                let _ = self.local.play_index(0);
            }
            return format!("Loaded video wallpaper: {}", path.file_name().unwrap_or_default().to_string_lossy());
        }
        let found = self.local.scan_path(path);
        if found.is_empty() {
            "No supported audio or video files found at that path".into()
        } else {
            self.set_preferred_source("local".into());
            let _ = self.local.play_index(0);
            format!("Loaded {} local tracks", found.len())
        }
    }

    pub fn update(&mut self, dt: f32) {
        let pref = self.preferred_source.lock().unwrap().clone();
        let snap = self.mpris_state.lock().unwrap().clone();
        self.available_mpris = snap.players.clone();

        let use_local = pref == "local" && !self.local.queue.is_empty();
        let use_demo = pref == "demo";
        let bridge_snap = if !use_local && !use_demo {
            self.bridge.active_snapshot()
        } else {
            None
        };

        if use_local {
            self.active_mpris_bus = None;
            self.active_bridge_source = None;
            self.bridge_queue_uris.clear();
            if self.local.is_track_finished() {
                if self.repeat {
                    let idx = self.local.current_index;
                    let _ = self.local.play_index(idx);
                } else {
                    self.next();
                }
            }
            if let Some(t) = self.local.current_track() {
                self.active_track = t;
                self.queue = self.local.queue.clone();
                self.active_queue_idx = self.local.current_index;
                self.is_playing = self.local.is_playing;
                self.volume = self.local.volume;
            }
        } else if let Some(bs) = bridge_snap {
            self.active_mpris_bus = None;
            self.active_bridge_source = Some(bs.source.clone());
            self.is_playing = bs.is_playing;
            self.volume = bs.volume;
            self.repeat = bs.repeat;

            let mut t = bs.track;
            if t.id != self.last_track_id
                || (t.position_ms as i64 - self.interpolated_pos_ms as i64).abs() > 1200
            {
                self.interpolated_pos_ms = t.position_ms;
                self.last_mpris_pos_sync = Instant::now();
            } else if self.is_playing {
                self.interpolated_pos_ms += self.last_mpris_pos_sync.elapsed().as_millis() as u64;
                self.last_mpris_pos_sync = Instant::now();
            } else {
                self.last_mpris_pos_sync = Instant::now();
            }
            t.position_ms = self
                .interpolated_pos_ms
                .min(t.duration_ms.max(self.interpolated_pos_ms));

            for q_item in &bs.queue {
                if let Some(ref url) = q_item.artwork_url {
                    self.request_artwork(url.clone());
                }
            }

            if !bs.lyrics.is_empty() {
                let mut lg = self.lyrics.lock().unwrap();
                if lg.track_key != t.id || lg.lines.len() != bs.lyrics.len() {
                    lg.track_key = t.id.clone();
                    lg.lines = bs.lyrics;
                    lg.synced = true;
                    lg.loading = false;
                    lg.source_label = bs.source.clone();
                }
            }

            if !self.manual_video_pinned {
                let canvas_path = bs.canvas_url.map(std::path::PathBuf::from);
                self.video.set_video(canvas_path);
            }

            self.active_track = t;
            self.queue = bs.queue;
            self.bridge_queue_uris = bs.queue_uris;
            self.active_queue_idx = bs.active_index;
        } else if !use_demo && snap.track.is_some() {
            self.active_bridge_source = None;
            self.bridge_queue_uris.clear();
            let mut t = snap.track.unwrap();
            self.active_mpris_bus = snap.active_player;
            self.is_playing = snap.is_playing;
            self.volume = snap.volume;

            if t.id != self.last_track_id || (t.position_ms as i64 - self.interpolated_pos_ms as i64).abs() > 1400 {
                self.interpolated_pos_ms = t.position_ms;
                self.last_mpris_pos_sync = Instant::now();
            } else if self.is_playing {
                self.interpolated_pos_ms += self.last_mpris_pos_sync.elapsed().as_millis() as u64;
                self.last_mpris_pos_sync = Instant::now();
            } else {
                self.last_mpris_pos_sync = Instant::now();
            }
            t.position_ms = self.interpolated_pos_ms.min(t.duration_ms.max(self.interpolated_pos_ms));
            self.active_track = t.clone();

            // Build a live queue featuring the active MPRIS track + real artist tracks + recent history
            self.record_history(&t);
            let artist_key = t.artist.trim().to_lowercase();
            if !artist_key.is_empty() && artist_key != "unknown artist" {
                self.request_artist_queue(t.artist.clone(), t.source.clone());
            }

            let mut q = vec![t.clone()];
            // Add real related/artist tracks from iTunes Search cache
            if let Some(related) = self.artist_queue_cache.lock().unwrap().get(&artist_key).cloned() {
                for r in related {
                    if !r.title.eq_ignore_ascii_case(&t.title) && q.len() < 9 {
                        if let Some(ref url) = r.artwork_url {
                            self.request_artwork(url.clone());
                        }
                        q.push(r);
                    }
                }
            }
            // Append recent play history if we still have room
            for h in &self.play_history {
                if h.id != t.id && !q.iter().any(|x| x.title.eq_ignore_ascii_case(&h.title)) && q.len() < 9 {
                    q.push(h.clone());
                }
            }
            self.queue = q;
            self.active_queue_idx = 0;
        } else {
            // Smooth Demo mode
            self.active_mpris_bus = None;
            self.active_bridge_source = None;
            self.bridge_queue_uris.clear();
            let elapsed = self.demo_last_tick.elapsed().as_millis() as u64;
            self.demo_last_tick = Instant::now();
            if self.demo_playing {
                self.demo_pos_ms += elapsed;
                let dur = self.demo_queue[self.demo_index].duration_ms.max(35_000);
                if self.demo_pos_ms >= 35_000 || self.demo_pos_ms >= dur {
                    if self.repeat {
                        self.demo_pos_ms = 0;
                    } else {
                        self.demo_index = (self.demo_index + 1) % self.demo_queue.len();
                        self.demo_pos_ms = 0;
                    }
                }
            }
            let mut t = self.demo_queue[self.demo_index].clone();
            t.position_ms = self.demo_pos_ms;
            self.active_track = t;
            self.queue = self.demo_queue.clone();
            self.active_queue_idx = self.demo_index;
            self.is_playing = self.demo_playing;
        }

        // React to track changes: fetch lyrics, artwork palette, and sibling video wallpaper
        if self.active_track.id != self.last_track_id {
            self.last_track_id = self.active_track.id.clone();
            let already_has_bridge_lyrics = {
                let lg = self.lyrics.lock().unwrap();
                lg.track_key == self.active_track.id && !lg.lines.is_empty()
            };
            if !already_has_bridge_lyrics {
                fetch_lyrics_async(self.active_track.clone(), Arc::clone(&self.lyrics));
            }
            if let Some(ref url) = self.active_track.artwork_url {
                self.request_artwork(url.clone());
            }
            if !self.manual_video_pinned {
                if let Some(ref vp) = self.active_track.video_path {
                    self.video.set_video(Some(vp.clone()));
                }
            }
        }

        // Update palette from cached artwork if enabled, otherwise use custom 2-color wheels
        if self.use_artwork_colors {
            let art_key = self
                .active_track
                .artwork_url
                .clone()
                .unwrap_or_else(|| self.active_track.id.clone());
            if let Some(Some(img)) = self.artwork_cache.lock().unwrap().get(&art_key) {
                self.target_palette = img.palette;
            }
        } else {
            self.target_palette = self.custom_palette;
        }

        // Smoothly ease palette transitions (ambient light melt)
        self.current_palette = self.current_palette.lerp(self.target_palette, (dt * 3.8).min(1.0));
    }

    pub fn toggle_play_pause(&mut self) {
        if self.active_bridge_source.is_some() {
            self.bridge.enqueue(bridge::BridgeCommand::PlayPause);
            self.is_playing = !self.is_playing;
        } else if let Some(ref bus) = self.active_mpris_bus {
            mpris::send_command(bus, &["play-pause"]);
            self.is_playing = !self.is_playing;
        } else if self.preferred_source.lock().unwrap().as_str() == "local" && !self.local.queue.is_empty() {
            self.local.toggle_play_pause();
        } else {
            self.demo_playing = !self.demo_playing;
            self.demo_last_tick = Instant::now();
        }
    }

    pub fn next(&mut self) {
        if self.active_bridge_source.is_some() {
            self.bridge.enqueue(bridge::BridgeCommand::Next);
        } else if let Some(ref bus) = self.active_mpris_bus {
            mpris::send_command(bus, &["next"]);
        } else if self.preferred_source.lock().unwrap().as_str() == "local" && !self.local.queue.is_empty() {
            let next_i = (self.local.current_index + 1) % self.local.queue.len();
            let _ = self.local.play_index(next_i);
        } else {
            self.demo_index = (self.demo_index + 1) % self.demo_queue.len();
            self.demo_pos_ms = 0;
            self.demo_last_tick = Instant::now();
        }
    }

    pub fn previous(&mut self) {
        if self.active_bridge_source.is_some() {
            self.bridge.enqueue(bridge::BridgeCommand::Previous);
        } else if let Some(ref bus) = self.active_mpris_bus {
            mpris::send_command(bus, &["previous"]);
        } else if self.preferred_source.lock().unwrap().as_str() == "local" && !self.local.queue.is_empty() {
            let len = self.local.queue.len();
            let prev_i = (self.local.current_index + len - 1) % len;
            let _ = self.local.play_index(prev_i);
        } else {
            let len = self.demo_queue.len();
            self.demo_index = (self.demo_index + len - 1) % len;
            self.demo_pos_ms = 0;
            self.demo_last_tick = Instant::now();
        }
    }

    pub fn select_queue_index(&mut self, idx: usize) {
        if self.active_bridge_source.is_some() && idx < self.queue.len() {
            let uri = self.bridge_queue_uris.get(idx).cloned().flatten();
            self.bridge
                .enqueue(bridge::BridgeCommand::PlayQueueIndex { index: idx, uri });
        } else if self.preferred_source.lock().unwrap().as_str() == "local" && idx < self.local.queue.len() {
            let _ = self.local.play_index(idx);
        } else if self.active_mpris_bus.is_none() && idx < self.demo_queue.len() {
            self.demo_index = idx;
            self.demo_pos_ms = 0;
            self.demo_playing = true;
            self.demo_last_tick = Instant::now();
        }
    }

    pub fn seek_fraction(&mut self, frac: f32) {
        let target_ms = (self.active_track.duration_ms as f32 * frac.clamp(0.0, 1.0)) as u64;
        if self.active_bridge_source.is_some() {
            self.bridge
                .enqueue(bridge::BridgeCommand::Seek { position_ms: target_ms });
            self.interpolated_pos_ms = target_ms;
        } else if let Some(ref bus) = self.active_mpris_bus {
            let secs = format!("{:.2}", target_ms as f64 / 1000.0);
            mpris::send_command(bus, &["position", &secs]);
            self.interpolated_pos_ms = target_ms;
        } else if self.preferred_source.lock().unwrap().as_str() == "local" {
            self.local.seek_ms(target_ms);
        } else {
            self.demo_pos_ms = target_ms;
        }
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.volume = vol.clamp(0.0, 1.0);
        if self.active_bridge_source.is_some() {
            self.bridge
                .enqueue(bridge::BridgeCommand::Volume { volume: self.volume });
        } else if let Some(ref bus) = self.active_mpris_bus {
            let s = format!("{:.2}", self.volume);
            mpris::send_command(bus, &["volume", &s]);
        } else {
            self.local.set_volume(self.volume);
        }
    }

    pub fn toggle_repeat(&mut self) {
        self.repeat = !self.repeat;
        if self.active_bridge_source.is_some() {
            self.bridge
                .enqueue(bridge::BridgeCommand::SetRepeat { repeat: self.repeat });
        }
    }

    pub fn clear_manual_video(&mut self) {
        self.manual_video_pinned = false;
        self.video.set_video(None);
    }

    pub fn request_artwork(&self, url: String) {
        {
            let mut cache = self.artwork_cache.lock().unwrap();
            if cache.contains_key(&url) {
                return;
            }
            cache.insert(url.clone(), None);
        }

        let cache = Arc::clone(&self.artwork_cache);
        thread::Builder::new()
            .name("art-fetch".into())
            .spawn(move || {
                let bytes = if let Some(path) = url.strip_prefix("file://") {
                    fs::read(path).ok()
                } else if url.starts_with("http://") || url.starts_with("https://") {
                    let agent = ureq::AgentBuilder::new()
                        .timeout_connect(Duration::from_secs(4))
                        .timeout_read(Duration::from_secs(6))
                        .build();
                    agent.get(&url).call().ok().and_then(|resp| {
                        let mut data = Vec::new();
                        resp.into_reader().read_to_end(&mut data).ok()?;
                        Some(data)
                    })
                } else {
                    fs::read(&url).ok()
                };

                if let Some(raw) = bytes {
                    if let Ok(dyn_img) = image::load_from_memory(&raw) {
                        let resized = dyn_img.thumbnail(320, 320).to_rgba8();
                        let (w, h) = resized.dimensions();
                        let rgba = resized.into_raw();
                        let palette = extract_palette_from_rgba(&rgba, w, h);
                        cache.lock().unwrap().insert(
                            url,
                            Some(DecodedImage {
                                width: w,
                                height: h,
                                rgba,
                                palette,
                            }),
                        );
                    }
                }
            })
            .ok();
    }

    pub fn get_artwork_rgba(&self, key: &str) -> Option<(u32, u32, Vec<u8>)> {
        let guard = self.artwork_cache.lock().unwrap();
        let img = guard.get(key)?.as_ref()?;
        Some((img.width, img.height, img.rgba.clone()))
    }

    pub fn video_motion(&self) -> VideoMotion {
        self.video.motion_snapshot()
    }

    fn record_history(&mut self, track: &Track) {
        if self.play_history.first().map(|t| t.id.as_str()) == Some(track.id.as_str()) {
            return;
        }
        self.play_history.retain(|t| t.id != track.id);
        self.play_history.insert(0, track.clone());
        self.play_history.truncate(12);
    }

    fn request_artist_queue(&self, artist: String, source: String) {
        let key = artist.trim().to_lowercase();
        {
            let mut cache = self.artist_queue_cache.lock().unwrap();
            if cache.contains_key(&key) {
                return;
            }
            cache.insert(key.clone(), Vec::new());
        }

        let cache = Arc::clone(&self.artist_queue_cache);
        thread::Builder::new()
            .name("artist-queue".into())
            .spawn(move || {
                let tracks = fetch_itunes_artist_tracks(&artist, &source);
                if !tracks.is_empty() {
                    cache.lock().unwrap().insert(key, tracks);
                }
            })
            .ok();
    }
}

#[derive(Deserialize)]
struct ItunesSearchResp {
    results: Vec<ItunesItem>,
}

#[derive(Deserialize)]
struct ItunesItem {
    #[serde(rename = "trackName")]
    track_name: Option<String>,
    #[serde(rename = "artistName")]
    artist_name: Option<String>,
    #[serde(rename = "collectionName")]
    collection_name: Option<String>,
    #[serde(rename = "artworkUrl100")]
    artwork_url_100: Option<String>,
    #[serde(rename = "primaryGenreName")]
    primary_genre: Option<String>,
    #[serde(rename = "trackTimeMillis")]
    track_time_millis: Option<u64>,
}

fn fetch_itunes_artist_tracks(artist: &str, source: &str) -> Vec<Track> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(5))
        .user_agent("SpacialMuse/0.1")
        .build();

    let Ok(resp) = agent
        .get("https://itunes.apple.com/search")
        .query("term", artist)
        .query("entity", "song")
        .query("limit", "12")
        .call()
    else {
        return Vec::new();
    };

    let Ok(parsed) = resp.into_json::<ItunesSearchResp>() else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (i, item) in parsed.results.into_iter().enumerate() {
        let Some(title) = item.track_name else { continue };
        if out.iter().any(|t: &Track| t.title.eq_ignore_ascii_case(&title)) {
            continue;
        }
        let art = item
            .artwork_url_100
            .map(|u| u.replace("100x100bb", "512x512bb"));
        out.push(Track {
            id: format!("itunes:{artist}:{i}:{title}"),
            title,
            artist: item.artist_name.unwrap_or_else(|| artist.to_string()),
            album: item.collection_name.unwrap_or_default(),
            genre: item.primary_genre.unwrap_or_default(),
            duration_ms: item.track_time_millis.unwrap_or(200_000),
            position_ms: 0,
            artwork_url: art,
            local_path: None,
            video_path: None,
            source: source.to_string(),
        });
    }
    out
}

fn build_demo_tracks() -> Vec<Track> {
    vec![
        Track {
            id: "demo-1".into(),
            title: "Blue Hour".into(),
            artist: "Nora Lind".into(),
            album: "After Rain".into(),
            genre: "Indie Pop".into(),
            duration_ms: 214_000,
            position_ms: 0,
            artwork_url: None,
            local_path: None,
            video_path: None,
            source: "Demo".into(),
        },
        Track {
            id: "demo-2".into(),
            title: "Cedar & Static".into(),
            artist: "Owen Park".into(),
            album: "Late Sessions".into(),
            genre: "Neo Soul / Jazz".into(),
            duration_ms: 248_000,
            position_ms: 0,
            artwork_url: None,
            local_path: None,
            video_path: None,
            source: "Demo".into(),
        },
        Track {
            id: "demo-3".into(),
            title: "Westbound 4AM".into(),
            artist: "Dante Sol".into(),
            album: "Night Drive".into(),
            genre: "Hip-Hop".into(),
            duration_ms: 192_000,
            position_ms: 0,
            artwork_url: None,
            local_path: None,
            video_path: None,
            source: "Demo".into(),
        },
        Track {
            id: "demo-4".into(),
            title: "Tape Study No. 4".into(),
            artist: "Sora Kitano".into(),
            album: "Quiet Rooms".into(),
            genre: "Lo-Fi Ambient".into(),
            duration_ms: 186_000,
            position_ms: 0,
            artwork_url: None,
            local_path: None,
            video_path: None,
            source: "Demo".into(),
        },
        Track {
            id: "demo-5".into(),
            title: "Saltwater Echo".into(),
            artist: "Maren Cole".into(),
            album: "Harbor".into(),
            genre: "Electronic".into(),
            duration_ms: 228_000,
            position_ms: 0,
            artwork_url: None,
            local_path: None,
            video_path: None,
            source: "Demo".into(),
        },
    ]
}

fn seed_demo_artwork(
    cache: &Arc<Mutex<HashMap<String, Option<DecodedImage>>>>,
    tracks: &[Track],
) {
    // Grounded architectural / photographic tonal album covers (zero glowing AI orbs)
    let themes: [([f32; 3], [f32; 3], [f32; 3], [f32; 3]); 5] = [
        // Blue Hour: deep slate dusk + cobalt window light + muted steel
        ([0.07, 0.11, 0.18], [0.16, 0.30, 0.48], [0.46, 0.68, 0.88], [0.05, 0.08, 0.12]),
        // Cedar & Static: warm walnut + ochre studio lamp + soft cream
        ([0.14, 0.09, 0.06], [0.44, 0.25, 0.13], [0.84, 0.62, 0.38], [0.08, 0.05, 0.04]),
        // Westbound 4AM: dark asphalt + sodium amber + muted crimson brake light
        ([0.08, 0.07, 0.09], [0.36, 0.12, 0.16], [0.82, 0.34, 0.24], [0.05, 0.04, 0.06]),
        // Tape Study No. 4: pine shadow + sage paper + muted linen
        ([0.06, 0.11, 0.10], [0.18, 0.34, 0.30], [0.58, 0.74, 0.66], [0.04, 0.07, 0.06]),
        // Saltwater Echo: storm charcoal + seafoam horizon + warm sand
        ([0.09, 0.12, 0.15], [0.22, 0.38, 0.44], [0.76, 0.68, 0.56], [0.05, 0.07, 0.09]),
    ];

    let mut guard = cache.lock().unwrap();
    for (i, t) in tracks.iter().enumerate() {
        let (base, mid, light, shadow) = themes[i % themes.len()];
        let w = 256u32;
        let h = 256u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        let angle = 0.35 + (i as f32) * 0.42;
        let (ca, sa) = (angle.cos(), angle.sin());

        for y in 0..h {
            let v = y as f32 / h as f32;
            for x in 0..w {
                let u = x as f32 / w as f32;
                // Soft directional photographic wash
                let mut r = base[0] * (1.0 - v) + mid[0] * v;
                let mut g = base[1] * (1.0 - v) + mid[1] * v;
                let mut b = base[2] * (1.0 - v) + mid[2] * v;

                // Architectural diagonal light plane
                let proj = (u - 0.5) * ca + (v - 0.5) * sa;
                let band = ((proj + 0.18) * 6.5).clamp(0.0, 1.0) * (1.0 - ((proj - 0.24) * 6.5).clamp(0.0, 1.0));
                r += (light[0] - r) * band * 0.52;
                g += (light[1] - g) * band * 0.52;
                b += (light[2] - b) * band * 0.52;

                // Clean lower architectural shadow wedge
                let split = 0.62 + (u - 0.5) * (0.22 * if i % 2 == 0 { 1.0 } else { -1.0 });
                if v > split {
                    let k = ((v - split) * 28.0).clamp(0.0, 1.0) * 0.72;
                    r = r * (1.0 - k) + shadow[0] * k;
                    g = g * (1.0 - k) + shadow[1] * k;
                    b = b * (1.0 - k) + shadow[2] * k;
                }

                // Subtle deterministic film grain
                let hash = ((x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263)) & 255) as f32 / 255.0;
                let grain = (hash - 0.5) * 0.032;

                let idx = (y * w + x) as usize * 4;
                rgba[idx] = ((r + grain).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[idx + 1] = ((g + grain).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[idx + 2] = ((b + grain).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[idx + 3] = 255;
            }
        }
        let palette = extract_palette_from_rgba(&rgba, w, h);
        guard.insert(
            t.id.clone(),
            Some(DecodedImage {
                width: w,
                height: h,
                rgba,
                palette,
            }),
        );
    }
}
