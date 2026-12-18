// SpacialMuse Bridge for LastWave Desktop (apiVersion: 1 plugin)
// Streams live track, Up Next queue, artwork, and video/canvas URL to SpacialMuse
// over loopback HTTP (127.0.0.1:41937) and executes bidirectional playback controls.
(function spacialMuseLastWaveBridge() {
  const BRIDGE_BASE = "http://127.0.0.1:41937";
  let connected = false;
  let lastPushAt = 0;

  function toMs(val) {
    const n = Number(val);
    if (!Number.isFinite(n) || n <= 0) return 0;
    // Heuristic: LastWave / HTML5 audio often reports seconds (< 10000) vs ms
    return n < 10000 ? Math.round(n * 1000) : Math.round(n);
  }

  function normalizeTrack(raw) {
    if (!raw || typeof raw !== "object") return null;
    const title = raw.title || raw.name || "";
    if (!title) return null;

    let artist = "";
    if (typeof raw.artist === "string") artist = raw.artist;
    else if (typeof raw.author === "string") artist = raw.author;
    else if (Array.isArray(raw.artists)) {
      artist = raw.artists.map((a) => (typeof a === "string" ? a : a?.name)).filter(Boolean).join(", ");
    }

    const art =
      raw.artworkUrl ||
      raw.artwork_url ||
      raw.thumbnail ||
      raw.cover ||
      raw.thumbnails?.[raw.thumbnails.length - 1]?.url ||
      null;

    const canvas =
      raw.canvasUrl ||
      raw.canvas_url ||
      raw.videoUrl ||
      raw.video_url ||
      null;

    const uri = raw.id || raw.videoId || raw.uri || title;
    return {
      id: String(uri),
      uri: String(uri),
      title: String(title),
      artist,
      album: String(raw.album?.name || raw.album || ""),
      genre: String(raw.genre || ""),
      duration_ms: toMs(raw.durationMs ?? raw.duration_ms ?? raw.duration ?? raw.lengthSeconds ?? 0),
      artwork_url: typeof art === "string" && art.startsWith("http") ? art : null,
      canvas_url: typeof canvas === "string" && canvas.startsWith("http") ? canvas : null,
    };
  }

  function readLastWaveState() {
    const LW = window.LastWave;
    const player = LW?.player || LW?.playback || LW?.state?.player || LW;
    const rawTrack =
      player?.currentTrack ||
      player?.track ||
      LW?.state?.currentTrack ||
      LW?.state?.track ||
      null;

    let active = normalizeTrack(rawTrack);

    // Fallback to browser MediaSession metadata if LastWave API shape differs
    if (!active && navigator.mediaSession?.metadata?.title) {
      const m = navigator.mediaSession.metadata;
      const art = m.artwork?.[m.artwork.length - 1]?.src || null;
      active = {
        id: `${m.artist || ""}:${m.title}`,
        uri: null,
        title: m.title,
        artist: m.artist || "",
        album: m.album || "",
        genre: "",
        duration_ms: 0,
        artwork_url: art && art.startsWith("http") ? art : null,
        canvas_url: null,
      };
    }
    if (!active) return null;

    const rawQueue =
      LW?.queue?.tracks ||
      LW?.queue?.items ||
      (Array.isArray(LW?.queue) ? LW.queue : null) ||
      player?.queue ||
      LW?.state?.queue ||
      [];

    const queue = [];
    let activeIndex = Number(LW?.queue?.currentIndex ?? LW?.queue?.index ?? player?.queueIndex ?? 0);
    if (Array.isArray(rawQueue) && rawQueue.length > 0) {
      for (const item of rawQueue.slice(0, 24)) {
        const t = normalizeTrack(item);
        if (t) queue.push(t);
      }
    }
    if (queue.length === 0) {
      queue.push(active);
      activeIndex = 0;
    } else {
      const found = queue.findIndex((q) => q.id === active.id || q.title === active.title);
      if (found >= 0) activeIndex = found;
      else {
        queue.unshift(active);
        activeIndex = 0;
      }
    }

    const audioEl = document.querySelector("audio, video");
    const isPlaying =
      typeof player?.isPlaying === "boolean"
        ? player.isPlaying
        : typeof LW?.state?.isPlaying === "boolean"
        ? LW.state.isPlaying
        : audioEl
        ? !audioEl.paused
        : navigator.mediaSession?.playbackState === "playing";

    const posMs = toMs(
      player?.currentTime ??
        player?.position ??
        LW?.state?.currentTime ??
        audioEl?.currentTime ??
        0
    );
    if (!active.duration_ms && audioEl?.duration) {
      active.duration_ms = toMs(audioEl.duration);
    }

    const volume =
      typeof player?.volume === "number"
        ? player.volume > 1
          ? player.volume / 100
          : player.volume
        : typeof audioEl?.volume === "number"
        ? audioEl.volume
        : 0.85;

    return {
      source: "LastWave",
      is_playing: Boolean(isPlaying),
      volume: Math.max(0, Math.min(1, volume)),
      position_ms: posMs,
      repeat: Boolean(player?.repeat && player.repeat !== "off"),
      active_index: Math.max(0, Math.min(activeIndex, queue.length - 1)),
      track: active,
      queue,
    };
  }

  async function executeCommands(commands) {
    if (!Array.isArray(commands) || commands.length === 0) return;
    const LW = window.LastWave;
    const player = LW?.player || LW?.playback || LW;
    const audioEl = document.querySelector("audio, video");

    for (const cmd of commands) {
      try {
        switch (cmd.action) {
          case "play_pause":
            if (typeof player?.togglePlay === "function") player.togglePlay();
            else if (typeof player?.toggle === "function") player.toggle();
            else if (audioEl) audioEl.paused ? audioEl.play() : audioEl.pause();
            break;
          case "next":
            if (typeof player?.next === "function") player.next();
            break;
          case "previous":
            if (typeof player?.previous === "function") player.previous();
            else if (typeof player?.prev === "function") player.prev();
            break;
          case "seek":
            if (typeof cmd.position_ms === "number") {
              if (typeof player?.seek === "function") player.seek(cmd.position_ms / 1000);
              else if (audioEl) audioEl.currentTime = cmd.position_ms / 1000;
            }
            break;
          case "volume":
            if (typeof cmd.volume === "number") {
              if (typeof player?.setVolume === "function") player.setVolume(cmd.volume);
              else if (audioEl) audioEl.volume = Math.max(0, Math.min(1, cmd.volume));
            }
            break;
          case "play_queue_index":
            if (typeof LW?.queue?.playIndex === "function") LW.queue.playIndex(cmd.index);
            else if (typeof player?.playIndex === "function") player.playIndex(cmd.index);
            else if (cmd.uri && typeof player?.playTrack === "function") player.playTrack(cmd.uri);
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

    const payload = readLastWaveState();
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

  async function pollLoop() {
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
    setTimeout(pollLoop, connected ? 300 : 2500);
  }

  function init() {
    const LW = window.LastWave;
    if (typeof LW?.on === "function") {
      LW.on("trackChange", () => pushState(true));
      LW.on("stateChange", () => pushState(true));
      LW.on("queueChange", () => pushState(true));
    } else if (typeof LW?.subscribe === "function") {
      LW.subscribe(() => pushState(false));
    }
    setInterval(() => {
      if (connected) pushState(false);
    }, 1200);
    pollLoop();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
