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
  const win = page.locator('[role=dialog][aria-label="Settings"]');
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
  await pane.getByText("Visa 4242", { exact: true }).waitFor();
  await pane.getByText(/^Expires 08\/29 · /).waitFor();
  const text = await pane.innerText();
  assert.ok(!text.includes("hunter2") && !text.includes("4242 4242 4242 4242"), "no secret is ever shown");

  // Shown and copied only on request; then hidden again.
  await pane.getByRole("button", { name: "Show ebay.com password" }).click();
  await pane.getByLabel("Password", { exact: true }).getByText("hunter2-but-longer").waitFor();
  await pane.getByRole("button", { name: "Hide ebay.com password" }).click();
  assert.ok(!(await pane.innerText()).includes("hunter2"));

  // The same weak password on a second site: both marked.
  await pane.getByRole("button", { name: "Add a login" }).click();
  await pane.getByLabel("Website").fill("github.com");
  await pane.getByLabel("Password", { exact: true }).fill("hunter2-but-longer");
  await pane.getByRole("button", { name: "Save" }).click();
  await pane.getByText("Also used on 1 other site").first().waitFor();
  await pane.getByText(/2 used on more than one site/).waitFor();

  // Make one: a strong password straight into the field.
  await pane.getByRole("button", { name: "Add a login" }).click();
  await pane.getByRole("button", { name: /Make one/ }).click();
  assert.match(await pane.getByLabel("Password", { exact: true }).inputValue(), /^Gq7#x{16}$/);
  await pane.getByRole("button", { name: "Cancel" }).click();

  // Import a Chrome export, then find it by search.
  await pane.getByLabel("Password export (CSV)").setInputFiles({
    name: "Chrome Passwords.csv",
    mimeType: "text/csv",
    buffer: Buffer.from("name,url,username,password\nNetflix,https://netflix.com/login,me@example.com,Long-enough-pass-42\n"),
  });
  await pane.getByText(/Imported 1 new login/).waitFor();
  await pane.getByLabel("Search passwords and cards").fill("netf");
  await pane.getByText("me@example.com · netflix.com").waitFor();
  assert.ok(!(await pane.innerText()).includes("ebay.com"), "search hides the rest");
  await pane.getByLabel("Search passwords and cards").fill("");

  // Delete asks once.
  await pane.getByRole("button", { name: "Delete Visa 4242" }).click();
  await pane.getByRole("button", { name: "Really delete Visa 4242" }).click();
  await page.waitForTimeout(200);
  assert.ok(!(await pane.innerText()).includes("4242"));
  assert.deepEqual(errors, []);
  await context.close();
});

test("Browser: after you sign in to a site it asks to save the password, and Save keeps it masked", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("browser");
  await page.keyboard.press("Enter");
  const app = page.getByTestId("browser-app");
  await app.getByLabel("Address").fill("github.com/login");
  await app.getByLabel("Address").press("Enter");
  await app.getByText("The page is open in its own browser window.").waitFor();

  await page.evaluate(() => window.__fakeLogin("https://github.com", "sam@example.com", "Gh-pass-2026!long"));
  const bar = app.getByRole("dialog", { name: "Save password" });
  await bar.getByText(/Save the password for sam@example.com on github.com\?/).waitFor();
  assert.ok(!(await app.innerText()).includes("Gh-pass-2026"), "the password is never on screen");
  await bar.getByRole("button", { name: "Save" }).click();
  await app.getByText("Saved the password for github.com.").waitFor();
  await bar.waitFor({ state: "detached" });

  // Dismissing a second one saves nothing.
  await page.evaluate(() => window.__fakeLogin("https://ebay.com", "sam", "other-pass-123"));
  await bar.getByRole("button", { name: "Not now" }).click();
  await bar.waitFor({ state: "detached" });
  const saved = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb") ?? "{}").wallet ?? null);
  assert.equal(saved.filter((w) => w.kind === "login").length, 1);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Passwords & cards: a login's two-step key shows its current code, never the key", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("vault");
  await page.keyboard.press("Enter");
  const win = page.locator('[role=dialog][aria-label="Settings"]');
  await win.getByRole("button", { name: "Passwords & cards" }).click();
  const pane = win.getByTestId("wallet-pane");
  await pane.getByRole("button", { name: "Add a login" }).click();
  await pane.getByLabel("Website").fill("github.com");
  await pane.getByLabel("Username or email").fill("sam");
  await pane.getByLabel("Password", { exact: true }).fill("Long-and-unique-2026");
  await pane.getByLabel("Two-step key (optional)").fill("JBSW Y3DP EHPK 3PXP JBSW Y3DP");
  await pane.getByRole("button", { name: "Save" }).click();
  await pane.getByLabel("github.com two-step code").getByText("492 039").waitFor();
  assert.ok(!(await pane.innerText()).includes("JBSW"), "the key itself is never shown");

  // Editing keeps the key unless you remove it.
  await pane.getByRole("button", { name: "Edit github.com" }).click();
  await pane.getByLabel("Two-step key (saved; paste a new one to replace it)").waitFor();
  await pane.getByLabel("Remove the saved two-step key").check();
  await pane.getByRole("button", { name: "Save" }).click();
  await pane.getByLabel("github.com two-step code").waitFor({ state: "detached" });
  assert.deepEqual(errors, []);
  await context.close();
});

test("Browser: the start page shows a tile for each site with a saved login, and a tap opens it", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("vault");
  await page.keyboard.press("Enter");
  const win = page.locator('[role=dialog][aria-label="Settings"]');
  await win.getByRole("button", { name: "Passwords & cards" }).click();
  const pane = win.getByTestId("wallet-pane");
  await pane.getByRole("button", { name: "Add a login" }).click();
  await pane.getByLabel("Website").fill("github.com");
  await pane.getByLabel("Username or email").fill("sam");
  await pane.getByLabel("Password", { exact: true }).fill("Long-and-unique-2026");
  await pane.getByRole("button", { name: "Save" }).click();
  await pane.getByRole("button", { name: "Edit github.com" }).waitFor();

  await page.keyboard.press("Control+k");
  await page.keyboard.type("browser");
  await page.keyboard.press("Enter");
  const app = page.getByTestId("browser-app");
  await app.getByText("Your sites").waitFor();
  await app.getByRole("button", { name: /github\.com\s*sam/ }).click();
  await app.getByText("The page is open in its own browser window.").waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});
