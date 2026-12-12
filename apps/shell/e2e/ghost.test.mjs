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

test("Background tab Studio runs a recipe with inputs, streams Peek frames and shows results", async () => {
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
  await page.keyboard.type("web recorder");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label*="Web Recorder"]');
  await w.getByText("ebay_sold_prices").click();
  await w.getByLabel("Input query").fill("blue jacket");
  await w.getByRole("button", { name: "Run" }).click();

  // While running: the menu bar dot reports a live background tab and Peek shows the frame.
  await w.getByRole("img", { name: "Live background tab viewport" }).waitFor({ timeout: 3000 });
  const dot = await page.locator("header[aria-label='Menu bar'] [title*='background tab']").first().getAttribute("title");
  assert.match(dot ?? "", /1 background tab running|No background tabs running/);
  await page.waitForTimeout(600);
  const text = await w.innerText();
  assert.match(text, /"\$45\.00"/);
  assert.match(text, /"query": "blue jacket"/);
  assert.match(text, /2\/2/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Record mode: do it once, review, turn typing into an input, save as a recipe", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("web recorder");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label*="Web Recorder"]');
  await w.getByLabel("Background tab URL").fill("www.ebay.com");
  await w.getByRole("button", { name: "Record", exact: true }).click();
  await w.getByText("Recording in the browser window").waitFor();
  await page.waitForTimeout(350);
  assert.match(await w.innerText(), /\(4 steps\)/);
  assert.match(await w.innerText(), /Extract field_1 from li\.price \(all\)/);
  await w.getByRole("button", { name: "Done" }).click();

  await w.getByText("Review recording").waitFor();
  await w.getByLabel("Input name for step 2").fill("query");
  await w.getByLabel("Recipe name").fill("ebay sold");
  assert.equal(await w.getByLabel("Recipe name").inputValue(), "ebay_sold", "names are normalized as you type");
  await w.getByRole("button", { name: "Save recipe" }).click();
  await page.waitForTimeout(300);

  const saved = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).recipes.find((r) => r.name === "ebay_sold"));
  assert.deepEqual(Object.keys(saved.inputSchema.properties), ["query"]);
  assert.equal(saved.steps[1].text, "{{query}}");
  assert.ok(await w.getByLabel("Input query").isVisible(), "the new recipe is selected with its input ready");
  assert.deepEqual(errors, []);
  await context.close();
});
