// The Windows window: WebView2 (part of Windows 11) through tao + wry.
//
// The page is served from `codec://localhost/`, which WebView2 shows as
// `http://codec.localhost/`. Local songs are streamed from `/file?p=…` on the
// same scheme, so nothing listens on the network for normal playback. Media
// keys and the Windows media controls come from the page's Media Session.

use crate::*;
use std::{
    borrow::Cow,
    io::{Read, Seek, SeekFrom},
    os::windows::ffi::OsStrExt,
    sync::OnceLock,
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::{Icon, Window, WindowBuilder},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE},
        System::Threading::{CreateMutexW, WaitForSingleObject},
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                FindWindowW, IsIconic, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONERROR, SW_RESTORE, SW_SHOWNORMAL,
            },
        },
    },
};
use wry::{
    http::{Request, Response},
    NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
};

const ORIGIN: &str = "http://codec.localhost/";
/// Largest piece of a song sent at once; the player asks for the next one itself.
const CHUNK: u64 = 2 << 20;

// ───────────────────────── paths & helpers ─────────────────────────

/// Everything Codec saves: %LOCALAPPDATA%\Codec (CODEC_DATA_DIR overrides it for tests).
pub fn data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| match std::env::var_os("CODEC_DATA_DIR") {
        Some(d) => PathBuf::from(d),
        None => dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("Codec"),
    })
    .clone()
}
pub fn config_dir() -> PathBuf {
    data_dir()
}
pub fn music_dir() -> PathBuf {
    dirs::audio_dir().or_else(|| dirs::home_dir().map(|h| h.join("Music"))).unwrap_or_default()
}
pub fn palette_file() -> PathBuf {
    data_dir().join("palette.css")
}

/// UTC time as 2026-01-31T12:00:00Z.
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    iso_from_unix(secs)
}
fn iso_from_unix(secs: u64) -> String {
    let (days, s) = ((secs / 86400) as i64, secs % 86400);
    // civil-from-days (Howard Hinnant), for dates after 1970
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
/// Percent-decoding; `+` stays `+`.
pub fn unescape(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
pub fn file_url(p: &Path) -> String {
    format!("{ORIGIN}file?p={}", escape(&p.to_string_lossy()))
}
pub fn cover_url(path: &str) -> String {
    format!("{ORIGIN}cover?p={}", escape(path))
}

/// A file or folder name Windows accepts. Keeps the extension when shortening.
pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let t = t.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).trim();
    let t = if t.chars().count() > 80 {
        match t.rsplit_once('.').filter(|(_, e)| AUDIO_EXT.contains(&e.to_ascii_lowercase().as_str())) {
            Some((stem, ext)) => format!("{}.{ext}", stem.chars().take(75).collect::<String>().trim_end_matches(['.', ' '])),
            None => t.chars().take(80).collect::<String>().trim_end_matches(['.', ' ']).to_string(),
        }
    } else {
        t.to_string()
    };
    if t.is_empty() {
        return "Unknown".into();
    }
    // CON, NUL, COM1… are devices, with or without an extension
    let base = t.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |p: &str| base.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()));
    if ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || numbered("COM") || numbered("LPT") {
        return format!("_{t}");
    }
    t
}

// ───────────────────────── page & files ─────────────────────────

type Reply = Response<Cow<'static, [u8]>>;

fn reply(bytes: Vec<u8>, mime: &str) -> Reply {
    Response::builder()
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .body(Cow::Owned(bytes))
        .unwrap_or_default()
}
fn status(code: u16) -> Reply {
    Response::builder().status(code).body(Cow::Borrowed(&b""[..])).unwrap_or_default()
}

/// The page is written for `codec://app/`; here the same files live at the root.
fn page_text(s: &str) -> Vec<u8> {
    s.replace("codec://app/", "/").into_bytes()
}

