import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { FigureRow, ItemRow } from "../widget-host/kit";

describe("FigureRow with rows inside (review 162)", () => {
  it("shows the list under its label instead of dropping it", () => {
    const html = renderToStaticMarkup(
      createElement(
        FigureRow,
        { label: "Due in 14 days", value: "" },
        createElement(ItemRow, { key: "s", title: "Sam Ortiz", value: "$350.00" }),
        createElement(ItemRow, { key: "n", title: "Nguyens", value: "$2,800.00" }),
      ),
    );
    expect(html).toContain("Due in 14 days");
    expect(html).toContain("Sam Ortiz");
    expect(html).toContain("Nguyens");
  });
  it("is one line when it has no rows", () => {
    const html = renderToStaticMarkup(createElement(FigureRow, { label: "Spent", value: 472 }));
    expect(html).toContain("Spent");
    expect(html).not.toContain("pl-2");
  });
});
