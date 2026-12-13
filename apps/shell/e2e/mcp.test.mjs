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

test("Connections: add an MCP server with a keychain secret, see its tools, remove it", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("connect an mcp");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Settings"]');
  await w.getByText(/Sign-ins and keys stay in your vault/).waitFor();
  // The catalog: sign-in connectors open the service's own sign-in page.
  const cat = w.getByTestId("connector-catalog");
  await cat.getByText("Notion").waitFor();
  await context.route("https://mcp.notion.test/**", (r) => r.fulfill({ body: "sign in" }));
  const popup = context.waitForEvent("page");
  await cat.getByRole("button", { name: "Connect Notion" }).click();
  const signIn = await popup;
  assert.match(signIn.url(), /^https:\/\/mcp\.notion\.test\/authorize/);
  await signIn.close();

  // Custom tools are for developers: they sit under Advanced.
  if (!(await w.getByRole("button", { name: "Add a local server" }).isVisible())) await w.getByText("Advanced: add a custom tool").click();
  await w.getByRole("button", { name: "Add a local server" }).click();
  await w.getByLabel("Server name").fill("github");
  await w.getByLabel("Server command").fill("npx");
  await w.getByLabel("Server arguments").fill("-y\n@modelcontextprotocol/server-github");
  await w.getByLabel("Server environment").fill("GITHUB_TOKEN=ghp_secretvalue123");
  await w.getByRole("button", { name: "Save & connect" }).click();
  await w.getByTestId("mcp-state-github").waitFor();
  assert.match(await w.getByTestId("mcp-state-github").innerText(), /2 tools/);
  const text = await w.innerText();
  assert.match(text, /GITHUB_TOKEN ✓/);
  assert.match(text, /asks first/);
  assert.match(text, /search_issues[\s\S]*create_issue/);
  assert.ok(!text.includes("ghp_secretvalue123"), "the secret never comes back to the UI");

  // A server that can't start shows why, inline.
  // Custom tools are for developers: they sit under Advanced.
  if (!(await w.getByRole("button", { name: "Add a local server" }).isVisible())) await w.getByText("Advanced: add a custom tool").click();
  await w.getByRole("button", { name: "Add a local server" }).click();
  await w.getByLabel("Server name").fill("broken");
  await w.getByLabel("Server command").fill("missing-binary");
  await w.getByRole("button", { name: "Save & connect" }).click();
  await w.getByText(/couldn't start `missing-binary`/).first().waitFor();
  await w.getByRole("button", { name: "Cancel" }).click();

  await w.getByRole("button", { name: "Remove github" }).click();
  await page.waitForFunction(() => !document.querySelector('[data-testid="mcp-state-github"]'));
  assert.deepEqual(errors, []);
  await context.close();
});

test("Calendars: add one by its private link, it shows on Today, and the link never comes back", async () => {
  const { page, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("connect an mcp");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Settings"]');
  const cal = w.getByTestId("calendars");
  await cal.getByRole("button", { name: "Add a calendar" }).click();
  await cal.getByLabel("Calendar name").fill("Studio");
  await cal.getByLabel("Calendar link").fill("https://calendar.example.com/private-abc/basic.html");
  await cal.getByRole("button", { name: "Add" }).click();
  await cal.getByText(/isn't a calendar/).waitFor();
  await cal.getByLabel("Calendar link").fill("webcal://calendar.example.com/private-abc/basic.ics");
  await cal.getByRole("button", { name: "Add" }).click();
  await cal.getByRole("button", { name: "Remove the Studio calendar" }).waitFor();
  assert.equal(await w.getByText(/private-abc/).count(), 0, "the link isn't shown back");
  await page.reload();
  const today = page.getByTestId("calendar-today");
  await today.getByText("Recital day").waitFor();
  await today.getByText("Piano: Ava").waitFor();
  await today.getByText("All day").waitFor();
  assert.deepEqual(errors, []);
});

test("Connections: email sending and Stripe keep their secrets back", async () => {
  const { page, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("connect an mcp");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label="Settings"]');
  const mail = w.getByTestId("email-sending");
  await mail.getByRole("button", { name: "Connect" }).click();
  await mail.getByLabel("Sending address").fill("owner@gmail.com");
  await mail.getByLabel("App password").fill("wrong");
  await mail.getByRole("button", { name: "Save" }).click();
  await mail.getByText(/turned down the sign-in/).waitFor();
  await mail.getByLabel("App password").fill("abcd efgh ijkl mnop");
  await mail.getByRole("button", { name: "Save" }).click();
  await mail.getByText("Sending as owner@gmail.com").waitFor();
  assert.equal(await w.getByText(/abcd efgh/).count(), 0, "the password isn't shown back");

  const card = w.getByTestId("stripe");
  await card.getByRole("button", { name: "Add key" }).click();
  await card.getByLabel("Stripe secret key").fill("pk_test_123456789012");
  await card.getByRole("button", { name: "Save" }).click();
  await card.getByText(/publishable key/).waitFor();
  await card.getByLabel("Stripe secret key").fill("sk_test_51AbcdefghijklmnopQRS7");
  await card.getByRole("button", { name: "Save" }).click();
  await card.getByText("sk_test_…QRS7").waitFor();
  await card.getByText(/test mode/).waitFor();
  assert.equal(await w.getByText(/Abcdefghijklmnop/).count(), 0, "the key isn't shown back");

  // Disconnecting forgets them.
  await card.getByRole("button", { name: "Remove key" }).click();
  await card.getByRole("button", { name: "Add key" }).waitFor();
  await mail.getByRole("button", { name: "Disconnect" }).click();
  await mail.getByRole("button", { name: "Connect" }).waitFor();
  assert.deepEqual(errors, []);
});
