import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { launch, openPage, startServer, dockOpen } from "./harness.mjs";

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

test("desktop Terminal is a real PTY session: keystrokes in, shell output out, sized to the window", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await dockOpen(page, "Terminal");
  const term = page.locator('[role=dialog][aria-label*="Terminal"]');
  await term.locator(".xterm").click();
  await page.keyboard.type("echo kestrel-works");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(300);
  const text = await term.locator(".xterm-rows").innerText();
  assert.match(text, /fake-shell\$ echo kestrel-works/);
  assert.match(text, /^kestrel-works$/m);
  const size = await page.evaluate(() => window.__fake.ptySize);
  assert.ok(size && size.cols > 40 && size.rows > 10, `pty resized to window: ${JSON.stringify(size)}`);
  assert.deepEqual(errors, []);
  await context.close();
});

test("browser preview keeps the built-in Kestrel shell", async () => {
  const { page, context, errors } = await openPage(browser);
  await dockOpen(page, "Terminal");
  assert.equal(await page.getByLabel("Terminal input").count(), 1);
  assert.deepEqual(errors, []);
  await context.close();
});
