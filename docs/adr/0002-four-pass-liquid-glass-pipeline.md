# ADR 0002 — Four-Pass Liquid Glass Pipeline

- **Status:** Accepted
- **Date:** 2026-12-18

## Context

Flat semi-transparent UI rectangles look muddy over animated wallpapers and live video. Authentic smoked Liquid Glass requires real backdrop blur, subtle refractive edge bending, soft analytical drop shadows, and a crisp 1px top specular hairline.

## Decision

Implement a 4-pass GPU render pipeline in `src/render/mod.rs` before the `egui` overlay pass:
1. **`spatial_bg.wgsl`** → renders deep obsidian canvas, live 1280×720 video wallpaper with optical-flow parallax, perimeter ambient edge lighting, and side visualizers into an offscreen `scene_tex`.
2. **`blur.wgsl` (Pass A)** → downsamples `scene_tex` to 1/4 resolution with a Kawase blur tap pattern into `blur_a`.
3. **`blur.wgsl` (Pass B)** → second wider Kawase blur pass into `blur_b`.
4. **`liquid_glass.wgsl`** → composites `scene_tex` and `blur_b` for up to 8 registered glass panels (`GlassCollector`), applying SDF rounded-box anti-aliasing, floating drop shadows, bevel refraction, dark smoked obsidian tinting, and a 1px top specular hairline.
5. **`egui-wgpu` overlay** → draws crisp typography, icons, artwork, and custom controls over the composited glass panels.

## Consequences

- **Positive:** Real GPU `backdrop-filter: blur` at 60+ fps with minimal memory bandwidth (1/4-res blur targets) and uniform smoked-glass craft across every panel.
- **Negative:** Panel rectangles are collected during the `egui` pass and rendered in the glass pass; panel count is capped at 8 simultaneous glass surfaces per frame (sufficient for queue card, transport pill, settings drawer, source popover, and toast).
