// Codec — a free, ad-free, code-themed music player.
//
// The UI is plain HTML/CSS/JS embedded in the binary and served from the
// `codec://app/` scheme into a WebKitGTK 6 view. Rust handles what a page
// can't: scanning local music folders (tags + cover art), saving playlists,
// folder pickers and the SYNTAX palette from ~/.config/heat/palette.css.

use gtk4::{gdk, gio, glib, prelude::*};
use lofty::prelude::*;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use webkit6::{prelude::*, NetworkSession, URISchemeRequest, WebContext, WebView};

mod mpris;
mod share;

const APP_ID: &str = "dev.codec.Player";
const AUDIO_EXT: &[&str] = &["mp3", "flac", "m4a", "aac", "ogg", "oga", "opus", "wav", "webm", "alac", "aiff", "aif"];

const INDEX_HTML: &str = include_str!("../ui/index.html");
const APP_CSS: &str = include_str!("../ui/app.css");
const APP_JS: &str = include_str!("../ui/app.js");

static LIBRARY_CACHE: Mutex<Option<String>> = Mutex::new(None);
static LIBRARY_FP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Username of the signed-in account (lowercase key), if any.
static CURRENT_USER: Mutex<Option<String>> = Mutex::new(None);

// ───────────────────────── paths & config ─────────────────────────

fn data_dir() -> PathBuf {
    glib::user_data_dir().join("codec")
}
fn config_dir() -> PathBuf {
    glib::user_config_dir().join("codec")
}
fn accounts_dir() -> PathBuf {
    data_dir().join("accounts")
}
fn session_file() -> PathBuf {
    data_dir().join("session")
}
/// Playlists file of the signed-in account.
fn state_file() -> Option<PathBuf> {
    CURRENT_USER.lock().unwrap().as_ref().map(|u| accounts_dir().join(u).join("playlists.json"))
}

// ───────────────────────── accounts ─────────────────────────
// Local accounts: each has its own folder with an Argon2id password hash and
// its own playlists. "Stay signed in" stores the username in data/session.

fn valid_username(u: &str) -> bool {
    (2..=32).contains(&u.chars().count())
        && u.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        && !u.starts_with('.')
}

fn account_json(key: &str) -> Option<Value> {
    let txt = fs::read_to_string(accounts_dir().join(key).join("account.json")).ok()?;
    serde_json::from_str(&txt).ok()
}

fn list_accounts() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(accounts_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| account_json(&e.file_name().to_string_lossy()))
        .filter_map(|a| a["username"].as_str().map(String::from))
        .collect();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

fn current_display_name() -> Option<String> {
    let key = CURRENT_USER.lock().unwrap().clone()?;
    account_json(&key).and_then(|a| a["username"].as_str().map(String::from)).or(Some(key))
}

