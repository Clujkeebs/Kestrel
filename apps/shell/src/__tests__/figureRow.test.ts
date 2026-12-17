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

describe('counts aren\'t money (live check: "To ship · $0.00")', () => {
  it("shows a count as a plain number", async () => {
    const { Figure } = await import("../widget-host/kit");
    const html = renderToStaticMarkup(createElement(Figure, { label: "To ship", value: 3, count: true }));
    expect(html).toContain(">3<");
    expect(html).not.toContain("$");
    const row = renderToStaticMarkup(createElement(FigureRow, { label: "How many listed", value: 12 }));
    expect(row).toContain(">12<");
  });
  it('reads a to-do label as a count even without count (live check: "To ship this week · $0.00")', async () => {
    const { Figure } = await import("../widget-host/kit");
    const html = renderToStaticMarkup(createElement(Figure, { label: "To ship this week", value: 0 }));
    expect(html).toContain(">0<");
    expect(html).not.toContain("$");
    expect(renderToStaticMarkup(createElement(Figure, { label: "To bill", value: 135 }))).toContain("$135.00");
  });
  it("still shows money by default", async () => {
    const { Figure } = await import("../widget-host/kit");
    expect(renderToStaticMarkup(createElement(Figure, { label: "Profit", value: 111 }))).toContain("$111.00");
  });
});

describe("the big number's label doesn't repeat the title (live check: \"To ship\" twice)", () => {
  it("leaves out a label that says the same as the title", async () => {
    const { act } = await import("react");
    const { createRoot } = await import("react-dom/client");
    const { Figure, WidgetTitle } = await import("../widget-host/kit");
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    const el = document.createElement("div");
    const root = createRoot(el);
    await act(async () => {
      root.render(
        createElement(
          "div",
          null,
          createElement(WidgetTitle, null, "To ship"),
          createElement(Figure, { label: "To ship", value: 0, count: true }),
        ),
      );
    });
    expect(el.textContent?.match(/To ship/g)?.length).toBe(1);
    await act(async () => {
      root.render(
        createElement(
          "div",
          null,
          createElement(WidgetTitle, null, "To ship"),
          createElement(Figure, { label: "Sold, not sent", value: 2, count: true }),
        ),
      );
    });
    expect(el.textContent).toContain("Sold, not sent");
    root.unmount();
  });
});
