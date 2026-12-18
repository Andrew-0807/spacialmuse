# SpacialMuse

GPU-accelerated spatial music wallpaper and dark smoked Liquid Glass desktop player written in Rust (`wgpu` + WGSL + `egui`).

![SpacialMuse Spatial 3D Cover Flow](docs/assets/albums.png)

## Features

- **4-Pass GPU Rendering Pipeline**: Deep obsidian spatial canvas, live 1280×720 motion-following video wallpaper (with optical-flow parallax), beat-reactive perimeter ambient lighting, 2-pass Kawase blur, and SDF dark translucent Liquid Glass panels.
- **Spatial 3D Layout**: 5-card perspective Cover Flow, curved floating left queue rail, giant thin Lock Screen clock, multi-plane cursor parallax, and smooth spring split choreography for synced lyrics.
- **Live Audio & Media**:
  - **Loopback HTTP Bridge (`127.0.0.1:41937`)**: Real Up Next queues, clickable queue jumping, Canvas/video wallpaper streaming, and bidirectional controls for **Spotify Desktop (Spicetify)** and **LastWave Desktop** (see [integrations/README.md](integrations/README.md)).
  - **MPRIS2 Fallback**: Automatic detection and controls for any playing Linux media app via `playerctl`.
  - **Local Audio & Video**: Drag-and-drop audio folders (`.mp3`, `.flac`, `.ogg`, `.wav`) or video wallpapers (`.mp4`, `.webm`, `.mkv`), plus PipeWire/Pulse system monitor FFT spectrum capture.
- **Synced Lyrics & iOS-Style Controls**: LRCLIB + local `.lrc` sync with genre-adaptive system typography, timing nudge (`±50ms` / `±250ms`), interactive side-by-side HSV color wheels, and `Use artwork colors` toggle.
- **Wayland Wallpaper Mode**: Native `zwlr_layer_shell_v1` desktop background support (`--wallpaper`) on Linux, with platform crates gated under `#[cfg(target_os = "linux")]` for Windows/macOS portability.

![SpacialMuse Settings & Color Wheels](docs/assets/settings.png)

## Quick Start

```bash
cargo build --release
./target/release/spacialmuse
```

### Modes & Shortcuts

- `./target/release/spacialmuse --wallpaper` — Run on the Wayland desktop background layer (`wlr-layer-shell`).
- `./target/release/spacialmuse --screenshot out.png --size 1440x900` — Headless offscreen GPU render.
- **Shortcuts**: `Space` Play/Pause · `←`/`→` Prev/Next · `L` Split Lyrics · `M` Clear Desk · `S` Settings · `1`–`4` Player Styles.

## Documentation

- **PRD**: [docs/prd/0001-spacialmuse-prd.md](docs/prd/0001-spacialmuse-prd.md)
- **ADRs**:
  - [ADR 0001 — Rust, wgpu, and egui Stack](docs/adr/0001-rust-wgpu-egui-stack.md)
  - [ADR 0002 — Four-Pass Liquid Glass Pipeline](docs/adr/0002-four-pass-liquid-glass-pipeline.md)
  - [ADR 0003 — Loopback HTTP Player Bridge](docs/adr/0003-loopback-http-bridge.md)
  - [ADR 0004 — Headless Offscreen Verification](docs/adr/0004-headless-offscreen-verification.md)
- **Player Integrations**: [integrations/README.md](integrations/README.md)
