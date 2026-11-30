import { chromium, devices } from "playwright";
const URL0="https://kestrel-runner-production.up.railway.app";
const D="/tmp/claude-0/-home-user-Kestrel/0e27aa48-4a7e-5d17-83f7-b70969a46b8e/scratchpad/review3";
const b=await chromium.launch();
const ctx=await b.newContext({...devices["iPad Pro 11 landscape"],deviceScaleFactor:1,storageState:D+"/state.json"});
const p=await ctx.newPage();
await p.goto(URL0,{waitUntil:"networkidle"}); await p.waitForTimeout(3000);
const card=()=>p.innerText("body").then(s=>s.slice(0,1800));
await p.getByRole("button",{name:/Now/}).first().click();
const t0=Date.now(); let last="";
for(let i=0;i<72;i++){ await p.waitForTimeout(5000); const s=await card(); if(s!==last){console.log(`--- t=${(Date.now()-t0)/1000}s ---\n`+s.slice(0,1200)); last=s;}
  if(i%12==0) await p.screenshot({path:`${D}/shots/now-t${i}.png`});
  if(i>10 && /Needs you|NEEDS YOU|Did|DID/.test(s) && !/Working|working on/i.test(s)) { await p.waitForTimeout(10000); break; } }
await p.screenshot({path:`${D}/shots/now-final.png`});
console.log("=== FINAL ===\n"+await card());
await ctx.storageState({path:D+"/state.json"}); await b.close();
