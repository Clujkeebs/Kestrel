/** The word under a built app's icon: short names whole; long ones by the word that tells
 *  them apart ("Bakery Orders" and "Bakery Costs" read "Orders" and "Costs", not "Bakery" twice). */
export function shortLabel(title: string, all: string[]): string {
  const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1);
  return cap(pick(title, all));
}

// Words that start a name but say nothing on their own ("What I Owe Kai" read "What", review 139).
const FILLER = new Set(["what", "who", "how", "i", "my", "the", "a", "an", "our", "your"]);

function pick(full: string, all: string[]): string {
  if (full.length <= 9) return full;
  const rest = full.split(/\s+/).filter(Boolean);
  while (rest.length > 1 && FILLER.has(rest[0]!.toLowerCase())) rest.shift();
  const title = rest.join(" ");
  if (title.length <= 9) return title;
  const words = title.split(/\s+/).filter(Boolean);
  const first = words[0] ?? title;
  const shared = all.some((t) => t !== full && t.split(/\s+/)[0]?.toLowerCase() === first.toLowerCase());
  if (!shared) return first;
  const own = words
    .slice(1)
    .find((w) => w.length > 2 && !all.some((t) => t !== full && t.toLowerCase().split(/\s+/).includes(w.toLowerCase())));
  return own ?? words[words.length - 1] ?? first;
}
