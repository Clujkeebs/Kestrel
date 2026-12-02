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

test("Files: browse, preview markdown, rename, new folder, trash, ask Kestrel", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("files");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label*="Files"]');
  await w.waitFor();
  const list = w.getByRole("listbox", { name: "Files" });
  assert.match(await list.innerText(), /Documents[\s\S]*notes\.txt/);
  assert.doesNotMatch(await list.innerText(), /\.secret/, "hidden files hidden by default");

  await list.getByText("Documents").dblclick();
  await list.getByText("plan.md").click();
  await page.waitForTimeout(200);
  assert.match(await w.innerText(), /Launch plan/);

  await w.getByRole("button", { name: "Ask Kestrel" }).click();
  await page.waitForTimeout(500);
  assert.match(await page.getByLabel("Message").inputValue(), /Here is plan\.md:[\s\S]*Launch plan/);
  await page.keyboard.press("Escape");

  await list.getByText("plan.md").click();
  await page.keyboard.press("F2");
  const rename = w.getByLabel("New name");
  await rename.fill("launch.md");
  await rename.press("Enter");
  await page.waitForTimeout(200);
  assert.match(await list.innerText(), /launch\.md/);

  await w.getByRole("button", { name: "New folder" }).click();
  await page.waitForTimeout(200);
  await w.getByLabel("New name").press("Enter");
  await page.waitForTimeout(200);
  assert.match(await list.innerText(), /New Folder/);

  await list.getByText("launch.md").click();
  await page.keyboard.press("Delete");
  await page.waitForTimeout(250);
  assert.doesNotMatch(await list.innerText(), /launch\.md/);
  assert.match(await page.locator("[role=status]").first().innerText(), /Moved “launch\.md” to the Trash/);
  await page.locator("[role=status]").first().getByRole("button", { name: "Undo" }).click();
  await page.waitForTimeout(250);
  assert.match(await list.innerText(), /launch\.md/, "Undo puts it back");

  await w.getByRole("button", { name: "Up one folder" }).click();
  await list.getByText("notes.txt").dblclick();
  assert.equal(await page.evaluate(() => window.__fake.opened), "/home/op/notes.txt");
  assert.deepEqual(errors, []);
  await context.close();
});

test("Files: Upload puts files from this device into the folder you're in", async () => {
  const { page, errors } = await openPage(browser, { fakeTauri: true });
  await page.keyboard.press("Control+Shift+k");
  await page.keyboard.type("files");
  await page.keyboard.press("Enter");
  const w = page.locator('[role=dialog][aria-label*="Files"]');
  await w.waitFor();
  const list = w.getByRole("listbox", { name: "Files" });
  await list.getByText("Documents").dblclick();
  await page.waitForTimeout(200);
  await w.getByTestId("files-upload").setInputFiles([
    { name: "About me.md", mimeType: "text/markdown", buffer: Buffer.from("I run Clay & Co.") },
    { name: "Ideas.md", mimeType: "text/markdown", buffer: Buffer.from("A wholesale page.") },
  ]);
  await list.getByText("Ideas.md").waitFor();
  assert.match(await list.innerText(), /About me\.md/);
  // Still in Documents: the files landed in the folder that's open.
  assert.match(await list.innerText(), /plan\.md/);
  assert.deepEqual(errors, []);
});

test("Files in the browser preview explains it needs the desktop app", async () => {
  const { page, context } = await openPage(browser);
  await page.keyboard.press("Control+k");
  await page.keyboard.type("files");
  await page.keyboard.press("Enter");
  await page.locator('[role=dialog][aria-label*="Files"]').getByText(/runs in the desktop app/).waitFor();
  await context.close();
});
