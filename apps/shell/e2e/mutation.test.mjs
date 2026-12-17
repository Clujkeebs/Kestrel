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
  const frame = page.frameLocator('iframe[title="Profit Today widget"]');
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

  // It asks first, right there in the menu bar.
  await page.getByRole("button", { name: "Undo the last widget change" }).click();
  await page.getByTestId("revert-confirm").getByText("Undo adding Profit Today?").waitFor();
  await page.getByTestId("revert-confirm").getByRole("button", { name: "Undo", exact: true }).click();
  await page.waitForTimeout(400);
  assert.equal(await page.locator('iframe[title="Profit Today widget"]').count(), 0, "reverted");
  assert.equal(await page.locator("[role=status]").filter({ hasText: "Undid adding Profit Today" }).count(), 1);
  assert.equal(await page.getByRole("button", { name: "Undo the last widget change" }).count(), 0, "nothing left to revert");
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
  const alert = page.getByRole("alert").filter({ hasText: "Broken stopped working" });
  await alert.waitFor({ timeout: 8000 });
  assert.match(await alert.innerText(), /boom/);
  assert.ok(await page.locator("nav[aria-label=Dock]").isVisible(), "desktop unaffected");
  await context.close();
});

test("Widget history: diff any change and undo it, even when it isn't the last one", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    const v1 = { name: "Clock", source: "export default function Clock() {\n  return <b>v1</b>;\n}", prompt: "make a clock", version: 1, updatedAt: Date.now() };
    const v2 = { ...v1, source: "export default function Clock() {\n  return <b>v2</b>;\n}", version: 2 };
    const other = { name: "Notes", source: "export default function Notes() {\n  return <i>n</i>;\n}", prompt: "notes", version: 1, updatedAt: Date.now() };
    db.widgets = [v2, other];
    db.mutations = [
      { id: 101, widget: "Clock", action: "created", prompt: "make a clock", status: "applied", createdAt: Date.now() - 60000, after: v1 },
      { id: 102, widget: "Clock", action: "updated", prompt: "say v2", status: "applied", createdAt: Date.now() - 30000, before: v1, after: v2 },
      { id: 103, widget: "Notes", action: "created", prompt: "notes", status: "applied", createdAt: Date.now(), after: other },
    ];
    db.seq = 200;
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("widget history");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Settings"]');
  const list = w.getByRole("list", { name: "Widget history" });
  await list.getByText("say v2").click();
  const detail = w.getByTestId("mutation-detail");
  await detail.waitFor();
  await detail.getByRole("button", { name: "Show code" }).click();
  const d = await detail.innerText();
  assert.match(d, /−\s+return <b>v1<\/b>;/);
  assert.match(d, /\+\s+return <b>v2<\/b>;/);
  await detail.getByRole("button", { name: "Undo this change" }).click();
  await list.getByText("undo of an earlier change").waitFor();
  const widgets = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).widgets.map((x) => [x.name, x.source.includes("v1")]));
  assert.deepEqual(widgets.sort(), [["Clock", true], ["Notes", false]], "older change undone; newer Notes untouched");
  // Undoing the same change twice explains instead of breaking.
  await list.getByText("say v2").click();
  await w.getByTestId("mutation-detail").getByRole("button", { name: "Undo this change" }).click();
  await w.getByText(/already looks like it did before change #102/).waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});

test("A widget that shows nothing after a change says so and undoes the change", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    const v1 = { name: "Truck", source: "export default function Truck() { return <div>Brewery Lot 5:00 PM</div>; }", prompt: "", version: 1, updatedAt: Date.now() };
    const v2 = { ...v1, source: "export default function Truck() { return null; }", version: 2 };
    db.widgets = [v2];
    db.seq = (db.seq ?? 0) + 2;
    db.mutations = [
      { id: db.seq - 1, widget: "Truck", action: "created", prompt: "a truck box", status: "applied", createdAt: Date.now() - 1000, before: undefined, after: v1 },
      { id: db.seq, widget: "Truck", action: "updated", prompt: "add cash vs card", status: "applied", createdAt: Date.now(), before: v1, after: v2 },
    ];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  const note = page.getByRole("status").filter({ hasText: "Shows nothing since its last change" });
  await note.waitFor({ timeout: 8000 });
  await note.getByRole("button", { name: "Undo the change" }).click();
  await page.frameLocator('iframe[title="Truck widget"]').getByText("Brewery Lot 5:00 PM").waitFor();
  await note.waitFor({ state: "detached" });
  assert.deepEqual(errors, []);
  await context.close();
});
