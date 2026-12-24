// MPRIS (org.mpris.MediaPlayer2) served from Codec's own process.
//
// WebKit has its own MPRIS bridge, but it lives in the sandboxed web process
// (behind xdg-dbus-proxy) and leaves DesktopEntry empty, so desktops can't tie
// it to Codec's window: Plasma's taskbar matches a player to a task by PID or
// DesktopEntry, and neither matched. This one runs in the UI process (same PID
// as the window) and says DesktopEntry=codec-player, so right-clicking Codec in
// the taskbar shows the song with play/pause/next/previous. The page reports its
// state with post('mpris', …) and receives commands through window.codecMpris.

use gtk4::{gio, glib, prelude::*};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::HashMap, time::Instant};
use webkit6::WebView;

const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

const XML: &str = r#"<node>
  <interface name="org.mpris.MediaPlayer2">
    <method name="Raise"/>
    <method name="Quit"/>
    <property name="CanQuit" type="b" access="read"/>
    <property name="CanRaise" type="b" access="read"/>
    <property name="HasTrackList" type="b" access="read"/>
    <property name="Identity" type="s" access="read"/>
    <property name="DesktopEntry" type="s" access="read"/>
    <property name="SupportedUriSchemes" type="as" access="read"/>
    <property name="SupportedMimeTypes" type="as" access="read"/>
  </interface>
  <interface name="org.mpris.MediaPlayer2.Player">
    <method name="Next"/>
    <method name="Previous"/>
    <method name="Pause"/>
    <method name="PlayPause"/>
    <method name="Stop"/>
    <method name="Play"/>
    <method name="Seek"><arg direction="in" name="Offset" type="x"/></method>
    <method name="SetPosition"><arg direction="in" name="TrackId" type="o"/><arg direction="in" name="Position" type="x"/></method>
    <method name="OpenUri"><arg direction="in" name="Uri" type="s"/></method>
    <signal name="Seeked"><arg name="Position" type="x"/></signal>
    <property name="PlaybackStatus" type="s" access="read"/>
    <property name="Rate" type="d" access="readwrite"/>
    <property name="Metadata" type="a{sv}" access="read"/>
    <property name="Volume" type="d" access="readwrite"/>
    <property name="Position" type="x" access="read"/>
    <property name="MinimumRate" type="d" access="read"/>
    <property name="MaximumRate" type="d" access="read"/>
    <property name="CanGoNext" type="b" access="read"/>
    <property name="CanGoPrevious" type="b" access="read"/>
    <property name="CanPlay" type="b" access="read"/>
    <property name="CanPause" type="b" access="read"/>
    <property name="CanSeek" type="b" access="read"/>
    <property name="CanControl" type="b" access="read"/>
  </interface>
</node>"#;

#[derive(Default, Clone, PartialEq)]
struct Track {
    id: String,
    title: String,
    artist: String,
    album: String,
    art: String,
    length_us: i64,
}

struct State {
    view: Option<WebView>,
    window: Option<gtk4::ApplicationWindow>,
    conn: Option<gio::DBusConnection>,
    status: &'static str,
    track: Option<Track>,
    seekable: bool,
    volume: f64,
    position_us: i64,
    position_at: Instant,
    /// The current track's art as a URL desktops can load.
    art_url: String,
    /// PID owning WebKit's own MPRIS player for this window (see hide_webkit_player).
    webkit_pid: u32,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State {
        view: None,
        window: None,
        conn: None,
        status: "Stopped",
        track: None,
        seekable: false,
        volume: 1.0,
        position_us: 0,
        position_at: Instant::now(),
        art_url: String::new(),
        webkit_pid: 0,
    });
}

fn position(s: &State) -> i64 {
    let mut p = s.position_us;
    if s.status == "Playing" {
        p += s.position_at.elapsed().as_micros() as i64;
    }
    match &s.track {
        Some(t) if t.length_us > 0 => p.min(t.length_us),
        _ => p,
    }
}

/// Track ids must be D-Bus object paths.
fn track_path(id: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in id.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("/dev/codec/track/t{h:016x}")
}