fn sign_up(user: &str, pass: &str) -> Result<String, String> {
    use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
    let user = user.trim();
    if !valid_username(user) {
        return Err("username: 2–32 letters, numbers, _ . -".into());
    }
    if pass.chars().count() < 6 {
        return Err("password must be at least 6 characters".into());
    }
    let key = user.to_lowercase();
    let dir = accounts_dir().join(&key);
    if dir.join("account.json").exists() {
        return Err("that username is taken".into());
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = argon2::Argon2::default()
        .hash_password(pass.as_bytes(), &salt)
        .map_err(|e| e.to_string())?
        .to_string();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let created = glib::DateTime::now_utc().ok().and_then(|d| d.format_iso8601().ok()).map(|s| s.to_string()).unwrap_or_default();
    let acc = json!({ "username": user, "hash": hash, "created": created });
    write_private(&dir.join("account.json"), &acc.to_string()).map_err(|e| e.to_string())?;
    Ok(key)
}

fn sign_in(user: &str, pass: &str) -> Result<String, String> {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    let key = user.trim().to_lowercase();
    let bad = || "wrong username or password".to_string();
    let acc = account_json(&key).ok_or_else(bad)?;
    let parsed = PasswordHash::new(acc["hash"].as_str().unwrap_or("")).map_err(|_| bad())?;
    argon2::Argon2::default().verify_password(pass.as_bytes(), &parsed).map_err(|_| bad())?;
    Ok(key)
}

/// Write a file readable only by the owner (0600).
fn write_private(path: &Path, data: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(data.as_bytes())?;
    drop(f);
    fs::rename(tmp, path)
}

fn restore_session() {
    if let Ok(k) = fs::read_to_string(session_file()) {
        let k = k.trim().to_string();
        if !k.is_empty() && account_json(&k).is_some() {
            *CURRENT_USER.lock().unwrap() = Some(k);
        }
    }
}
fn folders_file() -> PathBuf {
    config_dir().join("folders.txt")
}

/// Codec's own shared library: music any account imports is copied here.
/// Files are made read-only and the app has no delete action.
fn library_dir() -> PathBuf {
    data_dir().join("library")
}
fn added_log() -> PathBuf {
    library_dir().join(".codec-added.jsonl")
}

/// Shared library first, then the user's linked folders.
fn music_folders() -> Vec<PathBuf> {
    let _ = fs::create_dir_all(library_dir());
    let mut out = vec![library_dir()];
    for f in user_folders() {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out.retain(|p| p.is_dir());
    out
}

/// Extra folders linked in Settings (default: ~/Music).
fn user_folders() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_to_string(folders_file())
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(PathBuf::from)
        .collect();
    if out.is_empty() {
        let m = glib::user_special_dir(glib::UserDirectory::Music)
            .unwrap_or_else(|| glib::home_dir().join("Music"));
        out.push(m);
    }
    out.retain(|p| p.is_dir());
    out.dedup();
    out
}

fn save_folders(folders: &[PathBuf]) {
    let _ = fs::create_dir_all(config_dir());
    let lib = library_dir();
    let txt: String = folders.iter().filter(|p| **p != lib).map(|p| format!("{}\n", p.display())).collect();
    let _ = fs::write(folders_file(), txt);
}

/// True if `p` lives inside one of the configured music folders.
fn inside_music_folders(p: &Path) -> bool {
    let Ok(real) = p.canonicalize() else { return false };
    music_folders()
        .iter()
        .filter_map(|f| f.canonicalize().ok())
        .any(|f| real.starts_with(f))
}

// ───────────────────────── library scan ─────────────────────────

fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 14 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() || (ft.is_symlink() && p.is_dir()) {
            walk(&p, depth + 1, out);
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| AUDIO_EXT.contains(&x.to_ascii_lowercase().as_str()))
        {
            out.push(p);
        }
    }
}

fn added_by_map() -> std::collections::HashMap<String, (String, String)> {
    fs::read_to_string(added_log())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| Some((v["file"].as_str()?.to_string(), (v["by"].as_str()?.to_string(), v["at"].as_str().unwrap_or("").to_string()))))
        .collect()
}

/// Cheap fingerprint of every audio file in the music folders (path, size,
/// mtime), so songs copied straight into ~/Music are noticed without a rescan.
fn folders_fingerprint() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut files = Vec::new();
    for f in music_folders() {
        walk(&f, 0, &mut files);
    }
    files.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in &files {
        p.hash(&mut h);
        if let Ok(m) = fs::metadata(p) {
            m.len().hash(&mut h);
            m.modified().ok().hash(&mut h);
        }
    }
    h.finish()
}

