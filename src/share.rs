// Home sharing: a small HTTP server on the home network so other devices
// (a family PC, an iPhone) can listen to the Codec library in a browser and
// add music to it. Household PIN required, home-network addresses only,
// and there is no way to delete anything.

use crate::{config_dir, cover_bytes, data_dir, import_paths, inside_music_folders, safe_name, AUDIO_EXT, LIBRARY_CACHE};
use password_hash::rand_core::{OsRng, RngCore};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Seek, SeekFrom},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const REMOTE_HTML: &str = include_str!("../ui/remote.html");
const ICON: &[u8] = include_bytes!("../assets/codec.svg");
const MAX_UPLOAD: u64 = 1 << 30; // 1 GiB per file
/// Web origins allowed to call the API (the Codec iPhone web app on GitHub Pages).
const DEFAULT_ORIGINS: &[&str] = &["https://preston123451.github.io"];

thread_local! {
    // Each request is handled on its own thread, so the allowed CORS origin
    // for the current request can live here.
    static CORS_ORIGIN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn finish<R: Read>(req: Request, mut resp: Response<R>) {
    if let Some(o) = CORS_ORIGIN.with(|c| c.borrow().clone()) {
        resp.add_header(header("Access-Control-Allow-Origin", &o));
        resp.add_header(header("Access-Control-Allow-Credentials", "true"));
        resp.add_header(header("Vary", "Origin"));
        resp.add_header(header("Access-Control-Expose-Headers", "Content-Range, Content-Length"));
    }
    let _ = req.respond(resp);
}

/// Bumped whenever the library changes from a remote upload; the desktop UI polls it.
pub static LIB_VERSION: AtomicU64 = AtomicU64::new(0);
static SERVER: Mutex<Option<Arc<Server>>> = Mutex::new(None);
static TOKENS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(load_tokens()));
static FAILS: LazyLock<Mutex<HashMap<IpAddr, (u32, Instant)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// Playlist edits from phones for the account signed in on this PC: the desktop UI
/// owns that account's playlists.json, so it drains these (codec://app/phoneops) and
/// applies them itself. (account key, op)
pub static PHONE_OPS: LazyLock<Mutex<Vec<(String, Value)>>> = LazyLock::new(|| Mutex::new(Vec::new()));
/// Serializes reads/writes of playlist files done by the server.
pub static PL_LOCK: Mutex<()> = Mutex::new(());

// ───────────────────────── password reset from a phone ─────────────────────────
// Anyone with the household PIN can pick any name, so the PIN alone must not be
// enough to take over an account: a reset waits until it is allowed on this PC.

const RESET_WAIT: Duration = Duration::from_secs(300);

struct Reset {
    id: String,
    key: String,
    /// Set when there is no such account yet: allowing it creates one with this name.
    create: Option<String>,
    hash: String,
    from: IpAddr,
    at: Instant,
    state: &'static str, // waiting | done | denied | failed
}
static RESET: Mutex<Option<Reset>> = Mutex::new(None);

fn request_reset(key: String, create: Option<String>, pass: &str, from: IpAddr) -> Result<String, String> {
    let waiting = |r: &Option<Reset>| r.as_ref().is_some_and(|r| r.state == "waiting" && r.at.elapsed() < RESET_WAIT);
    let busy = || "another reset is waiting for an answer on the PC".to_string();
    if waiting(&RESET.lock().unwrap()) {
        return Err(busy());
    }
    let hash = crate::hash_password(pass)?;
    let mut slot = RESET.lock().unwrap();
    if waiting(&slot) {
        return Err(busy());
    }
    let id = random_hex(16);
    *slot = Some(Reset { id: id.clone(), key, create, hash, from, at: Instant::now(), state: "waiting" });
    Ok(id)
}

/// The reset the PC should ask about, or null.
pub fn pending_reset() -> Value {
    match RESET.lock().unwrap().as_ref() {
        Some(r) if r.state == "waiting" && r.at.elapsed() < RESET_WAIT => json!({ "id": r.id, "name": r.create.as_ref().unwrap_or(&r.key), "create": r.create.is_some(), "from": r.from.to_string() }),
        _ => Value::Null,
    }
}

