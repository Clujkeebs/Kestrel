// Real-world check against the LIVE server with a throwaway account (deleted at the end).
import { chromium, devices } from "playwright";
import { writeFileSync } from "node:fs";
const URL = process.env.KESTREL_URL ?? "https://kestrel-runner-production.up.railway.app";
const USER = `live-check-${Date.now()}@example.com`;
let PASS = "live check pass " + Math.random().toString(36).slice(2);
const shot = (p, n) => p.screenshot({ path: `/tmp/kestrel-live-live-${n}.png` });
const log = (...a) => console.log(new Date().toISOString().slice(11, 19), ...a);
writeFileSync(
  "/tmp/kestrel-live-prices.txt",
  "Sam's Cards price list\nPokemon singles $2-$40\nSealed booster boxes $140\nSell on eBay and Whatnot, ship Mon/Wed/Fri\n",
);

// A stale server passes every step while testing old code (Railway once followed the wrong branch for
// a day): refuse to run unless the server was built from the commit we expect.
if (process.env.KESTREL_EXPECT_COMMIT) {
  const info = await (await fetch(URL.replace(/\/$/, "") + "/v1/server")).json();
  if (!String(info.commit || "").startsWith(process.env.KESTREL_EXPECT_COMMIT)) {
    console.log("FAIL stale server: running " + (info.commit || "an unknown commit") + ", expected " + process.env.KESTREL_EXPECT_COMMIT);
    process.exit(1);
  }
  log("PASS server runs " + process.env.KESTREL_EXPECT_COMMIT);
}
const b = await chromium.launch();
const ctx = await b.newContext({ ...devices["iPad Pro 11 landscape"] });
const p = await ctx.newPage();
const errs = [];
p.on("pageerror", (e) => errs.push("pageerror: " + e.message));
p.on("console", (m) => m.type() === "error" && errs.push("console: " + m.text().slice(0, 160)));
// Which request failed, so a "Failed to load resource" line can be traced (path only, no query).
p.on("response", (r) => {
  if (r.status() >= 400) errs.push(`http ${r.status()} ${r.request().method()} ${r.url().replace(/^https?:\/\/[^/]+/, "").split("?")[0]}`);
});
const results = {};
let RECOVERY = "";
const step = async (name, fn) => {
  try {
    await fn();
    results[name] = "PASS";
    log("PASS", name);
  } catch (e) {
    results[name] =
      "FAIL: " +
      String(e.message || e)
        .split("\n")[0]
        .slice(0, 200);
    log("FAIL", name, results[name]);
    await shot(p, "fail-" + name.replace(/\W+/g, "_"));
  }
};

