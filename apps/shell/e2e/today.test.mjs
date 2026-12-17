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

const day = (n) => {
  const d = new Date();
  d.setDate(d.getDate() + n);
  const p = (x) => String(x).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
};

test("Today: add tasks with and without dates, tick one off, delete one — it all survives a reload", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  const today = page.getByTestId("today");
  await today.getByText("Nothing on your to-do list.").waitFor();

  const add = async (title, due) => {
    await today.getByLabel("New task").fill(title);
    if (due) await today.getByLabel("Due date").fill(due);
    await today.getByRole("button", { name: "Add", exact: true }).click();
    await today.getByText(title).waitFor();
  };
  await add("Buy wearhalflight.com");
  await add("Order hoodie samples", day(0));
  await add("Latin homework", day(-2));

  // Grouped: overdue first (with how late), then today, then undated.
  // (The task groups only: "Your apps" sits beside the list on a wide Home.)
  const order = await today.locator("h2").filter({ hasNotText: /your apps|on your calendar/i }).allInnerTexts();
  assert.deepEqual(order.map((h) => h.replace(/[\s\d]+$/, "")), ["OVERDUE", "TODAY", "LATER"]);
  await today.getByText("2 days late").waitFor();
  await today.getByText(/3 things on your list, 1 overdue/).waitFor();

  await today.getByRole("button", { name: "Done: Order hoodie samples" }).click();
  await today.getByText(/2 things on your list/).waitFor();
  // Delete has Undo: the same task comes back.
  await today.getByRole("button", { name: "Delete “Latin homework”" }).click();
  await today.getByText(/1 thing on your list\./).waitFor();
  await page.getByRole("button", { name: "Undo" }).last().click();
  await today.getByText("Latin homework").waitFor();
  await today.getByRole("button", { name: "Delete “Latin homework”" }).click();
  await today.getByText(/1 thing on your list\./).waitFor();
  // Click a title to edit it.
  await today.getByText("Buy wearhalflight.com").click();
  await today.getByLabel("Task title").fill("Buy halflight.com");
  await page.keyboard.press("Enter");
  await today.getByText("Buy halflight.com").waitFor();

  await page.reload();
  const t2 = page.getByTestId("today");
  await t2.getByText("Buy halflight.com").waitFor();
  await t2.getByRole("button", { name: "Mark “Order hoodie samples” not done" }).waitFor();
  assert.equal(await t2.getByText("Latin homework").count(), 0);

  // The ask bar opens the chat.
  await t2.getByRole("button", { name: "Ask Kestrel" }).click();
  await page.getByText("What do you need?").waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});

