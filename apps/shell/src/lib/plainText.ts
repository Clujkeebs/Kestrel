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
  return text.replace(/\n*\[Done in this reply:[^\]\n]*\]?\s*$/gm, "").trimEnd();
}