await step("sign up", async () => {
  await p.goto(URL);
  // A brand-new server (a local run) opens straight on the create form.
  const create = p.getByRole("button", { name: "Create an account" });
  await Promise.race([create.waitFor({ timeout: 15000 }), p.locator("#k-user").waitFor({ timeout: 15000 })]);
  if (await create.isVisible()) await create.click();
  await p.fill("#k-user", USER);
  await p.fill("#k-pass", PASS);
  await p.getByRole("button", { name: "Create account" }).click();
  // The recovery code comes first (the only way back in without email).
  const rc = p.getByTestId("recovery-code");
  await rc.waitFor({ timeout: 20000 });
  RECOVERY = /[A-Z0-9]{5}-[A-Z0-9]{5}-[A-Z0-9]{5}-[A-Z0-9]{5}/.exec(await rc.innerText())?.[0] ?? "";
  if (!RECOVERY) throw new Error("no recovery code shown");
  await p.getByRole("button", { name: "I saved it" }).click();
  await p.getByTestId("onboarding").waitFor({ timeout: 20000 });
});
const ob = p.getByTestId("onboarding");
const idle = async (ms) => {
  const t = Date.now();
  await p.waitForTimeout(3000);
  // Done means no spinner for 8 s straight: an agent pauses briefly between steps.
  let quietSince = 0;
  while (Date.now() - t < ms) {
    if (await ob.locator(".animate-spin").count()) quietSince = 0;
    else if (!quietSince) quietSince = Date.now();
    else if (Date.now() - quietSince >= 8000) return;
    await p.waitForTimeout(1000);
  }
  throw new Error("still working after " + ms / 1000 + "s");
};
await step("upload a file", async () => {
  await ob.locator("input[type=file]").setInputFiles("/tmp/kestrel-live-prices.txt");
  await ob.getByText("prices.txt").waitFor({ timeout: 20000 });
  if (await ob.locator(".bg-danger\\/15").count()) throw new Error(await ob.locator(".bg-danger\\/15").innerText());
});
await step("guide replies (real free model)", async () => {
  await ob
    .getByLabel("Message")
    .fill(
      "I sell Pokemon cards on eBay and Whatnot. Pricing and listing eats my nights. I want inventory tracked and a reminder on ship days. Dark look, green accent.",
    );
  await ob.getByRole("button", { name: "Send" }).click();
  await idle(180000);
  const t = await ob.innerText();
  if (/error|didn't work|couldn't/i.test(t.slice(-400)) && !/\?/.test(t.slice(-400))) throw new Error(t.slice(-300));
  await shot(p, "1-guide");
});
await step("guide builds the setup", async () => {
  await ob.getByLabel("Message").fill("Build it.");
  await ob.getByRole("button", { name: "Send" }).click();
  await idle(360000);
  const done = await ob.locator("text=/Build desktop widget|Change the look|Build app|Schedule routine/").count();
  await shot(p, "2-built");
  if (done < 2) throw new Error(`only ${done} things built: ` + (await ob.innerText()).slice(-500));
});
await step("server really has what the guide said", async () => {
  const got = await p.evaluate(async () => {
    const ipc = async (cmd, args = {}) => {
      const r = await fetch("/v1/ipc/" + cmd, {
        method: "POST",
        credentials: "same-origin",
        headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
        body: JSON.stringify(args),
      });
      return (await r.json()).ok;
    };
    const realms = await ipc("realm_list");
    const rid = realms?.[0]?.id;
    return {
      widgets: ((await ipc("widget_list")) ?? []).map((w) => w.name),
      apps: ((await ipc("forge_list")) ?? []).map((a) => a.title),
      team: ((await ipc("team_list")) ?? []).map((a) => a.name),
      rules: ((await ipc("rules_list")) ?? []).map((r) => r.title),
      routines: ((await ipc("routine_list")) ?? []).map((r) => r.name ?? r.title ?? "routine"),
      memory: ((await ipc("memory_list", { realmId: rid })) ?? []).length,
      look: JSON.stringify(await ipc("appearance_get")).slice(0, 160),
    };
  });
  console.log("SERVER STATE:", JSON.stringify(got));
  const n = got.widgets.length + got.apps.length + got.team.length + got.rules.length + got.routines.length;
  if (n < 2) throw new Error("server has almost nothing: " + JSON.stringify(got));
});
await step("desktop shows what it built", async () => {
  // Once the setup is ready, the card's "Go to Home" is the one way out.
  await ob.getByTestId("onboarding-home").or(ob.getByTestId("onboarding-done")).first().click();
  await p.waitForTimeout(4000);
  await shot(p, "3-desktop");
  const frames = await p.locator("iframe").count();
  if (frames < 1) throw new Error("no widget frames on the desktop");
});
await step("side chat works after setup", async () => {
  await p.keyboard.press("Control+Shift+j");
  await p.waitForTimeout(600);
  const d = p.locator("aside[aria-label='AI Drawer']");
  await d.getByLabel("Message").fill("Reply with exactly: kestrel-ok");
  await p.keyboard.press("Enter");
  await d.getByText("kestrel-ok").first().waitFor({ timeout: 120000 });
  await p.keyboard.press("Control+Shift+j");
});
await step("browser: a real page loads on the server", async () => {
  await p.keyboard.press("Control+k");
  await p.keyboard.type("browser");
  await p.keyboard.press("Enter");
  const win = p.locator('[role=dialog][aria-label="Browser"]');
  await win.getByLabel("Address").fill("example.com");
  await win.getByLabel("Address").press("Enter");
  const img = win.locator('img[alt^="Live page: https://example.com"]');
  await img.waitFor({ state: "visible", timeout: 60000 });
  await p.waitForFunction((el) => el && el.naturalWidth > 0, await img.elementHandle(), { timeout: 30000 });
  await shot(p, "6-browser");
});
await step("live control: the agent reads the open page", async () => {
  await p.keyboard.press("Control+Shift+j");
  await p.waitForTimeout(600);
  const d = p.locator("aside[aria-label='AI Drawer']");
  await d.getByLabel("Message").fill("Look at the page open in my Browser and tell me its main heading, word for word.");
  await p.keyboard.press("Enter");
  // innerText: only what's on screen (a hidden copy of the page text matched first before).
  await p.waitForFunction(
    () => /Example Domain/.test(document.querySelector("aside[aria-label='AI Drawer']")?.innerText ?? ""),
    null,
    { timeout: 240000 },
  );
  await shot(p, "7-live-control");
  await p.keyboard.press("Control+Shift+j");
  await p.keyboard.press("Escape");
});
await step("passwords & cards", async () => {
  await p.keyboard.press("Control+k");
  await p.keyboard.type("vault");
  await p.keyboard.press("Enter");
  const win = p.locator('[role=dialog][aria-label="Settings"]');
  await win.getByRole("button", { name: "Passwords & cards" }).click();
  const pane = win.getByTestId("wallet-pane");
  await pane.getByRole("button", { name: "Add a card" }).click();
  await pane.getByLabel("Card number").fill("4242 4242 4242 4242");
  await pane.getByLabel("Expires").fill("08/29");
  await pane.getByLabel("CVC").fill("123");
  await pane.getByRole("button", { name: "Save" }).click();
  await pane.getByText("Visa 4242", { exact: true }).waitFor({ timeout: 15000 });
  await shot(p, "4-wallet");
  await win.getByRole("button", { name: "Account" }).click();
  await win.getByTestId("plans").waitFor({ timeout: 15000 });
  await shot(p, "5-account");
});
await step("breach check finds a known-leaked saved password", async () => {
  // A login whose password is in every breach list; only a 5-character hash prefix leaves the server.
  const status = await p.evaluate(async () => {
    const res = await fetch("/v1/ipc/wallet_save_login", {
      method: "POST",
      credentials: "same-origin",
      headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
      body: JSON.stringify({
        id: null,
        label: "Old forum",
        site: "https://example.com",
        username: "me",
        password: "password123",
        totp: null,
      }),
    });
    window.dispatchEvent(new Event("kestrel:security-changed"));
    return { status: res.status, id: (await res.json()).ok?.id };
  });
  if (status.status !== 200 || !status.id) throw new Error("save login: HTTP " + status.status);
  const check = p.getByTestId("breach-check");
  await check.getByRole("button", { name: "Check now" }).click();
  await check.getByText(/1 saved password is in a known breach/).waitFor({ timeout: 20000 });
  // Passwords & cards marks that login.
  const win = p.locator('[role=dialog][aria-label="Settings"]');
  await win.getByRole("button", { name: "Passwords & cards" }).click();
  await win.getByTestId("wallet-pane").getByText("In a data breach").waitFor({ timeout: 10000 });
  await win.getByRole("button", { name: "Account", exact: true }).click();
  // Remove it again so the rest of the checkup reads as before.
  await p.evaluate(async (id) => {
    await fetch("/v1/ipc/wallet_delete", {
      method: "POST",
      credentials: "same-origin",
      headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
      body: JSON.stringify({ id }),
    });
    window.dispatchEvent(new Event("kestrel:security-changed"));
  }, status.id);
});
await step("gallery: starters listed and one installs", async () => {
  const win = p.locator('[role=dialog][aria-label="Settings"]');
  await win.getByRole("button", { name: "Gallery" }).click();
  const g = win.getByTestId("gallery-pane");
  await g.getByText("Student OS").waitFor({ timeout: 15000 });
  await g.getByRole("button", { name: "Add Student OS" }).click();
  await g.getByText(/Added Student OS/).waitFor({ timeout: 20000 });
  const realms = await p.evaluate(async () =>
    (
      await (
        await fetch("/v1/ipc/realm_list", {
          method: "POST",
          credentials: "same-origin",
          headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
          body: "{}",
        })
      ).json()
    ).ok.map((r) => r.name),
  );
  if (!realms.includes("School")) throw new Error("no School space: " + realms.join(", "));
});
await step("works on its own: switch, schedule and server status", async () => {
  const st = await p.evaluate(async () => {
    const r = await fetch("/v1/ipc/initiative_status", {
      method: "POST",
      credentials: "same-origin",
      headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
      body: "{}",
    });
    return (await r.json()).ok;
  });
  if (!st || st.enabled !== true) throw new Error("initiative not on: " + JSON.stringify(st));
  const card = p.getByTestId("initiative");
  if (!(await card.count())) {
    await p
      .getByRole("button", { name: "Home" })
      .first()
      .click()
      .catch(() => {});
  }
  await card.getByTestId("initiative-status").waitFor({ timeout: 10000 });
  const text = await card.innerText();
  if (!/On its own/i.test(text) || !/every few hours|Working on your goals/.test(text)) throw new Error("card: " + text.slice(0, 200));
});
await step("realtime events stay connected", async () => {
  const ok = await p.evaluate(async () => {
    const r = await fetch("/v1/events", { credentials: "same-origin" });
    const reader = r.body.getReader();
    const { value } = await reader.read();
    reader.cancel();
    return r.status === 200 && new TextDecoder().decode(value).includes("retry");
  });
  if (!ok) throw new Error("event stream didn't open");
});
await step("passkey: add one, sign out, sign back in with it", async () => {
  // Chromium's virtual authenticator stands in for Face ID / Touch ID.
  const cdp = await ctx.newCDPSession(p);
  await cdp.send("WebAuthn.enable");
  await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "internal",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  try {
    await p.keyboard.press("Escape");
    await p.keyboard.press("Control+k");
    await p.keyboard.type("vault");
    await p.keyboard.press("Enter");
    const win = p.locator('[role=dialog][aria-label="Settings"]');
    await win.getByRole("button", { name: "Account", exact: true }).click();
    const card = win.getByTestId("passkeys");
    await card.getByRole("button", { name: "Add a passkey…" }).click();
    await card.getByLabel("Your Kestrel password").fill(PASS);
    await card.getByRole("button", { name: "Add" }).click();
    await card.getByText("Passkey added").waitFor({ timeout: 15000 });
    await win.getByTestId("security-checkup").getByText(/^(\d) of \1 done$/).waitFor({ timeout: 15000 });
    await p.evaluate(() => fetch("/v1/logout", { method: "POST", credentials: "same-origin", headers: { "X-Kestrel": "1" } }));
    await p.goto(URL);
    await p.getByRole("button", { name: "Sign in with a passkey" }).click();
    await p.getByTestId("server-signin").waitFor({ state: "detached", timeout: 15000 });
    const me = await p.evaluate(async () => (await fetch("/v1/me", { headers: { "X-Kestrel": "1" } })).status);
    if (me !== 200) throw new Error("not signed in after the passkey: " + me);
  } finally {
    // Whatever happened, the later steps need a session.
    await p.evaluate(
      async ([user, pass]) => {
        if ((await fetch("/v1/me", { headers: { "X-Kestrel": "1" } })).status === 200) return;
        await fetch("/v1/login", {
          method: "POST",
          credentials: "same-origin",
          headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
          body: JSON.stringify({ username: user, password: pass }),
        });
      },
      [USER, PASS],
    );
    await cdp.detach().catch(() => {});
  }
});
await step("download all my data", async () => {
  const r = await p.evaluate(async () => {
    const res = await fetch("/v1/account/export", { method: "POST", credentials: "same-origin", headers: { "X-Kestrel": "1" } });
    const b = await res.arrayBuffer();
    // A zip starts with "PK".
    return { status: res.status, size: b.byteLength, zip: new Uint8Array(b.slice(0, 2)).join(",") === "80,75" };
  });
  if (r.status !== 200 || !r.zip || r.size < 200) throw new Error(JSON.stringify(r));
});
await step("forgot password: the recovery code sets a new one", async () => {
  const next = PASS + " reset";
  const r = await p.evaluate(
    async ([user, code, pass]) => {
      const res = await fetch("/v1/recover", {
        method: "POST",
        credentials: "same-origin",
        headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
        body: JSON.stringify({ username: user, code, password: pass }),
      });
      return res.status;
    },
    [USER, RECOVERY, next],
  );
  if (r !== 200) throw new Error("status " + r);
  PASS = next;
});
await step("delete the test account", async () => {
  const r = await p.evaluate(async (pass) => {
    const res = await fetch("/v1/account/delete", {
      method: "POST",
      credentials: "same-origin",
      headers: { "X-Kestrel": "1", "Content-Type": "application/json" },
      body: JSON.stringify({ password: pass }),
    });
    return res.status;
  }, PASS);
  if (r !== 200) throw new Error("status " + r);
});
console.log(JSON.stringify(results, null, 1));
console.log("browser errors:", errs.slice(0, 20));
await b.close();
