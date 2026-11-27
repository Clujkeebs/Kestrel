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
async function ask(page, text) {
  await drawer(page).getByLabel("Message").fill(text);
  await page.keyboard.press("Enter");
}
async function openDrawer(page) {
  await page.keyboard.press("Control+Shift+j");
  await page.waitForTimeout(450);
}

test("safe tools run without asking and show as activity cards", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await openDrawer(page);
  await ask(page, "list my home folder");
  await page.waitForTimeout(300);
  const text = await drawer(page).innerText();
  assert.match(text, /List ~/);
  assert.match(text, /You have Documents and notes\.txt\./);
  assert.equal(await page.getByRole("alertdialog", { name: "Approval needed" }).count(), 0);
  assert.deepEqual(errors, []);
  await context.close();
});

test("risky tools wait for Allow; Deny is respected", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await openDrawer(page);
  await ask(page, "run npm test");
  const card = page.getByRole("alertdialog", { name: "Approval needed" });
  await card.waitFor();
  assert.match(await card.innerText(), /Run `npm test`/);
  await card.getByRole("button", { name: "Allow" }).click();
  await page.waitForTimeout(250);
  assert.match(await drawer(page).innerText(), /Ran it — exit code 0\./);

  await ask(page, "run rm build");
  await card.waitFor();
  await card.getByRole("button", { name: "Deny" }).click();
  await page.waitForTimeout(250);
  assert.match(await drawer(page).innerText(), /Okay — I won't run that\./);
  assert.equal(await card.count(), 0);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Autopilot runs without asking; the dial is per realm", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await openDrawer(page);
  await drawer(page).getByRole("button", { name: /Autonomy:/ }).click();
  await drawer(page).getByRole("button", { name: /^Autopilot/ }).click();
  await page.waitForTimeout(600); // debounced write-through
  await ask(page, "run make");
  await page.waitForTimeout(300);
  assert.equal(await page.getByRole("alertdialog", { name: "Approval needed" }).count(), 0);
  assert.match(await drawer(page).innerText(), /Ran it — exit code 0\./);
  const stored = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).realms.map((r) => r.autonomy));
  assert.deepEqual(stored, ["autopilot", "ask_risky", "ask_risky"]);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Kill Switch clears pending approvals and stops the agent", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await openDrawer(page);
  await ask(page, "run deploy");
  await page.getByRole("alertdialog", { name: "Approval needed" }).waitFor();
  const ks = await page.getByRole("button", { name: /Kill Switch/ }).boundingBox();
  await page.mouse.move(ks.x + 10, ks.y + 10);
  await page.mouse.down();
  await page.waitForTimeout(800);
  await page.mouse.up();
  await page.waitForTimeout(300);
  assert.equal(await page.getByRole("alertdialog", { name: "Approval needed" }).count(), 0);
  assert.match(await drawer(page).innerText(), /stopped/);
  assert.deepEqual(errors, []);
  await context.close();
});
