import { after, before, test } from "node:test";
import { devices } from "playwright";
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

test("Docs are saved to kestrel-core and come back after the browser forgets them", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await dockOpen(page, "Docs");
  const docs = page.locator('[role=dialog][aria-label*="Docs"]');
  await docs.locator('button[title="New doc"]').first().click();
  // The editor shows formatting as you type: "# " makes a heading, saved as Markdown.
  const editor = docs.getByRole("textbox", { name: "Document", exact: true });
  await editor.waitFor();
  await page.keyboard.type("# Restock plan");
  await page.keyboard.press("Enter");
  await page.keyboard.type("- Order 40 sleeves");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Call the printer");
  await docs.getByRole("heading", { name: "Restock plan" }).waitFor();
  assert.equal(await editor.locator("li").count(), 2);
  await page.waitForTimeout(900); // debounced write-through
  assert.match(await docs.getByTestId("docs-saved").innerText(), /Saved on this computer/);

  const saved = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).docs);
  const stored = saved.map((d) => d.title);
  assert.ok(stored.includes("Restock plan"), JSON.stringify(stored));
  assert.equal(saved.find((d) => d.title === "Restock plan").body, "# Restock plan\n\n- Order 40 sleeves\n- Call the printer");
  assert.ok(stored.some((t) => /Welcome to Kestrel/.test(t)), "the browser's first docs are uploaded on first run");

  // The browser's own copy is gone (a new device): the doc still comes back from the core.
  await page.evaluate(() => localStorage.removeItem("kestrel.docs"));
  await page.reload();
  await page.waitForTimeout(1500);
  await dockOpen(page, "Docs");
  assert.match(await docs.innerText(), /Restock plan/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Docs open as a formatted page you type on where you click", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await dockOpen(page, "Docs");
  const docs = page.locator('[role=dialog][aria-label*="Docs"]');
  const editor = docs.getByRole("textbox", { name: "Document", exact: true });
  await editor.getByRole("heading", { name: /Welcome to Kestrel/ }).waitFor();
  const text = await editor.innerText();
  assert.doesNotMatch(text, /^#\s|\*\*|<kbd>/m, "no raw markup on open");
  assert.ok((await editor.locator("kbd").count()) >= 2, "key caps show as keys");
  // Click at the start of the first paragraph and type: the words land there, not at the end.
  await editor.locator("p").first().click({ position: { x: 2, y: 8 } });
  await page.keyboard.type("Hello. ");
  assert.match(await editor.locator("p").first().innerText(), /^Hello\. Kestrel is/);
  await page.waitForTimeout(900);
  const body = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).docs.find((d) => /Welcome/.test(d.title)).body);
  assert.match(body, /<kbd>/, "key caps are kept in the saved Markdown");
  assert.match(body, /\nHello\. Kestrel is/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("On a phone, Docs shows the list, then the doc full screen with a way back", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true, device: devices["iPhone 13"] });
  await dockOpen(page, "Docs");
  const docs = page.locator('[role=dialog][aria-label*="Docs"]');
  await docs.locator("aside button", { hasText: "Welcome to Kestrel" }).click();
  const editor = docs.getByRole("textbox", { name: "Document", exact: true });
  await editor.waitFor();
  assert.ok((await editor.boundingBox()).width > 340, "the doc gets the whole width");
  await docs.getByRole("button", { name: "All docs" }).click();
  await docs.getByPlaceholder("Search docs").waitFor();
  assert.equal(await editor.isVisible(), false);
  assert.deepEqual(errors, []);
  await context.close();
});

test("A checklist typed under a bullet list is its own list", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await dockOpen(page, "Docs");
  const docs = page.locator('[role=dialog][aria-label*="Docs"]');
  await docs.locator('button[title="New doc"]').first().click();
  const editor = docs.getByRole("textbox", { name: "Document", exact: true });
  await editor.waitFor();
  await page.keyboard.type("- Milk");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Eggs");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter"); // leave the list
  await page.keyboard.type("[] Call the bank");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Pay rent");
  const lists = editor.locator("ul");
  assert.equal(await lists.count(), 2, await editor.innerHTML());
  assert.equal(await lists.nth(0).getAttribute("data-checklist"), null);
  assert.equal(await lists.nth(0).locator("li").count(), 2);
  assert.equal(await lists.nth(1).getAttribute("data-checklist"), "");
  assert.equal(await lists.nth(1).locator("li").count(), 2);
  assert.deepEqual(errors, []);
  await context.close();
});

test("“[] ” at the start of a bullet makes it a checklist item", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await dockOpen(page, "Docs");
  const docs = page.locator('[role=dialog][aria-label*="Docs"]');
  await docs.locator('button[title="New doc"]').first().click();
  const editor = docs.getByRole("textbox", { name: "Document", exact: true });
  await editor.waitFor();
  await page.keyboard.type("- pack box");
  await page.keyboard.press("Enter");
  await page.keyboard.type("[] tape it");
  const lists = editor.locator("ul");
  assert.equal(await lists.count(), 2, await editor.innerHTML());
  assert.equal(await lists.nth(1).getAttribute("data-checklist"), "");
  assert.equal((await lists.nth(1).innerText()).trim(), "tape it");
  assert.deepEqual(errors, []);
  await context.close();
});

test("A phone's dock keeps a few big tiles, and All apps lists every app by name", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true, device: devices["iPhone 13"] });
  const dock = page.getByRole("navigation", { name: "Dock" });
  const tiles = dock.locator("button");
  await dock.getByRole("button", { name: "All apps" }).waitFor();
  for (const b of await tiles.all()) {
    const box = await b.boundingBox();
    assert.ok(box.width >= 40, `dock tile ${await b.getAttribute("aria-label")} is ${box.width}px wide`);
  }
  assert.equal(await page.evaluate(() => document.querySelector("nav[aria-label=Dock]").scrollWidth <= document.querySelector("nav[aria-label=Dock]").clientWidth + 1), true, "nothing cut off");
  await dock.getByRole("button", { name: "All apps" }).click();
  const sheet = page.getByRole("dialog", { name: "All apps" });
  await sheet.getByRole("button", { name: "Routines" }).waitFor();
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  await sheet.getByRole("button", { name: "Docs" }).click();
  await sheet.waitFor({ state: "detached" });
  await page.locator('[role=dialog][aria-label*="Docs"]').waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});
