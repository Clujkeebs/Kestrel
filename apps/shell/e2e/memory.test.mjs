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

test("Memory pane: teach, pin, forget — scoped to the active realm", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("what kestrel knows");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Settings"]');
  await w.getByLabel("New memory").fill("We never sell below $20");
  await w.getByRole("button", { name: "Remember" }).click();
  await page.waitForTimeout(200);
  assert.match(await w.innerText(), /We never sell below \$20/);

  await w.getByRole("button", { name: "Pin memory" }).click();
  await page.waitForTimeout(200);
  assert.match(await w.innerText(), /pinned/);

  // Switch realm: the other realm's memory is empty.
  await page.keyboard.press("Control+Shift+2");
  await page.waitForTimeout(300);
  assert.match(await w.innerText(), /Memory · SaaS Dev/);
  assert.doesNotMatch(await w.innerText(), /never sell below/);

  await page.keyboard.press("Control+Shift+1");
  await page.waitForTimeout(300);
  await w.getByRole("button", { name: "Forget memory" }).click();
  await page.waitForTimeout(200);
  assert.doesNotMatch(await w.innerText(), /never sell below/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Semantic recall is opt-in, says what leaves the machine, and indexes on demand", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("what kestrel knows");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Settings"]');
  await w.getByLabel("New memory").fill("Never list items below twenty dollars");
  await w.getByRole("button", { name: "Remember" }).click();
  await w.getByLabel("New memory").fill("Ship on Tuesdays");
  await w.getByRole("button", { name: "Remember" }).click();
  await w.getByText("Advanced: find memories by meaning").click();
  const select = w.getByLabel("Semantic recall provider");
  assert.equal(await select.inputValue(), "off");
  assert.match(await w.innerText(), /Nothing is sent anywhere/);
  await select.selectOption("ollama");
  await w.getByTestId("semantic-indexed").waitFor();
  await w.getByText(/\$0 and private/).waitFor();
  assert.match(await w.getByTestId("semantic-indexed").innerText(), /0 of 2 memories indexed/);
  await w.getByRole("button", { name: "Index now" }).click();
  await w.getByText("2 of 2 memories indexed").waitFor();
  await select.selectOption("openai");
  await w.getByText(/Memory text is sent to OpenAI/).waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});