fn metadata(s: &State) -> glib::Variant {
    let d = glib::VariantDict::new(None);
    if s.webkit_pid > 0 {
        d.insert_value("kde:pid", &s.webkit_pid.to_variant());
    }
    match &s.track {
        Some(t) => {
            let path = glib::variant::ObjectPath::try_from(track_path(&t.id)).unwrap();
            d.insert_value("mpris:trackid", &path.to_variant());
            d.insert_value("xesam:title", &t.title.to_variant());
            d.insert_value("xesam:artist", &vec![t.artist.clone()].to_variant());
            if !t.album.is_empty() {
                d.insert_value("xesam:album", &t.album.to_variant());
            }
            if t.length_us > 0 {
                d.insert_value("mpris:length", &t.length_us.to_variant());
            }
            if !s.art_url.is_empty() {
                d.insert_value("mpris:artUrl", &s.art_url.to_variant());
            }
        }
        None => {
            let path = glib::variant::ObjectPath::try_from("/org/mpris/MediaPlayer2/TrackList/NoTrack").unwrap();
            d.insert_value("mpris:trackid", &path.to_variant());
        }
    }
    d.end()
}

fn get(iface: &str, prop: &str) -> glib::Variant {
    ST.with_borrow(|s| match (iface, prop) {
        (_, "CanQuit") => true.to_variant(),
        (_, "CanRaise") => true.to_variant(),
        (_, "HasTrackList") => false.to_variant(),
        (_, "Identity") => "Codec".to_variant(),
        (_, "DesktopEntry") => "codec-player".to_variant(),
        (_, "SupportedUriSchemes") | (_, "SupportedMimeTypes") => Vec::<String>::new().to_variant(),
        (_, "PlaybackStatus") => s.status.to_variant(),
        (_, "Rate") | (_, "MinimumRate") | (_, "MaximumRate") => 1.0f64.to_variant(),
        (_, "Metadata") => metadata(s),
        (_, "Volume") => s.volume.to_variant(),
        (_, "Position") => position(s).to_variant(),
        (_, "CanGoNext") | (_, "CanGoPrevious") | (_, "CanPlay") | (_, "CanPause") | (_, "CanControl") => true.to_variant(),
        (_, "CanSeek") => s.seekable.to_variant(),
        _ => glib::Variant::from_none(glib::VariantTy::BOOLEAN),
    })
}

/// Send a command to the page: window.codecMpris({action, value}).
fn page(action: &str, value: Value) {
    let view = ST.with_borrow(|s| s.view.clone());
    if let Some(v) = view {
        crate::linux::js_call(&v, "codecMpris", &json!({ "action": action, "value": value }));
    }
}

fn call(method: &str, params: &glib::Variant) {
    match method {
        "Raise" => {
            if let Some(w) = ST.with_borrow(|s| s.window.clone()) {
                w.present();
            }
        }
        "Quit" => {
            if let Some(w) = ST.with_borrow(|s| s.window.clone()) {
                w.close();
            }
        }
        "Next" => page("next", Value::Null),
        "Previous" => page("previous", Value::Null),
        "Pause" => page("pause", Value::Null),
        "Play" => page("play", Value::Null),
        "PlayPause" => page("playpause", Value::Null),
        "Stop" => page("stop", Value::Null),
        "Seek" => {
            if let Some((off,)) = params.get::<(i64,)>() {
                page("seek", json!(off as f64 / 1e6));
            }
        }
        "SetPosition" => {
            if let Some((tid, pos)) = params.get::<(glib::variant::ObjectPath, i64)>() {
                let current = ST.with_borrow(|s| s.track.as_ref().map(|t| track_path(&t.id)));
                if current.as_deref() == Some(tid.as_str()) && pos >= 0 {
                    page("setpos", json!(pos as f64 / 1e6));
                }
            }
        }
        _ => {}
    }
}

