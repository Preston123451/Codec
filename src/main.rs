// Codec — a free, ad-free, code-themed music player.
//
// The UI is plain HTML/CSS/JS embedded in the binary and served from the
// `codec://app/` scheme into a web view. Rust handles what a page can't:
// scanning local music folders (tags + cover art), saving playlists, folder
// pickers and the SYNTAX palette from ~/.config/heat/palette.css.
//
// This file is shared by both versions. The window itself is in linux.rs
// (GTK 4 + WebKitGTK 6) and win.rs (WebView2).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use lofty::prelude::*;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod mpris;
mod share;
#[cfg(windows)]
mod win;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
use win as platform;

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
    platform::data_dir()
}
fn config_dir() -> PathBuf {
    platform::config_dir()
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

fn hash_password(pass: &str) -> Result<String, String> {
    use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
    if pass.chars().count() < 6 {
        return Err("password must be at least 6 characters".into());
    }
    let salt = SaltString::generate(&mut OsRng);
    Ok(argon2::Argon2::default().hash_password(pass.as_bytes(), &salt).map_err(|e| e.to_string())?.to_string())
}

/// Replace an account's password hash; everything else in the account is kept.
fn set_password_hash(key: &str, hash: &str) -> Result<(), String> {
    let mut acc = account_json(key).ok_or("no such account")?;
    acc["hash"] = json!(hash);
    write_private(&accounts_dir().join(key).join("account.json"), &acc.to_string()).map_err(|e| e.to_string())
}

fn sign_up(user: &str, pass: &str) -> Result<String, String> {
    create_account(user, &hash_password(pass)?)
}

/// Create an account from an already hashed password. Never replaces one.
fn create_account(user: &str, hash: &str) -> Result<String, String> {
    let user = user.trim();
    if !valid_username(user) {
        return Err("username: 2–32 letters, numbers, _ . -".into());
    }
    let key = user.to_lowercase();
    let dir = accounts_dir().join(&key);
    if dir.join("account.json").exists() {
        return Err("that username is taken".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let created = platform::now_iso();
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

/// Write a file readable only by the owner (0600; on Windows the user's
/// AppData folder is already private to them).
fn write_private(path: &Path, data: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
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
        out.push(platform::music_dir());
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
            let rel = p.strip_prefix(&lib).ok().map(log_key);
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
                "src": platform::file_url(p),
                "art": if cover { platform::cover_url(&path) } else { String::new() },
                "path": path,
            })
        })
        .collect();
    let folders: Vec<String> = music_folders().iter().map(|p| p.display().to_string()).collect();
    json!({ "folders": folders, "tracks": tracks }).to_string()
}

// ───────────────────────── import into shared library ─────────────────────────

/// A library file's name in .codec-added.jsonl: relative, always with `/`, so
/// a library folder copied between Linux and Windows keeps its history.
fn log_key(rel: &Path) -> String {
    let s = rel.to_string_lossy().to_string();
    if cfg!(windows) { s.replace('\\', "/") } else { s }
}

#[cfg(windows)]
fn safe_name(s: &str) -> String {
    win::safe_name(s)
}

#[cfg(not(windows))]
fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c })
        .collect();
    let t = t.trim().trim_start_matches('.').trim();
    let t: String = t.chars().take(120).collect();
    if t.is_empty() { "Unknown".into() } else { t }
}

fn make_read_only(p: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o444));
    }
    #[cfg(not(unix))]
    if let Ok(m) = fs::metadata(p) {
        let mut perm = m.permissions();
        perm.set_readonly(true);
        let _ = fs::set_permissions(p, perm);
    }
}

/// Copy audio files (or whole folders) into the shared library as
/// Artist/Album/file. Returns (added, already-there, failed).
fn import_paths(paths: Vec<PathBuf>, user: String) -> (usize, usize, usize) {
    use std::io::Write;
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
    let now = platform::now_iso();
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
                make_read_only(&dest);
                if let (Some(l), Ok(rel)) = (log.as_mut(), dest.strip_prefix(&lib)) {
                    let _ = writeln!(l, "{}", json!({ "file": log_key(rel), "by": user, "at": now, "from": src.file_name().map(|n| n.to_string_lossy().to_string()) }));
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
    let palette = platform::palette_file();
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

fn query_param(uri: &str, key: &str) -> Option<String> {
    let q = uri.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == key).then(|| platform::unescape(v))
    })
}

// ───────────────────────── shared by both windows ─────────────────────────

/// `/auth`: who is signed in, and the accounts on this PC.
fn auth_json() -> String {
    json!({ "user": current_display_name(), "accounts": list_accounts() }).to_string()
}

/// `/state`: the signed-in account's playlists and settings.
fn state_json() -> String {
    state_file().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_else(|| "{}".into())
}

/// `/phoneops`: playlist edits made on a phone for the signed-in account (see share.rs).
fn phoneops_json() -> String {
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
    Value::Array(mine).to_string()
}

/// Messages from the page that need no window. `call(func, arg)` runs
/// `window.func(arg)` in the page. Returns false if `v` isn't one of them.
fn handle_common(v: &Value, call: &dyn Fn(&str, &Value)) -> bool {
    match v["cmd"].as_str().unwrap_or("") {
        "save" => {
            if let (Some(file), Some(data)) = (state_file(), v["data"].as_str()) {
                if let Err(e) = write_private(&file, data) {
                    eprintln!("[codec] could not save {}: {e}", file.display());
                }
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
                    call("codecAuth", &json!({ "ok": true, "user": current_display_name(), "isNew": v["cmd"] == "signUp" }));
                }
                Err(e) => call("codecAuth", &json!({ "ok": false, "error": e })),
            }
        }
        "removeFolder" => {
            if let Some(p) = v["path"].as_str() {
                let mut f = user_folders();
                f.retain(|x| x != Path::new(p));
                save_folders(&f);
                call("codecFoldersChanged", &json!(true));
            }
        }
        "shareSet" => {
            let on = v["enabled"].as_bool().unwrap_or(false);
            let r = share::set_enabled(on);
            call("codecShareChanged", &json!({ "ok": r.is_ok(), "error": r.err() }));
        }
        // the person at this PC allowed or refused a password reset from a phone
        "pwReset" => {
            let r = share::answer_reset(v["id"].as_str().unwrap_or(""), v["ok"].as_bool().unwrap_or(false));
            call("codecPwReset", &json!({ "ok": r.is_ok(), "created": r == Ok(true), "error": r.err() }));
        }
        "shareNewPin" => {
            share::new_pin();
            call("codecShareChanged", &json!({ "ok": true }));
        }
        "log" => eprintln!("[codec js] {}", v["msg"].as_str().unwrap_or("")),
        _ => return false,
    }
    true
}

/// Remember a folder picked in "add folder".
fn link_folder(path: PathBuf) {
    let mut f = user_folders();
    if !f.contains(&path) {
        f.push(path);
    }
    save_folders(&f);
}

#[cfg(target_os = "linux")]
fn main() -> gtk4::glib::ExitCode {
    linux::main()
}

#[cfg(windows)]
fn main() {
    win::main()
}