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

test("Routines: schedule a recipe, run it now, see the result; risky ones wait for Autopilot", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    const base = { realmId: "realm_ebay", description: "", domain: "www.ebay.com", version: 1, updatedAt: Date.now() };
    db.recipes = [
      { ...base, id: 1, name: "ebay_sold_prices", inputSchema: { type: "object", properties: { query: { type: "string" } } }, steps: [], risk: "read" },
      { ...base, id: 2, name: "relist_item", inputSchema: { type: "object", properties: {} }, steps: [], risk: "high" },
    ];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("routines");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Routines"]');
  await w.getByText("No routines in this realm yet.").waitFor();

  await w.getByRole("button", { name: "New routine" }).click();
  await w.getByLabel("Routine name").fill("Morning comps");
  await w.getByLabel("Routine input query").fill("blue jacket");
  await w.getByLabel("Time").fill("07:30");
  await w.getByRole("button", { name: "Save routine" }).click();
  const list = w.getByRole("list", { name: "Routines" });
  await list.getByText("Morning comps").waitFor();
  assert.match(await list.innerText(), /Ghost-Tab ebay_sold_prices · daily at 07:30/);
  assert.match(await w.getByTestId("routine-status-Morning comps").innerText(), /not run yet/);

  await w.getByRole("button", { name: "Run Morning comps now" }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="routine-status-Morning comps"]')?.textContent?.startsWith("ok"));
  await list.getByText("Morning comps").click();
  assert.match(await w.getByTestId("routine-output").innerText(), /\$45\.00[\s\S]*blue jacket/);

  // A recipe that clicks/types only runs unattended on Autopilot — it reports "needs you".
  await w.getByRole("button", { name: "New routine" }).click();
  await w.getByLabel("Routine name").fill("Relist");
  await w.getByLabel("Recipe").selectOption("relist_item");
  await w.getByLabel("Schedule").selectOption("every");
  await w.getByLabel("Interval").selectOption("30");
  await w.getByRole("button", { name: /Metal/ }).click();
  assert.match(await w.getByTestId("new-routine").innerText(), /kestrel-runner --sync/);
  await w.getByRole("button", { name: "Save routine" }).click();
  await w.getByTestId("routine-status-Relist").waitFor();
  assert.match(await list.innerText(), /Metal[\s\S]*every 30 min/);
  await w.getByRole("button", { name: "Run Relist now" }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="routine-status-Relist"]')?.textContent?.startsWith("needs you"));

  await w.getByRole("button", { name: "Pause Relist" }).click();
  await w.getByText("paused").waitFor();
  await w.getByRole("button", { name: "Delete Relist" }).click();
  await page.waitForFunction(() => !document.querySelector("[data-testid=\"routine-status-Relist\"]"));
  assert.deepEqual(errors, []);
  await context.close();
});
