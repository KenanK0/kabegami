#!/bin/bash
# Installs Kabegami from its disk image on a Mac, checks that it runs and changes the wallpaper,
# and takes pictures of the screen. For the CI only: it changes the wallpaper and the settings of
# the Mac it runs on.
#
#   scripts/smoke-test.sh <image.dmg> <folder for the screenshots>
set -euo pipefail

[ -n "${CI:-}" ] || { echo "Only for the CI: this would replace the Kabegami of this Mac."; exit 1; }
dmg=$1
shots=$2
app=/Applications/Kabegami.app
exe=$app/Contents/MacOS/kabegami
data="$HOME/Library/Application Support/Kabegami"
agent="$HOME/Library/LaunchAgents/io.github.kenank0.kabegami.plist"
photos="$RUNNER_TEMP/Photos"
mkdir -p "$shots" "$photos" "$data"

fail() {
  echo "FAILED: $1"
  shot failure
  cat "$data"/logs/* 2>/dev/null || true
  exit 1
}
check() { # <what> <command...>
  local what=$1
  shift
  "$@" || fail "$what"
  echo "ok: $what"
}
wait_for() { # <seconds> <command...>
  local left=$1
  shift
  until "$@"; do
    left=$((left - 1))
    [ "$left" -gt 0 ] || return 1
    sleep 1
  done
}
shot() { screencapture -x "$shots/$1.png" || echo "no screenshot of $1"; }
running() { pgrep -f "$exe" >/dev/null; }
stopped() { ! running; }
logged() { grep -qs "$1" "$data"/logs/kabegami.*.log; }
not_logged() { ! logged "$1"; }
shows_our_picture() { echo "$shown" | grep -q "shows .*/Photos/"; }

sw_vers
uname -m

# A collection of the user's own pictures (plain red, green and blue), and no download.
python3 - "$photos" <<'PY'
import struct, sys, zlib
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
for name, colour in {"red": (220, 30, 30), "green": (30, 180, 30), "blue": (30, 30, 220)}.items():
    rows = (b"\0" + bytes(colour) * 1920) * 1080
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1920, 1080, 8, 2, 0, 0, 0))
    open(f"{sys.argv[1]}/{name}.png", "wb").write(png + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
PY
cat > "$data/settings.json" <<JSON
{"local_folders": ["$photos"], "downloads": {"mode": "manual"}, "check_updates": false}
JSON
shot 0-before

mount=$(hdiutil attach -nobrowse -readonly "$dmg" | grep -o "/Volumes/.*" | tail -1)
ditto "$mount/Kabegami.app" "$app"
hdiutil detach -quiet "$mount"
check "the app is signed, if only for itself" codesign --verify --deep --strict --verbose=2 "$app"
lipo -archs "$exe"
# What a user who downloads it meets. Told, not checked: without an Apple account, it is refused.
spctl --assess --type execute --verbose=4 "$app" || true

open "$app" --args --hidden
check "the wallpaper changes" wait_for 60 logged "Wallpaper: local"
sleep 5
check "the app keeps running" running
shown=$(cargo run --quiet --locked -p kabegami-desktop --example screens)
echo "$shown"
check "macOS says it shows one of the pictures" shows_our_picture
shot 1-desktop

check "it starts at login" plutil -lint "$agent"
check "it starts with no window" grep -q -- "--hidden" "$agent"
cat "$agent"

open "$app"
sleep 8
check "opening it again keeps one copy" [ "$(pgrep -f "$exe" | wc -l)" -eq 1 ]
# The window is in front, and so is the app's menu (look at the picture: macOS may name the right
# app here and still draw the menu of another).
in_front() {
  local names
  names=$(osascript -l JavaScript -e 'ObjC.import("AppKit"); const w = $.NSWorkspace.sharedWorkspace;
    [w.frontmostApplication, w.menuBarOwningApplication].map(a => a.localizedName.js).join(", ")')
  echo "in front, in the menu bar: $names"
  [ "$names" = "Kabegami, Kabegami" ]
}
check "its window and its menu are in front" wait_for 10 in_front
shot 2-window

# Told, not checked: the runner may forbid a script to press keys.
osascript -e 'tell application "System Events" to keystroke "w" using {command down, control down}' || true
sleep 3
shot 3-palette
logged "Palette opening" && echo "ok: the shortcut opens the palette" || echo "NOT CHECKED: the palette"
check "no error in the log" not_logged " ERROR "

osascript -e 'tell application "Kabegami" to quit' || fail "it can be told to quit"
check "it quits when asked, as at the end of a session" wait_for 20 stopped

# What macOS does at the next login.
launchctl bootstrap "gui/$(id -u)" "$agent"
check "the login entry starts it" wait_for 20 running
sleep 5
check "it still runs" running
launchctl bootout "gui/$(id -u)/io.github.kenank0.kabegami" || true

check "no error in the log" not_logged " ERROR "
check "no crash" [ ! -e "$data/logs/crash.log" ]
check "the user's own pictures stay" [ "$(ls "$photos" | wc -l)" -eq 3 ]
cat "$data"/logs/kabegami.*.log
