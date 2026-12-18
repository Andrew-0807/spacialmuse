use crate::state::Track;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct MprisSnapshot {
    pub players: Vec<String>,
    pub active_player: Option<String>,
    pub track: Option<Track>,
    pub is_playing: bool,
    pub volume: f32,
}

pub fn list_players() -> Vec<String> {
    let Ok(out) = Command::new("playerctl").arg("-l").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

pub fn poll_mpris(preferred: &str) -> MprisSnapshot {
    let players = list_players();
    if players.is_empty() {
        return MprisSnapshot {
            players,
            active_player: None,
            track: None,
            is_playing: false,
            volume: 0.85,
        };
    }

    // Pick preferred player if present; else prefer one currently Playing; else first
    let chosen = if preferred != "auto" && preferred != "local" && preferred != "demo" {
        players
            .iter()
            .find(|p| p.eq_ignore_ascii_case(preferred) || p.starts_with(preferred))
            .cloned()
    } else {
        players
            .iter()
            .find(|p| player_status(p) == "Playing")
            .or_else(|| players.first())
            .cloned()
    };

    let Some(player) = chosen else {
        return MprisSnapshot {
            players,
            active_player: None,
            track: None,
            is_playing: false,
            volume: 0.85,
        };
    };

    let status = player_status(&player);
    let is_playing = status == "Playing";

    let fmt = "{{title}}\t{{artist}}\t{{album}}\t{{mpris:artUrl}}\t{{mpris:length}}\t{{position}}\t{{xesam:genre}}";
    let Ok(out) = Command::new("playerctl")
        .args(["-p", &player, "metadata", "--format", fmt])
        .output()
    else {
        return MprisSnapshot {
            players,
            active_player: Some(player),
            track: None,
            is_playing,
            volume: 0.85,
        };
    };

    if !out.status.success() {
        return MprisSnapshot {
            players,
            active_player: Some(player),
            track: None,
            is_playing,
            volume: 0.85,
        };
    }

    let line = String::from_utf8_lossy(&out.stdout);
    let parts: Vec<&str> = line.trim_end_matches('\n').split('\t').collect();
    let title = parts.first().copied().unwrap_or("").trim();
    if title.is_empty() {
        return MprisSnapshot {
            players,
            active_player: Some(player),
            track: None,
            is_playing,
            volume: 0.85,
        };
    }

    let artist = parts.get(1).copied().unwrap_or("Unknown Artist").trim();
    let album = parts.get(2).copied().unwrap_or("").trim();
    let art = parts.get(3).copied().unwrap_or("").trim();
    let length_us: u64 = parts.get(4).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let pos_us: u64 = parts.get(5).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let genre = parts.get(6).copied().unwrap_or("").trim();

    let volume = Command::new("playerctl")
        .args(["-p", &player, "volume"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f32>().ok())
        .unwrap_or(0.85)
        .clamp(0.0, 1.0);

    let track = Track {
        id: format!("mpris:{player}:{artist}:{title}"),
        title: title.to_string(),
        artist: if artist.is_empty() { "Unknown Artist".into() } else { artist.to_string() },
        album: album.to_string(),
        genre: genre.to_string(),
        duration_ms: length_us / 1000,
        position_ms: pos_us / 1000,
        artwork_url: if art.is_empty() { None } else { Some(art.to_string()) },
        local_path: None,
        video_path: None,
        source: pretty_player_name(&player),
    };

    MprisSnapshot {
        players,
        active_player: Some(player),
        track: Some(track),
        is_playing,
        volume,
    }
}

fn player_status(player: &str) -> String {
    Command::new("playerctl")
        .args(["-p", player, "status"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn send_command(player: &str, args: &[&str]) {
    let mut cmd = Command::new("playerctl");
    cmd.arg("-p").arg(player);
    for a in args {
        cmd.arg(a);
    }
    let _ = cmd.spawn();
}

pub fn pretty_player_name(raw: &str) -> String {
    let base = raw.split('.').next().unwrap_or(raw);
    let mut chars = base.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => raw.to_string(),
    }
}
