import { chromium, devices } from "playwright";
const URL = "https://kestrel-runner-production.up.railway.app", D = process.env.OUT;
const USER = `tour-${Date.now()}@example.com`, PASS = "tour pass " + Math.random().toString(36).slice(2);
const b = await chromium.launch();
const ctx = await b.newContext({ ...devices["iPad Pro 11 landscape"], deviceScaleFactor: 1 });
const p = await ctx.newPage();
const errs = []; p.on("pageerror", (e) => errs.push(e.message));
const shot = (n) => p.screenshot({ path: `${D}/${n}.png` });
const idle = async (ms) => { const t = Date.now(); await p.waitForTimeout(2500); while (Date.now() - t < ms) { if (!(await p.locator(".animate-spin").count())) return; await p.waitForTimeout(1500); } };
await p.goto(URL + "/?start");
await p.fill("#k-user", USER); await p.fill("#k-pass", PASS);
await p.getByRole("button", { name: "Create account" }).click();
const ob = p.getByTestId("onboarding"); await ob.waitFor({ timeout: 20000 });
await ob.getByLabel("Message").fill("I resell Pokemon cards on eBay and Whatnot and I'm a student. I forget ship days and lose track of what I paid for cards. I like dark, clean looks.");
await ob.getByRole("button", { name: "Send" }).click(); await idle(180000); await shot("01-guide-reply");
await ob.getByLabel("Message").fill("Sounds good, build it."); await ob.getByRole("button", { name: "Send" }).click(); await idle(360000); await shot("02-guide-built");
await p.getByTestId("onboarding-done").click(); await p.waitForTimeout(2000); await shot("03-desktop");
for (const [q, n] of [["files", "04-files"], ["docs", "05-docs"], ["meetings", "06-meetings"], ["my apps", "07-myapps"], ["routines", "08-routines"], ["settings", "09-settings"]]) {
  await p.keyboard.press("Escape"); await p.keyboard.press("Control+k"); await p.waitForTimeout(300); await p.keyboard.type(q); await p.waitForTimeout(300); await p.keyboard.press("Enter"); await p.waitForTimeout(1500); await shot(n);
}
await p.keyboard.press("Control+k"); await p.waitForTimeout(500); await shot("10-spotlight"); await p.keyboard.press("Escape");
await p.getByRole("button", { name: "Ask Kestrel" }).click().catch(() => {}); await p.waitForTimeout(800); await shot("11-chat");
// portrait + phone
await p.setViewportSize({ width: 834, height: 1194 }); await p.waitForTimeout(1200); await shot("12-portrait");
await p.setViewportSize({ width: 390, height: 844 }); await p.waitForTimeout(1200); await shot("13-phone");
console.log("errors:", errs);
await p.evaluate(async (pw) => fetch("/v1/account/delete", { method: "POST", credentials: "same-origin", headers: { "X-Kestrel": "1", "Content-Type": "application/json" }, body: JSON.stringify({ password: pw }) }), PASS);
await b.close();