fn serve(req: &Request<Vec<u8>>) -> Reply {
    let uri = req.uri().to_string();
    match req.uri().path() {
        "/" | "/index.html" => reply(page_text(INDEX_HTML), "text/html; charset=utf-8"),
        "/app.css" => reply(page_text(APP_CSS), "text/css; charset=utf-8"),
        "/app.js" => reply(page_text(APP_JS), "text/javascript; charset=utf-8"),
        "/theme.css" => reply(theme_css().into_bytes(), "text/css; charset=utf-8"),
        "/icon.svg" => reply(include_bytes!("../assets/codec.svg").to_vec(), "image/svg+xml"),
        "/share" => reply(share::status().to_string().into_bytes(), "application/json"),
        "/libversion" => {
            library_json(false);
            reply(share::LIB_VERSION.load(std::sync::atomic::Ordering::Relaxed).to_string().into_bytes(), "text/plain")
        }
        "/phoneops" => reply(phoneops_json().into_bytes(), "application/json"),
        "/pwreset" => reply(share::pending_reset().to_string().into_bytes(), "application/json"),
        "/auth" => reply(auth_json().into_bytes(), "application/json"),
        "/state" => reply(state_json().into_bytes(), "application/json"),
        "/library" => reply(library_json(query_param(&uri, "refresh").is_some()).into_bytes(), "application/json"),
        "/cover" => match query_param(&uri, "p").and_then(|p| cover_bytes(Path::new(&p))) {
            Some((b, m)) => reply(b, &m),
            None => status(404),
        },
        "/file" => {
            let range = req.headers().get("range").and_then(|v| v.to_str().ok());
            match query_param(&uri, "p").map(PathBuf::from).filter(|p| inside_music_folders(p)) {
                Some(p) => serve_song(&p, range).unwrap_or_else(|_| status(404)),
                None => status(404),
            }
        }
        _ => status(404),
    }
}

/// First and last byte to send for a Range header, or None if it can't be met.
fn byte_range(range: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = range.strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let last = len.checked_sub(1)?;
    let (start, end) = if a.is_empty() {
        (len.saturating_sub(b.parse().ok()?), last)
    } else {
        (a.parse().ok()?, if b.is_empty() { last } else { b.parse::<u64>().ok()?.min(last) })
    };
    (start <= end).then(|| (start, end.min(start + CHUNK - 1)))
}

fn serve_song(p: &Path, range: Option<&str>) -> std::io::Result<Reply> {
    let mut f = fs::File::open(p)?;
    let len = f.metadata()?.len();
    let mime = share::mime_for(p);
    let Some(range) = range else {
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        let mut r = reply(buf, mime);
        r.headers_mut().insert("Accept-Ranges", wry::http::HeaderValue::from_static("bytes"));
        return Ok(r);
    };
    let Some((start, end)) = byte_range(range, len) else {
        return Ok(Response::builder()
            .status(416)
            .header("Content-Range", format!("bytes */{len}"))
            .body(Cow::Borrowed(&b""[..]))
            .unwrap_or_default());
    };
    let mut buf = vec![0u8; (end - start + 1) as usize];
    f.seek(SeekFrom::Start(start))?;
    f.read_exact(&mut buf)?;
    Ok(Response::builder()
        .status(206)
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Content-Range", format!("bytes {start}-{end}/{len}"))
        .header("Content-Length", buf.len())
        .body(Cow::Owned(buf))
        .unwrap_or_default())
}

// ───────────────────────── Windows helpers ─────────────────────────

/// Open a web page or folder with its default app.
fn shell_open(target: &std::ffi::OsStr) {
    let wide: Vec<u16> = target.encode_wide().chain([0]).collect();
    unsafe { ShellExecuteW(None, windows::core::w!("open"), PCWSTR(wide.as_ptr()), None, None, SW_SHOWNORMAL) };
}
fn open_web(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        shell_open(url.as_ref());
    }
}

fn fatal(msg: &str) -> ! {
    unsafe { MessageBoxW(None, &HSTRING::from(msg), windows::core::w!("Codec"), MB_ICONERROR) };
    std::process::exit(1)
}

fn class_name() -> String {
    // CODEC_APP_ID lets a test instance run beside the user's own window.
    std::env::var("CODEC_APP_ID").unwrap_or_else(|_| APP_ID.to_string())
}

