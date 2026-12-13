#!/usr/bin/env bash
# Build + install Codec for the current user.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release
install -Dm755 target/release/codec-player ~/.local/bin/codec-player
install -Dm644 assets/codec.svg ~/.local/share/icons/hicolor/scalable/apps/codec-player.svg
for s in 32 48 64 128 256 512; do
  mkdir -p ~/.local/share/icons/hicolor/${s}x${s}/apps
  rsvg-convert -w $s -h $s assets/codec.svg -o ~/.local/share/icons/hicolor/${s}x${s}/apps/codec-player.png
done
install -Dm644 assets/codec-player.desktop ~/.local/share/applications/codec-player.desktop
update-desktop-database ~/.local/share/applications
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor >/dev/null 2>&1 || true
echo "Installed: ~/.local/bin/codec-player"