/// Answered on the PC: change the password (or create the account), or refuse.
/// Returns whether an account was created.
pub fn answer_reset(id: &str, ok: bool) -> Result<bool, String> {
    let mut slot = RESET.lock().unwrap();
    let r = slot
        .as_mut()
        .filter(|r| r.id == id && r.state == "waiting" && r.at.elapsed() < RESET_WAIT)
        .ok_or("that request has expired")?;
    let res = match &r.create {
        _ if !ok => Ok(false),
        Some(name) => crate::create_account(name, &r.hash).map(|_| true),
        None => crate::set_password_hash(&r.key, &r.hash).map(|_| false),
    };
    r.state = if res.is_err() { "failed" } else if ok { "done" } else { "denied" };
    r.hash.clear();
    res
}

fn reset_state(id: &str, key: &str) -> &'static str {
    match RESET.lock().unwrap().as_ref() {
        Some(r) if r.id == id && r.key == key => {
            if r.state == "waiting" && r.at.elapsed() >= RESET_WAIT { "expired" } else { r.state }
        }
        _ => "expired",
    }
}

// ───────────────────────── config ─────────────────────────

fn config_file() -> PathBuf {
    config_dir().join("sharing.json")
}
fn tokens_file() -> PathBuf {
    data_dir().join("sharing-tokens.json")
}

fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn random_pin() -> String {
    format!("{:06}", OsRng.next_u32() % 1_000_000)
}

pub fn config() -> Value {
    let mut c: Value = fs::read_to_string(config_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}));
    let mut dirty = false;
    if !c["pin"].is_string() {
        c["pin"] = json!(random_pin());
        dirty = true;
    }
    if !c["port"].is_u64() {
        c["port"] = json!(7790);
        dirty = true;
    }
    if !c["enabled"].is_boolean() {
        c["enabled"] = json!(false);
        dirty = true;
    }
    if dirty {
        save_config(&c);
    }
    c
}

fn save_config(c: &Value) {
    let _ = fs::create_dir_all(config_dir());
    let _ = crate::write_private(&config_file(), &c.to_string());
}

fn load_tokens() -> HashMap<String, String> {
    fs::read_to_string(tokens_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}
fn save_tokens(t: &HashMap<String, String>) {
    let _ = crate::write_private(&tokens_file(), &serde_json::to_string(t).unwrap_or_default());
}

pub fn set_enabled(on: bool) -> Result<(), String> {
    let mut c = config();
    c["enabled"] = json!(on);
    save_config(&c);
    if on { start() } else { stop(); Ok(()) }
}

/// New PIN signs every device out.
pub fn new_pin() {
    let mut c = config();
    c["pin"] = json!(random_pin());
    save_config(&c);
    let mut t = TOKENS.lock().unwrap();
    t.clear();
    save_tokens(&t);
}

// ───────────────────────── server lifecycle ─────────────────────────

pub fn start() -> Result<(), String> {
    let mut slot = SERVER.lock().unwrap();
    if slot.is_some() {
        return Ok(());
    }
    let port = config()["port"].as_u64().unwrap_or(7790) as u16;
    // tests stay on this PC
    let host = if std::env::var_os("CODEC_TEST_JS").is_some() { "127.0.0.1" } else { "0.0.0.0" };
    let server = Arc::new(Server::http((host, port)).map_err(|e| format!("port {port}: {e}"))?);
    let s2 = server.clone();
    std::thread::spawn(move || {
        for req in s2.incoming_requests() {
            std::thread::spawn(move || handle(req));
        }
    });
    *slot = Some(server);
    Ok(())
}

pub fn stop() {
    if let Some(s) = SERVER.lock().unwrap().take() {
        s.unblock();
    }
}

pub fn autostart() {
    if config()["enabled"].as_bool().unwrap_or(false) {
        if let Err(e) = start() {
            eprintln!("[codec] home sharing: {e}");
        }
    }
}

fn lan_ip() -> Option<IpAddr> {
    // No packet is sent; this just asks the OS which interface would be used.
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.255.255.255:9").or_else(|_| s.connect("192.168.255.255:9")).ok()?;
    Some(s.local_addr().ok()?.ip())
}

fn qr_svg(text: &str) -> String {
    qrcode::QrCode::new(text.as_bytes())
        .map(|q| {
            q.render::<qrcode::render::svg::Color>()
                .min_dimensions(180, 180)
                .dark_color(qrcode::render::svg::Color("#0b0f17"))
                .light_color(qrcode::render::svg::Color("#ffffff"))
                .build()
        })
        .unwrap_or_default()
}

fn tailscale() -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new("tailscale");
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: no console window flashing up behind Codec
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    }
    c
}

