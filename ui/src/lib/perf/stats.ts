/** Frame-time statistics and the pass/warn/fail rule for the performance test. */

export interface FrameStats {
  frames: number;
  seconds: number;
  fps: number;
  p50: number;
  p95: number;
  p99: number;
  worst: number;
  /** Frames that took longer than two display refreshes (visible stutter). */
  jank: number;
}

export function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return 0;
  const i = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[i];
}

/** `deltas` are milliseconds between consecutive frames. */
export function frameStats(deltas: number[], refreshMs: number): FrameStats {
  const sorted = [...deltas].sort((a, b) => a - b);
  const total = deltas.reduce((a, b) => a + b, 0);
  return {
    frames: deltas.length,
    seconds: total / 1000,
    fps: total > 0 ? (deltas.length * 1000) / total : 0,
    p50: percentile(sorted, 50),
    p95: percentile(sorted, 95),
    p99: percentile(sorted, 99),
    worst: sorted.at(-1) ?? 0,
    jank: deltas.filter((d) => d > refreshMs * 2 + 1).length,
  };
}

/** The display's refresh rate, from frames with nothing heavy on screen. */
export function refreshHz(idle: FrameStats): number {
  return idle.p50 > 0 ? 1000 / idle.p50 : 60;
}

export type Verdict = "pass" | "warn" | "fail";

/**
 * PASS: at least 90 % of the display rate (capped at 60 Hz) on average and
 * the 95th-percentile frame within 1.5 refreshes: orbiting feels smooth.
 * WARN: 30 fps or better: usable, but try the other render modes.
 * FAIL: under 30 fps, or a software renderer: the wgpu fallback is needed.
 */
export function verdict(s: FrameStats, hz: number, software: boolean): Verdict {
  if (software) return "fail";
  const target = Math.min(hz, 60);
  if (s.fps >= 0.9 * target && s.p95 <= 1.5 * (1000 / target)) return "pass";
  if (s.fps >= 30) return "warn";
  return "fail";
}

export function worst(vs: Verdict[]): Verdict {
  return vs.includes("fail") ? "fail" : vs.includes("warn") ? "warn" : "pass";
}

export const SOFTWARE_GL = /llvmpipe|softpipe|lavapipe|swiftshader|software|microsoft basic render/i;
