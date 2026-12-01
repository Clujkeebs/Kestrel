/** A one-line preview of an agent's markdown report: no table bars, headings, bullets or stars. */
export function plainText(md: string): string {
  return md
    .split("\n")
    .filter((l) => !/^\s*\|?\s*:?-{2,}/.test(l)) // table divider rows
    .map((l) =>
      l
        .replace(/^\s*#{1,6}\s+/, "")
        .replace(/^\s*[-*+]\s+/, "")
        .replace(/^\s*\|\s*|\s*\|\s*$/g, "")
        .replace(/\s*\|\s*/g, " · ")
        .replace(/\*\*|__|`/g, ""),
    )
    .filter((l) => l.trim())
    .join(" ")
    .replace(/\s+/g, " ")
    .trim();
}

/** Kestrel's own history note ("[Done in this reply: …]") that a model sometimes copies into its answer. */
export function withoutDoneNote(text: string): string {
  const cleaned = text.replace(/\n*\[Done in this reply:[^\]\n]*\]?\s*$/gm, "");
  // A paragraph said again word for word (a summary written twice) shows once.
  const seen = new Set<string>();
  // A question asked again later in the same reply (often after a tool call) shows once.
  const asked = new Set<string>();
  const once = (line: string) => {
    const parts = line.split(/(?<=[.!?]) /);
    const kept = parts.filter((s) => {
      if (!s.trimEnd().endsWith("?")) return true;
      const q = s
        .toLowerCase()
        .replace(/[^\p{L}\p{N} ]/gu, "")
        .split(/\s+/)
        .filter(Boolean)
        .join(" ");
      if (q.length < 15) return true;
      if (asked.has(q)) return false;
      asked.add(q);
      return true;
    });
    return kept.length === 0 && line.trim() ? null : kept.join(" ");
  };
  return cleaned
    .split("\n\n")
    .filter((p) => {
      const key = p.split(/\s+/).join(" ").trim().toLowerCase();
      if (key.length >= 40 && seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .map((p) =>
      p
        .split("\n")
        .map(once)
        .filter((l): l is string => l !== null)
        .join("\n"),
    )
    .filter((p) => p.trim())
    .join("\n\n")
    .trimEnd();
}
