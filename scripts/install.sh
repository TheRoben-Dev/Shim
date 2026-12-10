#!/usr/bin/env bash
# Installs the latest Shim test build for this user (Linux x86_64):
#   ~/.local/share/shim/shim       the app (it updates itself in place)
#   ~/.local/bin/shim              link to it
#   a desktop entry and icon       so it shows up in your launcher
#
#   curl -fsSL https://raw.githubusercontent.com/TheRoben-Dev/Shim/main/scripts/install.sh | bash
#
# Uses the system WebKitGTK 4.1 (on Arch: pacman -S webkit2gtk-4.1).
set -euo pipefail

repo="TheRoben-Dev/Shim"
dest="${XDG_DATA_HOME:-$HOME/.local/share}/shim"
bindir="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"

[[ "$(uname -s)-$(uname -m)" == "Linux-x86_64" ]] || { echo "This installer is for Linux x86_64. On macOS use the .dmg from the releases page." >&2; exit 1; }
if ! { ldconfig -p 2>/dev/null | grep -q 'libwebkit2gtk-4.1.so.0' || pacman -Q webkit2gtk-4.1 >/dev/null 2>&1; }; then
  echo "WebKitGTK 4.1 is missing. Arch: sudo pacman -S --needed webkit2gtk-4.1   Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-0" >&2
  exit 1
fi

api="$(curl -fsSL "https://api.github.com/repos/$repo/releases/latest")"
url="$(printf '%s' "$api" | grep -o '"browser_download_url": *"[^"]*linux-x86_64\.tar\.gz"' | head -1 | sed 's/.*"\(https[^"]*\)"/\1/')"
tag="$(printf '%s' "$api" | grep -o '"tag_name": *"[^"]*"' | head -1 | sed 's/.*"\([^"]*\)"$/\1/')"
[[ -n "$url" ]] || { echo "No Linux build in the latest release yet." >&2; exit 1; }

echo "Installing Shim $tag into $dest"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl -fL --progress-bar "$url" | tar xz -C "$tmp" --strip-components=1
mkdir -p "$dest" "$bindir" "$apps" "$icons"
install -m755 "$tmp/shim" "$dest/shim"
for f in perf-test.sh install.sh; do [[ -f "$tmp/$f" ]] && install -m755 "$tmp/$f" "$dest/$f"; done
[[ -f "$tmp/shim.png" ]] && install -m644 "$tmp/shim.png" "$icons/dev.shim.Shim.png"
ln -sf "$dest/shim" "$bindir/shim"

cat > "$apps/dev.shim.Shim.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Shim
GenericName=CAD for 3D printing
Comment=CAD for the small things you print
Exec=$dest/shim
Icon=dev.shim.Shim
Terminal=false
Categories=Graphics;3DGraphics;Engineering;
Keywords=CAD;3D;print;STL;3MF;
StartupWMClass=shim
DESKTOP
command -v update-desktop-database >/dev/null && update-desktop-database "$apps" >/dev/null 2>&1 || true

echo "Done. Start it from your launcher or run: shim"
case ":$PATH:" in *":$bindir:"*) ;; *) echo "(~/.local/bin isn't on your PATH; run $dest/shim directly or add it.)";; esac
echo "Shim checks for new test builds on start and every 30 minutes and installs them itself."
