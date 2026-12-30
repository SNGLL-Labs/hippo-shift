import { describe, expect, it } from "vitest";

import { isSafeExternalUrl } from "./url";

describe("isSafeExternalUrl", () => {
  it("allows https and local http", () => {
    expect(isSafeExternalUrl("https://github.com/SNGLL-Labs/hippo-shift")).toBe(true);
    expect(isSafeExternalUrl("http://127.0.0.1:5173")).toBe(true);
    expect(isSafeExternalUrl("http://localhost:5173")).toBe(true);
  });

  it("rejects unsafe schemes, remote http and embedded credentials", () => {
    expect(isSafeExternalUrl("http://example.com")).toBe(false);
    expect(isSafeExternalUrl("file:///etc/passwd")).toBe(false);
    expect(isSafeExternalUrl("javascript:alert(1)")).toBe(false);
    expect(isSafeExternalUrl("https://user:pass@example.com")).toBe(false);
    expect(isSafeExternalUrl("not a url")).toBe(false);
  });
});