/// The library JSON, rescanned only when the folders changed (or `force`).
/// A change bumps LIB_VERSION so the desktop UI and phones refresh.
pub fn library_json(force: bool) -> String {
    let fp = folders_fingerprint();
    let prev = LIBRARY_FP.load(std::sync::atomic::Ordering::Relaxed);
    if !force && fp == prev {
        if let Some(c) = LIBRARY_CACHE.lock().unwrap().clone() {
            return c;
        }
    }
    let json = scan_library();
    *LIBRARY_CACHE.lock().unwrap() = Some(json.clone());
    LIBRARY_FP.store(fp, std::sync::atomic::Ordering::Relaxed);
    if prev != 0 && fp != prev {
        share::LIB_VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    json
}

fn scan_library() -> String {
    let added = added_by_map();
    let lib = library_dir();
    let mut files = Vec::new();
    for f in music_folders() {
        walk(&f, 0, &mut files);
    }
    files.sort();
    let tracks: Vec<Value> = files
        .iter()
        .map(|p| {
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let parent = p.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string());
            let (mut title, mut artist, mut album, mut duration, mut track, mut cover) =
                (None, None, parent.clone(), 0.0, 0u32, false);
            if let Ok(tf) = lofty::read_from_path(p) {
                duration = tf.properties().duration().as_secs_f64();
                if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                    title = tag.title().map(|s| s.to_string());
                    artist = tag.artist().map(|s| s.to_string());
                    if let Some(a) = tag.album() {
                        album = Some(a.to_string());
                    }
                    track = tag.track().unwrap_or(0);
                    cover = !tag.pictures().is_empty();
                }
            }
            // "Artist - Title.mp3" filename fallback
            if title.is_none() || artist.is_none() {
                if let Some((a, t)) = stem.split_once(" - ") {
                    artist.get_or_insert_with(|| a.trim().to_string());
                    title.get_or_insert_with(|| t.trim().to_string());
                }
            }
            let path = p.to_string_lossy().to_string();
            let rel = p.strip_prefix(&lib).ok().map(|r| r.to_string_lossy().to_string());
            let (added_by, added_at) = rel.as_ref().and_then(|r| added.get(r).cloned()).unwrap_or_default();
            json!({
                "shared": rel.is_some(),
                "addedBy": added_by,
                "addedAt": added_at,
                "id": format!("local:{path}"),
                "kind": "local",
                "title": title.unwrap_or(stem),
                "artist": artist.unwrap_or_else(|| "Unknown Artist".into()),
                "album": album.unwrap_or_default(),
                "track": track,
                "duration": duration,
                "src": glib::filename_to_uri(p, None).map(|u| u.to_string()).unwrap_or_default(),
                "art": if cover { format!("codec://app/cover?p={}", glib::Uri::escape_string(&path, None, false)) } else { String::new() },
                "path": path,
            })
        })
        .collect();
    let folders: Vec<String> = music_folders().iter().map(|p| p.display().to_string()).collect();
    json!({ "folders": folders, "tracks": tracks }).to_string()
}

// ───────────────────────── import into shared library ─────────────────────────

fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c })
        .collect();
    let t = t.trim().trim_start_matches('.').trim();
    let t: String = t.chars().take(120).collect();
    if t.is_empty() { "Unknown".into() } else { t }
}

/// Copy audio files (or whole folders) into the shared library as
/// Artist/Album/file. Returns (added, already-there, failed).
fn import_paths(paths: Vec<PathBuf>, user: String) -> (usize, usize, usize) {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let lib = library_dir();
    let lib_real = lib.canonicalize().unwrap_or(lib.clone());
    let mut files = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(&p, 0, &mut files);
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| AUDIO_EXT.contains(&x.to_ascii_lowercase().as_str())) {
            files.push(p);
        }
    }
    let (mut added, mut skipped, mut failed) = (0, 0, 0);
    let now = glib::DateTime::now_utc().ok().and_then(|d| d.format_iso8601().ok()).map(|s| s.to_string()).unwrap_or_default();
    let mut log = fs::OpenOptions::new().create(true).append(true).open(added_log()).ok();
    for src in files {
        if src.canonicalize().map(|r| r.starts_with(&lib_real)).unwrap_or(false) {
            skipped += 1;
            continue;
        }
        let (mut artist, mut album) = (None, None);
        if let Ok(tf) = lofty::read_from_path(&src) {
            if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                artist = tag.artist().map(|s| s.to_string());
                album = tag.album().map(|s| s.to_string());
            }
        }
        let artist = safe_name(&artist.unwrap_or_else(|| "Unknown Artist".into()));
        let album = safe_name(&album.unwrap_or_else(|| "Singles".into()));
        let fname = safe_name(&src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        let dir = lib.join(&artist).join(&album);
        if fs::create_dir_all(&dir).is_err() {
            failed += 1;
            continue;
        }
        let src_len = fs::metadata(&src).map(|m| m.len()).unwrap_or(0);
        let mut dest = dir.join(&fname);
        let mut n = 2;
        let mut duplicate = false;
        while dest.exists() {
            if fs::metadata(&dest).map(|m| m.len()).unwrap_or(1) == src_len {
                duplicate = true;
                break;
            }
            let stem = Path::new(&fname).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let ext = Path::new(&fname).extension().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            dest = dir.join(format!("{stem} ({n}).{ext}"));
            n += 1;
        }
        if duplicate {
            skipped += 1;
            continue;
        }
        match fs::copy(&src, &dest) {
            Ok(_) => {
                let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o444));
                if let (Some(l), Ok(rel)) = (log.as_mut(), dest.strip_prefix(&lib)) {
                    let _ = writeln!(l, "{}", json!({ "file": rel.to_string_lossy(), "by": user, "at": now, "from": src.file_name().map(|n| n.to_string_lossy().to_string()) }));
                }
                added += 1;
            }
            Err(_) => {
                let _ = fs::remove_file(&dest);
                failed += 1;
            }
        }
    }
    (added, skipped, failed)
}

