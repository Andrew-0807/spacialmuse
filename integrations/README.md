# SpacialMuse Player Integrations

SpacialMuse runs a local loopback HTTP bridge on `http://127.0.0.1:41937` (override via `SPACIALMUSE_BRIDGE_PORT`).
When a player hook connects, SpacialMuse switches automatically from MPRIS to the bridge for **real Up Next queues, clickable queue jumping, Canvas/video wallpaper URLs, and bidirectional controls** on Linux, Windows, and macOS.

## 1. Local Spotify Desktop (Spicetify)

Copy `spicetify/spacialmuse-bridge.js` into your Spicetify `Extensions/` folder and apply:

```bash
cp integrations/spicetify/spacialmuse-bridge.js ~/.config/spicetify/Extensions/
spicetify config extensions spacialmuse-bridge.js
spicetify apply
```

- **Windows**: `%APPDATA%\spicetify\Extensions\spacialmuse-bridge.js`
- **macOS**: `~/.config/spicetify/Extensions/spacialmuse-bridge.js`

## 2. LastWave Desktop

Copy `integrations/lastwave/spacialmuse-bridge/` into your LastWave local plugins folder (`themes/spacialmuse-bridge`) and enable **SpacialMuse Bridge** in LastWave Settings → Plugins.
The plugin's `theme.css` is a no-op so it won't alter LastWave's appearance.
