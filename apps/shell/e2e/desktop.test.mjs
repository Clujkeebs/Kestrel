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

const win = (page, name) => page.locator(`[role=dialog][aria-label*="${name}"]`);

test("boots clean — no preset windows — with menu bar and dock", async () => {
  const { page, context, errors } = await openPage(browser);
  assert.equal(await page.locator("[role=dialog][aria-label]").filter({ hasNot: page.locator("[aria-label=Spotlight]") }).count(), 0);
  assert.ok(await page.locator("nav[aria-label=Dock]").isVisible());
  assert.ok(await page.getByRole("button", { name: /Stop everything/ }).isVisible());
  assert.deepEqual(errors, []);
  await context.close();
});

test("window manager: drag, resize, snap, maximize/restore, minimize/restore", async () => {
  const { page, context, errors } = await openPage(browser);
  await page.locator('nav[aria-label=Dock] button[aria-label="Terminal"]').first().click();
  await page.waitForTimeout(500);
  const t = win(page, "Terminal");
  let b = await t.boundingBox();
  await page.mouse.move(b.x + b.width / 2, b.y + 18);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2 - 150, b.y + 80, { steps: 6 });
  await page.mouse.up();
  const moved = await t.boundingBox();
  assert.ok(Math.abs(moved.x - (b.x - 150)) < 3, "dragged horizontally");

  await page.mouse.move(moved.x + moved.width - 2, moved.y + moved.height - 2);
  await page.mouse.down();
  await page.mouse.move(moved.x + moved.width + 60, moved.y + moved.height + 30, { steps: 5 });
  await page.mouse.up();
  const resized = await t.boundingBox();
  assert.ok(resized.width > moved.width + 50, "corner resize works");

  await page.mouse.move(resized.x + resized.width / 2, resized.y + 18);
  await page.mouse.down();
  await page.mouse.move(2, 400, { steps: 10 });
  await page.mouse.up();
  await page.waitForTimeout(400);
  const snapped = await t.boundingBox();
  assert.ok(snapped.x < 20 && snapped.width < 820, "snapped to left half");

  await page.mouse.dblclick(snapped.x + snapped.width / 2, snapped.y + 18);
  await page.waitForTimeout(400);
  assert.ok((await t.boundingBox()).width > 1500, "maximized");

  await t.locator("button[aria-label=Minimize]").click();
  await page.waitForTimeout(600);
  assert.equal(await t.isVisible(), false, "minimized");
  await page.locator('nav[aria-label=Dock] button[aria-label="Terminal"]').last().click();
  await page.waitForTimeout(500);
  assert.equal(await t.isVisible(), true, "restored from dock");
  assert.deepEqual(errors, []);
  await context.close();
});

test("corner drag snaps a quarter; dock right-click lists windows and quits", async () => {
  const { page, context, errors } = await openPage(browser);
  const vp = page.viewportSize();
  await page.locator('nav[aria-label=Dock] button[aria-label="Terminal"]').first().click();
  await page.waitForTimeout(500);
  const t = win(page, "Terminal");
  const b = await t.boundingBox();
  await page.mouse.move(b.x + b.width / 2, b.y + 18);
  await page.mouse.down();
  await page.mouse.move(vp.width - 2, 40, { steps: 10 });
  await page.mouse.up();
  await page.waitForTimeout(400);
  const q = await t.boundingBox();
  assert.ok(q.x > vp.width / 2 - 20 && q.height < vp.height / 2, "top-right quarter");

  await page.locator('nav[aria-label=Dock] button[aria-label="Terminal"]').first().click({ button: "right" });
  const menu = page.getByRole("menu", { name: "Terminal menu" });
  await menu.waitFor();
  assert.ok(await menu.getByRole("menuitem", { name: /Terminal/ }).first().isVisible(), "lists the open window");
  await menu.getByRole("menuitem", { name: "Quit" }).click();
  await page.waitForTimeout(600);
  assert.equal(await t.count(), 0, "quit closes its windows");

  // Docs' menu sits centred over its tile and offers a new doc and the recent ones.
  const tile = page.locator('nav[aria-label=Dock] button[aria-label="Docs"]').first();
  await tile.click({ button: "right" });
  const docsMenu = page.getByRole("menu", { name: "Docs menu" });
  await docsMenu.waitFor();
  const tb = await tile.boundingBox();
  const mb = await docsMenu.boundingBox();
  assert.ok(Math.abs(mb.x + mb.width / 2 - (tb.x + tb.width / 2)) < 4, "centred over the icon");
  await docsMenu.getByRole("menuitem", { name: /Welcome to Kestrel/ }).waitFor();
  await docsMenu.getByRole("menuitem", { name: "New Doc" }).click();
  await page.locator('[role=dialog][aria-label*="Docs"]').waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});

