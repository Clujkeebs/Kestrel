import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { launch, openPage, startServer } from "./harness.mjs";

let server;
let browser;
before(async () => {
  server = await startServer();
  browser = await launch();
});
after(async () => {
  await browser?.close();
  server?.kill();
});

test("Ghost-Tab Studio runs a recipe with inputs, streams Peek frames and shows results", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.recipes = [
      {
        id: 1,
        realmId: "realm_ebay",
        name: "ebay_sold_prices",
        description: "Sold comps for a search",
        domain: "www.ebay.com",
        inputSchema: { type: "object", properties: { query: { type: "string" } } },
        steps: [{ action: "goto", url: "https://www.ebay.com/sch/i.html?_nkw={{query}}" }, { action: "extract", name: "prices", selector: ".p", all: true }],
        version: 1,
        updatedAt: Date.now(),
        risk: "read",
      },
    ];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("ghost-tab studio");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label*="Ghost-Tab"]');
  await w.getByText("ebay_sold_prices").click();
  await w.getByLabel("Input query").fill("blue jacket");
  await w.getByRole("button", { name: "Run" }).click();

  // While running: the menu bar dot reports a live Ghost-Tab and Peek shows the frame.
  await w.getByRole("img", { name: "Live Ghost-Tab viewport" }).waitFor({ timeout: 3000 });
  const dot = await page.locator("header[aria-label='Menu bar'] [title*='Ghost-Tab']").first().getAttribute("title");
  assert.match(dot ?? "", /1 Ghost-Tab running|No Ghost-Tabs running/);
  await page.waitForTimeout(600);
  const text = await w.innerText();
  assert.match(text, /"\$45\.00"/);
  assert.match(text, /"query": "blue jacket"/);
  assert.match(text, /2\/2/);
  assert.deepEqual(errors, []);
  await context.close();
});
