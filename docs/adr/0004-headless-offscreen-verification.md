# ADR 0004 — Headless Offscreen Verification

- **Status:** Accepted
- **Date:** 2026-12-18

## Context

Iterating on shaders, typography, and layout by repeatedly spawning a live fullscreen window interrupts the user's desktop and makes visual regression checking slow and inconsistent.

## Decision

Provide a headless offscreen `wgpu` rendering mode (`src/platform/headless.rs`) invoked via CLI:

```bash
./target/release/spacialmuse --screenshot out.png --size 1440x900 [--style albums|arc|spotlight|pocket] [--lyrics] [--settings] [--clear-desk] [--video path.mp4]
```

It creates an offscreen `Rgba8UnormSrgb` texture, runs the exact same 4-pass GPU + `egui` pipeline as the live app, steps animations deterministically, and copies the framebuffer to PNG.

## Consequences

- **Positive:** Enables rapid, non-intrusive visual inspection and automated regression checks even without a Wayland/X11 display server.
- **Negative:** Pointer-hover effects (such as live cursor parallax) evaluate at neutral center in headless captures and still require a quick live pass to verify cursor feel.
