#!/usr/bin/env bash
# Shim viewport performance test: runs the 200k-triangle test once per Linux
# render mode and collects the reports into one Markdown file to paste back.
#
#   scripts/perf-test.sh                 # ./target/release/shim, `shim` on PATH, or downloads
#                                        # the latest prebuilt Linux binary into ~/.cache/shim
#   SHIM_BIN=/path/to/shim scripts/perf-test.sh
#   MODES="gpu compat" TRIS=500000 SECONDS_PER_SCENE=8 scripts/perf-test.sh
#
# Each run opens a window for about 40 s. Leave it alone (don't move or cover
# it) while it runs. Exit status: 0 if any mode passed or warned, 2 if all failed.
set -euo pipefail

self="$(cd "$(dirname "$0")" && pwd)"
here="$(cd "$self/.." && pwd)"
repo="TheRoben-Dev/Shim"

# WebKitGTK 4.1 is the one runtime dependency of the Linux binary.
have_webkit() {
  ldconfig -p 2>/dev/null | grep -q 'libwebkit2gtk-4.1.so.0' && return 0
  command -v pacman >/dev/null && pacman -Q webkit2gtk-4.1 >/dev/null 2>&1
}

# Fetches the newest release's plain Linux binary into ~/.cache/shim.
download() {
  command -v curl >/dev/null || { echo "curl is needed to download Shim." >&2; return 1; }
  local api url dir
  api="$(curl -fsSL "https://api.github.com/repos/$repo/releases?per_page=5")" || return 1
  url="$(printf '%s' "$api" | grep -o '"browser_download_url": *"[^"]*linux-x86_64\.tar\.gz"' | head -1 | sed 's/.*"\(https[^"]*\)"/\1/')"
  [[ -n "$url" ]] || { echo "No prebuilt Linux binary in the releases yet." >&2; return 1; }
  dir="${XDG_CACHE_HOME:-$HOME/.cache}/shim/$(basename "$url" .tar.gz)"
  if [[ ! -x "$dir/shim" ]]; then
    echo "Downloading $url" >&2
    mkdir -p "$dir"
    curl -fsSL "$url" | tar xz -C "$dir" --strip-components=1 || return 1
  fi
  printf '%s\n' "$dir/shim"
}

if [[ "$(uname -m)" != "x86_64" && -z "${SHIM_BIN:-}" ]]; then
  echo "Prebuilt binaries are x86_64 only; build from source and set SHIM_BIN." >&2
fi

if ! have_webkit; then
  echo "WebKitGTK 4.1 isn't installed. On Arch: sudo pacman -S --needed webkit2gtk-4.1" >&2
  exit 1
fi

bin="${SHIM_BIN:-}"
if [[ -z "$bin" ]]; then
  if [[ -x "$self/shim" ]]; then bin="$self/shim"   # unpacked release tarball
  elif [[ -x "$here/target/release/shim" ]]; then bin="$here/target/release/shim"
  elif command -v shim >/dev/null; then bin="$(command -v shim)"
  elif bin="$(download)"; then :
  else
    echo >&2
    echo "No Shim binary found and none could be downloaded. To build one from this checkout:" >&2
    missing=()
    for t in cargo node pnpm; do command -v "$t" >/dev/null || missing+=("$t"); done
    if ((${#missing[@]})); then
      echo "  missing: ${missing[*]}" >&2
      echo "  Arch: sudo pacman -S --needed rust nodejs pnpm base-devel webkit2gtk-4.1" >&2
    fi
    echo "  then:  pnpm install && pnpm tauri build --no-bundle && scripts/perf-test.sh" >&2
    exit 1
  fi
fi
echo "Using $bin"
command -v glxinfo >/dev/null || echo "Tip: install mesa-utils so the report can name your GPU." >&2

modes=(${MODES:-auto gpu compat})
tris="${TRIS:-200000}"
secs="${SECONDS_PER_SCENE:-8}"
out="${OUT:-$PWD/shim-perf-$(date +%Y%m%d-%H%M%S)}"
mkdir -p "$out"
summary="$out/summary.md"

{
  echo "# Shim perf test, $(date -Iseconds)"
  echo
  echo "Binary: \`$bin\` · modes: ${modes[*]} · ${tris} triangles · ${secs} s per scene"
  echo
} > "$summary"

any_ok=0
for mode in "${modes[@]}"; do
  echo "==> render mode: $mode"
  log="$out/run-$mode.log"
  set +e
  "$bin" --perf-test --render "$mode" --tris "$tris" --seconds "$secs" --out "$out/$mode" >"$log" 2>&1
  code=$?
  set -e
  report="$(ls -t "$out/$mode"/perf-*.md 2>/dev/null | head -1 || true)"
  {
    echo "---"
    echo
    echo "### Mode: $mode (exit $code)"
    echo
    if [[ -n "$report" ]]; then
      sed 's/^## /#### /' "$report"
    else
      echo "No report: Shim stopped before finishing. Last log lines:"
      echo
      echo '```'
      tail -n 20 "$log"
      echo '```'
    fi
    echo
  } >> "$summary"
  [[ $code -eq 0 ]] && any_ok=1
  head -n 3 "${report:-$log}" | sed 's/^/    /'
done

echo
echo "Done. Paste this file into the Shim thread:"
echo "  $summary"
command -v wl-copy >/dev/null && wl-copy < "$summary" && echo "(also copied to the clipboard)"
[[ $any_ok -eq 1 ]] || exit 2
