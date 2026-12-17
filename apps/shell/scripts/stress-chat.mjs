// Long real conversation against the LIVE server with a throwaway account: records every failure.
import { chromium, devices } from "playwright";
const URL = process.env.KESTREL_URL ?? "https://kestrel-runner-production.up.railway.app";
const USER = `stress-${Date.now()}@example.com`;
const PASS = "stress pass " + Math.random().toString(36).slice(2);
const PROMPTS = (process.env.PROMPTS ?? "").split("|").filter(Boolean).length ? process.env.PROMPTS.split("|") : [
  "What can you do for me?",
  "List what's in my home folder.",
  "Make a note in a file called ideas.md with three ideas for a card shop TikTok.",
  "Read ideas.md back to me.",
  "Remember that I ship on Monday, Wednesday and Friday.",
  "What days do I ship?",
  "Build me a small widget that shows today's date and how many days until Friday.",
  "Change my accent color to green.",
  "Make an app called Price Log where I can add a card name and a price and see the list.",
  "Schedule a routine every day at 9am that reminds me to check eBay offers.",
  "Summarize everything you set up for me today in 3 bullets.",
  "Thanks. One more: what's 17% of $240?",
];
const b = await chromium.launch();
const ctx = await b.newContext({ ...devices["iPad Pro 11 landscape"] });
const p = await ctx.newPage();
const t0 = Date.now();
const out = [];
await p.goto(URL);
await p.getByRole("button", { name: "Create an account" }).click();
await p.fill("#k-user", USER);
await p.fill("#k-pass", PASS);
await p.getByRole("button", { name: "Create account" }).click();
await p.getByTestId("onboarding").waitFor({ timeout: 20000 });
await p.getByTestId("onboarding-done").click();
await p.waitForTimeout(1000);
await p.keyboard.press("Control+j");
const box = p.getByLabel("Message").last();
await box.waitFor();
for (const [i, q] of PROMPTS.entries()) {
  const s = Date.now();
  await box.fill(q);
  await p.getByRole("button", { name: "Send" }).last().click();
  let state = "timeout";
  while (Date.now() - s < 240000) {
    await p.waitForTimeout(1500);
    if (!(await p.getByRole("button", { name: "Stop", exact: true }).count())) { state = "done"; break; }
  }
  const last = await p.evaluate(() => {
    const bubbles = [...document.querySelectorAll("aside, [role=complementary], body")].pop();
    return document.body.innerText.slice(-700);
  });
  const err = await p.locator(".bg-danger\\/10").last().innerText().catch(() => "");
  const errCount = await p.locator(".bg-danger\\/10").count();
  out.push({ i, q, state, secs: Math.round((Date.now() - s) / 1000), errCount, err: err.slice(0, 300) });
  console.log(JSON.stringify(out.at(-1)), "\n   TAIL:", last.replace(/\s+/g, " ").slice(-260));
}
// delete account
await p.evaluate(async (pw) => {
  await fetch("/v1/account/delete", { method: "POST", credentials: "same-origin", headers: { "X-Kestrel": "1", "Content-Type": "application/json" }, body: JSON.stringify({ password: pw }) });
}, PASS).catch(() => {});
console.log("TOTAL", Math.round((Date.now() - t0) / 1000), "s; failures:", out.filter((o) => o.state !== "done" || o.errCount).length);
await b.close();
