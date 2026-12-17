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

test("Rules: an agent's draft waits for approval; spending limit; pause and delete", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("rules & limits");
  await page.keyboard.press("Enter");
  const pane = page.getByTestId("rules-pane");
  await pane.waitFor();
  assert.match(await pane.innerText(), /No rules yet/);

  // An agent drafts a card (what kestrel-core does on propose_rule): a toast, and it waits.
  await page.evaluate(() =>
    window.__TAURI_INTERNALS__.invoke("__draft_rule", {
      title: "Never send messages as me",
      reads: "For message.send: block it.",
      rule: { when: ["message.send"], require: [], onViolation: "block", onMatch: "block" },
    }),
  );
  await page.waitForTimeout(400);
  assert.ok(await page.getByText("A rule card is waiting for you").first().isVisible());
  assert.match(await pane.innerText(), /waiting for you[\s\S]*Never send messages as me/i);
  await pane.getByRole("button", { name: "Approve" }).click();
  await page.waitForTimeout(300);
  assert.doesNotMatch(await pane.innerText(), /waiting for you/i);
  assert.ok(await pane.getByRole("button", { name: "Pause Never send messages as me" }).isVisible());

  await pane.getByRole("radio", { name: "$25/day" }).click();
  await page.waitForTimeout(300);
  assert.equal(await pane.getByRole("radio", { name: "$25/day" }).getAttribute("aria-checked"), "true");

  await pane.getByRole("button", { name: "Pause Never send messages as me" }).click();
  await page.waitForTimeout(300);
  await pane.getByRole("button", { name: "Delete Never send messages as me" }).click();
  await page.waitForTimeout(300);
  assert.match(await pane.innerText(), /No rules yet/);
  assert.deepEqual(errors, []);
  await context.close();
});
