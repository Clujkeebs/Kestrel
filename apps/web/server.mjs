// The Kestrel website on Railway: serves the prerendered pages in dist/ and a small API.
//   POST /api/contact     a message to the team (stored on the volume, one JSON line each)
//   POST /api/updates     an email address for release news (deduplicated)
//   GET  /api/status      live checks of the Kestrel Cloud server and this site
//   GET  /api/admin/inbox messages + addresses, only with Authorization: Bearer $SITE_ADMIN_TOKEN
//   GET  /healthz         this process is up
// No dependencies: Node's own http, fs and fetch. Data lives in $SITE_DATA (default /data).
import { createServer } from "node:http";
import { appendFile, mkdir, readFile, stat } from "node:fs/promises";
import { createReadStream, existsSync, readFileSync } from "node:fs";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { timingSafeEqual } from "node:crypto";

const here = fileURLToPath(new URL(".", import.meta.url));
const ROOT = resolve(process.env.SITE_ROOT ?? join(here, "dist"));
const DATA = resolve(process.env.SITE_DATA ?? "/data");
const PORT = Number(process.env.PORT ?? 8080);
const APP = (process.env.KESTREL_APP ?? "https://kestrel-runner-production.up.railway.app").replace(/\/$/, "");
const STARTED = Date.now();

// One policy for every page, read from public/_headers (built into dist/_headers).
const HEADERS = (() => {
  const out = {};
  try {
    const text = readFileSync(join(ROOT, "_headers"), "utf8");
    const block = text.split(/\n(?=\S)/).find((b) => b.startsWith("/*"));
    for (const line of (block ?? "").split("\n").slice(1)) {
      const m = /^\s+([\w-]+):\s*(.+)$/.exec(line);
      if (m) out[m[1]] = m[2].trim();
    }
  } catch {
    out["X-Content-Type-Options"] = "nosniff";
  }
  return out;
})();

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".webp": "image/webp",
  ".ico": "image/x-icon",
  ".woff2": "font/woff2",
  ".txt": "text/plain; charset=utf-8",
  ".xml": "application/xml; charset=utf-8",
  ".sh": "text/plain; charset=utf-8",
  ".ps1": "text/plain; charset=utf-8",
  ".webmanifest": "application/manifest+json",
};

function send(res, status, body, type = "application/json; charset=utf-8", extra = {}) {
  const buf = Buffer.isBuffer(body) ? body : Buffer.from(typeof body === "string" ? body : JSON.stringify(body));
  res.writeHead(status, { ...HEADERS, "Content-Type": type, "Content-Length": buf.length, ...extra });
  res.end(buf);
}

// ── Rate limits: a few writes per address per hour is plenty for people, not for scripts.
const hits = new Map();
function limited(ip, max) {
  const now = Date.now();
  const list = (hits.get(ip) ?? []).filter((t) => now - t < 3600_000);
  list.push(now);
  hits.set(ip, list);
  if (hits.size > 5000) hits.clear();
  return list.length > max;
}
const clientIp = (req) =>
  String(req.headers["x-forwarded-for"] ?? req.socket.remoteAddress ?? "")
    .split(",")[0]
    .trim();

async function body(req, max = 16_384) {
  let size = 0;
  const chunks = [];
  for await (const c of req) {
    size += c.length;
    if (size > max) throw new Error("too large");
    chunks.push(c);
  }
  return JSON.parse(Buffer.concat(chunks).toString("utf8") || "{}");
}

const EMAIL = /^[^\s@<>()",;:]{1,64}@[^\s@<>()",;:]{1,190}\.[a-z]{2,24}$/i;
const clean = (v, n) => String(v ?? "").replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, "").trim().slice(0, n);

async function store(file, record) {
  await mkdir(DATA, { recursive: true });
  await appendFile(join(DATA, file), JSON.stringify(record) + "\n", { mode: 0o600 });
}
async function lines(file) {
  try {
    return (await readFile(join(DATA, file), "utf8"))
      .split("\n")
      .filter(Boolean)
      .map((l) => JSON.parse(l));
  } catch {
    return [];
  }
}

export const TOPICS = ["question", "business", "press", "security", "bug", "other"];

async function contact(req, res) {
  if (limited(clientIp(req), 5)) return send(res, 429, { error: "Too many messages from here. Try again in an hour." });
  let b;
  try {
    b = await body(req);
  } catch {
    return send(res, 400, { error: "That message couldn't be read." });
  }
  // A field people never see: anything in it came from a script.
  if (clean(b.website, 200)) return send(res, 200, { ok: true });
  const name = clean(b.name, 120);
  const email = clean(b.email, 254).toLowerCase();
  const topic = TOPICS.includes(b.topic) ? b.topic : "other";
  const message = clean(b.message, 5000);
  if (!name) return send(res, 400, { error: "Add your name.", field: "name" });
  if (!EMAIL.test(email)) return send(res, 400, { error: "That email address doesn't look right.", field: "email" });
  if (message.length < 10) return send(res, 400, { error: "Say a little more (10 characters or more).", field: "message" });
  await store("messages.jsonl", { at: new Date().toISOString(), name, email, topic, message });
  return send(res, 200, { ok: true });
}

