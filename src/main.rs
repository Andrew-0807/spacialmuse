mod audio;
mod config;
mod fonts;
mod lyrics;
mod media;
mod palette;
mod platform;
mod render;
mod state;
mod ui;

use crate::state::{LyricStyle, PlayerStyle};
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut wallpaper_mode = false;
    let mut background_layer = false;
    let mut fullscreen = false;
    let mut initial_video: Option<PathBuf> = None;
    let mut initial_folder: Option<PathBuf> = None;
    let mut screenshot_out: Option<PathBuf> = None;
    let mut ss_width: u32 = 1600;
    let mut ss_height: u32 = 900;
    let mut ss_style: Option<PlayerStyle> = None;
    let mut ss_lyric_style: Option<LyricStyle> = None;
    let mut ss_clear_desk = false;
    let mut ss_settings = false;
    let mut ss_lyrics = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--wallpaper" | "-w" => wallpaper_mode = true,
            "--background" => {
                wallpaper_mode = true;
                background_layer = true;
            }
            "--fullscreen" | "-f" => fullscreen = true,
            "--video" => {
                if let Some(p) = args.next() {
                    initial_video = Some(PathBuf::from(p));
                }
            }
            "--folder" | "--music" => {
                if let Some(p) = args.next() {
                    initial_folder = Some(PathBuf::from(p));
                }
            }
            "--screenshot" => {
                if let Some(p) = args.next() {
                    screenshot_out = Some(PathBuf::from(p));
                }
            }
            "--size" => {
                if let Some(s) = args.next() {
                    if let Some((w, h)) = s.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                            ss_width = w;
                            ss_height = h;
                        }
                    }
                }
            }
            "--style" => {
                if let Some(s) = args.next() {
                    ss_style = match s.to_lowercase().as_str() {
                        "albums" => Some(PlayerStyle::Albums),
                        "arc" => Some(PlayerStyle::Arc),
                        "spotlight" => Some(PlayerStyle::Spotlight),
                        "pocket" => Some(PlayerStyle::Pocket),
                        _ => None,
                    };
                }
            }
            "--lyric-style" => {
                if let Some(s) = args.next() {
                    ss_lyric_style = match s.to_lowercase().as_str() {
                        "rise" => Some(LyricStyle::Rise),
                        "fisheye" => Some(LyricStyle::Fisheye),
                        "wave" => Some(LyricStyle::Wave),
                        "karaoke" => Some(LyricStyle::Karaoke),
                        _ => None,
                    };
                }
            }
            "--clear-desk" => ss_clear_desk = true,
            "--settings" => ss_settings = true,
            "--lyrics" => ss_lyrics = true,
            "--help" | "-h" => {
                print_help();
                return;
            }
            _ => {
                eprintln!("Unknown argument: {arg}");
                print_help();
                return;
            }
        }
    }

    if let Some(out_path) = screenshot_out {
        platform::headless::run_headless_screenshot(platform::headless::HeadlessOptions {
            out_path,
            width: ss_width,
            height: ss_height,
            style: ss_style,
            lyric_style: ss_lyric_style,
            clear_desk: ss_clear_desk,
            settings_open: ss_settings,
            show_lyrics: ss_lyrics,
            initial_video,
            initial_folder,
            frames: 34,
        });
        return;
    }

    if wallpaper_mode {
        #[cfg(target_os = "linux")]
        platform::wayland_layer::run_wayland_wallpaper(
            initial_video,
            initial_folder,
            background_layer,
        );
        // shortcut: Windows WorkerW and macOS kCGDesktopWindowLevel wallpaper hooks fall back to borderless fullscreen until native OS builds are added
        #[cfg(not(target_os = "linux"))]
        {
            let _ = background_layer;
            platform::window::run_window(initial_video, initial_folder, true);
        }
    } else {
        platform::window::run_window(initial_video, initial_folder, fullscreen);
    }
}

fn print_help() {
    println!(
        "SpacialMuse — GPU-accelerated spatial music wallpaper & reactive desktop companion\n\
         \n\
         USAGE:\n\
         \tspacialmuse [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \t-w, --wallpaper      Run as a live Wayland desktop wallpaper (wlr-layer-shell Bottom layer)\n\
         \t    --background     Run on Wayland Background layer (strictly behind desktop icons/docks)\n\
         \t-f, --fullscreen     Launch in borderless fullscreen window mode\n\
         \t    --video <PATH>   Load a local video file (.mp4/.webm/.mkv) as motion-reactive wallpaper\n\
         \t    --folder <DIR>   Load a local music/video folder into the queue\n\
         \t-h, --help           Show this help message\n\
         \n\
         HOTKEYS:\n\
         \tSpace: Play/Pause | Left/Right: Prev/Next | 1-4: Player Style\n\
         \tM: Clear Desk (Moon) | S: Settings | L: Lyrics | Q: Queue"
    );
}
