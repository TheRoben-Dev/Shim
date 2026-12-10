import { describe, expect, it } from "vitest";
import { toMarkdown } from "./report";
import type { PerfReport } from "./runner";

const report: PerfReport = {
  stamp: "2026-12-10T17-00-00",
  verdict: "warn",
  refreshHz: 59.9,
  config: { triangles: 200_000, seconds: 8, stress: true },
  app: {
    version: "0.1.0", os: "linux", arch: "x86_64", osName: "Arch Linux", kernel: "6.12.4-arch1-1", desktop: "KDE 6",
    sessionType: "wayland", webkit: "webkit2gtk-4.1 2.46.4-1", nvidiaDriver: null, gpus: ["AMD 0x747e (amdgpu), primary"], glRenderer: null, appimage: false, dataDir: "/x",
    render: { supported: true, chosen: "auto", applied: "gpu", pending: null, envOverride: null, nvidia: false, wayland: true, slow: false },
  },
  userAgent: "UA",
  gl: { version: "WebGL 2.0", shading: "x", vendor: "AMD", renderer: "AMD Radeon RX 7800 XT (radeonsi, navi32, LLVM 18)", webgl2: true, maxTexture: 16384, software: false },
  canvas: { width: 2000, height: 1200, cssWidth: 1000, cssHeight: 600, devicePixelRatio: 2, antialias: true },
  ipc: { triangles: 200_000, bytes: 14_400_032, ms: 40, mbPerS: 360 },
  firstFrameMs: 12,
  tintComputeMs: 3,
  raycast: { picks: 30, hits: 28, avgMs: 9.2, worstMs: 14 },
  scenes: [
    { id: "flat", label: "Test part, lit", triangles: 200_000, judged: true, verdict: "warn", frames: 300, seconds: 8, fps: 41.2, p50: 24, p95: 30, p99: 33, worst: 40, jank: 2 },
  ],
  notes: ["hello"],
};

describe("perf report", () => {
  it("leads with the verdict and carries the environment", () => {
    const md = toMarkdown(report);
    expect(md.split("\n")[0]).toBe("## Shim viewport performance: WARN");
    expect(md).toContain("| WebKitGTK | webkit2gtk-4.1 2.46.4-1 |");
    expect(md).toContain("| Render mode | gpu (auto) |");
    const forced = toMarkdown({ ...report, app: { ...report.app, render: { ...report.app.render, applied: "compat", envOverride: "SHIM_RENDER or --render", slow: true } } });
    expect(forced).toContain("| Render mode | compat (set by SHIM_RENDER or --render), CPU copy path |");
    expect(md).toContain("| GPU | AMD 0x747e (amdgpu), primary |");
    expect(md).toContain("| Test part, lit | 200,000 | 41.2 |");
    expect(md).toContain("- Note: hello");
    expect(md).not.toContain("NVIDIA driver");
  });
});