/// One Codec at a time: a second launch brings the first window forward.
fn single_instance(wait: bool) -> Option<HANDLE> {
    let class = HSTRING::from(class_name());
    unsafe {
        let m = CreateMutexW(None, true, &class).ok()?;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Some(m);
        }
        if wait {
            // restarting: the old window is still closing
            WaitForSingleObject(m, 8000);
            return Some(m);
        }
        let _ = CloseHandle(m);
        if let Ok(w) = FindWindowW(&class, None) {
            if IsIconic(w).as_bool() {
                let _ = ShowWindow(w, SW_RESTORE);
            }
            let _ = SetForegroundWindow(w);
        }
        std::process::exit(0)
    }
}

/// "Now playing" notification, only while another window is in front (Codec
/// shows its own popup). Each song replaces the last one.
fn notify_now_playing(v: &Value) -> windows::core::Result<()> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        Win32::{
            Foundation::ERROR_SUCCESS,
            System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
        },
    };
    let xml = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let field = |k: &str| xml(v[k].as_str().filter(|s| !s.is_empty()).unwrap_or("Unknown"));

    // Windows needs a name and icon registered for whoever sends a notification.
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    let ok = *REGISTERED.get_or_init(|| {
        let icon = data_dir().join("icon.png");
        let _ = fs::write(&icon, include_bytes!("../docs/icons/icon-192.png"));
        let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{APP_ID}"));
        [("DisplayName", "Codec".to_string()), ("IconUri", icon.to_string_lossy().to_string())].iter().all(|(name, val)| {
            let wide: Vec<u16> = val.encode_utf16().chain([0]).collect();
            unsafe {
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(*name), REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32)
                    == ERROR_SUCCESS
            }
        })
    });
    if !ok {
        return Ok(());
    }

    let mut image = String::new();
    let cover = v["art"]
        .as_str()
        .filter(|a| a.starts_with(ORIGIN))
        .and_then(|a| query_param(a, "p"))
        .and_then(|p| cover_bytes(Path::new(&p)));
    if let Some((bytes, mime)) = cover {
        let file = data_dir().join(if mime.contains("png") { "now-playing.png" } else { "now-playing.jpg" });
        if fs::write(&file, bytes).is_ok() {
            image = format!("<image placement=\"appLogoOverride\" src=\"{}\"/>", xml(&file.to_string_lossy()));
        }
    }
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{image}</binding></visual><audio silent=\"true\"/></toast>",
        field("title"),
        field("artist")
    )))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from("nowplaying"))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
}

// ───────────────────────── messages from the page ─────────────────────────

enum Ev {
    Message(String),
    /// Run window.func(arg) in the page.
    Call(String, Value),
    Title(String),
    Exit,
}

fn send_call(proxy: &EventLoopProxy<Ev>, func: &str, arg: Value) {
    let _ = proxy.send_event(Ev::Call(func.into(), arg));
}

fn js_call(view: &WebView, func: &str, arg: &Value) {
    let _ = view.evaluate_script(&format!("window.{func} && window.{func}({arg})"));
}

fn start_import(proxy: &EventLoopProxy<Ev>, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let user = current_display_name().unwrap_or_else(|| "unknown".into());
    send_call(proxy, "codecImporting", json!(paths.len()));
    let (a, s, f) = import_paths(paths, user);
    *LIBRARY_CACHE.lock().unwrap() = None;
    send_call(proxy, "codecImported", json!({ "added": a, "skipped": s, "failed": f }));
}

