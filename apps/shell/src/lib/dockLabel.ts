/** The name under a built app's icon. The whole name when it can stand on its own (the Dock
 *  ends a long one with an ellipsis, and hover shows it all): "Card Inventory" read "Card",
 *  which named a different app. Apps that start with the same word are told apart by the word
 *  that differs ("Bakery Orders" and "Bakery Costs" read "Orders" and "Costs"), since two
 *  "Bakery…" would look the same. */
export function shortLabel(title: string, all: string[]): string {
  const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1);
  return cap(pick(title, all));
}

/** Longer than this, the Dock shows the start and an ellipsis. */
export const DOCK_LABEL_FITS = 11;

// Words that start a name but say nothing on their own ("What I Owe Kai" read "What", review 139).
const FILLER = new Set(["what", "who", "how", "i", "my", "the", "a", "an", "our", "your"]);

function pick(full: string, all: string[]): string {
  if (full.length <= 9) return full;
  const rest = full.split(/\s+/).filter(Boolean);
  while (rest.length > 1 && FILLER.has(rest[0]!.toLowerCase())) rest.shift();
  const title = rest.join(" ");
  if (title.length <= DOCK_LABEL_FITS) return title;
  const words = title.split(/\s+/).filter(Boolean);
  const first = words[0] ?? title;
  const shared = all.some((t) => t !== full && t.split(/\s+/)[0]?.toLowerCase() === first.toLowerCase());
  if (!shared) return title;
  const own = words
    .slice(1)
    .find((w) => w.length > 2 && !all.some((t) => t !== full && t.toLowerCase().split(/\s+/).includes(w.toLowerCase())));
  return own ?? words[words.length - 1] ?? first;
}
