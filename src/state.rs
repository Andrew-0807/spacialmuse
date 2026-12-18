use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerStyle {
    Albums,
    Arc,
    Spotlight,
    Pocket,
}

impl PlayerStyle {
    pub const ALL: [PlayerStyle; 4] = [
        PlayerStyle::Albums,
        PlayerStyle::Arc,
        PlayerStyle::Spotlight,
        PlayerStyle::Pocket,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Albums => "Albums",
            Self::Arc => "Arc",
            Self::Spotlight => "Spotlight",
            Self::Pocket => "Pocket",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricStyle {
    Rise,
    Fisheye,
    Wave,
    Karaoke,
}

impl LyricStyle {
    pub const ALL: [LyricStyle; 4] = [
        LyricStyle::Rise,
        LyricStyle::Fisheye,
        LyricStyle::Wave,
        LyricStyle::Karaoke,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rise => "Rise",
            Self::Fisheye => "Fisheye",
            Self::Wave => "Wave",
            Self::Karaoke => "Karaoke",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackgroundMode {
    Auto,
    SpatialShader,
    VideoWallpaper,
}

impl BackgroundMode {
    pub const ALL: [BackgroundMode; 3] = [
        BackgroundMode::Auto,
        BackgroundMode::SpatialShader,
        BackgroundMode::VideoWallpaper,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::SpatialShader => "Spatial Mesh",
            Self::VideoWallpaper => "Video",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GenreFontMode {
    Auto,
    DisplaySans,
    EditorialSerif,
    ImpactCondensed,
    TechMono,
}

impl GenreFontMode {
    pub const ALL: [GenreFontMode; 5] = [
        GenreFontMode::Auto,
        GenreFontMode::DisplaySans,
        GenreFontMode::EditorialSerif,
        GenreFontMode::ImpactCondensed,
        GenreFontMode::TechMono,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Genre)",
            Self::DisplaySans => "Pop / Sans",
            Self::EditorialSerif => "Acoustic / Serif",
            Self::ImpactCondensed => "Hip-Hop / Bold",
            Self::TechMono => "Lo-Fi / Mono",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub edge_light_enabled: bool,
    pub edge_thickness: f32,
    pub edge_intensity: f32,
    pub side_visualizer: bool,
    #[serde(default = "default_true")]
    pub use_artwork_colors: bool,
    #[serde(default = "default_custom_primary")]
    pub custom_primary: [f32; 3],
    #[serde(default = "default_custom_secondary")]
    pub custom_secondary: [f32; 3],
    #[serde(default = "default_true")]
    pub show_clock: bool,
    pub background_mode: BackgroundMode,
    pub player_style: PlayerStyle,
    pub lyric_style: LyricStyle,
    pub show_lyrics: bool,
    pub show_queue: bool,
    pub genre_font_mode: GenreFontMode,
    pub idle_throttle: bool,
    pub clear_desk: bool,
    pub preferred_source: String,
    pub last_local_dir: Option<PathBuf>,
    pub last_video_path: Option<PathBuf>,
    pub timing_offsets_ms: HashMap<String, i64>,
    pub liked_tracks: HashSet<String>,
}

fn default_true() -> bool {
    true
}

fn default_custom_primary() -> [f32; 3] {
    [0.88, 0.22, 0.78]
}

fn default_custom_secondary() -> [f32; 3] {
    [0.12, 0.78, 0.96]
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            edge_light_enabled: true,
            edge_thickness: 0.14,
            edge_intensity: 0.92,
            side_visualizer: true,
            use_artwork_colors: true,
            custom_primary: default_custom_primary(),
            custom_secondary: default_custom_secondary(),
            show_clock: true,
            background_mode: BackgroundMode::Auto,
            player_style: PlayerStyle::Albums,
            lyric_style: LyricStyle::Rise,
            show_lyrics: false,
            show_queue: true,
            genre_font_mode: GenreFontMode::Auto,
            idle_throttle: true,
            clear_desk: false,
            preferred_source: "auto".to_string(),
            last_local_dir: None,
            last_video_path: None,
            timing_offsets_ms: HashMap::new(),
            liked_tracks: HashSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub artwork_url: Option<String>,
    pub local_path: Option<PathBuf>,
    pub video_path: Option<PathBuf>,
    pub source: String,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            id: "demo-1".to_string(),
            title: "Midnight Telemetry".to_string(),
            artist: "SpacialMuse Studio".to_string(),
            album: "Neon Horizon".to_string(),
            genre: "Electronic Pop".to_string(),
            duration_ms: 214_000,
            position_ms: 0,
            artwork_url: None,
            local_path: None,
            video_path: None,
            source: "Demo".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub primary: [f32; 3],
    pub secondary: [f32; 3],
    pub accent: [f32; 3],
    pub glow: [f32; 3],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            primary: [0.35, 0.24, 0.88],
            secondary: [0.08, 0.62, 0.85],
            accent: [0.95, 0.34, 0.68],
            glow: [0.48, 0.61, 1.0],
        }
    }
}

impl Palette {
    pub fn lerp(self, target: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix3 = |a: [f32; 3], b: [f32; 3]| {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        };
        Self {
            primary: mix3(self.primary, target.primary),
            secondary: mix3(self.secondary, target.secondary),
            accent: mix3(self.accent, target.accent),
            glow: mix3(self.glow, target.glow),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AudioFeatures {
    pub bands: [f32; 64],
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub beat_impulse: f32,
    pub energy: f32,
    pub is_live_capture: bool,
}

impl Default for AudioFeatures {
    fn default() -> Self {
        Self {
            bands: [0.0; 64],
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            beat_impulse: 0.0,
            energy: 0.0,
            is_live_capture: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VideoMotion {
    pub flow_x: f32,
    pub flow_y: f32,
    pub motion_energy: f32,
    pub has_video: bool,
    pub edge_top: [f32; 3],
    pub edge_bottom: [f32; 3],
    pub edge_left: [f32; 3],
    pub edge_right: [f32; 3],
}

impl Default for VideoMotion {
    fn default() -> Self {
        Self {
            flow_x: 0.0,
            flow_y: 0.0,
            motion_energy: 0.0,
            has_video: false,
            edge_top: [0.35, 0.24, 0.88],
            edge_bottom: [0.08, 0.62, 0.85],
            edge_left: [0.95, 0.34, 0.68],
            edge_right: [0.48, 0.61, 1.0],
        }
    }
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
    pub adlib: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LyricsState {
    pub track_key: String,
    pub lines: Vec<LyricLine>,
    pub synced: bool,
    pub loading: bool,
    pub source_label: String,
}

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
        }
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0005, 0.05);
        let force = (self.target - self.value) * self.stiffness;
        let damp = -self.velocity * self.damping;
        self.velocity += (force + damp) * dt;
        self.value += self.velocity * dt;
    }
}

pub struct UiAnimations {
    pub activity: f32,
    pub chrome_opacity: Spring,
    pub cover_index: Spring,
    pub lyric_scroll: Spring,
    pub lyrics_split: Spring,
    pub bob_phase: f32,
    pub settings_open: bool,
    pub timing_popup_open: bool,
    pub source_popup_open: bool,
    pub local_path_input: String,
    pub status_toast: Option<(String, Instant)>,
}

impl Default for UiAnimations {
    fn default() -> Self {
        Self {
            activity: 1.0,
            chrome_opacity: Spring::new(1.0, 180.0, 22.0),
            cover_index: Spring::new(0.0, 190.0, 22.0),
            lyric_scroll: Spring::new(0.0, 150.0, 20.0),
            lyrics_split: Spring::new(0.0, 140.0, 20.0),
            bob_phase: 0.0,
            settings_open: false,
            timing_popup_open: false,
            source_popup_open: false,
            local_path_input: String::new(),
            status_toast: None,
        }
    }
}
