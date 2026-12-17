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

test("Team: add a specialist, talk to it from the chat, and the request names it", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("your agent team");
  await page.keyboard.press("Enter");
  const pane = page.getByTestId("team-pane");
  await pane.waitFor();
  await pane.getByRole("button", { name: "Add an agent" }).click();
  await pane.getByLabel("Agent name").fill("Lister");
  await pane.getByLabel("Agent role").fill("You write eBay listings for trading cards.");
  await pane.getByRole("button", { name: "Web" }).click();
  await pane.getByRole("button", { name: "Save agent" }).click();
  await page.waitForTimeout(300);
  assert.match(await pane.innerText(), /Lister[\s\S]*web/);

  await pane.getByRole("button", { name: "Talk to Lister" }).click();
  await page.waitForTimeout(500);
  const drawer = page.locator('[aria-label="AI Drawer"]');
  assert.equal(await drawer.getByLabel("Talk to").inputValue(), (await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).team[0].id)));
  await drawer.getByLabel("Message").fill("list my Charizard");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(600);
  const sent = await page.evaluate(() => window.__fake.log.at(-1));
  assert.match(sent.agentId, /^agent_/);

  // Back to Kestrel: no agent id.
  await drawer.getByLabel("Talk to").selectOption({ label: "Kestrel" });
  await drawer.getByLabel("Message").fill("hi");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(600);
  assert.equal(await page.evaluate(() => window.__fake.log.at(-1).agentId), null);
  assert.deepEqual(errors, []);
  await context.close();
});
