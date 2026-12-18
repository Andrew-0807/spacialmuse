# PRD 0001 — SpacialMuse

- **Status:** Implemented (v0.1.0)
- **Date:** 2026-12-18

## 1. Problem

Desktop music players trap playback inside a standard application window and leave the desktop wallpaper static. Existing ambient visualizers either rely on heavy Chromium/Electron runtimes, lack real queue visibility for external players like Spotify or LastWave, or wash the UI in low-contrast neon effects that make controls hard to read.

## 2. Goals

1. **Native GPU performance**: Render a 60+ fps ambient music wallpaper and reactive glass player in Rust (`wgpu` + WGSL) with low memory overhead and zero Electron runtime.
2. **Universal playback pickup**: Connect seamlessly to local Spotify Desktop (via Spicetify), LastWave Desktop (via plugin), any Linux MPRIS2 player, or local audio/video files.
3. **Real Up Next queues & bidirectional control**: Display the actual upcoming queue and allow clicking any track to jump directly, plus play/pause, seek, volume, and repeat.
4. **Spatial 3D Liquid Glass UI**: Pair a calm dark obsidian canvas and album-reactive perimeter edge lighting with dark translucent smoked-glass chrome, 3D perspective Cover Flow, split synced lyrics, and side-by-side HSV color wheels.
5. **Cross-platform core**: Keep rendering, audio FFT, lyrics, and the local HTTP bridge platform-agnostic so Windows and macOS native desktop-layer hooks can drop in cleanly alongside Linux Wayland `wlr-layer-shell`.

## 3. Non-Goals

- In-app streaming account login or DRM audio decryption (delegated to Spotify, LastWave, or local files).
- Built-in 10-band audio DSP/EQ or multi-monitor independent wallpaper toggles (deferred to a future milestone).

## 4. Core User Flows

| Flow | Trigger | Expected Result |
| --- | --- | --- |
| Live wallpaper playback | Launch `spacialmuse` (or `--wallpaper`) while playing music | Picks up active track, real queue, artwork palette, and PipeWire FFT spectrum automatically |
| 3D Cover Flow browsing | Scroll/click cards in `Albums` style | Smooth 5-card perspective stack; clicking a card jumps playback |
| Split Lyrics mode | Press `L` or click Lyrics icon | Hero card shifts left and tilts in 3D while synced lyrics animate beside it; right-click opens `±50ms`/`±250ms` timing nudge |
| Custom 2-color lighting | Open Settings (`S`), disable `Use artwork colors`, drag Primary/Secondary wheels | Perimeter edge light and starfield melt smoothly to the chosen colors |
| Clear Desk mode | Press `M` or click Moon icon | Fades chrome away, leaving live wallpaper/video + centered lyrics + minimal Restore pill |
| Video wallpaper | Drop `.mp4`/`.webm`/`.mkv` onto window or receive Spotify Canvas URL | Streams 1280×720 frames via `ffmpeg` with optical-flow reactive parallax and 4-edge color sampling |

## 5. Technical Constraints & Security

- Loopback bridge binds strictly to `127.0.0.1` (default port `41937`), caps request bodies at 512 KB, and validates `http://`/`https://` schemes for artwork and Canvas URLs.
- Linux-only Wayland crates (`smithay-client-toolkit`, `wayland-client`) are gated behind `[target.'cfg(target_os = "linux")'.dependencies]`.
- Settings persist locally to the standard OS config directory (`dirs::config_dir`).

## 6. Verification & Acceptance Criteria

- All unit tests pass (`cargo test --offline`) covering HTTP bridge round-trips, URL sanitization, LRC parsing, palette extraction, FFT bands, optical flow, and config persistence.
- Headless offscreen PNG renders (`--screenshot`) verify visual layout across Albums, Split Lyrics, Settings, and Clear Desk states with zero compiler warnings.
