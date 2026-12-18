use crate::state::{LyricLine, LyricsState, Track};
use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

pub fn fetch_lyrics_async(track: Track, target: Arc<Mutex<LyricsState>>) {
    let key = format!("{}::{}", track.artist, track.title);
    {
        let mut guard = target.lock().unwrap();
        if guard.track_key == key && !guard.lines.is_empty() {
            return;
        }
        *guard = LyricsState {
            track_key: key.clone(),
            lines: Vec::new(),
            synced: false,
            loading: true,
            source_label: "Searching...".into(),
        };
    }

    // Demo tracks get instant curated synced lyrics
    if track.source == "Demo" {
        let lines = demo_lyrics_for(&track.id);
        let mut guard = target.lock().unwrap();
        if guard.track_key == key {
            guard.lines = lines;
            guard.synced = true;
            guard.loading = false;
            guard.source_label = "Synced Demo".into();
        }
        return;
    }

    thread::Builder::new()
        .name("lyrics-fetch".into())
        .spawn(move || {
            // 1. Check sibling .lrc file for local tracks
            if let Some(ref local) = track.local_path {
                if let Some(lines) = load_local_lrc(local) {
                    let mut guard = target.lock().unwrap();
                    if guard.track_key == key {
                        guard.lines = lines;
                        guard.synced = true;
                        guard.loading = false;
                        guard.source_label = "Local .lrc".into();
                    }
                    return;
                }
            }

            // 2. Query LRCLIB public API (free, no key)
            let fetched = query_lrclib(&track.artist, &track.title, &track.album);
            let mut guard = target.lock().unwrap();
            if guard.track_key != key {
                return;
            }
            guard.loading = false;
            match fetched {
                Some((lines, synced)) if !lines.is_empty() => {
                    guard.lines = lines;
                    guard.synced = synced;
                    guard.source_label = if synced { "LRCLIB Synced" } else { "LRCLIB Plain" }.into();
                }
                _ => {
                    guard.lines.clear();
                    guard.synced = false;
                    guard.source_label = "Instrumental / No Lyrics".into();
                }
            }
        })
        .ok();
}

fn load_local_lrc(audio_path: &Path) -> Option<Vec<LyricLine>> {
    let lrc_path = audio_path.with_extension("lrc");
    let text = fs::read_to_string(lrc_path).ok()?;
    let lines = parse_lrc(&text);
    if lines.is_empty() { None } else { Some(lines) }
}

fn query_lrclib(artist: &str, title: &str, album: &str) -> Option<(Vec<LyricLine>, bool)> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(5))
        .user_agent("SpacialMuse/0.1 (Linux Desktop Companion)")
        .build();

    let mut req = agent
        .get("https://lrclib.net/api/get")
        .query("artist_name", artist)
        .query("track_name", title);
    if !album.is_empty() && album != "Local Folder" {
        req = req.query("album_name", album);
    }

    let resp = req.call().ok()?;
    let body: LrcLibResponse = resp.into_json().ok()?;

    if let Some(synced) = body.synced_lyrics {
        let lines = parse_lrc(&synced);
        if !lines.is_empty() {
            return Some((lines, true));
        }
    }
    if let Some(plain) = body.plain_lyrics {
        let lines: Vec<LyricLine> = plain
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .enumerate()
            .map(|(i, l)| {
                let (main, adlib) = split_adlib(l);
                LyricLine {
                    time_ms: i as u64 * 4000,
                    text: main,
                    adlib,
                }
            })
            .collect();
        if !lines.is_empty() {
            return Some((lines, false));
        }
    }
    None
}

