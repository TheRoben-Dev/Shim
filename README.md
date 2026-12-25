# Shim

CAD for the small things you print. An offline desktop modeller for boxes, brackets, spacers and clips: Tinkercad's ease, real millimetre precision, and a tool that knows your printer. Linux, macOS and Windows. MIT licence.

**Status: MVP (0.2.x).** What's in:

- Shapes: box, cylinder, sphere, cone, wedge, tube, text (raised or engraved).
- Booleans (Manifold): solid, hole, overlap, separate part. Repeat in a row or a circle, flip, set on plate, center.
- Direct modelling: drag faces, edges and corners in the viewport; extrude, inset, bevel, loop cut, move, rotate, scale, subtract and merge ([how](#modelling)).
- Screw holes M2–M12 and #4-40 to 3/8"-16 with countersink, counterbore or nut trap; hardware pockets for heat-set inserts (by length), magnets, bearings and nuts (Advanced). Print fit: tight, normal, loose.
- Templates: box with lid, Gridfinity bin and baseplate, L bracket, wall hook, cable clip, fan mount, phone stand.
- Files: open and save as 3MF (slicers open it; Shim keeps the feature list inside), export STL or 3MF, send to Bambu Studio or OrcaSlicer, import watertight STL/3MF meshes.
- Print checks for the A1 mini: fit, on-plate, overhangs, thin floors and walls around pockets, small text.

## Modelling

The toolbar under the model has two modes. **Whole shape** works on shapes as they are, **Faces & edges** on their faces, edges and corners. Double-click a shape (or press `Tab`) to edit it, `Esc` to step back out.

Every tool works the same way: pick the tool, then drag the thing you want to change. The amount appears above the toolbar, where you can type an exact number instead.

| Tool | Key | Dragging does |
|---|---|---|
| Move | `G` | Moves a shape, face, edge or corner; the arrows keep it on one axis |
| Rotate | `R` | Turns it about the ring you grab |
| Scale | `S` | Stretches it along a handle, or evenly from the middle one |
| Extrude | `E` | Pulls a face out to add material, or pushes it in to cut a pocket |
| Inset | `I` | Draws a smaller face inside the one you drag, ready to extrude |
| Bevel | `B` | Rounds or flattens an edge, or all edges of a face |
| Loop cut | `C` | Click an edge to add a ring of edges around the shape there |

- `Shift`-click picks more than one. `Shift` while dragging turns snapping off. `1` `2` `3` limit picking to corners, edges or faces, `0` picks any.
- `Delete` removes the picked edges or corners and closes the gap.
- **Subtract** cuts the selected shape out of what it overlaps, **Duplicate** (`Shift+D`) copies it, **Merge all** joins everything into one editable shape.
- A box stays a box while its numbers can describe it: dragging its side changes the width. Once an edge or corner moves on its own it becomes an edited shape, with no width/depth/height fields. Undo brings them back.
- Holes and text stay on the surface they were placed on when you move or tilt it.
- Templates, text and imported meshes follow their own settings; press **Make editable** to work on their faces.
- View: drag empty space or the middle button to orbit, right-drag to pan, wheel to zoom, `F` to frame, `Alt`-drag to orbit over a shape.

## Install the test build

Linux (x86_64, uses your system WebKitGTK 4.1):

```sh
curl -fsSL https://raw.githubusercontent.com/TheRoben-Dev/Shim/main/scripts/install.sh | bash
```

macOS (Apple silicon): open the `.dmg` from the [latest release](https://github.com/TheRoben-Dev/Shim/releases/latest) and drag Shim to Applications. The app is signed ad hoc but not notarized by Apple, so macOS blocks the first launch of a downloaded copy. Clear the download flag, then open it:

```sh
xattr -dr com.apple.quarantine /Applications/Shim.app
open /Applications/Shim.app
```

Without Terminal: try to open Shim, click Done, then System Settings → Privacy & Security → **Open Anyway**.

If macOS says Shim "is damaged", the copy is 0.2.20 or older, which wasn't signed properly. Download the latest release, or run `codesign --force --deep --sign - /Applications/Shim.app` between the two commands above.

Windows 10/11 (x86_64): the `-setup.exe` from the [latest release](https://github.com/TheRoben-Dev/Shim/releases/latest) installs for your user, without admin rights. For a portable copy, unzip `shim-*-windows-x86_64.zip` into a folder you can write to. Shim isn't code-signed, so SmartScreen may stop it the first time: **More info → Run anyway**.

Every push to `main` publishes a release `v0.1.N`. Installed copies check GitHub on start and every 30 minutes, install the new build in place and offer a restart (Settings → Updates to turn that off). Source builds and package-manager installs don't update themselves.

## Week 1: viewport performance test

**Result so far: PASS.** On CachyOS with Hyprland/Wayland, WebKitGTK 2.54 and an RTX 4070 SUPER, all three render modes held the display's 60 fps with 200k triangles, and with 1M. The viewport stays on three.js/WebGL. Details in [docs/perf-results.md](docs/perf-results.md).

### Run it

The risk for this stack is WebGL speed in WebKitGTK on Linux. The test answers it on your machine: it orbits a 200,000-triangle part, times every frame, and gives PASS, WARN or FAIL against your display's refresh rate.

**Quickest, no build (Arch / KDE, x86_64):** downloads the latest prebuilt binary, which uses your system WebKitGTK:

```sh
curl -fsSL https://raw.githubusercontent.com/TheRoben-Dev/Shim/main/scripts/perf-test.sh | bash
```

**Or build from source:**

```sh
sudo pacman -S --needed rust nodejs pnpm base-devel webkit2gtk-4.1 mesa-utils
git clone https://github.com/TheRoben-Dev/Shim && cd Shim
pnpm install && pnpm tauri build --no-bundle     # needs rust, nodejs, pnpm, webkit2gtk-4.1
scripts/perf-test.sh                             # runs auto, gpu and compat; ~2 min
```

or `cd packaging/arch && makepkg -si`, then `/usr/share/shim/perf-test.sh`. A prebuilt binary is also in the `shim-*-linux-x86_64.tar.gz` of each [release](https://github.com/TheRoben-Dev/Shim/releases). Avoid the AppImage for this test: it bundles its own WebKitGTK.

The script writes `shim-perf-<time>/summary.md` (and copies it to the clipboard if `wl-copy` is installed). Paste it into the Shim project thread. Install `mesa-utils` first so the report can name your GPU; WebKit hides it from WebGL.

You can also run it from inside the app (Settings → **Open speed test**, then **Copy report**), or one mode at a time:

```sh
shim --perf-test --render gpu --tris 200000 --seconds 8 --out ./reports
```

Exit code 0 is PASS or WARN, 2 is FAIL. Reports are also kept in `~/.local/share/dev.shim.Shim/perf/` (`%APPDATA%\dev.shim.Shim\perf\` on Windows).

**What the verdict means**

| Verdict | Rule (test part, lit and overhang-tinted) | Next step |
|---|---|---|
| PASS | ≥ 90 % of the refresh rate (capped at 60) and p95 frame ≤ 1.5 refreshes | Stay on three.js/WebGL |
| WARN | ≥ 30 fps | Try the other render modes; if none pass, plan the fallback |
| FAIL | < 30 fps or a software renderer | wgpu viewport (below) |

The stress scene (5× the triangles) is reported for headroom but not judged.

**Fallback if it fails:** the viewport moves to a native wgpu surface in a child window under the webview, with Svelte still drawing the panels around it. The document, IPC and mesh format (`SHM1`, raw f32 buffers) stay as they are; only `ui/src/lib/viewport` is replaced by a Rust renderer. That costs about a week.

## Develop

```sh
pnpm install
pnpm tauri dev          # the app
pnpm dev                # interface only, in a browser (a JS stand-in answers for Rust)
pnpm check && pnpm test # svelte-check, vitest
cargo test --workspace  # core + app
```

Windows build deps: Visual Studio Build Tools with the C++ workload, CMake and Git. CI tests, installs, starts and uninstalls every Windows build (`scripts/windows-smoke.ps1`).

Linux build deps (Ubuntu names): `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev patchelf`. Arch: `webkit2gtk-4.1 gtk3 base-devel`.

## Layout

| Path | What |
|---|---|
| `core/` | `shim-core`: the document (feature list as JSON), edits and their inverses, undo history, tessellation, the `SHM1` mesh wire format. No Tauri; all tested. |
| `app/` | The Tauri 2 app: commands, settings, Linux render modes, the `--perf-test` runner. |
| `ui/` | Svelte 5 interface and the three.js viewport. |
| `scripts/perf-test.sh` | Runs the performance test in each render mode and collects the reports. |
| `packaging/` | Arch PKGBUILD, the desktop entry, and Windows installer and build settings. |

**Document model.** A document is an ordered list of features (primitive or edited shape, transform, join/cut/intersect, suppressed). Every change is an `Edit`; applying one returns its inverse, and the history stores those pairs, never document copies. Dragging a field folds into one undo step until release. It will be saved as JSON inside the 3MF from week 5.

**Viewport.** Z is up and the plate is Z = 0, like the slicer. The plate is the A1 mini's 180 × 180 mm. It redraws only when something changes. Meshes cross IPC as raw little-endian bytes (`tauri::ipc::Response`) and become typed-array views without a copy.

**Look.** Two themes, light and dark, following the system unless one is chosen in Settings. Colours live in `ui/src/lib/theme/themes.ts` (repeated in `ui/src/styles/tokens.css` for the first paint; a test keeps them in step), sizes and type in `tokens.css`, shared controls in `components.css`. The model fills the window and cards float over it; `Viewport.setInsets` tells the camera which part is uncovered. The shape and template tiles are drawn in code (`ui/src/lib/shapes.ts`). The app icon's source is `app/icons/source.svg`.

**From Nightgrid.** The settings store and the Linux render-mode logic for WebKitGTK (DMA-BUF and NVIDIA explicit-sync handling) started in [Nightgrid](https://github.com/TheRoben-Dev/nightgrid).

## Keys

`Ctrl/⌘+Z` undo, `Ctrl/⌘+Shift+Z` or `Ctrl+Y` redo, `Delete` removes the selected feature (or the picked edges and corners), `Tab` switches between whole shapes and faces & edges, `F` frames everything, `Esc` steps back. Tool keys are under [Modelling](#modelling). In a number field: arrows step 1 mm (Shift 10, Alt 0.1); drag the field's label to scrub.
