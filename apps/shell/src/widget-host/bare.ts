/** True when a card shows its title and nothing else (live check: a "To ship" card with an
 *  empty list under it looked broken). */
export function onlyTitle(card: HTMLElement): boolean {
  const title = card.querySelector("[data-k-title]");
  if (!title) return false;
  // The title already says it's empty (live check: "No cards to ship" over "Nothing here yet").
  if (/^\s*(?:no |nothing\b|none\b|all (?:shipped|done|caught up|clear|paid)\b)/i.test(title.textContent ?? "")) return false;
  const empty = card.querySelector("[data-k-empty]");
  const rest = (card.textContent ?? "")
    .replace(title.textContent ?? "", "")
    .replace(empty?.textContent ?? "", "")
    .trim();
  const media = Array.from(card.querySelectorAll("img,svg,canvas,input,button,video")).some((m) => !title.contains(m));
  return rest === "" && !media;
}
