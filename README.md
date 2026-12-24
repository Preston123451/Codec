# Codec

**A free, ad-free music player for Linux and Windows, themed like a code editor.**
No ads, no subscription, and full songs only.

![Codec](docs/screenshot.png)

Codec is a native Rust + WebKitGTK 6 app (about 1.4 MB). Its UI is laid out like an editor: an activity bar, an explorer sidebar, tabs for every view, a command palette (`Ctrl+P`) and a status bar. Its colors follow the SYNTAX palette in `~/.config/heat/palette.css` when that file exists.

## What it plays

| Source | What you get |
|---|---|
| **Your files** | Everything in `~/Music` (MP3, FLAC, M4A, OGG, Opus, WAV) at full length, with tags and cover art |
| **Internet Archive** | Free full-length netlabel albums under Creative Commons, plus live concerts from bands that allow taping |
| **Live radio** | Over 50,000 free stations from [radio-browser.info](https://www.radio-browser.info), which you can save with ★ |
| **Song catalog** | Every song by any artist (from the iTunes Search API), for building playlists |

**Full songs only:** catalog songs never play as 30-second clips. A catalog entry plays **your own copy** of that song when it's in your library, and stays greyed out ("not owned") until you add the file. Buy or download songs (Bandcamp, iTunes, Qobuz, CDs…) into `~/Music` and they appear in your playlists in full automatically.

## Features

- **Shared library:** "add music" copies songs you own into Codec's own library. Every account on the PC can listen offline. The files are made read-only and the app has no delete action. Codec records who added each song.
- **Home sharing:** turn it on in Settings and any phone or computer on your home Wi-Fi can open `http://<your-pc>:7790` (or scan the QR code). After entering the household PIN they can listen to the library and **add music**, but never delete it. It only accepts home-network addresses, and streaming supports Range requests so iPhone Safari works. On a firewall, open TCP 7790 for your LAN.

- **Accounts:** local accounts with Argon2id-hashed passwords. Each account has its own playlists and saved stations, plus "stay signed in".
- **Playlists:** create, rename, reorder by dragging, drag tracks onto a playlist in the sidebar, export to JSON.
- **⚡ Playlist from artists:** type a few artist names and Codec builds one playlist with every song by them. On an account's first sign-in it builds **"First playlist"** (Laufey + beabadoobee).
- **Artist pages:** your full songs, the discography, and radio stations that fit the style.
- **Media keys:** play/pause/next/previous work through MPRIS (`playerctl`) with track metadata.
- **Loop:** loop the current song (beside play/pause), your whole library (beside shuffle), or a playlist (beside the playlist's shuffle).
- **Queue, shuffle, repeat, search across every source, featured artists.**

## iPhone app (offline)

Open **https://preston123451.github.io/Codec/** in Safari, then tap **Share → Add to Home Screen**.

1. On your PC, install [Tailscale](https://tailscale.com) and run `sudo tailscale serve --bg 7790`. Turn on **homeSharing** in Codec.
2. In the app, enter your PC's `https://…ts.net` address, your name and the household PIN.
3. Tap ↓ on songs (or **download all**). Downloads stay on the phone and play with no signal, with lock-screen controls. Adding music needs a connection to your PC.

Only the app is hosted on GitHub. Your music never leaves your devices.

## Install (Arch / CachyOS)

```sh
sudo pacman -S --needed rust webkitgtk-6.0 gst-plugins-good gst-plugins-bad gst-libav librsvg
git clone https://github.com/Preston123451/Codec && cd Codec
./install.sh          # → ~/.local/bin/codec-player + launcher entry + icon
```

Or download `codec-player` from [Releases](../../releases). It needs `webkitgtk-6.0` and the GStreamer plugins above.

## Install (Windows 10 / 11)

**Download:** get `codec-player-1.1.0-windows-x86_64.exe` from [Releases](../../releases) and run it. It isn't code-signed, so Windows may show a SmartScreen warning.

**Or build it yourself.** Needs [Rust](https://rustup.rs) with the Visual Studio C++ Build Tools. The app uses WebView2, which is part of Windows 11.

```powershell
git clone https://github.com/Preston123451/Codec; cd Codec
powershell -ExecutionPolicy Bypass -File install.ps1   # → Start menu → Codec
```

`codec-player.exe` is self-contained, so you can also copy just that file to another PC. ALAC and AIFF files don't play on Windows (WebView2 can't decode them); MP3, AAC, FLAC, OGG, Opus and WAV do.

**Moving from Linux:** close Codec on both PCs, then copy the `accounts` and `library` folders from `~/.local/share/codec/` into `%LOCALAPPDATA%\Codec\`. Sign in with the same username and password. Playlist songs are matched to the copied files by artist and title.

## Shortcuts

| Key | Action |
|---|---|
| `Ctrl+P` | command palette (`>` for commands) |
| `Ctrl+L` | search everything |
| `Space` | play / pause |
| `Ctrl+←` / `Ctrl+→` | previous / next |
| `Ctrl+N` / `Ctrl+Shift+N` | new playlist / playlist from artists |
| `Ctrl+W`, `Ctrl+Tab` | close / switch tab |
| `M` | mute |

## Data

On Windows everything is in `%LOCALAPPDATA%\Codec\`. On Linux:

- Accounts and playlists: `~/.local/share/codec/accounts/<user>/`
- Shared library: `~/.local/share/codec/library/` (add-only)
- Linked folders: `~/.config/codec/folders.txt` (default `~/Music`)
- Home sharing settings: `~/.config/codec/sharing.json`

## License

MIT
