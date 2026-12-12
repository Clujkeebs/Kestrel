#!/bin/sh
# Kestrel OS installer for macOS and Linux.
#
#   curl -fsSL https://kestrel-site-production.up.railway.app/install.sh | sh
#
# Options (env vars):
#   KESTREL_VERSION=v0.1.0   install a specific release (default: newest)
#   KESTREL_PREFIX=~/.local  Linux install prefix (default: ~/.local, no sudo needed)
#
# Every download is verified against the release's SHA256SUMS before anything
# is installed. Read this script first if you like — it's short on purpose.
set -eu

REPO="${KESTREL_REPO:-clujkeebs/kestrel}"
API="${KESTREL_API:-https://api.github.com/repos/$REPO/releases}"
VERSION="${KESTREL_VERSION:-}"
PREFIX="${KESTREL_PREFIX:-$HOME/.local}"

say() { printf '\033[38;5;202m▲\033[0m %s\n' "$*"; }
die() { printf '\033[31m✗\033[0m %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "Kestrel's installer needs '$1' — install it and re-run."; }

need curl
need uname
os=$(uname -s)
arch=$(uname -m)

if command -v sha256sum >/dev/null 2>&1; then sha() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then sha() { shasum -a 256 "$1" | awk '{print $1}'; }
else die "Need sha256sum or shasum to verify the download."; fi

if [ -n "$VERSION" ]; then
  json=$(curl -fsSL "$API/tags/$VERSION") || die "Release $VERSION not found."
else
  json=$(curl -fsSL "$API?per_page=10") || die "Couldn't reach GitHub. Check your connection and try again."
fi

urls=$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*"' | sed 's/.*"\(https*:[^"]*\)"$/\1/')
[ -n "$urls" ] || die "No installers published yet. Build from source instead: https://github.com/$REPO#run-it"
pick() { printf '%s\n' "$urls" | grep -E "$1" | head -n 1; }

case "$os" in
  Darwin)
    url=$(pick 'universal\.dmg$')
    [ -n "$url" ] || url=$(pick '\.dmg$') ;;
  Linux)
    case "$arch" in
      x86_64 | amd64) a=amd64 ;;
      aarch64 | arm64) a=aarch64 ;;
      *) die "No Linux build for $arch yet — build from source: https://github.com/$REPO#run-it" ;;
    esac
    url=$(pick "_${a}\.AppImage$") ;;
  *) die "On Windows, run this in PowerShell instead:  irm https://kestrel-site-production.up.railway.app/install.ps1 | iex" ;;
esac
[ -n "$url" ] || die "This release has no installer for $os/$arch yet."

name=$(basename "$url")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

say "Downloading $name"
curl -fL --progress-bar "$url" -o "$tmp/$name"

sums=$(pick '/SHA256SUMS$')
if [ -n "$sums" ]; then
  curl -fsSL "$sums" -o "$tmp/SHA256SUMS"
  expected=$(awk -v n="$name" '$2 == n || $2 == "*"n {print $1}' "$tmp/SHA256SUMS" | head -n 1)
  [ -n "$expected" ] || die "$name is not listed in SHA256SUMS — refusing to install."
  [ "$(sha "$tmp/$name")" = "$expected" ] || die "Checksum mismatch for $name — refusing to install. Please report this."
  say "Checksum verified"
else
  die "This release has no SHA256SUMS yet, so the download can't be verified. Try again in a few minutes."
fi

case "$os" in
  Darwin)
    mnt="$tmp/mnt"
    mkdir -p "$mnt"
    hdiutil attach -nobrowse -quiet -mountpoint "$mnt" "$tmp/$name"
    app=$(find "$mnt" -maxdepth 1 -name '*.app' | head -n 1)
    [ -n "$app" ] || { hdiutil detach -quiet "$mnt"; die "No app found inside $name."; }
    dest=/Applications
    [ -w "$dest" ] || dest="$HOME/Applications"
    mkdir -p "$dest"
    rm -rf "$dest/$(basename "$app")"
    cp -R "$app" "$dest/"
    hdiutil detach -quiet "$mnt"
    say "Installed to $dest/$(basename "$app")"
    say "Open it from Launchpad, or run: open \"$dest/$(basename "$app")\"" ;;
  Linux)
    mkdir -p "$PREFIX/bin" "$PREFIX/share/applications"
    install -m 755 "$tmp/$name" "$PREFIX/bin/kestrel"
    cat > "$PREFIX/share/applications/kestrel.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Kestrel OS
Comment=Your own operating system, with agents that work for you
Exec=$PREFIX/bin/kestrel
Terminal=false
Categories=Utility;Development;
DESKTOP
    say "Installed to $PREFIX/bin/kestrel"
    case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) say "Add $PREFIX/bin to your PATH to run 'kestrel' from a terminal." ;; esac
    command -v fusermount >/dev/null 2>&1 || say "If it won't start, install FUSE 2 (Debian/Ubuntu: sudo apt install libfuse2)." ;;
esac

say "Kestrel is ready. Stop renting apps. Mutate your OS."
