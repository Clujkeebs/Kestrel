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

const drawer = (page) => page.locator("aside[aria-label='AI Drawer']");

test("AI drawer streams a reply token-by-token through the IPC contract", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+j");
  await page.waitForTimeout(450);
  await drawer(page).getByLabel("Message").fill("hi there");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(800);
  const text = await drawer(page).innerText();
  assert.match(text, /Hello from Kestrel\./);
  // Token counts sit in the reply's tooltip, not in the text.
  assert.doesNotMatch(text, /cached/);
  assert.match(await drawer(page).getByTestId("reply-info").last().getAttribute("title"), /2\.0k cached/);

  const sent = await page.evaluate(() => window.__fake.log[0]);
  // Everyone starts on Kilo's free models: no key needed.
  assert.equal(sent.provider, "kilo");
  assert.equal(sent.model, "kilo-auto/free");
  assert.equal(sent.realmId, "realm_ebay");
  assert.equal(sent.text, "hi there");
  // The ROI pill reflects real cache savings from usage.
  assert.doesNotMatch(await page.locator("header[aria-label='Menu bar']").innerText(), /\$0\.00 saved/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Stop and the Kill Switch both halt an in-flight stream", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => (window.__fakeSlow = true));
  await page.keyboard.press("Control+Shift+j");
  await page.waitForTimeout(450);
  await drawer(page).getByLabel("Message").fill("one");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(500);
  await drawer(page).getByRole("button", { name: "Stop" }).click();
  await page.waitForTimeout(200);
  assert.match(await drawer(page).innerText(), /stopped/);

  await drawer(page).getByLabel("Message").fill("two");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(500);
  const ks = await page.getByRole("button", { name: /Stop everything/ }).boundingBox();
  await page.mouse.move(ks.x + 10, ks.y + 10);
  await page.mouse.down();
  await page.waitForTimeout(800);
  await page.mouse.up();
  await page.waitForTimeout(300);
  assert.equal(await page.evaluate(() => window.__fake.streams.size), 0);
  assert.match(await page.locator("[role=status]").first().innerText(), /1 reply stopped/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("vault saves a key, clears the field, and only ever shows a masked preview", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+Comma");
  await page.getByRole("button", { name: "AI models" }).click();
  const field = page.getByLabel("OpenAI API key");
  await field.fill("sk-proj-SUPERSECRETVALUE-1234");
  await field.press("Enter");
  // Wait for the save to land (the masked preview), not a fixed delay: a busy runner is slow.
  await page.waitForFunction(() => document.documentElement.outerHTML.includes("sk-p…1234"), null, { timeout: 15000 });
  assert.equal(await field.inputValue(), "", "field cleared after save");
  const html = await page.content();
  assert.ok(!html.includes("SUPERSECRETVALUE"), "raw key never rendered");
  assert.ok(html.includes("sk-p…1234"), "masked preview shown");
  const stored = await page.evaluate(() => JSON.stringify(localStorage));
  assert.ok(!stored.includes("SUPERSECRET"), "raw key never persisted to localStorage");
  assert.deepEqual(errors, []);
  await context.close();
});

test("conversations persist across restarts and stay inside their realm", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+j");
  await page.waitForTimeout(450);
  await drawer(page).getByLabel("Message").fill("remember the blue jacket");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(700);

  // Restart the shell: the transcript comes back from the realm database.
  await page.reload();
  await page.waitForTimeout(1200);
  await page.keyboard.press("Control+Shift+j");
  await page.waitForTimeout(450);
  let text = await drawer(page).innerText();
  assert.match(text, /remember the blue jacket/);
  assert.match(text, /Hello from Kestrel\./);

  // Another realm sees nothing from this one.
  await page.keyboard.press("Control+Shift+2");
  await page.waitForTimeout(400);
  text = await drawer(page).innerText();
  assert.doesNotMatch(text, /blue jacket/);
  assert.match(text, /SaaS Dev/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("realms can be created and deleted from Settings", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+Comma");
  await page.getByRole("button", { name: "Spaces" }).click();
  await page.getByRole("button", { name: "New space" }).click();
  await page.getByLabel("New space name").fill("Trading Lab");
  await page.getByRole("button", { name: "Create space" }).click();
  await page.waitForTimeout(300);
  assert.match(await page.locator("header[aria-label='Menu bar']").innerText(), /Trading Lab/);
  const del = page.locator("[role=dialog]").getByRole("button", { name: "Delete" }).last();
  await del.click();
  await page.getByRole("button", { name: "Delete space + history?" }).click();
  await page.waitForTimeout(300);
  assert.doesNotMatch(await page.locator("[role=dialog][aria-label='Settings']").innerText(), /Trading Lab/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("a drafted text shows as a card that opens Messages filled in — never sent for you", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+j");
  await page.waitForTimeout(450);
  await drawer(page).getByLabel("Message").fill("Text Leo's family that Tuesday's lesson is $60");
  await page.keyboard.press("Enter");
  const card = drawer(page).getByTestId("draft-card");
  await card.waitFor({ timeout: 4000 });
  assert.match(await card.innerText(), /Leo's lesson on Tuesday is \$60/);
  assert.match(await card.innerText(), /never sends as you/);
  const href = await card.getByRole("link", { name: /Open in Messages/ }).getAttribute("href");
  assert.match(href, /^sms:\+15551234567[?&]body=Hi/);
  assert.doesNotMatch(await drawer(page).innerText(), /KESTREL_DRAFT/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("a reply that hit the step limit offers Keep going in the side chat, even after a reload", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    (db.messages.realm_ebay ||= []).push(
      { id: 900, role: "user", content: "build it", at: Date.now() - 2000, status: "done" },
      {
        id: 901,
        role: "assistant",
        content: "Set the look and built Clients.\n\n_Paused after 30 tool steps. Say \"continue\" to keep going._",
        at: Date.now() - 1000,
        status: "done",
        tools: [{ name: "set_appearance", summary: "Look", status: "done" }],
      },
    );
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(600);
  await page.keyboard.press("Control+Shift+j");
  await page.waitForTimeout(450);
  await drawer(page).getByTestId("chat-continue").click({ timeout: 4000 });
  await page.waitForTimeout(300);
  const sent = await page.evaluate(() => window.__fake.log.at(-1));
  assert.match(sent.text, /Continue the plan/);
  assert.equal(sent.agentId, "kestrel-setup");
  assert.deepEqual(errors, []);
  await context.close();
});