fn emit_changed(conn: &gio::DBusConnection, iface: &str, props: &[&str]) {
    let changed: HashMap<String, glib::Variant> = props.iter().map(|p| (p.to_string(), get(iface, p))).collect();
    let args = (iface, changed, Vec::<String>::new()).to_variant();
    let _ = conn.emit_signal(None, PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged", Some(&args));
}

/// Register the MPRIS object and claim the bus name.
pub fn start(view: &WebView, window: &gtk4::ApplicationWindow) {
    ST.with_borrow_mut(|s| {
        s.view = Some(view.clone());
        s.window = Some(window.clone());
    });
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
    let Ok(node) = gio::DBusNodeInfo::for_xml(XML) else { return };
    for name in [ROOT, PLAYER] {
        let Some(info) = node.lookup_interface(name) else { continue };
        let res = conn
            .register_object(PATH, &info)
            .method_call(|_, _, _, _, method, params, inv| {
                call(method, &params);
                inv.return_value(None);
            })
            .property(|_, _, _, iface, prop| get(iface, prop))
            .set_property(|_, _, _, _, prop, val| {
                if prop == "Volume" {
                    if let Some(v) = val.get::<f64>() {
                        page("volume", json!(v.clamp(0.0, 1.0)));
                    }
                }
                true
            })
            .build();
        if let Err(e) = res {
            eprintln!("[codec] MPRIS register failed: {e}");
            return;
        }
    }
    // A test instance (CODEC_APP_ID) gets its own name beside the real one.
    let bus_name = if std::env::var_os("CODEC_APP_ID").is_some() {
        format!("org.mpris.MediaPlayer2.codec.instance{}", std::process::id())
    } else {
        "org.mpris.MediaPlayer2.codec".to_string()
    };
    gio::bus_own_name_on_connection(&conn, &bus_name, gio::BusNameOwnerFlags::DO_NOT_QUEUE, |_, _| {}, |_, n| {
        eprintln!("[codec] could not own {n}")
    });
    hide_webkit_player(&conn);
    ST.with_borrow_mut(|s| s.conn = Some(conn));
}

/// WebKit still registers its own MPRIS player from the sandboxed web process
/// (org.mpris.MediaPlayer2.<app id>.Sandboxed.*) whenever audio plays, even with
/// the Media Session feature off. Plasma hides any player whose PID another
/// player names in its "kde:pid" metadata (this is how browser integration
/// avoids duplicates), so name that PID once it shows up.
fn hide_webkit_player(conn: &gio::DBusConnection) {
    let app_id = std::env::var("CODEC_APP_ID").unwrap_or_else(|_| crate::APP_ID.to_string());
    let prefix = format!("org.mpris.MediaPlayer2.{app_id}.Sandboxed");
    let check = move |conn: &gio::DBusConnection, name: &str| {
        if !name.starts_with(&prefix) {
            return;
        }
        conn.call(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            Some(&(name,).to_variant()),
            Some(glib::VariantTy::new("(u)").unwrap()),
            gio::DBusCallFlags::NONE,
            3000,
            gio::Cancellable::NONE,
            |res| {
                let Some((pid,)) = res.ok().and_then(|r| r.get::<(u32,)>()) else { return };
                if !is_our_descendant(pid) {
                    return;
                }
                let conn = ST.with_borrow_mut(|s| {
                    let new = s.webkit_pid != pid;
                    s.webkit_pid = pid;
                    s.conn.clone().filter(|_| new)
                });
                if let Some(conn) = conn {
                    emit_changed(&conn, PLAYER, &["Metadata"]);
                }
            },
        );
    };
    let check = std::rc::Rc::new(check);
    let c = check.clone();
    #[allow(deprecated)] // subscribe_to_signal needs a guard kept alive; this lives as long as the app
    conn.signal_subscribe(
        Some("org.freedesktop.DBus"),
        Some("org.freedesktop.DBus"),
        Some("NameOwnerChanged"),
        Some("/org/freedesktop/DBus"),
        Some("org.mpris.MediaPlayer2"),
        gio::DBusSignalFlags::MATCH_ARG0_NAMESPACE,
        move |conn, _, _, _, _, params| {
            if let Some((name, _old, new)) = params.get::<(String, String, String)>() {
                if !new.is_empty() {
                    c(conn, &name);
                }
            }
        },
    );
    // and any that already exist
    conn.call(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "ListNames",
        None,
        Some(glib::VariantTy::new("(as)").unwrap()),
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
        glib::clone!(#[strong] conn, move |res| {
            if let Some((names,)) = res.ok().and_then(|r| r.get::<(Vec<String>,)>()) {
                for n in names {
                    check(&conn, &n);
                }
            }
        }),
    );
}

