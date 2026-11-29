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
  await w.getByText(/your API keys are never passed in/).waitFor();

  await w.getByRole("button", { name: "Add a server" }).click();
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
  await w.getByRole("button", { name: "Add a server" }).click();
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
