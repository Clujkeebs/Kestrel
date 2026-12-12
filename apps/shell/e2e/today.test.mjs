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
  const order = await today.locator("h2").allInnerTexts();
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
  // Runs start folded with their counts; one tap opens one.
  await card.getByText(/2 done · 1 need you/).click();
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
