/** The performance report as Markdown, ready to paste into a chat or an issue. */
import type { PerfReport } from "./runner";

const VERDICT = {
  pass: "PASS: WebGL in this webview is smooth with the test part. Stay on three.js/WebGL.",
  warn: "WARN: usable but not smooth. Try the other render modes (Settings → Linux rendering, or `scripts/perf-test.sh`); if none pass, plan for the wgpu viewport.",
  fail: "FAIL: too slow for modelling. The wgpu viewport (native child window) is needed on this setup, unless another render mode passes.",
} as const;

const f1 = (n: number) => n.toFixed(1);

export function toMarkdown(r: PerfReport): string {
  const a = r.app;
  const env: [string, string | null | undefined][] = [
    ["Shim", a.version],
    ["OS", [a.osName, a.kernel && `kernel ${a.kernel}`, a.arch].filter(Boolean).join(", ")],
    ["Desktop", [a.desktop, a.sessionType].filter(Boolean).join(", ") || null],
    [a.os === "windows" ? "WebView2" : "WebKitGTK", a.webkit ?? (a.appimage ? "bundled (AppImage)" : null)],
    ["GPU", a.gpus.length ? a.gpus.join("; ") : null],
    ["OpenGL (glxinfo)", a.glRenderer],
    ["WebGL renderer", `${r.gl.renderer} · ${r.gl.vendor}${/apple/i.test(r.gl.renderer) && a.os === "linux" ? " (masked by WebKit)" : ""}`],
    ["WebGL", `${r.gl.version}${r.gl.webgl2 ? "" : " (WebGL 1 only)"}`],
    ["NVIDIA driver", a.nvidiaDriver],
    [
      "Render mode",
      a.render.supported
        ? `${a.render.applied}${a.render.envOverride ? ` (set by ${a.render.envOverride})` : a.render.chosen === "auto" ? " (auto)" : ""}${a.render.slow ? ", CPU copy path" : ""}`
        : "n/a (not Linux)",
    ],
    ["Viewport", `${r.canvas.width}×${r.canvas.height} px (${r.canvas.cssWidth}×${r.canvas.cssHeight} CSS, DPR ${r.canvas.devicePixelRatio}), antialias ${r.canvas.antialias ? "on" : "off"}`],
    ["Display", `${f1(r.refreshHz)} Hz (measured)`],
  ];
  const lines = [
    `## Shim viewport performance: ${r.verdict.toUpperCase()}`,
    "",
    VERDICT[r.verdict],
    "",
    "| | |",
    "|---|---|",
    ...env.filter(([, v]) => v).map(([k, v]) => `| ${k} | ${v} |`),
    "",
    "| Scene | Triangles | Avg fps | p50 ms | p95 ms | p99 ms | Worst ms | Stutters | Result |",
    "|---|---:|---:|---:|---:|---:|---:|---:|---|",
    ...r.scenes.map(
      (s) =>
        `| ${s.label} | ${s.triangles.toLocaleString("en")} | ${f1(s.fps)} | ${f1(s.p50)} | ${f1(s.p95)} | ${f1(s.p99)} | ${f1(s.worst)} | ${s.jank} | ${s.verdict ? s.verdict.toUpperCase() : "info"} |`,
    ),
    "",
    `- Mesh over IPC: ${(r.ipc.bytes / 1e6).toFixed(1)} MB for ${r.ipc.triangles.toLocaleString("en")} triangles in ${f1(r.ipc.ms)} ms (${f1(r.ipc.mbPerS)} MB/s)`,
    `- First frame after upload: ${f1(r.firstFrameMs)} ms`,
    `- Overhang tint computed in ${f1(r.tintComputeMs)} ms`,
    `- Picking: ${f1(r.raycast.avgMs)} ms average, ${f1(r.raycast.worstMs)} ms worst (${r.raycast.hits}/${r.raycast.picks} hits)`,
    ...r.notes.map((n) => `- Note: ${n}`),
    "",
    `<sub>${r.stamp} · ${r.config.seconds} s per scene · ${r.userAgent}</sub>`,
  ];
  return lines.join("\n");
}
