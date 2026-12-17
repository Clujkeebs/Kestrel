// Shared e2e harness: serves the production build and launches Chromium.
import { spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const shellDir = fileURLToPath(new URL("..", import.meta.url));
const PORT = 4319;
export const URL_ROOT = `http://localhost:${PORT}`;

export async function startServer() {
  // Own process group so stop() takes down vite and anything it spawned.
  const child = spawn(process.execPath, ["node_modules/vite/bin/vite.js", "preview", "--port", String(PORT), "--strictPort"], {
    cwd: shellDir,
    stdio: "ignore",
    detached: true,
  });
  const proc = {
    kill() {
      try {
        process.kill(-child.pid, "SIGTERM");
      } catch {
        /* already gone */
      }
    },
  };
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(URL_ROOT);
      if (r.ok) return proc;
    } catch {
      /* not up yet */
    }
    await sleep(250);
  }
  proc.kill();
  throw new Error("vite preview did not start");
}

/**
 * Opens a fresh page. `fakeTauri` installs a faithful stand-in for Tauri's IPC
 * bridge (invoke + event plugin) so the real UI code paths run end to end.
 */
export async function openPage(browser, { fakeTauri = false, storage = null, onboarding = false, device = null } = {}) {
  // `device`: a Playwright device descriptor (an iPad or phone, with touch) instead of a desktop.
  const context = await browser.newContext(device ?? { viewport: { width: 1600, height: 1000 } });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error") errors.push(m.text());
  });
  if (storage) {
    await page.addInitScript((entries) => {
      for (const [k, v] of Object.entries(entries)) localStorage.setItem(k, v);
    }, storage);
  }
  // Most tests start from a set-up machine; the onboarding test opts in to first-run.
  if (!onboarding)
    await page.addInitScript(() => {
      if (window.top !== window) return;
      try {
        localStorage.setItem("kestrel.onboarded", "1");
      } catch {
        /* no storage */
      }
    });
  if (fakeTauri) await page.addInitScript(installFakeTauri);
  await page.goto(URL_ROOT);
  await page.waitForTimeout(1100); // boot veil
  return { page, context, errors };
}

export const launch = () => chromium.launch();

