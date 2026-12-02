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
  assert.match(await docs.innerText(), /Restock plan/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Docs open as a formatted page; clicking the page starts editing", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await dockOpen(page, "Docs");
  const docs = page.locator('[role=dialog][aria-label*="Docs"]');
  await docs.getByRole("heading", { name: /Welcome to Kestrel/ }).first().waitFor();
  assert.equal(await docs.getByRole("textbox", { name: "Document", exact: true }).count(), 0, "no raw markdown on open");
  assert.doesNotMatch(await docs.locator("article").innerText(), /^#\s/m);
  await docs.locator("article p").first().click();
  const editor = docs.getByRole("textbox", { name: "Document", exact: true });
  await editor.waitFor();
  assert.ok(await editor.evaluate((el) => el === document.activeElement), "editor has the caret");
  assert.deepEqual(errors, []);
  await context.close();
});
