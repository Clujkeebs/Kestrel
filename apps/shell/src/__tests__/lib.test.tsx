import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { fuzzyScore } from "../lib/fuzzy";
import { Markdown } from "../lib/markdown";
import { inkFor, normalizeHex } from "../lib/color";
import { clampRect, maximizedRect, snapRect, MENU_H } from "../lib/layout";
import { safeMerge } from "../lib/persistSafe";
import { cacheSavingsUsd } from "../lib/pricing";

describe("fuzzyScore", () => {
  it("ranks prefix > substring > subsequence and rejects misses", () => {
    const pre = fuzzyScore("term", "Terminal");
    const sub = fuzzyScore("min", "Terminal");
    const seq = fuzzyScore("tml", "Terminal");
    expect(pre).toBeGreaterThan(sub);
    expect(sub).toBeGreaterThan(seq);
    expect(seq).toBeGreaterThan(0);
    expect(fuzzyScore("zzz", "Terminal")).toBe(-1);
  });
});

describe("Markdown", () => {
  it("renders nested inline formatting without hanging (regression: shared /g regex)", () => {
    const html = renderToStaticMarkup(<Markdown source={"This is **bold with `code` inside** and *em*."} />);
    expect(html).toContain("<strong");
    expect(html).toContain("<code");
    expect(html).toContain("<em>");
  });

  it("never passes raw HTML or javascript: links through", () => {
    const html = renderToStaticMarkup(<Markdown source={"<img src=x onerror=alert(1)> [x](javascript:alert(1))"} />);
    expect(html).not.toContain("<img");
    expect(html).not.toContain('href="javascript');
  });

  it("turns bare addresses into links and sign-in pages into a button", () => {
    const html = renderToStaticMarkup(
      <Markdown source={"Notion: https://mcp.notion.com/authorize?client_id=x&state=y. Docs at https://example.com/a/b."} />,
    );
    expect(html).toContain('href="https://mcp.notion.com/authorize?client_id=x&amp;state=y"');
    expect(html).toContain("Sign in at mcp.notion.com");
    expect(html).toContain(">example.com/a/b</a>.");
    expect(renderToStaticMarkup(<Markdown source={"http://plain.test and javascript:alert(1)"} />)).not.toContain("<a");
  });

  it("keeps numbering across spaced list items and honours the start number", () => {
    const spaced = renderToStaticMarkup(<Markdown source={"1. One\n\n1. Two\n\n1. Three"} />);
    expect(spaced.match(/<ol/g)?.length).toBe(1);
    expect(spaced).toContain(">3</span>");
    const from = renderToStaticMarkup(<Markdown source={"4. Four\n5. Five"} />);
    expect(from).toContain(">4</span>");
    expect(from).not.toContain(">1</span>");
  });

  it("renders lists, task items, quotes and fenced code", () => {
    const html = renderToStaticMarkup(<Markdown source={"- [x] done\n- [ ] todo\n\n> quote\n\n```ts\nconst a = 1;\n```"} />);
    expect(html).toContain("line-through");
    expect(html).toContain("<blockquote");
    expect(html).toContain("const a = 1;");
  });
});

describe("color", () => {
  it("normalizes hex and picks legible ink", () => {
    expect(normalizeHex("#f50")).toBe("#FF5500");
    expect(normalizeHex("ccff00")).toBe("#CCFF00");
    expect(normalizeHex("nope")).toBeNull();
    expect(inkFor("#CCFF00")).toBe("#0A0A0C");
    expect(inkFor("#101010")).toBe("#FAFAFA");
  });
});

describe("layout", () => {
  it("keeps windows below the menu bar and grabbable", () => {
    const r = clampRect({ x: -5000, y: -50, w: 400, h: 300 });
    expect(r.y).toBeGreaterThanOrEqual(MENU_H);
    expect(r.x + r.w).toBeGreaterThanOrEqual(120);
  });
  it("on a touch-size screen keeps the whole window on screen and above the dock", () => {
    Object.defineProperty(window, "innerWidth", { value: 1024, configurable: true });
    Object.defineProperty(window, "innerHeight", { value: 768, configurable: true });
    const r = clampRect({ x: -13, y: 700, w: 900, h: 600 });
    expect(r.x).toBeGreaterThanOrEqual(8);
    expect(r.x + r.w).toBeLessThanOrEqual(1024 - 8);
    expect(r.y + r.h).toBeLessThanOrEqual(768 - 92);
  });
  it("snaps halves that tile the maximized area", () => {
    const m = maximizedRect();
    const l = snapRect("left");
    const rr = snapRect("right");
    expect(l.x).toBe(m.x);
    expect(rr.x + rr.w).toBe(m.x + m.w);
    expect(l.w + rr.w).toBeLessThanOrEqual(m.w);
  });
});

describe("safeMerge", () => {
  it("keeps only values whose shape matches the defaults", () => {
    const current = { a: 1, b: "x", c: [1], d: { k: 1 }, fn: () => 1 };
    const merged = safeMerge({ a: "bad", b: "ok", c: { not: "array" }, d: { k: 2 }, fn: 5, extra: 1 }, current);
    expect(merged.a).toBe(1);
    expect(merged.b).toBe("ok");
    expect(merged.c).toEqual([1]);
    expect(merged.d).toEqual({ k: 2 });
    expect(typeof merged.fn).toBe("function");
    expect("extra" in merged).toBe(false);
  });
  it("survives garbage", () => {
    const current = { a: 1 };
    for (const junk of [null, 42, "str", [1, 2], undefined]) expect(safeMerge(junk, current)).toEqual(current);
  });
});

describe("pricing", () => {
  it("prices cache savings only for known models", () => {
    expect(cacheSavingsUsd("claude-opus-5-5", 1_000_000)).toBeCloseTo(3.6);
    expect(cacheSavingsUsd("some-unknown-model", 1_000_000)).toBe(0);
  });
});

describe("plainKeys", () => {
  it("says field keys in words and drops entry ids, but leaves code and file names", async () => {
    const { plainKeys } = await import("../lib/markdown");
    expect(plainKeys("Fee is `list_price` × 3.3% (id bc5c348a), sold_price stays.")).toBe("Fee is list price × 3.3%, sold price stays.");
    expect(plainKeys("Saved to Kestrel/Drafts/late_reminder.md and my_notes.txt")).toBe(
      "Saved to Kestrel/Drafts/late_reminder.md and my_notes.txt",
    );
    expect(plainKeys("```\nconst list_price = 4;\n```")).toBe("```\nconst list_price = 4;\n```");
  });
});
