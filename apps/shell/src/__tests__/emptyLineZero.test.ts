import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Figure, FigureRow, ItemRow } from "../widget-host/kit";

describe('an empty-list line has no $0.00 beside it (live check: "No cards to ship $0.00")', () => {
  it("drops the zero on empty lines", () => {
    expect(renderToStaticMarkup(createElement(ItemRow, { title: "No cards to ship", value: 0 }))).not.toContain("$");
    expect(renderToStaticMarkup(createElement(FigureRow, { label: "Nobody owes you", value: 0 }))).not.toContain("$");
    const big = renderToStaticMarkup(createElement(Figure, { label: "No cards to ship", value: 0 }));
    expect(big).toContain("No cards to ship");
    expect(big).not.toMatch(/>0</);
  });
  it("keeps real amounts", () => {
    expect(renderToStaticMarkup(createElement(ItemRow, { title: "Charizard", value: 0 }))).toContain("$0.00");
    expect(renderToStaticMarkup(createElement(FigureRow, { label: "No-show fee", value: 25 }))).toContain("$25.00");
    expect(renderToStaticMarkup(createElement(Figure, { label: "To ship", value: 0, count: true }))).toMatch(/>0</);
  });
});
