# ADR 0001 — Rust, wgpu, and egui Stack

- **Status:** Accepted
- **Date:** 2026-12-18

## Context

SpacialMuse runs continuously as an interactive desktop wallpaper and floating music HUD. It needs custom full-screen fragment shaders (spatial aurora, optical-flow video parallax, Kawase blur, SDF frosted glass), real-time 64-band FFT audio analysis, and native Wayland `wlr-layer-shell` integration while staying portable to Windows and macOS.

## Decision

Build the application in pure Rust using:
- `wgpu 23` + custom WGSL shaders for cross-platform GPU rendering (Vulkan on Linux, DX12/Vulkan on Windows, Metal on macOS).
- `egui 0.30` (`egui-wgpu` + `egui-winit`) for immediate-mode custom vector controls, typography, and hit-testing over the GPU backdrop.
- `rustfft` + `rodio` for audio FFT and local playback.
- `smithay-client-toolkit` / `wayland-client` gated under `[target.'cfg(target_os = "linux")'.dependencies]` for Wayland desktop-layer wallpaper mode.

## Consequences

- **Positive:** Single stripped native binary, low idle RAM/CPU, full control over GPU blur/refraction passes, and zero browser/Electron runtime overhead.
- **Negative:** Custom UI widgets (iOS toggles, circular HSV color wheels, 3D perspective Cover Flow) must be painted directly via `egui::Painter` instead of using HTML/CSS.
- **Note:** Struct field drop order in `GpuWindowState` and `WallpaperState` must keep `wgpu::Surface` before the native window/layer handle so Vulkan destroys the swapchain before the Wayland surface.
