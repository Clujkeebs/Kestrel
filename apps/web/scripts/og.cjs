// Renders public/og.jpg (1200x630) from an HTML composition using the real fonts + screenshot.
// Usage: node scripts/og.cjs   (needs Playwright + Chromium available on the machine; not a project dependency)
const { chromium } = require("playwright");
const fs = require("fs");
const WEB = require("path").join(__dirname, "..");
const out = process.argv[2] || `${WEB}/public/og.jpg`;

function contourPaths(cx, cy, rings, step, seed) {
  const out = [];
  const N = 120;
  for (let k = 0; k < rings; k++) {
    const base = 40 + k * step;
    let d = "";
    for (let i = 0; i <= N; i++) {
      const t = (i / N) * Math.PI * 2;
      const wob =
        1 +
        0.085 * Math.sin(3 * t + k * 0.38 + seed) +
        0.05 * Math.sin(5 * t - k * 0.61 + seed * 2) +
        0.03 * Math.sin(2 * t + 1.3 + k * 0.12) +
        0.018 * Math.sin(9 * t + k * 0.9);
      const r = base * wob;
      d += `${i ? "L" : "M"}${(cx + Math.cos(t) * r * 1.38).toFixed(1)} ${(cy + Math.sin(t) * r).toFixed(1)}`;
    }
    out.push(
      `<path d="${d}Z" stroke="white" stroke-opacity="${k % 5 === 4 ? 0.09 : 0.045}" stroke-width="${k % 5 === 4 ? 1.1 : 0.8}" fill="none"/>`,
    );
  }
  return out.join("");
}

const b64 = (p) => fs.readFileSync(p).toString("base64");
const sans = b64(`${WEB}/src/assets/fonts/KestrelSans-Variable.woff2`);
const mono = b64(`${WEB}/src/assets/fonts/KestrelMono-Variable.woff2`);
const shot = b64(`${WEB}/public/shot-home.webp`);
const glyph = `<svg viewBox="0 0 24 24" width="30" height="30" fill="#FF5500"><path d="M12 3.2 13.15 5.6 12 6.7 10.85 5.6Z"/><path d="M1.4 8.2 12 10.8 22.6 8.2 16.6 12 18 12.3 14.2 13.7 12 21.4 9.8 13.7 6 12.3 7.4 12Z"/></svg>`;

const html = `<!doctype html><html><head><meta charset="utf-8"><style>
@font-face{font-family:KS;src:url(data:font/woff2;base64,${sans}) format("woff2");font-weight:100 900}
@font-face{font-family:KM;src:url(data:font/woff2;base64,${mono}) format("woff2");font-weight:100 800}
*{margin:0;padding:0;box-sizing:border-box}
html,body{width:1200px;height:630px;overflow:hidden;background:#070709}
body{position:relative;font-family:KS;color:#ececef;-webkit-font-smoothing:antialiased;font-feature-settings:"cv02","cv03","cv04","cv11","ss03"}
.bg{position:absolute;inset:0;background:radial-gradient(900px 600px at 10% -10%,rgb(64 68 88/.32),transparent 62%),radial-gradient(800px 460px at 92% 118%,rgb(255 85 0/.30),transparent 66%)}
svg.c{position:absolute;inset:0;-webkit-mask-image:radial-gradient(70% 80% at 72% 30%,#000,transparent)}
.logo{position:absolute;left:72px;top:64px;display:flex;align-items:center;gap:14px;font-size:30px;font-weight:600;letter-spacing:-.03em}
h1{position:absolute;left:68px;top:150px;font-size:86px;line-height:.98;font-weight:600;letter-spacing:-.048em;background:linear-gradient(180deg,#f7f7f9 30%,#a9a9b4 125%);-webkit-background-clip:text;color:transparent;padding-bottom:8px}
h1 i{font-style:normal;color:#ff5500;-webkit-text-fill-color:#ff5500}
p.sub{position:absolute;left:72px;top:356px;width:560px;font-size:24px;line-height:1.45;color:#9a9aa6;letter-spacing:-.01em}
.foot{position:absolute;left:72px;bottom:62px;display:flex;align-items:center;gap:18px;font-family:KM;font-size:18px;color:#ececef}
.pill{display:inline-flex;align-items:center;gap:9px;font-family:KM;font-size:15px;color:#ff5500;background:rgb(255 85 0/.1);border:1px solid rgb(255 85 0/.28);padding:7px 13px;border-radius:999px}
.pill b{width:7px;height:7px;border-radius:50%;background:#ff5500}
.shot{position:absolute;left:690px;top:258px;width:640px;padding:6px;border-radius:16px;background:linear-gradient(180deg,rgb(255 255 255/.16),rgb(255 255 255/.04));box-shadow:0 0 0 1px rgb(0 0 0/.6),0 30px 80px rgb(0 0 0/.8),0 0 120px rgb(255 85 0/.22)}
.shot img{display:block;width:100%;border-radius:11px}
.shot:before{content:"";position:absolute;left:14%;right:14%;top:0;height:1px;background:linear-gradient(90deg,transparent,rgb(255 85 0/.8),transparent)}
.grain{position:absolute;inset:0;opacity:.06;mix-blend-mode:screen;background-image:url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='220' height='220'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='0.92' numOctaves='2' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 0.55 0'/></filter><rect width='100%' height='100%' filter='url(%23n)'/></svg>")}
</style></head><body>
<div class="bg"></div>
<svg class="c" viewBox="0 0 1200 630" width="1200" height="630">${contourPaths(880, 170, 20, 34, 0.7)}${contourPaths(120, 640, 8, 30, 2.1)}</svg>
<div class="logo">${glyph}Kestrel</div>
<h1>Tell it what you do.<br>It builds the rest<i>.</i></h1>
<p class="sub">Your own computer in the browser, with a team of agents that keeps working and asks before it matters.</p>
<div class="foot"><span>Kestrel</span><span class="pill"><b></b>Free to start · any browser</span></div>
<div class="shot"><img src="data:image/webp;base64,${shot}"></div>
<div class="grain"></div>
</body></html>`;

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 });
  await page.setContent(html, { waitUntil: "load" });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(200);
  await page.screenshot({ path: out, type: "jpeg", quality: 88 });
  await browser.close();
  console.log("wrote", out);
})();
