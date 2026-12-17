/**
 * DOM anchors the window manager animates toward (Dock tiles). Kept outside
 * React state so registering an anchor never re-renders anything.
 */
const anchors = new Map<string, HTMLElement>();

export function anchorRef(key: string) {
  return (el: HTMLElement | null) => {
    if (el) anchors.set(key, el);
    else anchors.delete(key);
  };
}

export function anchorCenter(...keys: string[]): { x: number; y: number } {
  for (const k of keys) {
    const el = anchors.get(k);
    if (el) {
      const r = el.getBoundingClientRect();
      if (r.width) return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
    }
  }
  return { x: window.innerWidth / 2, y: window.innerHeight - 40 };
}
