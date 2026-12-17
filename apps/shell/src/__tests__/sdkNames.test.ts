// @vitest-environment happy-dom
import rs from "../../../../crates/kestrel-core/src/mutator.rs?raw";
import { describe, expect, it } from "vitest";
import * as sdk from "../widget-host/sdk";

describe("SDK names known to the Rust checker", () => {
  it("every name a widget gets without importing is in mutator.rs SDK_NAMES", () => {
    const block = rs.split("const SDK_NAMES: &[&str] = &[")[1]?.split("];")[0] ?? "";
    const known = new Set([...block.matchAll(/"([^"]+)"/g)].map((m) => m[1]));
    const names = Object.keys(sdk).filter((k) => /^[A-Za-z_$][\w$]*$/.test(k) && k !== "default");
    expect(names.filter((n) => !known.has(n))).toEqual([]);
  });
});