/// Parses standard LRC timestamps `[mm:ss.xx]` or `[mm:ss.xxx]` and extracts trailing/embedded adlibs.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut rest = line.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break };
            let tag = &rest[1..end];
            if let Some(ms) = parse_timestamp_ms(tag) {
                timestamps.push(ms);
            }
            rest = rest[end + 1..].trim_start();
        }
        if timestamps.is_empty() || rest.is_empty() {
            continue;
        }
        let (main_text, adlib) = split_adlib(rest);
        for ms in timestamps {
            out.push(LyricLine {
                time_ms: ms,
                text: main_text.clone(),
                adlib: adlib.clone(),
            });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn parse_timestamp_ms(tag: &str) -> Option<u64> {
    let (m_str, s_part) = tag.split_once(':')?;
    let mins: u64 = m_str.trim().parse().ok()?;
    let (secs, millis) = match s_part.split_once('.') {
        Some((s, frac)) => {
            let secs: u64 = s.parse().ok()?;
            let frac_trimmed = &frac[..frac.len().min(3)];
            let mut val: u64 = frac_trimmed.parse().ok()?;
            if frac_trimmed.len() == 1 {
                val *= 100;
            } else if frac_trimmed.len() == 2 {
                val *= 10;
            }
            (secs, val)
        }
        None => (s_part.parse().ok()?, 0),
    };
    Some(mins * 60_000 + secs * 1000 + millis)
}

/// Extracts parenthetical adlibs like "Dancing through the night (yeah, ooh)" -> ("Dancing through the night", Some("(yeah, ooh)")).
pub fn split_adlib(line: &str) -> (String, Option<String>) {
    if let (Some(open), Some(close)) = (line.rfind('('), line.rfind(')')) {
        if close > open && open > 0 {
            let main = line[..open].trim().to_string();
            let adlib = line[open..=close].trim().to_string();
            if !main.is_empty() && adlib.len() <= 36 {
                return (main, Some(adlib));
            }
        }
    }
    (line.trim().to_string(), None)
}

/// Returns the active lyric index for the given playback position + user timing offset.
pub fn active_lyric_index(lines: &[LyricLine], position_ms: u64, offset_ms: i64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let effective = (position_ms as i64 + offset_ms).max(0) as u64;
    let idx = lines.partition_point(|l| l.time_ms <= effective);
    if idx == 0 { None } else { Some(idx - 1) }
}

fn demo_lyrics_for(track_id: &str) -> Vec<LyricLine> {
    let raw = match track_id {
        "demo-2" => {
            "[00:00.50]Velvet rain against the window glass (softly now)\n\
             [00:05.20]Golden chords drift slow across the room\n\
             [00:10.00]Every shadow bends into the warm glow (ooh)\n\
             [00:15.40]Let the vinyl spin until the morning comes\n\
             [00:21.00]Quiet amber light along the cedar floor\n\
             [00:26.50]Hold the note and let it linger in the air (yeah)"
        }
        "demo-3" => {
            "[00:00.50]Bassline rattling the glass at midnight (let's go)\n\
             [00:04.50]City skyline pulsing in magenta and chrome\n\
             [00:09.00]Every kick hits harder than the last one (uh)\n\
             [00:13.80]Running up the tempo till the speakers glow\n\
             [00:18.50]No brakes on the highway through the neon fog\n\
             [00:23.20]Turn the room into a stage and let it ride (yeah)"
        }
        "demo-4" => {
            "[00:00.50]Tape hiss humming at two in the morning\n\
             [00:05.50]Soft keys floating on a rainy frequency (mmm)\n\
             [00:11.00]Static turns to starlight on the monitor edge\n\
             [00:16.50]Breathe in slow and watch the waveform drift\n\
             [00:22.00]Zero rush when the whole desk glows in time"
        }
        _ => {
            "[00:00.50]Streetlights flicker on the wet pavement\n\
             [00:04.80]Windows fogging while the train rolls past\n\
             [00:09.60]Hold the quiet for another minute (stay)\n\
             [00:14.40]Blue hour settling across the avenue\n\
             [00:19.20]Every corner feels a little slower now\n\
             [00:24.00]Leave the radio on low until morning (yeah)\n\
             [00:29.50]We can take the long way back to the river"
        }
    };
    parse_lrc(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_timestamps_and_adlibs() {
        let src = "[00:12.50]Dancing in the glow (yeah)\n[01:02.05]Hold on tight";
        let lines = parse_lrc(src);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 12_500);
        assert_eq!(lines[0].text, "Dancing in the glow");
        assert_eq!(lines[0].adlib.as_deref(), Some("(yeah)"));
        assert_eq!(lines[1].time_ms, 62_050);
        assert_eq!(lines[1].adlib, None);
    }

    #[test]
    fn active_lyric_respects_timing_offset() {
        let lines = parse_lrc("[00:10.00]First\n[00:20.00]Second");
        assert_eq!(active_lyric_index(&lines, 19_800, 0), Some(0));
        assert_eq!(active_lyric_index(&lines, 19_800, 300), Some(1));
        assert_eq!(active_lyric_index(&lines, 10_100, -500), None);
    }
}