fn handle_message(view: &WebView, window: &Window, proxy: &EventLoopProxy<Ev>, msg: &str) {
    let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
    if handle_common(&v, &|func, arg| js_call(view, func, arg)) {
        return;
    }
    let signed_in = CURRENT_USER.lock().unwrap().is_some();
    // Dialogs and copying run on their own thread so the window stays live.
    let dialog = |title: &str| rfd::FileDialog::new().set_title(title).set_parent(window);
    let proxy = proxy.clone();
    match v["cmd"].as_str().unwrap_or("") {
        "signOut" => {
            *CURRENT_USER.lock().unwrap() = None;
            let _ = fs::remove_file(session_file());
            let _ = view.reload();
        }
        "addFolder" => {
            let d = dialog("Add music folder");
            std::thread::spawn(move || {
                if let Some(path) = d.pick_folder() {
                    link_folder(path);
                    send_call(&proxy, "codecFoldersChanged", json!(true));
                }
            });
        }
        "importFiles" if signed_in => {
            let d = dialog("Add music to the Codec library").add_filter("Audio", AUDIO_EXT);
            std::thread::spawn(move || start_import(&proxy, d.pick_files().unwrap_or_default()));
        }
        "importFolder" if signed_in => {
            let d = dialog("Add a folder of music to the Codec library");
            std::thread::spawn(move || start_import(&proxy, d.pick_folder().into_iter().collect()));
        }
        // test-only: import explicit paths (enabled only when CODEC_TEST_JS is set)
        "testImport" if std::env::var_os("CODEC_TEST_JS").is_some() => {
            let paths = v["paths"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(PathBuf::from)).collect()).unwrap_or_default();
            std::thread::spawn(move || start_import(&proxy, paths));
        }
        "openExternal" => open_web(v["url"].as_str().unwrap_or("")),
        "openFolder" => {
            if let Some(p) = v["path"].as_str().map(Path::new).filter(|p| p.is_dir()) {
                shell_open(p.as_os_str());
            }
        }
        "nowPlaying" if !window.is_focused() => {
            std::thread::spawn(move || {
                if let Err(e) = notify_now_playing(&v) {
                    eprintln!("[codec] notification failed: {e}");
                }
            });
        }
        "restart" => {
            if let Ok(exe) = std::env::current_exe() {
                share::stop();
                let _ = std::process::Command::new(exe).arg("--restarted").spawn();
            }
            let _ = proxy.send_event(Ev::Exit);
        }
        "flushed" => {
            let _ = proxy.send_event(Ev::Exit);
        }
        _ => {}
    }
}

// ───────────────────────── window ─────────────────────────

fn load_geometry() -> (f64, f64, bool) {
    let txt = fs::read_to_string(data_dir().join("window")).unwrap_or_default();
    let v: Vec<i32> = txt.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    match v.as_slice() {
        [w, h, m] if *w > 300 && *h > 300 => (*w as f64, *h as f64, *m != 0),
        _ => (1360.0, 860.0, false),
    }
}

fn save_geometry(window: &Window) {
    if window.is_minimized() {
        return;
    }
    let (mut w, mut h, _) = load_geometry();
    let maxed = window.is_maximized();
    if !maxed {
        let s: LogicalSize<f64> = window.inner_size().to_logical(window.scale_factor());
        (w, h) = (s.width, s.height);
    }
    let _ = fs::write(data_dir().join("window"), format!("{} {} {}", w.round(), h.round(), maxed as i32));
}

