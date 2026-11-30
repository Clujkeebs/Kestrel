import { chromium, devices } from "playwright";
const URL0="https://kestrel-runner-production.up.railway.app";
const D="/tmp/claude-0/-home-user-Kestrel/0e27aa48-4a7e-5d17-83f7-b70969a46b8e/scratchpad/review3";
const [msg, tag, closeAfter="20"] = process.argv.slice(2);
const b=await chromium.launch();
let ctx=await b.newContext({...devices["iPad Pro 11 landscape"],deviceScaleFactor:1,storageState:D+"/state.json"});
let p=await ctx.newPage();
await p.goto(URL0,{waitUntil:"networkidle"}); await p.waitForTimeout(2500);
if(await p.locator('button[aria-label="Ask Kestrel"]').count()){await p.locator('button[aria-label="Ask Kestrel"]').first().click();await p.waitForTimeout(1200);}
const box=p.locator("textarea:visible").last(); await box.click(); await box.fill(msg); await p.keyboard.press("Enter");
await p.waitForTimeout(+closeAfter*1000);
await p.screenshot({path:`${D}/shots/${tag}-beforeclose.png`});
console.log("=== BEFORE CLOSE ===\n"+(await p.innerText("body")).slice(-2500));
await ctx.storageState({path:D+"/state.json"}); await ctx.close();
await new Promise(r=>setTimeout(r,15000));
ctx=await b.newContext({...devices["iPad Pro 11 landscape"],deviceScaleFactor:1,storageState:D+"/state.json"});
p=await ctx.newPage();
await p.goto(URL0,{waitUntil:"networkidle"}); await p.waitForTimeout(3000);
await p.screenshot({path:`${D}/shots/${tag}-reopen.png`});
console.log("=== REOPEN ===\n"+(await p.innerText("body")).slice(-2500));
let last="",st=0;
for(let i=0;i<120;i++){await p.waitForTimeout(3000);const s=await p.innerText("body"); if(s===last)st++;else st=0; last=s; if(i%20==0) await p.screenshot({path:`${D}/shots/${tag}-r${i}.png`}); if(st>=10)break;}
await p.screenshot({path:`${D}/shots/${tag}-final.png`});
console.log("=== FINAL ===\n"+(await p.innerText("body")).slice(-6000));
await ctx.storageState({path:D+"/state.json"}); await b.close();
