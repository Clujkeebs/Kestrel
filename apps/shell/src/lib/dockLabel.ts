/** The word under a built app's icon: short names whole; long ones by the word that tells
 *  them apart ("Bakery Orders" and "Bakery Costs" read "Orders" and "Costs", not "Bakery" twice). */
export function shortLabel(title: string, all: string[]): string {
  const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1);
  return cap(pick(title, all));
}

function pick(title: string, all: string[]): string {
  if (title.length <= 9) return title;
  const words = title.split(/\s+/).filter(Boolean);
  const first = words[0] ?? title;
  const shared = all.some((t) => t !== title && t.split(/\s+/)[0]?.toLowerCase() === first.toLowerCase());
  if (!shared) return first;
  const own = words
    .slice(1)
    .find((w) => w.length > 2 && !all.some((t) => t !== title && t.toLowerCase().split(/\s+/).includes(w.toLowerCase())));
  return own ?? words[words.length - 1] ?? first;
}