test("Today: Kestrel works on its own — a run's Done for you and Needs you show up, and it can be turned off", async () => {
  const { page, errors } = await openPage(browser, { fakeTauri: true });
  const card = page.getByTestId("initiative");
  await card.getByTestId("initiative-status").getByText(/every few hours on the free model · next at/).waitFor();
  await card.getByRole("button", { name: /Now/ }).click();
  // Beside the list on a wide Home the newest run reads open, as a feed: what needs you first.
  await card.getByText(/2 done · 1 need you/).waitFor();
  await card.getByText("Drafted the launch post").waitFor();
  await card.getByText("Kestrel/Drafts/launch.md").waitFor();
  assert.equal(await card.getByRole("button", { name: "Open" }).count(), 2, "files it wrote or compared open from Today (done and needs-you items)");
  await card.getByTestId("initiative-needs").getByText("Pick the hoodie blank").waitFor();
  // "Do it" hands the item to the chat, where approvals work.
  await card.getByTestId("initiative-needs").getByRole("button", { name: "Do it" }).click();
  await page.getByText(/You raised this while working on your own: "Pick the hoodie blank/).waitFor();
  await page.keyboard.press("Escape");
  // Handed to the chat, it leaves Today instead of asking again for something already done.
  await card.getByTestId("initiative-needs").waitFor({ state: "detached" });
  await card.getByText(/^2 done$/).waitFor();
  await card.getByRole("switch", { name: "Kestrel works on its own" }).click();
  await card.getByText(/^Off\. Turn it on/).waitFor();
  assert.equal(await card.getByRole("button", { name: /Now/ }).count(), 0);
  assert.deepEqual(errors, []);
});

test("Spotlight finds your to-dos and offers to ask Kestrel when nothing matches", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  const today = page.getByTestId("today");
  await today.getByLabel("New task").fill("List the Charizard holo");
  await today.getByLabel("Due date").fill(day(1));
  await today.getByRole("button", { name: "Add", exact: true }).click();
  await today.getByText("List the Charizard holo").waitFor();
  await page.keyboard.press("Control+k");
  const spot = page.getByRole("dialog", { name: "Spotlight" });
  await spot.getByRole("textbox").fill("charizard");
  await spot.getByText("List the Charizard holo").waitFor();
  assert.match(await spot.innerText(), /To-do · due tomorrow/);
  // Words inside a doc find it, with the line they're on.
  await spot.getByRole("textbox").fill("runs your day");
  await spot.getByText("Welcome to Kestrel").waitFor();
  assert.match(await spot.innerText(), /computer that runs your day/);
  await spot.getByRole("textbox").fill("zzqx nothing");
  await spot.getByRole("button", { name: "Ask Kestrel" }).waitFor();
  assert.doesNotMatch(await spot.innerText(), /mutate/i);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Home: each built app is a card with its own numbers, and opens with one tap", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  const rows = [
    { id: "a1", name: "Charizard ex", price: 210, status: "Listed", createdAt: Date.now() - 3600e3 },
    { id: "a2", name: "Mew ex", price: 85, status: "Sold", createdAt: Date.now() - 7200e3 },
  ];
  await page.evaluate((rows) => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    const source =
      'export default () => <Tracker storageKey="cards" itemName="card" title="Card Inventory" fields={[]} totals={[{ label: "Inventory value", sum: "price" }, { label: "Sold", count: true }]} />;';
    db.apps = [
      { name: "card-inventory", title: "Card Inventory", blurb: "", source, prompt: "", version: 1, updatedAt: Date.now() - 86400e3 },
      { name: "empty-app", title: "Client List", blurb: "", source: 'export default () => <Tracker storageKey="clients" />;', prompt: "", version: 1, updatedAt: Date.now() },
    ];
    // kestrel-core sends each app's own totals with its data (`__totals`, sorted by name).
    db.appData = { "card-inventory": { cards: JSON.stringify(rows), __totals: JSON.stringify({ "Inventory value": "$295.00", Sold: "1" }) } };
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  }, rows);
  await page.reload();
  const apps = page.getByTestId("built-for-you");
  const card = apps.getByRole("button", { name: "Open Card Inventory" });
  await card.getByText("$295.00").waitFor();
  const text = await card.innerText();
  assert.match(text, /2 cards · updated 1h ago/);
  // The app's own order: Inventory value before Sold.
  assert.ok(text.indexOf("Inventory value") < text.indexOf("Sold"), text);
  // An app with nothing saved says so, with no made-up numbers.
  const empty = apps.getByRole("button", { name: "Open Client List" });
  assert.match(await empty.innerText(), /Nothing saved yet/);
  assert.doesNotMatch(await empty.innerText(), /\$/);
  // Nothing on the list but an app: the first-look hint is gone.
  assert.equal(await page.getByText(/remind me to call the bank Friday/).count(), 0);
  // An agent adds a card: the card's numbers follow without a reload.
  await page.evaluate((rows) => {
    window.__fake.setAppData("card-inventory", "__totals", JSON.stringify({ "Inventory value": "$335.00", Sold: "1" }));
    window.__fake.setAppData("card-inventory", "cards", JSON.stringify([...rows, { id: "a3", name: "Pikachu", price: 40, createdAt: Date.now() }]));
  }, rows);
  await card.getByText("$335.00").waitFor();
  await card.getByText(/3 cards · updated just now/).waitFor();
  await card.click();
  await page.locator('[role=dialog][aria-label="Card Inventory"]').waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});

test("Setup: a build waiting on a sign-in reads as progress, with the sign-in as one button", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true, onboarding: true });
  const zapier =
    "https://mcp.zapier.com/authorize?response_type=code&client_id=kestrel_os_9f2&redirect_uri=https%3A%2F%2Fkestrel.sh%2Foauth%2Fcallback&state=s_8f_2c";
  await page.evaluate((zapier) => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    const msgs = [
      { role: "assistant", content: "1. **Card Inventory** app\n2. Profit widget on Home\n3. Friday routine: weekly recap\n4. Connect Zapier for eBay orders\n\nBuild it?" },
      { role: "user", content: "Yes, build it." },
      {
        role: "assistant",
        content: `Built them. Zapier needs you to sign in: [Connect Zapier](${zapier})`,
        tools: ["create_app", "create_widget", "schedule_routine"].map((name) => ({ name, summary: name, status: "done" })),
      },
    ];
    for (const r of db.realms) db.messages[r.id] = msgs.map((m) => ({ id: ++db.seq, at: Date.now(), provider: null, model: null, status: "done", error: null, usage: null, ...m }));
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  }, zapier);
  await page.reload();
  const setup = page.getByTestId("onboarding");
  const card = setup.getByTestId("onboarding-paused");
  await card.getByText("3 of 4 done — Zapier needs you to sign in").waitFor();
  assert.match(await card.innerText(), /Connect Zapier for eBay orders/);
  assert.doesNotMatch(await card.innerText(), /stopped partway/);
  assert.equal(await card.getByRole("link", { name: "Sign in to Zapier" }).getAttribute("href"), zapier);
  // The chat's own link is one button too: none of the address shows as text.
  const reply = await setup.innerText();
  assert.doesNotMatch(reply, /client_id|redirect_uri|%2F/);
  assert.equal(await setup.getByTestId("sign-in-link").getAttribute("href"), zapier);
  assert.deepEqual(errors, []);
  await context.close();
});

test("Home: files you touched lately sit under the list, one tap from where they are", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  const recent = page.getByRole("region", { name: "Pick up where you left off" });
  await recent.getByRole("button", { name: /notes\.txt/ }).click();
  await page.locator('[role=dialog][aria-label*="Files"]').getByText("notes.txt").first().waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});