test("spotlight launches apps and switches realms", async () => {
  const { page, context, errors } = await openPage(browser);
  await page.keyboard.press("Control+k");
  await page.keyboard.type("vault");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(300);
  assert.equal(await win(page, "Settings").count(), 1);
  await page.keyboard.press("Control+k");
  await page.keyboard.type("saas");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(200);
  assert.match(await page.locator("header[aria-label='Menu bar']").innerText(), /SaaS Dev/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("corrupted saved state self-heals instead of crashing", async () => {
  const { page, context, errors } = await openPage(browser, {
    storage: {
      "kestrel.windows": JSON.stringify({ state: { windows: { x: { id: "x", appId: "evil", x: "NaN" }, y: 5 }, zTop: "high", seeded: true }, version: 1 }),
      "kestrel.settings": "{not json",
      "kestrel.realms": JSON.stringify({ state: { realms: "nope", activeSlug: 3 }, version: 1 }),
    },
  });
  assert.ok(await page.locator("nav[aria-label=Dock]").isVisible(), "desktop rendered");
  assert.equal(await page.locator("[role=dialog]").count(), 0, "malformed windows dropped");
  assert.match(await page.locator("header[aria-label='Menu bar']").innerText(), /eBay Resell/, "realms fell back to defaults");
  const real = errors.filter((e) => !/kestrel\.settings|JSON/.test(e));
  assert.deepEqual(real, []);
  await context.close();
});

test("browser preview is honest: vault and streaming say they need the desktop app", async () => {
  const { page, context } = await openPage(browser);
  await page.keyboard.press("Control+,");
  await page.getByRole("button", { name: "AI models" }).click();
  await page.waitForTimeout(200);
  assert.match(await win(page, "Settings").innerText(), /browser preview/i);
  await context.close();
});

test("Software update: check, then download & verify through Rust", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("check for updates");
  await page.keyboard.press("Enter");
  const panel = page.getByTestId("update-panel");
  await panel.getByRole("button", { name: "Check for updates" }).click();
  await panel.getByText("Kestrel v0.2.0 is available").waitFor();
  assert.match(await panel.innerText(), /checked against the release's SHA256SUMS/);
  await panel.getByRole("button", { name: /Download & verify 96 MB/ }).click();
  await panel.getByTestId("update-done").waitFor();
  assert.match(await panel.getByTestId("update-done").innerText(), /Kestrel_0\.2\.0_amd64\.AppImage/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Spotlight finds files, this realm's chats and memory — and opens Files at the hit", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.messages = {
      realm_ebay: [{ id: 1, role: "user", content: "Remind me what the invoice said about shipping", at: Date.now() }],
      realm_saas: [{ id: 2, role: "user", content: "invoice API design for the SaaS", at: Date.now() }],
    };
    db.memory = { realm_ebay: [{ id: 9, kind: "fact", content: "Invoice numbers start at 1000", pinned: false, source: "operator", updatedAt: Date.now() }] };
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("invoice");
  const spot = page.getByRole("dialog", { name: "Spotlight" });
  await spot.getByText("invoice_march.pdf").waitFor();
  const text = await spot.innerText();
  assert.match(text, /FILES[\s\S]*invoice_march\.pdf[\s\S]*CHATS[\s\S]*what the invoice said[\s\S]*MEMORY[\s\S]*Invoice numbers start at 1000/i);
  assert.ok(!text.includes("invoice API design"), "other realms' chats never show up");
  await spot.getByText("invoice_march.pdf").click();
  await page.locator('[role=dialog][aria-label*="Files"]').waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});

test("Boot health check: three failed starts in a row boot into Safe Mode", async () => {
  const { page, context, errors } = await openPage(browser);
  assert.equal(await page.getByRole("status").filter({ hasText: "Safe Mode" }).count(), 0, "a normal boot is not safe mode");
  // Two earlier boots never became healthy; this third one does Safe Mode.
  await page.evaluate(() => localStorage.setItem("kestrel.boot", JSON.stringify({ attempts: 2 })));
  await page.reload();
  const banner = page.getByRole("status").filter({ hasText: "Safe Mode" });
  await banner.waitFor();
  assert.match(await banner.innerText(), /didn't start cleanly 3 times/);
  await banner.getByRole("button", { name: "Leave Safe Mode" }).click();
  await page.waitForTimeout(1300);
  assert.equal(await page.getByRole("status").filter({ hasText: "Safe Mode" }).count(), 0);
  assert.deepEqual(errors, []);
  await context.close();
});

test("First run: the setup guide talks, reads your files, builds your setup, then steps aside", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true, onboarding: true });
  const ob = page.getByTestId("onboarding");
  await ob.waitFor({ timeout: 4000 });
  assert.match(await ob.innerText(), /What do you do, and what do you want off your plate\?/);
  assert.match(await ob.innerText(), /free model · no key needed/, "starts on Kilo's free models, no key");
  assert.equal(await page.locator("[role=dialog][aria-label='Docs'], [role=dialog][aria-label='Terminal']").count(), 0, "no preset windows");
  // Context: a file from this device lands in ~/Context and is mentioned to the guide.
  await ob.locator("input[type=file]").setInputFiles({ name: "prices.txt", mimeType: "text/plain", buffer: Buffer.from("Booster box $140") });
  await ob.getByText("prices.txt").waitFor();
  await ob.getByLabel("Message").fill("I sell trading cards and listing eats my nights.");
  await page.keyboard.press("Enter");
  await ob.getByText("which days do you ship?").waitFor();
  const sent = await page.evaluate(() => Object.values(JSON.parse(sessionStorage.getItem("__fakeRealmDb")).messages).flat().filter((m) => m.role === "user").map((m) => m.content));
  assert.match(sent.at(-1), /A file about me in Context: prices\.txt/);
  await ob.getByLabel("Message").fill("Mon and Fri. Build it.");
  await page.keyboard.press("Enter");
  await ob.getByText("Build desktop widget Ship Days").waitFor();
  // The ready card ends up in view on its own (live check: cut off under the attachment chip).
  await ob.getByTestId("onboarding-home").waitFor();
  await page.waitForTimeout(800);
  const inView = await ob.getByTestId("onboarding-home").evaluate((b) => {
    const s = b.closest(".overflow-y-auto").getBoundingClientRect();
    const r = b.getBoundingClientRect();
    return r.bottom <= s.bottom + 1 && r.top >= s.top - 1;
  });
  assert.ok(inView, "Go to Home is in view without scrolling");
  // One way out once it's ready: the card's button, not a second one in the header.
  await ob.getByTestId("onboarding-home").click();
  await page.waitForTimeout(300);
  assert.equal(await ob.count(), 0, "the guide steps aside");
  // It never comes back on its own.
  await page.reload();
  await page.waitForTimeout(1800);
  assert.equal(await page.getByTestId("onboarding").count(), 0);
  assert.deepEqual(errors, []);
  await context.close();
});

test("iPad and phone: apps open full screen, Home brings back Today", async () => {
  const { devices } = await import("playwright");
  const { page, context, errors } = await openPage(browser, { fakeTauri: true, device: { ...devices["iPad Pro 11 landscape"] } });
  await page.waitForTimeout(1000);
  await page.locator('nav[aria-label=Dock] button[aria-label="Files"]').click();
  const w = page.locator("[role=dialog]").first();
  await w.waitFor();
  await page.waitForTimeout(500);
  const box = await w.boundingBox();
  const vw = page.viewportSize().width;
  assert.ok(box.width >= vw - 24, `full width (${box.width} of ${vw})`);
  await page.locator('nav[aria-label=Dock] button[aria-label="Home"]').click();
  await page.waitForTimeout(500);
  assert.equal(await page.locator("[role=dialog]:visible").count(), 0, "every app out of the way");
  assert.ok(await page.getByTestId("today").isVisible());
  // Rotating to portrait re-fits it.
  await page.locator('nav[aria-label=Dock] button[aria-label="Files"]').click();
  await page.setViewportSize({ width: 834, height: 1194 });
  await page.waitForTimeout(600);
  const b2 = await page.locator("[role=dialog]").first().boundingBox();
  assert.ok(b2.width >= 834 - 24 && b2.width <= 834, `re-fit (${b2.width})`);
  assert.deepEqual(errors, []);
  await context.close();
});

test("iPad: with the chat open, widgets move into Today's list instead of disappearing", async () => {
  const { devices } = await import("playwright");
  const { page, context, errors } = await openPage(browser, { fakeTauri: true, device: { ...devices["iPad Pro 11 landscape"] } });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.widgets = [{ name: "Owed", source: "export default function Owed() { return <div>Owed $305</div>; }", prompt: "", version: 1, updatedAt: Date.now() }];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1500);
  assert.equal(await page.getByTestId("inline-widgets").count(), 0, "beside Today while the chat is closed");
  await page.keyboard.press("Control+Shift+j");
  await page.getByTestId("inline-widgets").waitFor({ timeout: 4000 });
  assert.ok((await page.getByTestId("inline-widgets").locator("[aria-label$=' widget']").count()) > 0);
  // Above the task list, in sight without scrolling.
  const box = await page.getByTestId("inline-widgets").boundingBox();
  assert.ok(box.y < page.viewportSize().height / 2, `widgets near the top (${box.y})`);
  assert.deepEqual(errors, []);
  await context.close();
});

test("a widget reports the words it shows, so an agent can check its own change", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.widgets = [{ name: "Owed", source: "export default function Owed() { return <div>Ava (Lin): $50.00</div>; }", prompt: "", version: 1, updatedAt: Date.now() }];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForFunction(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).widgetText?.Owed, null, { timeout: 8000 });
  const text = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb")).widgetText.Owed);
  assert.match(text, /Ava \(Lin\): \$50\.00/);
  assert.deepEqual(errors, []);
  await context.close();
});
