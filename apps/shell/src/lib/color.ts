/** Small, dependency-free color helpers for the runtime accent system. */

export function normalizeHex(input: string): string | null {
  const v = input.trim().replace(/^#/, "");
  if (/^[0-9a-f]{3}$/i.test(v)) {
    return (
      "#" +
      v
        .split("")
        .map((c) => c + c)
        .join("")
    ).toUpperCase();
  }
  if (/^[0-9a-f]{6}$/i.test(v)) return ("#" + v).toUpperCase();
  return null;
}

function channel(c: number): number {
  const s = c / 255;
  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
}

export function luminance(hex: string): number {
  const h = normalizeHex(hex) ?? "#FF5500";
  const r = parseInt(h.slice(1, 3), 16);
  const g = parseInt(h.slice(3, 5), 16);
  const b = parseInt(h.slice(5, 7), 16);
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** Ink color that stays legible on top of the accent. */
export function inkFor(hex: string): string {
  return luminance(hex) > 0.18 ? "#0A0A0C" : "#FAFAFA";
}

export const ACCENT_PRESETS = [
  { name: "Signal Orange", hex: "#FF5500" },
  { name: "Acid Lime", hex: "#CCFF00" },
  { name: "Archival Bone", hex: "#E9E4D8" },
  { name: "Ember", hex: "#FF3B30" },
  { name: "Glacier", hex: "#7FE7FF" },
] as const;