fn start_import(view: &WebView, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let user = current_display_name().unwrap_or_else(|| "unknown".into());
    js_call(view, "codecImporting", &json!(paths.len()));
    let view = view.clone();
    glib::spawn_future_local(async move {
        let (a, s, f) = gio::spawn_blocking(move || import_paths(paths, user)).await.unwrap_or((0, 0, 0));
        *LIBRARY_CACHE.lock().unwrap() = None;
        js_call(&view, "codecImported", &json!({ "added": a, "skipped": s, "failed": f }));
    });
}

fn cover_bytes(path: &Path) -> Option<(Vec<u8>, String)> {
    if !inside_music_folders(path) {
        return None;
    }
    let tf = lofty::read_from_path(path).ok()?;
    let tag = tf.primary_tag().or_else(|| tf.first_tag())?;
    let pic = tag.pictures().first()?;
    let mime = pic.mime_type().map(|m| m.as_str().to_string()).unwrap_or_else(|| "image/jpeg".into());
    Some((pic.data().to_vec(), mime))
}

// ───────────────────────── theme ─────────────────────────

fn theme_css() -> String {
    let mut vars = vec![
        ("hot", "#6cb6ff"), ("cool", "#8ddb8c"), ("warm", "#c792ea"), ("base", "#0b0f17"),
        ("panel", "#141a24"), ("text", "#e2e8f0"), ("dim", "#6b7689"), ("hottext", "#a5d2ff"),
        ("cooltext", "#b8ecb7"), ("warmtext", "#dfb8f2"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect::<Vec<_>>();
    let palette = glib::user_config_dir().join("heat/palette.css");
    let mut name = String::from("MIDNIGHT");
    if let Ok(txt) = fs::read_to_string(&palette) {
        if let Some(n) = txt.lines().next().and_then(|l| l.split('·').nth(1)) {
            name = n.split('—').next().unwrap_or("").trim().to_string();
        }
        for line in txt.lines() {
            let l = line.trim();
            if let Some(rest) = l.strip_prefix("@define-color") {
                let mut it = rest.split_whitespace();
                if let (Some(k), Some(v)) = (it.next(), it.next()) {
                    let v = v.trim_end_matches(';');
                    if v.starts_with('#') && v.len() <= 9 {
                        if let Some(slot) = vars.iter_mut().find(|(n, _)| n == k) {
                            slot.1 = v.to_string();
                        }
                    }
                }
            }
        }
    }
    let body: String = vars.iter().map(|(k, v)| format!("--{k}:{v};")).collect();
    format!(":root{{{body}--theme-name:\"{name}\";}}")
}

// ───────────────────────── scheme handler ─────────────────────────

fn respond(req: &URISchemeRequest, bytes: Vec<u8>, mime: &str) {
    let len = bytes.len() as i64;
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
    let resp = webkit6::URISchemeResponse::new(&stream, len);
    resp.set_content_type(mime);
    let headers = webkit6::soup::MessageHeaders::new(webkit6::soup::MessageHeadersType::Response);
    headers.append("Cache-Control", "no-store");
    headers.append("Access-Control-Allow-Origin", "*");
    resp.set_http_headers(headers);
    req.finish_with_response(&resp);
}

fn not_found(req: &URISchemeRequest) {
    let mut err = glib::Error::new(gio::IOErrorEnum::NotFound, "not found");
    req.finish_error(&mut err);
}

fn query_param(uri: &str, key: &str) -> Option<String> {
    let q = uri.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == key).then(|| glib::Uri::unescape_string(v, None::<&str>).map(|s| s.to_string()).unwrap_or_default())
    })
}