/// The PC's Tailscale HTTPS address (https://<machine>.<tailnet>.ts.net), if
/// Tailscale is running and `tailscale serve` points at Codec's port.
fn tailscale_url(port: u64) -> Option<String> {
    let out = tailscale().args(["status", "--json"]).output().ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let dns = v["Self"]["DNSName"].as_str()?.trim_end_matches('.').to_string();
    if dns.is_empty() {
        return None;
    }
    let serve = tailscale().args(["serve", "status"]).output().ok()?;
    let txt = String::from_utf8_lossy(&serve.stdout);
    txt.contains(&format!("127.0.0.1:{port}")).then(|| format!("https://{dns}"))
}

/// Tailnet devices (for showing whether the phone has joined).
fn tailscale_peers() -> Vec<String> {
    tailscale()
        .args(["status", "--json"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
        .and_then(|v| v["Peer"].as_object().map(|m| m.values().filter_map(|p| p["HostName"].as_str().map(String::from)).collect()))
        .unwrap_or_default()
}

pub fn status() -> Value {
    let c = config();
    let port = c["port"].as_u64().unwrap_or(7790);
    let running = SERVER.lock().unwrap().is_some();
    let ip_url = lan_ip().map(|ip| format!("http://{ip}:{port}"));
    let host = glib_hostname();
    let mut urls = vec![];
    if let Some(u) = &ip_url {
        urls.push(u.clone());
    }
    if let Some(h) = host {
        urls.push(format!("http://{h}.local:{port}"));
    }
    let ts = tailscale_url(port);
    // QR opens the iPhone app with the Tailscale address pre-filled.
    let qr_target = ts
        .as_ref()
        .map(|u| format!("https://preston123451.github.io/Codec/?server={}", u))
        .or(ip_url.clone());
    json!({
        "enabled": c["enabled"], "running": running, "pin": c["pin"], "port": port,
        "tailscale": ts, "peers": tailscale_peers(), "appUrl": "https://preston123451.github.io/Codec/",
        "urls": urls, "qr": qr_target.as_deref().map(qr_svg).unwrap_or_default(),
        "devices": TOKENS.lock().unwrap().values().cloned().collect::<Vec<_>>(),
    })
}

fn glib_hostname() -> Option<String> {
    let name = if cfg!(windows) { std::env::var("COMPUTERNAME").ok() } else { fs::read_to_string("/etc/hostname").ok() };
    name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

// ───────────────────────── request handling ─────────────────────────

fn is_home_network(ip: IpAddr) -> bool {
    match ip {
        // 100.64.0.0/10 = Tailscale / CGNAT addresses (your private tailnet)
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local() || (v.octets()[0] == 100 && (v.octets()[1] & 0xc0) == 64),
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return m.is_private() || m.is_loopback() || m.is_link_local();
            }
            let s = v.segments()[0];
            v.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
    }
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn send_json(req: Request, code: u16, v: &Value) {
    let r = Response::from_string(v.to_string())
        .with_status_code(StatusCode(code))
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("Cache-Control", "no-store"));
    finish(req, r);
}

fn query(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
            if let Ok(x) = u8::from_str_radix(hex, 16) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn token_of(req: &Request) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| h.field.equiv("Cookie"))
        .and_then(|h| {
            h.value.as_str().split(';').find_map(|c| c.trim().strip_prefix("codec_t=").map(String::from))
        })
}

fn who(req: &Request, url: &str) -> Option<String> {
    let bearer = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Bearer ").map(|s| s.trim().to_string()));
    let t = bearer.or_else(|| token_of(req)).or_else(|| query(url, "t"))?;
    TOKENS.lock().unwrap().get(&t).cloned()
}

fn handle(mut req: Request) {
    let remote = req.remote_addr().map(|a| a.ip());
    if !remote.is_some_and(is_home_network) {
        finish(req, Response::from_string("home network only").with_status_code(StatusCode(403)));
        return;
    }
    let ip = remote.unwrap();
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let method = req.method().clone();

    let origin = req.headers().iter().find(|h| h.field.equiv("Origin")).map(|h| h.value.as_str().to_string());
    let allowed: Vec<String> = config()["allowOrigins"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_else(|| DEFAULT_ORIGINS.iter().map(|s| s.to_string()).collect());
    let ok_origin = origin.filter(|o| allowed.iter().any(|a| a == o));
    CORS_ORIGIN.with(|c| *c.borrow_mut() = ok_origin.clone());
    if method == Method::Options {
        let mut r = Response::empty(StatusCode(204));
        if ok_origin.is_some() {
            r.add_header(header("Access-Control-Allow-Methods", "GET, POST, OPTIONS"));
            r.add_header(header("Access-Control-Allow-Headers", "Authorization, Content-Type, Range"));
            r.add_header(header("Access-Control-Max-Age", "86400"));
        }
        return finish(req, r);
    }

    match (&method, path.as_str()) {
        (Method::Get, "/") => {
            let r = Response::from_string(REMOTE_HTML)
                .with_header(header("Content-Type", "text/html; charset=utf-8"))
                .with_header(header("Cache-Control", "no-store"));
            finish(req, r);
        }
        (Method::Get, "/icon.svg") => {
            finish(req, Response::from_data(ICON).with_header(header("Content-Type", "image/svg+xml")));
        }
        (Method::Post, "/api/login") => {
            {
                let mut f = FAILS.lock().unwrap();
                if let Some((n, t)) = f.get(&ip) {
                    if *n >= 8 && t.elapsed() < Duration::from_secs(600) {
                        return send_json(req, 429, &json!({ "ok": false, "error": "too many tries — wait 10 minutes" }));
                    }
                    if t.elapsed() >= Duration::from_secs(600) {
                        f.remove(&ip);
                    }
                }
            }
            let mut body = String::new();
            let _ = req.as_reader().take(4096).read_to_string(&mut body);
            let v: Value = serde_json::from_str(&body).unwrap_or_default();
            let pin = config()["pin"].as_str().unwrap_or("").to_string();
            let name: String = v["name"].as_str().unwrap_or("").trim().chars().take(32).collect();
            if v["pin"].as_str() == Some(pin.as_str()) && !pin.is_empty() {
                FAILS.lock().unwrap().remove(&ip);
                let name = if name.is_empty() { format!("guest@{ip}") } else { name };
                let tok = random_hex(24);
                {
                    let mut t = TOKENS.lock().unwrap();
                    t.insert(tok.clone(), name.clone());
                    save_tokens(&t);
                }
                let r = Response::from_string(json!({ "ok": true, "name": name, "token": tok }).to_string())
                    .with_header(header("Content-Type", "application/json"))
                    .with_header(header("Set-Cookie", &format!("codec_t={tok}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000")));
                finish(req, r);
            } else {
                let mut f = FAILS.lock().unwrap();
                let e = f.entry(ip).or_insert((0, Instant::now()));
                e.0 += 1;
                e.1 = Instant::now();
                send_json(req, 401, &json!({ "ok": false, "error": "wrong PIN" }));
            }
        }
        _ if path.starts_with("/api/") => {
            let Some(user) = who(&req, &url) else {
                return send_json(req, 401, &json!({ "ok": false, "error": "sign in" }));
            };
            api(req, &method, &path, &url, &user);
        }
        _ => {
            finish(req, Response::from_string("not found").with_status_code(StatusCode(404)));
        }
    }
}

fn api(mut req: Request, method: &Method, path: &str, url: &str, user: &str) {
    match (method, path) {
        (Method::Get, "/api/whoami") => send_json(req, 200, &json!({ "ok": true, "name": user })),
        (Method::Post, "/api/password") => {
            let mut body = String::new();
            let _ = req.as_reader().take(4096).read_to_string(&mut body);
            let v: Value = serde_json::from_str(&body).unwrap_or_default();
            let res = match (playlists_target(user).0, req.remote_addr()) {
                (Some(key), Some(a)) => request_reset(key, None, v["password"].as_str().unwrap_or(""), a.ip()),
                // moving to this PC: the phone brings its account along
                (None, Some(a)) if v["create"] == true => {
                    let name = user.trim();
                    if crate::valid_username(name) {
                        request_reset(name.to_lowercase(), Some(name.to_string()), v["password"].as_str().unwrap_or(""), a.ip())
                    } else {
                        Err("the name can only have letters, numbers and _ . - (2 to 32, no spaces)".into())
                    }
                }
                _ => Err(format!("no account named \"{user}\" on the PC")),
            };
            match res {
                Ok(id) => send_json(req, 200, &json!({ "ok": true, "id": id })),
                Err(e) => send_json(req, 400, &json!({ "ok": false, "error": e })),
            }
        }
        (Method::Get, "/api/password") => {
            let state = reset_state(&query(url, "id").unwrap_or_default(), &user.trim().to_lowercase());
            send_json(req, 200, &json!({ "ok": true, "state": state }))
        }
        // cheap change check for the phone: a fingerprint of the current library
        (Method::Get, "/api/version") => {
            use std::hash::{Hash, Hasher};
            let txt = cached_library();
            let mut h = std::collections::hash_map::DefaultHasher::new();
            txt.hash(&mut h);
            send_json(req, 200, &json!({ "ok": true, "version": format!("{:x}", h.finish()) }))
        }
        (Method::Get, "/api/library") => {
            let txt = cached_library();
            let v: Value = serde_json::from_str(&txt).unwrap_or_default();
            let tracks: Vec<Value> = v["tracks"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|t| {
                    json!({
                        "p": t["path"], "title": t["title"], "artist": t["artist"], "album": t["album"],
                        "track": t["track"], "duration": t["duration"], "cover": t["art"].as_str().is_some_and(|a| !a.is_empty()),
                        "addedBy": t["addedBy"], "shared": t["shared"],
                    })
                })
                .collect();
            send_json(req, 200, &json!({ "ok": true, "name": user, "version": LIB_VERSION.load(Ordering::Relaxed), "tracks": tracks }))
        }
        (Method::Get, "/api/file") => match query(url, "p").map(PathBuf::from).filter(|p| inside_music_folders(p)) {
            Some(p) => serve_file(req, &p),
            None => send_json(req, 404, &json!({ "ok": false })),
        },
        (Method::Get, "/api/cover") => match query(url, "p").and_then(|p| cover_bytes(Path::new(&p))) {
            Some((b, m)) => {
                finish(req, Response::from_data(b).with_header(header("Content-Type", &m)).with_header(header("Cache-Control", "max-age=86400")));
            }
            None => send_json(req, 404, &json!({ "ok": false })),
        },
        (Method::Post, "/api/upload") => {
            let name = safe_name(&query(url, "name").unwrap_or_default());
            let ext_ok = Path::new(&name)
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| AUDIO_EXT.contains(&x.to_ascii_lowercase().as_str()));
            if !ext_ok {
                return send_json(req, 415, &json!({ "ok": false, "error": "not an audio file" }));
            }
            if req.body_length().is_some_and(|n| n as u64 > MAX_UPLOAD) {
                return send_json(req, 413, &json!({ "ok": false, "error": "file too large (1 GB max)" }));
            }
            let dir = data_dir().join("incoming").join(random_hex(8));
            let tmp = dir.join(&name);
            let res = fs::create_dir_all(&dir).and_then(|_| {
                let mut f = fs::File::create(&tmp)?;
                let n = std::io::copy(&mut req.as_reader().take(MAX_UPLOAD + 1), &mut f)?;
                if n > MAX_UPLOAD {
                    return Err(std::io::Error::other("file too large"));
                }
                Ok(n)
            });
            let out = match res {
                Ok(_) => {
                    let (added, skipped, failed) = import_paths(vec![tmp.clone()], user.to_string());
                    *LIBRARY_CACHE.lock().unwrap() = None;
                    LIB_VERSION.fetch_add(1, Ordering::Relaxed);
                    json!({ "ok": failed == 0, "added": added, "skipped": skipped, "failed": failed })
                }
                Err(e) => json!({ "ok": false, "error": e.to_string() }),
            };
            let _ = fs::remove_dir_all(&dir);
            send_json(req, if out["ok"].as_bool() == Some(true) { 200 } else { 400 }, &out)
        }
        // phone playlists = the PC account with the same name (or a phone-only file)
        (Method::Get, "/api/playlists") => {
            let (acct, file) = playlists_target(user);
            let _g = PL_LOCK.lock().unwrap();
            let mut st = read_state(&file);
            if let Some(a) = &acct {
                let pending: Vec<Value> = PHONE_OPS.lock().unwrap().iter().filter(|(k, _)| k == a).map(|(_, o)| o.clone()).collect();
                apply_ops(&mut st, &pending);
            }
            let pls: Vec<Value> = st["playlists"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|p| {
                    let tracks: Vec<Value> = p["tracks"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .map(|t| json!({ "id": t["id"], "kind": t["kind"], "title": t["title"], "artist": t["artist"], "album": t["album"], "path": t["path"], "duration": t["duration"] }))
                        .collect();
                    json!({ "id": p["id"], "name": p["name"], "created": p["created"], "tracks": tracks })
                })
                .collect();
            send_json(req, 200, &json!({ "ok": true, "account": acct.is_some(), "playlists": pls }))
        }
        (Method::Post, "/api/playlists/ops") => {
            let mut body = String::new();
            let _ = req.as_reader().take(1 << 20).read_to_string(&mut body);
            let v: Value = serde_json::from_str(&body).unwrap_or_default();
            let raw = v["ops"].as_array().cloned().unwrap_or_default();
            let lib: Value = serde_json::from_str(&cached_library()).unwrap_or_default();
            let ops = clean_ops(&raw, &lib);
            let (acct, file) = playlists_target(user);
            let _g = PL_LOCK.lock().unwrap();
            let current = crate::CURRENT_USER.lock().unwrap().clone();
            let res = match acct {
                Some(a) if Some(&a) == current.as_ref() => {
                    PHONE_OPS.lock().unwrap().extend(ops.into_iter().map(|o| (a.clone(), o)));
                    Ok(())
                }
                _ => write_ops(&file, &ops),
            };
            match res {
                Ok(()) => send_json(req, 200, &json!({ "ok": true })),
                Err(e) => send_json(req, 500, &json!({ "ok": false, "error": e.to_string() })),
            }
        }
        _ => send_json(req, 404, &json!({ "ok": false })),
    }
}

// ───────────────────────── playlists ─────────────────────────

/// Where a phone user's playlists live: the PC account with the same name if there
/// is one (so phone and PC share them), otherwise a phone-only file.
pub fn playlists_target(user: &str) -> (Option<String>, PathBuf) {
    let key = user.trim().to_lowercase();
    if crate::valid_username(&key) && crate::accounts_dir().join(&key).join("account.json").exists() {
        let f = crate::accounts_dir().join(&key).join("playlists.json");
        return (Some(key), f);
    }
    (None, data_dir().join("phone-playlists").join(format!("{}.json", safe_name(&key))))
}

fn read_state(file: &Path) -> Value {
    let mut st: Value = fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    if !st.is_object() {
        st = json!({});
    }
    if !st["playlists"].is_array() {
        st["playlists"] = json!([]);
    }
    st
}

/// Apply ops to a playlists file the desktop UI isn't using right now.
pub fn write_ops(file: &Path, ops: &[Value]) -> std::io::Result<()> {
    if ops.is_empty() {
        return Ok(());
    }
    let mut st = read_state(file);
    apply_ops(&mut st, ops);
    if let Some(d) = file.parent() {
        fs::create_dir_all(d)?;
    }
    crate::write_private(file, &serde_json::to_string_pretty(&st).unwrap_or_default())
}

/// Same rules as applyPhoneOps() in ui/app.js; every op is safe to apply twice.
pub fn apply_ops(st: &mut Value, ops: &[Value]) {
    let Some(pls) = st["playlists"].as_array_mut() else { return };
    for o in ops {
        let Some(id) = o["id"].as_str() else { continue };
        let idx = pls.iter().position(|p| p["id"].as_str() == Some(id));
        match (o["op"].as_str().unwrap_or(""), idx) {
            ("create", None) => pls.push(json!({ "id": id, "name": o["name"], "tracks": [], "created": o["created"] })),
            ("rename", Some(i)) => pls[i]["name"] = o["name"].clone(),
            ("delete", Some(i)) => {
                pls.remove(i);
            }
            ("add", Some(i)) => {
                if !pls[i]["tracks"].is_array() {
                    pls[i]["tracks"] = json!([]);
                }
                let tr = pls[i]["tracks"].as_array_mut().unwrap();
                for t in o["tracks"].as_array().into_iter().flatten() {
                    if !tr.iter().any(|x| x["id"] == t["id"]) {
                        tr.push(t.clone());
                    }
                }
            }
            ("remove", Some(i)) => {
                if let Some(tr) = pls[i]["tracks"].as_array_mut() {
                    if let Some(j) = tr.iter().position(|x| x["id"] == o["track"]) {
                        tr.remove(j);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Check phone ops and turn added file paths into full library tracks (the same
/// objects the desktop puts in playlists). Paths not in the library are dropped.
fn clean_ops(raw: &[Value], lib: &Value) -> Vec<Value> {
    let by_path: HashMap<&str, &Value> = lib["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["path"].as_str().map(|p| (p, t)))
        .collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let mut out = Vec::new();
    for o in raw.iter().take(1000) {
        let id: String = o["id"].as_str().unwrap_or("").chars().take(64).collect();
        if id.is_empty() {
            continue;
        }
        let name: String = o["name"].as_str().unwrap_or("").trim().chars().take(80).collect();
        match o["op"].as_str().unwrap_or("") {
            "create" if !name.is_empty() => out.push(json!({ "op": "create", "id": id, "name": name, "created": o["created"].as_u64().unwrap_or(now) })),
            "rename" if !name.is_empty() => out.push(json!({ "op": "rename", "id": id, "name": name })),
            "delete" => out.push(json!({ "op": "delete", "id": id })),
            "add" => {
                let mut tracks: Vec<Value> = o["paths"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| p.as_str().and_then(|p| by_path.get(p)).map(|t| (*t).clone()))
                    .collect();
                // a phone moving here also sends songs that aren't files on this PC
                tracks.extend(o["items"].as_array().into_iter().flatten().filter_map(|i| match i["path"].as_str() {
                    Some(p) => by_path.get(p).map(|t| (*t).clone()),
                    None => catalog_item(i),
                }));
                if !tracks.is_empty() {
                    out.push(json!({ "op": "add", "id": id, "tracks": tracks }));
                }
            }
            "remove" => {
                if let Some(t) = o["track"].as_str() {
                    out.push(json!({ "op": "remove", "id": id, "track": t.chars().take(4096).collect::<String>() }));
                }
            }
            _ => {}
        }
    }
    out
}

/// A playlist entry without a file here, rebuilt from the few fields phones keep.
fn catalog_item(i: &Value) -> Option<Value> {
    let text = |k: &str, max: usize| i[k].as_str().unwrap_or("").chars().take(max).collect::<String>();
    let (id, kind) = (text("id", 4096), text("kind", 16));
    let title = text("title", 300);
    if id.is_empty() || title.is_empty() || !["local", "preview", "cc", "radio"].contains(&kind.as_str()) {
        return None;
    }
    let mut t = json!({
        "id": id, "kind": kind, "title": title, "artist": text("artist", 300), "album": text("album", 300),
        "duration": i["duration"].as_f64().unwrap_or(0.0), "art": "", "src": "",
    });
    if kind == "local" {
        t["path"] = json!(id.strip_prefix("local:").unwrap_or(""));
    }
    // Internet Archive ids say where the song is: ia:<item>/<file>
    if let Some((item, file)) = id.strip_prefix("ia:").and_then(|x| x.split_once('/')).filter(|_| kind == "cc") {
        let enc = |s: &str| {
            s.bytes()
                .map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
                .collect::<String>()
        };
        t["src"] = json!(format!("https://archive.org/download/{}/{}", enc(item), enc(file)));
        t["art"] = json!(format!("https://archive.org/services/img/{}", enc(item)));
        t["page"] = json!(format!("https://archive.org/details/{}", enc(item)));
    }
    Some(t)
}

fn cached_library() -> String {
    crate::library_json(false)
}

pub fn mime_for(p: &Path) -> &'static str {
    match p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref() {
        Some("mp3") => "audio/mpeg",
        Some("flac") => "audio/flac",
        Some("m4a") | Some("alac") | Some("aac") => "audio/mp4",
        Some("ogg") | Some("oga") => "audio/ogg",
        Some("opus") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("webm") => "audio/webm",
        Some("aiff") | Some("aif") => "audio/aiff",
        _ => "application/octet-stream",
    }
}

/// Stream a file with HTTP Range support (iOS Safari requires it for audio).
fn serve_file(req: Request, p: &Path) {
    let Ok(mut f) = fs::File::open(p) else { return send_json(req, 404, &json!({ "ok": false })) };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let range = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .and_then(|h| h.value.as_str().strip_prefix("bytes=").map(String::from));
    let mime = mime_for(p);
    if let Some(r) = range.filter(|_| len > 0) {
        let (a, b) = r.split_once('-').unwrap_or((r.as_str(), ""));
        let (start, end) = if a.is_empty() {
            let n: u64 = b.parse().unwrap_or(0).min(len);
            (len - n, len - 1)
        } else {
            let s: u64 = a.parse().unwrap_or(0);
            let e: u64 = b.parse().unwrap_or(len - 1).min(len - 1);
            (s, e)
        };
        if start > end || start >= len {
            finish(req, 
                Response::empty(StatusCode(416)).with_header(header("Content-Range", &format!("bytes */{len}"))),
            );
            return;
        }
        let n = end - start + 1;
        if f.seek(SeekFrom::Start(start)).is_err() {
            return send_json(req, 500, &json!({ "ok": false }));
        }
        let resp = Response::new(
            StatusCode(206),
            vec![
                header("Content-Type", mime),
                header("Accept-Ranges", "bytes"),
                header("Content-Range", &format!("bytes {start}-{end}/{len}")),
            ],
            f.take(n),
            Some(n as usize),
            None,
        );
        finish(req, resp);
    } else {
        let resp = Response::new(
            StatusCode(200),
            vec![header("Content-Type", mime), header("Accept-Ranges", "bytes")],
            f,
            Some(len as usize),
            None,
        );
        finish(req, resp);
    }
}
