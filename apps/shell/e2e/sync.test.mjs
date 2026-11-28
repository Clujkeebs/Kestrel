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

test("Sync: folder + passphrase (keychain only), sync now brings in another device's realm", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("sync devices");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label*="Vault"]');
  const syncNow = w.getByRole("button", { name: "Sync now" });
  assert.equal(await syncNow.isDisabled(), true, "needs a folder and passphrase first");

  await w.getByLabel("Sync folder").fill("/etc");
  await w.getByRole("button", { name: "Use folder" }).click();
  await w.getByText("outside your home folder").waitFor();
  await w.getByLabel("Sync folder").fill("/home/you/Dropbox/Kestrel");
  await w.getByRole("button", { name: "Use folder" }).click();

  await w.getByLabel("Sync passphrase").fill("short");
  await w.getByRole("button", { name: "Save" }).click();
  await w.getByText(/at least 12 characters/).waitFor();
  await w.getByLabel("Sync passphrase").fill("otter maple quartz lantern");
  await w.getByRole("button", { name: "Save" }).click();
  await w.getByText("saved in keychain").waitFor();
  assert.equal(await w.getByLabel("Sync passphrase").inputValue(), "", "passphrase is cleared from the UI");

  await syncNow.click();
  const result = w.getByTestId("sync-result");
  await result.waitFor();
  assert.match(await result.innerText(), /Brought in 1 realm, 4 messages\./);
  assert.match(await w.innerText(), /Studio desktop · last wrote/);
  assert.match(await w.getByTestId("sync-status").innerText(), /Last synced .* every 5 minutes/);
  // The synced realm appears in the realm switcher without a reload.
  await page.waitForTimeout(300);
  const realms = await page.evaluate(() => JSON.parse(localStorage.getItem("kestrel.realms")).state.realms.map((r) => r.name));
  assert.ok(realms.includes("Garden"), realms.join(","));
  await syncNow.click();
  await w.getByText("Everything was already up to date.").waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});

test("Kestrel Cloud: sign in with your server account and your setup comes to this computer", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("vault");
  await page.keyboard.press("Enter");
  const win = page.locator('[role=dialog][aria-label="Vault & Settings"]');
  await win.getByRole("button", { name: "Sync" }).click();
  const box = win.getByTestId("kestrel-cloud");
  await box.getByLabel("Kestrel Cloud address").fill("my-kestrel.up.railway.app");
  await box.getByLabel("Cloud username").fill("sam@example.com");
  await box.getByLabel("Cloud password").fill("wrong");
  await box.getByRole("button", { name: "Connect and sync" }).click();
  await box.getByText("Wrong username or password.").waitFor();
  await box.getByLabel("Cloud password").fill("right password");
  await box.getByRole("button", { name: "Connect and sync" }).click();
  await box.getByText(/Brought in 4 messages, 1 memory, 3 widgets, 1 recipe, 1 app/).waitFor();
  assert.match(await box.innerText(), /Signed in as sam@example\.com on my-kestrel\.up\.railway\.app/);
  await box.getByRole("button", { name: "Disconnect" }).click();
  await box.getByRole("button", { name: "Connect and sync" }).waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});