fn handle_scheme(req: &URISchemeRequest) {
    let uri = req.uri().map(|u| u.to_string()).unwrap_or_default();
    let path = req.path().map(|p| p.to_string()).unwrap_or_default();
    match path.as_str() {
        "/" | "/index.html" => respond(req, INDEX_HTML.as_bytes().to_vec(), "text/html"),
        "/app.css" => respond(req, APP_CSS.as_bytes().to_vec(), "text/css"),
        "/app.js" => respond(req, APP_JS.as_bytes().to_vec(), "text/javascript"),
        "/theme.css" => respond(req, theme_css().into_bytes(), "text/css"),
        "/icon.svg" => respond(req, include_bytes!("../assets/codec.svg").to_vec(), "image/svg+xml"),
        "/share" => respond(req, share::status().to_string().into_bytes(), "application/json"),
        "/libversion" => {
            let req = req.clone();
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(|| library_json(false)).await;
                let v = share::LIB_VERSION.load(std::sync::atomic::Ordering::Relaxed).to_string();
                respond(&req, v.into_bytes(), "text/plain");
            });
        }
        // playlist edits made on a phone for the signed-in account (see share.rs)
        "/phoneops" => {
            let _g = share::PL_LOCK.lock().unwrap();
            let cur = CURRENT_USER.lock().unwrap().clone();
            let all = std::mem::take(&mut *share::PHONE_OPS.lock().unwrap());
            let mut mine = Vec::new();
            for (k, o) in all {
                if Some(&k) == cur.as_ref() {
                    mine.push(o);
                } else {
                    // signed out / switched account before the UI picked them up
                    let _ = share::write_ops(&share::playlists_target(&k).1, &[o]);
                }
            }
            respond(req, Value::Array(mine).to_string().into_bytes(), "application/json")
        }
        "/auth" => {
            let j = json!({ "user": current_display_name(), "accounts": list_accounts() });
            respond(req, j.to_string().into_bytes(), "application/json")
        }
        "/state" => {
            let s = state_file().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_else(|| "{}".into());
            respond(req, s.into_bytes(), "application/json")
        }
        "/library" => {
            let refresh = query_param(&uri, "refresh").is_some();
            let req = req.clone();
            glib::spawn_future_local(async move {
                let json = gio::spawn_blocking(move || library_json(refresh)).await.unwrap_or_else(|_| "{\"tracks\":[]}".into());
                respond(&req, json.into_bytes(), "application/json");
            });
        }
        "/cover" => match query_param(&uri, "p").and_then(|p| cover_bytes(Path::new(&p))) {
            Some((b, m)) => respond(req, b, &m),
            None => not_found(req),
        },
        _ => not_found(req),
    }
}

// ───────────────────────── JS → Rust messages ─────────────────────────

fn js_call(view: &WebView, func: &str, arg: &Value) {
    let script = format!("window.{func} && window.{func}({arg})");
    view.evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
}