async function updates(req, res) {
  if (limited(clientIp(req), 10)) return send(res, 429, { error: "Too many tries from here. Try again in an hour." });
  let b;
  try {
    b = await body(req, 2048);
  } catch {
    return send(res, 400, { error: "That couldn't be read." });
  }
  if (clean(b.website, 200)) return send(res, 200, { ok: true });
  const email = clean(b.email, 254).toLowerCase();
  if (!EMAIL.test(email)) return send(res, 400, { error: "That email address doesn't look right." });
  const known = await lines("updates.jsonl");
  if (!known.some((r) => r.email === email)) await store("updates.jsonl", { at: new Date().toISOString(), email });
  return send(res, 200, { ok: true });
}

// ── Status: real requests to the real server, cached for 30 s so the page can't hammer it.
let statusCache = { at: 0, value: null };
async function probe(name, url, check) {
  const t = performance.now();
  try {
    const r = await fetch(url, { signal: AbortSignal.timeout(6000), headers: { "User-Agent": "kestrel-site-status" } });
    const ms = Math.round(performance.now() - t);
    const ok = r.ok && (check ? await check(r) : true);
    return { name, ok, ms, detail: ok ? `Answered in ${ms} ms` : `Answered ${r.status}` };
  } catch (e) {
    return { name, ok: false, ms: null, detail: e?.name === "TimeoutError" ? "No answer within 6 s" : "Couldn't connect" };
  }
}
async function status(_req, res) {
  if (Date.now() - statusCache.at > 30_000 || !statusCache.value) {
    let version = null;
    let signup = null;
    const checks = await Promise.all([
      probe("Kestrel Cloud (sign-in and desktop)", `${APP}/`),
      probe("Kestrel Cloud API", `${APP}/v1/server`, async (r) => {
        const j = await r.json();
        version = j.version ?? null;
        signup = j.signup ?? null;
        return typeof j.version === "string";
      }),
    ]);
    checks.push({ name: "This website", ok: true, ms: 0, detail: `Up for ${Math.round((Date.now() - STARTED) / 60000)} min` });
    statusCache = { at: Date.now(), value: { checkedAt: new Date().toISOString(), version, signup, checks } };
  }
  return send(res, 200, statusCache.value, undefined, { "Cache-Control": "no-store" });
}

async function inbox(req, res) {
  const token = process.env.SITE_ADMIN_TOKEN ?? "";
  const given = String(req.headers.authorization ?? "").replace(/^Bearer\s+/i, "");
  const ok =
    token.length >= 24 && given.length === token.length && timingSafeEqual(Buffer.from(given), Buffer.from(token));
  if (!ok) return send(res, 404, { error: "Not found." });
  return send(res, 200, { messages: await lines("messages.jsonl"), updates: await lines("updates.jsonl") }, undefined, {
    "Cache-Control": "no-store",
  });
}

async function file(req, res) {
  let path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (path.includes("\0")) return notFound(res);
  let full = normalize(join(ROOT, path));
  if (!full.startsWith(ROOT)) return notFound(res);
  try {
    let s = await stat(full);
    if (s.isDirectory()) {
      if (!path.endsWith("/")) return send(res, 301, "", "text/plain", { Location: path + "/" });
      full = join(full, "index.html");
      s = await stat(full);
    }
    const ext = extname(full);
    const head = {
      ...HEADERS,
      "Content-Type": TYPES[ext] ?? "application/octet-stream",
      "Content-Length": s.size,
      "Cache-Control": path.startsWith("/assets/")
        ? "public, max-age=31536000, immutable"
        : ext === ".html"
          ? "public, max-age=0, must-revalidate"
          : "public, max-age=3600",
    };
    res.writeHead(200, head);
    if (req.method === "HEAD") return res.end();
    createReadStream(full).pipe(res);
  } catch {
    // /privacy and /terms without the .html
    if (!extname(path) && existsSync(join(ROOT, path.replace(/\/$/, "") + ".html"))) {
      return send(res, 301, "", "text/plain", { Location: path.replace(/\/$/, "") + ".html" });
    }
    return notFound(res);
  }
}

function notFound(res) {
  const page = join(ROOT, "404.html");
  return existsSync(page) ? send(res, 404, readFileSync(page), TYPES[".html"]) : send(res, 404, "Not found", "text/plain");
}

const server = createServer(async (req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  try {
    if (path === "/healthz") return send(res, 200, { ok: true });
    if (path.startsWith("/api/")) {
      if (path === "/api/contact" && req.method === "POST") return await contact(req, res);
      if (path === "/api/updates" && req.method === "POST") return await updates(req, res);
      if (path === "/api/status" && req.method === "GET") return await status(req, res);
      if (path === "/api/admin/inbox" && req.method === "GET") return await inbox(req, res);
      return send(res, 404, { error: "Not found." });
    }
    if (req.method !== "GET" && req.method !== "HEAD") return send(res, 405, "", "text/plain", { Allow: "GET, HEAD" });
    return await file(req, res);
  } catch (e) {
    console.error("[site]", e);
    if (!res.headersSent) send(res, 500, { error: "Something went wrong on our side." });
  }
});

if (process.env.SITE_NO_LISTEN !== "1") {
  server.listen(PORT, () => console.log(`[site] serving ${ROOT} on :${PORT}, data in ${DATA}`));
}
export { server };
