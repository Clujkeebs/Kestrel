/** True when a card shows its title and nothing else (live check: a "To ship" card with an
 *  empty list under it looked broken). */
export function onlyTitle(card: HTMLElement): boolean {
  const title = card.querySelector("[data-k-title]");
  if (!title) return false;
  const empty = card.querySelector("[data-k-empty]");
  const rest = (card.textContent ?? "")
    .replace(title.textContent ?? "", "")
    .replace(empty?.textContent ?? "", "")
    .trim();
  const media = Array.from(card.querySelectorAll("img,svg,canvas,input,button,video")).some((m) => !title.contains(m));
  return rest === "" && !media;
}