fn handle_message(view: &WebView, window: &gtk4::ApplicationWindow, msg: &str) {
    let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
    match v["cmd"].as_str().unwrap_or("") {
        "save" => {
            if let (Some(file), Some(data)) = (state_file(), v["data"].as_str()) {
                let _ = write_private(&file, data);
            }
        }
        "signUp" | "signIn" => {
            let (u, p) = (v["user"].as_str().unwrap_or(""), v["pass"].as_str().unwrap_or(""));
            let res = if v["cmd"] == "signUp" { sign_up(u, p) } else { sign_in(u, p) };
            match res {
                Ok(key) => {
                    *CURRENT_USER.lock().unwrap() = Some(key.clone());
                    let _ = fs::create_dir_all(data_dir());
                    if v["remember"].as_bool().unwrap_or(true) {
                        let _ = write_private(&session_file(), &key);
                    } else {
                        let _ = fs::remove_file(session_file());
                    }
                    js_call(view, "codecAuth", &json!({ "ok": true, "user": current_display_name(), "isNew": v["cmd"] == "signUp" }));
                }
                Err(e) => js_call(view, "codecAuth", &json!({ "ok": false, "error": e })),
            }
        }
        "signOut" => {
            *CURRENT_USER.lock().unwrap() = None;
            let _ = fs::remove_file(session_file());
            view.reload();
        }
        "addFolder" => {
            let dialog = gtk4::FileDialog::builder().title("Add music folder").modal(true).build();
            let view = view.clone();
            dialog.select_folder(Some(window), gio::Cancellable::NONE, move |res| {
                if let Some(path) = res.ok().and_then(|f| f.path()) {
                    let mut f = user_folders();
                    if !f.contains(&path) {
                        f.push(path);
                    }
                    save_folders(&f);
                    js_call(&view, "codecFoldersChanged", &json!(true));
                }
            });
        }
        "importFiles" => {
            if CURRENT_USER.lock().unwrap().is_none() {
                return;
            }
            let filter = gtk4::FileFilter::new();
            filter.set_name(Some("Audio"));
            filter.add_mime_type("audio/*");
            for e in AUDIO_EXT {
                filter.add_suffix(e);
            }
            let filters = gio::ListStore::new::<gtk4::FileFilter>();
            filters.append(&filter);
            let dialog = gtk4::FileDialog::builder().title("Add music to the Codec library").modal(true).filters(&filters).build();
            let view = view.clone();
            dialog.open_multiple(Some(window), gio::Cancellable::NONE, move |res| {
                if let Ok(model) = res {
                    let paths: Vec<PathBuf> = (0..model.n_items())
                        .filter_map(|i| model.item(i).and_downcast::<gio::File>().and_then(|f| f.path()))
                        .collect();
                    start_import(&view, paths);
                }
            });
        }
        // test-only: import explicit paths (enabled only when CODEC_TEST_JS is set)
        "testImport" if std::env::var_os("CODEC_TEST_JS").is_some() => {
            let paths = v["paths"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(PathBuf::from)).collect()).unwrap_or_default();
            start_import(view, paths);
        }
        "importFolder" => {
            if CURRENT_USER.lock().unwrap().is_none() {
                return;
            }
            let dialog = gtk4::FileDialog::builder().title("Add a folder of music to the Codec library").modal(true).build();
            let view = view.clone();
            dialog.select_folder(Some(window), gio::Cancellable::NONE, move |res| {
                if let Some(path) = res.ok().and_then(|f| f.path()) {
                    start_import(&view, vec![path]);
                }
            });
        }
        "removeFolder" => {
            if let Some(p) = v["path"].as_str() {
                let mut f = user_folders();
                f.retain(|x| x != Path::new(p));
                save_folders(&f);
                js_call(view, "codecFoldersChanged", &json!(true));
            }
        }
        "shareSet" => {
            let on = v["enabled"].as_bool().unwrap_or(false);
            let r = share::set_enabled(on);
            js_call(view, "codecShareChanged", &json!({ "ok": r.is_ok(), "error": r.err() }));
        }
        "shareNewPin" => {
            share::new_pin();
            js_call(view, "codecShareChanged", &json!({ "ok": true }));
        }
        "openExternal" => {
            if let Some(u) = v["url"].as_str().filter(|u| u.starts_with("https://") || u.starts_with("http://")) {
                gtk4::UriLauncher::new(u).launch(Some(window), gio::Cancellable::NONE, |_| {});
            }
        }
        "openFolder" => {
            if let Some(p) = v["path"].as_str() {
                let f = gio::File::for_path(p);
                gtk4::FileLauncher::new(Some(&f)).launch(Some(window), gio::Cancellable::NONE, |_| {});
            }
        }
        "nowPlaying" => notify_now_playing(&v),
        "mpris" => mpris::update(&v),
        "log" => eprintln!("[codec js] {}", v["msg"].as_str().unwrap_or("")),
        "restart" => {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).spawn();
            }
            window.application().map(|a| a.quit());
        }
        _ => {}
    }
}

