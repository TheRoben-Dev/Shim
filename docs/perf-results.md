# Viewport performance results

The week-1 risk check: WebGL (three.js) in the Tauri webview with a 200,000-triangle part. Run with `scripts/perf-test.sh`; see the README for the rules behind PASS, WARN and FAIL.

## 2026-12-10, Roben's desktop: PASS in every mode

CachyOS (kernel 7.3.8), Hyprland on Wayland, WebKitGTK 2.54.4, NVIDIA RTX 4070 SUPER (open kernel module 620.85) as primary plus an AMD iGPU. Viewport about 650×850 px at DPR 1, antialias on.

| Render mode | Lit, 200k | Tinted, 200k | Stress, 1M | p95 (200k) | Stutters | First frame | IPC, 14.4 MB |
|---|---:|---:|---:|---:|---:|---:|---:|
| auto (gpu) | 60.0 fps | 60.0 fps | 60.0 fps | 17 ms | 0 | 33 ms | 40 ms |
| gpu | 60.0 fps | 60.0 fps | 60.0 fps | 17 ms | 0 | 16 ms | 42 ms |
| compat | 62.3 fps | 62.3 fps | 62.3 fps | 17 ms | 0 | 12 ms | 40 ms |

Picking on the 200k part: about 4.3 ms per click, 10 ms worst, with three.js's plain raycast.

**Decision: stay on three.js/WebGL.** The wgpu fallback is not needed on this setup. Every scene is pinned at the display rate, including 1M triangles, so there is at least 5× headroom over the target.

Notes:
- WebKitGTK reports `requestAnimationFrame` times in whole milliseconds, so the measured refresh reads 58.8 Hz (1000/17) on a 60 Hz display. The verdict caps the target at 60 fps, so this doesn't change the result.
- In compat mode the empty plate ran at about 100 fps instead of following vsync. With a part on screen it held 62 fps. Worth knowing if power use on the idle viewport ever matters; the normal viewport only redraws on change.
- Still to check: macOS (WKWebView), a HiDPI display at DPR 2, and an integrated-GPU-only machine.
