# ADR 0003 — Loopback HTTP Player Bridge

- **Status:** Accepted
- **Date:** 2026-12-18

## Context

Linux MPRIS2 (`playerctl`) exposes only the currently playing track's metadata and basic transport controls — it does not expose a player's real "Up Next" queue, clickable queue jumping, or Spotify Canvas video URLs, and it is Linux-only.

## Decision

Embed a zero-dependency loopback HTTP JSON bridge (`src/media/bridge.rs`) using `std::net::TcpListener` on `127.0.0.1:41937` (configurable via `SPACIALMUSE_BRIDGE_PORT`) with CORS and Private Network Access headers:
- `POST /v1/state` ingests live track, real queue, artwork URL, optional Canvas/video URL, optional synced lyrics, and playback state, returning any pending UI commands in the same response.
- `GET /v1/commands` drains queued commands (`play_pause`, `next`, `previous`, `seek`, `volume`, `set_repeat`, `play_queue_index`).
- `GET /v1/health` reports server readiness.

Ship two lightweight client hooks under `integrations/`:
- **Spotify Desktop (Spicetify)**: `integrations/spicetify/spacialmuse-bridge.js`
- **LastWave Desktop**: `integrations/lastwave/spacialmuse-bridge/`

If no bridge heartbeat arrives within 8 seconds, `MediaEngine` falls back automatically to MPRIS2, local files, or demo mode.

## Consequences

- **Positive:** Zero new Rust dependencies, identical protocol across Linux/Windows/macOS, real clickable queues, and automatic Spotify Canvas wallpaper streaming.
- **Negative:** Requires installing a lightweight extension/plugin in Spotify (Spicetify) or LastWave; bounded to loopback (`127.0.0.1`), 512 KB body cap, and `http://`/`https://` URL validation.
