/**
 * Tiny subsequence fuzzy scorer. Rewards prefix hits, word-boundary hits
 * and consecutive runs. Returns -1 for no match.
 */
export function fuzzyScore(query: string, target: string): number {
  const q = query.toLowerCase().trim();
  if (!q) return 0;
  const t = target.toLowerCase();
  if (t.startsWith(q)) return 1000 - t.length;
  const idx = t.indexOf(q);
  if (idx >= 0) return 700 - idx - t.length * 0.1;

  let score = 0;
  let ti = 0;
  let run = 0;
  for (const ch of q) {
    const found = t.indexOf(ch, ti);
    if (found < 0) return -1;
    const boundary = found === 0 || /[\s\-_/.]/.test(t[found - 1] ?? "");
    run = found === ti ? run + 1 : 0;
    score += 10 + run * 6 + (boundary ? 14 : 0) - (found - ti) * 0.6;
    ti = found + 1;
  }
  // Letters scattered across a long line ("marcus" in "import a seed share backup") aren't a
  // match: a longer query needs runs or word starts to count.
  if (q.length >= 4 && score < q.length * 18) return -1;
  return score;
}
