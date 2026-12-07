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
});
