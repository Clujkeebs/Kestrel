// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { onlyTitle } from "../widget-host/bare";

const card = (html: string) => {
  const el = document.createElement("div");
  el.innerHTML = html;
  return el;
};
const title = "<div data-k-title><div>To ship</div><div>This week · Dec 14–20</div></div>";

describe('a widget with only its title says so (live check: an empty "To ship" card)', () => {
  it("finds a card with nothing under its title", () => {
    expect(onlyTitle(card(title))).toBe(true);
    expect(onlyTitle(card(title + "<div></div>"))).toBe(true);
  });
  it("ignores its own empty line", () => {
    expect(onlyTitle(card(title + "<div data-k-empty>Nothing here yet</div>"))).toBe(true);
  });
  it("leaves real content alone", () => {
    expect(onlyTitle(card(title + "<div>No cards to ship</div>"))).toBe(false);
    expect(onlyTitle(card(title + "<svg></svg>"))).toBe(false);
    expect(onlyTitle(card("<div>Clock 1:08</div>"))).toBe(false);
  });
  it("doesn't repeat a title that already says it's empty", () => {
    expect(onlyTitle(card("<div data-k-title><div>No cards to ship</div><div>Dec 14–20</div></div>"))).toBe(false);
    expect(onlyTitle(card("<div data-k-title>All caught up</div>"))).toBe(false);
  });
});
