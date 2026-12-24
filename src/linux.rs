// The Linux window: GTK 4 + WebKitGTK 6, desktop notifications over D-Bus.

use crate::*;
use gtk4::{gdk, gio, glib, prelude::*};
use webkit6::{prelude::*, NetworkSession, URISchemeRequest, WebContext, WebView};

pub fn data_dir() -> PathBuf {
    glib::user_data_dir().join("codec")
}
pub fn config_dir() -> PathBuf {
    glib::user_config_dir().join("codec")
}
pub fn music_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Music).unwrap_or_else(|| glib::home_dir().join("Music"))
}
pub fn palette_file() -> PathBuf {
    glib::user_config_dir().join("heat/palette.css")
}
pub fn now_iso() -> String {
    glib::DateTime::now_utc().ok().and_then(|d| d.format_iso8601().ok()).map(|s| s.to_string()).unwrap_or_default()
}
pub fn file_url(p: &Path) -> String {
    glib::filename_to_uri(p, None).map(|u| u.to_string()).unwrap_or_default()
}
pub fn cover_url(path: &str) -> String {
    format!("codec://app/cover?p={}", glib::Uri::escape_string(path, None, false))
}
pub fn unescape(v: &str) -> String {
    glib::Uri::unescape_string(v, None::<&str>).map(|s| s.to_string()).unwrap_or_default()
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
            respond(req, phoneops_json().into_bytes(), "application/json")
        }
        "/pwreset" => respond(req, share::pending_reset().to_string().into_bytes(), "application/json"),
        "/auth" => {
            respond(req, auth_json().into_bytes(), "application/json")
        }
        "/state" => {
            respond(req, state_json().into_bytes(), "application/json")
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

pub fn js_call(view: &WebView, func: &str, arg: &Value) {
    let script = format!("window.{func} && window.{func}({arg})");
    view.evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
}

fn handle_message(view: &WebView, window: &gtk4::ApplicationWindow, msg: &str) {
    let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
    if handle_common(&v, &|func, arg| js_call(view, func, arg)) {
        return;
    }
    match v["cmd"].as_str().unwrap_or("") {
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
                    link_folder(path);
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

pub fn main() -> glib::ExitCode {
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
