// SpacialMuse Bridge for Spotify Desktop (Spicetify Extension)
// Streams live track, real Up Next queue, artwork, and Canvas URL to SpacialMuse
// over loopback HTTP (127.0.0.1:41937) and executes bidirectional controls.
(function spacialMuseBridge() {
  const BRIDGE_BASE = "http://127.0.0.1:41937";
  let connected = false;
  let lastPushAt = 0;
  let pollTimer = null;

  function resolveSpotifyImage(raw) {
    if (!raw || typeof raw !== "string") return null;
    if (raw.startsWith("https://") || raw.startsWith("http://")) return raw;
    if (raw.startsWith("spotify:image:")) {
      return "https://i.scdn.co/image/" + raw.slice("spotify:image:".length);
    }
    return null;
  }

  function extractArtists(item, meta) {
    if (Array.isArray(item?.artists) && item.artists.length > 0) {
      return item.artists.map((a) => a.name).filter(Boolean).join(", ");
    }
    if (meta?.artist_name) return meta.artist_name;
    if (item?.metadata?.artist_name) return item.metadata.artist_name;
    return "";
  }

  function normalizeTrack(entry) {
    if (!entry) return null;
    const item = entry.contextTrack || entry.track || entry;
    const meta = item.metadata || entry.metadata || {};
    const uri = item.uri || entry.uri || "";
    const title = item.name || meta.title || "";
    if (!title) return null;
    // Skip Spotify internal delimiters / ads
    if (uri.startsWith("spotify:delimiter") || uri.startsWith("spotify:ad:")) return null;

    const artRaw =
      meta.image_xlarge_url ||
      meta.image_large_url ||
      meta.image_url ||
      item.images?.[0]?.url ||
      item.album?.images?.[0]?.url ||
      null;

    const durationMs =
      Number(item.duration?.milliseconds) ||
      Number(meta.duration) ||
      Number(item.duration_ms) ||
      0;

    const canvasUrl =
      meta["canvas.url"] ||
      meta.canvas_url ||
      item.canvas?.url ||
      null;

    return {
      id: uri || title,
      uri: uri || null,
      title,
      artist: extractArtists(item, meta),
      album: meta.album_title || item.album?.name || "",
      genre: "",
      duration_ms: durationMs,
      artwork_url: resolveSpotifyImage(artRaw),
      canvas_url: typeof canvasUrl === "string" && canvasUrl.startsWith("http") ? canvasUrl : null,
    };
  }

  function buildPayload() {
    const P = Spicetify.Player;
    const Q = Spicetify.Queue;
    const currentRaw = P.data?.item || Q?.track?.contextTrack || Q?.track;
    const active = normalizeTrack(currentRaw);
    if (!active) return null;

    const queue = [active];
    const seen = new Set([active.uri || active.title]);
    const upcoming = Q?.nextTracks || P.data?.next_tracks || [];
    for (const raw of upcoming) {
      if (queue.length >= 20) break;
      const t = normalizeTrack(raw);
      if (!t) continue;
      const key = t.uri || t.title;
      if (seen.has(key)) continue;
      seen.add(key);
      queue.push(t);
    }

    return {
      source: "Spotify",
      is_playing: P.isPlaying(),
      volume: typeof P.getVolume === "function" ? P.getVolume() : 0.85,
      position_ms: Math.max(0, Math.floor(P.getProgress() || 0)),
      repeat: typeof P.getRepeat === "function" ? P.getRepeat() > 0 : false,
      active_index: 0,
      track: active,
      queue,
    };
  }

  async function executeCommands(commands) {
    if (!Array.isArray(commands) || commands.length === 0) return;
    const P = Spicetify.Player;
    for (const cmd of commands) {
      try {
        switch (cmd.action) {
          case "play_pause":
            P.togglePlay();
            break;
          case "next":
            P.next();
            break;
          case "previous":
            P.back();
            break;
          case "seek":
            if (typeof cmd.position_ms === "number") P.seek(cmd.position_ms);
            break;
          case "volume":
            if (typeof cmd.volume === "number" && typeof P.setVolume === "function") {
              P.setVolume(Math.max(0, Math.min(1, cmd.volume)));
            }
            break;
          case "set_repeat":
            if (typeof P.setRepeat === "function") P.setRepeat(cmd.repeat ? 1 : 0);
            break;
          case "play_queue_index":
            if (cmd.uri) {
              const api = Spicetify.Platform?.PlayerAPI;
              if (api && typeof api.skipToNext === "function" && cmd.index > 0) {
                const target = (Spicetify.Queue?.nextTracks || []).find(
                  (x) => (x?.contextTrack?.uri || x?.uri) === cmd.uri
                );
                if (target?.contextTrack) {
                  await api.skipToNext(target.contextTrack);
                  break;
                }
              }
              if (typeof P.playUri === "function") {
                P.playUri(cmd.uri);
              }
            }
            break;
        }
      } catch (_) {}
    }
    setTimeout(() => pushState(true), 120);
  }

  async function pushState(force = false) {
    const now = Date.now();
    if (!force && now - lastPushAt < 250) return;
    lastPushAt = now;

    const payload = buildPayload();
    if (!payload) return;

    try {
      const resp = await fetch(`${BRIDGE_BASE}/v1/state`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      if (resp.ok) {
        connected = true;
        const data = await resp.json();
        await executeCommands(data.commands);
      } else {
        connected = false;
      }
    } catch (_) {
      connected = false;
    }
  }

  async function pollCommands() {
    if (!connected) {
      await pushState(true);
    } else {
      try {
        const resp = await fetch(`${BRIDGE_BASE}/v1/commands`);
        if (resp.ok) {
          const data = await resp.json();
          await executeCommands(data.commands);
        } else {
          connected = false;
        }
      } catch (_) {
        connected = false;
      }
    }
    pollTimer = setTimeout(pollCommands, connected ? 300 : 2500);
  }

  function init() {
    if (!window.Spicetify?.Player || !window.Spicetify?.Queue) {
      setTimeout(init, 350);
      return;
    }

    Spicetify.Player.addEventListener("songchange", () => pushState(true));
    Spicetify.Player.addEventListener("onplaypause", () => pushState(true));
    Spicetify.Player.addEventListener("onprogress", () => {
      if (connected && Date.now() - lastPushAt > 1200) pushState(false);
    });

    // Heartbeat so SpacialMuse always receives fresh queue/progress updates
    setInterval(() => {
      if (connected) pushState(false);
    }, 1500);

    if (pollTimer) clearTimeout(pollTimer);
    pollCommands();
  }

  init();
})();
