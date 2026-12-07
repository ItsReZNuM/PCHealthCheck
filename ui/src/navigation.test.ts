import { describe, expect, it } from "vitest";
import { NAV_ITEMS } from "./navigation";

describe("UI Navigation Contract", () => {
  it("contains all 12 required main menu items in order", () => {
    expect(NAV_ITEMS.map((i) => i.label)).toEqual([
      "Dashboard",
      "New Inspection",
      "Hardware Overview",
      "Diagnostics",
      "Stress Testing",
      "Benchmarking",
      "Physical Inspection",
      "Hardware History",
      "Reports",
      "Inspection History",
      "Settings",
      "About",
    ]);
  });

  it("enforces unique route IDs and valid roadmap phase bounds for keyboard navigation", () => {
    const ids = NAV_ITEMS.map((i) => i.id);
    expect(new Set(ids).size).toBe(NAV_ITEMS.length);
    for (const item of NAV_ITEMS) {
      expect(item.phase).toBeGreaterThanOrEqual(2);
      expect(item.phase).toBeLessThanOrEqual(6);
      expect(item.label.trim().length).toBeGreaterThan(0);
    }
  });
});
