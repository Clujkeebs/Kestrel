import { chromium, devices } from "playwright";
const D = process.env.D, MSG = process.env.MSG, TAG = process.env.TAG, WAIT=+(process.env.WAIT||180);
const b = await chromium.launch();
const ctx = await b.newContext({ ...devices["iPad Pro 11 landscape"], deviceScaleFactor: 1, storageState: D+"/state.json" });
const p = await ctx.newPage();
p.on("console", m => { if (m.type()==="error") console.log("CONSOLE", m.text().slice(0,200)); });
await p.goto("https://kestrel-runner-production.up.railway.app", { waitUntil: "load" });
await p.waitForTimeout(4000);
const box = p.locator("textarea, input[type=text]").last();
if (MSG) {
  await box.click(); await box.fill(MSG);
  await p.keyboard.press("Enter");
  const t0=Date.now(); let last="", stable=0, firstChange=null;
  const base=await p.locator("body").innerText();
  while ((Date.now()-t0)/1000 < WAIT) {
    await p.waitForTimeout(3000);
    const txt = await p.locator("body").innerText();
    if (firstChange===null && txt.length>base.length+MSG.length+20) firstChange=Date.now()-t0;
    if (txt===last) { stable++; if (stable>=(+process.env.STAB||4) && firstChange!==null) break; } else stable=0;
    last=txt;
  }
  console.log("first visible reply ms", firstChange, "total", Date.now()-t0);
}
await p.screenshot({ path: D+`/shots/${TAG}.png` });
const txt = await p.locator("body").innerText();
console.log(txt.slice(-3500));
await ctx.storageState({ path: D+"/state.json" });
await b.close();
