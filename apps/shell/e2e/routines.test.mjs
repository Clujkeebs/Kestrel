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

test("Routines: schedule a recipe, run it now, see the result; risky ones wait for Autopilot", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    const base = { realmId: "realm_ebay", description: "", domain: "www.ebay.com", version: 1, updatedAt: Date.now() };
    db.recipes = [
      { ...base, id: 1, name: "ebay_sold_prices", inputSchema: { type: "object", properties: { query: { type: "string" } } }, steps: [], risk: "read" },
      { ...base, id: 2, name: "relist_item", inputSchema: { type: "object", properties: {} }, steps: [], risk: "high" },
    ];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("routines");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Routines"]');
  await w.getByTestId("routine-presets").waitFor();

  await w.getByRole("button", { name: "New routine" }).click();
  await w.getByLabel("Routine name").fill("Morning comps");
  await w.getByLabel("Routine input query").fill("blue jacket");
  await w.getByLabel("Time").fill("07:30");
  await w.getByRole("button", { name: "Save routine" }).click();
  const list = w.getByRole("list", { name: "Routines" });
  await list.getByText("Morning comps").waitFor();
  assert.match(await list.innerText(), /daily at 7:30 AM( · next [^·]+)? · Web routine ebay_sold_prices/i);
  assert.match(await w.getByTestId("routine-status-Morning comps").innerText(), /not run yet/);

  await w.getByRole("button", { name: "Run Morning comps now" }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="routine-status-Morning comps"]')?.textContent?.startsWith("Ran"));
  await list.getByText("Morning comps").click();
  assert.match(await w.getByTestId("routine-output").innerText(), /\$45\.00[\s\S]*blue jacket/);

  // A recipe that clicks/types only runs unattended on Autopilot — it reports "needs you".
  await w.getByRole("button", { name: "New routine" }).click();
  await w.getByLabel("Routine name").fill("Relist");
  await w.getByLabel("Recipe").selectOption("relist_item");
  await w.getByLabel("Schedule").selectOption("every");
  await w.getByLabel("Interval").selectOption("30");
  await w.getByRole("button", { name: /Your server/ }).click();
  assert.match(await w.getByTestId("new-routine").innerText(), /kestrel-runner --sync/);
  await w.getByRole("button", { name: "Save routine" }).click();
  await w.getByTestId("routine-status-Relist").waitFor();
  assert.match(await list.innerText(), /Your server[\s\S]*every 30 min/);
  await w.getByRole("button", { name: "Run Relist now" }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="routine-status-Relist"]')?.textContent?.startsWith("needs you"));

  await w.getByRole("button", { name: "Pause Relist" }).click();
  await w.getByText("paused").waitFor();
  await w.getByRole("button", { name: "Delete Relist" }).click();
  await page.waitForFunction(() => !document.querySelector("[data-testid=\"routine-status-Relist\"]"));
  assert.deepEqual(errors, []);
  await context.close();
});

test("Routines with triggers: when an email from Whatnot arrives, and when a web address is called", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("routines");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Routines"]');
  await w.getByRole("button", { name: "New routine" }).click();
  await w.getByLabel("Routine name").fill("Whatnot orders");
  await w.getByLabel("Routine prompt").fill("Add a task to pack and ship the order in this email");
  await w.getByLabel("Schedule").selectOption("email");
  // Needs a filter before it can be saved.
  assert.equal(await w.getByRole("button", { name: "Save routine" }).isDisabled(), true);
  await w.getByLabel("Email from").fill("whatnot.com");
  await w.getByLabel("Email subject").fill("sold");

  // Connect the mailbox right in the form; a normal password is refused with how to fix it.
  const box = w.getByTestId("mail-connect");
  await box.getByLabel("Email address").fill("sam@aol.com");
  await box.getByLabel("App password").fill("wrong");
  await box.getByRole("button", { name: "Connect" }).click();
  await box.locator(".text-danger").getByText(/refused the sign-in/).waitFor();
  await box.getByLabel("App password").fill("abcd efgh ijkl mnop");
  await box.getByRole("button", { name: "Connect" }).click();
  await w.getByTestId("mail-connected").getByText("sam@aol.com").waitFor();

  await w.getByRole("button", { name: "Save routine" }).click();
  const list = w.getByRole("list", { name: "Routines" });
  await list.getByText("Whatnot orders").waitFor();
  assert.match(await list.innerText(), /when a matching email arrives[\s\S]*from whatnot\.com · subject has “sold”/);
  assert.doesNotMatch(await list.innerText(), /next /, "nothing scheduled on the clock");

  await w.getByRole("button", { name: "New routine" }).click();
  await w.getByLabel("Routine name").fill("Zapier hook");
  await w.getByLabel("Routine prompt").fill("Summarize what was sent and add a task if it needs me");
  await w.getByLabel("Schedule").selectOption("webhook");
  await w.getByRole("button", { name: "Save routine" }).click();
  await list.getByText("Zapier hook").waitFor();
  // The desktop app has no public address: it says where the address comes from.
  assert.match(await w.getByTestId("routine-hook").innerText(), /Kestrel server/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Routines: an empty list offers starting points that fill the form", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("routines");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Routines"]');
  await w.getByTestId("routine-presets").getByRole("button", { name: /Plan my day/ }).click();
  assert.equal(await w.getByLabel("Routine name").inputValue(), "Plan my day");
  assert.match(await w.getByLabel("Routine prompt").inputValue(), /plan for today/);
  assert.equal(await w.getByLabel("Time").inputValue(), "08:00");
  await w.getByRole("button", { name: "Save routine" }).click();
  await w.getByRole("list", { name: "Routines" }).getByText("Plan my day").waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});
