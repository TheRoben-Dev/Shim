import { describe, expect, it } from "vitest";
import { frameStats, percentile, refreshHz, verdict, worst } from "./stats";

const frames = (ms: number, n = 300) => Array.from({ length: n }, () => ms);

describe("perf stats", () => {
  it("computes fps and percentiles", () => {
    const s = frameStats([...frames(16.7, 95), ...frames(50, 5)], 16.7);
    expect(s.frames).toBe(100);
    expect(s.p50).toBeCloseTo(16.7);
    expect(s.p99).toBe(50);
    expect(s.jank).toBe(5);
    expect(s.fps).toBeCloseTo(100 / ((95 * 16.7 + 5 * 50) / 1000), 3);
    expect(percentile([], 50)).toBe(0);
  });

  it("finds the refresh rate", () => {
    expect(refreshHz(frameStats(frames(1000 / 144), 7))).toBeCloseTo(144);
  });

  it("passes smooth, warns on usable, fails slow or software", () => {
    expect(verdict(frameStats(frames(16.7), 16.7), 60, false)).toBe("pass");
    // A 144 Hz screen is judged against 60 fps.
    expect(verdict(frameStats(frames(16.0), 6.9), 144, false)).toBe("pass");
    expect(verdict(frameStats(frames(25), 16.7), 60, false)).toBe("warn");
    expect(verdict(frameStats(frames(40), 16.7), 60, false)).toBe("fail");
    expect(verdict(frameStats(frames(16.7), 16.7), 60, true)).toBe("fail");
    expect(worst(["pass", "warn"])).toBe("warn");
    expect(worst(["pass", "fail", "warn"])).toBe("fail");
  });
});
