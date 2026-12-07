import { describe, expect, it } from "vitest";

import { formatBytes, formatCost, percent, statusTone, titleCase } from "./format";

describe("format", () => {
  it("formats bytes with sensible units", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
  });

  it("formats cost with four decimals", () => {
    expect(formatCost(0)).toBe("$0.0000");
    expect(formatCost(1.23456)).toBe("$1.2346");
  });

  it("maps statuses to badge tones", () => {
    expect(statusTone("installed")).toBe("ok");
    expect(statusTone("outdated")).toBe("warn");
    expect(statusTone("failed")).toBe("bad");
    expect(statusTone("interrupted")).toBe("neutral");
    expect(statusTone("something-new")).toBe("info");
  });

  it("title-cases snake and kebab values", () => {
    expect(titleCase("needs_review")).toBe("Needs Review");
    expect(titleCase("in-progress")).toBe("In Progress");
  });

  it("clamps percentages", () => {
    expect(percent(1, 4)).toBe(25);
    expect(percent(0, 0)).toBe(0);
    expect(percent(5, 4)).toBe(100);
  });
});