/// True when `pid` is a child (at any depth) of this process.
fn is_our_descendant(mut pid: u32) -> bool {
    let me = std::process::id();
    for _ in 0..16 {
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
        // the field after ") " is the state, then the parent pid
        let Some(ppid) = stat.rsplit_once(") ").and_then(|(_, r)| r.split(' ').nth(1)).and_then(|p| p.parse::<u32>().ok()) else {
            return false;
        };
        if ppid == me {
            return true;
        }
        if ppid <= 1 {
            return false;
        }
        pid = ppid;
    }
    false
}

/// MPRIS art must be a URL the desktop can load: web art passes through, local
/// covers (codec://app/cover?p=…) are written to the cache as files.
fn art_url(art: &str) -> String {
    if art.starts_with("http://") || art.starts_with("https://") {
        return art.to_string();
    }
    if art.starts_with("codec://app/cover?") {
        if let Some(p) = crate::query_param(art, "p").map(std::path::PathBuf::from) {
            if crate::inside_music_folders(&p) {
                if let Some((bytes, mime)) = crate::cover_bytes(&p) {
                    let dir = glib::user_cache_dir().join("codec").join("mpris");
                    let _ = std::fs::create_dir_all(&dir);
                    // a new file per cover, so desktops don't show a cached old one
                    let ext = if mime.contains("png") { "png" } else { "jpg" };
                    let file = dir.join(format!("{}.{ext}", &track_path(art)[18..]));
                    if file.exists() || std::fs::write(&file, bytes).is_ok() {
                        return glib::filename_to_uri(&file, None).map(|u| u.to_string()).unwrap_or_default();
                    }
                }
            }
        }
    }
    String::new()
}

/// State update from the page.
pub fn update(v: &Value) {
    let status: &'static str = match v["status"].as_str() {
        Some("Playing") => "Playing",
        Some("Paused") => "Paused",
        _ => "Stopped",
    };
    let track = v["id"].as_str().filter(|s| !s.is_empty()).map(|id| Track {
        id: id.to_string(),
        title: v["title"].as_str().unwrap_or("").to_string(),
        artist: v["artist"].as_str().unwrap_or("").to_string(),
        album: v["album"].as_str().unwrap_or("").to_string(),
        art: v["art"].as_str().unwrap_or("").to_string(),
        length_us: (v["length"].as_f64().filter(|d| d.is_finite() && *d > 0.0).unwrap_or(0.0) * 1e6) as i64,
    });
    let pos_us = (v["position"].as_f64().filter(|d| d.is_finite()).unwrap_or(0.0) * 1e6) as i64;
    let seekable = v["seekable"].as_bool().unwrap_or(false);
    let volume = v["volume"].as_f64().unwrap_or(1.0);
    let seeked = v["seeked"].as_bool().unwrap_or(false);

    let (conn, changed) = ST.with_borrow_mut(|s| {
        let mut changed: Vec<&str> = Vec::new();
        if s.status != status {
            s.status = status;
            changed.push("PlaybackStatus");
        }
        if s.track != track {
            s.track = track.clone();
            changed.push("Metadata");
        }
        if s.seekable != seekable {
            s.seekable = seekable;
            changed.push("CanSeek");
        }
        if (s.volume - volume).abs() > 1e-3 {
            s.volume = volume;
            changed.push("Volume");
        }
        s.position_us = pos_us;
        s.position_at = Instant::now();
        (s.conn.clone(), changed)
    });
    let Some(conn) = conn else { return };
    if changed.contains(&"Metadata") {
        // resolve the art (may write a cover file) outside the borrow
        let art = track.as_ref().map(|t| art_url(&t.art)).unwrap_or_default();
        ST.with_borrow_mut(|s| s.art_url = art);
    }
    if !changed.is_empty() {
        emit_changed(&conn, PLAYER, &changed);
    }
    if seeked {
        let _ = conn.emit_signal(None, PATH, PLAYER, "Seeked", Some(&(pos_us,).to_variant()));
    }
}
