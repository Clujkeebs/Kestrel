import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { launch, openPage, startServer, dockOpen } from "./harness.mjs";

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

const cssVar = (page, name) => page.evaluate((n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(), name);

test("Appearance: palettes, pinned chat and undo apply live and come from kestrel-core", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("change the look");
  await page.keyboard.press("Enter");
  const look = page.getByTestId("look-pane");
  await look.getByRole("button", { name: "forest" }).click();
  await page.waitForTimeout(300);
  assert.equal(await cssVar(page, "--color-surface"), "#0f1712");

  // Pin the AI chat to the side: it stays open and maximized windows make room for it.
  await look.getByRole("radiogroup", { name: "AI chat" }).getByRole("radio", { name: "Pinned" }).click();
  await page.waitForTimeout(500);
  assert.equal(await page.locator('[aria-label="AI Drawer"]').getAttribute("data-pinned"), "true");

  await look.getByRole("button", { name: "Undo last change" }).click();
  await page.waitForTimeout(400);
  assert.equal(await page.locator('[aria-label="AI Drawer"]').getAttribute("data-pinned"), null);
  assert.equal(await cssVar(page, "--color-surface"), "#0f1712", "undo steps back one change");

  // The look was saved in the core: it survives a reload.
  await page.reload();
  await page.waitForTimeout(1500);
  assert.equal(await cssVar(page, "--color-surface"), "#0f1712");
  assert.deepEqual(errors, []);
  await context.close();
});

test("Light looks: paper flips hairlines and overlays to dark ink", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("change the look");
  await page.keyboard.press("Enter");
  await page.getByTestId("look-pane").getByRole("button", { name: "paper" }).click();
  await page.waitForTimeout(300);
  assert.equal(await cssVar(page, "--color-surface"), "#faf7f1");
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), "light");
  assert.equal(await cssVar(page, "--k-hi"), "0 0 0");
  await page.getByTestId("look-pane").getByRole("button", { name: "obsidian" }).click();
  await page.waitForTimeout(300);
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), "dark");
  assert.deepEqual(errors, []);
  await context.close();
});

test("Every window has a ✦ Make this better button that asks Kestrel", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await dockOpen(page, "Docs");
  const btn = page.getByRole("button", { name: /^Make .* better$/ }).first();
  await btn.click();
  await page.waitForTimeout(500);
  assert.match(await page.locator('[aria-label="AI Drawer"]').getByLabel("Message").inputValue(), /^Make my .+ better: $/);
  assert.deepEqual(errors, []);
  await context.close();
});