/** Runs in the page. Mirrors the IPC contract in packages/protocols. */
function installFakeTauri() {
  // Only the top-level shell gets the fake; sandboxed widget frames must see a plain browser.
  if (window.top !== window) return;
  const callbacks = new Map();
  const listeners = new Map(); // event -> Set(callbackId)
  let nextId = 1;
  const keys = { anthropic: "sk-a…9a2f" };
  const streams = new Map(); // requestId -> timer
  const log = [];
  // A tiny stand-in for kestrel-core's SQLite realm DB, persisted per tab so reloads keep it.
  const db = JSON.parse(sessionStorage.getItem("__fakeRealmDb") || "null") || {
    realms: [
      { id: "realm_ebay", name: "eBay Resell", slug: "ebay-resell", systemRules: "resell rules", defaultBrainModel: "claude-sonnet-5-5", defaultHandsModel: "claude-haiku-5-5", accentColor: "#FF5500", autonomy: "ask_risky" },
      { id: "realm_saas", name: "SaaS Dev", slug: "saas-dev", systemRules: "dev rules", defaultBrainModel: "claude-opus-5-5", defaultHandsModel: "claude-haiku-5-5", accentColor: "#7FE7FF", autonomy: "ask_risky" },
      { id: "realm_personal", name: "Personal", slug: "personal", systemRules: "be brief", defaultBrainModel: "claude-sonnet-5-5", defaultHandsModel: "local:ollama", accentColor: "#E9E4D8", autonomy: "ask_risky" },
    ],
    messages: {},
    seq: 0,
  };
  const save = () => sessionStorage.setItem("__fakeRealmDb", JSON.stringify(db));
  save();
  const addMsg = (realmId, m) => {
    (db.messages[realmId] ||= []).push({ id: ++db.seq, at: Date.now(), provider: null, model: null, status: "done", error: null, usage: null, ...m });
    save();
  };
  const LOOK_PRESETS = {
    obsidian: { wall: "#070709", surface: "#121216", raised: "#18181d", ink: "#ececef", mute: "#9a9aa6", faint: "#5d5d69" },
    graphite: { wall: "#0e0f11", surface: "#17191c", raised: "#1e2125", ink: "#e9ebee", mute: "#9aa1aa", faint: "#5f666f" },
    midnight: { wall: "#060a12", surface: "#0e1522", raised: "#141d2d", ink: "#e6ecf5", mute: "#93a1b8", faint: "#56647b" },
    forest: { wall: "#060b08", surface: "#0f1712", raised: "#152019", ink: "#e5efe8", mute: "#93a89a", faint: "#56695c" },
    ember: { wall: "#0c0807", surface: "#171110", raised: "#1f1715", ink: "#f1e9e6", mute: "#ab9a94", faint: "#6b5a55" },
    slate: { wall: "#0b0c10", surface: "#15171d", raised: "#1c1f27", ink: "#e8e9ef", mute: "#9a9daa", faint: "#5d606d" },
    paper: { wall: "#ece6dc", surface: "#faf7f1", raised: "#f2ede4", ink: "#1c1a17", mute: "#5f5a52", faint: "#6e685f" },
    daylight: { wall: "#e4e6ea", surface: "#ffffff", raised: "#f3f4f6", ink: "#16181c", mute: "#5a5f69", faint: "#6a707a" },
  };
  const LOOK_DEFAULT = {
    palette: "obsidian",
    colors: { ...LOOK_PRESETS.obsidian },
    accent: "#FF5500",
    font: "kestrel",
    fontScale: 1,
    radius: 12,
    density: "comfortable",
    glass: 0.8,
    wallpaper: "contours",
    chat: "drawer",
    dock: "bottom",
  };
  const ptyLine = new Map();
  const fs = {
    "/home/op": { dir: true },
    "/home/op/Documents": { dir: true },
    "/home/op/Documents/plan.md": { text: "# Launch plan\n\n- ship it" },
    "/home/op/notes.txt": { text: "buy more jackets" },
    "/home/op/.secret": { text: "hidden" },
  };
  let ptyNext = 0;
  const emit = (event, payload) => {
    for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
  };
  const status = () =>
    ["anthropic", "openai", "google", "xai", "ollama"].map((p) => ({
      provider: p,
      hasKey: p === "ollama" || !!keys[p],
      masked: keys[p] ?? null,
      endpoint: p === "ollama" ? "http://localhost:11434" : null,
      error: null,
    }));
  const pendingApprovals = new Map();
  const finish = (requestId, extra) => {
    clearInterval(streams.get(requestId));
    streams.delete(requestId);
    emit("kestrel:token", { requestId, delta: "", done: true, ...extra });
  };
  const handlers = {
    kestrel_boot_info: () => ({ coreVersion: "0.0.1", os: "linux", arch: "x86_64", family: "unix", bootedAtMs: Date.now(), uptimeMs: 1000 }),
    vault_status: status,
    vault_set_key: ({ providerId, apiKey }) => {
      if (!apiKey || apiKey.length < 8) throw "That doesn't look like a key (unexpected length).";
      keys[providerId] = apiKey.slice(0, 4) + "…" + apiKey.slice(-4);
      return { ok: true, masked: keys[providerId] };
    },
    vault_delete_key: ({ providerId }) => void delete keys[providerId],
    gateway_list_models: ({ providerId }) => (providerId === "anthropic" ? ["claude-opus-5-5", "claude-haiku-5-5"] : ["model-a"]),
    // Fake home folder: { path: { dir: bool, text?: string } }
    files_places: () => [{ name: "Home", path: "/home/op" }, { name: "Documents", path: "/home/op/Documents" }],
    files_list: ({ path }) => {
      const dir = !path ? "/home/op" : path.startsWith("/") ? path : "/home/op/" + path;
      if (!fs[dir]?.dir) throw "Not found: " + dir;
      const entries = Object.keys(fs)
        .filter((p) => p !== dir && p.slice(0, p.lastIndexOf("/")) === dir)
        .map((p) => {
          const name = p.slice(p.lastIndexOf("/") + 1);
          return { name, path: p, isDir: !!fs[p].dir, size: fs[p].text?.length ?? 0, modifiedMs: Date.now() - 60000, hidden: name.startsWith(".") };
        })
        .sort((a, b) => Number(b.isDir) - Number(a.isDir) || a.name.localeCompare(b.name));
      return { path: dir, parent: dir === "/home/op" ? null : dir.slice(0, dir.lastIndexOf("/")), entries, truncated: false };
    },
    files_preview: ({ path }) => ({ path, size: fs[path].text.length, text: fs[path].text, reason: null }),
    files_upload: ({ folder, name, dataBase64 }) => {
      db.uploads = [...(db.uploads ?? []), { folder, name, size: atob(dataBase64).length }];
      save();
      // Like kestrel-core: the file lands in the folder (created if needed) and can be listed and read.
      const dir = `/home/op/${folder}`;
      fs[dir] ??= { dir: true };
      fs[`${dir}/${name}`] = { text: new TextDecoder().decode(Uint8Array.from(atob(dataBase64), (c) => c.charCodeAt(0))) };
      return `${dir}/${name}`;
    },
    // Passwords & cards — mirrors kestrel-core::wallet: the UI only ever gets masked entries.
    wallet_list: () =>
      (db.wallet ?? []).map(({ secret, ...e }) => {
        if (e.kind !== "login") return e;
        const pw = secret.password;
        const strength = pw.length < 10 || /^(password|qwerty|123)/i.test(pw) ? "weak" : pw.length >= 16 ? "strong" : "fair";
        const reused = (db.wallet ?? []).filter((x) => x.id !== e.id && x.kind === "login" && x.secret.password === pw).length;
        return { ...e, strength, reused };
      }),
    wallet_reveal: ({ id }) => {
      const e = (db.wallet ?? []).find((x) => x.id === id);
      if (!e || e.kind !== "login") throw "That item is gone.";
      return e.secret.password;
    },
    // Mirrors kestrel-core::wallet::wallet_code: a code and how long it lasts, never the key.
    wallet_code: ({ id }) => {
      const e = (db.wallet ?? []).find((x) => x.id === id);
      if (!e?.secret?.totp) throw "This login has no two-step key saved.";
      return { code: "492039", secondsLeft: 30 - (Math.floor(Date.now() / 1000) % 30) };
    },
    wallet_generate: ({ length }) => "Gq7#" + "x".repeat(Math.max(12, length ?? 20) - 4),
    wallet_import: ({ csv }) => {
      const [head, ...rows] = csv.trim().split("\n").map((l) => l.split(","));
      const col = (n) => head.findIndex((h) => n.includes(h.trim().toLowerCase()));
      const [u, n, p, s] = [col(["username", "login_username"]), col(["name", "title"]), col(["password", "login_password"]), col(["url", "login_uri"])];
      if (p < 0 || s < 0) throw "That doesn't look like a password export.";
      let added = 0;
      for (const r of rows) {
        if (!r[p] || !r[s]) continue;
        const origin = "https://" + r[s].replace(/^https?:\/\//, "").split("/")[0];
        db.wallet = [...(db.wallet ?? []), { id: "w_" + ++db.seq, kind: "login", label: r[n] || origin.slice(8), site: origin, username: r[u], updatedAt: Date.now(), secret: { password: r[p] } }];
        added++;
      }
      save();
      return { added, updated: 0, skipped: rows.length - added };
    },
    wallet_save_login: ({ id, label, site, username, password, totp }) => {
      if (!site.trim()) throw "Add the website this login is for.";
      if (!id && !password) throw "Add the password.";
      if (totp && !/^(otpauth:\/\/totp\/.*secret=)?[A-Z2-7 ]{16,}/i.test(totp)) throw "That isn't a two-step key.";
      const origin = "https://" + site.replace(/^https?:\/\//, "").split("/")[0];
      const old = (db.wallet ?? []).find((x) => x.id === id)?.secret ?? {};
      const key = totp == null ? old.totp : totp || undefined;
      const e = { id: id ?? "w_" + ++db.seq, kind: "login", label: label || origin.slice(8), site: origin, username, updatedAt: Date.now(), secret: { password: password || old.password, totp: key }, ...(key ? { totp: true } : {}) };
      db.wallet = [...(db.wallet ?? []).filter((x) => x.id !== e.id), e];
      save();
      const { secret, ...pub } = e;
      return pub;
    },
    wallet_save_card: ({ id, label, number, exp, cvc }) => {
      const n = number.replace(/\D/g, "");
      if (n.length < 12) throw "That card number doesn't check out — look at it again.";
      const e = { id: id ?? "w_" + ++db.seq, kind: "card", label: label || "Visa " + n.slice(-4), brand: "Visa", last4: n.slice(-4), exp, updatedAt: Date.now(), secret: { n, cvc } };
      db.wallet = [...(db.wallet ?? []).filter((x) => x.id !== e.id), e];
      save();
      const { secret, ...pub } = e;
      return pub;
    },
    wallet_delete: ({ id }) => {
      const before = (db.wallet ?? []).length;
      db.wallet = (db.wallet ?? []).filter((x) => x.id !== id);
      save();
      return db.wallet.length < before;
    },
    wallet_for_page: () => [],
    // "Save password?" — mirrors kestrel-core::wallet::login_offer: the UI gets site + username only.
    wallet_login_offer: () => (db.loginOffer ? { site: db.loginOffer.site, username: db.loginOffer.username, state: "new" } : null),
    wallet_answer_login_offer: ({ save: keep }) => {
      const o = db.loginOffer;
      if (!o) throw "That sign-in is no longer waiting to be saved.";
      db.loginOffer = null;
      if (!keep) return "Not saved.";
      const host = o.site.replace(/^https?:\/\/(www\.)?/, "");
      db.wallet = [...(db.wallet ?? []), { id: "w_" + ++db.seq, kind: "login", label: host, site: o.site, username: o.username, updatedAt: Date.now(), secret: { password: o.password } }];
      save();
      return `Saved the password for ${host}.`;
    },
    wallet_fill: () => {
      throw "Open the site in the Browser first, then fill.";
    },
    cloud_status: () => db.cloud ?? { connected: false },
    cloud_connect: ({ url, username, password }) => {
      if (password !== "right password") throw "Wrong username or password.";
      db.cloud = { connected: true, url: "https://" + url.replace(/^https?:\/\//, ""), username };
      save();
      return { merged: { realms: 0, messages: 4, memory: 1, widgets: 3, recipes: 1, apps: 1, routines: 2, deleted: 0, rejected: [] }, peers: [], problems: [], wrote: "x", at: Date.now() };
    },
    cloud_sync_now: () => ({ merged: { realms: 0, messages: 0, memory: 0, widgets: 0, recipes: 0, apps: 0, routines: 0, deleted: 0, rejected: [] }, peers: [], problems: [], wrote: "x", at: Date.now() }),
    cloud_disconnect: () => {
      delete db.cloud;
      save();
    },
    files_mkdir: ({ parent, name }) => {
      fs[parent + "/" + name] = { dir: true };
      return parent + "/" + name;
    },
    files_rename: ({ path, newName }) => {
      const to = path.slice(0, path.lastIndexOf("/") + 1) + newName;
      if (fs[to]) throw "Something with that name already exists.";
      for (const k of Object.keys(fs)) if (k === path || k.startsWith(path + "/")) { fs[to + k.slice(path.length)] = fs[k]; delete fs[k]; }
      return to;
    },
    files_trash: ({ path }) => {
      if (path === "/home/op") throw "That's a system folder — it can't be moved to the Trash.";
      const gone = {};
      for (const k of Object.keys(fs)) if (k === path || k.startsWith(path + "/")) { gone[k] = fs[k]; delete fs[k]; }
      (window.__fake.trash ||= []).push({ path, gone });
    },
    files_untrash: ({ path }) => {
      if (fs[path]) throw `Something named “${path.split("/").pop()}” is already there.`;
      const list = window.__fake.trash || [];
      const i = list.map((t) => t.path).lastIndexOf(path);
      if (i < 0) throw "It's no longer in the Trash.";
      Object.assign(fs, list.splice(i, 1)[0].gone);
    },
    files_open: ({ path }) => void (window.__fake.opened = path),
    memory_list: ({ realmId }) => (db.memory?.[realmId] ?? []).slice().sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt),
    memory_add: ({ realmId, kind, content }) => {
      db.memory ||= {};
      const m = { id: ++db.seq, kind, content, pinned: false, source: "operator", updatedAt: Date.now() };
      (db.memory[realmId] ||= []).push(m);
      save();
      return m;
    },
    memory_forget: ({ realmId, id }) => {
      db.memory[realmId] = (db.memory[realmId] ?? []).filter((m) => m.id !== id);
      save();
      return true;
    },
    memory_pin: ({ realmId, id, pinned }) => {
      const m = (db.memory[realmId] ?? []).find((x) => x.id === id);
      if (m) m.pinned = pinned;
      save();
      return !!m;
    },
    ghost_status: () => ({ browser: "/usr/bin/google-chrome", active: 0 }),
    ghost_recipes: ({ realmId }) => (db.recipes ?? []).filter((r) => r.realmId === realmId),
    ghost_recipe_delete: ({ realmId, name }) => {
      db.recipes = (db.recipes ?? []).filter((r) => !(r.realmId === realmId && r.name === name));
      save();
      return true;
    },
    ghost_run: ({ realmId, name, inputs }) =>
      new Promise((resolve) => {
        const id = "gt_" + ++db.seq;
        const frame = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
        const ev = (o) => emit("kestrel:ghost", { id, realmId, label: name, status: "running", step: 0, total: 2, url: null, title: null, frame: null, detail: null, ...o });
        ev({});
        setTimeout(() => ev({ step: 1, url: "https://www.ebay.com/sch/i.html?_nkw=" + encodeURIComponent(inputs.query || ""), title: "eBay sold", frame }), 120);
        setTimeout(() => {
          ev({ status: "done", step: 2 });
          resolve({ data: { prices: ["$45.00", "$52.50"], query: inputs.query }, url: "https://www.ebay.com", title: "eBay sold" });
        }, 400);
      }),
    ghost_browse: ({ url }) => ({ title: "Example", text: "Example Domain", url }),
    ghost_stop: () => true,
    ghost_window_open: ({ realmId, url, record }) => {
      const steps = [{ action: "goto", url }];
      const ev = (status) =>
        emit("kestrel:ghost", { id: "rec_" + realmId, realmId, label: record ? "Recording" : "Sign-in window", status, step: steps.length, total: 0, url: null, title: null, frame: null, detail: JSON.stringify(steps) });
      window.__fakeRec = { steps, ev };
      window.__fakeLogin = (site, username, password) => {
        db.loginOffer = { site, username, password };
        emit("kestrel:ghost", { id: "login_" + realmId, realmId, label: "Save password", status: "offer", step: 0, total: 0, url: site, title: username, frame: null, detail: null });
      };
      ev("running");
      if (record) {
        setTimeout(() => {
          steps.push({ action: "type", selector: "#q", text: "blue jacket" }, { action: "press", key: "Enter" });
          ev("running");
        }, 100);
        setTimeout(() => {
          steps.push({ action: "extract", name: "field_1", selector: "li.price", all: true });
          ev("running");
        }, 200);
      }
    },
    ghost_window_close: () => {
      const r = window.__fakeRec;
      r.ev("done");
      return r.steps;
    },
    ghost_recipe_save: ({ realmId, name, description, inputs, steps }) => {
      if (!/^[a-z][a-z0-9_]{1,39}$/.test(name)) throw "Recipe names are snake_case, 2–40 characters (e.g. ebay_sold_prices).";
      const r = { id: ++db.seq, realmId, name, description, domain: "www.ebay.com", inputSchema: { type: "object", properties: Object.fromEntries(inputs.map((i) => [i, { type: "string" }])) }, steps, version: 1, updatedAt: Date.now(), risk: "high" };
      db.recipes = (db.recipes ?? []).filter((x) => x.name !== name).concat(r);
      save();
      return r;
    },
    // `.seed` — mirrors kestrel-core::seed (scrub on export; validate, rename, ask_risky on import).
    seed_export: ({ name, author, accent }) => {
      const report = { secrets: 0, emails: 0, phones: 0, typedValues: 0 };
      const scrub = (t) => t.replace(/[\w.+-]+@[\w-]+\.[\w.]+/g, () => (report.emails++, "[redacted email]"));
      const seed = {
        schema_version: "1.0", name, author, theme: { accent },
        realms: db.realms.map((r) => ({ name: r.name, slug: r.slug, system_rules: scrub(r.systemRules) })),
        widgets: db.widgets ?? [],
        ghost_tab_recipes: (db.recipes ?? []).map((r) => ({ ...r, steps: r.steps.map((s) => (s.action === "type" && !s.text.startsWith("{{") ? (report.typedValues++, { ...s, text: "{{input_" + report.typedValues + "}}" }) : s)) })),
        secrets_stripped: true,
      };
      db.lastSeed = seed;
      save();
      return { path: "/home/you/Downloads/" + name.replace(/[^A-Za-z0-9]+/g, "-") + ".seed", report, realms: seed.realms.length, widgets: seed.widgets.length, recipes: seed.ghost_tab_recipes.length };
    },
    seed_preview: ({ raw }) => {
      let seed;
      try {
        seed = JSON.parse(raw);
      } catch (e) {
        throw "That isn't a valid .seed file: " + e.message;
      }
      if (!String(seed.schema_version || "").startsWith("1.")) throw "Unsupported seed version " + seed.schema_version + ".";
      const skipped = [];
      const widgets = (seed.widgets ?? []).filter((w) => (/\bfetch\s*\(/.test(w.source) ? (skipped.push("widget " + w.name + ": network access is not allowed"), false) : true)).map((w) => w.name);
      const recipes = (seed.ghost_tab_recipes ?? []).filter((r) => (r.steps.some((s) => s.url && /\/\/(localhost|127\.|10\.|192\.168\.)/.test(s.url)) ? (skipped.push("recipe " + r.name + ": private address"), false) : true)).map((r) => r.name);
      return { apps: (seed.apps ?? []).map((a) => a.title), name: seed.name, author: seed.author ?? "", description: seed.description ?? "", accent: /^#[0-9a-f]{6}$/i.test(seed.theme?.accent ?? "") ? seed.theme.accent.toUpperCase() : null, realms: (seed.realms ?? []).map((r) => r.name), widgets, recipes, skipped };
    },
    seed_import: ({ raw }) => {
      const plan = handlers.seed_preview({ raw });
      const seed = JSON.parse(raw);
      const added = [];
      for (const r of seed.realms ?? []) {
        // Like kestrel-core: a space you already have takes the seed's things; your rules stay.
        if (db.realms.some((x) => x.name.toLowerCase() === r.name.toLowerCase())) continue;
        const name = r.name;
        const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/-+$/, "");
        db.realms.push({ id: "realm_" + slug, name, slug, systemRules: r.system_rules, defaultBrainModel: "claude-sonnet-5-5", defaultHandsModel: "claude-haiku-5-5", accentColor: "#FF5500", autonomy: "ask_risky" });
        added.push(name);
      }
      save();
      return { ...plan, realms: added, apps: [] };
    },
    // Encrypted folder sync — mirrors kestrel-core::sync (passphrase only ever reported as hasPassphrase).
    sync_status: () => ({ deviceId: "dev_fake01", deviceName: "This laptop", folder: db.syncFolder ?? null, lastSyncAt: db.lastSyncAt ?? null, peers: db.syncPeers ?? [], hasPassphrase: !!db.syncPass }),
    sync_set_folder: ({ folder }) => {
      if (folder && !folder.startsWith("/home/you")) throw "That path is outside your home folder.";
      db.syncFolder = folder;
      save();
    },
    sync_set_passphrase: ({ passphrase }) => {
      if (passphrase.trim().length < 12) throw "Use a sync passphrase of at least 12 characters — four random words works well.";
      db.syncPass = true;
      save();
    },
    sync_forget_passphrase: () => {
      db.syncPass = false;
      save();
    },
    sync_now: () => {
      if (!db.syncFolder) throw "Choose a sync folder first.";
      if (!db.syncPass) throw "Set a sync passphrase first.";
      const peer = { deviceId: "dev_desk02", deviceName: "Studio desktop", exportedAt: Date.now() - 5000 };
      const merged = { realms: 0, messages: 0, memory: 0, widgets: 0, recipes: 0, apps: 0, deleted: 0, rejected: [] };
      if (!db.realms.some((r) => r.id === "realm_garden")) {
        db.realms.push({ id: "realm_garden", name: "Garden", slug: "garden", systemRules: "plants", defaultBrainModel: "claude-sonnet-5-5", defaultHandsModel: "claude-haiku-5-5", accentColor: "#33AA55", autonomy: "ask_risky" });
        merged.realms = 1;
        merged.messages = 4;
      }
      db.lastSyncAt = Date.now();
      db.syncPeers = [peer];
      save();
      const out = { merged, peers: [peer], problems: [], wrote: db.syncFolder + "/dev_fake01.kestrel-sync", at: db.lastSyncAt };
      emit("kestrel:sync", out);
      return out;
    },
    // Semantic recall — mirrors kestrel-core::embed (opt-in; vectors stored beside memories).
    memory_semantic_status: ({ realmId }) => {
      const mems = db.memory?.[realmId] ?? [];
      const p = db.embed ?? "off";
      return { provider: p, model: p === "off" ? null : { ollama: "nomic-embed-text", openai: "text-embedding-3-small", google: "gemini-embedding-001" }[p], indexed: p === "off" ? 0 : mems.filter((m) => m.vec).length, total: mems.length };
    },
    memory_semantic_set: ({ provider }) => {
      if (!["off", "ollama", "openai", "google"].includes(provider)) throw "That provider can't make embeddings — use Ollama, OpenAI or Google.";
      db.embed = provider;
      save();
    },
    memory_semantic_index: ({ realmId }) => {
      if (!db.embed || db.embed === "off") throw "Turn on semantic recall first.";
      for (const m of db.memory?.[realmId] ?? []) m.vec = true;
      save();
      return handlers.memory_semantic_status({ realmId });
    },
    // My Apps — mirrors kestrel-core::forge.
    forge_list: () => (db.apps ?? []).slice().sort((a, b) => b.updatedAt - a.updatedAt).map(({ previous, ...a }) => ({ ...a, canUndo: !!previous })),
    forge_undo: ({ name }) => {
      const a = (db.apps ?? []).find((x) => x.name === name);
      if (!a?.previous) throw name + " has no earlier version to go back to.";
      [a.source, a.previous] = [a.previous, a.source];
      a.version++;
      a.updatedAt = Date.now();
      save();
      emit("kestrel:apps", { open: false });
      return { ...a, canUndo: true };
    },
    forge_remove: ({ name }) => {
      db.apps = (db.apps ?? []).filter((x) => x.name !== name);
      delete (db.appData ?? {})[name];
      save();
      emit("kestrel:apps", { open: false });
      return true;
    },
    forge_data: ({ name }) => (db.appData ?? {})[name] ?? {},
    forge_data_set: ({ name, key, value }) => {
      if (!(db.apps ?? []).some((x) => x.name === name)) throw "Not found: " + name;
      if (!/^[A-Za-z0-9_.:-]{1,64}$/.test(key)) throw "Storage keys are 1–64 letters, digits, or _-.:";
      JSON.parse(value ?? "null");
      db.appData ||= {};
      db.appData[name] ||= {};
      if (value === null) delete db.appData[name][key];
      else db.appData[name][key] = value;
      save();
    },
    // Updates — mirrors kestrel-core::update (Rust remembers what it fetched; installs only verified files).
    update_check: () => {
      db.updateChecked = { current: "0.0.1", latest: "v0.2.0", newer: true, notes: "Encrypted sync, App Forge.", publishedAt: "2026-11-26T00:00:00Z", pageUrl: "https://github.com/clujkeebs/kestrel/releases/tag/v0.2.0", assetName: "Kestrel_0.2.0_amd64.AppImage", assetUrl: "https://github.com/clujkeebs/kestrel/releases/download/v0.2.0/Kestrel_0.2.0_amd64.AppImage", assetSize: 96 * 1024 * 1024, sumsUrl: "https://github.com/clujkeebs/kestrel/releases/download/v0.2.0/SHA256SUMS" };
      save();
      return db.updateChecked;
    },
    update_install: () => {
      if (!db.updateChecked) throw "Check for updates first.";
      return "/home/you/Downloads/" + db.updateChecked.assetName;
    },
    // Routines — mirrors kestrel-core::routines (schedule validation, claim-once, unattended runs).
    routine_list: ({ realmId }) => (db.routines ?? []).filter((r) => !realmId || r.realmId === realmId),
    routine_save: ({ draft }) => {
      if (!/^(every:\d+|daily:\d\d:\d\d|on:email|on:webhook)$/.test(draft.schedule)) throw "Schedules are \"every:<minutes>\" (15 or more), \"daily:HH:MM\", \"on:email\" or \"on:webhook\".";
      if (draft.schedule === "on:email" && !(draft.inputs?.from || draft.inputs?.subject)) throw "Say which emails start this routine: who they're from, words in the subject, or both.";
      if (/^every:/.test(draft.schedule) && Number(draft.schedule.slice(6)) < 15) throw "Routines run at most every 15 minutes.";
      if (draft.kind === "recipe" && !(db.recipes ?? []).some((x) => x.realmId === draft.realmId && x.name === draft.target)) throw "There's no web routine called " + draft.target + " in this realm.";
      if (draft.kind === "prompt" && !draft.model) throw "Pick the model this routine should use.";
      db.routines ||= [];
      const prev = db.routines.find((x) => x.id === draft.id);
      const event = draft.schedule.startsWith("on:");
      const inputs = { ...(draft.inputs ?? {}) };
      if (draft.schedule === "on:webhook") inputs.token = prev?.inputs?.token ?? "ab".repeat(16);
      const r = { lastRunAt: null, lastStatus: "", lastOutput: "", ...prev, ...draft, id: draft.id ?? "rt_" + ++db.seq, inputs, enabled: draft.enabled ?? true, provider: draft.provider ?? "", model: draft.model ?? "", nextRunAt: event ? null : Date.now() + 3600000, updatedAt: Date.now() };
      db.routines = db.routines.filter((x) => x.id !== r.id).concat(r);
      save();
      return r;
    },
    // Calendars — mirrors kestrel-core::calendar: the link is checked, kept back, never returned.
    calendar_list: () => (db.calendars ?? []).map(({ name, addedAt }) => ({ name, addedAt })),
    calendar_add: ({ name, url }) => {
      if (!name.trim()) throw "Give the calendar a short name (e.g. Work, Family).";
      const u = url.trim().replace(/^webcal:\/\//, "https://");
      if (!u.startsWith("https://")) throw "Calendar links must start with https:// or webcal://.";
      if (!u.endsWith(".ics")) throw "That link isn't a calendar. Use the private iCal address (.ics), not the web page.";
      db.calendars = [...(db.calendars ?? []).filter((c) => c.name !== name.trim()), { name: name.trim(), addedAt: Date.now(), url: u }];
      save();
      return handlers.calendar_list();
    },
    calendar_remove: ({ name }) => {
      db.calendars = (db.calendars ?? []).filter((c) => c.name !== name);
      save();
      return handlers.calendar_list();
    },
    // The test calendar: a lesson at 23:30 and an all-day recital, today (the window asked for).
    calendar_events: ({ from }) => ({
      events: (db.calendars ?? []).flatMap((c) => [
        { calendar: c.name, title: "Recital day", start: from, end: from + 86400000, allDay: true, location: "" },
        { calendar: c.name, title: "Piano: Ava", start: from + 23.5 * 3600000, end: from + 24 * 3600000, allDay: false, location: "Studio" },
      ]),
      errors: [],
    }),
    // Email triggers — mirrors kestrel-core::mail (the password never comes back).
    mail_status: () => ({ connected: !!db.mail, user: db.mail?.user ?? "", host: db.mail?.host ?? "", lastCheck: db.mail?.at ?? null, lastError: "" }),
    mail_connect: ({ email, password, host }) => {
      if (!email.includes("@")) throw "Enter the full email address.";
      if (password === "wrong") throw "The mail server refused the sign-in (AUTHENTICATIONFAILED). Use an app password, not your normal one.";
      const known = { "aol.com": "imap.aol.com", "gmail.com": "imap.gmail.com" }[email.split("@")[1]];
      if (!known && !host) throw "Kestrel doesn't know this provider's mail server — enter it (e.g. imap.example.com).";
      db.mail = { user: email, host: known ?? host, at: Date.now() };
      save();
      return { connected: true, user: email, host: db.mail.host, lastCheck: db.mail.at, lastError: "" };
    },
    mail_disconnect: () => {
      delete db.mail;
      save();
    },
    // Email sending — mirrors kestrel-core::smtp (the app password never comes back).
    mail_send_status: () =>
      db.smtp ? { connected: true, address: db.smtp.address, host: db.smtp.host, port: db.smtp.port } : { connected: false, address: "", host: "", port: 0 },
    mail_send_connect: ({ address, password, host, port }) => {
      if (!address.includes("@")) throw "Enter the full email address you send from.";
      if (password === "wrong") throw "smtp.gmail.com turned down the sign-in: check the app password in Settings → Connections → Email sending.";
      const known = { "gmail.com": "smtp.gmail.com", "outlook.com": "smtp.office365.com" }[address.split("@")[1]];
      if (!known && !host) throw "Kestrel doesn't know this provider's sending server — enter it (e.g. smtp.example.com).";
      db.smtp = { address, host: host ?? known, port: port ?? 587 };
      save();
      return handlers.mail_send_status();
    },
    mail_send_disconnect: () => {
      delete db.smtp;
      save();
    },
    // Stripe — mirrors kestrel-core::payments (only the masked key comes back).
    stripe_status: () =>
      db.stripe ? { hasKey: true, masked: db.stripe.masked, live: db.stripe.live } : { hasKey: false, masked: "", live: false },
    stripe_connect: ({ key }) => {
      if (key.startsWith("pk_")) throw "That's a publishable key (pk_…). Paste the secret key (sk_…) or a restricted key (rk_…) from Stripe → Developers → API keys.";
      if (!/^(sk|rk)_(live|test)_[A-Za-z0-9]{12,}$/.test(key)) throw "That doesn't look like a Stripe secret key (it starts with sk_live_, sk_test_ or rk_…).";
      db.stripe = { masked: key.slice(0, 8) + "…" + key.slice(-4), live: key.includes("_live_") };
      save();
      return handlers.stripe_status();
    },
    stripe_disconnect: () => {
      delete db.stripe;
      save();
    },
    routine_delete: ({ id }) => {
      db.routines = (db.routines ?? []).filter((x) => x.id !== id);
      save();
      return true;
    },
    routine_run_now: ({ id }) => {
      const r = (db.routines ?? []).find((x) => x.id === id);
      if (!r) throw "That routine is gone.";
      setTimeout(() => {
        r.lastRunAt = Date.now();
        if (r.kind === "recipe") {
          const recipe = (db.recipes ?? []).find((x) => x.name === r.target);
          r.lastStatus = recipe?.risk === "high" ? "needs_you" : "ok";
          r.lastOutput = recipe?.risk === "high" ? r.target + " clicks or types on the page, so it only runs unattended when the realm is on Autopilot." : JSON.stringify({ prices: ["$45.00", "$52.00"], query: r.inputs.query ?? "" }, null, 2);
        } else {
          r.lastStatus = "ok";
          r.lastOutput = "Checked. Nothing needs you.";
        }
        save();
        emit("kestrel:routine", { id: r.id, name: r.name, realmId: r.realmId, status: r.lastStatus, output: r.lastOutput });
      }, 80);
    },
    // MCP host — mirrors kestrel-core::mcp (env values only ever reported as present/missing).
    connector_catalog: () => ({
      entries: [
        { id: "notion", name: "Notion", category: "Notes & docs", blurb: "Your pages.", url: "https://mcp.notion.test/mcp", auth: "oauth", keyHelp: "", readOnly: false },
        { id: "exa", name: "Exa search", category: "Research", blurb: "Web search.", url: "https://mcp.exa.test/mcp", auth: "none", keyHelp: "", readOnly: true },
      ],
      indirect: [{ name: "Gmail", category: "Email", via: "zapier", why: "Needs a verified app." }],
    }),
    connector_add: ({ id }) => (id === "notion" ? { signIn: "https://mcp.notion.test/authorize?client_id=k&state=s" } : { status: { state: "ready" } }),
    mcp_list: () => (db.mcp ?? []).map((m) => ({ ...m, envPresent: m.config.envKeys.filter((k) => (db.mcpEnv ?? {})[m.config.name + "." + k]) })),
    mcp_save: ({ config, env }) => {
      if (!/^[a-z][a-z0-9-]{0,23}$/.test(config.name)) throw "Server names are lowercase letters, digits and dashes (e.g. github).";
      if (!config.command) throw "Give the command that starts the server (e.g. npx).";
      db.mcpEnv ||= {};
      for (const [k, v] of Object.entries(env)) if (v) db.mcpEnv[config.name + "." + k] = true;
      const ok = config.command !== "missing-binary";
      const st = ok
        ? { config, state: "ready", error: null, serverName: "fake-" + config.name, tools: [{ name: "search_issues", description: "Search issues", readOnlyHint: true }, { name: "create_issue", description: "Open an issue", readOnlyHint: false }] }
        : { config, state: "error", error: "couldn't start `missing-binary`: No such file or directory (os error 2)", serverName: null, tools: [] };
      db.mcp = (db.mcp ?? []).filter((m) => m.config.name !== config.name).concat(st);
      save();
      return st;
    },
    mcp_remove: ({ name }) => {
      db.mcp = (db.mcp ?? []).filter((m) => m.config.name !== name);
      save();
      return true;
    },
    mcp_reconnect: ({ name }) => (db.mcp ?? []).find((m) => m.config.name === name),
    // Spotlight search — mirrors kestrel-core::search (realm-scoped chats + memory; files by name).
    search_all: ({ realmId, query }) => {
      const q = query.toLowerCase();
      const files = (db.files ?? [
        { path: "/home/you/Documents/invoice_march.pdf", name: "invoice_march.pdf", parent: "/home/you/Documents", isDir: false },
        { path: "/home/you/Projects/invoices", name: "invoices", parent: "/home/you/Projects", isDir: true },
      ]).filter((f) => q.split(/\s+/).every((w) => f.name.toLowerCase().includes(w)));
      const messages = (db.messages?.[realmId] ?? []).filter((m) => m.content.toLowerCase().includes(q)).slice(0, 4).map((m, i) => ({ id: i + 1, role: m.role, snippet: m.content.slice(0, 80), at: m.at ?? Date.now() }));
      const memories = (db.memory?.[realmId] ?? []).filter((m) => m.content.toLowerCase().includes(q)).slice(0, 3).map((m) => ({ id: m.id, kind: m.kind, content: m.content }));
      return { files, messages, memories, filesReady: true };
    },
    // Audit log — mirrors kestrel-core::audit.
    audit_list: ({ realmId }) => (db.audit ?? []).filter((e) => !realmId || e.realmId === realmId).slice().reverse(),
    audit_verify: () => ({ ok: !db.auditTampered, entries: (db.audit ?? []).length, brokenAt: db.auditTampered ? 2 : null }),
    // Token budgets — mirrors kestrel-core::budget.
    realm_budget: ({ realmId }) => ({ monthlyTokens: (db.budgets ?? {})[realmId] ?? 0, usedTokens: (db.used ?? {})[realmId] ?? 0, resetsAt: Date.now() + 86400000 }),
    realm_budget_set: ({ realmId, monthlyTokens }) => {
      if (monthlyTokens < 0) throw "A monthly budget is 0 (none) up to 10 billion tokens.";
      db.budgets ||= {};
      db.budgets[realmId] = monthlyTokens;
      save();
    },
    widget_list: () => db.widgets ?? [],
    mutation_history: () => (db.mutations ?? []).slice().reverse(),
    widget_rendered: ({ name, text }) => {
      (db.widgetText ||= {})[name] = text;
      save();
    },
    widget_remove: ({ name }) => {
      const w = (db.widgets ?? []).find((x) => x.name === name);
      db.mutations.push({ id: ++db.seq, widget: name, action: "removed", prompt: "", status: "applied", createdAt: Date.now(), before: w });
      db.widgets = db.widgets.filter((x) => x.name !== name);
      save();
      emit("kestrel:widgets", null);
    },
    mutation_detail: ({ id }) => {
      const m = (db.mutations ?? []).find((x) => x.id === id);
      if (!m) throw "Not found: change #" + id;
      const { before, after, ...mutation } = m;
      return { mutation, before: before?.source ?? null, after: after?.source ?? null };
    },
    mutation_undo: ({ id }) => {
      const m = (db.mutations ?? []).find((x) => x.id === id);
      if (!m) throw "Not found: change #" + id;
      const current = (db.widgets ?? []).find((x) => x.name === m.widget);
      if (m.before && current?.source === m.before.source) throw m.widget + " already looks like it did before change #" + id + ".";
      if (!m.before && !current) throw m.widget + " is already gone.";
      db.widgets = db.widgets.filter((x) => x.name !== m.widget);
      const after = m.before ? { ...m.before, updatedAt: Date.now() } : undefined;
      if (after) db.widgets.push(after);
      db.mutations.push({ id: ++db.seq, widget: m.widget, action: after ? (current ? "updated" : "created") : "removed", prompt: "undo change #" + id, status: "applied", createdAt: Date.now(), before: current, after });
      save();
      emit("kestrel:widgets", null);
      return m.widget;
    },
    mutation_revert_last: () => {
      const m = [...(db.mutations ?? [])].reverse().find((x) => x.status === "applied");
      if (!m) return null;
      m.status = "reverted";
      db.widgets = db.widgets.filter((x) => x.name !== m.widget);
      if (m.before) db.widgets.push(m.before);
      save();
      emit("kestrel:widgets", null);
      return m.widget;
    },
    // Agent teams: same validation shape as kestrel-core::team.
    team_list: () => db.team ?? [],
    team_save: ({ name, role, tools }) => {
      if (!/^[\p{L}\p{N} _-]{2,32}$/u.test(name.trim())) throw "Name the agent with 2–32 letters, numbers, spaces or dashes.";
      if (name.trim().toLowerCase() === "kestrel") throw '"Kestrel" is the base agent — pick another name.';
      if (!role.trim()) throw "Describe the agent's role (up to 4000 characters).";
      const team = db.team ?? [];
      const existing = team.find((a) => a.name.toLowerCase() === name.trim().toLowerCase());
      const agent = { id: existing?.id ?? "agent_" + Math.random().toString(16).slice(2, 8), name: name.trim(), role: role.trim(), tools: [...new Set(tools)].sort(), provider: "", model: "", createdAt: existing?.createdAt ?? Date.now() };
      db.team = [...team.filter((a) => a.id !== agent.id), agent];
      save();
      return agent;
    },
    team_delete: ({ id }) => {
      const before = (db.team ?? []).length;
      db.team = (db.team ?? []).filter((a) => a.id !== id);
      save();
      return db.team.length < before;
    },
    // Rule cards: drafts come from agents; only these calls (the operator's UI) activate them.
    rules_list: () => db.rules ?? [],
    rules_set_status: ({ id, status }) => {
      if (!["active", "off"].includes(status)) throw "Status is active or off.";
      const c = (db.rules ?? []).find((r) => r.id === id);
      if (!c) throw "That rule card doesn't exist.";
      c.status = status;
      save();
    },
    rules_delete: ({ id }) => {
      const before = (db.rules ?? []).length;
      db.rules = (db.rules ?? []).filter((r) => r.id !== id);
      save();
      return db.rules.length < before;
    },
    rules_set_spending: ({ usdPerDay }) => {
      db.rules = (db.rules ?? []).filter((r) => r.id !== "sys_spend");
      if (usdPerDay !== null)
        db.rules.push({
          id: "sys_spend",
          title: `Spend up to $${usdPerDay} a day without asking`,
          status: "active",
          reads: `For money.*, trade.*: only if the 24h total is at most ${usdPerDay}; otherwise ask you first.`,
          createdAt: Date.now(),
          rule: { when: ["money.*", "trade.*"], require: [{ field: "sum_24h:amount_usd", op: "lte", value: usdPerDay }], onViolation: "ask" },
        });
      save();
    },
    __draft_rule: ({ title, reads, rule }) => {
      db.rules = [...(db.rules ?? []), { id: "rule_" + Math.random().toString(16).slice(2, 8), title, reads, rule, status: "draft", createdAt: Date.now() }];
      save();
      emit("kestrel:rules", null);
    },
    // Appearance: a subset of kestrel-core::appearance's rules (presets, enums, ranges) + history.
    appearance_get: () => (db.looks ?? []).at(-1)?.look ?? LOOK_DEFAULT,
    appearance_set: ({ patch, note }) => {
      const cur = structuredClone((db.looks ?? []).at(-1)?.look ?? LOOK_DEFAULT);
      if (patch.palette && patch.palette !== "custom") {
        if (!LOOK_PRESETS[patch.palette]) throw `Unknown palette "${patch.palette}".`;
        cur.colors = { ...LOOK_PRESETS[patch.palette] };
      }
      for (const [k, v] of Object.entries(patch)) {
        if (!(k in cur)) throw `Unknown appearance field "${k}".`;
        if (k === "colors") Object.assign(cur.colors, v);
        else cur[k] = v;
      }
      const one = (k, list) => {
        if (!list.includes(cur[k])) throw `${k} must be one of: ${list.join(", ")}.`;
      };
      one("font", ["kestrel", "system", "serif", "rounded", "mono"]);
      one("density", ["compact", "comfortable", "roomy"]);
      one("wallpaper", ["glow", "contours", "solid", "grid"]);
      one("chat", ["drawer", "pinned"]);
      one("dock", ["bottom", "hidden"]);
      if (cur.radius > 28 || cur.radius < 0) throw "radius must be 0–28 px.";
      if (!/^#[0-9a-fA-F]{6}$/.test(cur.accent)) throw "accent must be a #RRGGBB color.";
      db.looks = [...(db.looks ?? []), { id: (db.lookSeq = (db.lookSeq ?? 0) + 1), note: note || "Changed the look", createdAt: Date.now(), look: cur }];
      save();
      return cur;
    },
    appearance_undo: () => {
      db.looks = (db.looks ?? []).slice(0, -1);
      save();
      return db.looks.at(-1)?.look ?? LOOK_DEFAULT;
    },
    appearance_history: () => [...(db.looks ?? [])].reverse().map(({ id, note, createdAt }) => ({ id, note, createdAt })),
    // Docs: same rules as kestrel-core::docs (title from the first non-empty line, 1 MB cap).
    // Tasks — mirrors kestrel-core::tasks (dated first, soonest first; done ones last).
    // Initiative engine — mirrors kestrel-core::initiative (a run reports Done for you / Needs you).
    initiative_status: () => ({
      enabled: db.initiative?.enabled ?? true,
      nextAt: (db.initiative?.enabled ?? true) ? Date.now() + 3 * 3600 * 1000 : null,
      running: false,
      entries: [...(db.initiative?.entries ?? [])].reverse(),
      routineRuns: [],
    }),
    initiative_set: ({ enabled }) => {
      db.initiative = { ...(db.initiative ?? {}), enabled };
      save();
      return null;
    },
    initiative_resolve: ({ id, text }) => {
      const e = (db.initiative?.entries ?? []).find((x) => x.id === id);
      const i = e ? e.needs.indexOf(text) : -1;
      if (i >= 0) e.needs.splice(i, 1);
      save();
      return null;
    },
    initiative_run_now: () => {
      const entries = db.initiative?.entries ?? [];
      const entry = {
        id: entries.length + 1,
        at: Date.now(),
        realmId: "realm_home",
        status: "ok",
        done: ["Drafted the launch post — Kestrel/Drafts/launch.md", "Added 3 tasks for the hoodie samples"],
        needs: ["Pick the hoodie blank — compared in Kestrel/Research/blanks.md"],
        report: "## Done for you\n- …",
      };
      db.initiative = { ...(db.initiative ?? {}), entries: [...entries, entry] };
      save();
      setTimeout(() => emit("kestrel:initiative", entry), 50);
      return null;
    },
    task_list: () => {
      const since = Date.now() - 12 * 3600 * 1000;
      return (db.tasks ?? [])
        .filter((t) => !t.doneAt || t.doneAt >= since)
        .sort((a, b) => Number(!!a.doneAt) - Number(!!b.doneAt) || Number(a.due === "") - Number(b.due === "") || a.due.localeCompare(b.due) || b.createdAt - a.createdAt);
    },
    task_add: ({ realmId, title, due }) => {
      const t = title.trim().replace(/\s+/g, " ");
      if (!t) throw "A task needs a title.";
      if (due && !/^\d{4}-\d\d-\d\d$/.test(due)) throw `“${due}” isn't a date. Use YYYY-MM-DD, or leave it empty.`;
      const task = { id: "t_" + ++db.seq, realmId, title: t, notes: "", due: due ?? "", source: "you", createdAt: Date.now(), doneAt: null };
      db.tasks = [...(db.tasks ?? []), task];
      save();
      return task;
    },
    task_edit: ({ id, title, due }) => {
      const t = (db.tasks ?? []).find((x) => x.id === id);
      if (!t) throw "That task is gone.";
      if (title !== undefined) t.title = title;
      if (due !== undefined) t.due = due;
      save();
      return t;
    },
    task_done: ({ id, done }) => {
      const t = (db.tasks ?? []).find((x) => x.id === id);
      if (!t) throw "That task is gone.";
      t.doneAt = done ? Date.now() : null;
      save();
      return t;
    },
    task_delete: ({ id }) => {
      const n = (db.tasks ?? []).length;
      db.tasks = (db.tasks ?? []).filter((x) => x.id !== id);
      save();
      return db.tasks.length < n;
    },
    docs_list: () => [...(db.docs ?? [])].sort((a, b) => b.updatedAt - a.updatedAt),
    docs_save: ({ id, body }) => {
      if (!/^[A-Za-z0-9_-]{1,64}$/.test(id)) throw "Bad document id.";
      if (body.length > 1_000_000) throw "That document is too large (1 MB max).";
      const line = body.split("\n").map((l) => l.trim()).find(Boolean) ?? "";
      const title = (line.replace(/^#+/, "").trim() || "Untitled").slice(0, 60);
      const doc = { id, title, body, updatedAt: Date.now() };
      db.docs = [...(db.docs ?? []).filter((d) => d.id !== id), doc];
      save();
      return doc;
    },
    docs_delete: ({ id }) => {
      const before = (db.docs ?? []).length;
      db.docs = (db.docs ?? []).filter((d) => d.id !== id);
      save();
      return db.docs.length < before;
    },
    realm_list: () => db.realms,
    realm_create: ({ name, systemRules, accentColor }) => {
      const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, "-");
      const r = { id: "realm_" + slug, name, slug, systemRules, defaultBrainModel: "claude-opus-5-5", defaultHandsModel: "claude-haiku-5-5", accentColor };
      db.realms.push(r);
      save();
      return r;
    },
    realm_update: ({ id, patch }) => {
      const r = db.realms.find((x) => x.id === id);
      Object.assign(r, patch);
      save();
      return r;
    },
    realm_delete: ({ id }) => {
      db.realms = db.realms.filter((x) => x.id !== id);
      delete db.messages[id];
      save();
    },
    realm_messages: ({ realmId }) => db.messages[realmId] ?? [],
    realm_clear: ({ realmId }) => {
      db.messages[realmId] = [];
      save();
    },
    chat_stream_start: ({ args }) => {
      log.push(args);
      if (!db.realms.some((r) => r.id === args.realmId)) throw "No realm with id '" + args.realmId + "'.";
      addMsg(args.realmId, { role: "user", content: args.text });
      // My Apps path: the agent calls create_app.
      // Drafts: the agent never sends as you; it hands over a filled-in message.
      if (args.text.startsWith("Text Leo's family")) {
        const rid = args.requestId;
        setTimeout(() => {
          const card = { channel: "text", to: "Leo's family", phone: "+15551234567", email: "", subject: "", body: "Hi! Leo's lesson on Tuesday is $60. Thanks!" };
          emit("kestrel:tool", { requestId: rid, callId: "d1", name: "draft_message", summary: "Draft a text to Leo's family", risk: "create", status: "done", output: `KESTREL_DRAFT ${JSON.stringify(card)}\nShown to them as a card.` });
          emit("kestrel:token", { requestId: rid, delta: "Here's the text, ready to send.", done: false });
          finish(rid, { usage: { inputTokens: 5, cachedTokens: 0, outputTokens: 5 } });
        }, 60);
        return;
      }
      if (args.text.startsWith("Build an app with create_app")) {
        const rid = args.requestId;
        streams.set(rid, null);
        emit("kestrel:tool", { requestId: rid, callId: "a1", name: "create_app", summary: "Build app Tally", risk: "create", status: "running", output: null });
        setTimeout(() => {
          db.apps ||= [];
          const before = db.apps.find((x) => x.name === "Tally");
          const source = [
            'import { useAppStorage, WidgetLabel } from "@kestrel/widget-sdk";',
            "export default function Tally() {",
            '  const [n, setN] = useAppStorage("count", 0);',
            "  return (",
            '    <div className="flex h-full flex-col items-center justify-center gap-3 text-ink">',
            "      <WidgetLabel>Tally</WidgetLabel>",
            '      <div className="font-mono text-5xl tabular-nums" data-testid="count">{n}</div>',
            '      <button className="k-btn" onClick={() => setN(n + 1)}>Add one</button>',
            "    </div>",
            "  );",
            "}",
          ].join("\n");
          const a = { name: "Tally", title: "Tally", blurb: "Count anything", source, prompt: args.text, version: (before?.version ?? 0) + 1, updatedAt: Date.now(), previous: before?.source };
          db.apps = db.apps.filter((x) => x.name !== "Tally").concat(a);
          save();
          emit("kestrel:tool", { requestId: rid, callId: "a1", name: "create_app", summary: "Build app Tally", risk: "create", status: "done", output: "ready" });
          emit("kestrel:apps", { open: true });
          emit("kestrel:token", { requestId: rid, delta: "Tally is open in its own window.", done: false });
          finish(rid, { usage: { inputTokens: 5, cachedTokens: 0, outputTokens: 5 } });
        }, 60);
        return;
      }
      // Live Mutation Engine path: the agent calls create_widget.
      if (args.text.startsWith("Build a desktop widget")) {
        const rid = args.requestId;
        streams.set(rid, null);
        const name = "ProfitToday";
        emit("kestrel:tool", { requestId: rid, callId: "w1", name: "create_widget", summary: "Build desktop widget " + name, risk: "create", status: "running", output: null });
        setTimeout(() => {
          db.widgets ||= [];
          db.mutations ||= [];
          const before = db.widgets.find((x) => x.name === name);
          const w = { name, source: window.__fakeWidgetSource, prompt: args.text, version: (before?.version ?? 0) + 1, updatedAt: Date.now() };
          db.widgets = db.widgets.filter((x) => x.name !== name).concat(w);
          db.mutations.push({ id: ++db.seq, widget: name, action: before ? "updated" : "created", prompt: args.text, status: "applied", createdAt: Date.now(), before, after: w });
          save();
          emit("kestrel:tool", { requestId: rid, callId: "w1", name: "create_widget", summary: "Build desktop widget " + name, risk: "create", status: "done", output: "live" });
          emit("kestrel:widgets", null);
          emit("kestrel:token", { requestId: rid, delta: "Done — it's on your desktop.", done: false });
          finish(rid, { usage: { inputTokens: 5, cachedTokens: 0, outputTokens: 5 } });
        }, 60);
        return;
      }
      // Setup guide (onboarding): one question, then "build it" builds the look + a widget.
      if (args.agentId === "kestrel-setup") {
        const rid = args.requestId;
        streams.set(rid, null);
        const say = (text, usage = { inputTokens: 10, cachedTokens: 0, outputTokens: 6 }) => {
          emit("kestrel:token", { requestId: rid, delta: text, done: false });
          addMsg(args.realmId, { role: "assistant", content: text, provider: args.provider, model: args.model });
          finish(rid, { usage });
        };
        if (!/build it/i.test(args.text)) {
          setTimeout(() => say("Got it. One question: which days do you ship?\n\nThen I'll propose your setup."), 60);
          return;
        }
        setTimeout(() => {
          emit("kestrel:tool", { requestId: rid, callId: "s1", name: "set_appearance", summary: "Change the look: green accent", risk: "create", status: "done", output: "ok" });
          emit("kestrel:tool", { requestId: rid, callId: "s2", name: "create_widget", summary: "Build desktop widget ShipDays", risk: "create", status: "done", output: "live" });
          say("Set up: green look, a ShipDays widget.");
        }, 80);
        return;
      }
      // Money path: "buy …" always shows its price and asks first, even on autopilot (like the core).
      if (args.text.startsWith("buy ")) {
        const rid = args.requestId;
        const what = args.text.slice(4);
        streams.set(rid, null);
        const reply = (text) => {
          emit("kestrel:token", { requestId: rid, delta: text, done: false });
          addMsg(args.realmId, { role: "assistant", content: text, provider: args.provider, model: args.model });
          finish(rid, { usage: { inputTokens: 10, cachedTokens: 0, outputTokens: 4 } });
        };
        emit("kestrel:tool", { requestId: rid, callId: "c3", name: "mcp__shop__create_subscription", summary: "Subscribe to " + what, risk: "high", status: "awaiting" });
        emit("kestrel:approval", { requestId: rid, approvalId: "ap_c3", callId: "c3", name: "mcp__shop__create_subscription", summary: "Subscribe to " + what, detail: "{}", risk: "high", cost: "$20.00 / month" });
        pendingApprovals.set("ap_c3", (allow) => reply(allow ? "Subscribed." : "Okay — nothing was bought."));
        return;
      }
      // Agent path: "run …" asks for approval (unless the realm is on autopilot); "list …" just runs.
      if (/^(run|list) /.test(args.text)) {
        const realm = db.realms.find((r) => r.id === args.realmId);
        const rid = args.requestId;
        const tool = (callId, name, summary, risk, status, output = null) =>
          emit("kestrel:tool", { requestId: rid, callId, name, summary, risk, status, output });
        streams.set(rid, null);
        const done = (text) => {
          emit("kestrel:token", { requestId: rid, delta: text, done: false });
          addMsg(args.realmId, { role: "assistant", content: text, provider: args.provider, model: args.model });
          finish(rid, { usage: { inputTokens: 10, cachedTokens: 0, outputTokens: 4 } });
        };
        if (args.text.startsWith("list ")) {
          tool("c1", "list_files", "List ~", "read", "running");
          setTimeout(() => {
            tool("c1", "list_files", "List ~", "read", "done", "Documents/\nnotes.txt");
            done("You have Documents and notes.txt.");
          }, 60);
          return;
        }
        const cmd = args.text.slice(4);
        const run = () => {
          tool("c2", "run_command", "Run `" + cmd + "`", "high", "running");
          setTimeout(() => {
            tool("c2", "run_command", "Run `" + cmd + "`", "high", "done", "exit code 0\nok");
            done("Ran it — exit code 0.");
          }, 60);
        };
        if (realm.autonomy === "autopilot") return void run();
        tool("c2", "run_command", "Run `" + cmd + "`", "high", "awaiting");
        emit("kestrel:approval", { requestId: rid, approvalId: "ap_c2", callId: "c2", name: "run_command", summary: "Run `" + cmd + "`", detail: "{}", risk: "high" });
        pendingApprovals.set("ap_c2", (allow) => {
          if (allow) run();
          else {
            tool("c2", "run_command", "Run `" + cmd + "`", "high", "denied", "Declined");
            done("Okay — I won't run that.");
          }
        });
        return;
      }
      const words = ["Hello", " from", " **Kestrel**", "."];
      let i = 0;
      const t = setInterval(() => {
        if (i < words.length) emit("kestrel:token", { requestId: args.requestId, delta: words[i++], done: false });
        else {
          const usage = { inputTokens: 40, cachedTokens: 2000, outputTokens: 6 };
          addMsg(args.realmId, { role: "assistant", content: words.join(""), provider: args.provider, model: args.model, usage });
          finish(args.requestId, { usage });
        }
      }, window.__fakeSlow ? 400 : 40);
      streams.set(args.requestId, t);
    },
    chat_stream_cancel: ({ requestId }) => {
      if (!streams.has(requestId)) return false;
      finish(requestId, { error: "Stopped." });
      return true;
    },
    approval_respond: ({ approvalId, allow }) => {
      const cb = pendingApprovals.get(approvalId);
      pendingApprovals.delete(approvalId);
      cb?.(allow);
      return !!cb;
    },
    kill_switch_trigger: () => {
      pendingApprovals.clear();
      const n = streams.size;
      for (const id of [...streams.keys()]) finish(id, { error: "Stopped." });
      return { streamsCancelled: n };
    },
    pty_spawn: () => {
      const id = ++ptyNext;
      ptyLine.set(id, "");
      setTimeout(() => emit("kestrel:pty", { id, data: "fake-shell$ " }), 5);
      return id;
    },
    pty_write: ({ id, data }) => {
      for (const ch of data) {
        if (ch === "\r") {
          const line = ptyLine.get(id);
          ptyLine.set(id, "");
          const out = line.startsWith("echo ") ? line.slice(5) : `ran: ${line}`;
          emit("kestrel:pty", { id, data: `\r\n${out}\r\nfake-shell$ ` });
        } else {
          ptyLine.set(id, ptyLine.get(id) + ch);
          emit("kestrel:pty", { id, data: ch });
        }
      }
    },
    pty_resize: ({ id, cols, rows }) => void (window.__fake.ptySize = { id, cols, rows }),
    pty_kill: ({ id }) => ptyLine.delete(id),
    "plugin:event|listen": ({ event, handler }) => {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(handler);
      return handler;
    },
    "plugin:event|unlisten": ({ event, eventId }) => void listeners.get(event)?.delete(eventId),
  };
  window.__fakeWidgetSource = [
    'import { WidgetCard, WidgetLabel, useRealm, askKestrel } from "@kestrel/widget-sdk";',
    "export default function ProfitToday() {",
    "  const realm = useRealm();",
    "  return (",
    '    <WidgetCard className="w-[220px]">',
    "      <WidgetLabel>Profit today</WidgetLabel>",
    '      <div className="text-[28px] font-semibold text-accent tabular-nums">$128.40</div>',
    '      <div className="text-faint">{realm.name}</div>',
    '      <button className="k-btn mt-2" onClick={() => askKestrel("Why is profit up today?")}>Ask why</button>',
    "    </WidgetCard>",
    "  );",
    "}",
  ].join("\n");
  window.isTauri = true;
  window.__fake = {
    log,
    streams,
    keys,
    emit,
    // What an agent's add_to_app / update_app_item does: change the data, then tell windows.
    setAppData: (app, key, value) => {
      db.appData = { ...(db.appData ?? {}), [app]: { ...(db.appData?.[app] ?? {}), [key]: value } };
      save();
      emit("kestrel:app-data", null);
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (event, id) => listeners.get(event)?.delete(id) };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback: (cb) => {
      const id = nextId++;
      callbacks.set(id, cb);
      return id;
    },
    unregisterCallback: (id) => callbacks.delete(id),
    // Real Tauri maps this to the kwidget:// origin; in the browser the dev-server path is equivalent.
    convertFileSrc: (path) => "/" + path,
    invoke: async (cmd, args) => {
      const h = handlers[cmd];
      if (!h) throw `unknown command ${cmd}`;
      // Real IPC serializes both ways; never hand the page live references into the fake's state.
      const out = await h(structuredClone(args ?? {}));
      return out === undefined ? out : structuredClone(out);
    },
  };
}

/** Open a built-in app from the dock (the desktop starts with no windows). */
export async function dockOpen(page, name) {
  const tile = page.locator(`nav[aria-label=Dock] button[aria-label="${name}"]`).first();
  if (await tile.count()) await tile.click();
  else {
    // A phone's dock keeps a few apps; the rest open from All apps.
    await page.locator('nav[aria-label=Dock] button[aria-label="All apps"]').click();
    await page.locator(`[role=dialog][aria-label="All apps"] button[aria-label="${name}"]`).click();
  }
  await page.waitForTimeout(500);
}
