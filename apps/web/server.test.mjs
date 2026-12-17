// The website's server: pages, path safety, and the /api it adds. Run: node --test server.test.mjs
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const data = mkdtempSync(join(tmpdir(), "kestrel-site-"));
process.env.SITE_DATA = data;
process.env.SITE_NO_LISTEN = "1";
process.env.SITE_ADMIN_TOKEN = "t".repeat(32);
const { server } = await import("./server.mjs");
let base;
before(async () => {
  await new Promise((r) => server.listen(0, r));
  base = `http://127.0.0.1:${server.address().port}`;
});
after(() => server.close());

const post = (path, body, ip = "1.1.1.1") =>
  fetch(base + path, { method: "POST", headers: { "Content-Type": "application/json", "X-Forwarded-For": ip }, body: JSON.stringify(body) });

test("pages are served with the site's security headers", async () => {
  const r = await fetch(base + "/contact/");
  assert.equal(r.status, existsSync(new URL("./dist/contact/index.html", import.meta.url)) ? 200 : 404);
  assert.match(r.headers.get("content-security-policy") ?? "", /default-src 'self'/);
  assert.equal((await fetch(base + "/nope/")).status, 404);
  assert.equal((await fetch(base + "/%2e%2e/server.mjs")).status, 404);
  assert.equal((await fetch(base + "/contact", { redirect: "manual" })).status, 301);
});

test("a contact message is checked, then stored", async () => {
  let r = await post("/api/contact", { name: "Ada", email: "not-an-email", message: "hello there, friend" }, "2.2.2.2");
  assert.equal(r.status, 400);
  assert.equal((await r.json()).field, "email");
  r = await post("/api/contact", { name: "Ada", email: "ada@example.com", message: "short" }, "2.2.2.2");
  assert.equal((await r.json()).field, "message");
  r = await post("/api/contact", { name: "Ada", email: "Ada@Example.com", topic: "bug", message: "The widget is blank." }, "2.2.2.2");
  assert.equal(r.status, 200);
  const saved = readFileSync(join(data, "messages.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l));
  assert.equal(saved.length, 1);
  assert.equal(saved[0].email, "ada@example.com");
  assert.equal(saved[0].topic, "bug");
  // A filled hidden field is a script: answered "ok", nothing stored.
  await post("/api/contact", { name: "Bot", email: "b@example.com", message: "buy things now", website: "x" }, "2.2.2.2");
  assert.equal(readFileSync(join(data, "messages.jsonl"), "utf8").trim().split("\n").length, 1);
});

test("too many messages from one address are refused", async () => {
  let last;
  for (let i = 0; i < 6; i++) last = await post("/api/contact", { name: "A", email: "a@example.com", message: "one more message" }, "3.3.3.3");
  assert.equal(last.status, 429);
});

test("release news addresses are kept once each", async () => {
  await post("/api/updates", { email: "x@example.com" }, "4.4.4.4");
  await post("/api/updates", { email: "X@example.com" }, "4.4.4.4");
  assert.equal(readFileSync(join(data, "updates.jsonl"), "utf8").trim().split("\n").length, 1);
});

test("the inbox needs the owner's token", async () => {
  assert.equal((await fetch(base + "/api/admin/inbox")).status, 404);
  assert.equal((await fetch(base + "/api/admin/inbox", { headers: { Authorization: "Bearer wrong" } })).status, 404);
  const r = await fetch(base + "/api/admin/inbox", { headers: { Authorization: `Bearer ${"t".repeat(32)}` } });
  assert.equal(r.status, 200);
  assert.ok(Array.isArray((await r.json()).messages));
});
