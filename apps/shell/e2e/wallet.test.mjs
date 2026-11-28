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

test("Passwords & cards: save a login and a card; the screen only ever shows masked info", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("vault");
  await page.keyboard.press("Enter");
  const win = page.locator('[role=dialog][aria-label="Vault & Settings"]');
  await win.getByRole("button", { name: "Passwords & cards" }).click();
  const pane = win.getByTestId("wallet-pane");
  await pane.getByText("Nothing saved yet.").waitFor();

  await pane.getByRole("button", { name: "Add a login" }).click();
  await pane.getByLabel("Website").fill("ebay.com");
  await pane.getByLabel("Username or email").fill("sam@example.com");
  await pane.getByLabel("Password", { exact: true }).fill("hunter2-but-longer");
  await pane.getByRole("button", { name: "Save" }).click();
  await pane.getByText("sam@example.com · ebay.com").waitFor();

  await pane.getByRole("button", { name: "Add a card" }).click();
  await pane.getByLabel("Card number").fill("4242 4242 4242 4242");
  await pane.getByLabel("Expires").fill("08/29");
  await pane.getByLabel("CVC").fill("123");
  await pane.getByRole("button", { name: "Save" }).click();
  await pane.getByText(/Visa •••• 4242 · 08\/29/).waitFor();
  const text = await pane.innerText();
  assert.ok(!text.includes("hunter2") && !text.includes("4242 4242 4242 4242"), "no secret is ever shown");

  // Delete asks once.
  await pane.getByRole("button", { name: "Delete Visa 4242" }).click();
  await pane.getByRole("button", { name: "Really delete Visa 4242" }).click();
  await page.waitForTimeout(200);
  assert.ok(!(await pane.innerText()).includes("4242"));
  assert.deepEqual(errors, []);
  await context.close();
});
