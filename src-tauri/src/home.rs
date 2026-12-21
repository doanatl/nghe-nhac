//! THỬ NGHIỆM: trang chủ YouTube Music qua API nội bộ (InnerTube). Có thể hỏng bất cứ lúc nào.
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::error::{AppError, AppResult};
use crate::models::{Track, TrackSource};

#[derive(Serialize)]
pub struct HomeSection {
    pub title: String,
    pub tracks: Vec<Track>,
}

fn net(e: impl std::fmt::Display) -> AppError {
    AppError::InvalidState(format!("Lỗi tải trang chủ: {e}"))
}

/// Đọc cookies.txt (Netscape): trả về header Cookie cho youtube.com và SAPISID
fn read_cookies(path: &str) -> (String, Option<String>) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let (mut parts, mut sap, mut sap3) = (Vec::new(), None, None);
    for line in text.lines() {
        let line = line.trim_start_matches("#HttpOnly_");
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 || !f[0].contains("youtube.com") {
            continue;
        }
        parts.push(format!("{}={}", f[5], f[6]));
        match f[5] {
            "SAPISID" => sap = Some(f[6].to_string()),
            "__Secure-3PAPISID" => sap3 = Some(f[6].to_string()),
            _ => {}
        }
    }
    (parts.join("; "), sap.or(sap3))
}

fn collect_shelves<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "musicCarouselShelfRenderer" || k == "musicShelfRenderer" {
                    out.push(x);
                } else {
                    collect_shelves(x, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_shelves(x, out)),
        _ => {}
    }
}

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find_key(x, key))),
        Value::Array(a) => a.iter().find_map(|x| find_key(x, key)),
        _ => None,
    }
}

fn runs_text(v: &Value) -> String {
    v.get("runs")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(|x| x.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(""))
        .unwrap_or_default()
}

fn parse_item(it: &Value) -> Option<Track> {
    let id = find_key(it, "videoId")?.as_str()?.to_string();
    let (title, artist) = if let Some(r) = it.get("musicTwoRowItemRenderer") {
        (runs_text(r.get("title")?), runs_text(r.get("subtitle")?))
    } else if let Some(r) = it.get("musicResponsiveListItemRenderer") {
        let cols = r.get("flexColumns")?.as_array()?;
        let col = |i: usize| {
            cols.get(i)
                .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
                .map(runs_text)
                .unwrap_or_default()
        };
        (col(0), col(1))
    } else {
        return None;
    };
    if title.is_empty() {
        return None;
    }
    Some(Track {
        uri: format!("https://music.youtube.com/watch?v={id}"),
        id,
        title,
        artist: if artist.is_empty() { "YouTube Music".into() } else { artist },
        duration_secs: None,
        source: TrackSource::YtMusic,
        thumbnail: None,
    })
}

fn parse_home(v: &Value) -> Vec<HomeSection> {
    let mut shelves = Vec::new();
    collect_shelves(v, &mut shelves);
    let mut out = Vec::new();
    for sh in shelves {
        let title = sh
            .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
            .or_else(|| sh.get("title"))
            .map(runs_text)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Gợi ý".to_string());
        let mut seen = std::collections::HashSet::new();
        let tracks: Vec<Track> = sh
            .get("contents")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(parse_item).filter(|t| seen.insert(t.id.clone())).collect())
            .unwrap_or_default();
        if !tracks.is_empty() {
            out.push(HomeSection { title, tracks });
        }
    }
    out
}

pub async fn fetch_home(cookie_file: Option<String>) -> AppResult<Vec<HomeSection>> {
    let origin = "https://music.youtube.com";
    let body = json!({
        "context": {"client": {"clientName": "WEB_REMIX", "clientVersion": "1.20260601.01.00", "hl": "vi", "gl": "VN"}},
        "browseId": "FEmusic_home"
    });
    let mut req = reqwest::Client::new()
        .post(format!("{origin}/youtubei/v1/browse?prettyPrint=false"))
        .header("Origin", origin)
        .header("Referer", format!("{origin}/"))
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:128.0) Gecko/20100101 Firefox/128.0")
        .json(&body);
    if let Some(p) = cookie_file {
        let (header, sap) = read_cookies(&p);
        if !header.is_empty() {
            req = req.header("Cookie", header).header("X-Goog-AuthUser", "0").header("X-Origin", origin);
            if let Some(s) = sap {
                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let hash = format!("{:x}", Sha1::digest(format!("{ts} {s} {origin}").as_bytes()));
                req = req.header("Authorization", format!("SAPISIDHASH {ts}_{hash}"));
            }
        }
    }
    let resp = req.send().await.map_err(net)?;
    if !resp.status().is_success() {
        return Err(net(format!("HTTP {}", resp.status())));
    }
    let v: Value = resp.json().await.map_err(net)?;
    let sections = parse_home(&v);
    if sections.is_empty() {
        return Err(net("không đọc được nội dung (YouTube có thể đã đổi định dạng)"));
    }
    Ok(sections)
}
