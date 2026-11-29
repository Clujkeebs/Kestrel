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
  await today.getByText("Your list is empty.").waitFor();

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
  await today.getByRole("button", { name: "Delete “Latin homework”" }).click();
  await today.getByText(/1 thing on your list\./).waitFor();

  await page.reload();
  const t2 = page.getByTestId("today");
  await t2.getByText("Buy wearhalflight.com").waitFor();
  await t2.getByRole("button", { name: "Mark “Order hoodie samples” not done" }).waitFor();
  assert.equal(await t2.getByText("Latin homework").count(), 0);

  // The ask bar opens the chat.
  await t2.getByRole("button", { name: "Ask Kestrel" }).click();
  await page.getByText("What do you need?").waitFor();
  assert.deepEqual(errors, []);
  await context.close();
});
