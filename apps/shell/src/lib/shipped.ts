import { appDataChangedHere, forge, hasHost } from "./host";

/** A row in one of the user's apps that a "Ship X" to-do is about. */
export interface ShipMatch {
  app: string;
  title: string;
  key: string;
  id: string;
  name: string;
}

const NAME_KEYS = ["name", "card", "title", "item", "product"];
const DONE = /^(shipped|delivered|done|complete|completed|cancel+ed)$/i;

/** The item named in a "Ship …" task, without the verb and "to buyer" endings. */
export function shipTarget(title: string): string | null {
  const m = /^\s*ship\s+(.+?)(?:\s+to\s+(?:the\s+)?buyer)?\s*$/i.exec(title);
  return m ? m[1]!.trim() : null;
}

/**
 * Finds rows whose name the task names ("Ship Mew ex" → the Mew ex row) and that aren't
 * shipped yet, across the user's apps. Read-only; nothing is changed here.
 */
export async function findShippable(title: string): Promise<ShipMatch[]> {
  const target = shipTarget(title)?.toLowerCase();
  if (!target || target.length < 3 || !hasHost()) return [];
  const out: ShipMatch[] = [];
  for (const app of await forge.list()) {
    let data: Record<string, string>;
    try {
      data = await forge.data(app.name);
    } catch {
      continue;
    }
    for (const [key, raw] of Object.entries(data)) {
      let rows: unknown;
      try {
        rows = JSON.parse(raw);
      } catch {
        continue;
      }
      if (!Array.isArray(rows)) continue;
      for (const r of rows as Record<string, unknown>[]) {
        if (!r || typeof r !== "object" || typeof r.id !== "string") continue;
        const name = NAME_KEYS.map((k) => r[k]).find((v): v is string => typeof v === "string" && v.trim().length > 0);
        if (!name) continue;
        const n = name.toLowerCase();
        if (!(target.includes(n) || n.includes(target))) continue;
        if (typeof r.status === "string" && DONE.test(r.status.trim())) continue;
        out.push({ app: app.name, title: app.title, key, id: r.id, name });
      }
    }
  }
  return out;
}

/** Marks those rows Shipped (status "Shipped"); returns how to put them back. */
export async function markShipped(matches: ShipMatch[]): Promise<() => Promise<void>> {
  const before: { app: string; key: string; raw: string }[] = [];
  const byList = new Map<string, ShipMatch[]>();
  for (const m of matches) byList.set(`${m.app}\u0000${m.key}`, [...(byList.get(`${m.app}\u0000${m.key}`) ?? []), m]);
  for (const [k, ms] of byList) {
    const [app, key] = k.split("\u0000") as [string, string];
    const raw = (await forge.data(app))[key] ?? "[]";
    before.push({ app, key, raw });
    const rows = JSON.parse(raw) as Record<string, unknown>[];
    const ids = new Set(ms.map((m) => m.id));
    const next = rows.map((r) => (ids.has(String(r.id)) ? { ...r, status: "Shipped" } : r));
    await forge.setData(app, key, JSON.stringify(next));
  }
  appDataChangedHere();
  return async () => {
    for (const b of before) await forge.setData(b.app, b.key, b.raw);
    appDataChangedHere();
  };
}
