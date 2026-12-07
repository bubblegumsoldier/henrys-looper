#!/bin/sh
# Rendert ein Konzept-Mockup mit Headless-Chrome nach PNG (1x) und eine kleine JPEG-Fassung.
# Aufruf: sh design/concepts/render.sh <datei.html> <breite> <hoehe>
# Ergebnis: <datei>.png und <datei>.jpg neben der HTML-Datei.
set -e
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
html="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
base="${html%.html}"
"$CHROME" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
  --window-size="$2,$3" --virtual-time-budget=4000 --screenshot="$base.png" \
  "file://$html" >/dev/null 2>&1
sips -s format jpeg -s formatOptions 82 "$base.png" --out "$base.jpg" >/dev/null
ls -la "$base.png" "$base.jpg" | awk '{print $5, $9}'
