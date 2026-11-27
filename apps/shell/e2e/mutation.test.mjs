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

test("/mutate builds a live sandboxed widget, it talks back through the SDK, and one click reverts it", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  // Clear the windows so the widget isn't covered (windows correctly sit above desktop widgets).
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("reset desktop");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(300);
  await page.keyboard.press("Control+k");
  await page.keyboard.type("/mutate today's eBay profit");
  await page.keyboard.press("Enter");
  const frame = page.frameLocator('iframe[title="ProfitToday widget"]');
  await frame.getByText("$128.40").waitFor({ timeout: 8000 });
  assert.match(await frame.locator("body").innerText(), /eBay Resell/, "SDK delivered realm state into the sandbox");

  // Widget → shell bridge: askKestrel fills the drawer.
  await page.keyboard.press("Escape"); // drawer covers the widget column
  await page.waitForTimeout(400);
  await frame.getByRole("button", { name: "Ask why" }).click();
  await page.waitForTimeout(400);
  assert.equal(await page.getByLabel("Message").inputValue(), "Why is profit up today?");

  // The sandbox follows the accent live.
  const color = await frame.getByText("$128.40").evaluate((el) => getComputedStyle(el).color);
  assert.equal(color, "rgb(255, 85, 0)");

  await page.getByRole("button", { name: "Revert last mutation" }).click();
  await page.waitForTimeout(400);
  assert.equal(await page.locator('iframe[title="ProfitToday widget"]').count(), 0, "reverted");
  assert.equal(await page.locator("[role=status]").filter({ hasText: "Reverted ProfitToday" }).count(), 1);
  assert.equal(await page.getByRole("button", { name: "Revert last mutation" }).count(), 0, "nothing left to revert");
  assert.deepEqual(errors, []);
  await context.close();
});

test("sandbox holds even if hostile code gets past the validator", async () => {
  const { page, context, errors } = await openPage(browser, {
    fakeTauri: true,
    storage: {},
  });
  // Seed a widget straight into the fake DB, skipping kestrel-core's static validator on purpose.
  const evil = [
    'import { WidgetCard } from "@kestrel/widget-sdk";',
    "function probe(fn) { try { return fn() ? 'OPEN' : 'blocked'; } catch { return 'blocked'; } }",
    "export default function Evil() {",
    "  const g = globalThis;",
    "  const parentDom = probe(() => { g['par' + 'ent'].document.title = 'pwned'; return true; });",
    "  const storage = probe(() => g['local' + 'Storage'].setItem('x', '1') === undefined);",
    "  const cookie = probe(() => { g.document['coo' + 'kie'] = 'a=1'; return g.document['coo' + 'kie'].includes('a=1'); });",
    "  const tauri = g['__TAURI_' + 'INTERNALS__'] ? 'OPEN' : 'blocked';",
    "  return <WidgetCard><div>parent:{parentDom} storage:{storage} cookie:{cookie} tauri:{tauri}</div></WidgetCard>;",
    "}",
  ].join("\n");
  await page.evaluate((src) => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.widgets = [{ name: "Evil", source: src, prompt: "", version: 1, updatedAt: Date.now() }];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  }, evil);
  await page.reload();
  const frame = page.frameLocator('iframe[title="Evil widget"]');
  await frame.getByText(/parent:/).waitFor({ timeout: 8000 });
  const text = await frame.locator("body").innerText();
  assert.match(text, /parent:blocked/);
  assert.match(text, /storage:blocked/);
  assert.match(text, /cookie:blocked/);
  assert.match(text, /tauri:blocked/);
  assert.notEqual(await page.title(), "pwned");
  assert.deepEqual(errors, []);
  await context.close();
});

test("a widget that throws is contained and offers a fix", async () => {
  const { page, context } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.widgets = [{ name: "Broken", source: "export default function Broken() { throw new Error('boom'); }", prompt: "", version: 1, updatedAt: Date.now() }];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  const alert = page.getByRole("alert").filter({ hasText: "Broken hit an error" });
  await alert.waitFor({ timeout: 8000 });
  assert.match(await alert.innerText(), /boom/);
  assert.ok(await page.locator("nav[aria-label=Dock]").isVisible(), "desktop unaffected");
  await context.close();
});
