use base64::{engine::general_purpose::STANDARD as B64, Engine};
use lofty::{prelude::*, probe::Probe};
use serde::Serialize;
use std::io::{BufReader, Read, Seek};
use walkdir::WalkDir;

#[derive(Serialize, Default)]
struct Meta {
    title: String, artist: String, album: String, info: String, dur: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover: Option<String>,
}
#[derive(Serialize)]
struct Track { path: String, #[serde(flatten)] m: Meta }

// Đọc tag + thông số chất lượng (định dạng, bit depth, sample rate)
fn meta<R: Read + Seek>(r: R, stem: &str) -> Meta {
    let mut m = Meta { title: stem.into(), artist: "Unknown".into(), album: String::new(), ..Default::default() };
    if let Ok(p) = Probe::new(BufReader::new(r)).guess_file_type() {
        if let Ok(f) = p.read() {
            if let Some(t) = f.primary_tag().or_else(|| f.first_tag()) {
                if let Some(x) = t.title() { m.title = x.into_owned() }
                if let Some(x) = t.artist() { m.artist = x.into_owned() }
                if let Some(x) = t.album() { m.album = x.into_owned() }
                if let Some(p) = t.pictures().first() {
                    let mime = p.mime_type().map(|x| x.as_str()).unwrap_or("image/jpeg");
                    m.cover = Some(format!("data:{};base64,{}", mime, B64.encode(p.data())));
                }
            }
            let pr = f.properties();
            m.dur = pr.duration().as_secs();
            m.info = format!("{:?}{}{}", f.file_type(),
                pr.bit_depth().map(|b| format!(" · {b}-bit")).unwrap_or_default(),
                pr.sample_rate().map(|s| format!(" · {:.1} kHz", s as f32 / 1000.0)).unwrap_or_default());
        }
    }
    m
}

#[tauri::command]
fn scan(paths: Vec<String>) -> Vec<Track> {
    const EX: [&str; 8] = ["mp3", "m4a", "mp4", "flac", "wav", "ogg", "opus", "aac"];
    paths.iter().flat_map(|p| WalkDir::new(p).into_iter().filter_map(Result::ok))
        .filter(|e| e.file_type().is_file() && e.path().extension().and_then(|x| x.to_str())
            .map_or(false, |x| EX.contains(&x.to_lowercase().as_str())))
        .filter_map(|e| {
            let f = std::fs::File::open(e.path()).ok()?;
            let mut m = meta(f, e.path().file_stem()?.to_str()?);
            m.cover = None; // ảnh bìa nạp lười qua lệnh `cover`
            Some(Track { path: e.path().to_string_lossy().into(), m })
        }).collect()
}

fn img_data(path: &str) -> Option<String> {
    let b = std::fs::read(path).ok()?;
    let m = if path.to_lowercase().ends_with("png") { "image/png" } else { "image/jpeg" };
    Some(format!("data:{m};base64,{}", B64.encode(b)))
}

#[tauri::command]
fn img(path: String) -> Option<String> { img_data(&path) }

// Ảnh bìa: nhúng trong file -> cover.jpg/folder.jpg cạnh file
#[tauri::command]
fn cover(path: String) -> Option<String> {
    let c = meta(std::fs::File::open(&path).ok()?, "").cover;
    c.or_else(|| {
        let dir = std::path::Path::new(&path).parent()?;
        ["cover.jpg", "folder.jpg", "front.jpg", "cover.png", "folder.png"].iter()
            .map(|n| dir.join(n)).find(|f| f.exists())
            .and_then(|f| img_data(&f.to_string_lossy()))
    })
}

// Android: nhận vài MB đầu của file (raw bytes) để đọc tag
#[tauri::command]
fn tags(req: tauri::ipc::Request) -> Meta {
    match req.body() {
        tauri::ipc::InvokeBody::Raw(b) => meta(std::io::Cursor::new(b.as_slice()), ""),
        _ => Meta::default(),
    }
}

fn widget<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("widget").setup(|_app, _api| {
        #[cfg(target_os = "android")]
        _api.register_android_plugin("com.vibe.player", "WidgetPlugin")?;
        Ok(())
    }).build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(widget())
        .invoke_handler(tauri::generate_handler![scan, cover, tags, img])
        .run(tauri::generate_context!())
        .expect("lỗi khi chạy Vibe");
}