/// Id of the last now-playing notification, so each new song replaces it.
static NP_NOTIFY_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Desktop notification for every new track, sent straight to the notification
/// daemon over D-Bus (org.freedesktop.Notifications). GNotification goes through
/// the desktop portal on newer GLib, which drops it on Hyprland and other
/// compositors without a portal notification backend.
fn notify_now_playing(v: &Value) {
    let title = v["title"].as_str().filter(|s| !s.is_empty()).unwrap_or("Unknown");
    let artist = v["artist"].as_str().filter(|s| !s.is_empty()).unwrap_or("Unknown");
    let body = format!("{} by {}", glib::markup_escape_text(title), glib::markup_escape_text(artist));

    let mut hints = std::collections::HashMap::<String, glib::Variant>::new();
    hints.insert("desktop-entry".into(), "codec-player".to_variant());
    hints.insert("category".into(), "x-codec.nowplaying".to_variant());
    hints.insert("transient".into(), true.to_variant());
    // Local cover art when the track has it, otherwise the Codec icon.
    let cover = v["art"]
        .as_str()
        .filter(|a| a.starts_with("codec://app/cover?"))
        .and_then(|a| query_param(a, "p"))
        .map(PathBuf::from)
        .filter(|p| inside_music_folders(p))
        .and_then(|p| cover_bytes(&p));
    if let Some((bytes, mime)) = cover {
        let dir = glib::user_cache_dir().join("codec");
        let ext = if mime.contains("png") { "png" } else { "jpg" };
        let file = dir.join(format!("now-playing.{ext}"));
        if fs::create_dir_all(&dir).is_ok() && fs::write(&file, bytes).is_ok() {
            hints.insert("image-path".into(), file.to_string_lossy().to_string().to_variant());
        }
    }

    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
    let args = (
        "Codec",
        NP_NOTIFY_ID.load(std::sync::atomic::Ordering::Relaxed),
        "codec-player",
        "Now playing",
        body.as_str(),
        Vec::<String>::new(),
        hints,
        4500i32,
    )
        .to_variant();
    bus.call(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "Notify",
        Some(&args),
        Some(glib::VariantTy::new("(u)").unwrap()),
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
        |res| match res {
            Ok(r) => {
                if let Some((id,)) = r.get::<(u32,)>() {
                    NP_NOTIFY_ID.store(id, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Err(e) => eprintln!("[codec] notification failed: {e}"),
        },
    );
}

// ───────────────────────── UI ─────────────────────────

fn load_geometry() -> (i32, i32, bool) {
    let txt = fs::read_to_string(data_dir().join("window")).unwrap_or_default();
    let v: Vec<i32> = txt.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    match v.as_slice() {
        [w, h, m] if *w > 300 && *h > 300 => (*w, *h, *m != 0),
        _ => (1360, 860, false),
    }
}

/// Keep playback smooth while a game runs. Games get boosted (ananicy-cpp "Game" = nice -5,
/// gamemode), while WebKit's sandbox launcher `bwrap` is classed as a background "Service"
/// (nice 10) — so every GStreamer audio thread in the web process starts at nice 10 and gets
/// starved. Raise Codec and all its WebKit child processes to the best priority RLIMIT_NICE
/// allows (-11 for the `audio` group; no root needed). Only ever raises, never lowers.
fn boost_priority() {
    let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    let target: i32 = if unsafe { libc::getrlimit(libc::RLIMIT_NICE, &mut lim) } == 0 {
        (20 - lim.rlim_cur.min(40) as i32).clamp(-11, 0)
    } else {
        0
    };
    let mut pids = vec![std::process::id()];
    let mut i = 0;
    while i < pids.len() && i < 64 {
        let pid = pids[i];
        i += 1;
        let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else { continue };
        for t in tasks.flatten() {
            let Some(tid) = t.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
            if let Ok(c) = fs::read_to_string(t.path().join("children")) {
                pids.extend(c.split_whitespace().filter_map(|x| x.parse::<u32>().ok()));
            }
            // per-thread nice: getpriority/setpriority with a TID act on that one thread
            let cur = unsafe { libc::getpriority(libc::PRIO_PROCESS as _, tid) };
            if cur > target {
                unsafe { libc::setpriority(libc::PRIO_PROCESS as _, tid, target) };
            }
        }
    }
}

fn build_ui(app: &gtk4::Application) {
    if let Some(w) = app.active_window() {
        w.present();
        return;
    }
    let _ = fs::create_dir_all(data_dir());
    restore_session();
    share::autostart();
    let cache = glib::user_cache_dir().join("codec");
    let _ = fs::create_dir_all(&cache);

    let context = WebContext::new();
    // WebKit's web process is sandboxed; local audio must be whitelisted
    // before the first page loads (hence: restart after adding a folder).
    for f in music_folders() {
        context.add_path_to_sandbox(&f, true);
    }
    context.register_uri_scheme("codec", handle_scheme);
    if let Some(sec) = context.security_manager() {
        sec.register_uri_scheme_as_secure("codec");
        sec.register_uri_scheme_as_cors_enabled("codec");
    }

    let session = NetworkSession::new(data_dir().join("web").to_str(), cache.to_str());
    let ucm = webkit6::UserContentManager::new();
    ucm.register_script_message_handler("codec", None);

    let policies = webkit6::WebsitePolicies::builder().autoplay(webkit6::AutoplayPolicy::Allow).build();
    let view = WebView::builder()
        .web_context(&context)
        .network_session(&session)
        .user_content_manager(&ucm)
        .website_policies(&policies)
        .build();
    view.set_background_color(&gdk::RGBA::new(0.043, 0.059, 0.09, 1.0));

    if let Some(s) = WebViewExt::settings(&view) {
        s.set_enable_media(true);
        s.set_enable_webaudio(true);
        s.set_enable_mediasource(true);
        s.set_media_playback_requires_user_gesture(false);
        s.set_enable_smooth_scrolling(true);
        // The page is our own embedded code; it fetches public music APIs and
        // plays file:// audio, which the same-origin policy would block.
        s.set_disable_web_security(true);
        s.set_allow_file_access_from_file_urls(true);
        s.set_allow_universal_access_from_file_urls(true);
        s.set_enable_developer_extras(std::env::var_os("CODEC_DEVTOOLS").is_some());
        s.set_user_agent_with_application_details(Some("Codec"), Some("1.0"));
        // Codec serves MPRIS itself (src/mpris.rs). WebKit's Media Session
        // bridge would add a second, unmatched "Codec" player.
        if let Some(list) = webkit6::Settings::all_features() {
            for i in 0..list.length() {
                if let Some(f) = list.get(i).filter(|f| f.identifier().as_deref() == Some("MediaSession")) {
                    s.set_feature_enabled(&f, false);
                }
            }
        }
    }

    let (w, h, maxed) = load_geometry();
    let window = gtk4::ApplicationWindow::builder()
        .application(app)
        .title("Codec")
        .icon_name("codec-player")
        .default_width(w)
        .default_height(h)
        .child(&view)
        .build();
    if maxed {
        window.maximize();
    }
    mpris::start(&view, &window);

    {
        let view = view.clone();
        let win = window.clone();
        ucm.connect_script_message_received(Some("codec"), move |_, val| {
            handle_message(&view, &win, &val.to_str());
        });
    }

    // Dev/test hook: CODEC_TEST_JS=/path/script.js is evaluated once the UI has loaded.
    if let Ok(path) = std::env::var("CODEC_TEST_JS") {
        view.connect_load_changed(move |v, ev| {
            if ev == webkit6::LoadEvent::Finished {
                if let Ok(js) = fs::read_to_string(&path) {
                    v.evaluate_javascript(&js, None, None, gio::Cancellable::NONE, |_| {});
                }
            }
        });
    }

    // Never navigate the app view away; links go to the system browser.
    {
        let win = window.clone();
        view.connect_decide_policy(move |_, decision, kind| {
            if kind == webkit6::PolicyDecisionType::NewWindowAction {
                if let Some(nav) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>() {
                    if let Some(u) = nav.navigation_action().and_then(|a| a.request()).and_then(|r| r.uri()) {
                        gtk4::UriLauncher::new(&u).launch(Some(&win), gio::Cancellable::NONE, |_| {});
                    }
                }
                decision.ignore();
                return true;
            }
            if kind == webkit6::PolicyDecisionType::NavigationAction {
                if let Some(nav) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>() {
                    let uri = nav.navigation_action().and_then(|a| a.request()).and_then(|r| r.uri());
                    if let Some(u) = uri {
                        if !u.starts_with("codec://") && std::env::var_os("CODEC_TEST_JS").is_none() {
                            gtk4::UriLauncher::new(&u).launch(Some(&win), gio::Cancellable::NONE, |_| {});
                            decision.ignore();
                            return true;
                        }
                    }
                }
            }
            false
        });
    }

    view.connect_title_notify(|v| {
        if let (Some(t), Some(win)) = (v.title(), v.root().and_downcast::<gtk4::Window>()) {
            win.set_title(Some(if t.is_empty() { "Codec" } else { t.as_str() }));
        }
    });

    window.connect_close_request(|win| {
        let (w, h) = win.default_size();
        let _ = fs::write(data_dir().join("window"), format!("{w} {h} {}", win.is_maximized() as i32));
        glib::Propagation::Proceed
    });

    let start = std::env::var("CODEC_URL").unwrap_or_else(|_| "codec://app/index.html".into());
    view.load_uri(&start);
    window.present();

    // GStreamer starts new threads for each song, so re-check every few seconds.
    boost_priority();
    glib::timeout_add_seconds_local(4, || {
        boost_priority();
        glib::ControlFlow::Continue
    });
}

fn main() -> glib::ExitCode {
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    glib::set_application_name("Codec");
    glib::set_prgname(Some("codec-player"));
    // CODEC_APP_ID lets a test instance run beside the user's own window.
    let app_id = std::env::var("CODEC_APP_ID").unwrap_or_else(|_| APP_ID.to_string());
    let app = gtk4::Application::builder().application_id(app_id.as_str()).build();
    app.connect_activate(build_ui);
    app.run_with_args::<&str>(&[])
}
