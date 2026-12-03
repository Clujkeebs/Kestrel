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

test("My Apps: describe → the agent builds a sandboxed app with saved data that survives a reload", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("my apps");
  await page.keyboard.press("Enter");
  const forgeWin = page.locator('[role=dialog][aria-label="My Apps"]');
  await forgeWin.getByLabel("Describe an app").fill("a tally counter");
  await forgeWin.getByRole("button", { name: "Build it" }).click();

  // The agent's create_app opens the app in its own window, running in the sandbox.
  const appWin = page.locator('[role=dialog][aria-label="Tally"]');
  await appWin.waitFor({ timeout: 8000 });
  const frame = page.frameLocator('iframe[title="Tally app"]');
  await frame.getByTestId("count").waitFor({ timeout: 8000 });
  assert.equal(await frame.getByTestId("count").innerText(), "0");
  await frame.getByRole("button", { name: "Add one" }).click();
  await frame.getByRole("button", { name: "Add one" }).click();
  await page.waitForFunction(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).appData?.Tally?.count === "2");

  // An agent changes the app's data from chat: the open window shows it, no reload.
  await page.evaluate(() => window.__fake.setAppData("Tally", "count", "7"));
  await frame.getByTestId("count").getByText("7").waitFor({ timeout: 4000 });
  await frame.getByRole("button", { name: "Add one" }).click();
  await page.waitForFunction(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).appData?.Tally?.count === "8");

  // The sandbox really is sealed.
  const sealed = await frame.locator("body").evaluate(() => {
    let parentDom = "blocked";
    try {
      void window.parent.document.title;
      parentDom = "reachable";
    } catch {
      /* expected */
    }
    let storage = "blocked";
    try {
      window.localStorage.setItem("x", "1");
      storage = "reachable";
    } catch {
      /* expected */
    }
    return { parentDom, storage, tauri: typeof window.__TAURI_INTERNALS__ };
  });
  assert.deepEqual(sealed, { parentDom: "blocked", storage: "blocked", tauri: "undefined" });

  // Reload: the window is restored and the app's data came back through Rust.
  await page.reload();
  await page.waitForTimeout(1100);
  // A fresh visit opens on Home; the app waits in the Dock.
  await page.getByRole("navigation", { name: "Dock" }).getByRole("button", { name: "Tally", exact: true }).click();
  const again = page.frameLocator('iframe[title="Tally app"]');
  await again.getByTestId("count").waitFor({ timeout: 8000 });
  assert.equal(await again.getByTestId("count").innerText(), "8");

  // Listed in My Apps and Spotlight; remove asks once, then removes app + data.
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("tally");
  await page.waitForTimeout(200);
  assert.match(await page.locator('[role=dialog][aria-label="Spotlight"]').innerText(), /Tally[\s\S]*Count anything · your app/);
  await page.keyboard.press("Escape");
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("my apps");
  await page.keyboard.press("Enter");
  const fw = page.locator('[role=dialog][aria-label="My Apps"]');
  await fw.getByRole("button", { name: "Remove Tally" }).click();
  await fw.getByText("Remove app + its data?").click();
  await fw.getByText("No apps yet. Describe one above.").waitFor();
  assert.match(await page.locator('[role=dialog][aria-label="Tally"]').innerText(), /isn't installed any more/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("OS shortcuts still work while a sandboxed app has keyboard focus", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.apps = [
      {
        name: "Focus",
        title: "Focus",
        blurb: "",
        source: 'export default function F() { return <button autoFocus className="k-btn">Inside</button>; }',
        prompt: "",
        version: 1,
        updatedAt: Date.now(),
      },
    ];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("focus");
  await page.keyboard.press("Enter");
  const frame = page.frameLocator('iframe[title="Focus app"]');
  await frame.getByRole("button", { name: "Inside" }).click({ timeout: 15000 });
  assert.equal(await page.evaluate(() => document.activeElement?.tagName), "IFRAME", "focus is inside the sandbox");
  // Under a loaded test machine the menu bar and Spotlight can take a moment: wait, don't race.
  await page.locator("header[aria-label='Menu bar']").getByText("Focus").first().waitFor({ timeout: 15000 });
  await page.keyboard.press("Control+k");
  await page.getByRole("dialog", { name: "Spotlight" }).waitFor({ timeout: 15000 });
  assert.deepEqual(errors, []);
  await context.close();
});

test("A built app keeps its Dock tile after it closes, with a menu like every other tile", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("my apps");
  await page.keyboard.press("Enter");
  const forgeWin = page.locator('[role=dialog][aria-label="My Apps"]');
  await forgeWin.getByLabel("Describe an app").fill("a tally counter");
  await forgeWin.getByRole("button", { name: "Build it" }).click();
  const appWin = page.locator('[role=dialog][aria-label="Tally"]');
  await appWin.waitFor({ timeout: 8000 });
  const dock = page.getByRole("navigation", { name: "Dock" });
  const tile = dock.getByRole("button", { name: "Tally", exact: true });
  await tile.waitFor();
  // Quit it from its tile's menu: the tile stays, and opens it again.
  await tile.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Quit" }).click();
  await appWin.waitFor({ state: "detached" });
  await tile.click();
  await appWin.waitFor();
  // Home has a menu too.
  // The reopened window can still be animating in when the first right-click lands: give the
  // menu a moment, and right-click once more if it didn't open.
  const home = dock.getByRole("button", { name: "Home", exact: true });
  await home.click({ button: "right" });
  const showHome = page.getByRole("menuitem", { name: "Show Home" });
  if (!(await showHome.waitFor({ timeout: 3000 }).then(() => true, () => false))) {
    await page.keyboard.press("Escape");
    await home.click({ button: "right" });
  }
  await showHome.waitFor();
  await page.keyboard.press("Escape");
  // Taken out of the Dock, it stays out once it's closed.
  await tile.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Quit" }).click();
  await tile.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Remove from Dock" }).click();
  await tile.waitFor({ state: "detached" });
  assert.deepEqual(errors, []);
  await context.close();
});