pub fn main() {
    let _instance = single_instance(std::env::args().any(|a| a == "--restarted"));
    if let Err(e) = fs::create_dir_all(data_dir()) {
        fatal(&format!("Codec can't create its data folder:\n{}\n\n{e}", data_dir().display()));
    }
    restore_session();
    share::autostart();

    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let (w, h, maxed) = load_geometry();
    let window = WindowBuilder::new()
        .with_title("Codec")
        .with_window_classname(class_name())
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_inner_size(LogicalSize::new(w, h))
        .with_min_inner_size(LogicalSize::new(480.0, 400.0))
        .with_maximized(maxed)
        .with_background_color((11, 15, 23, 255))
        .build(&event_loop)
        .unwrap_or_else(|e| fatal(&format!("Codec can't open a window: {e}")));

    let env = json!({ "os": "windows", "data": data_dir().to_string_lossy(), "music": music_dir().to_string_lossy() });
    let test_js = std::env::var("CODEC_TEST_JS").ok().and_then(|p| fs::read_to_string(p).ok());
    let mut context = WebContext::new(Some(data_dir().join("web")));
    let (ipc, title, loaded) = (proxy.clone(), proxy.clone(), std::cell::Cell::new(false));
    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_asynchronous_custom_protocol("codec".into(), |_, req, responder| {
            std::thread::spawn(move || responder.respond(serve(&req)));
        })
        .with_initialization_script(format!("window.CODEC_ENV = {env};"))
        .with_ipc_handler(move |m| {
            let _ = ipc.send_event(Ev::Message(m.into_body()));
        })
        .with_document_title_changed_handler(move |t| {
            let _ = title.send_event(Ev::Title(t));
        })
        // Never navigate the app view away; links go to the system browser.
        .with_navigation_handler(|u| {
            let ours = u.starts_with(ORIGIN) || u.starts_with("codec://");
            if !ours {
                open_web(&u);
            }
            ours
        })
        .with_new_window_req_handler(|u, _| {
            open_web(&u);
            NewWindowResponse::Deny
        })
        // The page is our own embedded code; it calls public music APIs that the
        // same-origin policy would block (same setting as the Linux version).
        .with_additional_browser_args(
            "--disable-web-security --autoplay-policy=no-user-gesture-required \
             --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
        )
        .with_browser_accelerator_keys(false)
        .with_devtools(std::env::var_os("CODEC_DEVTOOLS").is_some())
        .with_background_color((11, 15, 23, 255))
        .with_url("codec://localhost/index.html");
    // Dev/test hook: CODEC_TEST_JS=C:\path\script.js runs once the UI has loaded.
    if let Some(js) = test_js {
        let p = proxy.clone();
        builder = builder.with_on_page_load_handler(move |ev, _| {
            if matches!(ev, wry::PageLoadEvent::Finished) && !loaded.replace(true) {
                send_call(&p, "eval", json!(js));
            }
        });
    }
    let view = builder.build(&window).unwrap_or_else(|e| {
        fatal(&format!("Codec needs the Microsoft Edge WebView2 Runtime, which could not be started.\nGet it from https://aka.ms/webview2\n\n{e}"))
    });

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Ev::Message(m)) => handle_message(&view, &window, &proxy, &m),
            Event::UserEvent(Ev::Call(f, arg)) => js_call(&view, &f, &arg),
            Event::UserEvent(Ev::Title(t)) => window.set_title(if t.is_empty() { "Codec" } else { &t }),
            Event::UserEvent(Ev::Exit) => *flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                // Let the page save its last change, then exit ("flushed").
                save_geometry(&window);
                window.set_visible(false);
                let _ = view.evaluate_script("window.codecFlush ? window.codecFlush() : window.ipc.postMessage('{\"cmd\":\"flushed\"}')");
                let p = proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(2));
                    let _ = p.send_event(Ev::Exit);
                });
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_windows_accepts() {
        assert_eq!(safe_name("AC/DC"), "AC_DC");
        assert_eq!(safe_name("Who? What: \"Now\""), "Who_ What_ _Now_");
        assert_eq!(safe_name("Vol. 1..."), "Vol. 1");
        assert_eq!(safe_name("con"), "_con");
        assert_eq!(safe_name("NUL.mp3"), "_NUL.mp3");
        assert_eq!(safe_name("COM1"), "_COM1");
        assert_eq!(safe_name("Common"), "Common");
        assert_eq!(safe_name(" .. "), "Unknown");
        let long = safe_name(&format!("{}.flac", "é".repeat(200)));
        assert!(long.ends_with(".flac") && long.chars().count() <= 80);
    }

    #[test]
    fn urls_round_trip() {
        let p = r"C:\Music\100% + more & ünïcode #1.mp3";
        assert_eq!(query_param(&file_url(Path::new(p)), "p").as_deref(), Some(p));
        assert_eq!(unescape("%zz%4"), "%zz%4");
        assert_eq!(unescape("a%20b"), "a b");
    }

    #[test]
    fn ranges() {
        assert_eq!(byte_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(byte_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(byte_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(byte_range("bytes=0-", CHUNK * 3), Some((0, CHUNK - 1)));
        assert_eq!(byte_range("bytes=100-", 100), None);
        assert_eq!(byte_range("bytes=0-", 0), None);
    }

    #[test]
    fn dates() {
        assert_eq!(iso_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_unix(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(iso_from_unix(1_798_761_599), "2026-12-31T23:59:59Z");
    }
}
