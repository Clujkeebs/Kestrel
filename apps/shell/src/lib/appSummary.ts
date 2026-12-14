import type { ForgedApp } from "@kestrel/protocols";

/** What Home shows on a built app's card: how many entries it keeps, its own headline totals
 *  (exactly as the app shows them: kestrel-core works out `__totals` from the stored rows), and
 *  when it last changed. Nothing here is estimated: no rows, no numbers. */
export interface AppSummary {
  rows: number;
  /** "card" / "cards" from the app's `itemName`, else "entry" / "entries". */
  noun: string;
  totals: { label: string; value: string }[];
  updatedAt: number;
}

/** The app's main list, the way kestrel-core picks it: its `storageKey`, else the first list. */
export function mainListKey(source: string, data: Record<string, string>): string | undefined {
  const named = /storageKey\s*[:=]\s*\{?\s*["'`]([^"'`]+)["'`]/.exec(source)?.[1];
  if (named && named in data) return named;
  return Object.keys(data).find((k) => !k.startsWith("__") && data[k]!.trimStart().startsWith("["));
}

function plural(word: string, n: number): string {
  if (n === 1) return word;
  if (/(s|x|ch|sh)$/i.test(word)) return word + "es";
  if (/[^aeiou]y$/i.test(word)) return word.slice(0, -1) + "ies";
  return word + "s";
}

export function rowNoun(source: string, n: number): string {
  const named = /itemName\s*[:=]\s*\{?\s*["'`]([^"'`]{1,24})["'`]/.exec(source)?.[1];
  // "payEntry" → "pay entry": a code name isn't what they'd call it.
  const word = (named ?? "entry").replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase();
  return plural(word, n);
}

/** Totals in the order the app declares them (the stored map is sorted by name). */
function orderedTotals(source: string, raw: unknown): { label: string; value: string }[] {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return [];
  const at = source.indexOf("totals");
  const tail = at >= 0 ? source.slice(at) : source;
  const place = (label: string) => {
    const i = tail.indexOf(label);
    return i < 0 ? Number.MAX_SAFE_INTEGER : i;
  };
  return Object.entries(raw as Record<string, unknown>)
    .filter(([, v]) => v !== null && v !== undefined && String(v).trim() !== "")
    .map(([label, v]) => ({ label, value: typeof v === "number" ? (Math.round(v * 100) / 100).toFixed(2) : String(v) }))
    .sort((a, b) => place(a.label) - place(b.label));
}

export function summarize(app: Pick<ForgedApp, "source" | "updatedAt">, data: Record<string, string>): AppSummary {
  const key = mainListKey(app.source, data);
  let rows: unknown[] = [];
  if (key) {
    try {
      const parsed = JSON.parse(data[key]!);
      if (Array.isArray(parsed)) rows = parsed;
    } catch {
      /* unreadable list: counted as empty, never guessed */
    }
  }
  let raw: unknown = null;
  try {
    raw = data.__totals ? JSON.parse(data.__totals) : null;
  } catch {
    raw = null;
  }
  const stamp = (r: unknown) => {
    if (!r || typeof r !== "object") return 0;
    const o = r as Record<string, unknown>;
    return Math.max(Number(o.updatedAt) || 0, Number(o.createdAt) || 0);
  };
  const newest = rows.reduce<number>((m, r) => Math.max(m, stamp(r)), 0);
  // Entries from more than one month: a money-in total with no period in its label is all
  // time, and says so (review 176: "Taken in $3,400" on Home beside a this-month $2,800).
  const months = new Set<string>();
  for (const r of rows) {
    if (!r || typeof r !== "object") continue;
    for (const v of Object.values(r as Record<string, unknown>)) {
      const m = /^(\d{4}-\d{2})-\d{2}/.exec(String(v ?? ""));
      if (m) months.add(m[1]!);
    }
  }
  const allTime = (label: string) =>
    months.size > 1 &&
    /\b(taken|paid|income|revenue|received|collected|earned|sales|deposits?)\b/i.test(label) &&
    !/\b(owed|owing|unpaid|outstanding|month|week|year|today|all.?time)\b|\d{4}/i.test(label);
  return {
    rows: rows.length,
    noun: rowNoun(app.source, rows.length),
    // With nothing saved, a "$0.00" is noise, not a number.
    totals: rows.length ? orderedTotals(app.source, raw).map((t) => (allTime(t.label) ? { ...t, label: `${t.label} · all time` } : t)) : [],
    updatedAt: Math.max(newest, app.updatedAt || 0),
  };
}
