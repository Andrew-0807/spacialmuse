use crate::state::{LyricLine, Track};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_BRIDGE_PORT: u16 = 41937;
const MAX_BODY_BYTES: usize = 512 * 1024;
const STALE_AFTER: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Deserialize)]
pub struct BridgeTrackDto {
    pub id: Option<String>,
    pub uri: Option<String>,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub canvas_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BridgeLyricDto {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BridgePayload {
    pub source: String,
    #[serde(default)]
    pub is_playing: bool,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub repeat: bool,
    pub track: Option<BridgeTrackDto>,
    #[serde(default)]
    pub queue: Vec<BridgeTrackDto>,
    #[serde(default)]
    pub active_index: usize,
    #[serde(default)]
    pub lyrics: Vec<BridgeLyricDto>,
}

fn default_volume() -> f32 {
    0.85
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum BridgeCommand {
    PlayPause,
    Next,
    Previous,
    Seek { position_ms: u64 },
    Volume { volume: f32 },
    SetRepeat { repeat: bool },
    PlayQueueIndex { index: usize, uri: Option<String> },
}

#[derive(Debug, Clone)]
pub struct BridgeSnapshot {
    pub source: String,
    pub is_playing: bool,
    pub volume: f32,
    pub repeat: bool,
    pub track: Track,
    pub queue: Vec<Track>,
    pub queue_uris: Vec<Option<String>>,
    pub active_index: usize,
    pub canvas_url: Option<String>,
    pub lyrics: Vec<LyricLine>,
    pub received_at: Instant,
}

#[derive(Default)]
struct SharedBridge {
    snapshot: Option<BridgeSnapshot>,
    commands: Vec<BridgeCommand>,
}

pub struct BridgeServer {
    pub port: u16,
    shared: Arc<Mutex<SharedBridge>>,
}

impl BridgeServer {
    pub fn start(port: u16) -> Self {
        let shared = Arc::new(Mutex::new(SharedBridge::default()));
        let shared_bg = Arc::clone(&shared);

        thread::Builder::new()
            .name("spacialmuse-bridge".into())
            .spawn(move || {
                let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) else {
                    return;
                };
                for stream in listener.incoming().flatten() {
                    let shared_req = Arc::clone(&shared_bg);
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
                    handle_connection(stream, &shared_req);
                }
            })
            .ok();

        Self { port, shared }
    }

    pub fn active_snapshot(&self) -> Option<BridgeSnapshot> {
        let guard = self.shared.lock().ok()?;
        let snap = guard.snapshot.as_ref()?;
        if snap.received_at.elapsed() <= STALE_AFTER {
            Some(snap.clone())
        } else {
            None
        }
    }

    pub fn enqueue(&self, cmd: BridgeCommand) {
        if let Ok(mut guard) = self.shared.lock() {
            if guard.commands.len() < 32 {
                guard.commands.push(cmd);
            }
        }
    }
}

fn sanitize_http_url(url: Option<String>) -> Option<String> {
    let u = url?.trim().to_string();
    if u.starts_with("https://") || u.starts_with("http://") {
        Some(u)
    } else {
        None
    }
}

fn dto_to_track(dto: &BridgeTrackDto, source: &str, pos_ms: u64, idx: usize) -> Track {
    let artist = if dto.artist.trim().is_empty() {
        "Unknown Artist".to_string()
    } else {
        dto.artist.trim().to_string()
    };
    let id = dto
        .id
        .clone()
        .or_else(|| dto.uri.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("bridge:{source}:{idx}:{artist}:{}", dto.title));

    let canvas = sanitize_http_url(dto.canvas_url.clone()).map(PathBuf::from);
    Track {
        id,
        title: dto.title.trim().to_string(),
        artist,
        album: dto.album.trim().to_string(),
        genre: dto.genre.trim().to_string(),
        duration_ms: dto.duration_ms,
        position_ms: pos_ms,
        artwork_url: sanitize_http_url(dto.artwork_url.clone()),
        local_path: None,
        video_path: canvas,
        source: source.to_string(),
    }
}

fn apply_payload(payload: BridgePayload, shared: &Arc<Mutex<SharedBridge>>) -> Vec<BridgeCommand> {
    let mut guard = shared.lock().unwrap();
    if let Some(ref active_dto) = payload.track {
        if !active_dto.title.trim().is_empty() {
            let source = if payload.source.trim().is_empty() {
                "Bridge".to_string()
            } else {
                payload.source.trim().to_string()
            };
            let active_track = dto_to_track(active_dto, &source, payload.position_ms, 0);
            let canvas_url = sanitize_http_url(active_dto.canvas_url.clone());

            let mut queue = Vec::new();
            let mut queue_uris = Vec::new();
            let active_index;

            if payload.queue.is_empty() {
                queue.push(active_track.clone());
                queue_uris.push(active_dto.uri.clone().or_else(|| active_dto.id.clone()));
                active_index = 0;
            } else {
                for (i, item) in payload.queue.iter().take(24).enumerate() {
                    if item.title.trim().is_empty() {
                        continue;
                    }
                    let pos = if i == payload.active_index {
                        payload.position_ms
                    } else {
                        0
                    };
                    queue.push(dto_to_track(item, &source, pos, i));
                    queue_uris.push(item.uri.clone().or_else(|| item.id.clone()));
                }
                if queue.is_empty() {
                    queue.push(active_track.clone());
                    queue_uris.push(active_dto.uri.clone().or_else(|| active_dto.id.clone()));
                    active_index = 0;
                } else {
                    active_index = payload.active_index.min(queue.len() - 1);
                }
            }

            let lyrics = payload
                .lyrics
                .into_iter()
                .filter(|l| !l.text.trim().is_empty())
                .map(|l| LyricLine {
                    time_ms: l.time_ms,
                    text: l.text.trim().to_string(),
                    adlib: None,
                })
                .collect();

            guard.snapshot = Some(BridgeSnapshot {
                source,
                is_playing: payload.is_playing,
                volume: payload.volume.clamp(0.0, 1.0),
                repeat: payload.repeat,
                track: active_track,
                queue,
                queue_uris,
                active_index,
                canvas_url,
                lyrics,
                received_at: Instant::now(),
            });
        }
    }
    std::mem::take(&mut guard.commands)
}

fn handle_connection(mut stream: TcpStream, shared: &Arc<Mutex<SharedBridge>>) {
    let Some((method, path, body)) = read_http_request(&mut stream) else {
        return;
    };

    if method == "OPTIONS" {
        write_http_response(&mut stream, "204 No Content", "");
        return;
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/v1/health") => {
            write_http_response(
                &mut stream,
                "200 OK",
                r#"{"ok":true,"app":"SpacialMuse","version":"0.1.0"}"#,
            );
        }
        ("GET", "/v1/commands") => {
            let cmds = {
                let mut guard = shared.lock().unwrap();
                std::mem::take(&mut guard.commands)
            };
            let json = serde_json::json!({ "commands": cmds }).to_string();
            write_http_response(&mut stream, "200 OK", &json);
        }
        ("POST", "/v1/state") => match serde_json::from_slice::<BridgePayload>(&body) {
            Ok(payload) => {
                let cmds = apply_payload(payload, shared);
                let json = serde_json::json!({ "ok": true, "commands": cmds }).to_string();
                write_http_response(&mut stream, "200 OK", &json);
            }
            Err(_) => {
                write_http_response(&mut stream, "400 Bad Request", r#"{"ok":false,"error":"invalid_json"}"#);
            }
        },
        _ => {
            write_http_response(&mut stream, "404 Not Found", r#"{"ok":false,"error":"not_found"}"#);
        }
    }
}

fn read_http_request(stream: &mut TcpStream) -> Option<(String, String, Vec<u8>)> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 2048];
    let header_end;

    loop {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_header_end(&buf) {
            header_end = pos;
            break;
        }
        if buf.len() > 32 * 1024 {
            return None;
        }
    }

    let header_str = std::str::from_utf8(&buf[..header_end]).ok()?;
    let mut lines = header_str.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_path = parts.next()?;
    let path = raw_path.split('?').next().unwrap_or(raw_path).to_string();

    let mut content_len: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    if content_len > MAX_BODY_BYTES {
        return None;
    }

    let body_start = header_end + 4;
    let mut body = buf[body_start..].to_vec();
    while body.len() < content_len {
        let remaining = content_len - body.len();
        let to_read = remaining.min(tmp.len());
        let n = stream.read(&mut tmp[..to_read]).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);
    Some((method, path, body))
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn write_http_response(stream: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_ingests_queue_and_drains_commands() {
        let shared = Arc::new(Mutex::new(SharedBridge::default()));
        shared.lock().unwrap().commands.push(BridgeCommand::Next);

        let payload: BridgePayload = serde_json::from_str(
            r#"{
                "source": "Spotify",
                "is_playing": true,
                "volume": 0.72,
                "position_ms": 12000,
                "active_index": 0,
                "track": {
                    "uri": "spotify:track:aaa",
                    "title": "Primal",
                    "artist": "Stevie Howie",
                    "album": "Rehearsal",
                    "duration_ms": 210000,
                    "artwork_url": "https://i.scdn.co/image/abc",
                    "canvas_url": "https://canvaz.scdn.co/upload/video.mp4"
                },
                "queue": [
                    { "uri": "spotify:track:aaa", "title": "Primal", "artist": "Stevie Howie", "duration_ms": 210000 },
                    { "uri": "spotify:track:bbb", "title": "Midnight", "artist": "Stevie Howie", "duration_ms": 195000 }
                ]
            }"#,
        )
        .unwrap();

        let cmds = apply_payload(payload, &shared);
        assert_eq!(cmds, vec![BridgeCommand::Next]);

        let snap = shared.lock().unwrap().snapshot.clone().unwrap();
        assert_eq!(snap.source, "Spotify");
        assert_eq!(snap.queue.len(), 2);
        assert_eq!(snap.queue[1].title, "Midnight");
        assert_eq!(snap.queue_uris[1].as_deref(), Some("spotify:track:bbb"));
        assert_eq!(
            snap.canvas_url.as_deref(),
            Some("https://canvaz.scdn.co/upload/video.mp4")
        );
    }

    #[test]
    fn sanitize_rejects_non_http_urls() {
        assert!(sanitize_http_url(Some("file:///etc/passwd".into())).is_none());
        assert!(sanitize_http_url(Some("javascript:alert(1)".into())).is_none());
        assert_eq!(
            sanitize_http_url(Some("https://i.scdn.co/image/123".into())).as_deref(),
            Some("https://i.scdn.co/image/123")
        );
    }

    #[test]
    fn http_loopback_round_trip() {
        let srv = BridgeServer::start(41988);
        thread::sleep(Duration::from_millis(60));
        srv.enqueue(BridgeCommand::PlayQueueIndex {
            index: 1,
            uri: Some("spotify:track:bbb".into()),
        });

        let body = r#"{
            "source": "LastWave",
            "is_playing": true,
            "volume": 0.9,
            "position_ms": 5000,
            "track": { "uri": "lw:1", "title": "Track One", "artist": "Artist A", "duration_ms": 180000 },
            "queue": [
                { "uri": "lw:1", "title": "Track One", "artist": "Artist A", "duration_ms": 180000 },
                { "uri": "lw:2", "title": "Track Two", "artist": "Artist B", "duration_ms": 200000 }
            ]
        }"#;

        let resp = ureq::post("http://127.0.0.1:41988/v1/state")
            .set("Content-Type", "application/json")
            .send_string(body)
            .expect("POST /v1/state failed");
        assert_eq!(resp.status(), 200);
        assert_eq!(resp.header("Access-Control-Allow-Origin"), Some("*"));
        let json: serde_json::Value = resp.into_json().unwrap();
        assert_eq!(json["commands"][0]["action"], "play_queue_index");
        assert_eq!(json["commands"][0]["index"], 1);

        let snap = srv.active_snapshot().expect("snapshot missing");
        assert_eq!(snap.source, "LastWave");
        assert_eq!(snap.queue.len(), 2);
        assert_eq!(snap.queue[1].title, "Track Two");
    }
}
