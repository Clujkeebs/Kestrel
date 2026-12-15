import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Figure } from "../widget-host/kit";

describe("a cost figure is never coloured as good news", () => {
  it("shows fees in plain ink even when marked good or accent", () => {
    for (const tone of ["good", "accent"] as const) {
      const html = renderToStaticMarkup(createElement(Figure, { label: "Fees", value: 12, tone }));
      expect(html).toContain("text-ink");
      expect(html).not.toMatch(/text-(ok|accent)\b/);
    }
  });
  it("keeps profit in the good colour", () => {
    expect(renderToStaticMarkup(createElement(Figure, { label: "Profit", value: 40, tone: "good" }))).toContain("text-ok");
  });
});
