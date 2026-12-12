import { describe, expect, it } from "vitest";
import { mdToRich, richSupported, richToMd } from "../lib/richdoc";

const trip = (md: string) => {
  const el = document.createElement("div");
  el.innerHTML = mdToRich(md);
  return richToMd(el);
};

describe("rich doc editor ↔ Markdown", () => {
  it("round-trips headings, paragraphs, lists, checklists and inline marks", () => {
    const md = [
      "# Restock plan",
      "Order **40 sleeves** and *top loaders* from [the shop](https://example.com/a?b=1&c=2).",
      "## This week",
      "- Ship Mew ex\n- Price `Umbreon` alt art",
      "- [ ] List 12 cards\n- [x] Mail the PSA box",
      "1. Photograph\n2. Write titles",
      "### Notes",
      "A line\nwith a soft break",
    ].join("\n\n");
    expect(trip(md)).toBe(md);
  });

  it("renders styled HTML, not marks", () => {
    const html = mdToRich("# Title\n\n**bold** & <tag>");
    expect(html).toContain("<h1>Title</h1>");
    expect(html).toContain("<strong>bold</strong> &amp; &lt;tag&gt;");
  });

  it("keeps docs it can't show losslessly in the plain editor", () => {
    expect(richSupported("# A\n\n- b")).toBe(true);
    expect(richSupported("| a | b |\n|---|---|")).toBe(false);
    expect(richSupported("```js\nx\n```")).toBe(false);
    expect(richSupported("> quote")).toBe(false);
    expect(richSupported("#### deep heading")).toBe(false);
  });

  it("reads what typing makes: a div after a heading is a paragraph", () => {
    const el = document.createElement("div");
    el.innerHTML = "<h1>Plan</h1><div>first&nbsp;line</div><div><br></div><ul><li>one</li><li><b>two</b></li></ul>";
    expect(richToMd(el)).toBe("# Plan\n\nfirst line\n\n- one\n- **two**");
  });
  it("reads a list the browser wrapped inside a line's div", () => {
    const el = document.createElement("div");
    el.innerHTML = "<h1>Plan</h1><div><ul><li>a</li><li>b</li></ul></div><div>after</div>";
    expect(richToMd(el)).toBe("# Plan\n\n- a\n- b\n\nafter");
  });

  it("keeps key caps", () => {
    const md = "Press <kbd>Ctrl+K</kbd> to search.";
    expect(richSupported(md)).toBe(true);
    const el = document.createElement("div");
    el.innerHTML = mdToRich(md);
    expect(el.querySelector("kbd")?.textContent).toBe("Ctrl+K");
    expect(richToMd(el)).toBe(md);
  });
});
