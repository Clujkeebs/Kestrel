import { devices } from "playwright";
const W = new URL("../e2e/harness.mjs", import.meta.url).href;
const { launch, openPage, startServer } = await import(W);
const OUT = process.argv[2] || "/tmp/claude-0/-home-user-Kestrel/0e27aa48-4a7e-5d17-83f7-b70969a46b8e/scratchpad/shots";
const which = process.argv[3] || "all";
const day = (n) => { const d = new Date(); d.setDate(d.getDate() + n); const p = (x) => String(x).padStart(2, "0"); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`; };
const server = await startServer();
const browser = await launch();
const device = { ...devices["iPad Pro 11 landscape"], deviceScaleFactor: 1 };
const cardSource = `import { Tracker } from "@kestrel/app-kit";
export default function App() { return <Tracker storageKey="cards" title="Card Inventory" fields={[{ key: "name", label: "Card" }, { key: "paid", label: "Paid", type: "money" }, { key: "price", label: "List price", type: "money" }, { key: "status", label: "Status", type: "select", options: ["Listed", "Sold"] }]} totals={[{ label: "Inventory value", sum: "price", where: { status: "Listed" } }, { label: "Sold", count: true, where: { status: "Sold" } }]} />; }`;
const rows = [
  { id: "a1", name: "Charizard ex 199", paid: 120, price: 210, status: "Listed", createdAt: Date.now() - 3600e3 },
  { id: "a2", name: "Mew ex 232", paid: 40, price: 85, status: "Sold", createdAt: Date.now() - 7200e3 },
  { id: "a3", name: "Pikachu VMAX", paid: 22, price: 48, status: "Listed", createdAt: Date.now() - 86400e3 },
];
async function seed(page, { apps = true, tasks = true, calendar = true, initiative = true } = {}) {
  await page.evaluate(({ apps, tasks, calendar, initiative, cardSource, rows, d0, d1, dm1 }) => {
    const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
    if (apps) {
      db.apps = [
        { name: "card-inventory", title: "Card Inventory", blurb: "Cards you hold and sold", source: cardSource, prompt: "", version: 2, updatedAt: Date.now() - 2 * 3600e3 },
        { name: "orders", title: "Orders", blurb: "eBay orders to ship", source: cardSource.replace('"cards"', '"orders"'), prompt: "", version: 1, updatedAt: Date.now() - 26 * 3600e3 },
      ];
      db.appData = {
        "card-inventory": { cards: JSON.stringify(rows), __totals: JSON.stringify({ "Inventory value": "$258.00", Sold: "1" }) },
        orders: { orders: JSON.stringify(rows.slice(0, 2)), __totals: JSON.stringify({ "To ship": "2", "Owed": "$85.00" }) },
      };
    }
    if (tasks) db.tasks = [
      { id: "t1", realmId: "realm_ebay", title: "Ship Mew ex to Dana", notes: "", due: d0, source: "agent", createdAt: Date.now(), doneAt: null },
      { id: "t2", realmId: "realm_ebay", title: "Relist Pikachu VMAX at $45", notes: "", due: d1, source: "you", createdAt: Date.now(), doneAt: null },
      { id: "t3", realmId: "realm_ebay", title: "Order top loaders", notes: "", due: dm1, source: "you", createdAt: Date.now(), doneAt: null },
    ];
    if (calendar) db.calendars = [{ name: "Work", addedAt: Date.now(), url: "https://x.test/a.ics" }];
    if (initiative) db.initiative = { enabled: true, entries: [{ id: 1, at: Date.now() - 3600e3, realmId: "realm_ebay", status: "ok", done: ["Drafted the Mew ex shipping note — Kestrel/Drafts/mew.md", "Priced 3 new cards from sold listings"], needs: ["Pick a price for Charizard ex: $195 or $210"], report: "" }] };
    sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  }, { apps, tasks, calendar, initiative, cardSource, rows, d0: day(0), d1: day(1), dm1: day(-1) });
  await page.reload();
  await page.waitForTimeout(1800);
}
try {
  if (which === "all" || which === "home") {
    const { page, context, errors } = await openPage(browser, { fakeTauri: true, device });
    await seed(page);
    await page.screenshot({ path: `${OUT}/home.png` });
    await page.evaluate(() => document.querySelector('[aria-label="Apps and today"]')?.scrollTo(0, 9999));
    await page.waitForTimeout(300);
    await page.screenshot({ path: `${OUT}/home-aside.png` });
    console.log("errors", errors);
    await context.close();
  }
  if (which === "all" || which === "portrait") {
    const { page, context } = await openPage(browser, { fakeTauri: true, device: { ...devices["iPad Pro 11"], deviceScaleFactor: 1 } });
    await seed(page);
    await page.screenshot({ path: `${OUT}/home-portrait.png` });
    await context.close();
  }
  if (which === "all" || which === "fresh") {
    const { page, context } = await openPage(browser, { fakeTauri: true, device });
    await seed(page, { tasks: false, calendar: false, initiative: false });
    await page.screenshot({ path: `${OUT}/home-fresh.png` });
    await context.close();
  }
  if (which === "all" || which === "empty") {
    const { page, context } = await openPage(browser, { fakeTauri: true, device });
    await page.screenshot({ path: `${OUT}/home-empty.png` });
    await context.close();
  }
  if (which === "all" || which === "onboarding") {
    const { page, context, errors } = await openPage(browser, { fakeTauri: true, device, onboarding: true });
    const zapier =
      "https://mcp.zapier.com/authorize?response_type=code&client_id=kestrel_os_9f2&redirect_uri=https%3A%2F%2Fkestrel.sh%2Foauth%2Fcallback&code_challenge=Ab_cD-ef_12&state=s_8f_2c_a1";
    await page.evaluate((zapier) => {
      const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb"));
      const at = Date.now() - 600e3;
      const msgs = [
        { role: "user", content: "I resell Pokémon cards on eBay and lose track of what I paid and what sold." },
        {
          role: "assistant",
          content:
            "Here's the setup I'll build:\n\n1. **Card Inventory** app: what you paid, list price, status\n2. Profit widget on Home\n3. Friday routine: a weekly recap of what sold\n4. Connect Zapier so new eBay orders land in Card Inventory\n\nBuild it?",
        },
        { role: "user", content: "Yes, build it." },
        {
          role: "assistant",
          content: `Built Card Inventory, the Profit widget and your Friday recap.\n\nZapier needs you to sign in before eBay orders can flow in: [Connect Zapier](${zapier})`,
          tools: [
            { name: "create_app", summary: "Built Card Inventory", status: "done" },
            { name: "create_widget", summary: "Added the Profit widget", status: "done" },
            { name: "schedule_routine", summary: "Friday recap at 9:00 AM", status: "done" },
          ],
        },
      ];
      for (const r of db.realms) db.messages[r.id] = msgs.map((m, i) => ({ id: ++db.seq, at: at + i * 1000, provider: null, model: null, status: "done", error: null, usage: null, ...m }));
      sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
    }, zapier);
    await page.reload();
    await page.waitForTimeout(1800);
    await page.screenshot({ path: `${OUT}/onboarding.png` });
    console.log("errors", errors);
    await context.close();
  }
} finally {
  await browser.close();
  server.kill();
}
