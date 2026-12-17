// Writes src/data/changelog.json from the real commit history: one entry per day, each change
// in its own words. Runs before the build when git history is there (locally, CI); a build
// without it (the Railway image) keeps the committed file.
import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const out = join(dirname(fileURLToPath(import.meta.url)), "..", "src", "data", "changelog.json");
let log;
try {
  log = execFileSync("git", ["log", "--format=%ad%x09%s", "--date=short", "--no-merges"], { encoding: "utf8" });
} catch {
  console.log("changelog: no git history here, keeping the committed file");
  process.exit(0);
}

const AREA = { shell: "Desktop", agents: "Agents", apps: "My Apps", forge: "My Apps", web: "Website", runner: "Cloud", cloud: "Cloud", android: "Android", ci: "Builds", sync: "Sync", browser: "Browser" };
// Same house rule as the shell's no-generic test: these words never reach a page.
const BANNED = /\b(forg(e|ed|es|ing)|unleash|seamless|supercharg|empower|elevate|magic|leverag|robust|effortless|delve|cutting[- ]edge|next[- ]gen|world[- ]class)/i;

const days = new Map();
for (const line of log.trim().split("\n")) {
  const [date, subject] = line.split("\t");
  const m = /^(feat|fix|perf)\(([^)]+)\):\s*(.+)$/.exec(subject ?? "");
  if (!m) continue;
  let text = m[3]
    .replace(/\bApp Forge\b/g, "My Apps")
    // "Review 94 — …": our test-run numbers mean nothing to readers.
    .replace(/^(?:[\w-]+ )?reviews? [\d,\s&+]+(?:fixes|leftovers)?\s*(?:[—:-]\s*)?/i, "")
    .trim();
  if (!text) continue;
  if (BANNED.test(text) || /^wip\b/i.test(text)) continue;
  text = text[0].toUpperCase() + text.slice(1);
  const area = AREA[m[2]] ?? "Kestrel";
  if (!days.has(date)) days.set(date, []);
  days.get(date).push({ kind: m[1] === "fix" ? "fix" : "new", area, text });
}
const entries = [...days].map(([date, changes]) => ({ date, changes }));
writeFileSync(out, JSON.stringify(entries, null, 1) + "\n");
console.log(`changelog: ${entries.length} days, ${entries.reduce((n, d) => n + d.changes.length, 0)} changes`);
