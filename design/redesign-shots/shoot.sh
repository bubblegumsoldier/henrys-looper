#!/bin/sh
# Screenshots of the real UI with a mocked engine (ui/dev/preview.html), headless Chrome.
# Needs a vite dev server from ui/:  node_modules/.bin/vite --port 5199
#
#   sh design/redesign-shots/shoot.sh <name> "<query>" [width] [height] [outdir]
#   e.g. sh design/redesign-shots/shoot.sh live-night "view=live&theme=night&zoom=0.1"
#
# Writes <outdir>/<name>.png (1x) and <outdir>/<name>.jpg (small JPEG via sips); prints errors the
# page collected (#preview-errors) so a broken screen is not mistaken for a design.
NAME="$1"
QUERY="$2"
W="${3:-1440}"
H="${4:-900}"
OUT="${5:-$(cd "$(dirname "$0")" && pwd)}"
PORT="${PREVIEW_PORT:-5199}"
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
URL="http://localhost:${PORT}/dev/preview.html?${QUERY}"
PROFILE="$(mktemp -d)"
"${CHROME}" --headless=new --disable-gpu --hide-scrollbars --user-data-dir="${PROFILE}" \
  --window-size="${W},${H}" --virtual-time-budget=4000 --screenshot="${OUT}/${NAME}.png" "${URL}" >/dev/null 2>&1
"${CHROME}" --headless=new --disable-gpu --user-data-dir="${PROFILE}" --window-size="${W},${H}" \
  --virtual-time-budget=4000 --dump-dom "${URL}" 2>/dev/null | tr '\n' ' ' | sed -n 's/.*<pre id="preview-errors"[^>]*>\([^<]*\)<.*/\1/p'
sips -s format jpeg -s formatOptions 72 "${OUT}/${NAME}.png" --out "${OUT}/${NAME}.jpg" >/dev/null 2>&1
rm -rf "${PROFILE}"
echo "${OUT}/${NAME}.jpg"
