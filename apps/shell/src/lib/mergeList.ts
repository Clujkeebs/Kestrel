/**
 * An app window saves its whole list at once. When the stored list changed since that window
 * last saw it (an agent marked another invoice paid, a second window saved), a plain save would
 * put the old rows back. This keeps every change: rows the window changed come from it, rows it
 * didn't touch come from what's stored now.
 */
type Row = { id?: unknown } & Record<string, unknown>;

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const idOf = (r: unknown) => (r && typeof r === "object" && typeof (r as Row).id === "string" ? ((r as Row).id as string) : null);
const isRows = (v: unknown): v is Row[] => Array.isArray(v) && v.every((r) => idOf(r) !== null);

/** `base`: what the window last saw; `mine`: what it saves now; `theirs`: what's stored now. */
export function mergeSave(base: unknown, mine: unknown, theirs: unknown): unknown {
  if (same(base, theirs)) return mine;
  if (same(base, mine)) return theirs;
  if (!isRows(base) || !isRows(mine) || !isRows(theirs)) return mine;
  const baseById = new Map(base.map((r) => [idOf(r)!, r]));
  const mineById = new Map(mine.map((r) => [idOf(r)!, r]));
  const out: Row[] = [];
  const seen = new Set<string>();
  // The window's order first (it may have sorted or added on top), with each row resolved.
  for (const r of mine) {
    const id = idOf(r)!;
    seen.add(id);
    const b = baseById.get(id);
    const t = theirs.find((x) => idOf(x) === id);
    if (!b)
      out.push(r); // added in the window
    else if (!t) {
      // Removed elsewhere: stays removed unless the window changed it meanwhile.
      if (!same(b, r)) out.push(r);
    } else if (same(b, r))
      out.push(t); // untouched here: keep the newer stored row
    else if (same(b, t))
      out.push(r); // changed only here
    else out.push({ ...t, ...Object.fromEntries(Object.entries(r).filter(([k, v]) => !same(b[k], v))) });
  }
  // Rows added elsewhere since; rows the window removed stay removed.
  for (const t of theirs) {
    const id = idOf(t)!;
    if (seen.has(id)) continue;
    if (!baseById.has(id)) out.unshift(t);
    else if (!mineById.has(id) && !same(baseById.get(id), t)) out.push(t);
  }
  return out;
}
